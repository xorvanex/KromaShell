use super::*;

impl Screen {
    pub fn layout(&mut self, ctx: &Ctx, launcher_state: &LauncherState, now: Instant) {
        let config = ctx.config;
        let t = ctx.t;
        let (w, h) = self.logical_size();
        let fs = self.fullscreen.value(now).clamp(0.0, 1.0);
        let whole = |depth: f32| edge_px(depth, self.scale) as f32 / self.scale;
        // A bar with a look of its own goes without the frame: the panels stand
        // beside it instead of growing out of it.
        let frameless = config.bar.frameless();
        let frame = config.frame_depth();
        let border = whole(frame * (1.0 - fs));
        if !self.show_bar {
            // No bar on this monitor: the hole closes to the frame alone
            // and none of the bar's old hit areas outlive it.
            self.bar_hovered = false;
            self.bar_state.clear();
        }
        let full_bar = bar::width_for(config, self.scale);
        let bar_target = if self.show_bar && (config.bar.persistent || self.bar_hovered) {
            full_bar
        } else {
            frame
        } * (1.0 - fs);
        if self.bar_width.target() < 0.0 || !self.show_bar {
            self.bar_width.snap(bar_target);
        } else {
            let curve = if bar_target > self.bar_width.target() {
                Curve::ExpressiveSlowEffects
            } else {
                Curve::Emphasized
            };
            self.bar_width
                .set(bar_target, curve, config.appearance.anim(), now);
        }
        let bar_w = whole(self.bar_width.value(now)).max(border);
        let inner = hole(w, h, config.bar.side, bar_w, border);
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
        let hug_along = |along: f32, size: f32| {
            let (start, end) = match bar_edge {
                Edge::Left | Edge::Right => (inner.y, inner.bottom()),
                Edge::Top | Edge::Bottom => (inner.x, inner.right()),
            };
            if frameless {
                // With no frame to hug, clear of the screen's edges.
                keep_within(start + PANEL_GAP, end - PANEL_GAP, along, size)
            } else {
                hug_range(start, end, along, size, radius)
            }
        };
        let melt = |placement: Placement, inner: Rect| {
            if frameless {
                placement
            } else {
                melt_into_frame(placement, inner)
            }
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
                    melt(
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
        // At the bar's far end, clear of the frame's corner.
        let update_place = {
            let (uw, uh) = update::size(ctx);
            let along = match bar_edge {
                Edge::Left | Edge::Right => inner.bottom() - radius - uh / 2.0,
                Edge::Top | Edge::Bottom => inner.right() - radius - uw / 2.0,
            };
            let progress = self.update.progress(now);
            place(inner, bar_edge, along, uw, uh, progress, radius, k)
        };
        // An app folder's gallery, or the second bar.
        let (folder_place, strip_open) = {
            let open = self.bar_state.folder_open;
            let anchor = open
                .and_then(|k| self.bar_state.folder_tiles.iter().find(|(_, n)| *n == k))
                .map_or(center_along, |(r, _)| along_of(*r));
            let progress = self.folder.progress(now);
            if open == Some(bar::MORE) {
                let upright = matches!(bar_edge, Edge::Left | Edge::Right);
                let span = |r: Rect| {
                    if upright {
                        (r.y, r.bottom())
                    } else {
                        (r.x, r.right())
                    }
                };
                let (start, mut end) = span(inner.inset(radius));
                let taken = update_place.blob.map(|_| span(update_place.content));
                if let Some((from, _)) = taken {
                    end = end.min(from - k);
                }
                let apps = self.bar_state.hidden.len();
                let room = (end - start).max(0.0);
                let (fw, fh) = crate::modules::folder::strip_size(ctx, apps, room, upright);
                let (size, thick) = if upright { (fh, fw) } else { (fw, fh) };
                let from = anchor - thick / 2.0;
                let along = from.min(end - size).max(start) + size / 2.0;
                let at = |progress| {
                    let radius = radius.min(thick / 2.0);
                    place(inner, bar_edge, along, fw, fh, progress, radius, k)
                };
                (at(progress), Some(at(1.0).content))
            } else {
                let apps = open
                    .and_then(|k| config.bar.folders.get(k))
                    .map_or(0, |f| f.apps.len());
                let (fw, fh) = crate::modules::folder::size(ctx, apps);
                // Centred on its tile.
                let along = hug_along(anchor, across(fh, fw));
                let out = place(inner, bar_edge, along, fw, fh, progress, radius, k);
                (melt(out, inner), None)
            }
        };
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
                melt(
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
                melt(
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
                melt(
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
                melt(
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
            inbox: {
                let (bw, bh) = crate::modules::inbox::size(ctx);
                let along = hug_along(
                    self.bar_state.inbox.map_or(center_along, along_of),
                    across(bh, bw),
                );
                melt(
                    place(
                        inner,
                        bar_edge,
                        along,
                        bw,
                        bh,
                        self.inbox.progress(now),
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
                melt(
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
            update: update_place,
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
                // Centred on the app's tile.
                let along = hug_along(
                    self.window_app
                        .as_ref()
                        .map_or(center_along, |(r, _)| along_of(*r)),
                    across(wh, ww),
                );
                melt(
                    place(
                        inner,
                        bar_edge,
                        along,
                        ww,
                        wh,
                        self.windows.progress(now),
                        radius,
                        k,
                    ),
                    inner,
                )
            },
            folder: folder_place,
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
            lyrics_open: {
                let lw = yw.min(inner.w * 0.6);
                Rect::new(center_x - lw / 2.0, inner.y, lw, yh)
            },
            strip_open,
            bar_width: bar_w,
            inner,
            border,
            size: (w, h),
        };
        if frameless {
            let p = &mut self.placements;
            for placement in [
                &mut p.dashboard,
                &mut p.launcher,
                &mut p.session,
                &mut p.osd,
                &mut p.mixer,
                &mut p.lyrics,
                &mut p.tray,
                &mut p.update,
                &mut p.wifi,
                &mut p.bluetooth,
                &mut p.battery,
                &mut p.inbox,
                &mut p.keyboard,
                &mut p.windows,
                &mut p.folder,
            ] {
                placement.blob = placement
                    .blob
                    .and_then(|blob| clear_of_bar(blob, config.bar.side, inner));
            }
        }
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
            self.placements.inbox,
            self.placements.keyboard,
            self.placements.windows,
            self.placements.folder,
        ]
        .iter()
        .filter_map(|p| p.blob)
        .collect();
        self.scene = Scene {
            screen: Rect::new(0.0, 0.0, w, h),
            // Without a frame its hole is far past the screen on every side,
            // so neither it nor its edge, shadow or light ever shows.
            inner: if frameless {
                Rect::new(0.0, 0.0, w, h).inset(-FAR)
            } else {
                inner
            },
            inner_radius: if frameless {
                0.0
            } else {
                config.border.rounding * (1.0 - fs)
            },
            smoothing: k,
            blobs,
        };
    }
}
