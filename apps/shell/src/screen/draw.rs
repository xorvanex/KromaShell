use super::*;

impl Screen {
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        config: &Config,
        tokens: &Tokens,
        palette: &Palette,
        state: &SystemState,
        launcher_state: &LauncherState,
        session_state: &SessionState,
        now: Instant,
    ) -> Result<()> {
        let ctx = Ctx {
            t: tokens,
            config,
            state,
        };
        self.layout(&ctx, launcher_state, now);
        let fresh = self.dirty;
        self.dirty = false;
        self.tick = false;
        // Files can be let go anywhere on the open dashboard.
        let zone = self.placements.dashboard.clip.scale(self.scale);
        let (left, top) = (self.rect.left, self.rect.top);
        crate::dragdrop::set_zone(
            self.hwnd,
            (self.dashboard.wanted && zone.w > 1.0 && zone.h > 1.0).then(|| {
                [
                    left + zone.x as i32,
                    top + zone.y as i32,
                    left + zone.right() as i32,
                    top + zone.bottom() as i32,
                ]
            }),
        );

        let fs = self.fullscreen.value(now);
        let power_confirm = state.confirm_power.is_some();
        // What shows over a full-screen app too: the power confirmation, and
        // the sliders while the volume or the brightness changes.
        let over = power_confirm || self.osd.wanted;
        if self.is_fullscreen && fs >= 0.999 && !self.animating(now) && !over {
            if !self.hidden {
                // SAFETY: Hides our own window so the full-screen app can be
                // presented directly.
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                self.hidden = true;
            }
            return Ok(());
        }
        if over && self.hidden {
            // SAFETY: Shows our own window again without focusing it, over
            // an app that went topmost after it.
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                );
            }
            self.hidden = false;
        }

        let transparency = &config.appearance.transparency;
        let surface_alpha = if transparency.enabled {
            transparency.base
        } else {
            1.0
        };
        let surface = palette.surface.with_alpha(surface_alpha);
        let mut glass = crate::ui::glass(config, palette);
        let moving = crate::ui::desktop_moves(config, state);
        self.look_behind(gpu, glass.is_some(), moving);
        if let Some((look, _)) = &mut glass
            && crate::ui::still_wallpaper(config, state)
        {
            look.wallpaper =
                gpu.wallpaper_picture(&state.wallpaper, self.surface.width, self.surface.height);
        }
        let layer = card_layer(config, palette, state.backdrop.is_some(), glass.is_some());
        let s = self.scale;
        let physical = Scene {
            screen: self.scene.screen.scale(s),
            inner: self.scene.inner.scale(s),
            inner_radius: self.scene.inner_radius * s,
            smoothing: self.scene.smoothing * s,
            blobs: self
                .scene
                .blobs
                .iter()
                .map(|b| Blob {
                    rect: b.rect.scale(s),
                    radius: b.radius * s,
                })
                .collect(),
        };
        let blob_scene = BlobScene {
            scene: physical,
            color: surface,
            shadow: palette.shadow,
            shadow_size: 14.0 * s,
            shadow_alpha: 0.55 * (1.0 - fs),
            // Frosted glass: the blurred wallpaper under the theme's surface.
            glass: if config.appearance.glass() {
                state.backdrop.clone()
            } else {
                None
            },
            tint: 0.6,
            // A dark surface melts into dark windows and wallpapers: its edge
            // gets a thin line (light themes stand out on their own).
            outline: if is_dark(palette) {
                palette.outline_variant.fade(1.0 - fs)
            } else {
                palette.outline_variant.fade(0.0)
            },
            outline_width: (1.5 * s).max(1.0),
            neon: kromashell_theme::Color::rgba(0.0, 0.0, 0.0, 0.0),
            neon_width: 0.0,
            neon_reach: 0.0,
            filled: self.filled,
            corners: self.corners,
            liquid: glass.as_ref().map(|(look, _)| Liquid {
                behind: self.behind.clone(),
                veil: self.see_live.unwrap_or(0.0),
                // A frame the user wants solid stays so.
                shared: if look.solid < 0.95 {
                    self.openness()
                } else {
                    0.0
                },
                bezel: look.bezel * s,
                depth: look.depth * s,
                blur: look.blur * s,
                ..look.clone()
            }),
        };
        // The neon frame along the whole edge, bubbles included; not where
        // there is no frame around the windows.
        let mut blob_scene = blob_scene;
        if let Some(light) = crate::modules::neon::light(config, state, now)
            && self.scene.inner.w > 0.0
            && !(config.bar.frameless() && self.scene.blobs.is_empty())
        {
            // It goes with the frame, which a full-screen app has none of.
            blob_scene.neon = light.colour.fade(1.0 - fs);
            blob_scene.neon_width = (light.width * s).max(1.0);
            blob_scene.neon_reach = light.reach * s;
        }
        let parts = self.music_parts(config, state, &blob_scene, now);
        let in_parts = self.surface.in_parts(fresh, &parts);
        let placements = self.placements;
        // The main monitor sits at the virtual screen's origin.
        let primary = self.rect.left == 0 && self.rect.top == 0;
        // The area inside the frame, in logical pixels.
        let scene_inner = placements.inner;
        let dash_tokens = Tokens::for_dashboard(config, self.scale);
        let bar_tokens = Tokens::for_bar(config, self.scale);
        let pointer = self.pointer;
        let pressed = self.pressed.is_some() || self.drag.is_some();
        let mut hits = Vec::new();
        let bar_state = &mut self.bar_state;
        let dash_state = &self.dash_state;
        let monitor = self.monitor;
        let show_bar = self.show_bar;
        let is_primary = self.primary;
        let mixer_open = self.mixer.wanted;
        let window_app = self.window_app.clone();
        let open_folder = bar_state
            .folder_open
            .and_then(|k| config.bar.folders.get(k).cloned());
        let drop_hint = self.bar_drop;
        let ghost = self
            .launch_drag
            .as_ref()
            .filter(|d| d.moving)
            .map(|d| (d.app_id.clone(), d.at))
            .or_else(|| self.desk_ghost.clone());
        let only = in_parts.then_some(parts.as_slice());
        gpu.frame(&mut self.surface, &blob_scene, 96.0 * s, only, |p| {
            p.glass = glass;
            let mut ui = Ui {
                p,
                pal: palette,
                t: tokens,
                config,
                state,
                hits: &mut hits,
                pointer,
                pressed,
                now,
                layer,
            };
            let (w, h) = placements.size;
            let bar_rect = match config.bar.side {
                Side::Left => Rect::new(0.0, 0.0, placements.bar_width, h),
                Side::Right => Rect::new(w - placements.bar_width, 0.0, placements.bar_width, h),
                Side::Top => Rect::new(0.0, 0.0, w, placements.bar_width),
                Side::Bottom => Rect::new(0.0, h - placements.bar_width, w, placements.bar_width),
            };
            if show_bar && placements.bar_width > config.frame_depth() + 1.0 {
                let full = bar::width(
                    bar_tokens.bar_inner,
                    config.frame_depth(),
                    bar_tokens.padding.small,
                );
                let reveal = ((placements.bar_width - config.frame_depth())
                    / (full - config.frame_depth()).max(1.0))
                .clamp(0.0, 1.0);
                ui.p.clip(bar_rect);
                let full_rect = match config.bar.side {
                    Side::Left => Rect::new(placements.bar_width - full, 0.0, full, h),
                    Side::Right => Rect::new(w - placements.bar_width, 0.0, full, h),
                    Side::Top => Rect::new(0.0, placements.bar_width - full, w, full),
                    Side::Bottom => Rect::new(0.0, h - placements.bar_width, w, full),
                };
                let before = ui.p.opacity;
                ui.p.opacity = before * reveal;
                let mut bar_ui = Ui {
                    p: &mut *ui.p,
                    pal: ui.pal,
                    t: &bar_tokens,
                    config: ui.config,
                    state: ui.state,
                    hits: &mut *ui.hits,
                    pointer: ui.pointer,
                    pressed: ui.pressed,
                    now: ui.now,
                    layer: ui.layer,
                };
                bar::draw(&mut bar_ui, full_rect, bar_state, monitor);
                ui.p.opacity = before;
                ui.p.unclip();
            } else {
                // Away: nothing of it is there to point at.
                bar_state.app_tiles.clear();
                bar_state.folder_tiles.clear();
            }
            // An app held over the bar: the bar lights up where it lands.
            if show_bar && drop_hint == Some(BarDrop::Pins) {
                let lit = bar_rect.inset(3.0);
                let radius = lit.w.min(lit.h) / 2.0;
                ui.p.glow(lit, radius, palette.primary.with_alpha(0.55), 14.0);
                ui.p.rect(lit, radius, palette.primary.with_alpha(0.14));
            }
            drawer(&mut ui, &placements.lyrics, lyrics::draw);
            drawer(&mut ui, &placements.dashboard, |ui, r| {
                // Drawn with the dashboard's own size.
                let mut dash = Ui {
                    p: &mut *ui.p,
                    pal: ui.pal,
                    t: &dash_tokens,
                    config: ui.config,
                    state: ui.state,
                    hits: &mut *ui.hits,
                    pointer: ui.pointer,
                    pressed: ui.pressed,
                    now: ui.now,
                    layer: ui.layer,
                };
                dashboard::draw(&mut dash, r, dash_state);
            });
            if let Some(blob) = placements.launcher.blob {
                launcher::backdrop(&mut ui, blob, placements.launcher.content);
            }
            drawer(&mut ui, &placements.launcher, |ui, r| {
                launcher::draw(ui, r, launcher_state)
            });
            drawer(&mut ui, &placements.session, |ui, r| {
                session::draw(ui, r, session_state, monitor);
            });
            drawer(&mut ui, &placements.osd, |ui, r| {
                osd::draw(ui, r, monitor, mixer_open);
            });
            drawer(&mut ui, &placements.mixer, mixer::draw);
            drawer(&mut ui, &placements.update, update::draw);
            drawer(&mut ui, &placements.tray, tray::draw);
            drawer(&mut ui, &placements.wifi, wifi::draw);
            drawer(&mut ui, &placements.bluetooth, bluetooth::draw);
            drawer(&mut ui, &placements.battery, battery::draw);
            drawer(&mut ui, &placements.inbox, crate::modules::inbox::draw);
            drawer(
                &mut ui,
                &placements.keyboard,
                crate::modules::keyboard::draw,
            );
            let window_app = window_app.as_ref().map(|(_, app)| app);
            drawer(&mut ui, &placements.windows, |ui, r| {
                window_list::draw(ui, r, window_app, monitor);
            });
            drawer(&mut ui, &placements.folder, |ui, r| {
                if bar_state.folder_open == Some(bar::MORE) {
                    crate::modules::folder::draw_more(
                        ui,
                        r,
                        &bar_state.hidden,
                        matches!(config.bar.side, Side::Left | Side::Right),
                    );
                } else {
                    crate::modules::folder::draw(ui, r, open_folder.as_ref());
                }
            });
            // Held over a folder: its tile and its gallery light up.
            if let Some(BarDrop::Folder(k)) = drop_hint {
                if let Some((tile, _)) = bar_state.folder_tiles.iter().find(|(_, n)| *n == k) {
                    let radius = tile.w * 0.24;
                    ui.p.glow(*tile, radius, palette.primary.with_alpha(0.7), 10.0);
                    ui.p.outline(*tile, radius, 2.0, palette.primary);
                }
                if bar_state.folder_open == Some(k) {
                    let area = placements.folder.clip.inset(5.0);
                    let radius = tokens.rounding.large;
                    ui.p.rect(area, radius, palette.primary.with_alpha(0.12));
                    ui.p.outline(area, radius, 1.5, palette.primary.with_alpha(0.8));
                }
            }
            // The charger's notice, in the lower right corner of the main
            // screen.
            if primary {
                battery::plug_notice(&mut ui, scene_inner, now);
                session::timer_notice(&mut ui, scene_inner);
                // A notice goes over them while they show.
                let plugged = state
                    .plug
                    .is_some_and(|(_, at)| at.elapsed() < battery::PLUG_SHOWN);
                let lift = if state.timer_done.is_some() {
                    tokens.font.normal * 3.2 * 2.1 + 12.0
                } else if plugged {
                    tokens.font.normal * 2.9 + 12.0
                } else {
                    0.0
                };
                crate::modules::notice::draw(&mut ui, scene_inner, lift, now);
            }
            // The app dragged out of the launcher follows the pointer.
            if let Some((app_id, (x, y))) = &ghost
                && let Some(image) = ui.state.icons.get(app_id)
            {
                let side = 44.0;
                let rect = Rect::new(x - side / 2.0, y - side / 2.0, side, side);
                ui.p.faded(0.85, |p| {
                    p.image_fit(crate::state::image_key(app_id), &image, rect);
                });
            }
            // The intro or the Game Over, over everything.
            if let Some(overlay) = state.overlay {
                let (w, h) = placements.size;
                crate::modules::overlay::draw(&mut ui, Rect::new(0.0, 0.0, w, h), overlay, now);
            }
            // The shut down / restart confirmation, over everything and with
            // the last hits, so it answers before the UI behind it. Every
            // screen dims; only the main screen shows the card with buttons.
            if let Some(confirm) = state.confirm_power {
                let (w, h) = placements.size;
                crate::modules::confirm::draw(
                    &mut ui,
                    Rect::new(0.0, 0.0, w, h),
                    confirm,
                    now,
                    is_primary,
                );
            }
        })?;
        self.hits = hits;
        Ok(())
    }

    /// The parts of the screen that follow the music, in physical pixels:
    /// the bar, and the frame's edge when its neon light is on. None while
    /// anything else shows or moves: then the whole screen is drawn.
    fn music_parts(
        &self,
        config: &Config,
        state: &SystemState,
        scene: &BlobScene,
        now: Instant,
    ) -> Vec<RECT> {
        let p = &self.placements;
        let busy = !self.scene.blobs.is_empty()
            || self.animating(now)
            || self.fullscreen.value(now) > 0.0
            || self.bar_drop.is_some()
            || self.desk_ghost.is_some()
            || self.launch_drag.is_some()
            || state.overlay.is_some()
            || state.confirm_power.is_some()
            || state.notice.is_some()
            || state.timer_done.is_some()
            || state
                .plug
                .is_some_and(|(_, at)| at.elapsed() < battery::PLUG_SHOWN * 2)
            || p.bar_width <= config.frame_depth() + 1.0;
        if busy {
            return Vec::new();
        }
        let (w, h) = p.size;
        let (wide, tall) = (self.surface.width as i32, self.surface.height as i32);
        let s = self.scale;
        // How far from the hole's edge the light reaches, to both sides.
        let clear = scene.liquid.as_ref().is_some_and(|l| l.clear);
        let light = if scene.neon.a <= 0.0 || config.bar.frameless() {
            None
        } else if clear {
            Some(scene.neon_width / s + 2.0)
        } else {
            // Falls off as e^-x: nothing is left of it there.
            Some(
                (6.0 + 10.0 * config.appearance.neon_expand.clamp(0.0, 3.0))
                    * config.appearance.neon_height.clamp(0.25, 4.0)
                    * 5.5,
            )
        };
        let inner = self.placements.inner;
        let bar = p.bar_width.ceil();
        let side = config.bar.side;
        // Each edge's strip, the round corners included.
        let deep = |outer: f32, edge: Side| {
            let lit = light.map_or(0.0, |l| outer + l + self.scene.inner_radius * 0.3 + 1.0);
            lit.max(if side == edge { bar } else { 0.0 })
        };
        let left = deep(inner.x, Side::Left);
        let top = deep(inner.y, Side::Top);
        let right = deep(w - inner.right(), Side::Right);
        let bottom = deep(h - inner.bottom(), Side::Bottom);
        let px = |v: f32| (v * s).ceil() as i32;
        let (l, t) = (px(left).min(wide), px(top).min(tall));
        let (r, b) = ((wide - px(right)).max(l), (tall - px(bottom)).max(t));
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        [
            rect(0, 0, wide, t),
            rect(0, b, wide, tall),
            rect(0, t, l, b),
            rect(r, t, wide, b),
        ]
        .into_iter()
        .filter(|r| r.right > r.left && r.bottom > r.top)
        .collect()
    }

    /// Takes a picture of what is behind the window as a panel starts to
    /// open, before any of it shows, and drops it once all are closed. The
    /// lyrics and the update bubble stay for long: they are clear glass
    /// instead of an old picture. Over anything that may move (the wallpaper,
    /// an app) every panel shows it live: a picture would stand still.
    fn look_behind(&mut self, gpu: &Gpu, liquid: bool, moving: bool) {
        let panel = self.open_panels().next().map(|p| p.content);
        let Some(panel) = panel.filter(|_| liquid && !self.is_fullscreen) else {
            self.behind = None;
            self.looked = false;
            // The sliders over a full-screen app: it moves, so no picture.
            self.see_live = panel
                .filter(|_| liquid)
                .and_then(|_| crate::ui::live_veil(true, RECT::default()));
            return;
        };
        if !self.looked {
            self.looked = true;
            self.see_live = crate::ui::live_veil(moving, self.settled(panel));
        }
        if self.see_live.is_some() {
            self.behind = None;
        } else if self.behind.is_none() {
            self.behind = kromashell_shell::wallpaper::snapshot(self.rect)
                .and_then(|image| gpu.picture(&image, image.width, image.height));
        }
    }
}
