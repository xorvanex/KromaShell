use std::{f32::consts::PI, time::Instant};

use kromashell_config::Widget;
use kromashell_core::geom::Rect;
use kromashell_theme::Color;

use crate::{render::paint::TextStyle, strings::text, ui::Ui};

use super::{
    common::{accent, anim_time, style_sized},
    music::ambient_wash,
};

// ---- lyrics --------------------------------------------------------------

/// A word of the line being sung, where it is and how far it is sung.
struct SungWord {
    text: String,
    rect: Rect,
    /// 0 before it starts, 1 once it is over, between while it is sung.
    progress: f32,
    /// Seconds since it started (negative before).
    since: f32,
}

/// The line being sung at the song's position: its index and the position
/// (lyrics offset included).
fn lyric_now(ui: &Ui) -> Option<(usize, std::time::Duration)> {
    let view = ui.state.lyrics.as_ref()?;
    let timeline = ui.state.media.as_ref()?.timeline?;
    let mut position = timeline.position_at(Instant::now());
    let offset = std::time::Duration::from_millis(u64::from(view.offset_ms.unsigned_abs()));
    position = if view.offset_ms >= 0 {
        position + offset
    } else {
        position.saturating_sub(offset)
    };
    let index = kromashell_core::lyrics::index_at(&view.lines, position).or(view.current)?;
    Some((index, position))
}

/// Lays a line's words out in rows inside `area`, at the largest size that
/// fits (down to a small one), the block resting on the area's bottom.
/// Returns the words and the size used.
fn lay_words(
    ui: &mut Ui,
    line: &kromashell_core::lyrics::Line,
    position: std::time::Duration,
    next_at: Option<std::time::Duration>,
    area: Rect,
    style: TextStyle,
    max_size: f32,
) -> (Vec<SungWord>, f32) {
    // The words and when each is sung (from the lyrics' timing).
    let mut words: Vec<(String, f32, f32)> = Vec::new();
    let mut start = 0;
    for (k, word) in line.words.iter().enumerate() {
        let text = line
            .text
            .get(start..word.end)
            .unwrap_or_default()
            .trim()
            .to_string();
        start = word.end;
        let begin = word.at.as_secs_f32();
        let end = line
            .words
            .get(k + 1)
            .map(|w| w.at.as_secs_f32())
            .or_else(|| next_at.map(|n| n.as_secs_f32()))
            .unwrap_or(begin + 0.8)
            .min(begin + 2.5)
            .max(begin + 0.05);
        if !text.is_empty() {
            words.push((text, begin, end));
        }
    }
    if words.is_empty() {
        words = line
            .text
            .split_whitespace()
            .map(|w| {
                (
                    w.to_string(),
                    line.at.as_secs_f32(),
                    line.at.as_secs_f32() + 0.3,
                )
            })
            .collect();
    }
    let now = position.as_secs_f32();
    // Largest size whose rows fit the height.
    let mut size = max_size;
    let rows = loop {
        let s = style_sized(style, size);
        let space = size * 0.3;
        let mut rows: Vec<Vec<(usize, f32)>> = vec![Vec::new()];
        let mut width = 0.0;
        for (i, (text, _, _)) in words.iter().enumerate() {
            let (w, _) = ui.p.measure(text, s);
            let extra = if rows.last().is_some_and(|r| !r.is_empty()) {
                space
            } else {
                0.0
            };
            if width + extra + w > area.w && rows.last().is_some_and(|r| !r.is_empty()) {
                rows.push(Vec::new());
                width = 0.0;
            } else {
                width += extra;
            }
            width += w;
            if let Some(row) = rows.last_mut() {
                row.push((i, w));
            }
        }
        let height = rows.len() as f32 * size * 1.28;
        if height <= area.h || size <= 11.0 {
            break rows;
        }
        size = (size * 0.9).max(11.0);
    };
    let line_h = size * 1.28;
    let space = size * 0.3;
    // Rows that do not fit even so: the latest ones stay (they are sung).
    let shown = ((area.h / line_h).floor() as usize).max(1);
    let skip = rows.len().saturating_sub(shown);
    let rows = &rows[skip..];
    let top = area.bottom() - rows.len() as f32 * line_h;
    let mut out = Vec::new();
    for (r, row) in rows.iter().enumerate() {
        let total: f32 =
            row.iter().map(|(_, w)| w).sum::<f32>() + space * row.len().saturating_sub(1) as f32;
        let mut x = area.x + (area.w - total) / 2.0;
        let y = top + r as f32 * line_h;
        for &(i, w) in row {
            let (text, begin, end) = &words[i];
            out.push(SungWord {
                text: text.clone(),
                rect: Rect::new(x, y, w, line_h),
                progress: ((now - begin) / (end - begin)).clamp(0.0, 1.0),
                since: now - begin,
            });
            x += w + space;
        }
    }
    (out, size)
}

/// The lyrics, alive: words fill, pop, bob or glow as they are sung,
/// following the song; each new line slides in. Long lines wrap and shrink
/// to fit, resting at the bottom.
pub(super) fn lyrics(ui: &mut Ui, widget: &Widget, card: Rect, r: Rect) {
    let t = *ui.t;
    let p = *ui.pal;
    let (main, _, _) = accent(ui, widget);
    if widget.style == "beautiful"
        && crate::modules::lyric_fx::widget(
            ui,
            card,
            r,
            t.rounding.extra_large,
            &widget.font,
            &widget.background,
            kromashell_config::parse_hex(&widget.color).map(Color::from_u32),
        )
    {
        return;
    }
    ambient_wash(ui, widget, card, 0.5);
    let track = ui.state.media.clone();
    let mut area = r;
    if widget.shows("title")
        && let Some(track) = &track
    {
        let head = t.font.smaller * 1.6;
        let label = if track.artist.is_empty() {
            track.title.clone()
        } else {
            format!("{} · {}", track.title, track.artist)
        };
        ui.p.text(
            &label,
            Rect::new(r.x, r.y, r.w, head),
            TextStyle::new(t.font.smaller).weight(500.0).center(),
            p.on_surface_variant,
        );
        area = Rect::new(r.x, r.y + head, r.w, r.h - head);
    }
    let Some((index, position)) = lyric_now(ui) else {
        let note = if track.is_none() {
            text().nothing_playing
        } else {
            crate::strings::word("nothing_lyrics")
        };
        ui.p.text(
            note,
            area,
            TextStyle::new(t.font.normal).center(),
            p.on_surface_variant,
        );
        return;
    };
    let Some(view) = ui.state.lyrics.clone() else {
        return;
    };
    let line = &view.lines[index];
    let next = view.lines.get(index + 1);
    let effect = widget.style.as_str();
    let time = anim_time(ui.now);
    // The next line, small and faint, when there is room for it.
    let mut words_area = area;
    if effect == "lines"
        && area.h > 90.0
        && let Some(next) = next.filter(|n| !n.text.is_empty())
    {
        let h = (area.h * 0.28).min(t.font.normal * 2.6);
        words_area = Rect::new(area.x, area.y, area.w, area.h - h);
        ui.p.text(
            &next.text,
            Rect::new(area.x, area.bottom() - h, area.w, h),
            TextStyle::new(t.font.normal)
                .center()
                .wrap()
                .face(&widget.font),
            p.on_surface_variant.with_alpha(0.6),
        );
    }
    let weight = if effect == "neon" { 800.0 } else { 700.0 };
    let style = TextStyle::new(20.0).weight(weight).face(&widget.font);
    let max_size = (words_area.h * 0.42).clamp(14.0, 46.0);
    let (words, size) = lay_words(
        ui,
        line,
        position,
        next.map(|n| n.at),
        words_area,
        style,
        max_size,
    );
    let style = style_sized(style, size);
    // Each new line slides up and fades in.
    let entered = (position.saturating_sub(line.at).as_secs_f32() / 0.32).clamp(0.0, 1.0);
    let ease = 1.0 - (1.0 - entered).powi(3);
    let lift = (1.0 - ease) * size * 0.8;
    let typed_chars = if effect == "typewriter" {
        // Characters typed so far: every sung word, and part of the one
        // being sung.
        words
            .iter()
            .map(|w| (w.text.chars().count() as f32 * w.progress).round() as usize)
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    ui.p.faded(ease, |painter| {
        for (i, word) in words.iter().enumerate() {
            let rect = Rect::new(word.rect.x, word.rect.y + lift, word.rect.w, word.rect.h);
            let (cx, cy) = rect.center();
            let active = word.progress > 0.0 && word.progress < 1.0;
            let sung = word.progress >= 1.0;
            match effect {
                "pop" => {
                    if word.since < 0.0 {
                        painter.text(&word.text, rect, style, p.on_surface.with_alpha(0.12));
                        continue;
                    }
                    // A springy pop as the word arrives.
                    let s = word.since;
                    let scale = 1.0 + 0.45 * (-7.0 * s).exp() * (16.0 * s).cos();
                    let colour = if active { main } else { p.on_surface };
                    painter.scaled(scale.max(0.3), cx, cy, |painter| {
                        if active {
                            painter.glow(rect.inset(4.0), 8.0, main.with_alpha(0.35), 10.0);
                        }
                        painter.text(&word.text, rect, style, colour);
                    });
                }
                "wave" => {
                    let bob = (time * 3.2 + i as f32 * 0.7).sin() * size * 0.07;
                    let jump = if active {
                        -(word.progress * PI).sin() * size * 0.28
                    } else {
                        0.0
                    };
                    let moved = Rect::new(rect.x, rect.y + bob + jump, rect.w, rect.h);
                    let colour = if active {
                        main
                    } else if sung {
                        p.on_surface
                    } else {
                        p.on_surface.with_alpha(0.45)
                    };
                    painter.text(&word.text, moved, style, colour);
                }
                "neon" => {
                    let flicker = 0.86 + 0.14 * (time * 23.0 + i as f32 * 1.7).sin().abs();
                    let strength = if active {
                        1.0
                    } else if sung {
                        0.7
                    } else {
                        0.25
                    };
                    painter.glow(
                        rect.inset(6.0),
                        10.0,
                        main.with_alpha(0.5 * strength * flicker),
                        14.0,
                    );
                    let colour = if active {
                        Color::rgba(1.0, 1.0, 1.0, flicker)
                    } else {
                        main.with_alpha((0.35 + 0.65 * strength) * flicker)
                    };
                    painter.text(&word.text, rect, style, colour);
                }
                "typewriter" => {
                    let shown = typed_chars.get(i).copied().unwrap_or(0);
                    if shown == 0 {
                        continue;
                    }
                    let partial: String = word.text.chars().take(shown).collect();
                    painter.text(
                        &partial,
                        rect,
                        style,
                        if active { main } else { p.on_surface },
                    );
                    if active && (time * 2.0).fract() < 0.6 {
                        let (w, _) = painter.measure(&partial, style);
                        let x = rect.x + w + 2.0;
                        painter.rect(Rect::new(x, cy - size * 0.45, 2.0, size * 0.9), 1.0, main);
                    }
                }
                // Karaoke (and the classic two lines): colour fills each
                // word as it is sung; the word being sung grows and glows.
                _ => {
                    let bump = if active {
                        (word.progress * PI).sin() * 0.08
                    } else {
                        0.0
                    };
                    painter.scaled(1.0 + bump, cx, cy, |painter| {
                        if active {
                            painter.glow(rect.inset(5.0), 8.0, main.with_alpha(0.3), 10.0);
                        }
                        let base = if sung {
                            main
                        } else {
                            p.on_surface.with_alpha(0.5)
                        };
                        painter.text(&word.text, rect, style, base);
                        if active {
                            painter.clip(Rect::new(rect.x, rect.y, rect.w * word.progress, rect.h));
                            painter.text(&word.text, rect, style, main);
                            painter.unclip();
                        }
                    });
                }
            }
        }
    });
}
