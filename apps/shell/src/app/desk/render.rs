use std::time::Instant;

use kromashell_config::Widget;
use kromashell_core::geom::Rect;
use windows::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};

use crate::{
    app::{
        App,
        screen_walls::{put_on, take_off},
    },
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
        self.wall_listens()
            || self.desk_music_moves()
            || self.desk_eye_moves(now)
            || self.desk_moving_else(now)
    }

    /// Whether something on the desktop moves besides its music widgets.
    fn desk_moving_else(&self, now: Instant) -> bool {
        self.lives().any(crate::live_wallpaper::Live::moving)
            || self.desk_effects(now)
            || self.wall_turns(now)
    }

    /// Whether a musical wallpaper turns, or shows a new word.
    fn wall_turns(&self, now: Instant) -> bool {
        self.music_wall() && crate::modules::music_wall::moves(&self.state, now)
    }

    /// Whether the musical wallpaper listens for the next beat.
    fn wall_listens(&self) -> bool {
        self.music_wall() && self.state.media.as_ref().is_some_and(|t| t.playing)
    }

    /// Whether anything but the animated wallpaper moves.
    fn desk_moves_besides_live(&self, now: Instant) -> bool {
        self.desk_effects(now)
            || self.desk_music_moves()
            || self.desk_eye_moves(now)
            || self.wall_turns(now)
    }

    /// Whether an eye blinks, or is still on its way to the pointer.
    fn desk_eye_moves(&self, now: Instant) -> bool {
        let (x, y) = (
            self.desk.eye_target.0 - self.desk.eye_look.0,
            self.desk.eye_target.1 - self.desk.eye_look.1,
        );
        self.desk_has_eye()
            && (x.hypot(y) > 2.0
                || crate::modules::mouth::until_blink(widgets::anim_time(now)) == 0.0)
    }

    fn desk_has_eye(&self) -> bool {
        let mut all = self.config.desktop.widgets.iter();
        all.any(crate::modules::visualizer::has_eye)
    }

    /// Where the eye looks, from a layer's corner.
    fn gaze_on(&self, i: usize) -> Option<(f32, f32)> {
        let desk = &self.desk.desks[i];
        Some((
            (self.desk.eye_look.0 - desk.rect.left as f32) / desk.scale,
            (self.desk.eye_look.1 - desk.rect.top as f32) / desk.scale,
        ))
    }

    /// Whether a music widget moves: one that does, while a song plays.
    pub(super) fn desk_music_moves(&self) -> bool {
        let away = |w: &Widget| !self.desk.editing && self.musical(w.screen);
        self.state.media.as_ref().is_some_and(|t| t.playing)
            && self
                .config
                .desktop
                .widgets
                .iter()
                .any(|w| widgets::moves_with_music(w) && !(widgets::gives_way(w) && away(w)))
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
        fading || dragging || flipping || wallpaper || liquid
    }

    /// Moves the drip widgets' liquid on while a song plays.
    pub(in crate::app) fn drip_tick(&mut self, now: Instant) {
        let dt = self.desk.drip_last.map_or(0.0, |last| {
            now.saturating_duration_since(last).as_secs_f32()
        });
        self.desk.drip_last = Some(now);
        if self.state.media.as_ref().is_some_and(|t| t.playing) {
            self.state.drip.clock += dt.min(0.25);
        }
    }

    /// Starts or stops the desktop's animation timer (about 30 frames a
    /// second, only while something moves).
    pub(in crate::app) fn keep_desk_animating(&mut self, now: Instant) {
        let want = self.desk_moving(now);
        // At rest, it wakes only for the next blink.
        let shown = self.desk.desks.iter().any(|d| !d.covered || d.raised());
        if !want && shown && self.desk_has_eye() {
            let wait = crate::modules::mouth::until_blink(widgets::anim_time(now));
            // SAFETY: Sets, or sets again, a timer on our own window.
            unsafe {
                windows::Win32::UI::WindowsAndMessaging::SetTimer(
                    Some(self.control),
                    crate::app::TIMER_BLINK,
                    (wait * 1000.0) as u32 + 5,
                    None,
                );
            }
        }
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
            .lives()
            .any(|l| matches!(l, crate::live_wallpaper::Live::Video(_)) && l.moving());
        let every = if video {
            16
        } else {
            // The musical wallpaper too, so a hit shows as it sounds.
            self.config
                .appearance
                .frame_ms(smooth || self.wall_listens())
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
        let new_frame = self.advance_live(now) | self.advance_screen_walls(now);
        if self.any_live()
            && !new_frame
            && !self.wall_listens()
            && !self.desk_moves_besides_live(now)
        {
            return;
        }
        // The sound at this very moment, so it moves with each frame.
        if let Some(spectrum) = &self.playback.spectrum {
            self.state.spectrum = spectrum.frame_at(now);
        }
        // The musical wallpaper stands still between a beat or a word and
        // the next: nothing is drawn then.
        if self.music_wall() {
            // Colours are chosen over the look they are for.
            if self.state.wall_panel.is_none() {
                self.state.beats.hear(&self.state.spectrum, now);
            }
            // (A video on another screen moves with its own frames.)
            let moves = new_frame || self.desk_moves_besides_live(now);
            // Once more after the last move, for where it ends.
            if !std::mem::replace(&mut self.desk.wall_moved, moves) && !moves {
                return;
            }
        }
        // Quick to turn, and soft as it arrives.
        let turn = 1.0 - (-(self.desk.anim_ms as f32) / 70.0).exp();
        self.desk.eye_look.0 += (self.desk.eye_target.0 - self.desk.eye_look.0) * turn;
        self.desk.eye_look.1 += (self.desk.eye_target.1 - self.desk.eye_look.1) * turn;
        for desk in &mut self.desk.desks {
            if !desk.covered || desk.raised() {
                desk.tick = true;
            }
        }
    }

    /// Whether a widget on the desktop shows what is playing.
    pub(in crate::app) fn desk_shows_media(&self) -> bool {
        !self.desk.desks.is_empty()
            && (self.music_wall()
                || self
                    .config
                    .desktop
                    .widgets
                    .iter()
                    .any(|w| w.kind == "music" || w.kind == "lyrics"))
    }

    /// Whether a widget on the desktop shows lyrics.
    pub(in crate::app) fn desk_wants_lyrics(&self) -> bool {
        !self.desk.desks.is_empty()
            && (self.music_wall()
                || self
                    .config
                    .desktop
                    .widgets
                    .iter()
                    .any(|w| w.kind == "lyrics" || (w.kind == "music" && w.shows("lyrics"))))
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
            no_bar: false,
        };
        let numbers: Vec<u32> = (0..self.desk.desks.len())
            .map(|i| self.desk_number(i))
            .collect();
        let no_bars: Vec<bool> = self
            .desk
            .desks
            .iter()
            .map(|desk| !self.screen_shows_bar(desk.monitor))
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
            && self.state.wall_panel.is_none()
            && !self.any_live()
            && self.desk.note.is_none()
            && self.desk.band.is_none()
            && !self.desk_moving_else(now);
        let mut drawn = drawn;
        for (i, whole) in drawn.iter_mut().enumerate() {
            if !*whole {
                continue;
            }
            put_on(&mut self.state, &mut self.wall.screen_walls, numbers[i]);
            *whole = !self.draw_moving_widgets(i, alone, now);
            take_off(&mut self.state, &mut self.wall.screen_walls);
        }
        if !drawn.contains(&true) {
            return;
        }
        let icon_sets: Vec<(Vec<DeskIcon>, Vec<widgets::Fence>)> = self
            .desk
            .desks
            .iter()
            .enumerate()
            .map(|(i, _)| {
                if drawn[i] {
                    self.icon_layout(i)
                } else {
                    (Vec::new(), Vec::new())
                }
            })
            .collect();
        // Held items that come from another screen, over this one: drawn
        // here, and not this layer's.
        let own_icons: Vec<usize> = icon_sets.iter().map(|(icons, _)| icons.len()).collect();
        let mut icon_sets = icon_sets;
        for (i, set) in icon_sets.iter_mut().enumerate() {
            if drawn[i] {
                set.0.extend(self.visiting_icons(i));
            }
        }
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
        let gazes: Vec<_> = (0..self.desk.desks.len())
            .map(|i| self.gaze_on(i))
            .collect();
        for (i, desk) in self.desk.desks.iter_mut().enumerate() {
            if !drawn[i] {
                continue;
            }
            self.state.gaze = gazes[i];
            let own = put_on(&mut self.state, &mut self.wall.screen_walls, numbers[i]);
            let live = if own {
                self.wall
                    .screen_walls
                    .get(&numbers[i])
                    .and_then(|wall| wall.live(self.state.live))
            } else {
                self.wall.live.as_ref()
            }
            .filter(|_| !crate::ui::music_wall(&self.config, &self.state));
            let (icons, fences) = &icon_sets[i];
            let band = bands[i];
            // Dragged items follow the pointer together.
            let dragged = dragged_icon.as_ref().and_then(|drag| {
                if drag.over != i {
                    return None;
                }
                if drag.layer != i {
                    // Already around the pointer.
                    return Some(((own_icons[i]..icons.len()).collect(), (0.0, 0.0)));
                }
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
                no_bar: no_bars[i],
                // Only one screen's front is being painted.
                editing: view.editing
                    && !(state.brush.as_ref()).is_some_and(|b| b.alone && b.screen != numbers[i]),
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
                if let Some(panel) = &state.wall_panel
                    && panel.screen == numbers[i]
                {
                    crate::modules::music_wall::panel(&mut ui, bounds, panel);
                }
                // Under a panel's clear glass, the wallpaper alone.
                for &part in &under_glass {
                    ui.p.wipe(part);
                    ui.p.clip(part);
                    if crate::ui::music_wall(config, state) {
                        crate::modules::music_wall::draw(&mut ui, bounds);
                    } else if let Some(live) = live {
                        live.paint(ui.p, bounds);
                    } else if crate::ui::paints_wallpaper(config, state) {
                        widgets::wallpaper(&mut ui, bounds);
                    }
                    ui.p.unclip();
                }
            });
            desk.icons = icons
                .iter()
                .take(own_icons[i])
                .map(|icon| (icon.id.clone(), icon.rect))
                .collect();
            desk.fences = fences
                .iter()
                .map(|fence| (fence.key.to_string(), fence.rect))
                .collect();
            // What is let go on a folder or the bin goes into it.
            let inside: Vec<([i32; 4], String)> = desk
                .icons
                .iter()
                .filter(|(id, _)| {
                    self.desk
                        .items
                        .iter()
                        .any(|item| item.id == *id && crate::app::desk_icons::takes(item))
                })
                .map(|(id, r)| {
                    let (r, x, y) = (r.scale(scale), desk.rect.left, desk.rect.top);
                    let sides = [
                        x + r.x as i32,
                        y + r.y as i32,
                        x + r.right() as i32,
                        y + r.bottom() as i32,
                    ];
                    (sides, id.clone())
                })
                .collect();
            crate::dragdrop::set_places(desk.hwnd, inside);
            if let Err(error) = drawn {
                kromashell_shell::log::line(&format!("could not draw the desktop: {error:#}"));
            }
            desk.hits = hits;
            desk.placed = placed;
            take_off(&mut self.state, &mut self.wall.screen_walls);
        }
    }

    /// Draws again only the widgets of a layer that move with the music.
    /// `false` when the whole layer has to be drawn: something else changed
    /// (or moves, when they are not `alone`), or another item sits too
    /// close to one of them.
    fn draw_moving_widgets(&mut self, i: usize, alone: bool, now: Instant) -> bool {
        self.state.gaze = self.gaze_on(i);
        let no_bar = !self.screen_shows_bar(self.desk.desks[i].monitor);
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
                let view = DeskView {
                    no_bar,
                    ..DeskView::default()
                };
                widgets::draw_moving(
                    &mut ui,
                    bounds,
                    &config.desktop.widgets,
                    &moving,
                    palettes,
                    view,
                );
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
        self.desk.eye_target = (point.x as f32, point.y as f32);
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
