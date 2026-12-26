use super::*;

impl Screen {
    pub fn layout(&mut self, ctx: &Ctx, launcher_state: &LauncherState, now: Instant) {
        let config = ctx.config;
        let t = ctx.t;
        let (w, h) = self.logical_size();
        let fs = self.fullscreen.value(now).clamp(0.0, 1.0);
        let border = config.border.thickness * (1.0 - fs);
        let full_bar = bar::width(t.bar_inner, config.border.thickness, t.padding.small);
        let bar_target = if config.bar.persistent || self.bar_hovered {
            full_bar
        } else {
            config.border.thickness
        } * (1.0 - fs);
        if self.bar_width.target() < 0.0 {
            self.bar_width.snap(bar_target);
        } else {
            let curve = if bar_target > self.bar_width.target() {
                Curve::ExpressiveDefaultSpatial
            } else {
                Curve::Emphasized
            };
            self.bar_width
                .set(bar_target, curve, config.appearance.anim(), now);
        }
        let bar_w = self.bar_width.value(now).max(border);
        let inner = match config.bar.side {
            Side::Left => Rect::new(
                bar_w,
                border,
                (w - bar_w - border).max(0.0),
                (h - border * 2.0).max(0.0),
            ),
            Side::Right => Rect::new(
                border,
                border,
                (w - bar_w - border).max(0.0),
                (h - border * 2.0).max(0.0),
            ),
            Side::Top => Rect::new(
                border,
                bar_w,
                (w - border * 2.0).max(0.0),
                (h - bar_w - border).max(0.0),
            ),
            Side::Bottom => Rect::new(
                border,
                border,
                (w - border * 2.0).max(0.0),
                (h - bar_w - border).max(0.0),
            ),
        };
        let radius = t.rounding.extra_large;
        let k = config.border.smoothing;
        let bar_edge = Edge::from(config.bar.side);
        // `along` is a y on the left and right edges and an x on top and
        // bottom, so the middle of the hole flips axes with the bar.
        let center_along = match bar_edge {
            Edge::Left | Edge::Right => inner.y + inner.h / 2.0,
            Edge::Top | Edge::Bottom => inner.x + inner.w / 2.0,
        };
        // Keeps a bubble of `size` at `along` inside the frame, hugging the
        // hole's edges.
        let hug_along = |along: f32, size: f32| match bar_edge {
            Edge::Left | Edge::Right => hug_edges(inner, along, size, radius),
            Edge::Top | Edge::Bottom => hug_range(inner.x, inner.right(), along, size, radius),
        };
        let along_of = |r: Rect| match bar_edge {
            Edge::Left | Edge::Right => r.center().1,
            Edge::Top | Edge::Bottom => r.center().0,
        };
        let hug = |r: Rect, size: f32| hug_along(along_of(r), size);
        // A bubble's extent along the bar: its height on a side bar, its
        // width on a top or bottom one.
        let across = |vertical: f32, horizontal: f32| match bar_edge {
            Edge::Left | Edge::Right => vertical,
            Edge::Top | Edge::Bottom => horizontal,
        };

        // The dashboard has its own size (Settings → Panels).
        let dash_tokens = Tokens::for_dashboard(config, self.scale);
        let dash_ctx = Ctx {
            t: &dash_tokens,
            ..*ctx
        };
        let (dw, dh) = dashboard::animated_size(&dash_ctx, &self.dash_state, now);
        let (lw, lh) = launcher::size(ctx, launcher_state);
        let (sw, sh) = session::size(ctx, inner.h);
        let (ow, oh) = osd::size(ctx, self.monitor);
        let (yw, yh) = lyrics::size(ctx);
        let center_x = inner.x + inner.w / 2.0;
        let center_y = inner.y + inner.h / 2.0;
        let session_p = self.session.progress(now);
        // The session bubble comes out beside the power button; without one
        // in the bar, on the edge the sliders use.
        let side_edge = indicator_edge(config.bar.side);
        let (session_place, session_apart) = match self.bar_state.power {
            Some(button) => {
                let along = hug(button, across(sh, sw));
                (
                    melt_into_frame(
                        place(inner, bar_edge, along, sw, sh, session_p, radius, k),
                        inner,
                    ),
                    false,
                )
            }
            None => (
                place(inner, side_edge, center_y, sw, sh, session_p, radius, k),
                true,
            ),
        };
        // The OSD sits beside a session menu on that edge when both are open.
        let session_room = if session_apart {
            sw * session_p.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let on_left = side_edge == Edge::Left;
        let osd_inner = Rect::new(
            if on_left {
                inner.x + session_room
            } else {
                inner.x
            },
            inner.y,
            inner.w - session_room,
            inner.h,
        );
        // The OSD, then the mixer out of its side toward the middle.
        // Where along the edge the sliders come out (the mixer beside them).
        let osd_y = match config.osd.position.as_str() {
            "top" => (inner.y + inner.h * 0.06 + oh / 2.0).min(center_y),
            "bottom" => (inner.bottom() - inner.h * 0.06 - oh / 2.0).max(center_y),
            _ => center_y,
        };
        let osd_place = place(
            osd_inner,
            side_edge,
            osd_y,
            ow,
            oh,
            self.osd.progress(now),
            radius,
            k,
        );
        let (mw, mh) = mixer::size(ctx);
        let osd_shown = if osd_place.blob.is_some() {
            osd_place.clip.w
        } else {
            0.0
        };
        let mixer_inner = Rect::new(
            if on_left {
                osd_inner.x + osd_shown
            } else {
                osd_inner.x
            },
            osd_inner.y,
            (osd_inner.w - osd_shown).max(0.0),
            osd_inner.h,
        );
        let mixer_place = place(
            mixer_inner,
            side_edge,
            osd_y,
            mw,
            mh,
            self.mixer.progress(now),
            radius,
            k,
        );
        self.placements = Placements {
            dashboard: {
                let edge = Edge::from(config.dashboard.side);
                let along = match edge {
                    Edge::Top | Edge::Bottom => center_x,
                    Edge::Left | Edge::Right => center_y,
                };
                place(
                    inner,
                    edge,
                    along,
                    dw,
                    dh,
                    self.dashboard.progress(now),
                    radius,
                    k,
                )
            },
            launcher: {
                let edge = Edge::from(config.launcher.side);
                let along = match edge {
                    Edge::Top | Edge::Bottom => center_x,
                    Edge::Left | Edge::Right => center_y,
                };
                place(
                    inner,
                    edge,
                    along,
                    lw,
                    lh,
                    self.launcher.progress(now),
                    radius,
                    k,
                )
            },
            session: session_place,
            tray: {
                let (tw, th) = tray::size(ctx);
                let along = hug_along(
                    self.bar_state.tray.map_or(center_along, along_of),
                    across(th, tw),
                );
                melt_into_frame(
                    place(
                        inner,
                        bar_edge,
                        along,
                        tw,
                        th,
                        self.tray.progress(now),
                        radius,
                        k,
                    ),
                    inner,
                )
            },
            wifi: {
                let (fw, fh) = wifi::size(ctx);
                let along = hug_along(
                    self.bar_state
                        .network
                        .or(self.bar_state.power)
                        .map_or(center_along, along_of),
                    across(fh, fw),
                );
                melt_into_frame(
                    place(
                        inner,
                        bar_edge,
                        along,
                        fw,
                        fh,
                        self.wifi.progress(now),
                        radius,
                        k,
                    ),
                    inner,
                )
            },
            bluetooth: {
                let (bw, bh) = bluetooth::size(ctx);
                let along = hug_along(
                    self.bar_state
                        .bluetooth
                        .or(self.bar_state.power)
                        .map_or(center_along, along_of),
                    across(bh, bw),
                );
                melt_into_frame(
                    place(
                        inner,
                        bar_edge,
                        along,
                        bw,
                        bh,
                        self.bluetooth.progress(now),
                        radius,
                        k,
                    ),
                    inner,
                )
            },
            battery: {
                let (bw, bh) = battery::size(ctx);
                let along = hug_along(
                    self.bar_state.battery.map_or(center_along, along_of),
                    across(bh, bw),
                );
                melt_into_frame(
                    place(
                        inner,
                        bar_edge,
                        along,
                        bw,
                        bh,
                        self.battery.progress(now),
                        radius,
                        k,
                    ),
                    inner,
                )
            },
            keyboard: {
                let (kw, kh) = crate::modules::keyboard::size(ctx);
                let along = hug_along(
                    self.bar_state.keyboard.map_or(center_along, along_of),
                    across(kh, kw),
                );
                melt_into_frame(
                    place(
                        inner,
                        bar_edge,
                        along,
                        kw,
                        kh,
                        self.keyboard.progress(now),
                        radius,
                        k,
                    ),
                    inner,
                )
            },
            update: {
                let (uw, uh) = update::size(ctx);
                // At the bar's far end, clear of the frame's corner.
                let along = match bar_edge {
                    Edge::Left | Edge::Right => inner.bottom() - radius - uh / 2.0,
                    Edge::Top | Edge::Bottom => inner.right() - radius - uw / 2.0,
                };
                place(
                    inner,
                    bar_edge,
                    along,
                    uw,
                    uh,
                    self.update.progress(now),
                    radius,
                    k,
                )
            },
            lyrics: place(
                inner,
                Edge::Top,
                center_x,
                yw.min(inner.w * 0.6),
                yh,
                self.lyrics.progress(now),
                yh / 2.0,
                k,
            ),
            windows: {
                let app = self.window_app.as_ref().map(|(_, app)| app);
                let (ww, wh) = window_list::size(ctx, app);
                let along = match bar_edge {
                    Edge::Left | Edge::Right => {
                        self.window_app
                            .as_ref()
                            .map_or(center_along, |(r, _)| r.center().1)
                            - ctx.t.bar_inner * 0.4
                            + wh / 2.0
                    }
                    // The panel's near edge lines up with the tile.
                    Edge::Top | Edge::Bottom => {
                        self.window_app
                            .as_ref()
                            .map_or(center_along, |(r, _)| r.center().0)
                            - ctx.t.bar_inner * 0.4
                            + ww / 2.0
                    }
                };
                place(
                    inner,
                    bar_edge,
                    along,
                    ww,
                    wh,
                    self.windows.progress(now),
                    radius,
                    k,
                )
            },
            folder: {
                let open = self.bar_state.folder_open;
                let anchor = open.and_then(|k| {
                    self.bar_state
                        .folder_tiles
                        .iter()
                        .find(|(_, n)| *n == k)
                        .map(|(r, _)| *r)
                });
                let apps = open
                    .and_then(|k| config.bar.folders.get(k))
                    .map_or(0, |f| f.apps.len());
                let (fw, fh) = crate::modules::folder::size(ctx, apps);
                let along = match bar_edge {
                    Edge::Left | Edge::Right => {
                        anchor.map_or(center_along, |r| r.center().1) - ctx.t.bar_inner * 0.4
                            + fh / 2.0
                    }
                    Edge::Top | Edge::Bottom => {
                        anchor.map_or(center_along, |r| r.center().0) - ctx.t.bar_inner * 0.4
                            + fw / 2.0
                    }
                };
                place(
                    inner,
                    bar_edge,
                    along,
                    fw,
                    fh,
                    self.folder.progress(now),
                    radius,
                    k,
                )
            },
            osd: osd_place,
            mixer: mixer_place,
            dashboard_open: match Edge::from(config.dashboard.side) {
                Edge::Top => Rect::new(center_x - dw / 2.0, inner.y, dw, dh),
                Edge::Bottom => Rect::new(center_x - dw / 2.0, inner.bottom() - dh, dw, dh),
                Edge::Left => Rect::new(inner.x, center_y - dh / 2.0, dw, dh),
                Edge::Right => Rect::new(inner.right() - dw, center_y - dh / 2.0, dw, dh),
            },
            osd_open: Rect::new(
                if on_left { inner.x } else { inner.right() - ow },
                osd_y - oh / 2.0,
                ow,
                oh,
            ),
            mixer_open: Rect::new(
                if on_left {
                    inner.x + ow
                } else {
                    inner.right() - ow - mw
                },
                (osd_y - mh / 2.0).clamp(inner.y, (inner.bottom() - mh).max(inner.y)),
                mw,
                mh,
            ),
            bar_width: bar_w,
            border,
            size: (w, h),
        };
        let blobs: Vec<Blob> = [
            self.placements.dashboard,
            self.placements.launcher,
            self.placements.session,
            self.placements.osd,
            self.placements.mixer,
            self.placements.lyrics,
            self.placements.tray,
            self.placements.update,
            self.placements.wifi,
            self.placements.bluetooth,
            self.placements.battery,
            self.placements.keyboard,
            self.placements.windows,
            self.placements.folder,
        ]
        .iter()
        .filter_map(|p| p.blob)
        .collect();
        self.scene = Scene {
            screen: Rect::new(0.0, 0.0, w, h),
            inner,
            inner_radius: config.border.rounding * (1.0 - fs),
            smoothing: k,
            blobs,
        };
    }
}
