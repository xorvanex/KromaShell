use std::f32::consts::{PI, TAU};

use kromashell_config::Widget;
use kromashell_core::geom::Rect;
use kromashell_theme::Color;

use crate::{
    actions::Action,
    icons,
    media::{Control, Repeat},
    render::paint::TextStyle,
    ui::Ui,
};

use super::{
    common::{accent, format_time, time_size},
    music::{
        ambient_wash, art_key, cover_art, position_of, progress_line, spectrum_bars,
        title_and_artist, transport, trio,
    },
};

/// while the song plays; the names, a thin bar and the controls beside.
pub(super) fn music_vinyl(ui: &mut Ui, widget: &Widget, card: Rect, r: Rect) {
    let t = *ui.t;
    let p = *ui.pal;
    let (main, _, _) = accent(ui, widget);
    let track = ui.state.media.clone();
    let track = track.as_ref();
    ambient_wash(ui, widget, card, 0.55);
    let side = r.h.min(r.w * 0.42);
    let cover = Rect::new(r.x, r.y + (r.h - side) / 2.0, side, side);
    // The record: grooves, a sheen, and the cover as its label, turned
    // with the song (a few degrees a second).
    let radius = side * 0.48;
    let (dcx, dcy) = (cover.x + side * 0.62, cover.y + side / 2.0);
    let (position, _) = position_of(track);
    let turn = position * 40.0;
    ui.p.circle(dcx, dcy, radius, Color::rgba(0.06, 0.06, 0.07, 1.0));
    for k in 1..7 {
        let g = radius * (0.42 + k as f32 * 0.085);
        ui.p.arc(dcx, dcy, g, 0.0, TAU, 0.8, Color::rgba(1.0, 1.0, 1.0, 0.05));
    }
    ui.p.rotated(turn, dcx, dcy, |painter| {
        painter.arc(
            dcx,
            dcy,
            radius * 0.8,
            -0.5,
            0.9,
            radius * 0.12,
            Color::rgba(1.0, 1.0, 1.0, 0.07),
        );
        painter.arc(
            dcx,
            dcy,
            radius * 0.8,
            PI - 0.5,
            0.9,
            radius * 0.12,
            Color::rgba(1.0, 1.0, 1.0, 0.07),
        );
    });
    let label = Rect::new(
        dcx - radius * 0.36,
        dcy - radius * 0.36,
        radius * 0.72,
        radius * 0.72,
    );
    ui.p.rotated(turn, dcx, dcy, |painter| {
        if let Some(art) = track.and_then(|t| t.artwork.clone()) {
            painter.image(art_key(track), &art, label, label.w / 2.0);
        } else {
            painter.circle(dcx, dcy, label.w / 2.0, main);
        }
    });
    ui.p.circle(dcx, dcy, radius * 0.05, p.surface);
    // The sleeve in front.
    ui.p.glow(
        cover,
        t.rounding.medium,
        Color::rgba(0.0, 0.0, 0.0, 0.5),
        10.0,
    );
    cover_art(ui, track, cover, t.rounding.medium, main);
    // Names, bar and controls.
    let x = dcx + radius + t.spacing.large;
    let w = r.right() - x;
    let (title, artist) = title_and_artist(track);
    let controls_h = if widget.shows("controls") {
        (r.h * 0.3).clamp(28.0, 42.0)
    } else {
        0.0
    };
    let line = t.font.large * 1.35;
    let mut y = r.y + (r.h * 0.08).min(8.0);
    if widget.shows("title") {
        ui.p.text(
            &title,
            Rect::new(x, y, w, line),
            TextStyle::new(t.font.large).weight(700.0),
            p.on_surface,
        );
        y += line;
    }
    if widget.shows("artist") {
        ui.p.text(
            &artist,
            Rect::new(x, y, w, line * 0.8),
            TextStyle::new(t.font.normal).weight(500.0),
            main,
        );
        y += line * 0.8;
    }
    y += t.spacing.small;
    let room = r.bottom() - controls_h - y;
    if room > 4.0 {
        progress_line(ui, widget, track, Rect::new(x, y, w, room), main);
    }
    if controls_h > 0.0 {
        let row = Rect::new(x, r.bottom() - controls_h, w, controls_h);
        transport(ui, track, row, main, main, p.on_primary);
    }
}

/// Poster: the cover large on top fading into the card, then the names,
/// the times and the controls; side by side when the widget is wide.
pub(super) fn music_poster(ui: &mut Ui, widget: &Widget, card: Rect, r: Rect) {
    let t = *ui.t;
    let p = *ui.pal;
    let (main, _, _) = accent(ui, widget);
    let track = ui.state.media.clone();
    let track = track.as_ref();
    let (title, artist) = title_and_artist(track);
    let controls_h = if widget.shows("controls") {
        (r.w * 0.13).clamp(30.0, 46.0)
    } else {
        0.0
    };
    let wide = r.w > r.h * 1.25;
    let (art_rect, text_rect) = if wide {
        let side = card.h;
        (
            Rect::new(card.x, card.y, side, side),
            Rect::new(
                card.x + side + t.spacing.large,
                r.y,
                r.right() - card.x - side - t.spacing.large,
                r.h,
            ),
        )
    } else {
        let h = (card.h * 0.55).min(card.w);
        (
            Rect::new(card.x, card.y, card.w, h),
            Rect::new(
                r.x,
                card.y + h + t.spacing.small,
                r.w,
                r.bottom() - card.y - h - t.spacing.small,
            ),
        )
    };
    let radius = t.rounding.extra_large;
    // The cover fills its part of the card and melts into it.
    // The cover fills its part of the card; its corners round only where
    // the card's do (the clip cuts the rest square).
    ui.p.clip(art_rect);
    let full = if wide {
        Rect::new(
            art_rect.x - 1.0,
            art_rect.y - 1.0,
            art_rect.w + radius,
            art_rect.h + 2.0,
        )
    } else {
        Rect::new(
            art_rect.x - 1.0,
            art_rect.y - 1.0,
            art_rect.w + 2.0,
            art_rect.h + radius,
        )
    };
    cover_art(ui, track, full, radius, main);
    ui.p.unclip();
    // A soft shade deepens the cover's foot, so it settles into the card.
    if !wide {
        let foot = Rect::new(
            art_rect.x,
            art_rect.bottom() - art_rect.h * 0.35,
            art_rect.w,
            art_rect.h * 0.35,
        );
        ui.p.rect_vgradient(
            foot,
            0.0,
            Color::rgba(0.0, 0.0, 0.0, 0.0),
            Color::rgba(0.0, 0.0, 0.0, 0.28),
        );
    }
    let mut y = text_rect.y;
    let line = t.font.large * 1.4;
    if widget.shows("title") {
        ui.p.text(
            &title,
            Rect::new(text_rect.x, y, text_rect.w, line),
            TextStyle::new(t.font.large * 1.1).weight(750.0),
            p.on_surface,
        );
        y += line;
    }
    if widget.shows("artist") {
        ui.p.text(
            &artist,
            Rect::new(text_rect.x, y, text_rect.w, line * 0.8),
            TextStyle::new(t.font.normal).weight(500.0),
            main,
        );
        y += line * 0.8;
    }
    y += t.spacing.small;
    let room = text_rect.bottom() - controls_h - y;
    if room > 4.0 {
        progress_line(
            ui,
            widget,
            track,
            Rect::new(text_rect.x, y, text_rect.w, room),
            main,
        );
    }
    if controls_h > 0.0 {
        let row = Rect::new(
            text_rect.x,
            text_rect.bottom() - controls_h,
            text_rect.w,
            controls_h,
        );
        transport(ui, track, row, main, main, p.on_primary);
    }
}

/// Pill: small and round: the cover turning in a circle, the names, and
/// play with the song's progress as a ring around it.
pub(super) fn music_pill(ui: &mut Ui, widget: &Widget, r: Rect) {
    let t = *ui.t;
    let p = *ui.pal;
    let (main, on_main, _) = accent(ui, widget);
    let track = ui.state.media.clone();
    let track = track.as_ref();
    let (title, artist) = title_and_artist(track);
    let playing = track.is_some_and(|t| t.playing);
    let side = r.h.min(64.0);
    let (ccx, ccy) = (r.x + side / 2.0, r.y + r.h / 2.0);
    let (position, duration) = position_of(track);
    // The cover, round, turning slowly.
    if track.is_some() {
        ui.click(
            Rect::new(ccx - side / 2.0, ccy - side / 2.0, side, side),
            Action::OpenPlayer,
        );
    }
    ui.p.rotated(position * 40.0, ccx, ccy, |painter| {
        let rect = Rect::new(ccx - side / 2.0, ccy - side / 2.0, side, side);
        match track.and_then(|t| t.artwork.clone()) {
            Some(art) => painter.image(art_key(track), &art, rect, side / 2.0),
            None => painter.circle(ccx, ccy, side / 2.0, main),
        }
    });
    ui.p.circle(ccx, ccy, side * 0.08, p.surface);
    // Play, with a ring of the song's progress.
    let play = side * 0.78;
    let pcx = r.right() - play / 2.0;
    let ring = play / 2.0 + 4.0;
    ui.p.arc(pcx, ccy, ring, 0.0, TAU, 3.0, p.on_surface.with_alpha(0.14));
    if duration > 0.0 && widget.shows("progress") {
        ui.p.arc(
            pcx,
            ccy,
            ring,
            0.0,
            TAU * (position / duration).clamp(0.0, 1.0),
            3.0,
            main,
        );
    }
    let play_rect = Rect::new(pcx - play / 2.0, ccy - play / 2.0, play, play);
    if track.is_some_and(|t| t.toggle) {
        ui.icon_button(
            play_rect,
            if playing {
                icons::PAUSE
            } else {
                icons::PLAY_ARROW
            },
            play * 0.5,
            1.0,
            Some(main),
            on_main,
            Action::Media(Control::PlayPause),
        );
    }
    // Next, when there is room.
    let mut right = pcx - ring - 6.0;
    let small = play * 0.6;
    if widget.shows("controls") && r.w > 300.0 && track.is_some_and(|t| t.next) {
        let b = Rect::new(right - small, ccy - small / 2.0, small, small);
        ui.icon_button(
            b,
            icons::SKIP_NEXT,
            small * 0.75,
            1.0,
            None,
            p.on_surface,
            Action::Media(Control::Next),
        );
        right = b.x - 4.0;
    }
    let x = r.x + side + t.spacing.large;
    let w = (right - x).max(0.0);
    let line = t.font.normal * 1.5;
    ui.p.text(
        &title,
        Rect::new(x, ccy - line, w, line),
        TextStyle::new(t.font.normal * 1.08).weight(700.0),
        p.on_surface,
    );
    ui.p.text(
        &artist,
        Rect::new(x, ccy, w, line * 0.9),
        TextStyle::new(t.font.smaller).weight(500.0),
        main,
    );
}

/// Previous, play and next, centred in `row`: play filled in `main`, the

/// Spectrum: the cover beside the names, the song as a row of bars and
/// the controls under them.
pub(super) fn music_spectrum(ui: &mut Ui, widget: &Widget, card: Rect, r: Rect) {
    let t = *ui.t;
    let p = *ui.pal;
    let (main, on_main, _) = accent(ui, widget);
    let track = ui.state.media.clone();
    let track = track.as_ref();
    ambient_wash(ui, widget, card, 0.6);
    let (title, artist) = title_and_artist(track);
    let playing = track.is_some_and(|t| t.playing);
    let side = if widget.shows("cover") {
        r.h.min(r.w * 0.38)
    } else {
        0.0
    };
    if side > 0.0 {
        let cover = Rect::new(r.x, r.y + (r.h - side) / 2.0, side, side);
        ui.p.glow(
            cover,
            t.rounding.large,
            Color::rgba(0.0, 0.0, 0.0, 0.35),
            8.0,
        );
        cover_art(ui, track, cover, t.rounding.large, main);
    }
    let x = r.x + side + if side > 0.0 { t.spacing.large } else { 0.0 };
    let w = r.right() - x;
    let mut y = r.y;
    let line = t.font.large * 1.45;
    if widget.shows("title") {
        ui.p.text(
            &title,
            Rect::new(x, y, w, line),
            TextStyle::new(t.font.large * 1.15)
                .weight(750.0)
                .face(&widget.font),
            p.on_surface,
        );
        y += line;
    }
    if widget.shows("artist") {
        ui.p.text(
            &artist,
            Rect::new(x, y, w, line * 0.75),
            TextStyle::new(t.font.normal).weight(500.0),
            p.on_surface_variant,
        );
        y += line * 0.75;
    }
    let controls_h = if widget.shows("controls") {
        (r.h * 0.24).clamp(26.0, 38.0)
    } else {
        0.0
    };
    let top = y + t.spacing.small;
    let bars = Rect::new(
        x,
        top,
        w,
        (r.bottom() - controls_h - t.spacing.small - top).max(0.0),
    );
    if widget.shows("progress") && bars.h > 8.0 {
        spectrum_bars(ui, track, bars, main, playing);
    }
    if controls_h > 0.0 {
        let row = Rect::new(x, r.bottom() - controls_h, w, controls_h);
        trio(ui, track, row, main, on_main, p.on_surface);
    }
}

/// Record: the whole disc, its grooves catching the light and the cover as
/// its label, turning while the song plays; the names, the bar with its
/// times and the controls beside it.
pub(super) fn music_record(ui: &mut Ui, widget: &Widget, card: Rect, r: Rect) {
    let t = *ui.t;
    let p = *ui.pal;
    let (main, on_main, _) = accent(ui, widget);
    let track = ui.state.media.clone();
    let track = track.as_ref();
    ambient_wash(ui, widget, card, 0.5);
    let d = r.h.min(r.w * 0.42);
    let radius = d / 2.0;
    let (dcx, dcy) = (r.x + radius, r.y + r.h / 2.0);
    let (position, _) = position_of(track);
    let turn = position * 40.0;
    let white = |a: f32| Color::rgba(1.0, 1.0, 1.0, a);
    ui.p.glow(
        Rect::new(dcx - radius, dcy - radius, d, d),
        radius,
        Color::rgba(0.0, 0.0, 0.0, 0.5),
        10.0,
    );
    if track.is_some() {
        ui.click(
            Rect::new(dcx - radius, dcy - radius, d, d),
            Action::OpenPlayer,
        );
    }
    ui.p.circle(dcx, dcy, radius, Color::rgba(0.05, 0.05, 0.06, 1.0));
    for k in 0..14 {
        let g = radius * (0.5 + k as f32 * 0.034);
        let a = if k % 3 == 0 { 0.08 } else { 0.045 };
        ui.p.arc(dcx, dcy, g, 0.0, TAU, 0.7, white(a));
    }
    ui.p.arc(dcx, dcy, radius - 0.5, 0.0, TAU, 1.0, white(0.1));
    // Light caught on the grooves, turning with the disc.
    ui.p.rotated(turn, dcx, dcy, |painter| {
        for start in [-0.5, PI - 0.5] {
            painter.arc(
                dcx,
                dcy,
                radius * 0.75,
                start,
                0.8,
                radius * 0.4,
                white(0.05),
            );
        }
    });
    let label_r = radius * 0.46;
    let label = Rect::new(dcx - label_r, dcy - label_r, label_r * 2.0, label_r * 2.0);
    ui.p.rotated(turn, dcx, dcy, |painter| {
        if let Some(art) = track.and_then(|t| t.artwork.clone()) {
            painter.image(art_key(track), &art, label, label_r);
        } else {
            painter.circle(dcx, dcy, label_r, main);
        }
    });
    ui.p.circle(dcx, dcy, radius * 0.04, Color::rgba(0.05, 0.05, 0.06, 1.0));
    // Names, bar and controls.
    let x = dcx + radius + t.spacing.large * 1.3;
    let w = r.right() - x;
    let (title, artist) = title_and_artist(track);
    let controls_h = if widget.shows("controls") {
        (r.h * 0.24).clamp(26.0, 38.0)
    } else {
        0.0
    };
    let line = t.font.large * 1.45;
    let mut y = r.y + (r.h * 0.06).min(8.0);
    if widget.shows("title") {
        ui.p.text(
            &title,
            Rect::new(x, y, w, line),
            TextStyle::new(t.font.large * 1.15)
                .weight(750.0)
                .face(&widget.font),
            p.on_surface,
        );
        y += line;
    }
    if widget.shows("artist") {
        ui.p.text(
            &artist,
            Rect::new(x, y, w, line * 0.75),
            TextStyle::new(t.font.normal).weight(500.0),
            p.on_surface_variant,
        );
        y += line * 0.75;
    }
    y += t.spacing.medium;
    let room = r.bottom() - controls_h - y;
    if room > 4.0 {
        progress_line(ui, widget, track, Rect::new(x, y, w, room), main);
    }
    if controls_h > 0.0 {
        let row = Rect::new(x, r.bottom() - controls_h, w, controls_h);
        trio(ui, track, row, main, on_main, p.on_surface);
    }
}

/// Front: the cover fills the whole card, a shade rises from its foot, and
/// the title in large capitals, the artist and the controls sit on it.
pub(super) fn music_front(ui: &mut Ui, widget: &Widget, card: Rect, r: Rect) {
    let radius = ui.t.rounding.extra_large;
    music_front_at(ui, widget, card, r, radius);
}

/// The front style at a card of corner `radius` (the dashboard's are
/// rounder than widgets').
pub(crate) fn music_front_at(ui: &mut Ui, widget: &Widget, card: Rect, r: Rect, radius: f32) {
    let t = *ui.t;
    let (main, on_main, _) = accent(ui, widget);
    let track = ui.state.media.clone();
    let track = track.as_ref();
    let (title, artist) = title_and_artist(track);
    let white = |a: f32| Color::rgba(1.0, 1.0, 1.0, a);
    let black = |a: f32| Color::rgba(0.0, 0.0, 0.0, a);
    cover_art(ui, track, card, radius, main);
    ui.p.rect_vgradient(
        Rect::new(card.x, card.y + card.h * 0.3, card.w, card.h * 0.7),
        radius,
        black(0.0),
        black(0.66),
    );
    let controls_h = if widget.shows("controls") {
        (r.w * 0.14).clamp(30.0, 42.0)
    } else {
        0.0
    };
    let mut bottom = r.bottom()
        - controls_h
        - if controls_h > 0.0 {
            t.spacing.large
        } else {
            0.0
        };
    // A thin line of the song's progress over the controls.
    let (position, duration) = position_of(track);
    if widget.shows("progress") && duration > 0.0 {
        let done = (position / duration).clamp(0.0, 1.0);
        let bar = Rect::new(r.x, bottom - 3.0, r.w, 3.0);
        ui.p.rect(bar, 1.5, white(0.25));
        ui.p.rect(
            Rect::new(bar.x, bar.y, (bar.w * done).max(3.0), 3.0),
            1.5,
            white(0.95),
        );
        bottom -= 3.0 + t.spacing.medium;
    }
    if widget.shows("artist") {
        let h = t.font.normal * 1.5;
        let at = Rect::new(r.x, bottom - h, r.w, h);
        ui.p.text(
            &artist,
            at,
            TextStyle::new(t.font.normal * 1.05).weight(500.0),
            white(0.86),
        );
        bottom -= h + t.spacing.small;
    }
    if widget.shows("title") {
        let size = (r.w * 0.13).clamp(t.font.large * 1.2, t.font.large * 2.0);
        let style = TextStyle::new(size).weight(800.0).face(&widget.font).wrap();
        let upper = title.to_uppercase();
        let (tw, _) = ui.p.measure(&upper, style);
        let lines = (tw / r.w).ceil().clamp(1.0, 2.0);
        let h = lines * size * 1.4;
        let at = Rect::new(r.x, bottom - h, r.w, h);
        let shade = Rect::new(at.x + 1.0, at.y + 2.0, at.w, at.h);
        ui.p.text(&upper, shade, style, black(0.35));
        ui.p.text(&upper, at, style, white(1.0));
    }
    if controls_h > 0.0 {
        let row = Rect::new(r.x, r.bottom() - controls_h, r.w, controls_h);
        trio(ui, track, row, main, on_main, white(0.95));
    }
}

/// Drip: a card of dark liquid glass with the cover inside it, the names,
/// the progress and the controls at its foot; its drips fall to the bottom
/// of the screen (see `drip`).
pub(super) fn music_drip(ui: &mut Ui, widget: &Widget, card: Rect) {
    let t = *ui.t;
    let (main, _, _) = accent(ui, widget);
    let main = if widget.color == "primary" {
        ui.state.cover_color.unwrap_or(main)
    } else {
        main
    };
    let track = ui.state.media.clone();
    let track = track.as_ref();
    let cover = widget.shows("cover").then(|| art_key(track));
    let body = crate::modules::drip::body(ui, widget, card, main, cover);
    let white = |a: f32| Color::rgba(1.0, 1.0, 1.0, a);
    // Light of the glass' colour, for what is lit on it.
    let glow = Color::rgba(
        0.35 + main.r * 0.65,
        0.35 + main.g * 0.65,
        0.35 + main.b * 0.65,
        1.0,
    );
    let (title, artist) = title_and_artist(track);
    let pad = body.w * 0.085;
    let r = Rect::new(body.x + pad, body.y, body.w - pad * 2.0, body.h - pad);
    // From the foot up, each part as big as the card is wide.
    let mut bottom = r.bottom();
    if widget.shows("controls") {
        let h = (r.w * 0.2).clamp(34.0, 76.0);
        drip_controls(ui, track, Rect::new(r.x, bottom - h, r.w, h), glow);
        bottom -= h + r.w * 0.05;
    }
    let (position, duration) = position_of(track);
    if widget.shows("time") && duration > 0.0 {
        let size = time_size(ui, r.w);
        let style = TextStyle::new(size).weight(500.0);
        let h = size * 1.4;
        let at = Rect::new(r.x, bottom - h, r.w, h);
        ui.p.text(&format_time(position), at, style, white(0.82));
        let total = format_time(duration);
        let (tw, _) = ui.p.measure(&total, style);
        ui.p.text(
            &total,
            Rect::new(r.right() - tw - 1.0, at.y, tw + 2.0, h),
            style,
            white(0.82),
        );
        bottom -= h + t.spacing.small;
    }
    if widget.shows("progress") && duration > 0.0 {
        let thick = (r.w * 0.016).clamp(3.0, 7.0);
        let done = (position / duration).clamp(0.0, 1.0);
        let knob = thick * 1.25;
        let bar = Rect::new(r.x, bottom - knob - thick / 2.0, r.w, thick);
        ui.p.rect(bar, thick / 2.0, white(0.18));
        let lit = Rect::new(bar.x, bar.y, (bar.w * done).max(thick), thick);
        ui.p.glow(lit, thick / 2.0, glow.with_alpha(0.55), thick * 1.6);
        ui.p.rect(lit, thick / 2.0, white(0.97));
        let (kx, ky) = (
            (bar.x + bar.w * done).clamp(bar.x + knob, bar.right() - knob),
            bar.y + thick / 2.0,
        );
        let dot = Rect::new(kx - knob, ky - knob, knob * 2.0, knob * 2.0);
        ui.p.glow(dot, knob, glow.with_alpha(0.95), knob * 2.4);
        ui.p.circle(kx, ky, knob, white(1.0));
        bottom -= knob * 2.0 + r.w * 0.04;
    }
    if widget.shows("artist") {
        let size = (r.w * 0.066).clamp(t.font.smaller, t.font.large * 1.4);
        let h = size * 1.4;
        ui.p.text(
            &artist,
            Rect::new(r.x, bottom - h, r.w, h),
            TextStyle::new(size).weight(450.0),
            white(0.76),
        );
        bottom -= h;
    }
    if widget.shows("title") {
        // Large, and smaller for a long name before it is cut.
        let most = (r.w * 0.105).clamp(t.font.normal, t.font.large * 2.4);
        let style = |size: f32| TextStyle::new(size).weight(800.0).face(&widget.font);
        let (tw, _) = ui.p.measure(&title, style(most));
        let size = (most * (r.w / tw.max(1.0)).min(1.0)).max(most * 0.68);
        let h = most * 1.35;
        let at = Rect::new(r.x, bottom - h, r.w, h);
        let shade = Rect::new(at.x, at.y + 1.5, at.w, at.h);
        ui.p.text(&title, shade, style(size), Color::rgba(0.0, 0.0, 0.0, 0.5));
        ui.p.text(&title, at, style(size), white(1.0));
    }
}

/// The drip card's controls: shuffle and repeat at the ends, as the song's
/// player has them, and a ring of light around play.
fn drip_controls(ui: &mut Ui, track: Option<&crate::media::Track>, row: Rect, glow: Color) {
    let (cx, cy) = row.center();
    let white = |a: f32| Color::rgba(1.0, 1.0, 1.0, a);
    let half = row.h / 2.0;
    let ring = Rect::new(cx - half, cy - half, row.h, row.h);
    let can = track.is_some_and(|t| t.toggle);
    ui.p.glow(
        ring,
        half,
        glow.with_alpha(if can { 0.6 } else { 0.2 }),
        row.h * 0.28,
    );
    ui.p.rect_vgradient(
        ring,
        half,
        Color::rgba(glow.r * 0.06, glow.g * 0.06, glow.b * 0.06, 0.95),
        Color::rgba(glow.r * 0.28, glow.g * 0.28, glow.b * 0.28, 0.95),
    );
    ui.p.outline(
        ring,
        half,
        (row.h * 0.028).max(1.2),
        glow.with_alpha(if can { 0.95 } else { 0.4 }),
    );
    let glyph = if track.is_some_and(|t| t.playing) {
        icons::PAUSE
    } else {
        icons::PLAY_ARROW
    };
    if can {
        ui.icon_button(
            ring,
            glyph,
            row.h * 0.56,
            1.0,
            None,
            white(1.0),
            Action::Media(Control::PlayPause),
        );
    } else {
        ui.p.icon(glyph, cx, cy, row.h * 0.56, 1.0, white(0.4));
    }
    let shuffle = track.and_then(|t| t.shuffle);
    let repeat = track.and_then(|t| t.repeat);
    let side = row.h * 0.62;
    let end = row.w / 2.0 - side * 0.32;
    let near = (row.w * 0.262).max(half + side * 0.45);
    let lit = |on: bool| if on { glow } else { glow.with_alpha(0.55) };
    for (dx, glyph, size, control, ink) in [
        (
            -near,
            icons::SKIP_PREVIOUS,
            0.95,
            track
                .is_some_and(|t| t.previous)
                .then_some(Control::Previous),
            white(0.95),
        ),
        (
            near,
            icons::SKIP_NEXT,
            0.95,
            track.is_some_and(|t| t.next).then_some(Control::Next),
            white(0.95),
        ),
        (
            -end,
            icons::SHUFFLE,
            0.62,
            shuffle.map(|_| Control::Shuffle),
            lit(shuffle == Some(true)),
        ),
        (
            end,
            if repeat == Some(crate::media::Repeat::One) {
                icons::REPEAT_ONE
            } else {
                icons::REPEAT
            },
            0.62,
            repeat.map(|_| Control::Repeat),
            lit(repeat.is_some_and(|r| r != crate::media::Repeat::Off)),
        ),
    ] {
        let at = Rect::new(cx + dx - side / 2.0, cy - side / 2.0, side, side);
        match control {
            Some(control) => {
                ui.icon_button(
                    at,
                    glyph,
                    side * size,
                    1.0,
                    None,
                    ink,
                    Action::Media(control),
                );
            }
            None => {
                ui.p.icon(glyph, cx + dx, cy, side * size, 1.0, white(0.25));
            }
        }
    }
}
