use std::time::Instant;

use kromashell_core::geom::Rect;
use windows::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};

use crate::{
    app::App,
    modules::widgets::{self, DeskIcon, DeskView},
    tokens::Tokens,
    ui::Ui,
};

impl App {
    /// Whether something on a shown layer moves on its own now: a music
    /// widget while a song plays, or a hover or drop effect fading.
    pub(super) fn desk_moving(&self, now: Instant) -> bool {
        let shown = self.desk.desks.iter().any(|d| !d.covered || d.raised());
        if !shown {
            return false;
        }
        self.desk_music_moves() || self.desk_moving_else(now)
    }

    /// Whether something on the desktop moves besides its music widgets.
    fn desk_moving_else(&self, now: Instant) -> bool {
        self.wall
            .live
            .as_ref()
            .is_some_and(crate::live_wallpaper::Live::moving)
            || self.desk_effects(now)
    }

    /// Whether anything but the animated wallpaper moves.
    fn desk_moves_besides_live(&self, now: Instant) -> bool {
        self.desk_effects(now) || self.desk_music_moves()
    }

    /// Whether a music widget moves: one that does, while a song plays.
    pub(super) fn desk_music_moves(&self) -> bool {
        self.state.media.as_ref().is_some_and(|t| t.playing)
            && self
                .config
                .desktop
                .widgets
                .iter()
                .any(|w| (w.kind == "music" && w.style == "drip") || widgets::moves_with_music(w))
    }

    /// Hovers and drops fading, items dragged, a wallpaper fading in.
    fn desk_effects(&self, now: Instant) -> bool {
        let fading = self
            .desk
            .hover
            .as_ref()
            .is_some_and(|(_, since)| now.duration_since(*since) < widgets::HOVER_TIME)
            || self
                .desk
                .hover_left
                .as_ref()
                .is_some_and(|(_, since)| now.duration_since(*since) < widgets::HOVER_TIME);
        let dragging = self.desk.icon_drag.as_ref().is_some_and(|d| d.moved)
            || self.desk.fence_drag.as_ref().is_some_and(|d| d.moved);
        let draining = !self.state.drip.draining.is_empty();
        // A flip clock turning its cards.
        let flipping = self
            .config
            .desktop
            .widgets
            .iter()
            .any(|w| w.kind == "clock" && crate::modules::clocks::flipping(w));
        let wallpaper = self.state.wallpaper_before.is_some();
        // The drip card, while its shaders are made.
        let liquid = crate::render::gel::awaited();
        fading || dragging || draining || flipping || wallpaper || liquid
    }

    /// Moves the drip widgets' liquid on: while a song plays it drips and
    /// rises, at the fastest rhythm of each screen's drip widgets; a screen
    /// being cleaned up drains. Saved now and then, so it is still there
    /// after a restart.
    pub(in crate::app) fn drip_tick(&mut self, now: Instant) {
        use crate::modules::drip;
        let dt = self.desk.drip_last.map_or(0.0, |last| {
            now.saturating_duration_since(last).as_secs_f32()
        });
        self.desk.drip_last = Some(now);
        let playing = self.state.media.as_ref().is_some_and(|t| t.playing);
        let mut changed = false;
        if playing {
            let mut fills: Vec<(u32, f32)> = Vec::new();
            for w in &self.config.desktop.widgets {
                if w.kind == "music" && w.style == "drip" {
                    let fill = drip::fill_time(&w.drip);
                    match fills.iter_mut().find(|(s, _)| *s == w.screen) {
                        Some((_, f)) => *f = f.min(fill),
                        None => fills.push((w.screen, fill)),
                    }
                }
            }
            if !fills.is_empty() {
                self.state.drip.clock += dt.min(0.25);
            }
            for (screen, fill) in fills {
                if self.state.drip.draining.contains_key(&screen) {
                    continue;
                }
                let level = self.state.drip.levels.entry(screen).or_insert(0.0);
                let next = (*level + dt.min(30.0) / fill * drip::MAX_LEVEL).min(drip::MAX_LEVEL);
                changed |= next != *level;
                *level = next;
            }
        }
        let mut drained = Vec::new();
        for (&screen, &(from, since)) in &self.state.drip.draining {
            let k =
                (now.saturating_duration_since(since).as_secs_f32() / drip::DRAIN_TIME).min(1.0);
            self.state.drip.levels.insert(screen, from * (1.0 - k * k));
            if k >= 1.0 {
                drained.push(screen);
            }
        }
        for screen in drained {
            self.state.drip.draining.remove(&screen);
            self.state.drip.levels.remove(&screen);
            drip::save(&self.state.drip.levels);
            self.mark_desks_dirty();
        }
        if changed
            && now
                .saturating_duration_since(self.desk.drip_saved)
                .as_secs()
                >= 20
        {
            self.desk.drip_saved = now;
            drip::save(&self.state.drip.levels);
        }
    }

    /// Starts or stops the desktop's animation timer (about 30 frames a
    /// second, only while something moves).
    pub(in crate::app) fn keep_desk_animating(&mut self, now: Instant) {
        let want = self.desk_moving(now);
        // Beautiful lyrics glide at 60 frames a second as a line starts;
        // the rest needs 30.
        let playing = self.state.media.as_ref().is_some_and(|t| t.playing);
        let smooth = playing
            && crate::modules::lyric_fx::gliding(&self.state)
            && self
                .config
                .desktop
                .widgets
                .iter()
                .any(|w| w.kind == "lyrics" && w.style == "beautiful");
        // A video wallpaper plays as smoothly as the screen allows.
        let video = self
            .wall
            .live
            .as_ref()
            .is_some_and(|l| matches!(l, crate::live_wallpaper::Live::Video(_)) && l.moving());
        let every = if video {
            16
        } else {
            self.config.appearance.frame_ms(smooth)
        };
        // Fewer frames while the shell uses too much.
        let every = crate::pace::frame(every);
        if want == self.desk.anim && (!want || every == self.desk.anim_ms) {
            return;
        }
        self.desk.anim = want;
        self.desk.anim_ms = every;
        // SAFETY: Starts, retimes or stops a timer on our own window.
        unsafe {
            if want {
                windows::Win32::UI::WindowsAndMessaging::SetTimer(
                    Some(self.control),
                    crate::app::TIMER_DESK_ANIM,
                    every,
                    None,
                );
            } else {
                let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(
                    Some(self.control),
                    crate::app::TIMER_DESK_ANIM,
                );
            }
        }
    }

    /// A frame of the desktop's animation: redraw the layers that show.
    pub(in crate::app) fn desk_anim_tick(&mut self) {
        let now = Instant::now();
        if self
            .state
            .wallpaper_before
            .as_ref()
            .is_some_and(|(_, _, since)| since.elapsed() >= widgets::WALLPAPER_FADE)
        {
            self.drop_old_wallpaper();
        }
        // The timer runs faster than a video or a GIF has frames: without a
        // new one, and with nothing else moving, there is nothing to draw.
        if self.wall.live.is_some() && !self.advance_live(now) && !self.desk_moves_besides_live(now)
        {
            return;
        }
        for desk in &mut self.desk.desks {
            if !desk.covered || desk.raised() {
                desk.tick = true;
            }
        }
    }

    /// Whether a widget on the desktop shows what is playing.
    pub(in crate::app) fn desk_shows_media(&self) -> bool {
        !self.desk.desks.is_empty()
            && self
                .config
                .desktop
                .widgets
                .iter()
                .any(|w| w.kind == "music" || w.kind == "lyrics")
    }

    /// Whether a widget on the desktop shows lyrics.
    pub(in crate::app) fn desk_wants_lyrics(&self) -> bool {
        !self.desk.desks.is_empty()
            && self
                .config
                .desktop
                .widgets
                .iter()
                .any(|w| w.kind == "lyrics" || (w.kind == "music" && w.shows("lyrics")))
    }

    /// Draws the layers that changed and show.
    pub(in crate::app) fn draw_desks(&mut self, now: Instant) {
        let view = DeskView {
            editing: self.desk.editing,
            note: self.desk.note,
            screen: 0,
            caret: true,
            focus: self.desk.focus,
            panel_scroll: self.desk.panel_scroll,
            list: self.desk.list,
            list_scroll: self.desk.list_scroll,
        };
        let numbers: Vec<u32> = (0..self.desk.desks.len())
            .map(|i| self.desk_number(i))
            .collect();
        let palette = self.theme.palette;
        let other = self.theme_other.palette;
        let dark = self.theme.dark;
        // Only the layers drawn now need their items laid out (this runs on
        // every frame of anything, the bar's included).
        let drawn: Vec<bool> = self
            .desk
            .desks
            .iter()
            .map(|desk| (desk.dirty || desk.tick) && (!desk.covered || desk.raised()))
            .collect();
        if !drawn.contains(&true) {
            return;
        }
        // Where only widgets that follow the music move, only they are
        // drawn again.
        let alone = !self.desk.editing
            && self.wall.live.is_none()
            && self.desk.note.is_none()
            && self.desk.band.is_none()
            && !self.desk_moving_else(now);
        let mut drawn = drawn;
        for (i, whole) in drawn.iter_mut().enumerate() {
            *whole = *whole && !self.draw_moving_widgets(i, alone, now);
        }
        if !drawn.contains(&true) {
            return;
        }
        let icon_sets: Vec<(Vec<DeskIcon>, Vec<widgets::Fence>)> = self
            .desk
            .desks
            .iter()
            .enumerate()
            .map(|(i, desk)| {
                if drawn[i] && numbers[i] == 0 {
                    self.icon_layout(desk)
                } else {
                    (Vec::new(), Vec::new())
                }
            })
            .collect();
        let bands: Vec<Option<Rect>> = (0..self.desk.desks.len())
            .map(|i| if drawn[i] { self.band_on(i) } else { None })
            .collect();
        let places: Vec<_> = (0..self.desk.desks.len())
            .map(|i| {
                if drawn[i] {
                    self.drop_places(i)
                } else {
                    (Vec::new(), Vec::new(), None, 0.0)
                }
            })
            .collect();
        let fade = |since: &Instant| {
            (now.duration_since(*since).as_secs_f32() / widgets::HOVER_TIME.as_secs_f32())
                .clamp(0.0, 1.0)
        };
        let hover = self
            .desk
            .hover
            .as_ref()
            .map(|(id, since)| (id.clone(), fade(since)));
        let hover_left = self
            .desk
            .hover_left
            .as_ref()
            .map(|(id, since)| (id.clone(), 1.0 - fade(since)));
        let dragged_icon = self.desk.icon_drag.clone().filter(|d| d.moved);
        let live = self.wall.live.as_ref();
        for (i, desk) in self.desk.desks.iter_mut().enumerate() {
            if !drawn[i] {
                continue;
            }
            let (icons, fences) = &icon_sets[i];
            let band = bands[i];
            // Dragged items follow the pointer together.
            let dragged = dragged_icon.as_ref().and_then(|drag| {
                let (px, py) = desk.pointer?;
                let moving: Vec<usize> = icons
                    .iter()
                    .enumerate()
                    .filter(|(_, icon)| drag.ids.contains(&icon.id))
                    .map(|(n, _)| n)
                    .collect();
                Some((moving, (px - drag.from.0, py - drag.from.1)))
            });
            desk.dirty = false;
            desk.tick = false;
            let tokens = Tokens::for_scale(&self.config, desk.scale);
            let bounds = desk.bounds();
            let pointer = desk.pointer;
            let pressed = desk.pressed.is_some() || desk.drag.is_some();
            let scale = desk.scale;
            let under_glass = if desk.raised() {
                Vec::new()
            } else {
                desk.under_glass.clone()
            };
            let mut hits = Vec::new();
            let mut placed = Vec::new();
            let config = &self.config;
            let state = &self.state;
            let view = DeskView {
                screen: numbers[i],
                ..view
            };
            let mut glass = crate::ui::glass(config, &palette);
            if let Some((look, _)) = &mut glass
                && crate::ui::still_wallpaper(config, state)
            {
                let surface = desk.surface();
                let (w, h) = (surface.width, surface.height);
                look.wallpaper = self.gpu.wallpaper_picture(&state.wallpaper, w, h);
            }
            let drawn = self.gpu.frame_clear(desk.surface(), 96.0 * scale, |p| {
                p.glass = glass;
                // The animated wallpaper first, under everything.
                if let Some(live) = live {
                    live.paint(p, bounds);
                }
                let mut ui = Ui {
                    p,
                    pal: &palette,
                    t: &tokens,
                    config,
                    state,
                    hits: &mut hits,
                    pointer,
                    pressed,
                    now,
                    layer: palette.surface_container,
                };
                placed = widgets::draw(
                    &mut ui,
                    bounds,
                    &config.desktop.widgets,
                    view,
                    widgets::DeskExtras {
                        icons,
                        fences,
                        band,
                        dragged,
                        hover: hover.clone(),
                        hover_left: hover_left.clone(),
                        slots: &places[i].0,
                        targets: &places[i].1,
                        drop_fence: places[i].2.as_deref(),
                        drop_fade: places[i].3,
                        palettes: (palette, other, dark),
                    },
                );
                // Under a panel's clear glass, the wallpaper alone.
                for &part in &under_glass {
                    ui.p.wipe(part);
                    ui.p.clip(part);
                    if let Some(live) = live {
                        live.paint(ui.p, bounds);
                    } else if config.desktop.wallpaper && !state.engine {
                        widgets::wallpaper(&mut ui, bounds);
                    }
                    ui.p.unclip();
                }
            });
            desk.icons = icons
                .iter()
                .map(|icon| (icon.id.clone(), icon.rect))
                .collect();
            desk.fences = fences
                .iter()
                .map(|fence| (fence.key.to_string(), fence.rect))
                .collect();
            if let Err(error) = drawn {
                kromashell_shell::log::line(&format!("could not draw the desktop: {error:#}"));
            }
            desk.hits = hits;
            desk.placed = placed;
        }
    }

    /// Draws again only the widgets of a layer that move with the music.
    /// `false` when the whole layer has to be drawn: something else changed
    /// (or moves, when they are not `alone`), or another item sits too
    /// close to one of them.
    fn draw_moving_widgets(&mut self, i: usize, alone: bool, now: Instant) -> bool {
        let config = &self.config;
        let state = &self.state;
        let palettes = (
            self.theme.palette,
            self.theme_other.palette,
            self.theme.dark,
        );
        let desk = &mut self.desk.desks[i];
        let bounds = desk.bounds();
        let scale = desk.scale;
        let moving = if alone && desk.drag.is_none() && desk.under_glass.is_empty() {
            let around: Vec<Rect> = desk
                .icons
                .iter()
                .chain(&desk.fences)
                .map(|(_, r)| *r)
                .collect();
            widgets::moving(&config.desktop.widgets, &desk.placed, &around, bounds)
        } else {
            Vec::new()
        };
        let parts: Vec<windows::Win32::Foundation::RECT> = moving
            .iter()
            .map(|(_, _, reach)| widgets::pixels(*reach, scale))
            .collect();
        let fresh = desk.dirty;
        if !desk.surface().in_parts(fresh, &parts) {
            return false;
        }
        desk.tick = false;
        let tokens = Tokens::for_scale(config, scale);
        let mut glass = crate::ui::glass(config, &palettes.0);
        if let Some((look, _)) = &mut glass
            && crate::ui::still_wallpaper(config, state)
        {
            let surface = desk.surface();
            let (w, h) = (surface.width, surface.height);
            look.wallpaper = self.gpu.wallpaper_picture(&state.wallpaper, w, h);
        }
        let pointer = desk.pointer;
        // What can be pressed on them does not move: the last whole frame's
        // regions stay.
        let mut hits = Vec::new();
        let drawn = self
            .gpu
            .frame_parts(desk.surface(), 96.0 * scale, &parts, |p| {
                p.glass = glass;
                let mut ui = Ui {
                    p,
                    pal: &palettes.0,
                    t: &tokens,
                    config,
                    state,
                    hits: &mut hits,
                    pointer,
                    pressed: false,
                    now,
                    layer: palettes.0.surface_container,
                };
                widgets::draw_moving(&mut ui, bounds, &config.desktop.widgets, &moving, palettes);
            });
        if let Err(error) = drawn {
            kromashell_shell::log::line(&format!("could not draw the desktop: {error:#}"));
        }
        true
    }

    /// Follows the pointer over the layers: whether they take the mouse,
    /// and hover feedback.
    pub(in crate::app) fn desk_poll(&mut self) {
        if self.desk.desks.is_empty() {
            return;
        }
        let mut point = POINT::default();
        // SAFETY: Out-pointer is a valid local.
        if unsafe { GetCursorPos(&mut point) }.is_err() {
            return;
        }
        for desk in &mut self.desk.desks {
            let r = desk.rect;
            let inside =
                point.x >= r.left && point.x < r.right && point.y >= r.top && point.y < r.bottom;
            let logical = inside.then(|| desk.to_logical(point.x - r.left, point.y - r.top));
            let before = desk.pointer.and_then(|(x, y)| {
                desk.hits
                    .iter()
                    .rev()
                    .find(|h| h.rect.contains(x, y))
                    .map(|h| h.rect)
            });
            let after = logical.and_then(|(x, y)| {
                desk.hits
                    .iter()
                    .rev()
                    .find(|h| h.rect.contains(x, y))
                    .map(|h| h.rect)
            });
            // Entering or leaving a box redraws it too: an auto-hidden box
            // expands while the pointer is over it and rolls up when it
            // leaves.
            let fence_before = desk.pointer.and_then(|(x, y)| {
                desk.fences
                    .iter()
                    .find(|(_, r)| r.contains(x, y))
                    .map(|(key, _)| key.clone())
            });
            let fence_after = logical.and_then(|(x, y)| {
                desk.fences
                    .iter()
                    .find(|(_, r)| r.contains(x, y))
                    .map(|(key, _)| key.clone())
            });
            if before != after || fence_before != fence_after {
                desk.dirty = true;
            }
            desk.pointer = logical;
            desk.update_transparency(logical, point);
        }
        // Which item the pointer rests on, for the hover effect.
        let dragging = self.desk.icon_drag.is_some() || self.desk.band.is_some();
        let under = (!dragging)
            .then(|| {
                self.desk.desks.iter().find_map(|desk| {
                    let (x, y) = desk.pointer?;
                    if desk.placed.iter().any(|(_, r)| r.contains(x, y)) {
                        return None;
                    }
                    desk.icons
                        .iter()
                        .find(|(_, r)| r.contains(x, y))
                        .map(|(id, _)| id.clone())
                })
            })
            .flatten();
        if under.as_deref() != self.desk.hover.as_ref().map(|(id, _)| id.as_str()) {
            let now = Instant::now();
            self.desk.hover_left = self.desk.hover.take().map(|(id, _)| (id, now));
            self.desk.hover = under.map(|id| (id, now));
            self.mark_desks_dirty();
        }
    }
}
