use crate::actions::Action;
use crate::app::App;
use crate::app::FOLDER_ITEMS;
use crate::app::MONITOR_ITEMS;
use crate::app::handlers::launcher::can_run_as_admin;
use crate::app::lifecycle::confirm;
use crate::app::workers::Work;
use crate::app::workers::wake;
use crate::screen::BarDrop;
use crate::strings;
use crate::ui::HitKind;
use kromashell_config::Side;
use kromashell_shell::launcher as shell_launcher;
use std::sync::Arc;
use std::thread;
use std::time::Instant;
use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;
use windows::Win32::System::Com::CoInitializeEx;

/// Whether the desktop item `id` can be let go at `drop`: the bar takes
/// programs, a folder any file or folder too (not the Recycle Bin and other
/// places of Windows, which have no path).
pub(in crate::app) fn lands(drop: BarDrop, id: &str) -> bool {
    match drop {
        BarDrop::Pins => pinnable_path(id),
        BarDrop::Folder(_) => !id.starts_with("::"),
    }
}

/// Whether a desktop item can be pinned to the bar: a program, a shortcut
/// or a script.
pub(in crate::app) fn pinnable_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".exe", ".lnk", ".url", ".bat", ".cmd"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

/// Changes each id that has a new one in `kept`, without repeating any.
pub(in crate::app) fn replace_ids(ids: &mut Vec<String>, kept: &[(String, String)]) {
    let old = std::mem::take(ids);
    for id in old {
        let new = kept
            .iter()
            .find(|(from, _)| *from == id)
            .map_or(id, |(_, to)| to.clone());
        if !ids.iter().any(|known| known.eq_ignore_ascii_case(&new)) {
            ids.push(new);
        }
    }
}

impl App {
    /// Uses `pins` as the bar's pins: they lead the bar and the launcher.
    pub(in crate::app) fn set_pins(&mut self, pins: Vec<kromashell_shell::pins::Pin>) {
        self.launcher.taskbar = pins.iter().map(|p| p.id.clone()).collect();
        self.win.pins = pins;
        self.refresh_desktops();
        self.launcher.refresh(&self.state.apps, &self.config);
        self.mark_all_dirty();
    }

    /// A pinned app dragged along the bar: past a few pixels it is a drag,
    /// and it swaps places with the pinned app under the pointer.
    pub(in crate::app) fn drag_pin(&mut self, i: usize, lx: f32, ly: f32) {
        let vertical = matches!(self.config.bar.side, Side::Left | Side::Right);
        let screen = &mut self.screens[i];
        let Some(mut drag) = screen.pin_drag else {
            return;
        };
        if !drag.moving {
            let (dx, dy) = (lx - drag.from.0, ly - drag.from.1);
            if dx * dx + dy * dy < 36.0 {
                return;
            }
            // A drag now: the press opens nothing on release.
            drag.moving = true;
            screen.pressed = None;
        }
        // The pinned tile under the pointer, along the bar (the pointer
        // may wander off the bar sideways).
        let target = screen
            .bar_state
            .app_tiles
            .iter()
            .find(|(tile, _)| {
                if vertical {
                    ly >= tile.y && ly <= tile.bottom()
                } else {
                    lx >= tile.x && lx <= tile.right()
                }
            })
            .and_then(|(_, app)| self.win.pins.iter().position(|p| p.owns(&app.app_id)));
        let moved = match target {
            Some(to) if to != drag.index && drag.index < self.win.pins.len() => {
                let pin = self.win.pins.remove(drag.index);
                self.win.pins.insert(to, pin);
                drag.index = to;
                true
            }
            _ => false,
        };
        self.screens[i].pin_drag = Some(drag);
        if moved {
            self.launcher.taskbar = self.win.pins.iter().map(|p| p.id.clone()).collect();
            self.refresh_desktops();
            self.mark_all_dirty();
        }
    }

    /// Saves `pins` as the bar's own list.
    pub(in crate::app) fn store_pins(&mut self, pins: &[kromashell_shell::pins::Pin]) {
        let ids: Vec<String> = pins.iter().map(|p| p.id.clone()).collect();
        self.save_config(|c| c.bar.pins = Some(ids));
    }

    /// Rebuilds the pins for `bar.pins` off the UI thread (they resolve
    /// shortcuts).
    pub(in crate::app) fn rebuild_pins(&self, ids: Option<Vec<String>>) {
        let tx = self.workers.work_tx.clone();
        let apps = Arc::clone(&self.state.apps);
        let control = self.control.0 as isize;
        let _ = thread::Builder::new().name("pins".into()).spawn(move || {
            // SAFETY: COM for this worker thread only.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let pins = match &ids {
                Some(ids) => kromashell_shell::pins::configured(ids),
                None => kromashell_shell::pins::taskbar(&apps),
            };
            let _ = tx.send(Work::Pins(pins));
            wake(control);
        });
    }

    /// Pins the app `app_id` (an app's id or a window's) to the bar, or
    /// unpins it. The first change starts the bar's own list from the pins
    /// it showed, which were the Windows taskbar's.
    pub(in crate::app) fn toggle_pin(&mut self, app_id: &str) {
        if let Some(i) = self
            .win
            .pins
            .iter()
            .position(|p| p.id.eq_ignore_ascii_case(app_id) || p.owns(app_id))
        {
            let mut pins = self.win.pins.clone();
            pins.remove(i);
            self.store_pins(&pins);
            self.set_pins(pins);
            return;
        }
        let tx = self.workers.work_tx.clone();
        let apps = Arc::clone(&self.state.apps);
        let app_id = app_id.to_string();
        let control = self.control.0 as isize;
        let _ = thread::Builder::new().name("pin".into()).spawn(move || {
            // SAFETY: COM for this worker thread only.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let id = kromashell_shell::pins::app_for_window(&apps, &app_id);
            let _ = tx.send(Work::Pinned(kromashell_shell::pins::Pin::new(&id)));
            wake(control);
        });
    }

    /// Pins an app by its id (a launcher entry), unless it already is.
    pub(in crate::app) fn pin_app(&mut self, app_id: &str) {
        let pinned = self
            .win
            .pins
            .iter()
            .any(|p| p.id.eq_ignore_ascii_case(app_id) || p.owns(app_id));
        if !pinned {
            self.toggle_pin(app_id);
        }
    }

    /// Opens the launcher on `>folder ` to name a new app folder, or the
    /// folder at `rename` (its name already typed).
    pub(in crate::app) fn ask_folder_name(&mut self, rename: Option<usize>) {
        let name = rename
            .and_then(|k| self.config.bar.folders.get(k))
            .map(|f| f.name.clone())
            .unwrap_or_default();
        self.input.renaming_folder = rename;
        self.open_launcher_at(&format!("folder {name}"));
    }

    /// Puts the app `app_id` in the folder at `k`, or takes it out.
    pub(in crate::app) fn toggle_in_folder(&mut self, k: usize, app_id: &str) {
        let _ = self.state.icons.get(app_id);
        let app_id = app_id.to_string();
        self.save_config(|c| {
            if let Some(folder) = c.bar.folders.get_mut(k) {
                match folder
                    .apps
                    .iter()
                    .position(|a| a.eq_ignore_ascii_case(&app_id))
                {
                    Some(n) => {
                        folder.apps.remove(n);
                    }
                    None => folder.apps.push(app_id),
                }
            }
        });
        self.mark_all_dirty();
    }

    /// Puts the app `app_id` in the folder at `k`, unless it is there.
    pub(in crate::app) fn add_to_folder(&mut self, k: usize, app_id: &str) {
        let there = self
            .config
            .bar
            .folders
            .get(k)
            .is_none_or(|f| f.apps.iter().any(|a| a.eq_ignore_ascii_case(app_id)));
        if !there {
            self.toggle_in_folder(k, app_id);
            self.keep_shortcuts();
        }
    }

    /// Copies the shortcuts in the bar and its folders that are still files
    /// of the desktop, off the UI thread, so that they open whatever happens
    /// to those.
    pub(in crate::app) fn keep_shortcuts(&self) {
        let bar = &self.config.bar;
        let loose: Vec<String> = bar
            .pins
            .iter()
            .flatten()
            .chain(bar.folders.iter().flat_map(|folder| &folder.apps))
            .filter(|id| kromashell_shell::pins::is_loose(id))
            .cloned()
            .collect();
        if loose.is_empty() {
            return;
        }
        let tx = self.workers.work_tx.clone();
        let apps = Arc::clone(&self.state.apps);
        let control = self.control.0 as isize;
        let _ = thread::Builder::new()
            .name("keep-pins".into())
            .spawn(move || {
                let kept: Vec<(String, String)> = loose
                    .into_iter()
                    .filter_map(|id| {
                        let kept = kromashell_shell::pins::keep(&id, &apps)?;
                        Some((id, kept))
                    })
                    .collect();
                if !kept.is_empty() {
                    let _ = tx.send(Work::Kept(kept));
                    wake(control);
                }
            });
    }

    /// Puts what was kept in the place of the shortcuts it is of.
    pub(in crate::app) fn use_kept(&mut self, kept: &[(String, String)]) {
        let pins = self.config.bar.pins.clone();
        self.save_config(|c| {
            if let Some(pins) = &mut c.bar.pins {
                replace_ids(pins, kept);
            }
            for folder in &mut c.bar.folders {
                replace_ids(&mut folder.apps, kept);
            }
        });
        if self.config.bar.pins != pins {
            self.rebuild_pins(self.config.bar.pins.clone());
        }
        self.mark_all_dirty();
    }

    /// The menu entries putting `app_id` in each app folder or taking it out,
    /// with ids from `FOLDER_ITEMS`.
    pub(in crate::app) fn folder_entries(&self, app_id: &str) -> Vec<(u32, String)> {
        self.config
            .bar
            .folders
            .iter()
            .enumerate()
            .map(|(k, f)| {
                let inside = f.apps.iter().any(|a| a.eq_ignore_ascii_case(app_id));
                let label = strings::word(if inside {
                    "folder_remove"
                } else {
                    "folder_add"
                })
                .replace("{}", &format!("«{}»", f.name));
                (FOLDER_ITEMS + k as u32, label)
            })
            .collect()
    }

    /// The right-click menu of an app folder in the bar: rename or delete it.
    pub(in crate::app) fn folder_menu(&mut self, i: usize, k: usize, x: i32, y: i32) {
        use crate::menu::Entry;
        const RENAME: u32 = 1;
        const DELETE: u32 = 2;
        let entries = vec![
            Entry::Icon(
                RENAME,
                strings::word("folder_rename").into(),
                crate::icons::EDIT,
            ),
            Entry::Separator,
            Entry::Icon(
                DELETE,
                strings::word("folder_delete").into(),
                crate::icons::DELETE,
            ),
        ];
        let screen = &self.screens[i];
        let (owner, left, top) = (screen.hwnd, screen.rect.left, screen.rect.top);
        match crate::menu::show_entries(self.menu_ctx(), owner, left + x, top + y, &entries) {
            Some(RENAME) => self.ask_folder_name(Some(k)),
            Some(DELETE) => {
                for screen in &mut self.screens {
                    screen.folder.set(false, 1.0, Instant::now());
                    screen.bar_state.folder_open = None;
                }
                self.save_config(|c| {
                    if k < c.bar.folders.len() {
                        c.bar.folders.remove(k);
                    }
                });
            }
            _ => {}
        }
        self.mark_all_dirty();
    }

    /// Follows an app dragged out of the launcher, or desktop items dragged
    /// over the bar: past a small threshold it is a drag, and the bar lights
    /// up while the pointer is over it.
    pub(in crate::app) fn drag_to_bar(&mut self, i: usize, lx: f32, ly: f32) {
        let side = self.config.bar.side;
        let desk_ids = self
            .desk
            .icon_drag
            .as_ref()
            .filter(|d| d.moved)
            .map(|d| d.ids.clone());
        let screen = &mut self.screens[i];
        let mut held = false;
        if let Some(drag) = screen.launch_drag.as_mut() {
            drag.at = (lx, ly);
            let (dx, dy) = (lx - drag.from.0, ly - drag.from.1);
            if !drag.moving && dx * dx + dy * dy > 36.0 {
                drag.moving = true;
                // A drag is not a click: the launcher item is not run.
                screen.pressed = None;
            }
            held |= drag.moving;
            if drag.moving {
                screen.dirty = true;
            }
        }
        let lit = screen.drop_at(lx, ly, side).filter(|drop| {
            held || desk_ids
                .as_ref()
                .is_some_and(|ids| ids.iter().any(|id| lands(*drop, id)))
        });
        if lit != screen.bar_drop {
            screen.bar_drop = lit;
            screen.dirty = true;
        }
    }

    /// A file pressed on the shelf and moved a little: the main loop hands
    /// it to Windows' drag and drop.
    pub(in crate::app) fn drag_from_shelf(&mut self, i: usize, lx: f32, ly: f32) {
        let screen = &mut self.screens[i];
        let moved = screen.shelf_drag.as_ref().is_some_and(|d| {
            let (dx, dy) = (lx - d.from.0, ly - d.from.1);
            dx * dx + dy * dy > 36.0
        });
        if !moved {
            return;
        }
        // Not a click any more, and the window must let the pointer through
        // to whatever is under it.
        screen.pressed = None;
        let Some(drag) = screen.shelf_drag.take() else {
            return;
        };
        if drag.path.exists() {
            self.drag_out = Some(vec![drag.path]);
        } else {
            // Deleted or moved since: nothing to take out.
            self.perform(Action::ShelfRemove(drag.path));
        }
    }

    /// The files dragged out were let go somewhere (or the drag was given
    /// up). `nowhere`: no program took them where they were let go.
    pub fn drag_ended(&mut self, nowhere: bool) {
        self.state.shelf.receiving = false;
        crate::dragdrop::set_own_items(false);
        if let Some(icons) = self.desk.carried_out.take()
            && nowhere
        {
            self.bring_back(&icons);
        }
        self.poll_pointer();
        self.mark_all_dirty();
    }

    /// Puts what was dropped or pasted on the shelf; a picture that is only
    /// a link is fetched first, on a worker.
    pub(in crate::app) fn keep_on_shelf(&mut self, taken: crate::draft::Taken) {
        let crate::draft::Taken { files, picture } = taken;
        if let Some(link) = picture {
            let tx = self.workers.work_tx.clone();
            let control = self.control.0 as isize;
            let _ = thread::Builder::new()
                .name("shelf-picture".into())
                .spawn(move || {
                    let kept = match crate::draft::fetch(&link) {
                        Some(path) => {
                            // Made for the shelf, and not needed now.
                            for file in files {
                                let _ = std::fs::remove_file(file);
                            }
                            vec![path]
                        }
                        None => files,
                    };
                    let _ = tx.send(Work::ShelfKept(kept));
                    wake(control);
                });
            return;
        }
        if files.is_empty() {
            return;
        }
        self.state.shelf.add(files);
        self.state.shelf.save();
        self.request_shelf_thumbs();
        self.mark_all_dirty();
    }

    /// Lets desktop items go on the bar: pinned, or put in the folder.
    pub(in crate::app) fn drop_on_bar(&mut self, drop: BarDrop, ids: &[String]) {
        for id in ids.iter().filter(|id| lands(drop, id)) {
            match drop {
                BarDrop::Folder(k) => self.add_to_folder(k, id),
                BarDrop::Pins => self.pin_path(id),
            }
        }
    }

    /// Pins a program or shortcut chosen by its path (a game's launcher),
    /// unless it already is.
    pub(in crate::app) fn pin_path(&mut self, path: &str) {
        if self
            .win
            .pins
            .iter()
            .any(|p| p.id.eq_ignore_ascii_case(path) || p.owns(path))
        {
            return;
        }
        let tx = self.workers.work_tx.clone();
        let path = path.to_string();
        let control = self.control.0 as isize;
        let _ = thread::Builder::new().name("pin".into()).spawn(move || {
            // SAFETY: COM for this worker thread only.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let _ = tx.send(Work::Pinned(kromashell_shell::pins::Pin::new(&path)));
            wake(control);
        });
    }

    /// The right-click menu of the app under the pointer, in the bar or the
    /// launcher: pin or unpin it, open another window, close its windows.
    /// (`lx`, `ly`) is the pointer in logical pixels, (`x`, `y`) in the
    /// screen window's pixels.
    pub(in crate::app) fn app_menu(&mut self, i: usize, lx: f32, ly: f32, x: i32, y: i32) {
        use crate::modules::launcher::Kind;
        const PIN: u32 = 1;
        const NEW: u32 = 2;
        const CLOSE: u32 = 3;
        const END: u32 = 5;
        const BRING: u32 = 6;
        let screen = &self.screens[i];
        let tile = screen
            .bar_state
            .app_tiles
            .iter()
            .find(|(rect, _)| rect.contains(lx, ly))
            .map(|(_, app)| app.clone());
        let on_lyrics = screen
            .hit_at(lx, ly, |k| {
                matches!(k, HitKind::Scroll(Action::LyricsOffset(_)))
            })
            .is_some();
        if tile.is_none() && on_lyrics {
            return self.lyrics_menu(i, x, y);
        }
        let mut from_launcher = false;
        let mut elsewhere = Vec::new();
        let (app_id, windows) = match tile {
            Some(app) => {
                elsewhere = app.elsewhere;
                (app.app_id, app.windows)
            }
            None => {
                let action = screen
                    .hit_at(lx, ly, |k| matches!(k, HitKind::Click(_)))
                    .and_then(|h| match &h.kind {
                        HitKind::Click(action) => Some(action.clone()),
                        _ => None,
                    });
                match action {
                    Some(Action::OpenTrayApp(path)) => {
                        return self.tray_menu(i, &path, x, y);
                    }
                    Some(Action::OpenFolder(crate::modules::bar::MORE)) => return,
                    // One of the apps the bar has no room for.
                    Some(action @ Action::ActivateApp { .. }) => {
                        let hidden = &screen.bar_state.hidden;
                        match hidden.iter().find(|(d, app)| app.action(*d) == action) {
                            Some((_, app)) => {
                                elsewhere.clone_from(&app.elsewhere);
                                (app.app_id.clone(), app.windows.clone())
                            }
                            None => return,
                        }
                    }
                    Some(Action::OpenFolder(k)) => {
                        return self.folder_menu(i, k, x, y);
                    }
                    Some(Action::Launch(id)) => (id, Vec::new()),
                    Some(Action::LauncherApp(id)) => {
                        from_launcher = true;
                        (id, Vec::new())
                    }
                    Some(Action::LauncherRun(n)) => match self.launcher.items.get(n) {
                        Some(item) => match &item.kind {
                            Kind::App(id) => {
                                from_launcher = true;
                                (id.clone(), Vec::new())
                            }
                            _ => return,
                        },
                        None => return,
                    },
                    Some(_) => return,
                    None => {
                        // The launcher's empty space is not the bar: the
                        // Start menu offers nothing there.
                        if screen.launcher.wanted {
                            return;
                        }
                        // Nothing under the pointer: the menu Windows'
                        // taskbar offers on a right-click of empty space.
                        const TASK_MANAGER: u32 = 1;
                        const PIN_SHORTCUT: u32 = 2;
                        const SWAP: u32 = 3;
                        let s = strings::text();
                        let mut items: Vec<crate::menu::Item> =
                            vec![Some((PIN_SHORTCUT, strings::word("pin_shortcut")))];
                        let shows = |id: &str| {
                            self.config
                                .bar
                                .entries
                                .iter()
                                .any(|e| e.id == id && e.enabled)
                        };
                        if shows("workspaces") && shows("activeWindow") {
                            items.push(Some((SWAP, strings::word("swap_apps_name"))));
                        }
                        items.push(Some((TASK_MANAGER, s.task_manager)));
                        let (owner, left, top) = (screen.hwnd, screen.rect.left, screen.rect.top);
                        match crate::menu::show(self.menu_ctx(), owner, left + x, top + y, &items) {
                            Some(TASK_MANAGER) => self.perform(Action::TaskManager),
                            // The app icons and the app's name trade places
                            // along the bar, on any edge.
                            Some(SWAP) => {
                                self.save_config(|c| {
                                    kromashell_config::swap_apps_and_name(&mut c.bar.entries);
                                });
                            }
                            // Any program or shortcut (a game's launcher):
                            // it joins the bar's pins, at the end.
                            Some(PIN_SHORTCUT) => {
                                if let Some(path) = crate::picker::program(
                                    owner,
                                    strings::word("pin_shortcut_title"),
                                ) {
                                    self.pin_path(&path);
                                }
                            }
                            _ => {}
                        }
                        self.mark_all_dirty();
                        return;
                    }
                }
            }
        };
        let pinned = self
            .win
            .pins
            .iter()
            .any(|p| p.id.eq_ignore_ascii_case(&app_id) || p.owns(&app_id));
        let s = strings::text();
        if from_launcher {
            // The Start menu's menu: Windows' own commands for the app,
            // with ours above them (run as administrator, pin).
            use crate::menu::{Entry, ShellChoice, ShellTarget};
            const RUN_AS_ADMIN: u32 = 4;
            let mut ours = vec![Entry::Item(
                PIN,
                if pinned {
                    s.unpin_from_bar.to_string()
                } else {
                    s.pin_to_bar.to_string()
                },
            )];
            // `runas` works on a file: packaged (Store) apps have none behind
            // their id, so the entry would only fail.
            if can_run_as_admin(&app_id) {
                ours.push(Entry::Item(RUN_AS_ADMIN, s.run_as_admin.to_string()));
            }
            for (id, label) in self.folder_entries(&app_id) {
                ours.push(Entry::Item(id, label));
            }
            let (owner, left, top) = (screen.hwnd, screen.rect.left, screen.rect.top);
            let chosen = crate::menu::show_shell(
                self.menu_ctx(),
                owner,
                left + x,
                top + y,
                &ShellTarget::Item(&app_id),
                &ours,
                false,
            );
            match chosen {
                ShellChoice::Ours(RUN_AS_ADMIN) => self.perform(Action::LaunchAsAdmin(app_id)),
                ShellChoice::Ours(PIN) => self.perform(Action::TogglePin(app_id)),
                ShellChoice::Ours(n) if n >= FOLDER_ITEMS => {
                    self.toggle_in_folder((n - FOLDER_ITEMS) as usize, &app_id);
                }
                _ => {}
            }
            self.mark_all_dirty();
            return;
        }
        let mut items: Vec<crate::menu::Item> = vec![Some((
            PIN,
            if pinned {
                s.unpin_from_bar
            } else {
                s.pin_to_bar
            },
        ))];
        if !windows.is_empty() || !elsewhere.is_empty() {
            items.push(Some((NEW, s.new_window)));
        }
        // To the other monitors, or here from them.
        let here = screen.monitor;
        let others: Vec<(u32, isize, String)> = self
            .state
            .monitors
            .iter()
            .filter(|(monitor, _)| *monitor != here)
            .map(|&(monitor, n)| {
                let label = strings::word("move_to_monitor").replace("{}", &n.to_string());
                (
                    MONITOR_ITEMS + n.min(FOLDER_ITEMS - MONITOR_ITEMS - 1),
                    monitor,
                    label,
                )
            })
            .collect();
        if !windows.is_empty() && !others.is_empty() {
            items.push(None);
            items.extend(
                others
                    .iter()
                    .map(|(id, _, label)| Some((*id, label.as_str()))),
            );
        }
        if !elsewhere.is_empty() {
            items.push(None);
            items.push(Some((BRING, strings::word("bring_here"))));
        }
        if !windows.is_empty() {
            items.push(None);
            items.push(Some((
                CLOSE,
                if windows.len() > 1 {
                    s.close_windows
                } else {
                    s.close_window
                },
            )));
            items.push(Some((END, strings::word("end_task"))));
        }
        let folder_entries = self.folder_entries(&app_id);
        if !folder_entries.is_empty() {
            items.push(None);
            items.extend(
                folder_entries
                    .iter()
                    .map(|(id, label)| Some((*id, label.as_str()))),
            );
        }
        let (owner, left, top) = (screen.hwnd, screen.rect.left, screen.rect.top);
        let chosen = crate::menu::show(self.menu_ctx(), owner, left + x, top + y, &items);
        match chosen {
            Some(PIN) => self.perform(Action::TogglePin(app_id)),
            Some(n) if n >= FOLDER_ITEMS => {
                self.toggle_in_folder((n - FOLDER_ITEMS) as usize, &app_id);
            }
            Some(BRING) => self.perform(Action::MoveWindows {
                windows: elsewhere,
                monitor: here,
            }),
            Some(n) if n >= MONITOR_ITEMS => {
                if let Some(&(_, monitor, _)) = others.iter().find(|(id, _, _)| *id == n) {
                    self.perform(Action::MoveWindows { windows, monitor });
                }
            }
            Some(NEW) => self.perform(Action::Launch(app_id)),
            Some(CLOSE) => shell_launcher::close(&windows),
            Some(END) => self.end_task(&app_id, &windows),
            _ => {}
        }
        self.mark_all_dirty();
    }

    /// Ends an app that does not close, once the user agrees: what was not
    /// saved is lost.
    pub(in crate::app) fn end_task(&mut self, app_id: &str, windows: &[isize]) {
        let title = match self.state.icons.name(app_id) {
            Some(name) => format!("{}: {name}", strings::word("end_task")),
            None => strings::word("end_task").to_string(),
        };
        if !confirm(&title, strings::word("end_task_body")) {
            return;
        }
        if !shell_launcher::end(windows) {
            self.tell(
                crate::modules::notice::Kind::Failed,
                strings::word("end_task_failed"),
                strings::word("end_task_failed_body"),
            );
        }
    }

    /// The menu of an app in the background apps bubble: bring it forward,
    /// show its program in its folder, or close it.
    pub(in crate::app) fn tray_menu(&mut self, i: usize, path: &str, x: i32, y: i32) {
        use crate::menu::Entry;
        let word = crate::strings::word;
        let mut entries = vec![Entry::Icon(1, word("open").into(), crate::icons::APPS)];
        // The app's own tray menu, when its icon reached the shell.
        if crate::tray_host::has_icon(path) {
            entries.push(Entry::Icon(
                4,
                word("app_menu").into(),
                crate::icons::SETTINGS,
            ));
        }
        entries.extend([
            Entry::Icon(2, word("reveal").into(), crate::icons::FOLDER),
            Entry::Separator,
            Entry::Icon(3, strings::text().tray_close.into(), crate::icons::CLOSE),
        ]);
        let screen = &self.screens[i];
        let (owner, left, top) = (screen.hwnd, screen.rect.left, screen.rect.top);
        let chosen = crate::menu::show_entries(self.menu_ctx(), owner, left + x, top + y, &entries);
        match chosen {
            Some(1) => self.perform(Action::OpenTrayApp(path.to_string())),
            Some(2) => kromashell_shell::desktop_items::reveal(std::path::Path::new(path)),
            Some(3) => self.perform(Action::CloseTrayApp(path.to_string())),
            Some(4) => {
                crate::tray_host::click(path, crate::tray_host::Click::Menu);
            }
            _ => {}
        }
        self.mark_all_dirty();
    }

    /// What menus need to draw themselves.
    pub(in crate::app) fn menu_ctx(&self) -> crate::menu::Ctx<'_> {
        crate::menu::Ctx {
            gpu: &self.gpu,
            palette: self.theme.palette,
            glass: crate::ui::glass(&self.config, &self.theme.palette)
                .map(|(_, c)| (self.config.theme.glass_tint, c)),
            moving: crate::ui::desktop_moves(&self.config, &self.state),
            rounding: self.config.appearance.rounding.scale,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinnable_path_accepts_only_launchable_extensions() {
        assert!(pinnable_path(r"C:\Tools\app.EXE"));
        assert!(pinnable_path(r"C:\Links\app.lnk"));
        assert!(pinnable_path(r"C:\Links\site.url"));
        assert!(pinnable_path(r"C:\Scripts\run.cmd"));
        assert!(pinnable_path(r"C:\Scripts\run.bat"));
        assert!(!pinnable_path(r"C:\Docs\notes.txt"));
    }

    #[test]
    fn lands_filters_virtual_shell_items_and_non_launchables() {
        assert!(lands(BarDrop::Pins, r"C:\Tools\app.exe"));
        assert!(!lands(BarDrop::Pins, r"C:\Docs\notes.txt"));
        assert!(lands(BarDrop::Folder(0), r"C:\Docs\notes.txt"));
        assert!(!lands(BarDrop::Folder(0), "::recycle"));
    }
}
