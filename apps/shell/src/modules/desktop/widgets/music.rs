use std::time::Instant;

use kromashell_config::Widget;
use kromashell_core::geom::Rect;
use kromashell_theme::Color;

use crate::{
    actions::Action,
    icons,
    media::{Control, Repeat},
    render::paint::TextStyle,
    state,
    strings::text,
    ui::Ui,
};

use super::{
    common::{accent, anim_time, format_time, time_size},
    music_cards::{
        music_drip, music_front, music_pill, music_poster, music_record, music_spectrum,
        music_vinyl,
    },
};

/// widgets (an app's window list).
pub fn player_card(ui: &mut Ui, track: &crate::media::Track, r: Rect) {
    let t = *ui.t;
    let p = *ui.pal;
    let (main, on_main) = (p.primary, p.on_primary);
    let track = Some(track);
    let (title, artist) = title_and_artist(track);
    let playing = track.is_some_and(|t| t.playing);
    let side = r.h.min(r.w * 0.38);
    let cover = Rect::new(r.x, r.y + (r.h - side) / 2.0, side, side);
    ui.p.glow(
        cover,
        t.rounding.medium,
        Color::rgba(0.0, 0.0, 0.0, 0.3),
        6.0,
    );
    cover_art(ui, track, cover, t.rounding.medium, main);
    let x = cover.right() + t.spacing.large;
    let w = r.right() - x;
    // Each part a share of the card's height, so the bars always have room
    // whatever the screen's scale.
    let title_h = r.h * 0.2;
    ui.p.text(
        &title,
        Rect::new(x, r.y, w, title_h),
        TextStyle::new(title_h * 0.78).weight(750.0),
        p.on_surface,
    );
    let artist_h = r.h * 0.16;
    ui.p.text(
        &artist,
        Rect::new(x, r.y + title_h, w, artist_h),
        TextStyle::new(artist_h * 0.78).weight(500.0),
        p.on_surface_variant,
    );
    let bars = Rect::new(x, r.y + r.h * 0.4, w, r.h * 0.28);
    spectrum_bars(ui, None, track, bars, main, playing);
    let controls_h = r.h * 0.3;
    let row = Rect::new(x, r.bottom() - controls_h, w, controls_h);
    trio(ui, track, row, main, on_main, p.on_surface);
}

pub(super) fn music(ui: &mut Ui, widget: &Widget, card: Rect, r: Rect) {
    match widget.style.as_str() {
        "wave" => music_wave(ui, widget, card, r),
        "vinyl" => music_vinyl(ui, widget, card, r),
        "poster" => music_poster(ui, widget, card, r),
        "pill" => music_pill(ui, widget, r),
        "spectrum" => music_spectrum(ui, widget, card, r),
        "record" => music_record(ui, widget, card, r),
        "front" => music_front(ui, widget, card, r),
        "drip" => music_drip(ui, widget, card),
        _ => music_glass(ui, widget, card, r),
    }
}

/// The cover, rounded, or the theme's colour with a note when there is
/// none.
pub(super) fn cover_art(
    ui: &mut Ui,
    track: Option<&crate::media::Track>,
    rect: Rect,
    radius: f32,
    main: Color,
) {
    // A click on the cover brings the player forward.
    if track.is_some() {
        ui.click(rect, Action::OpenPlayer);
    }
    match track.and_then(|t| t.artwork.clone()) {
        Some(art) => ui.p.image(art_key(track), &art, rect, radius),
        None => {
            ui.p.rect(rect, radius, main.with_alpha(0.85));
            let (cx, cy) = rect.center();
            ui.p.icon(
                icons::MUSIC_NOTE,
                cx,
                cy,
                rect.w.min(rect.h) * 0.42,
                1.0,
                ui.pal.on_primary,
            );
        }
    }
}

/// A thin progress bar with the times beside or under it.
pub(super) fn progress_line(
    ui: &mut Ui,
    widget: &Widget,
    track: Option<&crate::media::Track>,
    r: Rect,
    main: Color,
) -> f32 {
    let t = *ui.t;
    let p = *ui.pal;
    let mut used = 0.0;
    let (position, duration) = position_of(track);
    if widget.shows("progress") {
        let bar = Rect::new(r.x, r.y, r.w, 4.0);
        ui.p.rect(bar, 2.0, p.on_surface.with_alpha(0.15));
        let done = if duration > 0.0 {
            (position / duration).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if done > 0.0 {
            ui.p.rect_gradient(
                Rect::new(bar.x, bar.y, (bar.w * done).max(4.0), 4.0),
                2.0,
                main,
                p.secondary,
            );
        }
        used += 4.0 + t.spacing.small;
    }
    if widget.shows("time") && duration > 0.0 {
        let size = time_size(ui, r.w);
        let h = size * 1.4;
        let style = TextStyle::new(size);
        let y = r.y + used;
        ui.p.text(
            &format_time(position),
            Rect::new(r.x, y, r.w / 2.0, h),
            style,
            p.on_surface_variant,
        );
        let total = format_time(duration);
        let (tw, _) = ui.p.measure(&total, style);
        ui.p.text(
            &total,
            Rect::new(r.right() - tw, y, tw, h),
            style,
            p.on_surface_variant,
        );
        used += h;
    }
    used
}

/// Previous, play and next, centred in `row`: play filled in `main`, the
/// others in `side_ink`.
pub(super) fn trio(
    ui: &mut Ui,
    track: Option<&crate::media::Track>,
    row: Rect,
    main: Color,
    ink: Color,
    side_ink: Color,
) {
    let size = row.h;
    let small = size * 0.72;
    let (cx, cy) = row.center();
    let step = (size * 1.5).min(row.w / 3.0);
    let playing = track.is_some_and(|t| t.playing);
    let play = Rect::new(cx - size / 2.0, cy - size / 2.0, size, size);
    if track.is_some_and(|t| t.toggle) {
        ui.p.glow(play, size / 2.0, main.with_alpha(0.4), 8.0);
        ui.icon_button(
            play,
            if playing {
                icons::PAUSE
            } else {
                icons::PLAY_ARROW
            },
            size * 0.55,
            1.0,
            Some(main),
            ink,
            Action::Media(Control::PlayPause),
        );
    } else {
        ui.p.icon(
            icons::PLAY_ARROW,
            cx,
            cy,
            size * 0.55,
            1.0,
            side_ink.with_alpha(0.4),
        );
    }
    for (dx, glyph, control, enabled) in [
        (
            -step,
            icons::SKIP_PREVIOUS,
            Control::Previous,
            track.is_some_and(|t| t.previous),
        ),
        (
            step,
            icons::SKIP_NEXT,
            Control::Next,
            track.is_some_and(|t| t.next),
        ),
    ] {
        let b = Rect::new(cx + dx - small / 2.0, cy - small / 2.0, small, small);
        if enabled {
            ui.icon_button(
                b,
                glyph,
                small * 0.75,
                1.0,
                None,
                side_ink,
                Action::Media(control),
            );
        } else {
            ui.p.icon(
                glyph,
                cx + dx,
                cy,
                small * 0.75,
                1.0,
                side_ink.with_alpha(0.35),
            );
        }
    }
}

/// The song as a row of bars, lit as far as it has played. They follow the
/// sound (as `widget` says) while it is heard, or stand for the song.
pub(super) fn spectrum_bars(
    ui: &mut Ui,
    widget: Option<&Widget>,
    track: Option<&crate::media::Track>,
    r: Rect,
    main: Color,
    playing: bool,
) {
    let p = *ui.pal;
    let (position, duration) = position_of(track);
    let done = if duration > 0.0 {
        (position / duration).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let seed = track.map_or(7_u32, |t| {
        t.title.bytes().fold(2_166_136_261_u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(16_777_619)
        })
    });
    let (bar, gap) = (3.0_f32, 3.5_f32);
    let fits = ((r.w + gap) / (bar + gap)).floor().max(1.0) as usize;
    let count = match widget.map_or(0, |w| w.bars as usize) {
        0 => fits,
        n => n.min((r.w / 2.5) as usize).max(1),
    };
    let slot = (r.w + gap) / count as f32;
    let (bar, gap) = if count == fits {
        (bar, gap)
    } else {
        (slot * 0.5, slot * 0.5)
    };
    let sound = (playing && ui.state.spectrum.level > 0.01)
        .then(|| crate::modules::visualizer::Sound::new(&ui.state.spectrum, widget));
    let cy = r.y + r.h / 2.0;
    let time = anim_time(Instant::now());
    for i in 0..count {
        let mut h = seed.wrapping_add((i as u32).wrapping_mul(2_654_435_761));
        h ^= h >> 15;
        h = h.wrapping_mul(2_246_822_519);
        h ^= h >> 13;
        let rnd = (h & 0xffff) as f32 / 65535.0;
        let shape = 0.55 + 0.45 * (i as f32 * 0.35).sin().abs();
        let mut amp = (0.22 + 0.78 * rnd) * shape;
        if playing {
            amp *= 0.82 + 0.18 * (time * 6.0 + i as f32 * 0.7).sin();
        }
        if let Some(sound) = &sound {
            // A little of the song's own shape under the sound.
            amp = 0.06 + 0.12 * rnd + 0.82 * sound.bar(i, count);
        }
        let bh = (r.h * amp).max(bar);
        let x = r.x + i as f32 * (bar + gap);
        let lit = (i as f32 + 0.5) / count as f32 <= done;
        let c = if lit {
            main
        } else {
            p.on_surface.with_alpha(0.28)
        };
        ui.p.rect(Rect::new(x, cy - bh / 2.0, bar, bh), bar / 2.0, c);
    }
}

// ---- music: glass and wave -------------------------------------------------

/// Shuffle: two crossing paths with arrowheads, drawn (the icon font has no
/// such glyph).
fn draw_shuffle(ui: &mut Ui, cx: f32, cy: f32, size: f32, c: Color) {
    let h = size * 0.36;
    let w = 1.8;
    ui.p.line((cx - h, cy - h * 0.7), (cx + h, cy + h * 0.7), w, c);
    ui.p.line((cx - h, cy + h * 0.7), (cx + h, cy - h * 0.7), w, c);
    let a = h * 0.45;
    for (tip, dir) in [
        ((cx + h, cy - h * 0.7), -1.0),
        ((cx + h, cy + h * 0.7), 1.0),
    ] {
        ui.p.line(tip, (tip.0 - a, tip.1), w, c);
        ui.p.line(tip, (tip.0, tip.1 - dir * a), w, c);
    }
}

/// Repeat: a loop with an arrow; `one` adds a dot for "this song".
fn draw_repeat(ui: &mut Ui, cx: f32, cy: f32, size: f32, c: Color, one: bool) {
    let (hw, hh) = (size * 0.36, size * 0.24);
    let w = 1.8;
    ui.p.line((cx - hw, cy - hh), (cx + hw, cy - hh), w, c);
    ui.p.line((cx + hw, cy - hh), (cx + hw, cy + hh * 0.3), w, c);
    ui.p.line((cx + hw, cy + hh), (cx - hw, cy + hh), w, c);
    ui.p.line((cx - hw, cy + hh), (cx - hw, cy - hh * 0.3), w, c);
    let a = hh * 0.8;
    ui.p.line((cx + hw, cy - hh), (cx + hw - a, cy - hh - a), w, c);
    ui.p.line((cx - hw, cy + hh), (cx - hw + a, cy + hh + a), w, c);
    if one {
        ui.p.circle(cx, cy, size * 0.09, c);
    }
}

/// A toggle drawn by hand (shuffle or repeat): accent when on.
pub(super) fn toggle_button(
    ui: &mut Ui,
    b: Rect,
    on: bool,
    main: Color,
    action: Action,
    kind: Control,
    repeat: Repeat,
) {
    let p = *ui.pal;
    let colour = if on { main } else { p.on_surface_variant };
    ui.button(b, b.w / 2.0, p.on_surface, action);
    let (cx, cy) = b.center();
    match kind {
        Control::Shuffle => draw_shuffle(ui, cx, cy, b.w * 0.8, colour),
        _ => draw_repeat(ui, cx, cy, b.w * 0.8, colour, repeat == Repeat::One),
    }
    if on {
        ui.p.circle(cx, b.bottom() - 2.0, 1.6, main);
    }
}

/// Little bars that dance with the music (smoothly, from the song's
/// position, while it plays).
fn equalizer(ui: &mut Ui, right: f32, top: f32, h: f32, playing: bool, c: Color) {
    let (position, _) = position_of(ui.state.media.as_ref());
    let second = position * 2.2;
    let (bar, gap) = (3.0, 3.0);
    for i in 0..4 {
        let sound = &ui.state.spectrum;
        let level = if playing && sound.level > 0.01 {
            sound.bands[[6, 22, 42, 66][i]].clamp(0.15, 1.0)
        } else if playing {
            0.35 + 0.65 * (((second * 1.7 + i as f32 * 2.3).sin() + 1.0) / 2.0)
        } else {
            0.25
        };
        let bh = (h * level).max(3.0);
        let x = right - (4 - i) as f32 * (bar + gap) + gap;
        ui.p.rect(Rect::new(x, top + h - bh, bar, bh), bar / 2.0, c);
    }
}

/// Previous, play/pause, next, with shuffle and repeat on the sides when
/// the player offers them, across `row`.
#[allow(clippy::too_many_arguments)]
pub(super) fn transport(
    ui: &mut Ui,
    track: Option<&crate::media::Track>,
    row: Rect,
    main: Color,
    play_fill: Color,
    play_ink: Color,
) {
    let p = *ui.pal;
    let size = row.h;
    let small = size * 0.62;
    let playing = track.is_some_and(|t| t.playing);
    let (cx, cy) = row.center();
    let step = (row.w / 4.6).min(size * 1.5);
    // Play in the middle.
    let play = Rect::new(cx - size / 2.0, cy - size / 2.0, size, size);
    if track.is_some_and(|t| t.toggle) {
        ui.p.glow(play, size / 2.0, main.with_alpha(0.45), 10.0);
        ui.icon_button(
            play,
            if playing {
                icons::PAUSE
            } else {
                icons::PLAY_ARROW
            },
            size * 0.52,
            1.0,
            Some(play_fill),
            play_ink,
            Action::Media(Control::PlayPause),
        );
    } else {
        ui.p.icon(icons::PLAY_ARROW, cx, cy, size * 0.52, 1.0, p.outline);
    }
    let side = |ui: &mut Ui, dx: f32, glyph: char, control: Control, enabled: bool| {
        let b = Rect::new(cx + dx - small / 2.0, cy - small / 2.0, small, small);
        if enabled {
            ui.icon_button(
                b,
                glyph,
                small * 0.7,
                1.0,
                None,
                p.on_surface,
                Action::Media(control),
            );
        } else {
            ui.p.icon(glyph, cx + dx, cy, small * 0.7, 1.0, p.outline);
        }
    };
    side(
        ui,
        -step,
        icons::SKIP_PREVIOUS,
        Control::Previous,
        track.is_some_and(|t| t.previous),
    );
    side(
        ui,
        step,
        icons::SKIP_NEXT,
        Control::Next,
        track.is_some_and(|t| t.next),
    );
    if let Some(on) = track.and_then(|t| t.shuffle) {
        let b = Rect::new(
            cx - step * 2.0 - small / 2.0,
            cy - small / 2.0,
            small,
            small,
        );
        toggle_button(
            ui,
            b,
            on,
            main,
            Action::Media(Control::Shuffle),
            Control::Shuffle,
            Repeat::Off,
        );
    }
    if let Some(mode) = track.and_then(|t| t.repeat) {
        let b = Rect::new(
            cx + step * 2.0 - small / 2.0,
            cy - small / 2.0,
            small,
            small,
        );
        toggle_button(
            ui,
            b,
            mode != Repeat::Off,
            main,
            Action::Media(Control::Repeat),
            Control::Repeat,
            mode,
        );
    }
}

/// The song's cover as a soft wash of colour over the card (never its
/// shapes or letters), then the theme's surface over it so text reads.
pub(super) fn ambient_wash(ui: &mut Ui, widget: &Widget, card: Rect, amount: f32) {
    if widget.background == "none" {
        return;
    }
    let Some((id, wash)) = ui.state.ambient.clone() else {
        return;
    };
    let radius = ui.t.rounding.extra_large;
    let key = state::image_key(&format!("ambient:{id}"));
    ui.p.faded(amount, |painter| painter.image(key, &wash, card, radius));
    ui.p.rect(card, radius, ui.pal.surface.with_alpha(0.28));
}

pub(super) fn position_of(track: Option<&crate::media::Track>) -> (f32, f32) {
    track
        .and_then(|t| t.timeline)
        .map_or((0.0, 0.0), |timeline| {
            (
                timeline.position_at(Instant::now()).as_secs_f32(),
                timeline.duration.as_secs_f32(),
            )
        })
}

pub(super) fn art_key(track: Option<&crate::media::Track>) -> u64 {
    state::image_key(&format!(
        "cover:{}:{}",
        track.map_or("", |t| &t.title),
        track
            .and_then(|t| t.artwork.as_ref())
            .map_or(0, |a| a.width)
    ))
}

pub(super) fn title_and_artist(track: Option<&crate::media::Track>) -> (String, String) {
    let s = text();
    match track {
        Some(track) => (
            track.title.clone(),
            if track.artist.is_empty() {
                s.unknown_artist.to_string()
            } else {
                track.artist.clone()
            },
        ),
        None => (s.nothing_playing.to_string(), String::new()),
    }
}

/// Glass: the cover beside the title, a dancing equalizer, the times
/// around the progress bar, and the controls in a row below.
fn music_glass(ui: &mut Ui, widget: &Widget, card: Rect, r: Rect) {
    let t = *ui.t;
    let p = *ui.pal;
    let (main, _, _) = accent(ui, widget);
    let track = ui.state.media.clone();
    let track = track.as_ref();
    let radius = t.rounding.extra_large;
    let _ = radius;
    ambient_wash(ui, widget, card, 0.6);
    let (title, artist) = title_and_artist(track);
    let playing = track.is_some_and(|t| t.playing);
    // Rows: header (cover + names), times and bar, controls.
    let controls_h = (r.h * 0.3).clamp(30.0, 46.0);
    let time_h = 16.0;
    let cover = (r.h - controls_h - time_h - t.spacing.medium * 2.0).clamp(36.0, 72.0);
    let head = Rect::new(r.x, r.y, r.w, cover);
    let cover_rect = Rect::new(head.x, head.y, cover, cover);
    match track.and_then(|t| t.artwork.clone()) {
        Some(art) => {
            ui.click(cover_rect, Action::OpenPlayer);
            ui.p.image(art_key(track), &art, cover_rect, t.rounding.medium)
        }
        None => {
            ui.p.rect(cover_rect, t.rounding.medium, main.with_alpha(0.85));
            let (cx, cy) = cover_rect.center();
            ui.p.icon(icons::MUSIC_NOTE, cx, cy, cover * 0.45, 1.0, p.on_primary);
        }
    }
    let eq_w = 4.0 * 6.0;
    let text_x = cover_rect.right() + t.spacing.large;
    let text_w = head.right() - text_x - eq_w - t.spacing.medium;
    let (cy, line) = (head.y + head.h / 2.0, t.font.large * 1.35);
    ui.p.text(
        &title,
        Rect::new(text_x, cy - line, text_w, line),
        TextStyle::new(t.font.large).weight(650.0),
        p.on_surface,
    );
    ui.p.text(
        &artist,
        Rect::new(text_x, cy, text_w, line * 0.85),
        TextStyle::new(t.font.normal),
        p.on_surface_variant,
    );
    equalizer(ui, head.right(), cy - 10.0, 20.0, playing, main);
    // Times and bar.
    let y = head.bottom() + t.spacing.medium;
    let (position, duration) = position_of(track);
    let style = TextStyle::new(time_size(ui, r.w));
    let left = format_time(position);
    let right = if duration > 0.0 {
        format!("-{}", format_time(duration - position))
    } else {
        String::new()
    };
    let (lw, _) = ui.p.measure(&left, style);
    let (rw, _) = ui.p.measure("-00:00", style);
    ui.p.text(
        &left,
        Rect::new(r.x, y, lw, time_h),
        style,
        p.on_surface_variant,
    );
    ui.p.text(
        &right,
        Rect::new(r.right() - rw, y, rw, time_h),
        style,
        p.on_surface_variant,
    );
    let bar = Rect::new(
        r.x + lw + 10.0,
        y + time_h / 2.0 - 2.0,
        r.w - lw - rw - 20.0,
        4.0,
    );
    ui.p.rect(bar, 2.0, p.on_surface.with_alpha(0.16));
    let done = if duration > 0.0 {
        (position / duration).clamp(0.0, 1.0)
    } else {
        0.0
    };
    if done > 0.0 {
        ui.p.rect(
            Rect::new(bar.x, bar.y, (bar.w * done).max(4.0), 4.0),
            2.0,
            p.on_surface.with_alpha(0.85),
        );
    }
    // Controls.
    let row = Rect::new(r.x, r.bottom() - controls_h, r.w, controls_h);
    transport(ui, track, row, main, p.on_surface, p.surface);
}

/// Wave: the player's app and name on top, the title beside a large play
/// button, and a wavy progress line between previous and next.
fn music_wave(ui: &mut Ui, widget: &Widget, card: Rect, r: Rect) {
    let t = *ui.t;
    let p = *ui.pal;
    let (main, _, container) = accent(ui, widget);
    let track = ui.state.media.clone();
    let track = track.as_ref();
    let radius = t.rounding.extra_large;
    let _ = radius;
    ambient_wash(ui, widget, card, 0.85);
    let (title, artist) = title_and_artist(track);
    let playing = track.is_some_and(|t| t.playing);
    // Top: the app's icon and name.
    let badge = 26.0;
    let app = track.map(|t| t.app.clone()).unwrap_or_default();
    let app_id = format!("shell:AppsFolder\\{app}");
    let app_name = ui.state.icons.name(&app_id).unwrap_or_else(|| {
        app.trim_end_matches(".exe")
            .rsplit(['\\', '!', '.'])
            .next()
            .unwrap_or_default()
            .to_string()
    });
    let b = Rect::new(r.x, r.y, badge, badge);
    if track.is_some() {
        ui.click(b, Action::OpenPlayer);
    }
    ui.p.circle(
        b.x + badge / 2.0,
        b.y + badge / 2.0,
        badge / 2.0,
        p.surface_container_highest,
    );
    match (!app.is_empty())
        .then(|| ui.state.icons.get(&app_id))
        .flatten()
    {
        Some(icon) => {
            ui.p.image_fit(state::image_key(&app_id), &icon, b.inset(4.0))
        }
        None => ui.p.icon(
            icons::MUSIC_NOTE,
            b.x + badge / 2.0,
            b.y + badge / 2.0,
            16.0,
            1.0,
            main,
        ),
    }
    if !app_name.is_empty() {
        let style = TextStyle::new(t.font.smaller).weight(600.0);
        let (w, _) = ui.p.measure(&app_name, style);
        let chip = Rect::new(r.right() - w - 20.0, r.y + 1.0, w + 20.0, badge - 2.0);
        ui.p.rect(chip, chip.h / 2.0, p.on_surface.with_alpha(0.08));
        ui.p.rect(
            chip.inset(0.5),
            chip.h / 2.0,
            Color::rgba(0.0, 0.0, 0.0, 0.0),
        );
        ui.p.text(&app_name, chip, style.center(), p.on_surface);
    }
    // Middle: title and artist beside the big play button.
    let bottom_h = 30.0;
    let mid = Rect::new(
        r.x,
        b.bottom() + t.spacing.small,
        r.w,
        r.bottom() - bottom_h - b.bottom() - t.spacing.medium,
    );
    let button = mid.h.clamp(34.0, 56.0);
    let play = Rect::new(
        mid.right() - button,
        mid.y + (mid.h - button) / 2.0,
        button,
        button,
    );
    if track.is_some_and(|t| t.toggle) {
        ui.p.rect(play, button * 0.32, container);
        ui.button(
            play,
            button * 0.32,
            p.on_primary_container,
            Action::Media(Control::PlayPause),
        );
        let (cx, cy) = play.center();
        ui.p.icon(
            if playing {
                icons::PAUSE
            } else {
                icons::PLAY_ARROW
            },
            cx,
            cy,
            button * 0.5,
            1.0,
            p.on_primary_container,
        );
    }
    let text_w = play.x - mid.x - t.spacing.medium;
    let line = t.font.large * 1.4;
    let cy = mid.y + mid.h / 2.0;
    ui.p.text(
        &title.to_uppercase(),
        Rect::new(mid.x, cy - line, text_w, line),
        TextStyle::new(t.font.large).weight(750.0),
        p.on_surface,
    );
    ui.p.text(
        &artist.to_uppercase(),
        Rect::new(mid.x, cy, text_w, line * 0.8),
        TextStyle::new(t.font.smaller).weight(500.0),
        p.on_surface_variant,
    );
    // Bottom: previous, the wave, next, shuffle, repeat.
    let row = Rect::new(r.x, r.bottom() - bottom_h, r.w, bottom_h);
    let s = bottom_h * 0.8;
    let (_, rcy) = row.center();
    let mut x = row.x;
    let prev = Rect::new(x, rcy - s / 2.0, s, s);
    if track.is_some_and(|t| t.previous) {
        ui.icon_button(
            prev,
            icons::SKIP_PREVIOUS,
            s * 0.75,
            1.0,
            None,
            p.on_surface,
            Action::Media(Control::Previous),
        );
    }
    x += s + 6.0;
    let toggles = usize::from(track.and_then(|t| t.shuffle).is_some())
        + usize::from(track.and_then(|t| t.repeat).is_some());
    let right_w = s * (1 + toggles) as f32 + 6.0 * (1 + toggles) as f32;
    let wave = Rect::new(x, rcy - 6.0, row.right() - right_w - x - 6.0, 12.0);
    let (position, duration) = position_of(track);
    let done = if duration > 0.0 {
        (position / duration).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let split = wave.x + wave.w * done;
    // Played: a gentle wave that drifts while playing; to come: flat.
    let phase = if playing { position * 5.0 } else { 0.0 };
    let mut last = (wave.x, rcy);
    let mut px = wave.x;
    while px < split {
        let nx = (px + 3.0).min(split);
        let ny = rcy + (nx / 7.0 + phase).sin() * 3.0;
        ui.p.line(last, (nx, ny), 2.4, main);
        last = (nx, ny);
        px = nx;
    }
    ui.p.line(
        (split, rcy),
        (wave.right(), rcy),
        2.4,
        p.on_surface.with_alpha(0.25),
    );
    ui.p.circle(split, rcy, 5.0, main);
    let mut x = wave.right() + 6.0;
    let next = Rect::new(x, rcy - s / 2.0, s, s);
    if track.is_some_and(|t| t.next) {
        ui.icon_button(
            next,
            icons::SKIP_NEXT,
            s * 0.75,
            1.0,
            None,
            p.on_surface,
            Action::Media(Control::Next),
        );
    }
    x += s + 6.0;
    if let Some(on) = track.and_then(|t| t.shuffle) {
        toggle_button(
            ui,
            Rect::new(x, rcy - s / 2.0, s, s),
            on,
            main,
            Action::Media(Control::Shuffle),
            Control::Shuffle,
            Repeat::Off,
        );
        x += s + 6.0;
    }
    if let Some(mode) = track.and_then(|t| t.repeat) {
        toggle_button(
            ui,
            Rect::new(x, rcy - s / 2.0, s, s),
            mode != Repeat::Off,
            main,
            Action::Media(Control::Repeat),
            Control::Repeat,
            mode,
        );
    }
}
