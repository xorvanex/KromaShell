use std::f32::consts::{PI, TAU};

use kromashell_config::Widget;
use kromashell_core::{calendar, geom::Rect};
use kromashell_shell::sysinfo::format_bytes;
use kromashell_theme::Color;

use crate::{
    icons,
    render::paint::TextStyle,
    state::{self, format_date},
    strings::text,
    ui::Ui,
};

use super::common::{accent, anim_time, capitalize};

// ---- Claude ----------------------------------------------------------------

/// Claude Code's tokens: today in large, the last five hours and the week,
/// and a bar for each of the last seven days.
pub(super) fn claude(ui: &mut Ui, widget: &Widget, r: Rect) {
    use kromashell_shell::claude_usage::short;
    let t = *ui.t;
    let p = *ui.pal;
    let (main, _, _) = accent(ui, widget);
    // Header: the name and the model last used.
    let head = t.font.normal * 1.6;
    ui.p.icon(
        icons::TERMINAL,
        r.x + 9.0,
        r.y + head / 2.0,
        18.0,
        1.0,
        main,
    );
    ui.p.text(
        "Claude Code",
        Rect::new(r.x + 24.0, r.y, r.w * 0.6, head),
        TextStyle::new(t.font.normal).weight(650.0),
        p.on_surface,
    );
    let Some(usage) = ui.state.claude.clone() else {
        ui.p.text(
            crate::strings::word("reading"),
            Rect::new(r.x, r.y + head, r.w, r.h - head),
            TextStyle::new(t.font.normal).center(),
            p.on_surface_variant,
        );
        return;
    };
    if !usage.found {
        ui.p.text(
            crate::strings::word("no_claude"),
            Rect::new(r.x, r.y + head, r.w, r.h - head),
            TextStyle::new(t.font.normal).center().wrap(),
            p.on_surface_variant,
        );
        return;
    }
    let model = usage.model.trim_start_matches("claude-").to_string();
    if !model.is_empty() {
        let style = TextStyle::new(t.font.smaller).weight(600.0);
        let (w, _) = ui.p.measure(&model, style);
        let chip = Rect::new(r.right() - w - 16.0, r.y + 2.0, w + 16.0, head - 4.0);
        ui.p.rect(chip, chip.h / 2.0, main.with_alpha(0.18));
        ui.p.text(&model, chip, style.center(), main);
    }
    let body = Rect::new(
        r.x,
        r.y + head + t.spacing.small,
        r.w,
        r.h - head - t.spacing.small,
    );
    let chart_style = widget.style == "chart";
    let chart_w = if chart_style {
        body.w
    } else {
        (body.w * 0.42).min(150.0)
    };
    // Today, large.
    let numbers = Rect::new(
        body.x,
        body.y,
        if chart_style {
            body.w
        } else {
            body.w - chart_w - t.spacing.medium
        },
        if chart_style { body.h * 0.42 } else { body.h },
    );
    let big = (numbers.h * 0.42).clamp(18.0, 44.0);
    ui.p.text_gradient(
        &short(usage.today.all()),
        Rect::new(numbers.x, numbers.y, numbers.w, big * 1.2),
        TextStyle::new(big).weight(750.0),
        main,
        p.secondary,
    );
    ui.p.text(
        crate::strings::word("tokens_today"),
        Rect::new(
            numbers.x,
            numbers.y + big * 1.2,
            numbers.w,
            t.font.smaller * 1.5,
        ),
        TextStyle::new(t.font.smaller).weight(500.0),
        p.on_surface_variant,
    );
    // The last five hours and the week, one per line, the number in the
    // accent.
    let line_h = t.font.smaller * 1.5;
    let mut y = numbers.y + big * 1.2 + t.font.smaller * 1.6;
    for (key, n) in [
        ("last_5h", usage.five_hours.all()),
        ("week", usage.week.all()),
    ] {
        if y + line_h > numbers.bottom() + 1.0 {
            break;
        }
        let style = TextStyle::new(t.font.smaller);
        let label = crate::strings::word(key);
        let (lw, _) = ui.p.measure(label, style);
        ui.p.text(
            label,
            Rect::new(numbers.x, y, lw, line_h),
            style,
            p.on_surface_variant,
        );
        ui.p.text(
            &short(n),
            Rect::new(numbers.x + lw + 8.0, y, numbers.w - lw - 8.0, line_h),
            style.weight(650.0),
            p.on_surface,
        );
        y += line_h;
    }
    // Seven days of bars, today brightest.
    let chart = if chart_style {
        Rect::new(
            body.x,
            numbers.bottom() + t.spacing.small,
            body.w,
            body.bottom() - numbers.bottom() - t.spacing.small,
        )
    } else {
        Rect::new(body.right() - chart_w, body.y, chart_w, body.h)
    };
    let label_h = 14.0;
    let most = usage.days.iter().copied().max().unwrap_or(0).max(1) as f32;
    let slot = chart.w / 7.0;
    let first = (ui.state.clock.weekday + 1) % 7;
    for (i, &n) in usage.days.iter().enumerate() {
        let x = chart.x + slot * i as f32;
        let full = chart.h - label_h - 2.0;
        let h = (full * n as f32 / most).max(3.0);
        let bar = Rect::new(x + slot * 0.2, chart.y + full - h, slot * 0.6, h);
        let today = i == 6;
        ui.p.rect(
            bar,
            bar.w.min(6.0) / 2.0,
            if today { main } else { main.with_alpha(0.35) },
        );
        let wd = (first + i as u32) % 7;
        let name = format_date(2023, 1, 1 + wd, "ddd");
        let initial: String = name.chars().take(1).collect::<String>().to_uppercase();
        ui.p.text(
            &initial,
            Rect::new(x, chart.bottom() - label_h, slot, label_h),
            TextStyle::new(10.0)
                .center()
                .weight(if today { 700.0 } else { 400.0 }),
            if today {
                p.on_surface
            } else {
                p.on_surface_variant
            },
        );
    }
}

// ---- calendar ------------------------------------------------------------

pub(super) fn month(ui: &mut Ui, widget: &Widget, r: Rect) {
    let t = *ui.t;
    let p = *ui.pal;
    let (main, on_main, _) = accent(ui, widget);
    let today = ui.state.clock;
    let header = (r.h * 0.13).max(t.font.normal * 1.8);
    ui.p.text(
        &capitalize(&format_date(today.year, today.month, 1, "MMMM yyyy")),
        Rect::new(r.x, r.y, r.w, header),
        TextStyle::new(header * 0.5).weight(600.0),
        main,
    );
    let first = state::first_weekday();
    let cell = r.w / 7.0;
    let mut y = r.y + header;
    let names_h = header * 0.75;
    for i in 0..7u32 {
        let wd = (first + i) % 7;
        let name = format_date(2023, 1, 1 + wd, "ddd");
        let short: String = name.chars().take(2).collect();
        ui.p.text(
            &short,
            Rect::new(r.x + cell * i as f32, y, cell, names_h),
            TextStyle::new(names_h * 0.5).weight(500.0).center(),
            if wd == 0 || wd == 6 {
                p.secondary
            } else {
                p.on_surface_variant
            },
        );
    }
    y += names_h;
    let rows = (r.bottom() - y) / 6.0;
    for (i, day) in calendar::grid(today.year, today.month, first)
        .iter()
        .enumerate()
    {
        let cell_rect = Rect::new(
            r.x + (i % 7) as f32 * cell,
            y + (i / 7) as f32 * rows,
            cell,
            rows,
        );
        let is_today = day.in_month && day.day == today.day;
        let mut colour = if day.in_month {
            p.on_surface
        } else {
            p.outline
        };
        if is_today {
            let (cx, cy) = cell_rect.center();
            ui.p.circle(cx, cy, cell.min(rows) * 0.46, main);
            colour = on_main;
        }
        ui.p.text(
            &day.day.to_string(),
            cell_rect,
            TextStyle::new((rows * 0.42).min(cell * 0.42))
                .center()
                .weight(if is_today { 650.0 } else { 400.0 }),
            colour,
        );
    }
}

// ---- system --------------------------------------------------------------

/// How loud the spectrum is at `u` (0–1, low to high), between bands.
fn band_at(bands: &[f32], u: f32) -> f32 {
    let x = u.clamp(0.0, 1.0) * (bands.len() - 1) as f32;
    let i = x.floor() as usize;
    let j = (i + 1).min(bands.len() - 1);
    bands[i] + (bands[j] - bands[i]) * (x - i as f32)
}

/// The audio visualizer: the sound playing (whatever plays it) as bars,
/// a wave, a ring, liquid, a few pills or a pulse. In the cover's colour
/// unless the user picked another; it breathes quietly in silence.
pub(super) fn visualizer(ui: &mut Ui, widget: &Widget, r: Rect) {
    let sound = ui.state.spectrum;
    let clock = anim_time(ui.now);
    let (picked, _, _) = accent(ui, widget);
    let main = if widget.color == "primary" {
        ui.state.cover_color.unwrap_or(picked)
    } else {
        picked
    };
    let light = main.mix(Color::rgba(1.0, 1.0, 1.0, 1.0), 0.35);
    let quiet = sound.level < 0.01;
    let level = |u: f32| -> f32 {
        let idle = if quiet {
            0.05 + 0.035 * (clock * 1.7 + u * 9.0).sin()
        } else {
            0.0
        };
        band_at(&sound.bands, u).max(idle).clamp(0.0, 1.0)
    };
    let (cx, cy) = r.center();
    let side = r.w.min(r.h);
    match widget.style.as_str() {
        "wave" => {
            let n = sound.wave.len();
            let peak = sound.wave.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let gain = 1.0 / peak.max(0.25);
            let amp = r.h * 0.42;
            let points: Vec<(f32, f32)> = (0..n)
                .map(|i| {
                    let u = i as f32 / (n - 1) as f32;
                    let edge = (u * PI).sin();
                    let s = if quiet {
                        0.06 * (u * TAU * 2.0 + clock * 2.0).sin()
                    } else {
                        sound.wave[i] * gain
                    };
                    (r.x + r.w * u, cy - s * amp * edge)
                })
                .collect();
            let echo: Vec<(f32, f32)> = points
                .iter()
                .map(|&(x, y)| (x, cy + (cy - y) * 0.5))
                .collect();
            ui.p.polyline(&echo, 1.4, main.with_alpha(0.35));
            ui.p.polyline(&points, 7.0, main.with_alpha(0.18));
            ui.p.polyline(&points, 2.2, light);
        }
        "circle" => {
            let base = side * 0.26 * (1.0 + sound.beat * 0.08);
            let reach = side * 0.22;
            let n = 72;
            let width = (TAU * base / n as f32 * 0.55).max(1.5);
            ui.p.radial(
                cx,
                cy,
                base,
                &[
                    (0.0, main.with_alpha(0.2 + 0.3 * sound.beat)),
                    (1.0, main.with_alpha(0.0)),
                ],
            );
            for i in 0..n {
                let u = i as f32 / n as f32;
                // Mirrored: the low end at the top, the highs meet below.
                let at = if u < 0.5 { u * 2.0 } else { (1.0 - u) * 2.0 };
                let v = level(at);
                let a = -PI / 2.0 + u * TAU;
                let (c, s) = (a.cos(), a.sin());
                let far = base + 2.0 + v * reach;
                ui.p.line(
                    (cx + c * base, cy + s * base),
                    (cx + c * far, cy + s * far),
                    width,
                    main.mix(light, v),
                );
            }
            ui.p.outline(
                Rect::new(cx - base, cy - base, base * 2.0, base * 2.0),
                base,
                1.5,
                light.with_alpha(0.6),
            );
        }
        "fluid" => {
            let layers = [
                (main, 0.5, 0.0),
                (light, 0.35, 1.7),
                (ui.pal.tertiary.mix(main, 0.5), 0.28, 3.1),
            ];
            for (k, (colour, alpha, phase)) in layers.into_iter().enumerate() {
                let k = k as f32;
                let steps = 40;
                let mut points: Vec<(f32, f32)> = (0..=steps)
                    .map(|i| {
                        let u = i as f32 / steps as f32;
                        let swell =
                            (u * TAU * (1.2 + k * 0.4) + clock * (0.9 + k * 0.35) + phase).sin();
                        let h = r.h
                            * (0.16 + 0.5 * level(u) + 0.07 * swell + 0.08 * sound.beat)
                            * (1.0 - k * 0.18);
                        (r.x + r.w * u, r.bottom() - h.max(4.0))
                    })
                    .collect();
                points.push((r.right(), r.bottom()));
                points.push((r.x, r.bottom()));
                ui.p.shape(
                    &points,
                    colour.with_alpha(alpha),
                    colour.with_alpha(alpha * 0.15),
                    None,
                );
            }
        }
        "minimal" => {
            let n = 5;
            let bw = (r.h * 0.13).clamp(5.0, 14.0);
            let gap = bw * 0.8;
            let total = n as f32 * bw + (n - 1) as f32 * gap;
            for i in 0..n {
                let v = level((i as f32 + 0.5) / n as f32 * 0.8);
                let h = (bw + v * r.h * 0.8).min(r.h);
                let x = cx - total / 2.0 + i as f32 * (bw + gap);
                ui.p.rect(
                    Rect::new(x, cy - h / 2.0, bw, h),
                    bw / 2.0,
                    main.mix(light, v),
                );
            }
        }
        "pulse" => {
            let base = side * 0.17;
            let beat = sound.beat;
            ui.p.radial(
                cx,
                cy,
                side * 0.5 * (0.7 + 0.3 * beat),
                &[
                    (0.0, main.with_alpha(0.35 + 0.3 * beat)),
                    (1.0, main.with_alpha(0.0)),
                ],
            );
            for k in 0..3 {
                let phase = (clock * 0.8 + k as f32 / 3.0).fract();
                let radius = base + phase * side * 0.32;
                ui.p.outline(
                    Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0),
                    radius,
                    1.5,
                    light.with_alpha((1.0 - phase) * (0.2 + 0.5 * sound.level)),
                );
            }
            ui.p.circle(cx, cy, base * (1.0 + 0.35 * beat), light);
            ui.p.circle(cx, cy, base * 0.55 * (1.0 + 0.2 * beat), main);
        }
        _ => {
            let n = ((r.w / 11.0) as usize).clamp(12, 40);
            let slot = r.w / n as f32;
            let bw = (slot * 0.62).max(2.0);
            for i in 0..n {
                let v = level((i as f32 + 0.5) / n as f32);
                let h = (v * r.h).max(bw.min(6.0));
                let x = r.x + slot * i as f32 + (slot - bw) / 2.0;
                ui.p.rect_vgradient(
                    Rect::new(x, r.bottom() - h, bw, h),
                    bw / 2.0,
                    light,
                    main.with_alpha(0.55),
                );
            }
        }
    }
}

pub(super) fn system(ui: &mut Ui, widget: &Widget, r: Rect) {
    let t = *ui.t;
    let p = *ui.pal;
    let (main, _, _) = accent(ui, widget);
    let usage = ui.state.usage;
    let s = text();
    let meters = [
        (s.cpu.to_string(), usage.cpu, String::new(), main),
        (
            s.memory.to_string(),
            usage.memory(),
            format_bytes(usage.memory_used),
            p.secondary,
        ),
        (
            s.storage.to_string(),
            usage.disk(),
            format_bytes(usage.disk_used),
            p.tertiary,
        ),
    ];
    if widget.style == "bars" {
        let row = r.h / 3.0;
        for (i, (label, value, detail, colour)) in meters.into_iter().enumerate() {
            let y = r.y + row * i as f32;
            let label_h = t.font.normal * 1.5;
            ui.p.text(
                &label,
                Rect::new(r.x, y, r.w * 0.5, label_h),
                TextStyle::new(t.font.normal).weight(500.0),
                p.on_surface,
            );
            let right = format!("{}%  {detail}", (value * 100.0).round() as u32);
            ui.p.text(
                right.trim_end(),
                Rect::new(r.x + r.w * 0.4, y, r.w * 0.6, label_h),
                TextStyle::new(t.font.smaller),
                p.on_surface_variant,
            );
            let bar = Rect::new(r.x, y + label_h, r.w, (row - label_h) * 0.45);
            ui.p.rect(bar, bar.h / 2.0, p.surface_container_highest);
            ui.p.rect(
                Rect::new(
                    bar.x,
                    bar.y,
                    (bar.w * value.clamp(0.0, 1.0)).max(bar.h),
                    bar.h,
                ),
                bar.h / 2.0,
                colour,
            );
        }
        return;
    }
    let column = r.w / 3.0;
    let ring = (column * 0.38).min(r.h * 0.32);
    let width = (ring * 0.18).max(4.0);
    for (i, (label, value, _, colour)) in meters.into_iter().enumerate() {
        let cx = r.x + column * (i as f32 + 0.5);
        let cy = r.y + r.h * 0.42;
        ui.p.arc(
            cx,
            cy,
            ring,
            PI * 1.25,
            PI * 1.5,
            width,
            p.surface_container_highest,
        );
        ui.p.arc(
            cx,
            cy,
            ring,
            PI * 1.25,
            PI * 1.5 * value.clamp(0.0, 1.0),
            width,
            colour,
        );
        ui.p.text(
            &format!("{}%", (value * 100.0).round() as u32),
            Rect::new(cx - ring, cy - ring * 0.5, ring * 2.0, ring),
            TextStyle::new(ring * 0.45).weight(600.0).center(),
            p.on_surface,
        );
        ui.p.text(
            &label,
            Rect::new(
                cx - column / 2.0,
                cy + ring * 1.05,
                column,
                t.font.normal * 1.5,
            ),
            TextStyle::new(t.font.smaller).weight(500.0).center(),
            p.on_surface_variant,
        );
    }
}
