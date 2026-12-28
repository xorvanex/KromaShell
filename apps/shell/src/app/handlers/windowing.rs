use crate::app::App;
use crate::app::workers::Work;
use crate::app::workers::wake;
use crate::bluetooth;
use crate::media;
use crate::render::paint;
use crate::state::ActiveWindow;
use crate::state::Clock;
use crate::state::DesktopApp;
use kromashell_shell::desktops;
use kromashell_shell::launcher as shell_launcher;
use kromashell_shell::status::AudioWatch;
use kromashell_shell::system;
use kromashell_shell::tracker;
use std::thread;
use std::time::Instant;
use windows::Win32::Foundation::HWND;
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Threading::AttachThreadInput;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_CAPITAL;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_NUMLOCK;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;

/// Whether a mouse button is down (its real state).
pub(in crate::app) fn mouse_button_held() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    // SAFETY: Reads key states.
    [VK_LBUTTON, VK_RBUTTON]
        .into_iter()
        .any(|key| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0)
}

/// Whether the window at `point` (screen pixels) is an app's: not the
/// shell's, the desktop or the hidden taskbar.
pub(in crate::app) fn belongs_to_an_app(point: POINT) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        GA_ROOT, GetAncestor, GetClassNameW, WindowFromPoint,
    };
    // SAFETY: Read-only queries into a bounded local buffer.
    unsafe {
        let window = GetAncestor(WindowFromPoint(point), GA_ROOT);
        if window.0.is_null() {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        if pid == std::process::id() {
            return false;
        }
        let mut name = [0u16; 64];
        let len = GetClassNameW(window, &mut name).max(0) as usize;
        let class = String::from_utf16_lossy(&name[..len]);
        !matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        )
    }
}

/// Moves the pointer to `point` (screen pixels) and clicks there.
pub(in crate::app) fn click_at(point: POINT) {
    use windows::Win32::UI::{
        Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN,
            MOUSEEVENTF_LEFTUP, MOUSEINPUT, SendInput,
        },
        WindowsAndMessaging::SetCursorPos,
    };
    let button = |flags: MOUSE_EVENT_FLAGS| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    // SAFETY: Moves our own pointer; the array lives for the call.
    unsafe {
        let _ = SetCursorPos(point.x, point.y);
        SendInput(
            &[button(MOUSEEVENTF_LEFTDOWN), button(MOUSEEVENTF_LEFTUP)],
            size_of::<INPUT>() as i32,
        );
    }
}

/// Gives `hwnd` the keyboard even though another app is in front: Windows
/// only lets the foreground thread do that, so borrow its input state.
pub(crate) fn take_focus(hwnd: HWND) {
    // SAFETY: Thread attachment is undone before returning.
    unsafe {
        let front = GetForegroundWindow();
        let front_thread = GetWindowThreadProcessId(front, None);
        let me = GetCurrentThreadId();
        let ask = || {
            let _ = SetForegroundWindow(hwnd);
            if GetForegroundWindow() != hwnd {
                // Refused (the bare desktop in front does it): asked again as
                // the program behind the last input.
                shell_launcher::claim_input();
                let _ = SetForegroundWindow(hwnd);
            }
        };
        // A game's input is not borrowed unless there is no other way:
        // sharing it mixes its hidden pointer with ours, and the pointer
        // could stay on screen when going back to it.
        let game = full_screen_app();
        if game {
            ask();
        }
        let attached = front_thread != 0
            && front_thread != me
            && GetForegroundWindow() != hwnd
            && AttachThreadInput(me, front_thread, true).as_bool();
        if GetForegroundWindow() != hwnd {
            ask();
        }
        // Refused again, the focus would be lost at once, and what was just
        // opened would close with it.
        if GetForegroundWindow() == hwnd {
            let _ = SetFocus(Some(hwnd));
        }
        if attached {
            let _ = AttachThreadInput(me, front_thread, false);
        }
    }
}

/// Whether a panel of Windows (Start, search, notifications) is in front.
pub(in crate::app) fn windows_panel_in_front() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;
    let mut class = [0u16; 64];
    // SAFETY: Read-only queries on the window in front.
    let len = unsafe { GetClassNameW(GetForegroundWindow(), &mut class) };
    String::from_utf16_lossy(&class[..len.max(0) as usize]) == "Windows.UI.Core.CoreWindow"
}

/// Whether Windows' Start menu is open. Start keeps its search box in
/// front, which is also what Win+S shows on its own: only Windows knows
/// which of the two it is.
pub(in crate::app) fn start_menu_open() -> bool {
    use windows::Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::Shell::{AppVisibility, IAppVisibility},
    };
    // SAFETY: A read-only query; this thread has COM.
    unsafe {
        CoCreateInstance::<_, IAppVisibility>(&AppVisibility, None, CLSCTX_INPROC_SERVER)
            .and_then(|apps| apps.IsLauncherVisible())
            .is_ok_and(|shown| shown.as_bool())
    }
}

/// Whether a full-screen app (a game, a presentation) is in front: the
/// screen then shows it, not the wallpaper behind the card.
pub(in crate::app) fn full_screen_app() -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows::Win32::UI::Shell::{
        QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowRect,
    };
    // SAFETY: plain queries; the monitor info is filled by Windows.
    unsafe {
        // Exclusive full screen and presentations are reported...
        if matches!(
            SHQueryUserNotificationState(),
            Ok(QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE)
        ) {
            return true;
        }
        // ...but borderless full screen is not: a foreground window that
        // covers its monitor whole, and is not the desktop, the bar or one
        // of ours, counts as one.
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        let mut class = [0u16; 64];
        let len = GetClassNameW(hwnd, &mut class).max(0) as usize;
        let class = String::from_utf16_lossy(&class[..len]);
        if matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "KromaShell"
        ) {
            return false;
        }
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_err() {
            return false;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return false;
        }
        let m = info.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

impl App {
    pub(in crate::app) fn refresh_all(&mut self) {
        self.state.clock = Clock::now();
        self.state.battery = system::battery();
        self.state.network = Some(kromashell_shell::status::network());
        self.state.bluetooth = self
            .playback
            .bluetooth
            .as_ref()
            .map(bluetooth::Monitor::is_on);
        self.state.volume = self.playback.audio.as_mut().and_then(AudioWatch::volume);
        self.state.media = self
            .playback
            .media
            .as_ref()
            .and_then(media::Watch::snapshot);
        self.update_ambient();
        self.refresh_keyboard();
        self.refresh_lock_keys();
        self.refresh_desktops();
        self.refresh_active();
    }

    pub(in crate::app) fn refresh_lock_keys(&mut self) {
        // SAFETY: Read-only key state.
        unsafe {
            self.state.caps_lock = GetKeyState(i32::from(VK_CAPITAL.0)) & 1 != 0;
            self.state.num_lock = GetKeyState(i32::from(VK_NUMLOCK.0)) & 1 != 0;
        }
    }

    pub(in crate::app) fn refresh_desktops(&mut self) {
        self.state.desktops = desktops::read();
        let count = self.state.desktops.list.len();
        let mut apps: Vec<Vec<DesktopApp>> = vec![Vec::new(); count];
        for window in self.win.tracker.list_with_workspaces(true) {
            if tracker::is_empty_frame(window.hwnd)
                && self
                    .win
                    .window_desktops
                    .as_ref()
                    .is_none_or(|d| d.is_on_current(window.hwnd))
            {
                continue;
            }
            let index = self
                .win
                .window_desktops
                .as_ref()
                .and_then(|d| d.desktop_of(window.hwnd))
                .and_then(|id| self.state.desktops.list.iter().position(|d| d.id == id))
                .unwrap_or(self.state.desktops.current);
            let Some(list) = apps.get_mut(index) else {
                continue;
            };
            match list.iter_mut().find(|app| app.app_id == window.app_id) {
                Some(app) => app.windows.push(window.hwnd),
                None => list.push(DesktopApp {
                    app_id: window.app_id.clone(),
                    windows: vec![window.hwnd],
                    ..Default::default()
                }),
            }
        }
        // Stable order: apps (and each app's windows) where they first
        // appeared; switching between them never reshuffles the bar.
        let mut alive_apps = std::collections::HashSet::new();
        let mut alive_windows = std::collections::HashSet::new();
        for list in &mut apps {
            for app in list.iter_mut() {
                alive_apps.insert(app.app_id.clone());
                for &hwnd in &app.windows {
                    alive_windows.insert(hwnd);
                    if !self.win.window_seen.contains_key(&hwnd) {
                        self.win.seen_counter += 1;
                        self.win.window_seen.insert(hwnd, self.win.seen_counter);
                    }
                }
                if !self.win.first_seen.contains_key(&app.app_id) {
                    self.win.seen_counter += 1;
                    self.win
                        .first_seen
                        .insert(app.app_id.clone(), self.win.seen_counter);
                }
                app.windows.sort_by_key(|hwnd| {
                    self.win.window_seen.get(hwnd).copied().unwrap_or(u64::MAX)
                });
            }
            list.sort_by_key(|app| {
                self.win
                    .first_seen
                    .get(&app.app_id)
                    .copied()
                    .unwrap_or(u64::MAX)
            });
        }
        // Forget what closed, so an app reopened later goes to the end.
        self.win.first_seen.retain(|id, _| alive_apps.contains(id));
        self.win
            .window_seen
            .retain(|hwnd, _| alive_windows.contains(hwnd));
        // The taskbar's pins lead the current desktop, open or not, as on
        // Windows' taskbar; the other open apps follow.
        if let Some(list) = apps.get_mut(self.state.desktops.current) {
            let mut front: Vec<DesktopApp> = Vec::new();
            for pin in &self.win.pins {
                match list.iter().position(|app| pin.owns(&app.app_id)) {
                    Some(i) => front.push(DesktopApp {
                        pinned: true,
                        ..list.remove(i)
                    }),
                    None => front.push(DesktopApp {
                        app_id: pin.id.clone(),
                        pinned: true,
                        ..Default::default()
                    }),
                }
            }
            front.append(list);
            *list = front;
        }
        for list in &apps {
            for app in list {
                let _ = self.state.icons.get(&app.app_id);
            }
        }
        if let Some((desktop, windows)) = self.input.pending_activation.take() {
            if self.state.desktops.current == desktop {
                shell_launcher::activate(&windows);
            } else {
                self.input.pending_activation = Some((desktop, windows));
            }
        }
        self.state.desktop_apps = apps;
        self.state.window_monitors = self.window_monitors();
        self.sync_window_panels();
        self.mark_all_dirty();
    }

    /// The monitor each app window is on now. A minimized one is on none: it
    /// stays where it was last seen, or where it will come back.
    pub(in crate::app) fn window_monitors(&self) -> std::collections::HashMap<isize, isize> {
        use windows::Win32::Graphics::Gdi::{
            MONITOR_DEFAULTTONEAREST, MonitorFromRect, MonitorFromWindow,
        };
        let known = |monitor: &isize| self.state.monitors.iter().any(|(m, _)| m == monitor);
        let windows = self.state.desktop_apps.iter().flatten();
        windows
            .flat_map(|app| app.windows.iter().copied())
            .filter_map(|key| {
                let hwnd = HWND(key as *mut _);
                // SAFETY: Read-only queries; a closed window has no monitor.
                let monitor = unsafe {
                    if windows::Win32::UI::WindowsAndMessaging::IsIconic(hwnd).as_bool() {
                        let last = self.state.window_monitors.get(&key).copied();
                        last.filter(known).or_else(|| {
                            let rect = tracker::normal_rect(key)?;
                            Some(MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST).0 as isize)
                        })
                    } else {
                        Some(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST).0 as isize)
                    }
                };
                Some((key, monitor.filter(known)?))
            })
            .collect()
    }

    /// Keeps each open windows panel in step with the app's windows: a
    /// closed window leaves its list, and the panel closes with the app's
    /// last window. Pictures of windows that closed are dropped.
    pub(in crate::app) fn sync_window_panels(&mut self) {
        let now = Instant::now();
        let scale = self.config.appearance.anim();
        let state = &self.state;
        let config = &self.config;
        let find = |app_id: &str, monitor: isize| {
            state
                .bar_apps(config, monitor)
                .into_iter()
                .flatten()
                .find(|app| app.app_id == app_id && !app.windows.is_empty())
        };
        for screen in &mut self.screens {
            let Some((rect, shown)) = screen.window_app.clone() else {
                continue;
            };
            match find(&shown.app_id, screen.monitor) {
                Some(app) => {
                    if app.windows != shown.windows {
                        screen.window_app = Some((rect, app));
                        screen.dirty = true;
                    }
                }
                None => {
                    screen.windows.set(false, scale, now);
                    screen.dirty = true;
                }
            }
        }
        let alive: std::collections::HashSet<isize> = self
            .state
            .desktop_apps
            .iter()
            .flatten()
            .flat_map(|app| app.windows.iter().copied())
            .collect();
        self.state.previews.retain(|hwnd, (key, _)| {
            let keep = alive.contains(hwnd);
            if !keep {
                paint::forget_image(*key);
            }
            keep
        });
    }

    pub(in crate::app) fn refresh_active(&mut self) {
        let foreground = tracker::foreground_window();
        let own = self.screens.iter().any(|s| s.id() == foreground)
            || foreground == self.control.0 as isize;
        if own {
            return;
        }
        // Straight from the window: one just opened may not be listed yet.
        // SAFETY: Read-only queries on the window in front.
        let tool = unsafe {
            use windows::Win32::UI::WindowsAndMessaging::{
                GWL_EXSTYLE, GetWindowLongW, WS_EX_TOOLWINDOW,
            };
            GetWindowLongW(HWND(foreground as *mut _), GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0
        };
        if !tool && !windows_panel_in_front() && !tracker::title(foreground).is_empty() {
            self.input.last_app = foreground;
        }
        let tracked = self
            .win
            .tracker
            .list()
            .into_iter()
            .find(|w| w.hwnd == foreground);
        self.state.active = tracked.map(|w| ActiveWindow {
            hwnd: w.hwnd,
            title: tracker::title(w.hwnd),
            app_id: w.app_id,
        });
        if let Some(active) = &self.state.active {
            let _ = self.state.icons.get(&active.app_id);
        }
        for screen in &mut self.screens {
            let fullscreen = tracker::foreground_is_fullscreen(screen.rect);
            screen.set_fullscreen(fullscreen, self.config.appearance.anim(), Instant::now());
        }
        self.see_maximized();
        self.mark_all_dirty();
    }

    /// Which screens have a maximized window: the frame covers its square
    /// corners.
    pub(in crate::app) fn see_maximized(&mut self) {
        use windows::Win32::{
            Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow},
            UI::WindowsAndMessaging::IsZoomed,
        };
        let monitors: Vec<isize> = self
            .win
            .tracker
            .list()
            .into_iter()
            .filter(|w| !w.minimized)
            .map(|w| HWND(w.hwnd as *mut _))
            // SAFETY: Read-only queries; a closed window answers no.
            .filter(|&w| unsafe { IsZoomed(w) }.as_bool())
            .map(|w| unsafe { MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) }.0 as isize)
            .collect();
        let mut changed = false;
        for screen in &mut self.screens {
            let filled = monitors.contains(&screen.monitor);
            if screen.filled != filled {
                screen.filled = filled;
                screen.dirty = true;
                changed |= filled;
            }
        }
        if changed {
            self.look_at_corners();
        }
    }

    /// Reads, off the UI thread, the colours beside the corners of the hole
    /// where a maximized window fills it. Over a moving wallpaper they stand
    /// for the picture there is none of, where the window's square corners
    /// are covered.
    pub(in crate::app) fn look_at_corners(&self) {
        if crate::ui::still_wallpaper(&self.config, &self.state) {
            return;
        }
        let holes: Vec<(isize, [i32; 4])> = self
            .screens
            .iter()
            .filter(|s| s.filled && s.scene.inner.w > 0.0 && !self.config.bar.frameless())
            .map(|s| {
                let hole = s.scene.inner.scale(s.scale);
                let (x, y) = (s.rect.left as f32, s.rect.top as f32);
                let edges = [x + hole.x, y + hole.y, x + hole.right(), y + hole.bottom()];
                (s.monitor, edges.map(|v| v.round() as i32))
            })
            .collect();
        if holes.is_empty() || full_screen_app() {
            return;
        }
        let tx = self.workers.work_tx.clone();
        let control = self.control.0 as isize;
        let _ = thread::Builder::new()
            .name("corners".into())
            .spawn(move || {
                let read = holes
                    .into_iter()
                    .map(|(monitor, [left, top, right, bottom])| {
                        let colours = [
                            (left, top, -1, -1),
                            (right, top, 1, -1),
                            (left, bottom, -1, 1),
                            (right, bottom, 1, 1),
                        ]
                        .map(|(x, y, dx, dy)| {
                            // On the frame: past the corner, and along each side.
                            let places = [
                                (x + dx * 3, y + dy * 3),
                                (x + dx * 3, y - dy * 8),
                                (x - dx * 8, y + dy * 3),
                            ];
                            kromashell_shell::wallpaper::colour_at(&places)
                                .map_or([0.0; 4], |[r, g, b]| [r, g, b, 1.0])
                        });
                        (monitor, colours)
                    })
                    .collect();
                let _ = tx.send(Work::Corners(read));
                wake(control);
            });
    }

    /// The screen under the pointer, else the first.
    pub(in crate::app) fn pointer_screen(&self) -> Option<usize> {
        let mut point = POINT::default();
        // SAFETY: Out-pointer is a valid local.
        if unsafe { GetCursorPos(&mut point) }.is_ok()
            && let Some(i) = self.screens.iter().position(|s| {
                point.x >= s.rect.left
                    && point.x < s.rect.right
                    && point.y >= s.rect.top
                    && point.y < s.rect.bottom
            })
        {
            return Some(i);
        }
        (!self.screens.is_empty()).then_some(0)
    }

    pub(in crate::app) fn screen_index(&self, hwnd: isize) -> Option<usize> {
        self.screens.iter().position(|s| s.id() == hwnd)
    }
}
