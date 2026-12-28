use crate::actions::Action;
use crate::app::App;
use crate::app::BAR_LEFT;
use crate::app::EDGE_DWELL;
use crate::app::KEYBOARD_LEFT;
use crate::app::LOGO_EVERY;
use crate::app::OSD_DWELL;
use crate::app::POINTER_LINGER;
use crate::app::PREVIEW_DWELL;
use crate::app::REST_AFTER;
use crate::app::TIMER_BAR;
use crate::app::TIMER_DWELL;
use crate::app::TIMER_LOGO;
use crate::app::TIMER_POLL;
use crate::app::TIMER_WAVE;
use crate::app::UPDATE_DONE_SHOWN;
use crate::app::handlers::events::NO_RAW_MOUSE;
use crate::app::handlers::launcher::BarSpot;
use crate::app::handlers::windowing::mouse_button_held;
use crate::app::ipc::bubble_reached;
use crate::app::lifecycle::shows_logo;
use crate::app::screen_walls;
use crate::hotkeys;
use crate::modules::Edge;
use crate::modules::bar;
use crate::state::Clock;
use crate::strings;
use crate::tokens::Tokens;
use kromashell_config::Side;
use kromashell_shell::session as shell_session;
use kromashell_shell::system;
use kromashell_shell::taskbar;
use kromashell_shell::tracker;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::Instant;
use windows::Win32::Foundation::HWND;
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
use windows::Win32::UI::WindowsAndMessaging::KillTimer;
use windows::Win32::UI::WindowsAndMessaging::SetTimer;

/// The desktop layers, hidden for a capture and shown again when this goes
/// out of scope - even if the capture panics midway.
pub(in crate::app) struct HiddenLayers {
    pub(in crate::app) layers: Vec<isize>,
}

impl HiddenLayers {
    pub(in crate::app) fn hide(layers: Vec<isize>) -> Self {
        use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
        for &layer in &layers {
            // SAFETY: Hides our own windows only.
            unsafe {
                let _ = ShowWindow(HWND(layer as *mut _), SW_HIDE);
            }
        }
        Self { layers }
    }
}

impl Drop for HiddenLayers {
    fn drop(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindow};
        for &layer in &self.layers {
            // SAFETY: Shows our own windows only.
            unsafe {
                let _ = ShowWindow(HWND(layer as *mut _), SW_SHOWNOACTIVATE);
            }
        }
    }
}

impl App {
    /// Once a second: the clock, battery, resources and the config file.
    pub(in crate::app) fn second(&mut self) {
        self.timer_tick(Instant::now());
        // Media progress changes at one-second precision in the dashboard.
        // Invalidate only that page on its visible tick; the renderer does
        // not need an animation frame for every playing track.
        let now = Instant::now();
        let media_visible = self.screens.iter().any(|screen| {
            screen.dashboard.wanted
                && matches!(
                    screen.dash_state.page,
                    crate::modules::dashboard::Page::Dashboard
                )
        });
        let media_advancing = media_visible
            && self
                .state
                .media
                .as_ref()
                .and_then(|track| track.timeline)
                .is_some_and(|timeline| timeline.advancing(now));
        if media_advancing {
            for screen in &mut self.screens {
                if screen.dashboard.wanted
                    && screen.dash_state.page == crate::modules::dashboard::Page::Dashboard
                {
                    screen.dirty = true;
                }
            }
        }
        // The gallery's pictures go once the launcher has closed.
        if self.launcher.gallery.is_some()
            && !self
                .screens
                .iter()
                .any(|s| s.launcher.wanted || s.launcher.progress(now) > 0.0)
        {
            self.launcher.clear();
            self.launcher.refresh(&self.state.apps, &self.config);
        }
        self.rest();
        self.keep_spectrum();
        // The volume mixer's list, kept fresh (it paces itself).
        self.mixer_tick();
        // The open Wi-Fi panel looks again now and then.
        let wifi_open = self.screens.iter().any(|s| s.wifi.wanted);
        if wifi_open
            && !self.state.wifi.scanning
            && self.state.wifi.joining.is_none()
            && self
                .playback
                .wifi_scanned
                .is_none_or(|at| at.elapsed() > Duration::from_secs(15))
        {
            self.wifi_work(|| None);
        }
        // The open Bluetooth panel looks at the paired devices now and then.
        let bluetooth_open = self.screens.iter().any(|s| s.bluetooth.wanted);
        if bluetooth_open
            && !self.state.bt_panel.searching
            && self.state.bt_panel.busy.is_none()
            && self
                .playback
                .bluetooth_looked
                .is_none_or(|at| at.elapsed() > Duration::from_secs(20))
        {
            self.bluetooth_work(|| None, false);
        }
        // The weather summary in the open dashboard, and the bar's weather
        // item, look the weather up on their own (the location lookup and
        // Open-Meteo see this machine's address).
        let dashboard_shown = self.screens.iter().any(|s| s.dashboard.wanted);
        if (dashboard_shown || self.bar_shows_weather()) && self.weather_stale() {
            self.weather_work();
        }
        let clock = Clock::now();
        // Some changes (a slideshow, Spotlight) may not announce themselves.
        if clock.second.is_multiple_of(10) {
            self.wallpaper_changed(false);
        }
        if self.bar_shows_claude()
            && (self.state.claude.is_none() || clock.second.is_multiple_of(30))
        {
            self.request_claude();
        }
        let show_seconds = self.config.bar.clock.show_seconds;
        let minute_changed =
            clock.minute != self.state.clock.minute || clock.day != self.state.clock.day;
        if minute_changed {
            self.mark_all_dirty();
        } else if show_seconds {
            for screen in &mut self.screens {
                screen.dirty = true;
            }
        }
        self.state.clock = clock;
        self.desk_second(minute_changed);
        let battery = system::battery();
        if battery != self.state.battery {
            let before = self.state.battery;
            self.state.battery = battery;
            if let (Some(before), Some(after)) = (before, battery) {
                let percent = format!("{} %", after.percent);
                if before.charging != after.charging {
                    self.state.plug = Some((after.charging, Instant::now()));
                    let word = if after.charging {
                        "battery_charging"
                    } else {
                        "plug_unplugged"
                    };
                    self.remember(
                        crate::data::inbox::Kind::Charger,
                        strings::word(word),
                        &percent,
                    );
                }
                if !after.charging && crate::data::inbox::went_low(before.percent, after.percent) {
                    self.tell_as(
                        crate::modules::notice::Kind::LowBattery,
                        crate::data::inbox::Kind::LowBattery,
                        &format!("{} · {percent}", strings::word("battery_low")),
                        strings::word("battery_low_body"),
                    );
                }
            }
            self.mark_all_dirty();
        }
        let resources_visible = self.screens.iter().any(|screen| {
            screen.dashboard.wanted
                && matches!(
                    screen.dash_state.page,
                    crate::modules::dashboard::Page::Dashboard
                )
        });
        if resources_visible {
            let usage = self.win.sampler.sample();
            if usage != self.state.usage {
                self.state.usage = usage;
                for screen in &mut self.screens {
                    if screen.dashboard.wanted
                        && matches!(
                            screen.dash_state.page,
                            crate::modules::dashboard::Page::Dashboard
                        )
                    {
                        screen.dirty = true;
                    }
                }
            }
        }
        // A window taken to another monitor by its program or by a key.
        if self.state.bars_differ(&self.config)
            && self.window_monitors() != self.state.window_monitors
        {
            self.refresh_desktops();
        }
        // A release of the Windows key the hook missed (the lock screen).
        if self.state.app_numbers && !hotkeys::win_held() {
            self.show_app_numbers(false);
        }
        self.refresh_keyboard();
        // Hand edits to shell.json apply live.
        let stamp = std::fs::metadata(&self.config_path)
            .and_then(|m| m.modified())
            .ok();
        if stamp != self.config_stamp {
            self.config_stamp = stamp;
            self.reload_config();
        }
        if self.config.general.replace_taskbar && taskbar::needs_visibility_repair() {
            taskbar::take_over();
        }
        // Windows restarted Start, or had not made it yet.
        if hotkeys::start_off() && kromashell_shell::start_menu::needs_hiding() {
            kromashell_shell::start_menu::hide();
        }
        if let Some(host) = &self.win.tray_host {
            host.keep_first();
        }
        if clock.second == 0 {
            self.remind_update();
            self.maybe_check_for_update();
        }
        if self
            .workers
            .update_done
            .is_some_and(|since| since.elapsed() >= UPDATE_DONE_SHOWN)
        {
            self.perform(Action::DismissUpdate);
        }
        let now = Instant::now();
        if let Some(live) = self.wall.live.as_mut() {
            live.sleep(now);
        }
        self.repair_screens();
        // In case Windows changed their order without a word.
        self.keep_desks_low();
        // Cheap (one monitor query each): a dropped reservation is put
        // back within a second, before maximized windows stay under the bar.
        self.repair_reservation();
        // Full-screen state also changes without a foreground change
        // (a video going full screen).
        for screen in &mut self.screens {
            let fullscreen = tracker::foreground_is_fullscreen(screen.rect);
            screen.set_fullscreen(fullscreen, self.config.appearance.anim(), now);
        }
    }

    pub(in crate::app) fn poll_pointer(&mut self) {
        let mut point = POINT::default();
        // SAFETY: Out-pointer is a valid local.
        if unsafe { GetCursorPos(&mut point) }.is_err() {
            return;
        }
        for i in 0..self.screens.len() {
            let s = &self.screens[i];
            let inside = point.x >= s.rect.left
                && point.x < s.rect.right
                && point.y >= s.rect.top
                && point.y < s.rect.bottom;
            let logical = inside.then(|| s.to_logical(point.x - s.rect.left, point.y - s.rect.top));
            // A slider let go where its release never reached us (the
            // capture taken by another window) is not held any more: it
            // would keep the control centre open.
            if self.screens[i].drag.is_some() && !mouse_button_held() {
                self.screens[i].drag = None;
            }
            self.pointer_moved(i, logical);
        }
    }

    pub(in crate::app) fn pointer_moved(&mut self, index: usize, pointer: Option<(f32, f32)>) {
        let screen = &mut self.screens[index];
        let previous_hit = screen
            .pointer
            .and_then(|(x, y)| screen.hit_at(x, y, |_| true).map(|h| h.rect));
        let hit = pointer.and_then(|(x, y)| screen.hit_at(x, y, |_| true).map(|h| h.rect));
        if previous_hit != hit {
            screen.dirty = true;
        }
        screen.pointer = pointer;
        screen.update_transparency(pointer);
        self.hover(Instant::now());
    }

    /// Opens and closes the drawers that follow the pointer.
    pub(in crate::app) fn hover(&mut self, now: Instant) {
        // The power confirmation covers the shell: nothing opens behind it.
        if self.state.confirm_power.is_some() {
            return;
        }
        let config = &self.config;
        let scale = config.appearance.anim();
        let rounding = config.border.rounding;
        let mut wanted_previews: Option<Vec<isize>> = None;
        let mut wanted_tray = false;
        let mut wanted_session = false;
        let mut wanted_dwell = false;
        let mut wanted_preview_dwell = false;
        let mut wanted_keyboard = false;
        let mut wanted_bar_left = false;
        // While something is carried over the bar only the folders open, to
        // take it.
        let carrying = self.desk.icon_drag.as_ref().is_some_and(|d| d.moved);
        for screen in &mut self.screens {
            let full_bar = bar::width_for(config, screen.scale);
            let pointer = screen.pointer;
            let bar_edge = Edge::from(config.bar.side);
            let p = screen.placements;
            // The buttons of a bar that is away are not there to rest on.
            let on_bar = pointer.filter(|_| config.bar.persistent || screen.bar_hovered);
            if screen.is_fullscreen {
                // Only the sliders come out, for a moment, when the volume or
                // the brightness changes: the pointer is the app's.
                let timed = screen.osd_state.until.is_some_and(|until| now < until);
                if screen.osd.wanted && !timed {
                    screen.osd.set(false, scale, now);
                    screen.dirty = true;
                }
                continue;
            }
            // Dashboard: the edge it opens from, and the drawer itself.
            if config.dashboard.enabled && config.dashboard.show_on_hover {
                let edge = Edge::from(config.dashboard.side);
                let open = p.dashboard_open;
                let open_len = match edge {
                    Edge::Top | Edge::Bottom => open.h,
                    Edge::Left | Edge::Right => open.w,
                };
                let clip_len = match edge {
                    Edge::Top | Edge::Bottom => p.dashboard.clip.h,
                    Edge::Left | Edge::Right => p.dashboard.clip.w,
                };
                let shown = if screen.dashboard.wanted {
                    clip_len.max(open_len * 0.5)
                } else {
                    0.0
                };
                // Not over an open launcher: the two would collide. Only the
                // top edge knows whether another monitor shares it.
                let shared = matches!(edge, Edge::Top) && screen.top_shared;
                // Nor over the second bar, or its button.
                let strip = screen.folder.wanted && screen.strip_over(open)
                    || pointer.is_some_and(|(x, y)| {
                        let mut tiles = screen.bar_state.folder_tiles.iter();
                        tiles.any(|(r, k)| *k == bar::MORE && r.contains(x, y))
                    });
                let reachable = (screen.dashboard.wanted || !shared)
                    && !screen.launcher.wanted
                    && (screen.dashboard.wanted || !strip);
                // The strip hugs the drawer's own edge of the hole, so it
                // stays outside the bar when they share a side.
                let inside = reachable
                    && pointer.is_some_and(|(x, y)| match edge {
                        Edge::Top => {
                            x >= open.x - rounding
                                && x <= open.right() + rounding
                                && y < open.y.max(3.0) + shown
                        }
                        Edge::Bottom => {
                            x >= open.x - rounding
                                && x <= open.right() + rounding
                                && y > open.bottom().min(p.size.1 - 3.0) - shown
                        }
                        Edge::Left => {
                            y >= open.y - rounding
                                && y <= open.bottom() + rounding
                                && x < open.x.max(3.0) + shown
                        }
                        Edge::Right => {
                            y >= open.y - rounding
                                && y <= open.bottom() + rounding
                                && x > open.right().min(p.size.0 - 3.0) - shown
                        }
                    });
                if screen.dashboard_pinned {
                    if inside {
                        screen.dashboard_pinned = false;
                    }
                } else if inside != screen.dashboard.wanted {
                    screen.dashboard.set(inside, scale, now);
                    if !inside {
                        screen
                            .dash_state
                            .select(crate::modules::dashboard::Page::Dashboard, now);
                    }
                    screen.dirty = true;
                }
            }
            // OSD: the screen edge beside it, the drawer itself, or a recent
            // volume change.
            if config.osd.enabled {
                let (w, _) = p.size;
                let open = p.osd_open;
                let shown = if screen.osd.wanted { open.w } else { 0.0 };
                let on_left = crate::screen::indicator_edge(config.bar.side) == Edge::Left;
                let shared = if on_left {
                    screen.left_shared
                } else {
                    screen.right_shared
                };
                let depth = p.border.max(3.0) + shown;
                // With the mixer out, its bubble counts as part of the OSD.
                let mix = p.mixer_open;
                let mixing = screen.mixer.wanted;
                let mut hovered = pointer.is_some_and(|(x, y)| {
                    let at_edge = if on_left { x < depth } else { x > w - depth };
                    let at_mixer = if on_left {
                        x <= mix.right() + 8.0
                    } else {
                        x >= mix.x - 8.0
                    };
                    (at_edge && y >= open.y && y <= open.bottom())
                        || (mixing && at_mixer && y >= mix.y - 8.0 && y <= mix.bottom() + 8.0)
                });
                // Only resting at the edge counts, not crossing it to another
                // monitor or reaching for a window's scroll bar; and never
                // with a button held, dragging that scroll bar.
                if hovered && !screen.osd.wanted && mouse_button_held() {
                    hovered = false;
                }
                let dwell = if shared { EDGE_DWELL } else { OSD_DWELL };
                if hovered && !screen.osd.wanted {
                    let since = *screen.osd_dwell.get_or_insert_with(|| {
                        wanted_dwell = true;
                        now
                    });
                    hovered = now.duration_since(since) >= dwell;
                } else {
                    screen.osd_dwell = None;
                }
                let timed = screen.osd_state.until.is_some_and(|until| now < until);
                let dragging = screen.drag.is_some() && screen.osd.wanted;
                let want = hovered || timed || dragging;
                if want != screen.osd.wanted {
                    screen.osd.set(want, scale, now);
                    screen.dirty = true;
                }
                if !want && mixing {
                    screen.mixer.set(false, scale, now);
                    screen.dirty = true;
                }
            }
            // Update bubble: out while a newer version waits.
            let want = self.state.update.is_some();
            if want != screen.update.wanted {
                screen.update.set(want, scale, now);
                screen.dirty = true;
            }
            // The bar's own thing under the pointer. An open bubble reaches
            // back over the bar, for the pointer to cross to it; resting on
            // something else there means that thing's bubble instead.
            let spot = on_bar.and_then(|(x, y)| {
                let on =
                    |r: Option<kromashell_core::geom::Rect>| r.is_some_and(|r| r.contains(x, y));
                let bar = &screen.bar_state;
                if on(bar.tray) {
                    Some(BarSpot::Tray)
                } else if on(bar.power) {
                    Some(BarSpot::Power)
                } else if bar
                    .app_tiles
                    .iter()
                    .any(|(r, app)| r.contains(x, y) && !app.windows.is_empty())
                {
                    Some(BarSpot::App)
                } else if bar.folder_tiles.iter().any(|(r, _)| r.contains(x, y)) {
                    Some(BarSpot::Folder)
                } else {
                    None
                }
            });
            let free_for = |own: BarSpot| spot.is_none_or(|s| s == own);
            // The control centre that a click keeps open, or with one of its
            // sliders held, stays: nothing opens over it.
            let centre_stays =
                screen.session.wanted && (screen.session_pinned || screen.drag.is_some());
            // The keyboard languages stay while the pointer is over them (or
            // their indicator), and a moment longer.
            if screen.keyboard.wanted {
                let button = screen.bar_state.keyboard;
                let over = pointer.is_some_and(|(x, y)| {
                    p.keyboard.content.contains(x, y) || button.is_some_and(|r| r.contains(x, y))
                });
                if over {
                    let until = now + KEYBOARD_LEFT;
                    if screen.keyboard_until.is_none_or(|at| at < until) {
                        screen.keyboard_until = Some(until);
                    }
                    wanted_keyboard = true;
                } else if screen.keyboard_until.is_none_or(|at| now >= at) {
                    screen.keyboard.set(false, scale, now);
                    screen.keyboard_until = None;
                    screen.dirty = true;
                }
            }
            // Background apps bubble: over the tray button or the bubble.
            {
                let button = screen.bar_state.tray;
                let bubble = p.tray.content;
                let over_button =
                    button.is_some_and(|r| on_bar.is_some_and(|(x, y)| r.contains(x, y)));
                let over_bubble = screen.tray.wanted
                    && free_for(BarSpot::Tray)
                    && bubble_reached(pointer, bubble, button, bar_edge);
                // Not over a panel that is open (Wi-Fi, Bluetooth, battery,
                // the launcher): it would cover it, and the pointer moving
                // over the panel would keep it out.
                let panel_open = screen.wifi.wanted
                    || screen.bluetooth.wanted
                    || screen.battery.wanted
                    || screen.inbox.wanted
                    || screen.keyboard.wanted
                    || screen.launcher.wanted
                    || centre_stays;
                let want = (over_button || over_bubble) && !panel_open && !carrying;
                if want != screen.tray.wanted {
                    screen.tray.set(want, scale, now);
                    screen.dirty = true;
                    if want {
                        wanted_tray = true;
                    }
                }
            }
            // Session bubble: over the power button or the bubble, unless a
            // click or a shortcut opened it (then it stays).
            if config.session.enabled && !screen.session_pinned {
                let bubble = p.session.content;
                let over_button = screen
                    .bar_state
                    .power
                    .is_some_and(|r| on_bar.is_some_and(|(x, y)| r.contains(x, y)));
                let over_bubble = screen.session.wanted
                    && free_for(BarSpot::Power)
                    && bubble_reached(pointer, bubble, screen.bar_state.power, bar_edge);
                // Not over another open panel (Wi-Fi, Bluetooth, the mixer,
                // the launcher): the two would draw over each other.
                let busy = screen.wifi.wanted
                    || screen.bluetooth.wanted
                    || screen.mixer.wanted
                    || screen.inbox.wanted
                    || screen.keyboard.wanted
                    || screen.launcher.wanted;
                // Held by one of its sliders, wherever the pointer goes.
                let held = screen.session.wanted && screen.drag.is_some();
                // Closed by a click: not again until the pointer has left.
                if !over_button {
                    screen.session_dismissed = false;
                }
                let want =
                    !busy && !screen.session_dismissed && (over_button || over_bubble || held);
                if want != screen.session.wanted {
                    wanted_session |= want;
                    screen.session.set(want, scale, now);
                    screen.dirty = true;
                }
            }
            // The panels a click opens beside the bar: nothing covers them.
            let panel_open = screen.wifi.wanted
                || screen.bluetooth.wanted
                || screen.battery.wanted
                || screen.inbox.wanted
                || screen.keyboard.wanted
                || centre_stays;
            // Windows panel: over an app tile (which one it lists follows
            // the pointer), or over the panel itself.
            {
                let mut tile = on_bar.and_then(|(x, y)| {
                    screen
                        .bar_state
                        .app_tiles
                        .iter()
                        // A pinned app with no window has nothing to list.
                        .find(|(rect, app)| rect.contains(x, y) && !app.windows.is_empty())
                        .cloned()
                });
                // Only resting on an app opens the card, not crossing the bar.
                // With the card already out, moving to another app is at once.
                let resting = tile.as_ref().map(|(_, app)| app.app_id.clone());
                match resting {
                    Some(id) if !screen.windows.wanted => {
                        let since = match &screen.preview_dwell {
                            Some((on, since)) if *on == id => *since,
                            _ => {
                                wanted_preview_dwell = true;
                                now
                            }
                        };
                        if now.duration_since(since) < PREVIEW_DWELL {
                            tile = None;
                        }
                        screen.preview_dwell = Some((id, since));
                    }
                    _ => screen.preview_dwell = None,
                }
                let panel = p.windows.content;
                let over_panel = screen.windows.wanted
                    && free_for(BarSpot::App)
                    && bubble_reached(
                        pointer,
                        panel,
                        screen.window_app.as_ref().map(|(r, _)| *r),
                        bar_edge,
                    );
                if let Some((rect, app)) = &tile {
                    let changed = screen
                        .window_app
                        .as_ref()
                        .is_none_or(|(_, shown)| shown.app_id != app.app_id);
                    if changed {
                        screen.window_app = Some((*rect, app.clone()));
                        screen.dirty = true;
                        wanted_previews = Some(app.windows.clone());
                    }
                }
                let want = (tile.is_some() || over_panel) && !panel_open && !carrying;
                if want != screen.windows.wanted {
                    screen.windows.set(want, scale, now);
                    screen.dirty = true;
                    // Fresh pictures each time the panel opens.
                    if want && wanted_previews.is_none() {
                        wanted_previews = screen
                            .window_app
                            .as_ref()
                            .map(|(_, app)| app.windows.clone());
                    }
                }
            }
            // App folder bubble: over a folder's tile (which one follows the
            // pointer), or over the bubble itself.
            {
                let tile = on_bar.and_then(|(x, y)| {
                    screen
                        .bar_state
                        .folder_tiles
                        .iter()
                        .find(|(r, _)| r.contains(x, y))
                        .copied()
                });
                let anchor = screen.bar_state.folder_open.and_then(|k| {
                    screen
                        .bar_state
                        .folder_tiles
                        .iter()
                        .find(|(_, n)| *n == k)
                        .map(|(r, _)| *r)
                });
                // The last hidden app closed, or there is room again.
                let gone = screen.bar_state.folder_open == Some(crate::modules::bar::MORE)
                    && screen.bar_state.hidden.is_empty();
                // The second bar may stand a little off its button: what is
                // between them is part of it.
                let mut reach = p.folder.content;
                if let (Some(_), Some(r)) = (p.strip_open, anchor) {
                    if matches!(bar_edge, Edge::Left | Edge::Right) {
                        let end = reach.bottom().max(r.bottom());
                        reach.y = reach.y.min(r.y);
                        reach.h = end - reach.y;
                    } else {
                        let end = reach.right().max(r.right());
                        reach.x = reach.x.min(r.x);
                        reach.w = end - reach.x;
                    }
                }
                let over_bubble = !gone
                    && screen.folder.wanted
                    && free_for(BarSpot::Folder)
                    && bubble_reached(pointer, reach, anchor, bar_edge);
                if let Some((_, k)) = tile
                    && screen.bar_state.folder_open != Some(k)
                {
                    screen.bar_state.folder_open = Some(k);
                    screen.dirty = true;
                }
                // The second bar gives way to any panel it would be over.
                let blocked =
                    screen.bar_state.folder_open == Some(bar::MORE) && screen.strip_blocked();
                let want = (tile.is_some() || over_bubble)
                    && !panel_open
                    && !screen.launcher.wanted
                    && !blocked;
                if want != screen.folder.wanted {
                    screen.folder.set(want, scale, now);
                    screen.dirty = true;
                }
            }
            // From one bubble to the next: the old one gives way at once.
            if crate::modules::hand_over(
                &mut [
                    &mut screen.tray,
                    &mut screen.session,
                    &mut screen.windows,
                    &mut screen.folder,
                ],
                panel_open,
                scale,
                now,
            ) {
                screen.dirty = true;
            }
            // A non-persistent bar slides out on hover, only where this
            // screen shows the bar at all.
            if screen.show_bar && !config.bar.persistent && config.bar.show_on_hover {
                let reach = if screen.bar_hovered {
                    full_bar
                } else {
                    let shared = match config.bar.side {
                        Side::Left => screen.left_shared,
                        Side::Right => screen.right_shared,
                        Side::Top => screen.top_shared,
                        Side::Bottom => screen.bottom_shared,
                    };
                    hidden_bar_reach(config.frame_depth(), shared)
                };
                let over = pointer.is_some_and(|(x, y)| {
                    let (w, h) = screen.logical_size();
                    match config.bar.side {
                        Side::Left => x < reach,
                        Side::Right => x > w - reach,
                        Side::Top => y < reach,
                        Side::Bottom => y > h - reach,
                    }
                });
                // It stays with a bubble of its own out, or something held.
                let busy = screen.bar_hovered
                    && (screen.tray.wanted
                        || screen.session.wanted && screen.bar_state.power.is_some()
                        || screen.wifi.wanted
                        || screen.bluetooth.wanted
                        || screen.battery.wanted
                        || screen.inbox.wanted
                        || screen.keyboard.wanted
                        || screen.windows.wanted
                        || screen.folder.wanted
                        || screen.drag.is_some()
                        || screen.pressed.is_some());
                let hovered = if over || busy {
                    screen.bar_left = None;
                    true
                } else if screen.bar_hovered {
                    // Slipping off it for a moment does not send it away.
                    let since = *screen.bar_left.get_or_insert_with(|| {
                        wanted_bar_left = true;
                        now
                    });
                    now.duration_since(since) < BAR_LEFT
                } else {
                    false
                };
                if hovered != screen.bar_hovered {
                    screen.bar_hovered = hovered;
                    screen.bar_left = None;
                    screen.dirty = true;
                }
            } else if screen.bar_hovered {
                screen.bar_hovered = false;
                screen.dirty = true;
            }
        }
        if wanted_keyboard {
            self.keyboard_timer(KEYBOARD_LEFT);
        }
        if wanted_bar_left {
            // SAFETY: One-shot timer on our window.
            unsafe {
                SetTimer(
                    Some(self.control),
                    TIMER_BAR,
                    BAR_LEFT.as_millis() as u32 + 20,
                    None,
                );
            }
        }
        if wanted_dwell {
            // SAFETY: One-shot timer on our window.
            unsafe {
                SetTimer(
                    Some(self.control),
                    TIMER_DWELL,
                    EDGE_DWELL.as_millis() as u32 + 20,
                    None,
                );
            }
        }
        if wanted_preview_dwell {
            // SAFETY: One-shot timer on our window.
            unsafe {
                SetTimer(
                    Some(self.control),
                    TIMER_DWELL,
                    PREVIEW_DWELL.as_millis() as u32 + 20,
                    None,
                );
            }
        }
        if let Some(windows) = wanted_previews {
            self.request_previews(windows);
        }
        if wanted_tray {
            self.request_tray();
        }
        if wanted_session {
            self.session.focused = None;
            self.control_centre_opened();
        }
    }

    pub fn render(&mut self) -> bool {
        let now = Instant::now();
        let media_dashboard_visible = self.screens.iter().any(|s| {
            s.dashboard.wanted
                && matches!(
                    s.dash_state.page,
                    crate::modules::dashboard::Page::Dashboard
                )
        });
        // The lyrics follow the song's position too.
        let lyrics_on = self.config.dashboard.lyrics && self.state.media.is_some();
        // The desktop's music and lyrics widgets follow the position too.
        let progress = media_dashboard_visible
            || lyrics_on
            || (self.state.media.is_some() && (self.desk_shows_media() || self.lyrics_wanted()));
        if progress != self.playback.progress {
            self.playback.progress = progress;
            if let Some(media) = &self.playback.media {
                media.show_progress(progress);
            }
        }
        // The island shows on the bare desktop only (no app in front, so it
        // never sits over work), and gives way to the dashboard, which
        // opens over the same spot.
        let anim_scale = self.config.appearance.anim();
        let on_desktop = self.state.active.is_none();
        let line_moving = self
            .state
            .lyrics
            .as_ref()
            .is_some_and(|view| crate::modules::lyrics::moving(view, anim_scale, now));
        for screen in &mut self.screens {
            let desk_uncovered = self
                .desk
                .desks
                .iter()
                .find(|d| d.monitor == screen.monitor)
                .is_none_or(|d| !d.covered);
            // The second bar goes before the lyrics where both would be.
            let strip = screen.folder.wanted && screen.strip_over(screen.placements.lyrics_open);
            let want = lyrics_on
                && on_desktop
                && desk_uncovered
                && !screen.dashboard.wanted
                && !screen.is_fullscreen
                && !strip;
            if want != screen.lyrics.wanted {
                screen.lyrics.set(want, anim_scale, now);
                screen.dirty = true;
            }
            if line_moving && screen.lyrics.wanted {
                screen.dirty = true;
            }
        }
        self.drip_tick(now);
        self.draw_desks(now);
        self.keep_desk_animating(now);
        let mut animating = false;
        let mut lost = false;
        let numbers: std::collections::HashMap<isize, u32> = if self.wall.screen_walls.is_empty() {
            std::collections::HashMap::new()
        } else {
            (0..self.desk.desks.len())
                .map(|i| (self.desk.desks[i].monitor, self.desk_number(i)))
                .collect()
        };
        for screen in &mut self.screens {
            let moving = screen.animating(now);
            // Noted here too: a bubble may come and go within a second.
            if moving {
                self.input.rest_at = Some(now + REST_AFTER);
            }
            if !(screen.dirty || screen.tick || moving || screen.lingers(&self.state, now)) {
                continue;
            }
            let tokens = Tokens::for_scale(&self.config, screen.scale);
            let number = numbers.get(&screen.monitor).copied().unwrap_or(0);
            screen_walls::put_on(&mut self.state, &mut self.wall.screen_walls, number);
            let drawn = screen.draw(
                &self.gpu,
                &self.config,
                &tokens,
                &self.theme.palette,
                &self.state,
                &self.launcher,
                &self.session,
                now,
            );
            screen_walls::take_off(&mut self.state, &mut self.wall.screen_walls);
            if let Err(error) = drawn {
                kromashell_shell::log::line(&format!("could not draw: {error:#}"));
                lost |= self.gpu.is_lost();
            }
            animating |= screen.animating(now);
        }
        self.follow_panels();
        if lost {
            self.check_gpu();
        }
        // A line slides in for a moment; then nothing until the next one.
        let island = self.screens.iter().any(|s| s.lyrics.wanted);
        animating |= line_moving && island;
        // The wave moves at its own low rate, only while a song plays.
        let wave = island && self.state.media.as_ref().is_some_and(|t| t.playing);
        if wave != self.playback.wave_running {
            self.playback.wave_running = wave;
            // SAFETY: Starts or stops a timer on our own window.
            unsafe {
                if wave {
                    SetTimer(
                        Some(self.control),
                        TIMER_WAVE,
                        crate::modules::lyrics::frame(&self.config.dashboard.lyrics_animation)
                            .max(
                                if self.config.appearance.performance()
                                    == kromashell_config::Performance::Max
                                {
                                    Duration::from_millis(100)
                                } else {
                                    Duration::ZERO
                                },
                            )
                            .as_millis() as u32,
                        None,
                    );
                } else {
                    let _ = KillTimer(Some(self.control), TIMER_WAVE);
                }
            }
        }
        // The intro or the Game Over: every screen, every frame, until it
        // ends; then the session action it was waiting for.
        let confirming = self.state.confirm_power.is_some();
        if let Some(overlay) = self.state.overlay {
            if overlay.done(now) {
                match self.input.after_overlay.take() {
                    Some(action) => {
                        if let Err(error) = shell_session::run_with_window(action, self.control) {
                            kromashell_shell::log::line(&format!("session action failed: {error}"));
                            self.state.overlay = None;
                        }
                    }
                    // A shutdown stays black briefly while Windows acts, or
                    // restores the screens if Windows refuses it.
                    None if matches!(
                        overlay,
                        crate::modules::overlay::Overlay::Bye(_, farewell)
                            if farewell != crate::modules::overlay::Farewell::Sleep
                    ) && overlay.elapsed(now) < overlay.length() + 20.0 => {}
                    None => self.state.overlay = None,
                }
            }
            for screen in &mut self.screens {
                screen.covered = self.state.overlay.is_some() || confirming;
                screen.dirty = true;
            }
            // Enter and Space press PLAY only while Star Play waits and no
            // power confirmation covers it.
            crate::hotkeys::set_star_play(
                !confirming && self.state.overlay.is_some_and(|o| o.waiting(now)),
            );
            animating |= self.state.overlay.is_some();
        }
        // The power confirmation keeps every screen covered and redrawing
        // while it shows: its scrim, fade and hovered buttons.
        if confirming {
            for screen in &mut self.screens {
                screen.covered = true;
                screen.dirty = true;
            }
            animating = true;
        }
        // Neither the intro/Game Over nor the confirmation shows: the screens
        // own only their frame and hits again.
        if self.state.overlay.is_none() && !confirming {
            for screen in &mut self.screens {
                screen.covered = false;
            }
        }
        // The window panel's player: its bars move with the song.
        if self.state.media.as_ref().is_some_and(|t| t.playing) {
            for screen in &mut self.screens {
                if screen.windows.wanted {
                    screen.dirty = true;
                    animating = true;
                }
            }
        }
        // The microphone test: only while the mixer shows it.
        if self.playback.mic_test.is_some() && !self.screens.iter().any(|s| s.mixer.wanted) {
            self.playback.mic_test = None;
            self.state.mic_level = None;
        }
        if let Some(test) = &self.playback.mic_test {
            self.state.mic_level = Some(test.level());
            for screen in &mut self.screens {
                if screen.mixer.wanted {
                    screen.dirty = true;
                    animating = true;
                }
            }
        }
        animating
    }

    /// Runs the quick timer only while something needs it, so an idle shell
    /// sleeps in its message loop until something happens: the pointer poll
    /// while the mouse has just moved or something on the screens moves on
    /// its own.
    pub fn keep_polling(&mut self) {
        let now = Instant::now();
        let launcher = self.screens.iter().any(|s| s.launcher.wanted);
        let poll = NO_RAW_MOUSE.load(Ordering::Relaxed)
            || now.duration_since(self.input.pointer_seen) < POINTER_LINGER
            || self.playback.spectrum.is_some()
            || self.screens.iter().any(|screen| {
                screen.dashboard.wanted
                    && !screen.is_fullscreen
                    && screen.dash_state.page == crate::modules::dashboard::Page::Dashboard
            })
            || self.state.plug.is_some_and(|(_, at)| {
                at.elapsed() < crate::modules::battery::PLUG_SHOWN + Duration::from_millis(150)
            })
            || self.state.notice.is_some()
            || self.state.confirm_power.is_some()
            || self.state.wifi.scanning
            || self.state.wifi.joining.is_some()
            || self.state.bt_panel.searching
            || self.state.bt_panel.busy.is_some()
            || launcher
            // The control centre that the pointer opened: it closes as soon
            // as the pointer leaves, however it leaves.
            || self
                .screens
                .iter()
                .any(|s| s.session.wanted && !s.session_pinned)
            || self
                .screens
                .iter()
                .any(|s| s.drag.is_some() || s.pressed.is_some())
            || self.desk.desks.iter().any(|d| d.drag.is_some());
        let border = self.config.frame_depth();
        let logo = self
            .state
            .logo
            .as_ref()
            .is_some_and(|(_, logo)| logo.frames.len() > 1)
            && self.screens.iter().any(|s| shows_logo(s, border));
        for (timer, want, running, every) in [
            (TIMER_POLL, poll, &mut self.input.poll_running, 33),
            (TIMER_LOGO, logo, &mut self.input.logo_running, LOGO_EVERY),
        ] {
            if want == *running {
                continue;
            }
            *running = want;
            // SAFETY: Starts or stops a timer on our own window.
            unsafe {
                if want {
                    SetTimer(Some(self.control), timer, every, None);
                } else {
                    let _ = KillTimer(Some(self.control), timer);
                }
            }
        }
    }

    pub fn wants_frame(&self) -> bool {
        let now = Instant::now();
        self.screens
            .iter()
            .any(|s| s.dirty || s.tick || s.animating(now))
            || self.desk_wants_frame()
    }
}

/// How near its edge the pointer brings out a bar that hides, with a frame
/// `frame` deep. Another monitor past the edge does not stop the pointer
/// there, so it needs more room to be seen on its way.
fn hidden_bar_reach(frame: f32, shared: bool) -> f32 {
    frame.max(if shared { 14.0 } else { 6.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hidden_bar_has_more_room_to_be_found_beside_another_monitor() {
        assert_eq!(hidden_bar_reach(0.0, false), 6.0);
        assert_eq!(hidden_bar_reach(0.0, true), 14.0);
        // The whole frame brings it out.
        assert_eq!(hidden_bar_reach(25.0, false), 25.0);
    }
}
