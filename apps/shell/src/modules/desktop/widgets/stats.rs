use std::f32::consts::PI;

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

use super::common::accent;

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + chars.as_str()
    })
}

// ---- Claude ----------------------------------------------------------------

/// Claude Code's tokens: today in large, the last five hours and the week,
/// and a bar for each of the last seven days; below, a row for each window
/// of the plan's quota while its snapshot is fresh.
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
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    let rows = ui
        .state
        .claude_quota
        .as_ref()
        .map_or_else(Vec::new, |quota| quota.rows(now));
    let rows_h = claude_quota(ui, &rows, now, main, r);
    let r = Rect::new(r.x, r.y, r.w, (r.h - rows_h).max(0.0));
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

/// A row for each window of the plan's quota at the bottom of `r`: its
/// name, the percent used, the time to its reset and a thin bar. Returns
/// the height they take.
fn claude_quota(
    ui: &mut Ui,
    rows: &[(&str, kromashell_config::quota::Window)],
    now: i64,
    main: Color,
    r: Rect,
) -> f32 {
    let t = *ui.t;
    let p = *ui.pal;
    let style = TextStyle::new(t.font.small);
    let line_h = t.font.small * 1.5;
    let rows_h = (t.spacing.extra_small + line_h + 3.0) * rows.len() as f32;
    let mut y = r.bottom() - rows_h;
    for &(key, window) in rows {
        y += t.spacing.extra_small;
        let label = crate::strings::word(key);
        let (percent, left) = window.texts(now);
        let reset = crate::strings::word("resets_in").replace("{}", &left);
        let (lw, _) = ui.p.measure(label, style);
        let (pw, _) = ui.p.measure(&percent, style.weight(650.0));
        let (rw, _) = ui.p.measure(&reset, style);
        let rw = rw.min(r.w - lw - pw - 24.0).max(0.0);
        ui.p.text(
            label,
            Rect::new(r.x, y, lw, line_h),
            style,
            p.on_surface_variant,
        );
        ui.p.text(
            &percent,
            Rect::new(r.x + lw + 8.0, y, pw, line_h),
            style.weight(650.0),
            p.on_surface,
        );
        ui.p.text(
            &reset,
            Rect::new(r.right() - rw, y, rw, line_h),
            style,
            p.on_surface_variant,
        );
        let track = Rect::new(r.x, y + line_h, r.w, 3.0);
        ui.p.rect(track, 1.5, p.on_surface.with_alpha(0.12));
        ui.p.rect(
            Rect::new(
                track.x,
                track.y,
                track.w * f32::from(window.used) / 100.0,
                track.h,
            ),
            1.5,
            main,
        );
        y += line_h + 3.0;
    }
    rows_h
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
