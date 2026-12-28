use super::*;

impl App {
    pub(in crate::app) fn install_win_events(&mut self) {
        let ranges = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE),
            // Dragged somewhere, maybe another monitor.
            (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
            (EVENT_OBJECT_REORDER, EVENT_OBJECT_REORDER),
        ];
        let _ = (EVENT_OBJECT_DESTROY, EVENT_OBJECT_SHOW);
        for (min, max) in ranges {
            // SAFETY: Out-of-context hooks call back on this thread's
            // message loop; removed in Drop.
            let hook = unsafe {
                SetWinEventHook(
                    min,
                    max,
                    None,
                    Some(win_event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
            if !hook.is_invalid() {
                self.win.win_hooks.push(hook);
            }
        }
        self.watch_taskbar();
    }

    /// Listens to where Explorer moves its windows, to hide its taskbar again
    /// the moment it slides in. Only Explorer's: every program's would be a
    /// call for each step of each window. Again when Explorer restarts.
    pub(in crate::app) fn watch_taskbar(&mut self) {
        if let Some(old) = self.win.taskbar_hook.take() {
            // SAFETY: Removes the hook set below.
            unsafe {
                let _ = UnhookWinEvent(old);
            }
        }
        let Some(explorer) = taskbar::explorer_pid() else {
            return;
        };
        // SAFETY: As in `install_win_events`; removed in Drop.
        let hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(win_event),
                explorer,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        self.win.taskbar_hook = (!hook.is_invalid()).then_some(hook);
    }

    /// Follows a new wallpaper: the colours (when they come from it) and the
    /// launcher's glass are made again from it. Unless `force`, does nothing
    /// when the wallpaper file is the same as last time.
    pub(in crate::app) fn wallpaper_changed(&mut self, force: bool) {
        // The picture being set is already on its way.
        if self.wall.setting.is_some() {
            return;
        }
        let stamp = wallpaper_stamp();
        // Wallpaper Engine's choice too: it rewrites its settings file for
        // many reasons, and only a new wallpaper there counts.
        let engine = if self.state.engine {
            kromashell_shell::wallpaper::engine()
        } else {
            None
        };
        let engine_same = engine == self.wall.engine_wallpaper;
        if stamp == self.wall.stamp && engine_same && !force {
            return;
        }
        self.wall.engine_wallpaper = engine;
        self.wall.stamp = stamp;
        self.read_wallpaper();
    }

    /// Reads the wallpaper again. The picture and the colours shown stay
    /// until the new ones are ready.
    pub(in crate::app) fn read_wallpaper(&mut self) {
        self.wall.generation = self.wall.generation.wrapping_add(1);
        self.wall.reading = Some(Instant::now());
        self.load_backdrop(self.wall.generation);
    }

    /// Reads the wallpaper once, off the UI thread, for all that needs it:
    /// the desktop and the lens (sharp), the frosted glass (blurred) and the
    /// theme (its colours).
    pub(in crate::app) fn load_backdrop(&self, generation: u64) {
        let tx = self.workers.work_tx.clone();
        let control = self.control.0 as isize;
        // The desktop shows the wallpaper itself, at the largest screen's
        // size - and the liquid glass lens needs it sharp even when a
        // wallpaper program draws its own.
        let needed = self.config.desktop.enabled || self.config.theme.liquid_glass;
        let full_side = needed.then(|| {
            self.screens
                .iter()
                .map(|s| (s.rect.right - s.rect.left).max(s.rect.bottom - s.rect.top))
                .max()
                .unwrap_or(1920)
                .max(640) as u32
        });
        // The screen itself is the source when the desktop does not paint
        // the wallpaper: a wallpaper program draws its own picture, and a
        // preview can look nothing like it.
        let from_screen = self.samples_screen();
        let rect = self
            .screens
            .iter()
            .find(|s| s.rect.left == 0 && s.rect.top == 0)
            .or(self.screens.first())
            .map_or(windows::Win32::Foundation::RECT::default(), |s| s.rect);
        // Our own layers, out of the way while the screen is captured.
        let files = self.wallpaper_files();
        let layers: Vec<isize> = if from_screen {
            self.desk
                .desks
                .iter()
                .map(|desk| desk.hwnd.0 as isize)
                .collect()
        } else {
            Vec::new()
        };
        let _ = thread::Builder::new()
            .name("backdrop".into())
            .spawn(move || {
                // SAFETY: COM for this worker thread only.
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                use kromashell_shell::wallpaper;
                let sharp = if from_screen {
                    // A game in front is not what is behind the card: keep
                    // the last picture instead of photographing it.
                    if full_screen_app() {
                        return;
                    }
                    let layers = HiddenLayers::hide(layers);
                    std::thread::sleep(Duration::from_millis(120));
                    // The capture is of this rect: scale it to its own
                    // size, not the largest monitor's.
                    let side = (rect.right - rect.left)
                        .max(rect.bottom - rect.top)
                        .max(640) as u32;
                    let captured = wallpaper::capture(rect, side);
                    drop(layers);
                    captured
                } else {
                    // A file that cannot be read (a scene of Wallpaper
                    // Engine's, a damaged one) leaves its place to the next.
                    files().iter().find_map(|path| match full_side {
                        Some(side) => wallpaper::full(path, side),
                        None => wallpaper::thumbnail(path, 360),
                    })
                };
                let glass = sharp.map(|sharp| {
                    let small = crate::backdrop::shrink(&sharp, 360);
                    let colours = crate::backdrop::shrink(&small, 128);
                    let pixels = wallpaper::pixels_of(&colours);
                    if let Some(source) = kromashell_theme::source_from_pixels(&pixels) {
                        let _ = tx.send(Work::Theme(generation, source));
                    }
                    if from_screen || full_side.is_some() {
                        let _ = tx.send(Work::Wallpaper(generation, sharp));
                    }
                    wake(control);
                    small
                });
                let Some(mut image) = glass else {
                    return;
                };
                let radius = (image.width.max(image.height) / 30).max(2) as usize;
                crate::backdrop::blur(&mut image, radius);
                let _ = tx.send(Work::Backdrop(generation, image));
                wake(control);
            });
    }

    /// Rebuilds the colour scheme from the configured source.
    pub(in crate::app) fn recompute_theme(&mut self) {
        let dark = self.is_dark();
        let variant = Variant::ALL
            .into_iter()
            .find(|v| v.id() == self.config.theme.variant)
            .unwrap_or_default();
        let source = match self.config.theme.source {
            // Read with the wallpaper's picture, whatever the source is.
            SchemeSource::Wallpaper => self.wall.source,
            SchemeSource::Accent => system::accent_color()
                .map(|[r, g, b]| (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)),
            SchemeSource::Custom => kromashell_config::parse_hex(&self.config.theme.source_color),
        }
        .unwrap_or(kromashell_theme::DEFAULT_SOURCE);
        let picked = &self.config.theme;
        let custom = if picked.source == SchemeSource::Custom {
            kromashell_theme::Custom {
                primary: kromashell_config::parse_hex(&picked.source_color),
                secondary: kromashell_config::parse_hex(&picked.custom_secondary),
                tertiary: kromashell_config::parse_hex(&picked.custom_tertiary),
                surface: kromashell_config::parse_hex(&picked.custom_surface),
                text: kromashell_config::parse_hex(&picked.custom_text),
            }
        } else {
            kromashell_theme::Custom::default()
        };
        // The opposite theme is for what needs the other contrast: it takes
        // the accents, not the background and its text.
        let accents = kromashell_theme::Custom {
            surface: None,
            text: None,
            ..custom
        };
        self.theme = Theme::from_source(source, dark, variant).customized(&custom);
        self.theme_other =
            Theme::from_source(source, !self.theme.dark, variant).customized(&accents);
        if self.config.theme.liquid_glass {
            self.theme = self.theme.liquid(&custom);
            self.theme_other = self.theme_other.liquid(&accents);
        }
        // The glass bends the sharp wallpaper, which is otherwise loaded
        // only for KromaShell's own desktop.
        if self.config.theme.liquid_glass != self.liquid {
            self.liquid = self.config.theme.liquid_glass;
            if self.liquid && self.state.wallpaper.is_none() {
                self.load_backdrop(self.wall.generation);
            }
        }
        self.mark_all_dirty();
    }

    pub(in crate::app) fn mark_all_dirty(&mut self) {
        for screen in &mut self.screens {
            screen.dirty = true;
        }
        self.mark_desks_dirty();
    }

    /// Creates, moves or removes screens to match the monitors.
    pub(in crate::app) fn sync_screens(&mut self) -> Result<()> {
        let monitors = monitors();
        let rects: Vec<RECT> = monitors.iter().map(displays::Monitor::rect).collect();
        self.screens
            .retain(|s| monitors.iter().any(|m| m.key == s.monitor));
        for monitor in monitors {
            let (rect, scale) = (monitor.rect(), monitor.scale);
            if let Some(screen) = self.screens.iter_mut().find(|s| s.monitor == monitor.key) {
                screen.monitor_id.clone_from(&monitor.id);
                screen.primary = monitor.primary;
                if screen.rect != rect
                    || (screen.scale - scale).abs() > f32::EPSILON
                    || screen::out_of_place(screen.hwnd, rect)
                {
                    log_screen(rect, scale);
                    screen.relocate(&self.gpu, rect, scale)?;
                }
            } else {
                log_screen(rect, scale);
                let mut screen = Screen::new(&self.gpu, monitor.key, rect, scale)?;
                screen.monitor_id = monitor.id;
                screen.primary = monitor.primary;
                self.screens.push(screen);
            }
        }
        // Which edges another monitor continues past.
        for screen in &mut self.screens {
            let r = screen.rect;
            let overlaps_v = |o: &RECT| o.top < r.bottom && o.bottom > r.top;
            let overlaps_h = |o: &RECT| o.left < r.right && o.right > r.left;
            screen.right_shared = rects.iter().any(|o| o.left == r.right && overlaps_v(o));
            screen.left_shared = rects.iter().any(|o| o.right == r.left && overlaps_v(o));
            screen.top_shared = rects.iter().any(|o| o.bottom == r.top && overlaps_h(o));
            screen.bottom_shared = rects.iter().any(|o| o.top == r.bottom && overlaps_h(o));
        }
        self.state.monitors = numbered(self.screens.iter().map(|s| s.monitor));
        self.apply_bar_monitors();
        Ok(())
    }

    /// Fits everything to the monitors as they are now.
    pub(in crate::app) fn follow_displays(&mut self) {
        let synced = self.sync_screens();
        self.sync_desks();
        if let Err(error) = synced {
            kromashell_shell::log::line(&format!("could not follow the displays: {error:#}"));
        }
        self.reserve_space();
        self.mark_all_dirty();
    }

    /// Puts our windows back over their whole monitors if Windows moved or
    /// resized them, or changed a monitor, without a word (waking up, a
    /// display plugged in, a new scale).
    pub(in crate::app) fn repair_screens(&mut self) {
        if self
            .win
            .screens_repaired
            .is_some_and(|at| at.elapsed() < Duration::from_secs(5))
        {
            return;
        }
        let monitors = monitors();
        let fits = monitors.len() == self.screens.len()
            && monitors.iter().all(|m| {
                self.screens.iter().any(|s| {
                    s.monitor == m.key
                        && s.rect == m.rect()
                        && (s.scale - m.scale).abs() <= f32::EPSILON
                        && !screen::out_of_place(s.hwnd, m.rect())
                })
            })
            && self
                .desk
                .desks
                .iter()
                .all(|d| !screen::out_of_place(d.hwnd, d.rect));
        if fits {
            return;
        }
        self.win.screens_repaired = Some(Instant::now());
        kromashell_shell::log::line("our windows no longer fit the screens; fitting them again");
        self.follow_displays();
    }

    /// Applies `bar.monitors` to the screens: which ones draw, hit-test and
    /// reserve the bar. Returns whether any screen changed.
    pub(in crate::app) fn apply_bar_monitors(&mut self) -> bool {
        let monitors: Vec<(&str, bool)> = self
            .screens
            .iter()
            .map(|s| (s.monitor_id.as_str(), s.primary))
            .collect();
        let shown = self.config.bar.monitors.visible(&monitors);
        let mut changed = false;
        for (screen, &show) in self.screens.iter_mut().zip(&shown) {
            if screen.show_bar != show {
                screen.show_bar = show;
                screen.dirty = true;
                changed = true;
            }
            if !show {
                screen.bar_hovered = false;
                screen.bar_state.clear();
                if screen.bar_drop.is_some() || screen.desk_ghost.is_some() {
                    screen.bar_drop = None;
                    screen.desk_ghost = None;
                    screen.dirty = true;
                }
            }
        }
        if changed {
            self.mark_desks_dirty();
        }
        changed
    }

    /// Whether the screen at `monitor` shows the bar.
    pub(in crate::app) fn screen_shows_bar(&self, monitor: isize) -> bool {
        self.screens
            .iter()
            .find(|s| s.monitor == monitor)
            .is_some_and(|s| s.show_bar)
    }

    /// Keeps maximized windows inside the frame.
    pub(in crate::app) fn reserve_space(&mut self) {
        self.reserve_space_with(false);
    }

    /// Reserves the bar and frame along every monitor's edges (its work area), or
    /// releases them when `general.reserveSpace` is off.
    pub(in crate::app) fn reserve_space_with(&mut self, force: bool) {
        let enabled = self.config.general.reserve_space;
        let border = self.config.frame_depth();
        for screen in &mut self.screens {
            let bar = if screen.show_bar && self.config.bar.persistent {
                bar::width_for(&self.config, screen.scale)
            } else {
                border
            };
            let s = screen.scale;
            // A bar that hides keeps at least a line of its edge: a maximized
            // window over all of the screen passes for a full-screen app, and
            // the bar would never come out over it.
            let hides = screen.show_bar && !self.config.bar.persistent;
            let bar = if hides { bar.max(1.0 / s) } else { bar };
            let px = |v: f32| screen::edge_px(v, s);
            let reserve = enabled.then(|| Reserve {
                left: px(match self.config.bar.side {
                    Side::Left => bar,
                    _ => border,
                }),
                top: px(match self.config.bar.side {
                    Side::Top => bar,
                    _ => border,
                }),
                right: px(match self.config.bar.side {
                    Side::Right => bar,
                    _ => border,
                }),
                bottom: px(match self.config.bar.side {
                    Side::Bottom => bar,
                    _ => border,
                }),
            });
            screen.exclusive.set(screen.rect, reserve, force);
        }
    }

    /// Puts the bar's and frame's reservation back on screens where Windows
    /// dropped it, and lays the desktop out again inside it.
    pub(in crate::app) fn repair_reservation(&mut self) {
        // Setting the work area is cheap, so it goes back almost at once;
        // but a program that keeps resetting it gets its way for a minute
        // rather than a fight.
        let now = Instant::now();
        if !self.config.general.reserve_space
            || self
                .win
                .reservation_repaired
                .is_some_and(|at| at.elapsed() < Duration::from_secs(1))
            || self.win.reservation_paused.is_some_and(|until| now < until)
        {
            return;
        }
        let lost: Vec<usize> = (0..self.screens.len())
            .filter(|&i| !self.screens[i].exclusive.holds())
            .collect();
        if lost.is_empty() {
            return;
        }
        kromashell_shell::log::line(&format!(
            "Windows dropped the space reserved for the bar on {} screen(s); reserving it again",
            lost.len()
        ));
        self.win.reservation_repaired = Some(now);
        self.win
            .reservation_repairs
            .retain(|at| now.duration_since(*at) < Duration::from_secs(30));
        self.win.reservation_repairs.push(now);
        if self.win.reservation_repairs.len() > 6 {
            kromashell_shell::log::line(
                "another program keeps resetting the work area; leaving it for a minute",
            );
            self.win.reservation_repairs.clear();
            self.win.reservation_paused = Some(now + Duration::from_secs(60));
            return;
        }
        self.reserve_space_with(true);
        for desk in &mut self.desk.desks {
            desk.dirty = true;
        }
    }

    pub(in crate::app) fn reload_config(&mut self) {
        let (config, error) = kromashell_config::load_or_default(&self.config_path);
        if let Some(error) = error {
            kromashell_shell::log::line(&format!("{error}; keeping the previous configuration"));
            return;
        }
        let theme_changed = config.theme != self.config.theme;
        let cover = config.bar.logo_covers();
        if config.bar.logo != self.config.bar.logo || cover != self.config.bar.logo_covers() {
            self.wall.logo_generation = self.wall.logo_generation.wrapping_add(1);
            let generation = self.wall.logo_generation;
            let tx = self.workers.work_tx.clone();
            let control = self.control.0 as isize;
            let path = config.bar.logo.clone();
            let _ = thread::Builder::new().name("logo".into()).spawn(move || {
                // SAFETY: COM for this worker thread only.
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                if let Some(logo) = load_logo(&path, cover) {
                    let _ = tx.send(Work::Logo(generation, logo));
                    // SAFETY: Posting to a possibly destroyed window is harmless.
                    unsafe {
                        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                            Some(HWND(control as *mut _)),
                            WM_WORKER,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
            });
        }
        if config.bar.pins != self.config.bar.pins {
            self.rebuild_pins(config.bar.pins.clone());
        }
        let desktop_changed = config.desktop != self.config.desktop;
        // What is on the desktop, and how the shell reads it.
        let wallpaper = |c: &Config| {
            let d = &c.desktop;
            (
                d.enabled,
                d.wallpaper,
                d.sample_screen,
                d.live_wallpaper.clone(),
                d.music_wallpaper,
            )
        };
        let musical = !self.config.desktop.music_wallpaper && config.desktop.music_wallpaper;
        let wallpaper_changed = wallpaper(&config) != wallpaper(&self.config);
        self.config = config;
        if !self.config.session.confirm_power && self.state.confirm_power.take().is_some() {
            self.release_confirm_focus();
        }
        // Which screens show the bar may have changed; do it before the
        // reservation below so a screen that lost its bar gets the space back.
        self.apply_bar_monitors();
        if desktop_changed {
            self.desk.note = None;
            self.sync_desks();
        }
        if musical && self.state.engine {
            // Turned on from the settings, over Wallpaper Engine's.
            self.save_music_wall(false);
            self.tell(
                crate::modules::notice::Kind::Failed,
                strings::word("music_wall_failed"),
                strings::word("music_wall_engine_body"),
            );
        }
        if wallpaper_changed {
            self.music_wall_changed();
        }
        self.config_stamp = std::fs::metadata(&self.config_path)
            .and_then(|m| m.modified())
            .ok();
        self.tokens = Tokens::new(&self.config);
        strings::set_language(self.config.general.language);
        paint::with_cache(|cache| {
            cache.sans = self.config.appearance.font.family.sans.clone();
            cache.mono = self.config.appearance.font.family.mono.clone();
            cache.clear_fonts();
        });
        self.configure_hotkeys();
        crate::flyouts::set_enabled(self.config.osd.enabled);
        hotkeys::set_volume_keys(self.config.osd.enabled && self.playback.audio.is_some());
        hotkeys::set_number_desktops(self.config.launcher.win_numbers == "desktops");
        self.update_language_key();
        taskbar::set_off(self.config.general.taskbar_off);
        if self.config.general.replace_taskbar {
            taskbar::take_over();
            if self.win.tray_host.is_none() {
                self.win.tray_host = crate::tray_host::TrayHost::start();
            }
        } else {
            self.win.tray_host = None;
            taskbar::give_back();
        }
        if theme_changed {
            self.recompute_theme();
        }
        self.launcher.refresh(&self.state.apps, &self.config);
        self.reserve_space();
        self.mark_all_dirty();
    }

    /// Registers the shortcuts of the settings, and says which could not be.
    pub(in crate::app) fn configure_hotkeys(&mut self) {
        let launcher = &self.config.launcher;
        // Only those of commands there are: the place among them is the id.
        self.input.shortcuts = launcher
            .shortcuts
            .iter()
            .filter(|(id, _)| crate::modules::launcher::by_id(id, &self.config).is_some())
            .map(|(id, keys)| (id.clone(), keys.clone()))
            .collect();
        let keys: Vec<&str> = self
            .input
            .shortcuts
            .iter()
            .map(|(_, k)| k.as_str())
            .collect();
        let general = &self.config.general;
        // With no launcher, or with Windows' own taskbar, Start is needed.
        let start_off = general.hide_start && general.replace_taskbar && launcher.enabled;
        let was_off = hotkeys::start_off();
        hotkeys::set_start_off(start_off, &keys);
        if start_off {
            start_menu::hide();
        } else if was_off {
            start_menu::give_back();
        }
        let taken = self
            .win
            .hooks
            .configure(&launcher.hotkey, &self.config.session.hotkey, &keys);
        // Once for each: saving other settings must not repeat it.
        if !taken.is_empty() && taken != self.input.shortcuts_taken {
            self.tell(
                crate::modules::notice::Kind::Failed,
                strings::word("shortcut_taken"),
                &strings::word("shortcut_taken_body").replace("{}", &taken.join(", ")),
            );
        }
        self.input.shortcuts_taken = taken;
    }

    pub(in crate::app) fn save_config(&mut self, edit: impl FnOnce(&mut Config)) {
        let mut config = self.config.clone();
        edit(&mut config);
        match kromashell_config::update(&self.config_path, |mut saved| {
            saved.theme = config.theme.clone();
            saved.dashboard.lyrics = config.dashboard.lyrics;
            saved
                .dashboard
                .lyrics_source
                .clone_from(&config.dashboard.lyrics_source);
            saved.bar.pins.clone_from(&config.bar.pins);
            saved.bar.folders.clone_from(&config.bar.folders);
            // The bar's menu swaps the app icons and the app's name.
            saved.bar.entries.clone_from(&config.bar.entries);
            saved.launcher.settings_seen = config.launcher.settings_seen;
            // The wallpapers folder, chosen from the gallery.
            saved
                .paths
                .wallpaper_dir
                .clone_from(&config.paths.wallpaper_dir);
            // The neon frame's switch (the desktop's menu, `>neon`).
            saved.appearance.neon_frame = config.appearance.neon_frame;
            // The desktop is the shell's to keep (widgets, icon places).
            saved.desktop.widgets.clone_from(&config.desktop.widgets);
            saved.desktop.icons = config.desktop.icons;
            saved.desktop.overlap = config.desktop.overlap;
            saved.desktop.tools_compact = config.desktop.tools_compact;
            saved.desktop.tools_x = config.desktop.tools_x;
            saved.desktop.tools_y = config.desktop.tools_y;
            saved.desktop.arrange.clone_from(&config.desktop.arrange);
            saved.desktop.fences.clone_from(&config.desktop.fences);
            saved
                .desktop
                .live_wallpaper
                .clone_from(&config.desktop.live_wallpaper);
            saved.desktop.music_wallpaper = config.desktop.music_wallpaper;
            saved
                .desktop
                .music_color
                .clone_from(&config.desktop.music_color);
            saved
                .desktop
                .music_left
                .clone_from(&config.desktop.music_left);
            saved
                .desktop
                .music_right
                .clone_from(&config.desktop.music_right);
            // Each arrangement of screens keeps its widgets; this one's are
            // always the current ones.
            saved.desktop.layouts.clone_from(&config.desktop.layouts);
            saved
                .desktop
                .layout_key
                .clone_from(&config.desktop.layout_key);
            if !config.desktop.layout_key.is_empty() {
                saved.desktop.layouts.insert(
                    config.desktop.layout_key.clone(),
                    config.desktop.widgets.clone(),
                );
            }
            saved
                .desktop
                .icon_categories
                .clone_from(&config.desktop.icon_categories);
            saved
                .desktop
                .icon_cells
                .clone_from(&config.desktop.icon_cells);
            saved
                .desktop
                .icon_screens
                .clone_from(&config.desktop.icon_screens);
            saved.desktop.screens.clone_from(&config.desktop.screens);
            saved.desktop.spread = config.desktop.spread;
            saved
        }) {
            Ok(saved) => {
                self.config.desktop.widgets = saved.desktop.widgets;
                self.config.desktop.icons = saved.desktop.icons;
                self.config.desktop.arrange = saved.desktop.arrange;
                self.config.desktop.fences = saved.desktop.fences;
                self.config.desktop.live_wallpaper = saved.desktop.live_wallpaper;
                self.config.desktop.music_wallpaper = saved.desktop.music_wallpaper;
                self.config.desktop.music_color = saved.desktop.music_color;
                self.config.desktop.music_left = saved.desktop.music_left;
                self.config.desktop.music_right = saved.desktop.music_right;
                self.config.desktop.layouts = saved.desktop.layouts;
                self.config.desktop.layout_key = saved.desktop.layout_key;
                self.config.desktop.icon_categories = saved.desktop.icon_categories;
                self.config.desktop.icon_cells = saved.desktop.icon_cells;
                self.config.desktop.icon_screens = saved.desktop.icon_screens;
                self.config.desktop.screens = saved.desktop.screens;
                self.config.desktop.spread = saved.desktop.spread;
                self.config.theme = saved.theme;
                self.config.dashboard.lyrics = saved.dashboard.lyrics;
                self.config.bar.pins = saved.bar.pins;
                self.config.bar.folders = saved.bar.folders;
                self.config.bar.entries = saved.bar.entries;
                self.config.launcher.settings_seen = saved.launcher.settings_seen;
                self.config.paths.wallpaper_dir = saved.paths.wallpaper_dir;
                self.config.appearance.neon_frame = saved.appearance.neon_frame;
            }
            Err(error) => {
                kromashell_shell::log::line(&format!("could not save the configuration: {error}"));
                self.config.theme = config.theme;
                self.config.dashboard.lyrics = config.dashboard.lyrics;
                self.config.bar.pins = config.bar.pins;
                self.config.bar.folders = config.bar.folders;
                self.config.bar.entries = config.bar.entries;
                self.config.launcher.settings_seen = config.launcher.settings_seen;
                self.config.paths.wallpaper_dir = config.paths.wallpaper_dir;
                self.config.appearance.neon_frame = config.appearance.neon_frame;
                self.config.desktop.widgets = config.desktop.widgets;
                self.config.desktop.icons = config.desktop.icons;
                self.config.desktop.live_wallpaper = config.desktop.live_wallpaper;
                self.config.desktop.music_wallpaper = config.desktop.music_wallpaper;
                self.config.desktop.music_color = config.desktop.music_color;
                self.config.desktop.music_left = config.desktop.music_left;
                self.config.desktop.music_right = config.desktop.music_right;
                self.config.desktop.icon_cells = config.desktop.icon_cells;
                self.config.desktop.icon_screens = config.desktop.icon_screens;
                self.config.desktop.screens = config.desktop.screens;
                self.config.desktop.spread = config.desktop.spread;
                self.config.desktop.layouts = config.desktop.layouts;
                self.config.desktop.layout_key = config.desktop.layout_key;
            }
        }
        self.config_stamp = std::fs::metadata(&self.config_path)
            .and_then(|m| m.modified())
            .ok();
    }

    /// Lets go of the wallpaper that was shown before the one there is now.
    pub(in crate::app) fn drop_old_wallpaper(&mut self) {
        if let Some((old, ..)) = self.state.wallpaper_before.take() {
            paint::forget_image(crate::state::image_key(&format!("desk-wallpaper:{old}")));
            self.mark_desks_dirty();
        }
    }

    /// Something large is gone: its memory goes back after the usual wait.
    pub(in crate::app) fn rest_soon(&mut self) {
        self.input.rest_at = Some(Instant::now() + REST_AFTER);
    }

    /// A while after the last panel closed, the memory they took goes back
    /// to Windows: the pictures Direct2D and the graphics driver keep in
    /// case they are drawn again, and the holes in the heap.
    pub(in crate::app) fn rest(&mut self) {
        let now = Instant::now();
        let open = self.state.overlay.is_some()
            || self.state.confirm_power.is_some()
            || self
                .screens
                .iter()
                .any(|s| s.panel_wanted() || s.animating(now));
        if open {
            self.rest_soon();
        } else if self.input.rest_at.is_some_and(|at| now >= at) {
            self.input.rest_at = Some(now + crate::app::REST_EVERY);
            // A video needs what it has; asleep, its player is gone.
            let still = self
                .wall
                .live
                .as_ref()
                .is_none_or(crate::live_wallpaper::Live::idle);
            if still {
                self.gpu.rest();
            }
            kromashell_shell::power::release_heap();
            if still {
                kromashell_shell::power::trim_memory_over(crate::app::REST_RAM);
            }
        }
    }

    /// Draws every screen that changed. Returns whether another frame is
    /// needed right away (something is animating).
    /// The graphics driver restarted (an update, a heavy app, a card that
    /// stopped answering): nothing can be drawn with the old device, so the
    /// guard is asked for a fresh shell.
    pub(in crate::app) fn check_gpu(&mut self) {
        if self.gpu_lost || self.quit || !self.gpu.is_lost() {
            return;
        }
        kromashell_shell::log::line("the graphics card was lost; starting again");
        match crate::guard::request_restart(std::process::id()) {
            Ok(()) => self.gpu_lost = true,
            Err(error) => kromashell_shell::log::line(&format!("no restart: {error:#}")),
        }
        self.quit = true;
    }
}
