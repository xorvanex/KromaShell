use crate::actions::Action;
use crate::app::App;
use crate::app::KEYBOARD_LEFT;
use crate::app::UPDATE_SNOOZE;
use crate::app::WM_WORKER;
use crate::app::handlers::media::copy_to_clipboard;
use crate::app::handlers::media::song_of;
use crate::app::ipc::open_uri;
use crate::app::ipc::settings_dev_server_available;
use crate::app::ipc::settings_exe;
use crate::app::ipc::update_check_path;
use crate::app::lifecycle::confirm;
use crate::app::workers::MixerJob;
use crate::app::workers::Work;
use crate::strings;
use kromashell_config::Mode;
use kromashell_shell::desktops;
use kromashell_shell::launcher as shell_launcher;
use kromashell_shell::session as shell_session;
use std::thread;
use std::time::Duration;
use std::time::Instant;
use std::time::SystemTime;
use windows::Win32::Foundation::HWND;
use windows::Win32::Foundation::LPARAM;
use windows::Win32::Foundation::WPARAM;
use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;
use windows::Win32::System::Com::CoInitializeEx;

impl App {
    /// A session action from the control centre, the launcher or IPC. Shut
    /// down and restart ask first when `session.confirm_power` is on; once
    /// confirmed (or when they do not ask) they run as they always did.
    fn session_action(&mut self, action: shell_session::Action) {
        // A request already waiting for its answer is not asked again, and no
        // other session action runs behind the question.
        if self.state.confirm_power.is_some() {
            return;
        }
        self.perform(Action::CloseDrawers);
        if self.config.session.confirm_power
            && crate::modules::confirm::needs_confirmation(action)
            && self.input.after_overlay.is_none()
        {
            self.state.confirm_power = Some(crate::modules::confirm::Confirm::new(action));
            self.focus_confirm();
            self.mark_all_dirty();
            return;
        }
        self.run_session(action);
    }

    /// Gives the keyboard to the main screen (where the power confirmation's
    /// card shows) so Esc and Enter reach it even when the control centre was
    /// only hovered open; without a primary flag, the pointer's screen.
    fn focus_confirm(&mut self) {
        let Some(i) = self
            .screens
            .iter()
            .position(|s| s.primary)
            .or_else(|| self.pointer_screen())
        else {
            return;
        };
        let front = kromashell_shell::tracker::foreground_window();
        if !self.screens.iter().any(|s| s.id() == front) {
            self.input.previous_front = front;
        }
        let screen = &mut self.screens[i];
        screen.set_activatable(true);
        let (hwnd, id) = (screen.hwnd, screen.id());
        self.input.keyboard = Some(id);
        crate::app::take_focus(hwnd);
    }

    /// Lets the keyboard go back to the app it came from when the
    /// confirmation closes.
    pub(in crate::app) fn release_confirm_focus(&mut self) {
        for screen in &mut self.screens {
            screen.set_activatable(false);
        }
        self.input.keyboard = None;
        self.return_focus();
    }

    /// Does a session action now: its Game Over screen first when the
    /// shutdown animation is on, then Windows' own action.
    fn run_session(&mut self, action: shell_session::Action) {
        use crate::modules::overlay::{Farewell, Overlay};
        let farewell = match action {
            shell_session::Action::Shutdown => Some(Farewell::Shutdown),
            shell_session::Action::Reboot => Some(Farewell::Restart),
            shell_session::Action::Logout => Some(Farewell::Logout),
            shell_session::Action::Sleep | shell_session::Action::Hibernate => {
                Some(Farewell::Sleep)
            }
            shell_session::Action::Lock => None,
        };
        if let Some(farewell) = farewell
            && self.config.appearance.shutdown_animation
            && self.input.after_overlay.is_none()
        {
            self.input.after_overlay = Some(action);
            self.state.overlay = Some(Overlay::Bye(Instant::now(), farewell));
            self.mark_all_dirty();
            return;
        }
        if let Err(error) = shell_session::run_with_window(action, self.control) {
            kromashell_shell::log::line(&format!("session action failed: {error}"));
        }
    }

    pub fn perform(&mut self, action: Action) {
        let now = Instant::now();
        // While the power confirmation shows, only its own answers act: clicks
        // and shortcuts must not reach the UI behind it.
        if self.state.confirm_power.is_some()
            && !matches!(
                action,
                Action::ConfirmPower
                    | Action::CancelPower
                    | Action::IgnoreClick
                    | Action::Session(_)
            )
        {
            return;
        }
        match action {
            Action::ToggleLauncher => self.toggle_launcher(),
            Action::ToggleSession => self.toggle_session(),
            Action::ToggleDashboard => self.toggle_dashboard(),
            Action::DashboardPage(page) => {
                let Some(i) = self.pointer_screen() else {
                    return;
                };
                let now = Instant::now();
                let visible = self.screens[i].dashboard.wanted;
                self.screens[i].dash_state.select(page, now);
                if visible && matches!(page, crate::modules::dashboard::Page::Dashboard) {
                    self.state.usage = self.win.sampler.sample();
                }
                self.screens[i].dirty = true;
                if visible {
                    self.keep_spectrum();
                    self.sync_lyrics();
                }
                if visible
                    && page == crate::modules::dashboard::Page::Weather
                    && self.weather_stale()
                {
                    self.weather_work();
                }
            }
            Action::OpenWeather => self.open_weather(),
            Action::RefreshWeather => self.weather_work(),
            Action::CloseDrawers => {
                self.close_keyboard_drawers();
                let scale = self.config.appearance.anim();
                for screen in &mut self.screens {
                    screen.dashboard.set(false, scale, now);
                    screen.dashboard_pinned = false;
                    screen.osd.set(false, scale, now);
                }
            }
            Action::Launch(id) | Action::LauncherApp(id) => {
                self.launcher.record(&id);
                self.close_keyboard_drawers();
                shell_launcher::open_detached(&id);
            }
            Action::LaunchAsAdmin(id) => {
                self.launcher.record(&id);
                self.close_keyboard_drawers();
                shell_launcher::open_as_admin_detached(&id);
            }
            Action::LauncherRun(index) => match self.launcher.run(index, &self.config) {
                Some(action) => {
                    // Commands that show their result in the launcher keep
                    // it open (the look, the wallpaper gallery); the rest
                    // close it first, so what they open isn't behind it.
                    let stays = matches!(
                        action,
                        Action::SetVariant(_)
                            | Action::SetMode(_)
                            | Action::ToggleNeon
                            | Action::ToggleLiquidGlass
                            | Action::ToggleDesktopIcons
                            | Action::NextWallpaper
                            | Action::StopLiveWallpaper
                            | Action::ToggleMusicWall
                            | Action::SetWallpaper(_)
                    );
                    if !stays && !matches!(action, Action::CopyText(_) | Action::Launch(_)) {
                        self.close_keyboard_drawers();
                        // The window that was in front is the one that
                        // changes language.
                        if matches!(action, Action::SetKeyboard(_)) {
                            self.return_focus();
                        }
                    }
                    self.perform(action);
                    if stays && !self.launcher.in_gallery() {
                        // "Turn on" becomes "turn off".
                        self.refresh_launcher();
                    }
                }
                None => self.refresh_launcher(),
            },
            Action::LauncherListScroll(delta) => {
                self.launcher.scroll_list(delta * 3);
                self.request_visible_icons();
                self.mark_all_dirty();
            }
            Action::LauncherView(view) => {
                self.launcher.show(view);
                self.request_visible_icons();
                self.mark_all_dirty();
            }
            Action::Screenshot => {
                self.close_keyboard_drawers();
                // After the launcher has slid away, or it would be in the
                // picture.
                let _ = thread::Builder::new().name("screenshot".into()).spawn(|| {
                    thread::sleep(Duration::from_millis(320));
                    open_uri("ms-screenclip:");
                });
            }
            Action::ClipboardHistory | Action::EmojiPanel => {
                self.close_keyboard_drawers();
                // Give the keyboard back to the app in front, then open the
                // panel for it.
                let front = self.input.previous_front;
                if front != 0 {
                    shell_launcher::activate(&[front]);
                }
                let clipboard = action == Action::ClipboardHistory;
                let _ = thread::Builder::new().name("panel".into()).spawn(move || {
                    thread::sleep(Duration::from_millis(180));
                    if clipboard {
                        shell_launcher::open_clipboard_history();
                    } else {
                        shell_launcher::open_emoji_panel();
                    }
                });
            }
            Action::WebSearch(query) => {
                self.close_keyboard_drawers();
                let encoded: String = query
                    .bytes()
                    .map(|b| match b {
                        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                            (b as char).to_string()
                        }
                        b' ' => "+".to_string(),
                        _ => format!("%{b:02X}"),
                    })
                    .collect();
                open_uri(&format!("https://www.google.com/search?q={encoded}"));
            }
            Action::ShelfRemove(path) => {
                self.state.shelf.remove(&path);
                self.state.shelf.save();
                self.mark_all_dirty();
            }
            Action::ShelfPaste => self.keep_on_shelf(crate::draft::take_clipboard()),
            Action::ShelfClear => {
                self.state.shelf.clear();
                self.state.shelf.save();
                self.mark_all_dirty();
            }
            Action::ShelfScroll(step) => {
                let shelf = &mut self.state.shelf;
                let last = shelf.items.len().saturating_sub(1);
                shelf.first = shelf.first.saturating_add_signed(step as isize).min(last);
                self.mark_all_dirty();
            }
            Action::OpenPath(path) => {
                self.close_keyboard_drawers();
                shell_launcher::open_detached(&path.display().to_string());
            }
            Action::LauncherSelect(index) => {
                self.launcher.selected = index.min(self.launcher.items.len().saturating_sub(1));
                self.mark_all_dirty();
            }
            Action::Session(action) => self.session_action(action),
            Action::ConfirmPower => {
                let Some(pending) = self.state.confirm_power.take() else {
                    return;
                };
                self.release_confirm_focus();
                self.run_session(pending.action);
            }
            Action::CancelPower => {
                if self.state.confirm_power.take().is_some() {
                    self.release_confirm_focus();
                    self.mark_all_dirty();
                }
            }
            Action::IgnoreClick => {}
            Action::TimerStart(minutes) => {
                let total = Duration::from_secs(u64::from(minutes) * 60);
                self.state.timer = Some(crate::state::Countdown {
                    ends: Instant::now() + total,
                    total,
                });
                self.state.timer_done = None;
                self.mark_all_dirty();
            }
            Action::TimerAdd(minutes) => {
                if let Some(timer) = &mut self.state.timer {
                    let more = Duration::from_secs(u64::from(minutes) * 60);
                    timer.ends += more;
                    timer.total += more;
                }
                self.mark_all_dirty();
            }
            Action::TimerStop => {
                self.state.timer = None;
                self.mark_all_dirty();
            }
            Action::TimerDismiss => {
                self.state.timer_done = None;
                kromashell_shell::sound::stop();
                self.mark_all_dirty();
            }
            Action::ActivateApp { desktop, windows } => self.activate_app(desktop, &windows),
            Action::StepDesktop(delta) => desktops::step(delta),
            Action::Media(control) => {
                if let (Some(watch), Some(track)) = (&self.playback.media, &self.state.media) {
                    watch.send(track, control);
                }
            }
            Action::ToggleLyrics => {
                self.save_config(|c| c.dashboard.lyrics = !c.dashboard.lyrics);
                self.sync_lyrics();
                self.mark_all_dirty();
            }
            Action::LyricsOffset(step) => {
                if let Some(track) = &self.state.media {
                    let Some(song) = song_of(track) else {
                        return;
                    };
                    let offset = self.playback.lyrics_offsets.entry(song).or_insert(0);
                    *offset = (*offset + step * 250).clamp(-10_000, 10_000);
                }
                self.sync_lyrics();
            }
            Action::ToggleMute => {
                if let Some(audio) = &mut self.playback.audio {
                    let _ = audio.toggle_mute();
                }
            }
            Action::VolumeStep(delta) => {
                if let Some(audio) = &mut self.playback.audio
                    && let Some(volume) = self.state.volume
                {
                    let step = (self.config.services.audio_increment * 100.0).round() as i32;
                    let max = (self.config.services.max_volume * 100.0).round() as i32;
                    let next = (i32::from(volume.percent) + delta * step).clamp(0, max);
                    // Changing the level unmutes, as Windows' volume keys do.
                    if volume.muted && delta != 0 {
                        let _ = audio.toggle_mute();
                    }
                    if audio.set_percent(next as u8).is_ok()
                        && let Some(volume) = &mut self.state.volume
                    {
                        // At once, not when Windows reports it: quick
                        // presses each take a step from the last one.
                        volume.percent = next as u8;
                        volume.muted = false;
                    }
                }
                self.show_osd();
            }
            Action::BrightnessStep(monitor, delta) => {
                let step = self.config.services.brightness_increment;
                if let Some(value) = self.state.brightness.get(&monitor).copied() {
                    self.set_brightness(monitor, value + delta as f32 * step);
                }
                self.show_osd();
            }
            // A double click on its tray icon, as in Windows' own tray.
            Action::OpenTrayApp(path)
                if crate::tray_host::click(&path, crate::tray_host::Click::Open) =>
            {
                for screen in &mut self.screens {
                    screen
                        .tray
                        .set(false, self.config.appearance.anim(), Instant::now());
                }
                self.mark_all_dirty();
            }
            Action::OpenTrayApp(path) => {
                // Its window if it has one open; otherwise open the program
                // again, which brings most tray apps back.
                let window = self
                    .state
                    .desktop_apps
                    .iter()
                    .flatten()
                    .find(|app| app.app_id.eq_ignore_ascii_case(&path))
                    .and_then(|app| app.windows.first().copied());
                match window {
                    Some(hwnd) => self.perform(Action::FocusWindow(hwnd)),
                    None => {
                        shell_launcher::open_detached(&path);
                    }
                }
                for screen in &mut self.screens {
                    screen
                        .tray
                        .set(false, self.config.appearance.anim(), Instant::now());
                }
                self.mark_all_dirty();
            }
            Action::CloseTrayApp(path) => {
                // It leaves the bubble at once; the list is read again once
                // the app has closed.
                self.state.tray.retain(|app| app.path != path);
                self.mark_all_dirty();
                let tx = self.workers.work_tx.clone();
                let control = self.control.0 as isize;
                let _ = thread::Builder::new()
                    .name("tray-quit".into())
                    .spawn(move || {
                        kromashell_shell::tray_apps::quit(&path);
                        // SAFETY: COM for this worker thread only (icons decode with WIC).
                        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                        let _ = tx.send(Work::Tray(crate::tray_host::background_apps()));
                        // SAFETY: As in `start_workers`.
                        unsafe {
                            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                                Some(HWND(control as *mut _)),
                                WM_WORKER,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    });
            }
            Action::ShowTrayBubble => {
                // The bubble already opens on hover; a click (or a touch)
                // opens it too, on the screen under the pointer, closing a
                // panel it would cover.
                if self.screens.iter().any(|s| {
                    s.wifi.wanted
                        || s.bluetooth.wanted
                        || s.battery.wanted
                        || s.launcher.wanted
                        || s.session.wanted
                }) {
                    self.close_keyboard_drawers();
                }
                if let Some(i) = self.pointer_screen() {
                    self.screens[i].session.close_now();
                    let scale = self.config.appearance.anim();
                    let screen = &mut self.screens[i];
                    if !screen.tray.wanted {
                        screen.tray.set(true, scale, Instant::now());
                        screen.dirty = true;
                        self.request_tray();
                    }
                }
            }
            Action::OpenNetworkSettings => open_uri("ms-settings:network"),
            Action::OpenVpnSettings => open_uri("ms-settings:network-vpn"),
            Action::OpenBluetoothSettings => open_uri("ms-settings:bluetooth"),
            Action::OpenSoundSettings => open_uri("ms-settings:sound"),
            Action::OpenPowerSettings => {
                self.close_battery();
                open_uri("ms-settings:powersleep");
            }
            Action::OpenDateSettings => open_uri("ms-settings:dateandtime"),
            Action::TaskManager => {
                shell_launcher::open_detached("taskmgr.exe");
            }
            Action::AppVolumeStep(id, delta) => {
                let step = self.config.services.audio_increment;
                let job = self.state.mixer.iter_mut().find(|a| a.id == id).map(|app| {
                    app.level = (app.level + delta as f32 * step).clamp(0.0, 1.0);
                    if app.level > 0.0 {
                        app.muted = false;
                    }
                    MixerJob::SetLevel(app.path.clone(), app.level)
                });
                if let Some(job) = job {
                    self.mixer_job(job);
                }
                self.show_osd();
                self.mark_mixer_dirty();
            }
            Action::SetAudioDevice(id) => {
                if kromashell_shell::audio_devices::set_default(&id) {
                    for device in self.state.outputs.iter_mut().chain(&mut self.state.inputs) {
                        if device.id == id {
                            device.default = true;
                        }
                    }
                    // The other devices of its kind are no longer the default.
                    let is_output = self.state.outputs.iter().any(|d| d.id == id);
                    let list = if is_output {
                        &mut self.state.outputs
                    } else {
                        &mut self.state.inputs
                    };
                    for device in list.iter_mut() {
                        device.default = device.id == id;
                    }
                    // A new microphone: the test listens to it instead.
                    if !is_output && self.playback.mic_test.is_some() {
                        self.playback.mic_test =
                            Some(kromashell_shell::audio_devices::MicTest::start());
                    }
                }
                // Fresh lists and levels for the new device.
                self.playback.mixer_asked = None;
                self.request_mixer_refresh(Instant::now());
                self.show_osd();
                self.mark_mixer_dirty();
            }
            Action::ToggleMicTest => {
                self.playback.mic_test = match self.playback.mic_test.take() {
                    Some(_) => None,
                    None => Some(kromashell_shell::audio_devices::MicTest::start()),
                };
                self.state.mic_level = self.playback.mic_test.as_ref().map(|_| 0.0);
                self.show_osd();
                self.mark_mixer_dirty();
            }
            Action::OpenSpatialSound => {
                open_uri("ms-settings:sound-defaultoutputproperties");
            }
            Action::MixerMute(id) => {
                let job = self.state.mixer.iter_mut().find(|a| a.id == id).map(|app| {
                    // The UI follows the click at once; the worker applies
                    // it and the next look corrects it if Windows refused.
                    app.muted = !app.muted;
                    MixerJob::SetMute(app.path.clone(), app.muted)
                });
                if let Some(job) = job {
                    self.mixer_job(job);
                }
                self.show_osd();
                self.mark_mixer_dirty();
            }
            Action::ToggleWifi => self.toggle_wifi(),
            Action::WifiRefresh => {
                if !self.state.wifi.scanning {
                    self.wifi_work(|| None);
                    self.mark_all_dirty();
                }
            }
            Action::WifiRadio(on) => {
                if let Some(report) = &mut self.state.wifi.report {
                    report.on = on;
                    if !on {
                        report.networks.clear();
                    }
                }
                self.state.wifi.selected = None;
                self.mark_all_dirty();
                self.wifi_work(move || {
                    kromashell_shell::wifi::set_radio(on);
                    None
                });
            }
            Action::WifiSelect(ssid) => {
                let view = &mut self.state.wifi;
                if view.selected.as_deref() == Some(ssid.as_str()) {
                    view.selected = None;
                } else {
                    view.asks_password = view.report.as_ref().is_some_and(|r| {
                        r.networks
                            .iter()
                            .any(|n| n.ssid == ssid && n.secured && !n.saved && !n.connected)
                    });
                    view.selected = Some(ssid);
                }
                view.password.clear();
                view.problem = None;
                view.reveal = false;
                self.mark_all_dirty();
            }
            Action::WifiConnect => self.wifi_connect(),
            Action::WifiDisconnect => {
                self.state.wifi.selected = None;
                self.mark_all_dirty();
                self.wifi_work(|| {
                    kromashell_shell::wifi::disconnect();
                    None
                });
            }
            Action::WifiForget(ssid) => {
                self.state.wifi.selected = None;
                self.mark_all_dirty();
                self.wifi_work(move || {
                    kromashell_shell::wifi::forget(&ssid);
                    None
                });
            }
            Action::WifiReveal => {
                self.state.wifi.reveal = !self.state.wifi.reveal;
                self.mark_all_dirty();
            }
            Action::OpenLocationSettings => {
                self.close_keyboard_drawers();
                open_uri("ms-settings:privacy-location");
            }
            Action::OpenPlayer => self.open_player(),
            Action::ToggleBluetooth => self.toggle_bluetooth(),
            Action::ToggleBattery => self.toggle_battery(),
            Action::ToggleInbox => self.toggle_inbox(),
            Action::InboxRemove(id) => {
                self.state.inbox.remove(id);
                self.mark_all_dirty();
            }
            Action::InboxClear => {
                self.state.inbox.clear();
                self.mark_all_dirty();
            }
            Action::InboxScroll(step) => {
                let inbox = &mut self.state.inbox;
                let first = inbox.first.saturating_add_signed(step as isize);
                inbox.first = crate::modules::inbox::first_row(first, inbox.entries.len());
                self.mark_all_dirty();
            }
            Action::OpenWindowsNotifications => {
                self.close_inbox();
                open_uri("ms-actioncenter:");
            }
            Action::ToggleKeyboard => self.toggle_keyboard(),
            Action::SetKeyboard(layout) => {
                self.set_keyboard(layout);
                // A moment to see the mark move.
                self.show_keyboard_languages(KEYBOARD_LEFT);
            }
            Action::OpenKeyboardSettings => {
                self.close_keyboard_languages();
                open_uri("ms-settings:regionlanguage");
            }
            Action::BluetoothSearch => {
                if !self.state.bt_panel.searching {
                    self.bluetooth_work(|| None, true);
                    self.mark_all_dirty();
                }
            }
            Action::BluetoothRadio(on) => {
                if let Some(report) = &mut self.state.bt_panel.report {
                    report.on = on;
                    if !on {
                        report.devices.clear();
                    }
                }
                self.state.bt_panel.selected = None;
                self.mark_all_dirty();
                self.bluetooth_work(
                    move || {
                        kromashell_shell::bluetooth::set_radio(on);
                        None
                    },
                    on,
                );
            }
            Action::BluetoothSelect(id) => {
                let view = &mut self.state.bt_panel;
                view.selected = if view.selected.as_deref() == Some(id.as_str()) {
                    None
                } else {
                    Some(id)
                };
                view.problem = None;
                self.mark_all_dirty();
            }
            Action::BluetoothPair(id) => {
                self.state.bt_panel.busy = Some(id.clone());
                self.state.bt_panel.problem = None;
                self.mark_all_dirty();
                self.bluetooth_work(
                    move || {
                        let ok = kromashell_shell::bluetooth::pair(&id);
                        Some(Work::BluetoothDone(id, ok, "bt_pair_failed"))
                    },
                    false,
                );
            }
            Action::BluetoothUnpair(id) => {
                self.state.bt_panel.busy = Some(id.clone());
                self.state.bt_panel.problem = None;
                self.mark_all_dirty();
                self.bluetooth_work(
                    move || {
                        let ok = kromashell_shell::bluetooth::unpair(&id);
                        Some(Work::BluetoothDone(id, ok, "bt_unpair_failed"))
                    },
                    false,
                );
            }
            Action::BluetoothSwitch(id, connect) => {
                let container = self.state.bt_panel.report.as_ref().and_then(|r| {
                    r.devices
                        .iter()
                        .find(|d| d.id == id)
                        .and_then(|d| d.container)
                });
                if let Some(container) = container {
                    self.state.bt_panel.busy = Some(id.clone());
                    self.state.bt_panel.problem = None;
                    self.mark_all_dirty();
                    self.bluetooth_work(
                        move || {
                            let ok = kromashell_shell::bluetooth::switch_audio(container, connect);
                            // The link takes a moment to come up or go down.
                            thread::sleep(Duration::from_secs(4));
                            Some(Work::BluetoothDone(id, ok, "bt_switch_failed"))
                        },
                        false,
                    );
                }
            }
            Action::ToggleMixer => {
                let (scale, now) = (self.config.appearance.anim(), Instant::now());
                let mut opened = false;
                if let Some(i) = self.pointer_screen() {
                    let screen = &mut self.screens[i];
                    let open = !screen.mixer.wanted;
                    screen.mixer.set(open, scale, now);
                    screen.dirty = true;
                    opened = open;
                }
                // Fresh levels as it opens; its worker rebuilds the session
                // cache when the default sound device has changed.
                self.playback.mixer_asked = None;
                if opened {
                    self.request_mixer_refresh(Instant::now());
                }
            }
            Action::OpenVolumeMixer => {
                // The bar's volume icon with its mixer option on: the sliders
                // come out on the pointer's screen and the mixer toggles
                // beside them (a second click closes it), as ToggleMixer with
                // the OSD showing.
                self.show_osd();
                let (scale, now) = (self.config.appearance.anim(), Instant::now());
                let mut opened = false;
                if let Some(i) = self.pointer_screen() {
                    let screen = &mut self.screens[i];
                    let open = !screen.mixer.wanted;
                    screen.mixer.set(open, scale, now);
                    screen.dirty = true;
                    opened = open;
                }
                // Fresh levels as it opens, as ToggleMixer does.
                self.playback.mixer_asked = None;
                if opened {
                    self.request_mixer_refresh(Instant::now());
                }
            }
            Action::OpenSettings => {
                self.close_keyboard_drawers();
                if !self.config.launcher.settings_seen {
                    // Found: its button in the launcher stops glowing.
                    self.save_config(|c| c.launcher.settings_seen = true);
                }
                if !settings_dev_server_available() {
                    kromashell_shell::log::line(
                        "Settings dev server is unavailable; opening shell configuration",
                    );
                    open_uri(&self.config_path.display().to_string());
                } else {
                    match settings_exe() {
                        Some(path) => {
                            if let Err(error) = std::process::Command::new(path).spawn() {
                                kromashell_shell::log::line(&format!(
                                    "could not open Settings: {error}"
                                ));
                                open_uri(&self.config_path.display().to_string());
                            }
                        }
                        None => open_uri(&self.config_path.display().to_string()),
                    }
                }
            }
            Action::StarChoose(yes) => {
                if let Some(overlay) = self.state.overlay
                    && overlay.waiting(Instant::now())
                    && overlay.says_no() == yes
                {
                    self.state.overlay = Some(overlay.toggled(Instant::now()));
                }
                self.perform(Action::StarPlay);
            }
            // NO at the start: plain Windows, its taskbar back, and the
            // shell leaves.
            Action::StarPlay
                if self
                    .state
                    .overlay
                    .is_some_and(|o| o.says_no() && o.waiting(Instant::now())) =>
            {
                crate::hotkeys::set_star_play(false);
                self.state.overlay = None;
                self.return_to_windows = true;
                self.quit = true;
            }
            Action::StarPlay => {
                // YES: going in starts now (once).
                if let Some(crate::modules::overlay::Overlay::StarPlay {
                    start,
                    pressed: None,
                    ..
                }) = self.state.overlay
                    && self
                        .state
                        .overlay
                        .is_some_and(|o| o.waiting(Instant::now()))
                {
                    self.state.overlay = Some(crate::modules::overlay::Overlay::StarPlay {
                        start,
                        pressed: Some(Instant::now()),
                        no: false,
                    });
                    crate::hotkeys::set_star_play(false);
                    self.mark_all_dirty();
                }
            }
            Action::InstallUpdate => {
                // Settings downloads and installs it in the background and
                // tells the bubble how far it got ("update progress …").
                let started = settings_exe().is_some_and(|settings| {
                    std::process::Command::new(settings)
                        .arg("--install-update")
                        .spawn()
                        .is_ok()
                });
                if started {
                    self.state.update_status =
                        crate::modules::update::UpdateStatus::Downloading(0.0);
                } else {
                    // Settings shows the update and installs it there.
                    self.state.update = None;
                    self.perform(Action::OpenSettings);
                }
                self.mark_all_dirty();
            }
            Action::DismissUpdate => {
                // "Later": the bubble goes, the update stays pending.
                let done = self.state.update_status == crate::modules::update::UpdateStatus::Done;
                if self.state.update.take().is_some() && !done {
                    self.workers.update_check.snoozed = Some(SystemTime::now() + UPDATE_SNOOZE);
                    self.workers
                        .update_check
                        .save(&update_check_path(&self.config_path));
                }
                self.state.update_status = crate::modules::update::UpdateStatus::Offered;
                self.workers.update_done = None;
                self.mark_all_dirty();
            }
            Action::FocusWindow(hwnd) => shell_launcher::activate(&[hwnd]),
            Action::CloseWindow(hwnd) => shell_launcher::close(&[hwnd]),
            // The bars follow within a second (see `tick`).
            Action::MoveWindows { windows, monitor } => {
                shell_launcher::move_to_monitor(&windows, monitor);
            }
            Action::TogglePin(app_id) => self.toggle_pin(&app_id),
            Action::NewFolder => self.ask_folder_name(None),
            Action::OpenFolder(k) => {
                if let Some(i) = self.pointer_screen() {
                    let scale = self.config.appearance.anim();
                    let screen = &mut self.screens[i];
                    screen.bar_state.folder_open = Some(k);
                    screen.dirty = true;
                    // Opened below, unless another panel is in its place.
                    if k != crate::modules::bar::MORE {
                        screen.folder.set(true, scale, Instant::now());
                    }
                    self.hover(Instant::now());
                }
            }
            Action::CreateFolder(name) => {
                let renaming = self.input.renaming_folder.take();
                self.save_config(|c| match renaming.and_then(|k| c.bar.folders.get_mut(k)) {
                    Some(folder) => folder.name = name,
                    None => c.bar.folders.push(kromashell_config::BarFolder {
                        name,
                        apps: Vec::new(),
                    }),
                });
                self.close_keyboard_drawers();
                self.mark_all_dirty();
            }
            Action::RenameItem(name) => {
                // A name that is taken leaves the field open for another.
                if self.rename_icon(&name) {
                    self.close_keyboard_drawers();
                }
            }
            Action::Desk(action) => self.desk_perform(action),
            Action::CalendarMonth(delta) => {
                for screen in &mut self.screens {
                    if screen.dashboard.wanted {
                        screen.dash_state.month_offset += delta;
                        screen.dirty = true;
                    }
                }
            }
            Action::SetWallpaper(path) => self.set_wallpaper_on(self.wall.target, path),
            Action::NextWallpaper => self.next_wallpaper(),
            Action::PickLiveWallpaper => {
                let target = self.wall.target;
                self.close_keyboard_drawers();
                self.pick_live_wallpaper(self.control, target);
            }
            Action::StopLiveWallpaper => self.stop_live_on(self.wall.target),
            Action::ToggleMusicWall => {
                let on = !self
                    .config
                    .desktop
                    .music_on(self.wall.target.unwrap_or(0), false);
                self.set_music_wall(self.wall.target, on);
            }
            Action::ChooseWallpaperFolder => {
                self.close_keyboard_drawers();
                self.choose_wallpaper_folder(self.control);
            }
            Action::ToggleDesktopIcons => {
                let on = !self.config.desktop.icons;
                self.config.desktop.icons = on;
                self.save_config(|c| c.desktop.icons = on);
                self.request_desk_items();
            }
            Action::SetVariant(variant) => {
                self.save_config(|c| c.theme.variant = variant);
                self.recompute_theme();
                self.launcher.refresh(&self.state.apps, &self.config);
                self.launcher
                    .set_status(crate::modules::launcher::Status::Done(
                        strings::word("cmd_done").into(),
                    ));
            }
            Action::SetMode(dark) => {
                self.save_config(|c| c.theme.mode = if dark { Mode::Dark } else { Mode::Light });
                self.recompute_theme();
                self.launcher
                    .set_status(crate::modules::launcher::Status::Done(
                        strings::word("cmd_done").into(),
                    ));
            }
            Action::CopyText(text) => {
                copy_to_clipboard(self.control, &text);
                self.close_keyboard_drawers();
            }
            Action::Quit => self.quit = true,
            Action::ReturnToWindows => {
                self.close_keyboard_drawers();
                if confirm(
                    strings::word("return_windows_title"),
                    strings::word("return_windows_body"),
                ) {
                    self.return_to_windows = true;
                    self.quit = true;
                }
            }
            Action::ToggleLiquidGlass => {
                self.save_config(|c| c.theme.liquid_glass = !c.theme.liquid_glass);
                self.recompute_theme();
                self.launcher
                    .set_status(crate::modules::launcher::Status::Done(
                        strings::word("cmd_done").into(),
                    ));
            }
            Action::ToggleNeon => {
                let on = !self.config.appearance.neon_frame;
                self.save_config(|c| c.appearance.neon_frame = on);
                self.keep_spectrum();
                self.launcher
                    .set_status(crate::modules::launcher::Status::Done(
                        strings::word(if on { "neon_on" } else { "neon_off" }).into(),
                    ));
            }
        }
        self.mark_all_dirty();
    }
}
