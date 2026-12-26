use std::{
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use kromashell_core::{calendar, geom::Rect};

use crate::{
    actions::Action,
    icons,
    render::paint::TextStyle,
    state::{self, format_date},
    strings::text,
    ui::Ui,
};

use super::{DashState, theme};

pub(super) fn user_card(ui: &mut Ui, rect: Rect) {
    let t = *ui.t;
    let pal = *ui.pal;
    ui.card(rect, t.rounding.extra_large);
    let side = rect.h - t.padding.large * 2.0;
    let avatar = Rect::new(
        rect.x + t.padding.large,
        rect.y + t.padding.large,
        side,
        side,
    );
    if let Some(image) = ui.state.avatar.clone() {
        ui.p.image(state::image_key("avatar"), &image, avatar, side / 2.0);
    } else {
        ui.p.circle(
            avatar.x + side / 2.0,
            avatar.y + side / 2.0,
            side / 2.0,
            pal.primary_container,
        );
        ui.p.icon(
            icons::ACCOUNT_CIRCLE,
            avatar.x + side / 2.0,
            avatar.y + side / 2.0,
            side * 0.7,
            1.0,
            pal.on_primary_container,
        );
    }
    let x = avatar.right() + t.spacing.large;
    let w = (rect.right() - t.padding.large - x).max(1.0);
    // Name, how long the machine has been on, and which Windows: three
    // lines beside the avatar, with the whole card's width for them.
    let name = ui.state.user_name.clone();
    let name_style = TextStyle::new(t.font.large).weight(600.0);
    let name_h = t.font.large * 1.3;
    let line_font = t.font.smaller;
    let line_h = line_font * 1.45;
    let system = kromashell_shell::system::windows_name().map(|name| {
        let name = short_windows_name(&name);
        match kromashell_shell::system::windows_build_number() {
            Some(build) => format!("{name} · {} {build}", text().os_build),
            None => name,
        }
    });
    let lines = if system.is_some() { 2.0 } else { 1.0 };
    let group_h = name_h + line_h * lines + t.spacing.extra_small;
    let mut y = rect.y + (rect.h - group_h) / 2.0;
    ui.p.text(
        &name,
        Rect::new(x, y, w, name_h),
        name_style,
        pal.on_surface,
    );
    y += name_h + t.spacing.extra_small;
    let uptime = format!("{} {}", text().up_for, format_uptime(cached_uptime(ui.now)));
    let info = [
        Some((icons::SCHEDULE, uptime, pal.tertiary)),
        system.map(|s| (icons::SETTINGS, s, pal.primary)),
    ];
    for (glyph, label, ink) in info.into_iter().flatten() {
        ui.p.icon(
            glyph,
            x + t.icon.small / 2.0,
            y + line_h / 2.0,
            t.icon.small * 0.9,
            0.0,
            ink,
        );
        let tx = x + t.icon.small + t.spacing.small;
        ui.p.text(
            &label,
            Rect::new(tx, y, (x + w - tx).max(1.0), line_h),
            TextStyle::new(line_font),
            pal.on_surface_variant,
        );
        y += line_h;
    }
}

fn cached_uptime(now: Instant) -> Duration {
    static CACHE: OnceLock<Mutex<Option<(Instant, Duration)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    let Ok(mut cached) = cache.lock() else {
        return kromashell_shell::sysinfo::uptime();
    };
    if let Some((sampled, uptime)) = *cached
        && now.saturating_duration_since(sampled) < theme::UPTIME_REFRESH
    {
        return uptime;
    }
    let uptime = kromashell_shell::sysinfo::uptime();
    *cached = Some((now, uptime));
    uptime
}

pub(super) fn format_uptime(uptime: std::time::Duration) -> String {
    let s = text();
    let minutes = uptime.as_secs() / 60;
    let (days, hours, mins) = (minutes / 1440, (minutes / 60) % 24, minutes % 60);
    let unit = |n: u64, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    if days > 0 {
        format!(
            "{}, {}",
            unit(days, s.day, s.days),
            unit(hours, s.hour, s.hours)
        )
    } else if hours > 0 {
        format!(
            "{}, {}",
            unit(hours, s.hour, s.hours),
            unit(mins, s.minute, s.minutes)
        )
    } else {
        unit(mins, s.minute, s.minutes)
    }
}

pub(super) fn date_card(ui: &mut Ui, rect: Rect) {
    let t = *ui.t;
    let pal = *ui.pal;
    ui.card(rect, t.rounding.large);
    ui.click(rect, Action::OpenDateSettings);
    let clock = ui.state.clock;
    let twelve = ui.config.services.use_twelve_hour_clock;
    let big = TextStyle::new(t.font.extra_large * 1.25)
        .weight(600.0)
        .center();
    let line = big.size * 1.2;
    let total = line * 2.0 + t.font.normal * 1.6 + t.font.normal * 1.4 + t.spacing.small * 2.0;
    let mut y = rect.y + (rect.h - total) / 2.0;
    ui.p.text(
        &clock.hour_text(twelve),
        Rect::new(rect.x, y, rect.w, line),
        big,
        pal.secondary,
    );
    y += line;
    ui.p.text(
        "•••",
        Rect::new(rect.x, y - line * 0.25, rect.w, line * 0.5),
        TextStyle::new(t.font.small).center(),
        pal.primary,
    );
    ui.p.text(
        &format!("{:02}", clock.minute),
        Rect::new(rect.x, y, rect.w, line),
        big,
        pal.secondary,
    );
    y += line + t.spacing.small;
    let weekday = format_date(clock.year, clock.month, clock.day, "ddd");
    let day = format_date(clock.year, clock.month, clock.day, "d MMM");
    let weekday_font = t.font.normal.min(
        (rect.w / (weekday.chars().count().max(1) as f32 * theme::CALENDAR_WEEKDAY_WIDTH))
            .max(t.font.small),
    );
    ui.p.text(
        &weekday,
        Rect::new(rect.x, y, rect.w, t.font.normal * 1.6),
        TextStyle::new(weekday_font).weight(500.0).center(),
        pal.tertiary,
    );
    y += t.font.normal * 1.6;
    ui.p.text(
        &day,
        Rect::new(rect.x, y, rect.w, t.font.normal * 1.4),
        TextStyle::new(t.font.smaller).center(),
        pal.on_surface_variant,
    );
}

pub(super) fn calendar_card(ui: &mut Ui, rect: Rect, dash: &DashState) {
    let t = *ui.t;
    let pal = *ui.pal;
    ui.card(rect, t.rounding.extra_large);
    let today = ui.state.clock;
    let (year, month) = calendar::add_months(today.year, today.month, dash.month_offset);
    let area = rect.inset(t.padding.large);
    ui.scroll(rect, Action::CalendarMonth(0));
    let (month_progress, month_direction) = dash.calendar_transition(ui.now);

    // Header: month name between previous/next buttons.
    let header_h = t.font.large * theme::CALENDAR_MONTH_HEADER_EM;
    let title = format_date(year, month, 1, "MMMM yyyy");
    let button = header_h * theme::CALENDAR_BUTTON_EM;
    ui.icon_button(
        Rect::new(area.x, area.y + (header_h - button) / 2.0, button, button),
        icons::CHEVRON_LEFT,
        t.icon.medium,
        0.0,
        None,
        pal.tertiary,
        Action::CalendarMonth(-1),
    );
    ui.icon_button(
        Rect::new(
            area.right() - button,
            area.y + (header_h - button) / 2.0,
            button,
            button,
        ),
        icons::CHEVRON_RIGHT,
        t.icon.medium,
        0.0,
        None,
        pal.tertiary,
        Action::CalendarMonth(1),
    );
    let title_rect = Rect::new(area.x + button, area.y, area.w - button * 2.0, header_h);
    let month_slide = month_direction * (1.0 - month_progress) * t.spacing.large_increased;
    ui.p.clip(area);
    let opacity = ui.p.opacity;
    ui.p.opacity *= month_progress;
    ui.click(
        Rect::new(
            title_rect.x + month_slide,
            title_rect.y,
            title_rect.w,
            title_rect.h,
        ),
        Action::CalendarMonth(-dash.month_offset),
    );
    ui.p.text(
        &title,
        Rect::new(
            title_rect.x + month_slide,
            title_rect.y,
            title_rect.w,
            title_rect.h,
        ),
        TextStyle::new(t.font.normal).weight(500.0).center(),
        pal.primary,
    );

    let first = state::first_weekday();
    let cell = area.w / 7.0;
    let mut y = area.y + header_h;
    // Weekday initials.
    for i in 0..7u32 {
        let wd = (first + i) % 7;
        // 2023-01-01 was a Sunday: day 1 + wd is that weekday.
        let name = format_date(2023, 1, 1 + wd, "ddd");
        let short = name;
        let weekday_font = t.font.smaller.min(
            (cell / (short.chars().count().max(1) as f32 * theme::CALENDAR_WEEKDAY_WIDTH))
                .max(t.font.small),
        );
        let c = if wd == 0 || wd == 6 {
            pal.secondary
        } else {
            pal.on_surface_variant
        };
        ui.p.text(
            &short,
            Rect::new(
                area.x + cell * i as f32 + month_slide,
                y,
                cell,
                cell * theme::CALENDAR_WEEKDAY_ROW_EM,
            ),
            TextStyle::new(weekday_font).weight(500.0).center(),
            c,
        );
    }
    y += cell * theme::CALENDAR_WEEKDAY_ROW_EM;
    let rows = (area.bottom() - y) / theme::CALENDAR_ROWS;
    for (i, day) in calendar::grid(year, month, first).iter().enumerate() {
        let col = (i % 7) as f32;
        let row = (i / 7) as f32;
        let cell_rect = Rect::new(
            area.x + col * cell + month_slide,
            y + row * rows,
            cell,
            rows,
        );
        let is_today = day.in_month && dash.month_offset == 0 && day.day == today.day;
        let mut colour = if day.in_month {
            pal.on_surface
        } else {
            pal.on_surface_variant
                .with_alpha(theme::CALENDAR_MUTED_ALPHA)
        };
        if is_today {
            let side = cell.min(rows) * theme::TODAY_MARKER_DIAMETER;
            let (cx, cy) = cell_rect.center();
            ui.p.circle(cx, cy, side / 2.0, pal.primary);
            colour = pal.on_primary;
        }
        let style =
            TextStyle::new(t.font.smaller)
                .center()
                .weight(if is_today { 600.0 } else { 400.0 });
        ui.p.text(&day.day.to_string(), cell_rect, style, colour);
    }
    ui.p.opacity = opacity;
    ui.p.unclip();
}

/// The performance meters: three channel strips, each with a tonal icon, its
/// name, the live percentage and a vertical bar that fills from the bottom.
/// Values glide to their new level instead of jumping.
pub(super) fn resources_card(ui: &mut Ui, rect: Rect, dash: &DashState) {
    let t = *ui.t;
    let pal = *ui.pal;
    ui.card(rect, t.rounding.extra_large);

    let usage = ui.state.usage;
    let targets = [
        usage.cpu_available.then_some(usage.cpu.clamp(0.0, 1.0)),
        (usage.memory_total > 0).then_some(usage.memory().clamp(0.0, 1.0)),
        (usage.disk_total > 0).then_some(usage.disk().clamp(0.0, 1.0)),
    ];
    let values = dash.performance_values(targets, ui.now);
    let accents = [
        pal.primary,
        if targets[1].is_some_and(|v| v >= theme::PERFORMANCE_MEMORY_WARNING) {
            pal.error
        } else {
            pal.secondary
        },
        if targets[2].is_some_and(|v| v >= theme::PERFORMANCE_STORAGE_WARNING) {
            pal.error
        } else {
            pal.tertiary
        },
    ];
    // Each meter is told by its icon (chip, memory, drive) rather than a
    // title, which kept the panel wide.
    let glyphs = [icons::MEMORY, icons::MEMORY_ALT, icons::HARD_DRIVE];

    let area = rect.inset(t.padding.medium);
    let gap = t.spacing.small;
    let column_w = (area.w - gap * 2.0) / 3.0;
    for index in 0..3 {
        let tile = Rect::new(
            area.x + index as f32 * (column_w + gap),
            area.y,
            column_w,
            area.h,
        );
        ui.p.rect(
            tile,
            t.rounding.large,
            pal.surface_container_high.fade(theme::TILE_ALPHA),
        );
        let accent = accents[index];
        let cx = tile.center().0;
        let label_y = tile.y + t.padding.medium;
        let label_h = t.font.small * 1.35;
        ui.p.icon(
            glyphs[index],
            cx,
            label_y + label_h / 2.0,
            t.icon.small,
            0.0,
            pal.on_surface_variant,
        );

        let value = values[index];
        let percent = value.map_or_else(|| "—".to_string(), |v| format!("{:.0}%", v * 100.0));
        let pct_y = label_y + label_h + t.spacing.extra_small;
        let pct_h = t.font.normal * 1.75;
        // The number in the text colour (the accent stays on the bar), as
        // big as the column lets "100%" fit whole.
        let room = tile.w - t.padding.small * 2.0;
        let mut size = t.font.normal * 1.45;
        let widest =
            ui.p.measure("100%", TextStyle::new(size).weight(800.0))
                .0
                .max(1.0);
        if widest > room {
            size *= room / widest;
        }
        ui.p.text(
            &percent,
            Rect::new(tile.x + 1.0, pct_y, tile.w - 2.0, pct_h),
            TextStyle::new(size).weight(800.0).center(),
            pal.on_surface,
        );
        // How much, under the share: memory and disk in use, in GB.
        let detail_y = pct_y + pct_h;
        let detail_h = t.font.small * 1.2;
        let used = match index {
            1 => (usage.memory_total > 0).then_some(usage.memory_used),
            2 => (usage.disk_total > 0).then_some(usage.disk_used),
            _ => None,
        };
        if let Some(bytes) = used {
            ui.p.text(
                &gigabytes(bytes),
                Rect::new(tile.x + 2.0, detail_y, tile.w - 4.0, detail_h),
                TextStyle::new(t.font.small * 0.9).weight(600.0).center(),
                pal.on_surface_variant,
            );
        }

        // The bar: a tall rounded track with a faint quarter scale and a
        // gradient fill whose upper edge marks the current level.
        let track_top = detail_y + detail_h + t.spacing.small;
        let track_bottom = tile.bottom() - t.padding.medium;
        let track_h = (track_bottom - track_top).max(t.font.small);
        let bar_w = (tile.w * 0.24).clamp(t.dash_progress * 1.6, t.osd_slider_width * 1.1);
        for step in 1..4 {
            let y = track_top + track_h * (step as f32 / 4.0);
            ui.p.line(
                (tile.x + t.padding.small, y),
                (tile.right() - t.padding.small, y),
                1.0,
                pal.on_surface.with_alpha(0.05),
            );
        }
        let track = Rect::new(cx - bar_w / 2.0, track_top, bar_w, track_h);
        ui.p.rect(track, bar_w / 2.0, pal.on_surface.with_alpha(0.09));
        if let Some(value) = value {
            let filled = (track.h * value.clamp(0.0, 1.0)).max(bar_w).min(track.h);
            let fill = Rect::new(track.x, track.bottom() - filled, bar_w, filled);
            ui.p.rect_gradient(fill, bar_w / 2.0, accent, accent.with_alpha(0.55));
        }
    }
}

/// "Windows 11 CoreSingleLanguage" → "Windows 11": the edition is noise
/// on a one-line label. Names without a version number stay whole.
pub(super) fn short_windows_name(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    match words
        .iter()
        .position(|w| w.chars().all(|c| c.is_ascii_digit()))
    {
        Some(i) => words[..=i].join(" "),
        None => name.to_string(),
    }
}

/// Bytes as gigabytes, short enough for a narrow meter: "8.1 GB", "349 GB".
pub(super) fn gigabytes(bytes: u64) -> String {
    let gb = bytes as f64 / 1_073_741_824.0;
    if gb >= 100.0 {
        format!("{gb:.0} GB")
    } else {
        format!("{gb:.1} GB")
    }
}
