//! Every app the Start menu lists, for the launcher.
//!
//! `shell:AppsFolder` is the virtual folder behind Start's "All apps": it
//! merges Start menu shortcuts and Store/packaged apps and already hides
//! uninstallers and duplicates. Each item opens with
//! `shell:AppsFolder\<id>`, which [`crate::launcher::open`] understands.

use std::path::PathBuf;

use windows::{
    Win32::{
        Foundation::{HANDLE, HWND},
        System::Com::CoTaskMemFree,
        UI::Shell::{
            BHID_EnumItems, Common::ITEMIDLIST, FOLDERID_AppsFolder, FOLDERID_CommonStartMenu,
            FOLDERID_StartMenu, IEnumShellItems, ILFree, IShellItem, KF_FLAG_DEFAULT,
            SHCNE_ASSOCCHANGED, SHCNE_CREATE, SHCNE_DELETE, SHCNE_MKDIR, SHCNE_RENAMEFOLDER,
            SHCNE_RENAMEITEM, SHCNE_RMDIR, SHCNE_UPDATEDIR, SHCNE_UPDATEITEM, SHCNRF_NewDelivery,
            SHCNRF_ShellLevel, SHChangeNotification_Lock, SHChangeNotification_Unlock,
            SHChangeNotifyDeregister, SHChangeNotifyEntry, SHChangeNotifyRegister,
            SHCreateItemFromParsingName, SHGetKnownFolderIDList, SHGetKnownFolderPath,
            SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
        },
    },
    core::{PWSTR, w},
};

use crate::{
    tracker::APPS_FOLDER,
    watch::{FileWatch, RegistryWatch},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// Shell id: `shell:AppsFolder\<AppUserModelID or path>`.
    pub id: String,
    pub name: String,
    /// `name` lowercased without accents, for searching.
    pub search: String,
}

unsafe fn take(text: PWSTR) -> Option<String> {
    if text.is_null() {
        return None;
    }
    // SAFETY: Guaranteed by the caller: a CoTaskMem string from the shell.
    unsafe {
        let value = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as *const core::ffi::c_void));
        value.filter(|v| !v.is_empty())
    }
}

/// Lists the apps, sorted by name. Takes tens of milliseconds: call it off
/// the UI thread or once at startup. Requires COM on the calling thread.
#[must_use]
pub fn list() -> Vec<App> {
    let mut apps = Vec::new();
    // SAFETY: Shell enumeration through documented interfaces; every string
    // is copied and freed.
    unsafe {
        let Ok(folder) =
            SHCreateItemFromParsingName::<_, _, IShellItem>(w!("shell:AppsFolder"), None)
        else {
            return apps;
        };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else {
            return apps;
        };
        loop {
            let mut item = [None];
            let mut fetched = 0;
            if items.Next(&mut item, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(item) = item[0].take() else { break };
            let Some(name) = item
                .GetDisplayName(SIGDN_NORMALDISPLAY)
                .ok()
                .and_then(|t| take(t))
            else {
                continue;
            };
            let Some(parsing) = item
                .GetDisplayName(SIGDN_PARENTRELATIVEPARSING)
                .ok()
                .and_then(|t| take(t))
            else {
                continue;
            };
            apps.push(App {
                id: format!("{APPS_FOLDER}{parsing}"),
                search: kromashell_fold(&name),
                name,
            });
        }
    }
    // The plugins installed in KromaShell open like any other app.
    for plugin in crate::plugins::list() {
        if !plugin.path.is_empty()
            && std::path::Path::new(&plugin.path).is_file()
            && !apps.iter().any(|a| a.name == plugin.name)
        {
            apps.push(App {
                search: kromashell_fold(&plugin.name),
                name: plugin.name,
                id: plugin.path,
            });
        }
    }
    apps.sort_by(|a, b| a.search.cmp(&b.search));
    apps.dedup_by(|a, b| a.id == b.id);
    apps
}

/// Same folding as the launcher's search (`kromashell_core::fuzzy::fold`),
/// duplicated here so this crate does not depend on the core crate.
fn kromashell_fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

/// Watches for app installations, updates, and removals without polling:
/// Start Menu folder subtrees (Win32 / installer shortcuts), the user's
/// `AppModel\Repository\Packages` registry key (Store / MSIX / UWP apps),
/// and Shell notifications on `shell:AppsFolder`.
pub struct AppsWatch {
    start_menus: Vec<FileWatch>,
    packages: Option<RegistryWatch>,
    shell_notify: u32,
}

impl AppsWatch {
    #[must_use]
    pub fn new(hwnd: isize, message: u32, shell_message: u32) -> Option<Self> {
        let mut start_menus = Vec::new();
        for folder_id in [&FOLDERID_StartMenu, &FOLDERID_CommonStartMenu] {
            // SAFETY: Known folder path is freed via `take` -> `CoTaskMemFree`.
            let path = unsafe { SHGetKnownFolderPath(folder_id, KF_FLAG_DEFAULT, None) }
                .ok()
                .and_then(|p| unsafe { take(p) })
                .map(PathBuf::from);
            if let Some(path) = path
                && path.is_dir()
                && let Some(watch) = FileWatch::new_tree(&path, true, hwnd, message)
            {
                start_menus.push(watch);
            }
        }
        let packages = RegistryWatch::new(
            w!(
                r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages"
            ),
            false,
            hwnd,
            message,
        );
        let shell_notify = register_apps_folder_notify(hwnd, shell_message);
        if start_menus.is_empty() && packages.is_none() && shell_notify == 0 {
            return None;
        }
        Some(Self {
            start_menus,
            packages,
            shell_notify,
        })
    }

    /// Re-arms the underlying file and registry watches after a notification.
    pub fn arm(&mut self) {
        for watch in &mut self.start_menus {
            watch.arm();
        }
        if let Some(watch) = &mut self.packages {
            watch.arm();
        }
    }
}

impl Drop for AppsWatch {
    fn drop(&mut self) {
        if self.shell_notify != 0 {
            // SAFETY: `shell_notify` was returned by `SHChangeNotifyRegister`.
            unsafe {
                let _ = SHChangeNotifyDeregister(self.shell_notify);
            }
        }
    }
}

fn register_apps_folder_notify(hwnd: isize, message: u32) -> u32 {
    // SAFETY: `pidl` is freed with `ILFree` right after `SHChangeNotifyRegister`
    // copies what it needs.
    unsafe {
        let Ok(pidl) = SHGetKnownFolderIDList(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT.0 as u32, None)
        else {
            return 0;
        };
        let entry = SHChangeNotifyEntry {
            pidl,
            fRecursive: true.into(),
        };
        let id = SHChangeNotifyRegister(
            HWND(hwnd as *mut _),
            SHCNRF_ShellLevel | SHCNRF_NewDelivery,
            (SHCNE_CREATE
                | SHCNE_DELETE
                | SHCNE_MKDIR
                | SHCNE_RMDIR
                | SHCNE_RENAMEITEM
                | SHCNE_RENAMEFOLDER
                | SHCNE_UPDATEITEM
                | SHCNE_UPDATEDIR
                | SHCNE_ASSOCCHANGED)
                .0 as i32,
            message,
            1,
            &entry,
        );
        ILFree(Some(pidl as *const ITEMIDLIST));
        id
    }
}

/// Releases the shared delivery handle for a `SHChangeNotifyRegister` message
/// registered with `SHCNRF_NewDelivery`.
pub fn release_shell_notification(wparam: usize, lparam: isize) {
    if wparam == 0 || lparam == 0 {
        return;
    }
    // SAFETY: `(wparam, lparam)` came from a `SHCNRF_NewDelivery` notification
    // on our window; unlocking releases the shell's shared memory block.
    unsafe {
        let mut pidls: *mut *mut ITEMIDLIST = std::ptr::null_mut();
        let mut event = 0i32;
        let lock = SHChangeNotification_Lock(
            HANDLE(wparam as *mut _),
            lparam as u32,
            Some(&mut pidls),
            Some(&mut event),
        );
        if !lock.is_invalid() {
            let _ = SHChangeNotification_Unlock(lock);
        }
    }
}
