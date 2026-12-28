use crate::actions::Action;
use crate::app::APP_KEY_STARTING;
use crate::app::App;
use crate::app::KEYBOARD_SHOWN;
use crate::app::START_GRACE;
use crate::app::TIMER_KEYBOARD;
use crate::app::TIMER_LANGUAGE;
use crate::app::TIMER_START;
use crate::app::handlers::windowing::start_menu_open;
use crate::app::handlers::windowing::take_focus;
use crate::app::handlers::windowing::windows_panel_in_front;
use crate::events::Event;
use crate::hotkeys;
use crate::strings;
use kromashell_shell::desktops;
use kromashell_shell::launcher as shell_launcher;
use kromashell_shell::tracker;
use std::time::Duration;
use std::time::Instant;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::KillTimer;
use windows::Win32::UI::WindowsAndMessaging::SetTimer;

/// Whether `app_id` was started by Win+number a moment ago and may still be
/// on its way: `last` is the last one started and when.
pub(in crate::app) fn starting(
    last: Option<&(String, Instant)>,
    app_id: &str,
    now: Instant,
) -> bool {
    last.is_some_and(|(id, at)| {
        id == app_id && now.saturating_duration_since(*at) < APP_KEY_STARTING
    })
}

/// What in the bar opens a bubble while the pointer rests on it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum BarSpot {
    Tray,
    Power,
    App,
    Folder,
}

/// Whether `runas` can work on this app id: it needs a file behind it, and
/// packaged (Store) apps have none.
pub(in crate::app) fn can_run_as_admin(id: &str) -> bool {
    id.contains(":\\")
}

impl App {
    /// A command's shortcut: it runs, or the launcher opens on it when it
    /// asks for something more.
    pub(in crate::app) fn run_shortcut(&mut self, place: usize) {
        use crate::modules::launcher::{Kind, by_id};
        let Some((id, _)) = self.input.shortcuts.get(place).cloned() else {
            return;
        };
        // Straight to the next language, as Win+Space does.
        if id == "keyboard" {
            return self.handle(Event::LanguageKey(1));
        }
        let Some(item) = by_id(&id, &self.config) else {
            return;
        };
        match item.kind {
            Kind::Complete(command) => {
                // Pressed again, it closes what it opened.
                let typed = format!("{}{command}", self.config.launcher.action_prefix);
                if self.screens.iter().any(|s| s.launcher.wanted) && self.launcher.query == typed {
                    self.toggle_launcher();
                } else {
                    self.open_launcher_at(&command);
                }
            }
            Kind::Run(action) => self.perform(action),
            Kind::App(_) | Kind::Calc(_) => {}
        }
    }

    pub(in crate::app) fn open_keyboard_drawer(&mut self, index: usize, launcher: bool) {
        self.wall.target = None;
        self.close_keyboard_languages();
        let now = Instant::now();
        let scale = self.config.appearance.anim();
        for (i, screen) in self.screens.iter_mut().enumerate() {
            if i != index {
                screen.launcher.set(false, scale, now);
                screen.session.set(false, scale, now);
                screen.battery.set(false, scale, now);
                screen.inbox.set(false, scale, now);
                screen
                    .dash_state
                    .select(crate::modules::dashboard::Page::Dashboard, now);
                screen.set_activatable(false);
            }
        }
        let screen = &mut self.screens[index];
        if launcher {
            screen.session.set(false, scale, now);
            screen.battery.set(false, scale, now);
            screen.inbox.set(false, scale, now);
            screen
                .dash_state
                .select(crate::modules::dashboard::Page::Dashboard, now);
            // The dashboard hangs from the top; on short screens the two
            // would meet in the middle, so only one shows.
            screen.dashboard.set(false, scale, now);
            screen.dashboard_pinned = false;
            screen.launcher.set(true, scale, now);
            self.launcher.clear();
            self.launcher.refresh(&self.state.apps, &self.config);
            for item in
                self.launcher.items.iter().take(
                    crate::modules::launcher::GRID_COLUMNS * crate::modules::launcher::GRID_ROWS,
                )
            {
                if let crate::modules::launcher::Kind::App(id) = &item.kind {
                    let _ = self.state.icons.get(id);
                }
            }
        } else {
            screen.launcher.set(false, scale, now);
            // The other panels on that side make way for it.
            screen.wifi.set(false, scale, now);
            screen.bluetooth.set(false, scale, now);
            screen.battery.set(false, scale, now);
            screen.inbox.set(false, scale, now);
            screen.mixer.set(false, scale, now);
            screen.session.set(true, scale, now);
            screen.session_pinned = true;
            self.session.focused = None;
        }
        screen.set_activatable(true);
        screen.dirty = true;
        let hwnd = screen.hwnd;
        let id = screen.id();
        let front = tracker::foreground_window();
        if !self.screens.iter().any(|s| s.id() == front) {
            self.input.previous_front = front;
        }
        self.input.keyboard = Some(id);
        take_focus(hwnd);
    }

    pub(in crate::app) fn close_keyboard_drawers(&mut self) {
        let now = Instant::now();
        let scale = self.config.appearance.anim();
        self.close_keyboard_languages();
        // The Wi-Fi panel forgets what was typed in it.
        self.state.wifi.password.clear();
        self.state.wifi.selected = None;
        self.state.wifi.reveal = false;
        self.state.bt_panel.selected = None;
        self.state.bt_panel.problem = None;
        for screen in &mut self.screens {
            screen.launcher.set(false, scale, now);
            screen.session.set(false, scale, now);
            screen.session_pinned = false;
            screen.wifi.set(false, scale, now);
            screen.bluetooth.set(false, scale, now);
            screen.battery.set(false, scale, now);
            screen.inbox.set(false, scale, now);
            screen
                .dash_state
                .select(crate::modules::dashboard::Page::Dashboard, now);
            screen.set_activatable(false);
            screen.dirty = true;
        }
        self.input.keyboard = None;
    }

    /// Gives the keyboard back to the app a panel of the shell took it from.
    pub(in crate::app) fn return_focus(&mut self) {
        let front = tracker::foreground_window();
        let app = HWND(self.input.previous_front as *mut _);
        // SAFETY: A read-only query; a window that is gone reads as false.
        let minimized = unsafe { windows::Win32::UI::WindowsAndMessaging::IsIconic(app) }.as_bool();
        if !minimized && !app.is_invalid() && self.screens.iter().any(|s| s.id() == front) {
            shell_launcher::activate(&[self.input.previous_front]);
        }
    }

    pub(in crate::app) fn update_language_key(&self) {
        hotkeys::set_language_key(
            self.config.keyboard_switcher() && self.state.keyboard.layouts.len() > 1,
        );
    }

    /// The layouts installed and the one the window in front uses.
    pub(in crate::app) fn refresh_keyboard(&mut self) {
        use kromashell_shell::keyboard;
        let installed = keyboard::installed();
        let known = self.state.keyboard.layouts.iter().map(|l| l.handle);
        let mut changed = !known.eq(installed);
        if changed {
            self.state.keyboard.layouts = keyboard::layouts(strings::word("keyboard_title"));
            self.update_language_key();
        }
        // One just asked for shows at once; the app takes it a moment later.
        // Console windows do not tell theirs (zero).
        if self.input.language_asked.is_none()
            && let Some(layout) = keyboard::Context::current().map(|c| c.layout)
            && layout != 0
            && let layout = self.state.keyboard.installed(layout)
            && layout != self.state.keyboard.current
        {
            self.state.keyboard.current = layout;
            changed = true;
        }
        let keyboard = &self.state.keyboard;
        self.launcher.layout = keyboard.current;
        if changed {
            self.launcher.layouts = keyboard
                .layouts
                .iter()
                .map(|l| (l.handle, l.name.clone()))
                .collect();
            self.mark_all_dirty();
        }
    }

    /// Opens the keyboard languages on the pointer's screen, or closes them.
    /// They never take the focus: the window in front is the one that
    /// changes language.
    pub(in crate::app) fn toggle_keyboard(&mut self) {
        if self.screens.iter().any(|s| s.keyboard.wanted) {
            self.close_keyboard_languages();
            return;
        }
        self.close_keyboard_drawers();
        self.return_focus();
        self.refresh_keyboard();
        self.show_keyboard_languages(KEYBOARD_SHOWN);
    }

    /// Shows the languages for `time`, and on while the pointer is there.
    pub(in crate::app) fn show_keyboard_languages(&mut self, time: Duration) {
        let Some(i) = self.pointer_screen() else {
            return;
        };
        let (scale, now) = (self.config.appearance.anim(), Instant::now());
        for (n, screen) in self.screens.iter_mut().enumerate() {
            // Not over a panel of the same side; the bar's letters tell.
            let busy = screen.wifi.wanted
                || screen.bluetooth.wanted
                || screen.battery.wanted
                || screen.inbox.wanted
                || screen.session_pinned;
            let show = n == i && !screen.is_fullscreen && !busy;
            screen.keyboard.set(show, scale, now);
            screen.keyboard_until = show.then_some(now + time);
            screen.dirty = true;
        }
        self.keyboard_timer(time);
    }

    pub(in crate::app) fn close_keyboard_languages(&mut self) {
        let (scale, now) = (self.config.appearance.anim(), Instant::now());
        for screen in &mut self.screens {
            if screen.keyboard.wanted {
                screen.keyboard.set(false, scale, now);
                screen.keyboard_until = None;
                screen.dirty = true;
            }
        }
    }

    pub(in crate::app) fn keyboard_timer(&self, time: Duration) {
        // SAFETY: One-shot timer on our window.
        unsafe {
            SetTimer(
                Some(self.control),
                TIMER_KEYBOARD,
                time.as_millis() as u32 + 20,
                None,
            );
        }
    }

    /// Asks the window in front to type with the installed layout `layout`.
    pub(in crate::app) fn set_keyboard(&mut self, layout: isize) {
        let Some(context) = kromashell_shell::keyboard::Context::current() else {
            return;
        };
        // Programs running as administrator refuse: the timer sees it.
        let _ = context.request(layout);
        self.input.language_asked = Some((context, layout));
        self.state.keyboard.current = layout;
        self.mark_all_dirty();
        // SAFETY: One-shot timer on our window.
        unsafe {
            SetTimer(Some(self.control), TIMER_LANGUAGE, 180, None);
        }
    }

    /// A moment after asking: a window that did not change language gets it
    /// through the session, from the shell's own window, and the focus back.
    pub(in crate::app) fn check_language(&mut self) {
        let Some((context, layout)) = self.input.language_asked.take() else {
            return;
        };
        let now = context.layout_now();
        let front = tracker::foreground_window();
        if self.state.keyboard.installed(now) != layout
            && now != 0
            && front == context.window()
            && let Some(i) = self.pointer_screen()
        {
            self.screens[i].set_activatable(true);
            take_focus(self.screens[i].hwnd);
            if let Err(error) = kromashell_shell::keyboard::activate_session(layout) {
                kromashell_shell::log::line(&format!("keyboard language: {error}"));
            }
            shell_launcher::activate(&[front]);
            self.screens[i].set_activatable(false);
        }
        self.refresh_keyboard();
    }

    /// Windows' Start menu came up although the Windows key opens the
    /// launcher: with a program running as administrator in front (Task
    /// Manager, an installer) Windows keeps the keys from the shell. The
    /// launcher takes its place; Start closes as it loses the focus.
    pub(in crate::app) fn replace_start_menu(&mut self) {
        // SAFETY: One-shot timer on our window.
        unsafe {
            let _ = KillTimer(Some(self.control), TIMER_START);
        }
        if self.input.start_replaced.is_some() {
            self.hold_launcher_focus();
            return;
        }
        if self.input.start_checks == 0 || !windows_panel_in_front() {
            self.input.start_checks = 0;
            return;
        }
        if !start_menu_open() {
            self.input.start_checks -= 1;
            // SAFETY: As above.
            unsafe {
                SetTimer(Some(self.control), TIMER_START, 40, None);
            }
            return;
        }
        self.input.start_checks = 0;
        if kromashell_shell::start_menu::needs_hiding() {
            kromashell_shell::start_menu::hide();
        }
        if !hotkeys::super_opens_launcher() {
            // Nothing takes its place: it only goes away.
            shell_launcher::press_escape();
            return;
        }
        let Some(i) = self.pointer_screen() else {
            return;
        };
        shell_launcher::claim_input();
        self.input.start_replaced = Some(Instant::now());
        self.open_keyboard_drawer(i, true);
        self.input.previous_front = self.input.last_app;
        self.hold_launcher_focus();
    }

    /// Keeps the keyboard in the launcher while Start closes.
    pub(in crate::app) fn hold_launcher_focus(&mut self) {
        let Some(at) = self.input.start_replaced else {
            return;
        };
        let launcher = self.screens.iter().find(|s| s.launcher.wanted);
        let Some(hwnd) = launcher
            .map(|s| s.hwnd)
            .filter(|_| at.elapsed() < START_GRACE)
        else {
            self.input.start_replaced = None;
            return;
        };
        if tracker::foreground_window() != hwnd.0 as isize {
            // Start is still there: Esc closes it.
            if at.elapsed() > Duration::from_millis(150) && windows_panel_in_front() {
                shell_launcher::press_escape();
            }
            shell_launcher::claim_input();
            take_focus(hwnd);
        }
        // SAFETY: One-shot timer on our window.
        unsafe {
            SetTimer(Some(self.control), TIMER_START, 40, None);
        }
    }

    pub(in crate::app) fn toggle_launcher(&mut self) {
        if !self.config.launcher.enabled {
            return;
        }
        let open = self.screens.iter().any(|s| s.launcher.wanted);
        if open {
            self.close_keyboard_drawers();
            self.return_focus();
        } else if let Some(i) = self.pointer_screen() {
            self.open_keyboard_drawer(i, true);
        }
    }

    /// What the control centre shows of the Wi-Fi, looked at as it opens
    /// unless it is recent.
    pub(in crate::app) fn control_centre_opened(&mut self) {
        if !self.state.wifi.scanning
            && self.state.wifi.joining.is_none()
            && self
                .playback
                .wifi_scanned
                .is_none_or(|at| at.elapsed() > Duration::from_secs(30))
        {
            self.wifi_work(|| None);
        }
    }

    /// Closes every panel, for another to open on screen `index`. One asked
    /// for from the control centre comes out of the same place: it takes
    /// over at once and goes on from where that was, which is returned.
    pub(in crate::app) fn leave_control_centre(&mut self, index: usize) -> f32 {
        let now = Instant::now();
        let before = self.screens[index].session.progress(now).clamp(0.0, 1.0);
        self.close_keyboard_drawers();
        self.screens[index].session.close_now();
        before
    }

    /// The timer, once a second: what is left of it, or its end.
    pub(in crate::app) fn timer_tick(&mut self, now: Instant) {
        if let Some(timer) = self.state.timer {
            if now >= timer.ends {
                self.state.timer = None;
                let minutes = timer.total.as_secs().div_ceil(60);
                self.state.timer_done = Some((now, minutes));
                kromashell_shell::sound::alarm();
                self.remember(
                    crate::data::inbox::Kind::Timer,
                    strings::word("timer_done"),
                    &format!("{minutes} min"),
                );
                self.mark_all_dirty();
            }
            for screen in &mut self.screens {
                screen.dirty |= screen.session.wanted;
            }
        }
        if let Some((at, _)) = self.state.timer_done
            && now.duration_since(at) > Duration::from_secs(60)
        {
            self.state.timer_done = None;
            self.mark_all_dirty();
        }
    }

    pub(in crate::app) fn toggle_session(&mut self) {
        if !self.config.session.enabled {
            return;
        }
        // Opened by the pointer over the power button: the click keeps it.
        let pinned = self
            .screens
            .iter()
            .any(|s| s.session.wanted && s.session_pinned);
        if pinned {
            self.close_keyboard_drawers();
            for screen in &mut self.screens {
                screen.session_dismissed = true;
            }
        } else if let Some(i) = self.pointer_screen() {
            self.open_keyboard_drawer(i, false);
            self.control_centre_opened();
        }
    }

    pub(in crate::app) fn toggle_dashboard(&mut self) {
        if !self.config.dashboard.enabled {
            return;
        }
        let Some(i) = self.pointer_screen() else {
            return;
        };
        let now = Instant::now();
        let scale = self.config.appearance.anim();
        let screen = &mut self.screens[i];
        let open = !screen.dashboard.wanted;
        let launcher_open = screen.launcher.wanted;
        screen.dashboard.set(open, scale, now);
        screen.dashboard_pinned = open;
        screen.dirty = true;
        if open {
            if screen.dash_state.page == crate::modules::dashboard::Page::Dashboard {
                self.state.usage = self.win.sampler.sample();
            }
            // Never both: asking for the dashboard puts the launcher away.
            if launcher_open {
                self.close_keyboard_drawers();
            }
        } else {
            screen
                .dash_state
                .select(crate::modules::dashboard::Page::Dashboard, now);
        }
        self.keep_spectrum();
        self.sync_lyrics();
        if open && self.weather_stale() {
            self.weather_work();
        }
    }

    /// Win+1 … Win+9: that app of the bar, counting the current desktop's as
    /// they show. Opened if it is not; in front already, its next window, or
    /// put away when it has only one. `new`: another window of it.
    pub(in crate::app) fn app_key(&mut self, index: usize, new: bool) {
        let desktop = self.state.desktops.current;
        // With a bar per monitor, the one under the pointer, or the one
        // showing the numbers.
        let monitor = self
            .state
            .numbers_on
            .filter(|_| self.state.app_numbers)
            .or_else(|| self.pointer_screen().map(|i| self.screens[i].monitor));
        let Some(app) = monitor.and_then(|monitor| {
            let mut apps = self.state.bar_apps(&self.config, monitor);
            let list = apps.get_mut(desktop).filter(|list| index < list.len())?;
            Some(list.swap_remove(index))
        }) else {
            return;
        };
        let windows = if app.windows.is_empty() {
            &app.elsewhere
        } else {
            &app.windows
        };
        self.close_keyboard_drawers();
        // Windows lets only who had the last input bring a window forward,
        // and the hook kept this key from everybody.
        shell_launcher::claim_input();
        if new {
            self.perform(Action::Launch(app.app_id));
        } else if windows.is_empty() {
            let now = Instant::now();
            if !starting(self.input.app_key_launch.as_ref(), &app.app_id, now) {
                self.input.app_key_launch = Some((app.app_id.clone(), now));
                self.perform(Action::Launch(app.app_id));
            }
        } else {
            self.activate_app(desktop, windows);
        }
    }

    /// Shows on the bar's apps the number that opens each, or hides them.
    pub(in crate::app) fn show_app_numbers(&mut self, show: bool) {
        if self.state.app_numbers != show {
            self.state.app_numbers = show;
            self.state.numbers_on = (show && self.state.bars_differ(&self.config))
                .then(|| self.pointer_screen().map(|i| self.screens[i].monitor))
                .flatten();
            hotkeys::set_numbers_shown(show);
            self.mark_all_dirty();
        }
    }

    pub(in crate::app) fn activate_app(&mut self, desktop: usize, windows: &[isize]) {
        if windows.is_empty() {
            return;
        }
        if desktop != self.state.desktops.current {
            // Activating a window on another desktop does not always switch
            // there: switch first, then activate when the switch lands.
            self.input.pending_activation = Some((desktop, windows.to_vec()));
            desktops::go_to(desktop);
            return;
        }
        // Just minimized, with nothing else to go to, Windows still calls it
        // the one in front: it has to come back then, not go away again.
        let front = Some(tracker::foreground_window()).filter(|&hwnd| {
            // SAFETY: A read-only query; a window that is gone reads as false.
            !unsafe { windows::Win32::UI::WindowsAndMessaging::IsIconic(HWND(hwnd as *mut _)) }
                .as_bool()
        });
        match windows.iter().position(|&w| Some(w) == front) {
            // In front with one window: minimize, as the taskbar does.
            Some(_) if windows.len() == 1 => shell_launcher::minimize(windows),
            // In front with several: the next one.
            Some(i) => shell_launcher::activate(&[windows[(i + 1) % windows.len()]]),
            None => shell_launcher::activate(windows),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn can_run_as_admin_requires_filesystem_path() {
        assert!(can_run_as_admin(r"C:\Windows\notepad.exe"));
        assert!(!can_run_as_admin(
            "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
        ));
        assert!(!can_run_as_admin(""));
    }
}
