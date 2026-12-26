use kromashell_core::geom::Rect;

use crate::{actions::Action, layout::Item, render::paint::TextStyle, ui::Ui};

use super::{Along, Fit, accents, group_radius};

fn digit_line(t: &crate::tokens::Tokens) -> f32 {
    t.font.large * 1.12
}

pub(super) fn clock_height(ui: &Ui, fit: Fit) -> f32 {
    let t = ui.t;
    let c = &ui.config.bar.clock;
    let mut h = t.padding.small * 2.0 + digit_line(t) * 2.0 + t.spacing.extra_small;
    if c.show_icon && !fit.no_weekday {
        h += t.font.small * 1.25;
    }
    if c.show_date {
        h += t.font.normal * 1.4;
    }
    if c.show_seconds {
        h += t.font.normal * 1.2;
    }
    h
}

pub(super) fn clock(ui: &mut Ui, rect: Rect, fit: Fit, along: Along) {
    let t = *ui.t;
    let pal = *ui.pal;
    let (a, b) = accents(ui);
    let c = ui.config.bar.clock.clone();
    let clock = ui.state.clock;
    ui.button(
        rect,
        t.rounding.large,
        pal.on_surface,
        Action::ToggleDashboard,
    );
    let mut pos = along.span(rect).0 + t.padding.small;
    // A piece of the clock, `len` long along the bar.
    let segment = |pos: &mut f32, len: f32| -> Rect {
        let r = match along {
            Along::Vertical => Rect::new(rect.x, *pos, rect.w, len),
            Along::Horizontal => Rect::new(*pos, rect.y, len, rect.h),
        };
        *pos += len;
        r
    };
    // A text piece's length along the bar: its line on a side bar, its
    // measured width (with slack, or the text is ellipsised) on a top or
    // bottom one.
    let fit_len = |measured: f32, line: f32| match along {
        Along::Vertical => line,
        Along::Horizontal => measured.max(line) + 8.0,
    };
    // Weekday, date and seconds only on a side bar: a horizontal one shows
    // the compact hour and minute.
    let stacked = matches!(along, Along::Vertical);
    if stacked && c.show_icon && !fit.no_weekday {
        let h = t.font.small * 1.25;
        let day = crate::state::format_date(clock.year, clock.month, clock.day, "ddd")
            .trim_end_matches('.')
            .to_uppercase();
        let short: String = day.chars().take(3).collect();
        let style = TextStyle::new(t.font.small * 0.85).weight(700.0).center();
        let (tw, _) = ui.p.measure(&short, style);
        ui.p.text(&short, segment(&mut pos, fit_len(tw, h)), style, b);
    }
    if c.show_date {
        let h = t.font.normal * 1.4;
        let date = clock.day.to_string();
        let style = TextStyle::new(t.font.normal).weight(500.0).center();
        let (tw, _) = ui.p.measure(&date, style);
        ui.p.text(
            &date,
            segment(&mut pos, fit_len(tw, h)),
            style,
            pal.on_surface_variant,
        );
    }
    // Big gradient hours over light minutes, with two dots between.
    let line = digit_line(&t);
    let twelve = ui.config.services.use_twelve_hour_clock;
    let size = t.font.large * 1.0;
    let hours = clock.hour_text(twelve);
    let style = TextStyle::new(size).weight(800.0).center();
    let (tw, _) = ui.p.measure(&hours, style);
    ui.p.text_gradient(&hours, segment(&mut pos, fit_len(tw, line)), style, a, b);
    let dots = segment(&mut pos, t.spacing.extra_small);
    let (cx, cy) = rect.center();
    match along {
        Along::Vertical => {
            let dot_y = dots.y + dots.h / 2.0;
            ui.p.circle(cx - 4.0, dot_y, 1.8, a);
            ui.p.circle(cx + 4.0, dot_y, 1.8, b);
        }
        Along::Horizontal => {
            let dot_x = dots.x + dots.w / 2.0;
            ui.p.circle(dot_x, cy - 4.0, 1.8, a);
            ui.p.circle(dot_x, cy + 4.0, 1.8, b);
        }
    }
    let minutes = format!("{:02}", clock.minute);
    let style = TextStyle::new(size).weight(300.0).center();
    let (tw, _) = ui.p.measure(&minutes, style);
    ui.p.text(
        &minutes,
        segment(&mut pos, fit_len(tw, line)),
        style,
        pal.on_surface,
    );
    if c.show_seconds {
        let seconds = format!("{:02}", clock.second);
        let style = TextStyle::new(t.font.normal).center();
        let (tw, _) = ui.p.measure(&seconds, style);
        ui.p.text(
            &seconds,
            segment(&mut pos, fit_len(tw, t.font.normal * 1.2)),
            style,
            pal.on_surface_variant,
        );
    }
}
