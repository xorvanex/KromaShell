use crate::actions::Action;
use crate::app::App;
use crate::app::CAPTURE_REFRESH;
use crate::app::ENGINE_CHECK;
use crate::app::KEYBOARD_SHOWN;
use crate::app::LOGO_EVERY;
use crate::app::POINTER_EVERY;
use crate::app::START_CHECKS;
use crate::app::TIMER_APPS;
use crate::app::TIMER_BAR;
use crate::app::TIMER_BLINK;
use crate::app::TIMER_DESK_ANIM;
use crate::app::TIMER_DWELL;
use crate::app::TIMER_KEYBOARD;
use crate::app::TIMER_LANGUAGE;
use crate::app::TIMER_LOGO;
use crate::app::TIMER_LYRICS;
use crate::app::TIMER_NUMBERS;
use crate::app::TIMER_OSD;
use crate::app::TIMER_POINTER;
use crate::app::TIMER_POLL;
use crate::app::TIMER_SECOND;
use crate::app::TIMER_START;
use crate::app::TIMER_WALLPAPER;
use crate::app::TIMER_WAVE;
use crate::app::TIMER_WINDOWS;
use crate::app::WM_APPS;
use crate::app::WM_AUDIO;
use crate::app::WM_BLUETOOTH;
use crate::app::WM_BRIGHTNESS;
use crate::app::WM_CONFIG;
use crate::app::WM_DESKTOPS;
use crate::app::WM_ENGINE_WALLPAPER;
use crate::app::WM_LANGUAGE;
use crate::app::WM_LOCK_KEYS;
use crate::app::WM_LYRICS;
use crate::app::WM_MEDIA;
use crate::app::WM_NETWORK;
use crate::app::WM_STAR_PLAY;
use crate::app::WM_STAR_TOGGLE;
use crate::app::WM_SYSTEM_OSD;
use crate::app::WM_WALLPAPER;
use crate::app::WM_WORKER;
use crate::app::handlers::audio_net::clicked_outside;
use crate::app::handlers::windowing::full_screen_app;
use crate::app::handlers::windowing::windows_panel_in_front;
use crate::bluetooth;
use crate::events::Event;
use crate::hotkeys;
use crate::media;
use crate::screen::BarDrop;
use crate::screen::Drag;
use crate::strings;
use crate::ui::HitKind;
use kromashell_shell::desktops;
use kromashell_shell::status::AudioWatch;
use kromashell_shell::taskbar;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::Instant;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_BACK;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_DOWN;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_END;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_HOME;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_LEFT;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_NEXT;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_PRIOR;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_RETURN;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_RIGHT;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_TAB;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_UP;
use windows::Win32::UI::WindowsAndMessaging::KillTimer;
use windows::Win32::UI::WindowsAndMessaging::SetTimer;

/// A mouse movement is waiting to be looked at (set by `WM_INPUT`, cleared
/// when handled), so a burst of them makes one event.
pub(in crate::app) static POINTER_PENDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Raw mouse input could not be had: the pointer poll always runs.
pub(in crate::app) static NO_RAW_MOUSE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub(in crate::app) fn is_windows_arrow(vk: u16, win: bool) -> bool {
    win && matches!(vk, 0x25..=0x28)
}

impl App {
    pub fn handle(&mut self, event: Event) {
        let now = Instant::now();
        let confirming = self.state.confirm_power.is_some();
        // While the power confirmation shows, desktop windows stay out of the
        // way: the modal on the screens owns the pointer.
        if confirming {
            let on_desk = match &event {
                Event::MouseMove { hwnd, .. }
                | Event::MouseDown { hwnd, .. }
                | Event::MouseUp { hwnd, .. }
                | Event::Wheel { hwnd, .. }
                | Event::Deactivated { hwnd } => self.desk_index(*hwnd).is_some(),
                _ => false,
            };
            if on_desk {
                return;
            }
        }
        // The desktop's own windows.
        match event {
            Event::MouseMove { hwnd, x, y } if let Some(i) = self.desk_index(hwnd) => {
                return self.desk_mouse_move(i, x, y);
            }
            Event::MouseDown { hwnd, x, y, right } if let Some(i) = self.desk_index(hwnd) => {
                return self.desk_mouse_down(i, x, y, right);
            }
            Event::MouseUp { hwnd, x, y, right } if let Some(i) = self.desk_index(hwnd) => {
                return self.desk_mouse_up(i, x, y, right);
            }
            Event::Wheel { hwnd, x, y, delta } if let Some(i) = self.desk_index(hwnd) => {
                self.desk_wheel(i, x, y, delta);
                self.desk_scroll(i, x, y, delta);
            }
            Event::Deactivated { hwnd } if self.desk_index(hwnd).is_some() => {
                return self.finish_note();
            }
            Event::Key { vk, ctrl, .. } if !confirming && self.note_key(vk, ctrl) => return,
            Event::Key { vk, ctrl, .. } if !confirming && self.desk_key(vk, ctrl) => return,
            Event::Char(c) if !confirming && self.note_char(c) => return,
            _ => {}
        }
        match event {
            // The power confirmation owns the input: shortcuts and typing do
            // not reach the UI behind it. Enter and Escape are handled by
            // `key`, and pointer events land on the modal's own hits.
            Event::SuperTap
            | Event::Hotkey(_)
            | Event::Workspace(_)
            | Event::AppKey { .. }
            | Event::WinKey(_)
            | Event::VolumeKey(_)
            | Event::LanguageKey(_)
            | Event::Char(_)
                if confirming => {}
            Event::MouseMove { hwnd, x, y } => {
                if let Some(i) = self.screen_index(hwnd) {
                    let (lx, ly) = self.screens[i].to_logical(x, y);
                    if !confirming {
                        if let Some(drag) = self.screens[i].drag {
                            self.slide(drag, lx, ly);
                        }
                        self.drag_pin(i, lx, ly);
                        self.drag_to_bar(i, lx, ly);
                        self.drag_from_shelf(i, lx, ly);
                    }
                    self.pointer_moved(i, Some((lx, ly)));
                }
            }
            Event::MouseDown { hwnd, x, y, right } => {
                let Some(i) = self.screen_index(hwnd) else {
                    return;
                };
                let (lx, ly) = self.screens[i].to_logical(x, y);
                let screen = &mut self.screens[i];
                screen.pointer = Some((lx, ly));
                if right {
                    return;
                }
                if confirming {
                    // Only the confirmation's own hits answer while it shows.
                    let hit = screen
                        .hit_at(lx, ly, |k| matches!(k, HitKind::Click(_)))
                        .cloned();
                    screen.pressed = match hit.map(|h| h.kind) {
                        Some(HitKind::Click(action)) => Some(action),
                        _ => None,
                    };
                    screen.dirty = true;
                    return;
                }
                let hit = screen
                    .hit_at(lx, ly, |k| {
                        matches!(
                            k,
                            HitKind::Click(_) | HitKind::VSlider(_) | HitKind::HSlider(_)
                        )
                    })
                    .cloned();
                // A pinned app in the bar may be dragged to a new place.
                screen.pin_drag = screen
                    .bar_state
                    .app_tiles
                    .iter()
                    .find(|(tile, _)| tile.contains(lx, ly))
                    .and_then(|(_, app)| self.win.pins.iter().position(|p| p.owns(&app.app_id)))
                    .map(|index| crate::screen::PinDrag {
                        index,
                        from: (lx, ly),
                        moving: false,
                    });
                // A file on the shelf may be dragged out of KromaShell.
                screen.shelf_drag = match hit.as_ref().map(|h| &h.kind) {
                    Some(HitKind::Click(Action::OpenPath(path)))
                        if screen.dashboard.wanted && self.state.shelf.items.contains(path) =>
                    {
                        Some(crate::screen::ShelfDrag {
                            path: path.clone(),
                            from: (lx, ly),
                        })
                    }
                    _ => None,
                };
                // An app in the launcher may be dragged onto the bar.
                screen.launch_drag = match hit.as_ref().map(|h| &h.kind) {
                    Some(HitKind::Click(action)) => self.launcher.app_of(action),
                    _ => None,
                }
                .map(|app_id| crate::screen::LaunchDrag {
                    app_id,
                    from: (lx, ly),
                    at: (lx, ly),
                    moving: false,
                });
                match hit.map(|h| (h.rect, h.kind)) {
                    Some((_, HitKind::Click(action))) => screen.pressed = Some(action),
                    Some((rect, HitKind::VSlider(slider))) => {
                        let drag = Drag {
                            rect,
                            slider,
                            horizontal: false,
                        };
                        screen.drag = Some(drag);
                        self.slide(drag, lx, ly);
                    }
                    Some((rect, HitKind::HSlider(slider))) => {
                        let drag = Drag {
                            rect,
                            slider,
                            horizontal: true,
                        };
                        screen.drag = Some(drag);
                        self.slide(drag, lx, ly);
                    }
                    _ => {}
                }
                self.screens[i].dirty = true;
            }
            Event::MouseUp { hwnd, x, y, right } => {
                let Some(i) = self.screen_index(hwnd) else {
                    return;
                };
                let (lx, ly) = self.screens[i].to_logical(x, y);
                if confirming {
                    // The modal owns the pointer: let go of any drag and only
                    // answer its own buttons and scrim.
                    let screen = &mut self.screens[i];
                    screen.drag = None;
                    screen.shelf_drag = None;
                    screen.bar_drop = None;
                    screen.desk_ghost = None;
                    screen.launch_drag = None;
                    screen.pin_drag = None;
                    let pressed = screen.pressed.take();
                    screen.dirty = true;
                    let released = screen
                        .hit_at(lx, ly, |k| matches!(k, HitKind::Click(_)))
                        .and_then(|h| match &h.kind {
                            HitKind::Click(action) => Some(action.clone()),
                            _ => None,
                        });
                    if !right
                        && let (Some(pressed), Some(released)) = (pressed, released)
                        && pressed == released
                    {
                        self.perform(pressed);
                    }
                    return;
                }
                let screen = &mut self.screens[i];
                screen.drag = None;
                screen.shelf_drag = None;
                let pressed = screen.pressed.take();
                screen.dirty = true;
                screen.bar_drop = None;
                screen.desk_ghost = None;
                // An app from the launcher, or desktop items, let go: pinned
                // when over the bar; a drag elsewhere does nothing.
                let side = self.config.bar.side;
                // Over an app folder: into it, not the pins.
                let drop = screen.drop_at(lx, ly, side);
                if let Some(drag) = screen.launch_drag.take().filter(|d| d.moving) {
                    match drop {
                        Some(BarDrop::Folder(k)) => self.add_to_folder(k, &drag.app_id),
                        Some(BarDrop::Pins) => self.pin_app(&drag.app_id),
                        None => self.app_to_desktop(i, &drag.app_id, (x, y)),
                    }
                    return;
                }
                if self.desk.icon_drag.as_ref().is_some_and(|d| d.moved) {
                    let drag = self.desk.icon_drag.take();
                    if let (Some(drop), Some(drag)) = (drop, drag) {
                        self.drop_on_bar(drop, &drag.ids);
                    }
                    self.mark_desks_dirty();
                    return;
                }
                let screen = &mut self.screens[i];
                // A pinned app dropped in its new place: the order is kept.
                if screen.pin_drag.take().is_some_and(|d| d.moving) {
                    let pins = self.win.pins.clone();
                    self.store_pins(&pins);
                    return;
                }
                if right {
                    self.app_menu(i, lx, ly, x, y);
                    return;
                }
                let released = screen
                    .hit_at(lx, ly, |k| matches!(k, HitKind::Click(_)))
                    .and_then(|h| match &h.kind {
                        HitKind::Click(action) => Some(action.clone()),
                        _ => None,
                    });
                let battery_outside = screen.battery.wanted
                    && clicked_outside(
                        screen.placements.battery.content,
                        (lx, ly),
                        released.as_ref(),
                        &Action::ToggleBattery,
                    );
                let inbox_outside = screen.inbox.wanted
                    && clicked_outside(
                        screen.placements.inbox.content,
                        (lx, ly),
                        released.as_ref(),
                        &Action::ToggleInbox,
                    );
                if battery_outside {
                    self.close_battery();
                }
                if inbox_outside {
                    self.close_inbox();
                }
                if pressed.is_none() && released.is_none() && self.click_through_frame(i, lx, ly) {
                    return;
                }
                if let (Some(pressed), Some(released)) = (pressed, released)
                    && pressed == released
                {
                    self.perform(pressed);
                }
            }
            Event::Wheel { hwnd, x, y, delta } => {
                let Some(i) = self.screen_index(hwnd) else {
                    return;
                };
                if confirming {
                    return;
                }
                let screen = &self.screens[i];
                // Wheel coordinates are screen coordinates.
                let (lx, ly) = screen.to_logical(x - screen.rect.left, y - screen.rect.top);
                let up = delta > 0;
                let target = screen
                    .hit_at(lx, ly, |k| matches!(k, HitKind::Scroll(_)))
                    .and_then(|h| match &h.kind {
                        HitKind::Scroll(action) => Some(action.clone()),
                        _ => None,
                    });
                let step = if up { 1 } else { -1 };
                match target {
                    Some(Action::VolumeStep(_)) => self.perform(Action::VolumeStep(step)),
                    Some(Action::AppVolumeStep(id, _)) => {
                        self.perform(Action::AppVolumeStep(id, step));
                    }
                    Some(Action::BrightnessStep(m, _)) => {
                        self.perform(Action::BrightnessStep(m, step))
                    }
                    Some(Action::StepDesktop(_)) => self.perform(Action::StepDesktop(-step)),
                    Some(Action::Media(media::Control::Source(_))) => {
                        self.perform(Action::Media(media::Control::Source(-step)));
                    }
                    Some(Action::CalendarMonth(_)) => self.perform(Action::CalendarMonth(-step)),
                    Some(Action::LyricsOffset(_)) => self.perform(Action::LyricsOffset(step)),
                    Some(Action::InboxScroll(_)) => self.perform(Action::InboxScroll(-step)),
                    Some(Action::ShelfScroll(_)) => self.perform(Action::ShelfScroll(-step)),
                    Some(Action::LauncherListScroll(_)) => {
                        self.perform(Action::LauncherListScroll(-step));
                    }
                    Some(Action::LauncherSelect(_)) => {
                        self.launcher.scroll(-step);
                        self.request_wall_thumbs();
                        self.request_visible_icons();
                        self.mark_all_dirty();
                    }
                    _ => {}
                }
            }
            // The pointer gone off the shell: what follows it closes at once.
            Event::MouseLeave { .. } => self.poll_pointer(),
            Event::Key {
                vk,
                ctrl,
                shift,
                win,
            } => self.key(vk, ctrl, shift, win),
            Event::Char(c) => {
                if self.screens.iter().any(|s| s.wifi.wanted) {
                    let view = &mut self.state.wifi;
                    if view.asks_password
                        && view.selected.is_some()
                        && view.joining.is_none()
                        && !c.is_control()
                        && view.password.chars().count() < 64
                    {
                        view.password.push(c);
                        self.mark_all_dirty();
                    }
                    return;
                }
                if self.screens.iter().any(|s| s.launcher.wanted) {
                    self.launcher.type_text(&c.to_string());
                    self.refresh_launcher();
                }
            }
            Event::Deactivated { hwnd } => {
                if self.input.keyboard == Some(hwnd) && self.input.start_replaced.is_none() {
                    self.close_keyboard_drawers();
                }
            }
            Event::Command(command) => self.command(&command),
            Event::Service(message) => self.service(message),
            Event::SettingChange { action, area } => {
                // SPI_SETDESKWALLPAPER
                if action == 0x0014 {
                    self.wallpaper_changed(false);
                }
                // SPI_SETWORKAREA: desktop icons follow the free space, and
                // a reservation Windows dropped is put back.
                if action == 0x002F {
                    for desk in &mut self.desk.desks {
                        desk.dirty = true;
                    }
                    self.repair_reservation();
                }
                if area == "ImmersiveColorSet" {
                    self.recompute_theme();
                }
            }
            Event::DisplayChange => self.follow_displays(),
            Event::FilesOver(over) => {
                self.state.shelf.receiving = over;
                self.mark_all_dirty();
            }
            Event::FilesDropped(taken) => {
                self.keep_on_shelf(taken);
            }
            Event::DeskDragged { hwnd, at } => self.desk_dragged(hwnd, at),
            Event::DeskDropped { hwnd, at, files } => self.desk_dropped(hwnd, at, &files),
            Event::PointerMoved => {
                POINTER_PENDING.store(false, Ordering::Release);
                let now = Instant::now();
                self.input.pointer_seen = now;
                if self
                    .input
                    .pointer_polled
                    .is_some_and(|at| now.duration_since(at) < POINTER_EVERY)
                {
                    // Looked a moment ago: once more shortly, for where it
                    // ends up.
                    if !self.input.pointer_timer {
                        self.input.pointer_timer = true;
                        // SAFETY: One-shot timer on our window.
                        unsafe {
                            SetTimer(
                                Some(self.control),
                                TIMER_POINTER,
                                POINTER_EVERY.as_millis() as u32,
                                None,
                            );
                        }
                    }
                } else {
                    self.input.pointer_polled = Some(now);
                    self.poll_pointer();
                    self.desk_poll();
                }
            }
            Event::Timer(TIMER_DWELL) => {
                // SAFETY: One-shot: stop it.
                unsafe {
                    let _ = KillTimer(Some(self.control), TIMER_DWELL);
                }
                self.poll_pointer();
            }
            Event::Timer(TIMER_BAR) => {
                // SAFETY: One-shot: stop it.
                unsafe {
                    let _ = KillTimer(Some(self.control), TIMER_BAR);
                }
                self.poll_pointer();
            }
            Event::Timer(TIMER_POINTER) => {
                // SAFETY: One-shot: stop it.
                unsafe {
                    let _ = KillTimer(Some(self.control), TIMER_POINTER);
                }
                self.input.pointer_timer = false;
                self.input.pointer_polled = Some(Instant::now());
                self.poll_pointer();
                self.desk_poll();
            }
            Event::Timer(TIMER_POLL) => {
                let now = Instant::now();
                let dashboard_visible = self.screens.iter().any(|screen| {
                    screen.dashboard.wanted
                        && !screen.is_fullscreen
                        && screen.dash_state.page == crate::modules::dashboard::Page::Dashboard
                });
                if dashboard_visible
                    && now.duration_since(self.input.dashboard_tick) >= Duration::from_millis(100)
                {
                    self.input.dashboard_tick = now;
                    for screen in &mut self.screens {
                        if screen.dashboard.wanted
                            && !screen.is_fullscreen
                            && screen.dash_state.page == crate::modules::dashboard::Page::Dashboard
                        {
                            screen.dirty = true;
                        }
                    }
                }
                // The sound, for the visualizers and the neon frame (the
                // desktop's widgets redraw on their own while music plays).
                if let Some(spectrum) = &self.playback.spectrum {
                    self.state.spectrum = spectrum.frame_at(now);
                    // Not behind a full-screen app, where it doesn't show.
                    let dashboard_music = self.screens.iter().any(|screen| {
                        screen.dashboard.wanted
                            && matches!(
                                screen.dash_state.page,
                                crate::modules::dashboard::Page::Dashboard
                            )
                    });
                    let neon = self.neon_shows();
                    let bar_music = self.bar_music();
                    // The frame and the bar follow the music at a calmer
                    // rate than the pointer poll: each redraw covers whole
                    // screens, and 30 a second kept a core busy.
                    let every = crate::pace::frame(match self.config.appearance.performance() {
                        kromashell_config::Performance::Max => 125,
                        kromashell_config::Performance::Balanced => 66,
                        kromashell_config::Performance::Visual => 33,
                    });
                    let every = Duration::from_millis(every.into());
                    let centre = self.screens.iter().any(|s| s.session.wanted);
                    let due =
                        dashboard_music || now.duration_since(self.playback.music_tick) >= every;
                    if due && (neon || bar_music || dashboard_music || centre) {
                        self.playback.music_tick = now;
                        for screen in &mut self.screens {
                            let music_page = screen.dashboard.wanted
                                && matches!(
                                    screen.dash_state.page,
                                    crate::modules::dashboard::Page::Dashboard
                                );
                            screen.dirty |=
                                !screen.is_fullscreen && (music_page || screen.session.wanted);
                            screen.tick |= !screen.is_fullscreen && (neon || bar_music);
                        }
                    }
                }
                // The charger's animation and notice run for a moment.
                if self.state.plug.is_some_and(|(_, at)| {
                    at.elapsed() < crate::modules::battery::PLUG_SHOWN + Duration::from_millis(150)
                }) {
                    for screen in &mut self.screens {
                        screen.dirty = true;
                    }
                }
                // So does a notice.
                if let Some(notice) = &self.state.notice {
                    if !notice.alive(now) {
                        self.state.notice = None;
                    }
                    for screen in &mut self.screens {
                        screen.dirty = true;
                    }
                }
                // The Wi-Fi and Bluetooth panels' spinners turn while they
                // work.
                if self.state.wifi.scanning || self.state.wifi.joining.is_some() {
                    for screen in &mut self.screens {
                        screen.dirty |= screen.wifi.wanted
                            || (screen.session.wanted && self.state.wifi.joining.is_some());
                    }
                }
                if self.state.bt_panel.searching || self.state.bt_panel.busy.is_some() {
                    for screen in &mut self.screens {
                        screen.dirty |= screen.bluetooth.wanted;
                    }
                }
                // A wallpaper's card growing and a command's status, and the
                // gallery's pictures, read as they come into view.
                if self.launcher.animating(Instant::now()) {
                    for screen in &mut self.screens {
                        screen.dirty |= screen.launcher.wanted;
                    }
                }
                if self.screens.iter().any(|s| s.launcher.wanted) {
                    self.request_wall_thumbs();
                }
                // The launcher's Settings button breathes until it is used.
                if !self.config.launcher.settings_seen {
                    for screen in &mut self.screens {
                        screen.dirty |= screen.launcher.wanted;
                    }
                }
                self.poll_pointer();
                self.desk_poll();
            }
            Event::Timer(TIMER_SECOND) => {
                self.second();
                self.look_at_corners();
                // Wallpaper Engine starting or closing, while KromaShell runs:
                // a look at the process list every few seconds (cheap).
                if self.wall.engine_checked.elapsed() >= ENGINE_CHECK {
                    self.wall.engine_checked = Instant::now();
                    let folder = kromashell_shell::wallpaper::engine_showing();
                    if folder.is_some() != self.state.engine {
                        // Nothing is played over it: the user is told.
                        if folder.is_some() && self.state.live {
                            self.tell(
                                crate::modules::notice::Kind::Info,
                                strings::word("wall_engine_took_over"),
                                strings::word("wall_engine_took_over_body"),
                            );
                        } else if folder.is_some() && self.music_wall() {
                            self.tell(
                                crate::modules::notice::Kind::Info,
                                strings::word("wall_engine_took_over"),
                                strings::word("music_wall_waits_body"),
                            );
                        }
                        self.engine_changed(folder);
                        self.sync_live();
                    }
                }
                // The screen sample ages: take it again now and then, unless
                // something full-screen is in front.
                if self.config.desktop.sample_screen
                    && !self.config.desktop.wallpaper
                    && self.win.captured_at.elapsed() >= CAPTURE_REFRESH
                    && !full_screen_app()
                {
                    self.win.captured_at = Instant::now();
                    self.wallpaper_changed(true);
                }
            }
            Event::Timer(TIMER_WINDOWS) => {
                // SAFETY: One-shot: stop it.
                unsafe {
                    let _ = KillTimer(Some(self.control), TIMER_WINDOWS);
                }
                self.refresh_desktops();
                self.see_maximized();
                self.keep_desks_low();
                self.look_for_cover();
            }
            Event::Timer(TIMER_WALLPAPER) => {
                // SAFETY: One-shot: stop it.
                unsafe {
                    let _ = KillTimer(Some(self.control), TIMER_WALLPAPER);
                }
                let force = std::mem::take(&mut self.wall.forced);
                self.wallpaper_changed(force);
            }
            Event::Timer(TIMER_APPS) => {
                // SAFETY: One-shot: stop it.
                unsafe {
                    let _ = KillTimer(Some(self.control), TIMER_APPS);
                }
                self.reload_apps();
            }
            Event::Timer(TIMER_LYRICS) => self.sync_lyrics(),
            Event::Timer(TIMER_DESK_ANIM) => self.desk_anim_tick(),
            Event::Timer(TIMER_BLINK) => {
                // SAFETY: One-shot: stop it.
                unsafe {
                    let _ = KillTimer(Some(self.control), TIMER_BLINK);
                }
            }
            Event::Timer(TIMER_LOGO) => {
                if self.input.logo_running
                    && let Some((_, logo)) = &self.state.logo
                {
                    let (_, left) = logo.frame(now);
                    let next =
                        kromashell_core::anim::next_tick(left, crate::pace::frame(LOGO_EVERY));
                    // SAFETY: Retimes our own window's timer.
                    unsafe { SetTimer(Some(self.control), TIMER_LOGO, next, None) };
                }
                let border = self.config.frame_depth();
                for screen in &mut self.screens {
                    screen.tick |= crate::app::lifecycle::shows_logo(screen, border);
                }
            }
            Event::Timer(TIMER_WAVE) => {
                for screen in &mut self.screens {
                    screen.dirty |= screen.lyrics.wanted;
                }
            }
            Event::Timer(TIMER_KEYBOARD) => {
                // SAFETY: One-shot: stop it.
                unsafe {
                    let _ = KillTimer(Some(self.control), TIMER_KEYBOARD);
                }
                self.poll_pointer();
            }
            Event::Timer(TIMER_START) => self.replace_start_menu(),
            Event::Timer(TIMER_LANGUAGE) => {
                // SAFETY: One-shot: stop it.
                unsafe {
                    let _ = KillTimer(Some(self.control), TIMER_LANGUAGE);
                }
                self.check_language();
            }
            Event::Timer(TIMER_OSD) => {
                // SAFETY: One-shot: stop it.
                unsafe {
                    let _ = KillTimer(Some(self.control), TIMER_OSD);
                }
                self.hover(now);
            }
            Event::Timer(TIMER_NUMBERS) => {
                // SAFETY: One-shot: stop it.
                unsafe {
                    let _ = KillTimer(Some(self.control), TIMER_NUMBERS);
                }
                // They are what the Windows key opens: not while it goes to
                // desktops.
                self.show_app_numbers(hotkeys::win_held() && !hotkeys::number_desktops());
            }
            Event::Timer(_) => {}
            Event::SuperTap | Event::Hotkey(hotkeys::HOTKEY_LAUNCHER) => self.toggle_launcher(),
            Event::Hotkey(hotkeys::HOTKEY_SESSION) => self.toggle_session(),
            Event::Hotkey(id) if id >= hotkeys::HOTKEY_COMMANDS => {
                self.run_shortcut((id - hotkeys::HOTKEY_COMMANDS) as usize);
            }
            Event::Hop(index) => desktops::hop(index),
            Event::Workspace(index) => desktops::go_to(index),
            Event::AppKey { index, new } => self.app_key(index, new),
            Event::WinKey(down) => {
                // SAFETY: One-shot timer on our own window.
                unsafe {
                    if down {
                        SetTimer(Some(self.control), TIMER_NUMBERS, 350, None);
                    } else {
                        let _ = KillTimer(Some(self.control), TIMER_NUMBERS);
                    }
                }
                if !down {
                    self.show_app_numbers(false);
                }
            }
            Event::VolumeKey(0) => {
                self.perform(Action::ToggleMute);
                self.show_osd();
            }
            Event::VolumeKey(step) => self.perform(Action::VolumeStep(step)),
            Event::LanguageKey(step) => {
                self.refresh_keyboard();
                if let Some(layout) = self.state.keyboard.step(step) {
                    self.set_keyboard(layout);
                    self.show_keyboard_languages(KEYBOARD_SHOWN);
                }
            }
            Event::Hotkey(_) => {}
            Event::Foreground => {
                if hotkeys::start_off()
                    && self.input.start_replaced.is_none()
                    && windows_panel_in_front()
                {
                    self.input.start_checks = START_CHECKS;
                    self.replace_start_menu();
                }
                self.refresh_keyboard();
                self.refresh_active();
                self.keep_desks_low();
                self.look_for_cover();
            }
            Event::Reordered => {
                if self.keep_desks_low() {
                    self.look_for_cover();
                }
            }
            Event::WindowsChanged => {
                // Bursts of window events: refresh once they settle.
                // SAFETY: Timer on our own window.
                unsafe {
                    SetTimer(Some(self.control), TIMER_WINDOWS, 250, None);
                }
            }
            // The shell's own call for tray icons: nothing restarted, but
            // Explorer may forget the AppBars on hearing it.
            Event::TaskbarCreated if crate::tray_host::announced_recently() => {
                self.reserve_space_with(true);
            }
            Event::TaskbarCreated => {
                self.watch_taskbar();
                if self.config.general.replace_taskbar {
                    taskbar::take_over();
                }
                // Explorer restarted and forgot every AppBar.
                self.reserve_space_with(true);
                // Apps showed their icons to the new Explorer: ahead of it
                // again, the shell asks them once more.
                if let Some(host) = &self.win.tray_host {
                    host.keep_first();
                    host.announce();
                }
            }
            Event::CheckGpu => {
                self.check_gpu();
            }
            Event::Quit => self.quit = true,
        }
    }

    pub(in crate::app) fn key(&mut self, vk: u16, ctrl: bool, shift: bool, win: bool) {
        // The confirmation owns the keyboard while it shows: Enter confirms,
        // Escape cancels, and nothing else reaches the UI behind it.
        if self.state.confirm_power.is_some() {
            if vk == VK_ESCAPE.0 {
                self.perform(Action::CancelPower);
            } else if vk == VK_RETURN.0
                // Not the same press that asked for it (from the launcher),
                // repeating while it is held.
                && self
                    .state
                    .confirm_power
                    .is_some_and(|c| c.at.elapsed() > Duration::from_millis(700))
            {
                self.perform(Action::ConfirmPower);
            }
            return;
        }
        // Windows owns Win+Arrow for Snap and virtual desktop navigation.
        // Do not let an active keyboard drawer treat those arrows as UI input.
        if is_windows_arrow(vk, win) {
            return;
        }
        let launcher_open = self.screens.iter().any(|s| s.launcher.wanted);
        let session_open = self.screens.iter().any(|s| s.session.wanted);
        let gallery = self.launcher.in_gallery();
        let row = crate::modules::gallery::COLUMNS as i32;
        let vk = windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(vk);
        if self.screens.iter().any(|s| s.wifi.wanted) && self.wifi_key(vk, ctrl) {
            return;
        }
        if self.screens.iter().any(|s| s.bluetooth.wanted) && vk == VK_ESCAPE {
            if self.state.bt_panel.selected.take().is_none() {
                self.close_keyboard_drawers();
            }
            self.mark_all_dirty();
            return;
        }
        if launcher_open {
            match vk {
                VK_ESCAPE | VK_BACK
                    if self.launcher.home
                        && self.launcher.view != crate::modules::launcher::View::Categories =>
                {
                    self.launcher
                        .show(crate::modules::launcher::View::Categories);
                }
                VK_ESCAPE => {
                    self.close_keyboard_drawers();
                    self.return_focus();
                }
                VK_RETURN => self.perform(Action::LauncherRun(self.launcher.selected)),
                VK_UP if self.launcher.home => self.launcher.move_grid(0, -1),
                VK_DOWN if self.launcher.home => self.launcher.move_grid(0, 1),
                VK_LEFT if self.launcher.home => self.launcher.move_grid(-1, 0),
                VK_RIGHT if self.launcher.home => self.launcher.move_grid(1, 0),
                VK_LEFT if gallery => self.launcher.move_selection(-1),
                VK_RIGHT if gallery => self.launcher.move_selection(1),
                VK_UP if gallery => self.launcher.move_selection(-row),
                VK_DOWN if gallery => self.launcher.move_selection(row),
                VK_PRIOR => self.launcher.page(-1),
                VK_NEXT => self.launcher.page(1),
                VK_HOME => self.launcher.move_selection(i32::MIN / 2),
                VK_END => self.launcher.move_selection(i32::MAX / 2),
                VK_UP => self.launcher.move_selection(-1),
                VK_DOWN => self.launcher.move_selection(1),
                VK_TAB => self.launcher.move_selection(if shift { -1 } else { 1 }),
                VK_BACK => {
                    self.launcher.backspace(ctrl);
                    self.refresh_launcher();
                }
                _ if ctrl && vk.0 == u16::from(b'J') => self.launcher.move_selection(1),
                _ if ctrl && vk.0 == u16::from(b'K') => self.launcher.move_selection(-1),
                _ => return,
            }
            self.request_wall_thumbs();
            self.request_visible_icons();
        } else if session_open {
            match vk {
                VK_ESCAPE => self.close_keyboard_drawers(),
                VK_UP | VK_LEFT => self.session.move_focus(-1),
                VK_DOWN | VK_RIGHT | VK_TAB => self.session.move_focus(if shift { -1 } else { 1 }),
                VK_RETURN => {
                    // Nothing chosen with the arrows: Enter does nothing.
                    if let Some(at) = self.session.focused {
                        let (action, _) = crate::modules::session::BUTTONS[at];
                        self.perform(Action::Session(action));
                    }
                }
                _ => return,
            }
        }
        self.mark_all_dirty();
    }

    pub(in crate::app) fn service(&mut self, message: u32) {
        match message {
            WM_AUDIO => {
                let before = self.state.volume;
                self.state.volume = self.playback.audio.as_mut().and_then(AudioWatch::volume);
                let dragging = self.screens.iter().any(|s| s.drag.is_some());
                if before.is_some() && before != self.state.volume && !dragging {
                    self.show_osd();
                }
            }
            WM_NETWORK => self.state.network = Some(kromashell_shell::status::network()),
            WM_BLUETOOTH => {
                self.state.bluetooth = self
                    .playback
                    .bluetooth
                    .as_ref()
                    .map(bluetooth::Monitor::is_on)
            }
            WM_MEDIA => {
                self.state.media = self
                    .playback
                    .media
                    .as_ref()
                    .and_then(media::Watch::snapshot);
                self.update_ambient();
                self.sync_lyrics();
            }
            WM_LYRICS => {
                if let Some(fetcher) = &mut self.playback.lyrics {
                    fetcher.collect();
                }
                self.sync_lyrics();
            }
            WM_DESKTOPS => {
                if let Some(watch) = &mut self.win.desktops_watch {
                    watch.arm();
                }
                self.refresh_desktops();
            }
            WM_WALLPAPER => {
                if let Some(watch) = &mut self.wall.watch {
                    watch.arm();
                }
                // SAFETY: One-shot timer on our window, restarted by each change.
                unsafe {
                    SetTimer(Some(self.control), TIMER_WALLPAPER, 400, None);
                }
            }
            WM_ENGINE_WALLPAPER => {
                if let Some(watch) = &mut self.wall.engine_watch {
                    watch.arm();
                }
                // Wallpaper Engine's file changed, not Windows' wallpaper:
                // its stamp would drop the change, so force the re-read.
                self.wall.forced = true;
                // SAFETY: One-shot timer on our window, restarted by each change.
                unsafe {
                    SetTimer(Some(self.control), TIMER_WALLPAPER, 400, None);
                }
            }
            WM_APPS => {
                if let Some(watch) = &mut self.win.apps_watch {
                    watch.arm();
                }
                // SAFETY: One-shot timer on our window, restarted by each change
                // so an installer burst triggers one app enumeration.
                unsafe {
                    SetTimer(Some(self.control), TIMER_APPS, 600, None);
                }
            }
            WM_LOCK_KEYS => self.refresh_lock_keys(),
            WM_LANGUAGE => {
                self.refresh_keyboard();
                self.show_keyboard_languages(KEYBOARD_SHOWN);
            }
            WM_STAR_PLAY => self.perform(Action::StarPlay),
            // An arrow on Star Play: the other answer.
            WM_STAR_TOGGLE => {
                if let Some(overlay) = self.state.overlay
                    && overlay.waiting(Instant::now())
                {
                    self.state.overlay = Some(overlay.toggled(Instant::now()));
                    self.mark_all_dirty();
                }
            }
            WM_SYSTEM_OSD => {
                // The brightness keys change it behind the shell's back:
                // read it again (the volume has its own notification).
                self.playback.brightness_key = Some(Instant::now());
                self.read_brightness();
                self.show_osd();
            }
            // Over a full-screen app Windows may not bring its indicator up,
            // which is what tells of the brightness keys elsewhere.
            WM_BRIGHTNESS => {
                if self.screens.iter().any(|s| s.is_fullscreen) {
                    self.playback.brightness_key = Some(Instant::now());
                    self.read_brightness();
                }
            }
            WM_CONFIG => {
                self.reload_config();
                self.sync_lyrics();
            }
            crate::state::WM_ICONS => {
                if self.state.icons.receive() {
                    self.mark_all_dirty();
                }
            }
            WM_WORKER => self.receive_work(),
            _ => {}
        }
        self.mark_all_dirty();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_windows_arrow_matches_only_win_plus_arrows() {
        for vk in [0x25, 0x26, 0x27, 0x28] {
            assert!(is_windows_arrow(vk, true));
            assert!(!is_windows_arrow(vk, false));
        }
        assert!(!is_windows_arrow(0x24, true));
        assert!(!is_windows_arrow(0x41, true));
    }
}
