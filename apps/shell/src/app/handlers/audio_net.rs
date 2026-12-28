use crate::actions::Action;
use crate::app::App;
use crate::app::TIMER_OSD;
use crate::app::TIMER_WALLPAPER;
use crate::app::WM_ENGINE_WALLPAPER;
use crate::app::WM_WORKER;
use crate::app::handlers::media::clipboard_text;
use crate::app::handlers::windowing::take_focus;
use crate::app::workers::MixerJob;
use crate::app::workers::Work;
use crate::app::workers::wake;
use crate::screen::Drag;
use crate::ui::Slider;
use kromashell_shell::tracker;
use kromashell_shell::watch::FileWatch;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use std::time::Instant;
use windows::Win32::Foundation::HWND;
use windows::Win32::Foundation::LPARAM;
use windows::Win32::Foundation::WPARAM;
use windows::Win32::System::Com::CoInitializeEx;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_BACK;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_RETURN;
use windows::Win32::UI::WindowsAndMessaging::SetTimer;

/// Whether a click is away from an open panel, and not on the button that
/// closes it by itself (`own`).
pub(in crate::app) fn clicked_outside(
    content: kromashell_core::geom::Rect,
    point: (f32, f32),
    action: Option<&Action>,
    own: &Action,
) -> bool {
    !content.contains(point.0, point.1) && action != Some(own)
}

impl App {
    pub(in crate::app) fn close_battery(&mut self) {
        let now = Instant::now();
        let scale = self.config.appearance.anim();
        for screen in &mut self.screens {
            if screen.battery.wanted {
                screen.battery.set(false, scale, now);
                screen.set_activatable(false);
                screen.dirty = true;
            }
        }
        self.input.keyboard = None;
    }

    pub(in crate::app) fn close_inbox(&mut self) {
        let now = Instant::now();
        let scale = self.config.appearance.anim();
        for screen in &mut self.screens {
            if screen.inbox.wanted {
                screen.inbox.set(false, scale, now);
                screen.set_activatable(false);
                screen.dirty = true;
            }
        }
        self.input.keyboard = None;
    }

    /// Opens the notification centre on the pointer's screen (it takes the
    /// keyboard, for Esc), or closes it.
    pub(in crate::app) fn toggle_inbox(&mut self) {
        if self.screens.iter().any(|s| s.inbox.wanted) {
            self.close_keyboard_drawers();
            return;
        }
        let Some(i) = self.pointer_screen() else {
            return;
        };
        // It opens where the control centre was: never both, not even while
        // one closes.
        let before = self.leave_control_centre(i);
        self.state.inbox.open();
        let (scale, now) = (self.config.appearance.anim(), Instant::now());
        let screen = &mut self.screens[i];
        screen.inbox.set(true, scale, now);
        screen.inbox.open_from(before, scale, now);
        screen.set_activatable(true);
        screen.dirty = true;
        let (hwnd, id) = (screen.hwnd, screen.id());
        let front = tracker::foreground_window();
        if !self.screens.iter().any(|s| s.id() == front) {
            self.input.previous_front = front;
        }
        self.input.keyboard = Some(id);
        take_focus(hwnd);
    }

    /// Keeps what the user was told, for the notification centre.
    pub(in crate::app) fn remember(
        &mut self,
        kind: crate::data::inbox::Kind,
        title: &str,
        body: &str,
    ) {
        let now = crate::data::inbox::now();
        self.state.inbox.push(kind, title, body, now);
        // Already in front of the user.
        if self.screens.iter().any(|s| s.inbox.wanted) {
            self.state.inbox.see();
        }
        self.mark_all_dirty();
    }

    /// Opens the Wi-Fi panel on the pointer's screen (it takes the keyboard,
    /// for passwords), or closes it.
    pub(in crate::app) fn toggle_wifi(&mut self) {
        if self.screens.iter().any(|s| s.wifi.wanted) {
            self.close_keyboard_drawers();
            return;
        }
        let Some(i) = self.pointer_screen() else {
            return;
        };
        let before = self.leave_control_centre(i);
        let (scale, now) = (self.config.appearance.anim(), Instant::now());
        self.state.wifi.problem = None;
        self.state.wifi.asks_password = false;
        let screen = &mut self.screens[i];
        screen.wifi.set(true, scale, now);
        screen.wifi.open_from(before, scale, now);
        screen.set_activatable(true);
        screen.dirty = true;
        let (hwnd, id) = (screen.hwnd, screen.id());
        let front = tracker::foreground_window();
        if !self.screens.iter().any(|s| s.id() == front) {
            self.input.previous_front = front;
        }
        self.input.keyboard = Some(id);
        take_focus(hwnd);
        self.wifi_work(|| None);
    }

    /// Opens the battery panel on the pointer's screen, or closes it.
    pub(in crate::app) fn toggle_battery(&mut self) {
        if self.state.battery.is_none() {
            return;
        }
        if self.screens.iter().any(|s| s.battery.wanted) {
            self.close_keyboard_drawers();
            return;
        }
        let Some(i) = self.pointer_screen() else {
            return;
        };
        // It opens where the control centre was: never both, not even while
        // one closes.
        let before = self.leave_control_centre(i);
        let (scale, now) = (self.config.appearance.anim(), Instant::now());
        let screen = &mut self.screens[i];
        screen.battery.set(true, scale, now);
        screen.battery.open_from(before, scale, now);
        screen.set_activatable(true);
        screen.dirty = true;
        let (hwnd, id) = (screen.hwnd, screen.id());
        let front = tracker::foreground_window();
        if !self.screens.iter().any(|s| s.id() == front) {
            self.input.previous_front = front;
        }
        self.input.keyboard = Some(id);
        take_focus(hwnd);
    }

    /// Opens the Bluetooth panel on the pointer's screen (it takes the
    /// keyboard, for Esc), or closes it. Opening looks for devices nearby.
    pub(in crate::app) fn toggle_bluetooth(&mut self) {
        if self.screens.iter().any(|s| s.bluetooth.wanted) {
            self.close_keyboard_drawers();
            return;
        }
        let Some(i) = self.pointer_screen() else {
            return;
        };
        let before = self.leave_control_centre(i);
        let (scale, now) = (self.config.appearance.anim(), Instant::now());
        let screen = &mut self.screens[i];
        screen.bluetooth.set(true, scale, now);
        screen.bluetooth.open_from(before, scale, now);
        screen.set_activatable(true);
        screen.dirty = true;
        let (hwnd, id) = (screen.hwnd, screen.id());
        let front = tracker::foreground_window();
        if !self.screens.iter().any(|s| s.id() == front) {
            self.input.previous_front = front;
        }
        self.input.keyboard = Some(id);
        take_focus(hwnd);
        self.bluetooth_work(|| None, true);
    }

    /// Runs `job` (a Bluetooth change), then a quick look at the paired
    /// devices, and with `search` a search nearby; off the UI thread.
    pub(in crate::app) fn bluetooth_work(
        &mut self,
        job: impl FnOnce() -> Option<Work> + Send + 'static,
        search: bool,
    ) {
        self.playback.bluetooth_looked = Some(Instant::now());
        if search {
            self.state.bt_panel.searching = true;
        }
        let tx = self.workers.work_tx.clone();
        let control = self.control.0 as isize;
        let _ = thread::Builder::new()
            .name("bluetooth".into())
            .spawn(move || {
                // SAFETY: COM for this worker thread only.
                let _ = unsafe {
                    CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED)
                };
                let post = || {
                    // SAFETY: As in `start_workers`.
                    unsafe {
                        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                            Some(HWND(control as *mut _)),
                            WM_WORKER,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                };
                if let Some(work) = job() {
                    let _ = tx.send(work);
                    post();
                }
                let _ = tx.send(Work::Bluetooth(
                    kromashell_shell::bluetooth::look(None),
                    false,
                ));
                post();
                if search {
                    let found = kromashell_shell::bluetooth::look(Some(Duration::from_secs(8)));
                    let _ = tx.send(Work::Bluetooth(found, true));
                    post();
                }
            });
    }

    /// Runs `job` (a Wi-Fi change) and then a scan, off the UI thread.
    pub(in crate::app) fn wifi_work(
        &mut self,
        job: impl FnOnce() -> Option<Work> + Send + 'static,
    ) {
        self.state.wifi.scanning = true;
        self.playback.wifi_scanned = Some(Instant::now());
        let tx = self.workers.work_tx.clone();
        let control = self.control.0 as isize;
        let _ = thread::Builder::new().name("wifi".into()).spawn(move || {
            // SAFETY: COM for this worker thread only.
            let _ =
                unsafe { CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
            let post = || {
                // SAFETY: As in `start_workers`.
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                        Some(HWND(control as *mut _)),
                        WM_WORKER,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            };
            if let Some(work) = job() {
                let _ = tx.send(work);
                post();
            }
            let _ = tx.send(Work::Wifi(kromashell_shell::wifi::scan()));
            post();
        });
    }

    pub(in crate::app) fn weather_work(&mut self) {
        if self.state.weather.loading {
            return;
        }
        self.state.weather.loading = true;
        self.state.weather.error = None;
        let tx = self.workers.work_tx.clone();
        let control = self.control.0 as isize;
        let location = self.config.services.weather_location.clone();
        let _ = thread::Builder::new()
            .name("weather".into())
            .spawn(move || {
                let result = crate::weather::fetch(&location);
                let _ = tx.send(Work::Weather(result));
                wake(control);
            });
    }

    /// Joins the open row's network, with the typed password if it asks
    /// for one (handed to Windows and dropped here).
    pub(in crate::app) fn wifi_connect(&mut self) {
        let view = &mut self.state.wifi;
        let Some(ssid) = view.selected.clone() else {
            return;
        };
        let connected = view
            .report
            .as_ref()
            .is_some_and(|r| r.networks.iter().any(|n| n.ssid == ssid && n.connected));
        if view.joining.is_some() || connected {
            return;
        }
        let password = if view.asks_password {
            if view.password.is_empty() {
                return;
            }
            Some(std::mem::take(&mut view.password))
        } else {
            None
        };
        view.joining = Some(ssid.clone());
        view.problem = None;
        view.reveal = false;
        self.mark_all_dirty();
        self.wifi_work(move || {
            let outcome = kromashell_shell::wifi::connect(&ssid, password.as_deref());
            Some(Work::WifiJoined(ssid, outcome))
        });
    }

    /// A key while the Wi-Fi panel is open; `false` if it is not its.
    pub(in crate::app) fn wifi_key(
        &mut self,
        vk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY,
        ctrl: bool,
    ) -> bool {
        match vk {
            VK_ESCAPE => {
                if self.state.wifi.selected.is_some() {
                    self.state.wifi.selected = None;
                    self.state.wifi.password.clear();
                } else {
                    self.close_keyboard_drawers();
                }
            }
            VK_RETURN => self.wifi_connect(),
            VK_BACK => {
                if ctrl {
                    self.state.wifi.password.clear();
                } else {
                    self.state.wifi.password.pop();
                }
            }
            _ if ctrl && vk.0 == u16::from(b'V') => {
                let typing = self.state.wifi.asks_password && self.state.wifi.selected.is_some();
                if typing && let Some(text) = clipboard_text(self.control) {
                    let text: String = text.chars().filter(|c| !c.is_control()).collect();
                    self.state.wifi.password.push_str(&text);
                }
            }
            _ => return false,
        }
        self.mark_all_dirty();
        true
    }

    /// The bar's weather item: the dashboard opens (and stays, as after a
    /// click) on its weather page; a second click closes it again.
    pub(in crate::app) fn open_weather(&mut self) {
        if !self.config.dashboard.enabled {
            return;
        }
        let Some(i) = self.pointer_screen() else {
            return;
        };
        let now = Instant::now();
        let scale = self.config.appearance.anim();
        {
            let screen = &mut self.screens[i];
            if screen.dashboard.wanted
                && screen.dash_state.page == crate::modules::dashboard::Page::Weather
            {
                screen.dashboard.set(false, scale, now);
                screen.dashboard_pinned = false;
                screen
                    .dash_state
                    .select(crate::modules::dashboard::Page::Dashboard, now);
                screen.dirty = true;
                return;
            }
        }
        // Never both: the dashboard asks the launcher to make way (which
        // also puts the weather page away, so this comes first).
        if self.screens[i].launcher.wanted {
            self.close_keyboard_drawers();
        }
        let screen = &mut self.screens[i];
        screen
            .dash_state
            .select(crate::modules::dashboard::Page::Weather, now);
        screen.dashboard.set(true, scale, now);
        screen.dashboard_pinned = true;
        screen.dirty = true;
        if self.weather_stale() {
            self.weather_work();
        }
    }

    /// Whether the weather should be looked up again: never looked up, or
    /// the last look is old (sooner after a failure).
    pub(in crate::app) fn weather_stale(&self) -> bool {
        let view = &self.state.weather;
        if view.loading {
            return false;
        }
        let wait = if view.error.is_some() { 120 } else { 30 * 60 };
        view.fetched
            .is_none_or(|at| at.elapsed() > Duration::from_secs(wait))
    }

    /// Whether the bar shows the weather, so it is kept up to date without
    /// the dashboard being open.
    pub(in crate::app) fn bar_shows_weather(&self) -> bool {
        self.config
            .bar
            .entries
            .iter()
            .any(|e| e.enabled && e.id == "weather")
    }

    /// Whether the bar shows Claude Code's plan quota, so it is kept up to
    /// date without a desktop widget.
    pub(in crate::app) fn bar_shows_claude(&self) -> bool {
        self.config
            .bar
            .entries
            .iter()
            .any(|e| e.enabled && e.id == "claudeQuota")
    }

    /// Wallpaper Engine started (`folder`: its folder) or closed. While it
    /// runs its wallpaper has priority: KromaShell's desktop stops drawing
    /// its own over it, so the moving wallpaper shows, and the shell's
    /// colours follow it (its config file is watched). Once it closes,
    /// KromaShell's wallpaper comes back.
    pub(in crate::app) fn engine_changed(&mut self, folder: Option<PathBuf>) {
        self.state.engine = folder.is_some();
        self.wall.engine_wallpaper = None;
        self.wall.stamp = None;
        self.wall.engine_watch = folder.and_then(|folder| {
            FileWatch::new(&folder, self.control.0 as isize, WM_ENGINE_WALLPAPER)
        });
        self.wall.forced = true;
        // SAFETY: One-shot timer on our window: the colours are read again.
        unsafe {
            SetTimer(Some(self.control), TIMER_WALLPAPER, 400, None);
        }
        self.mark_desks_dirty();
        self.mark_all_dirty();
    }

    /// Asks for every screen's brightness, which arrives as work.
    pub(in crate::app) fn read_brightness(&self) {
        if let Some(tx) = &self.workers.brightness_tx {
            for screen in &self.screens {
                let _ = tx.try_send((screen.monitor, None));
            }
        }
    }

    /// Brings the sliders out on the pointer's screen, over a full-screen app
    /// too.
    pub(in crate::app) fn show_osd(&mut self) {
        if let Some(i) = self.pointer_screen() {
            self.show_osd_on(i);
        }
    }

    pub(in crate::app) fn show_osd_on(&mut self, i: usize) {
        // The control centre has the same sliders.
        if !self.config.osd.enabled || self.screens.iter().any(|s| s.session.wanted) {
            return;
        }
        let now = Instant::now();
        let delay = Duration::from_millis(u64::from(self.config.osd.hide_delay));
        let screen = &mut self.screens[i];
        screen.osd_state.until = Some(now + delay);
        screen.osd.set(true, self.config.appearance.anim(), now);
        screen.dirty = true;
        // SAFETY: One-shot timer on our window (re-armed on every change).
        unsafe {
            SetTimer(
                Some(self.control),
                TIMER_OSD,
                self.config.osd.hide_delay + 20,
                None,
            );
        }
    }

    pub(in crate::app) fn set_brightness(&mut self, monitor: isize, value: f32) {
        let value = value.clamp(0.0, 1.0);
        self.state.brightness.insert(monitor, value);
        if let Some(tx) = &self.workers.brightness_tx {
            let _ = tx.try_send((monitor, Some(value)));
        }
        self.mark_all_dirty();
    }

    pub(in crate::app) fn slide(&mut self, drag: Drag, x: f32, y: f32) {
        let value = if drag.horizontal {
            (x - drag.rect.x) / drag.rect.w
        } else {
            (drag.rect.bottom() - y) / drag.rect.h
        }
        .clamp(0.0, 1.0);
        match drag.slider {
            Slider::Volume => {
                if let Some(audio) = &mut self.playback.audio {
                    let max = self.config.services.max_volume;
                    let _ = audio.set_percent((value * max * 100.0).round() as u8);
                }
            }
            Slider::Brightness(monitor) => self.set_brightness(monitor, value),
            Slider::MediaSeek => {
                if let (Some(watch), Some(track)) = (&self.playback.media, &self.state.media) {
                    watch.seek(track, value);
                }
            }
            Slider::App(id) => {
                let job = self.state.mixer.iter_mut().find(|a| a.id == id).map(|app| {
                    app.level = value;
                    if value > 0.0 {
                        app.muted = false;
                    }
                    MixerJob::SetLevel(app.path.clone(), value)
                });
                if let Some(job) = job {
                    // The worker coalesces this drag's values, so the UI
                    // never waits for audio COM on every pointer move.
                    self.mixer_job(job);
                }
                self.mark_mixer_dirty();
            }
        }
        // A slider of another panel leaves the edge's alone.
        if let Some(i) = self.pointer_screen()
            && self.screens[i].osd.wanted
        {
            let delay = Duration::from_millis(u64::from(self.config.osd.hide_delay));
            self.screens[i].osd_state.until = Some(Instant::now() + delay);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_click_outside_respects_bounds_and_toggle_button() {
        let rect = kromashell_core::geom::Rect::new(10.0, 20.0, 100.0, 50.0);
        let own = Action::ToggleBattery;
        assert!(!clicked_outside(rect, (50.0, 40.0), None, &own));
        assert!(clicked_outside(rect, (5.0, 40.0), None, &own));
        assert!(!clicked_outside(rect, (5.0, 40.0), Some(&own), &own));
        let other = Some(&Action::ToggleInbox);
        assert!(clicked_outside(rect, (5.0, 40.0), other, &own));
    }
}
