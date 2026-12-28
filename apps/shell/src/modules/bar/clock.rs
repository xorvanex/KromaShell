use kromashell_core::geom::Rect;
use kromashell_theme::Color;

use crate::{actions::Action, render::paint::TextStyle, ui::Ui};

use super::{Along, Fit, accents};

fn digit_line(t: &crate::tokens::Tokens) -> f32 {
    t.font.large * 1.12
}

/// The weight of the bar clock's digits, hours and minutes alike.
const CLOCK_WEIGHT: f32 = 650.0;

enum ClockPiece {
    Text {
        text: String,
        style: TextStyle,
        line: f32,
        colour: Color,
    },
    Dots,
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

fn clock_pieces(ui: &Ui, weekday: bool, along: Along) -> Vec<ClockPiece> {
    let t = ui.t;
    let pal = ui.pal;
    let (hour_colour, _) = accents(ui);
    let c = &ui.config.bar.clock;
    let clock = ui.state.clock;
    let mut pieces = Vec::new();
    if weekday && c.show_icon && matches!(along, Along::Vertical) {
        let day = crate::state::format_date(clock.year, clock.month, clock.day, "ddd")
            .trim_end_matches('.')
            .to_uppercase();
        pieces.push(ClockPiece::Text {
            text: day.chars().take(3).collect(),
            style: TextStyle::new(t.font.small * 0.85).weight(700.0).center(),
            line: t.font.small * 1.25,
            colour: hour_colour,
        });
    }
    if c.show_date {
        pieces.push(ClockPiece::Text {
            text: clock.day.to_string(),
            style: TextStyle::new(t.font.normal).weight(500.0).center(),
            line: t.font.normal * 1.4,
            colour: pal.on_surface_variant,
        });
    }
    let twelve = ui.config.services.use_twelve_hour_clock;
    let size = t.font.large * 1.0;
    pieces.push(ClockPiece::Text {
        text: clock.hour_text(twelve),
        style: TextStyle::new(size).weight(CLOCK_WEIGHT).center(),
        line: digit_line(t),
        colour: hour_colour,
    });
    pieces.push(ClockPiece::Dots);
    pieces.push(ClockPiece::Text {
        text: format!("{:02}", clock.minute),
        style: TextStyle::new(size).weight(CLOCK_WEIGHT).center(),
        line: digit_line(t),
        colour: pal.on_surface,
    });
    if c.show_seconds {
        pieces.push(ClockPiece::Text {
            text: format!("{:02}", clock.second),
            style: TextStyle::new(t.font.normal).center(),
            line: t.font.normal * 1.2,
            colour: pal.on_surface_variant,
        });
    }
    pieces
}

fn clock_piece_length(ui: &mut Ui, piece: &ClockPiece, along: Along) -> f32 {
    let (text, style, line) = match piece {
        ClockPiece::Text {
            text, style, line, ..
        } => (text, *style, *line),
        ClockPiece::Dots => return ui.t.spacing.extra_small,
    };
    let (tw, _) = ui.p.measure(text, style);
    match along {
        Along::Vertical => line,
        Along::Horizontal => tw.max(line) + 8.0,
    }
}

pub(super) fn clock_length(ui: &mut Ui) -> f32 {
    let pieces = clock_pieces(ui, false, Along::Horizontal);
    let len: f32 = pieces
        .iter()
        .map(|piece| clock_piece_length(ui, piece, Along::Horizontal))
        .sum();
    ui.t.padding.small * 2.0 + len
}

pub(super) fn clock(ui: &mut Ui, rect: Rect, fit: Fit, along: Along) {
    let t = *ui.t;
    let pal = *ui.pal;
    let (hour_colour, _) = accents(ui);
    let minute_colour = pal.on_surface;
    ui.button(
        rect,
        t.rounding.large,
        pal.on_surface,
        Action::ToggleDashboard,
    );
    let mut pos = along.span(rect).0 + t.padding.small;
    let segment = |pos: &mut f32, len: f32| -> Rect {
        let r = match along {
            Along::Vertical => Rect::new(rect.x, *pos, rect.w, len),
            Along::Horizontal => Rect::new(*pos, rect.y, len, rect.h),
        };
        *pos += len;
        r
    };
    let (cx, cy) = rect.center();
    for piece in clock_pieces(ui, !fit.no_weekday, along) {
        let len = clock_piece_length(ui, &piece, along);
        let slot = segment(&mut pos, len);
        match piece {
            ClockPiece::Text {
                text,
                style,
                colour,
                ..
            } => ui.p.text(&text, slot, style, colour),
            ClockPiece::Dots => match along {
                Along::Vertical => {
                    let dot_y = slot.y + slot.h / 2.0;
                    ui.p.circle(cx - 4.0, dot_y, 1.8, hour_colour);
                    ui.p.circle(cx + 4.0, dot_y, 1.8, minute_colour);
                }
                Along::Horizontal => {
                    let dot_x = slot.x + slot.w / 2.0;
                    ui.p.circle(dot_x, cy - 4.0, 1.8, hour_colour);
                    ui.p.circle(dot_x, cy + 4.0, 1.8, minute_colour);
                }
            },
        }
    }
}

/// The time and the date as a bar without a frame shows them lying down, one
/// over the other, each with its style.
fn two_lines(ui: &Ui) -> [(String, TextStyle, Color); 2] {
    let t = ui.t;
    let clock = ui.state.clock;
    let twelve = ui.config.services.use_twelve_hour_clock;
    let mut time = format!("{}:{:02}", clock.hour_text(twelve), clock.minute);
    if ui.config.bar.clock.show_seconds {
        time.push_str(&format!(":{:02}", clock.second));
    }
    if twelve {
        time.push_str(if clock.hour >= 12 { " PM" } else { " AM" });
    }
    let date = crate::state::format_date(clock.year, clock.month, clock.day, "ddd d MMM");
    let time = (
        time,
        TextStyle::new(t.font.normal).weight(CLOCK_WEIGHT).center(),
        ui.pal.on_surface,
    );
    let date = (
        date.replace('.', ""),
        TextStyle::new(t.font.small).weight(500.0).center(),
        ui.pal.on_surface_variant,
    );
    if super::Pieces::of(ui.config) == Some(super::Pieces::Islands) {
        [date, time]
    } else {
        [time, date]
    }
}

pub(super) fn two_line_clock_length(ui: &mut Ui) -> f32 {
    let mut longest: f32 = 0.0;
    for (text, style, _) in two_lines(ui) {
        // As wide whatever the digits, so nothing moves as time goes by.
        let widest: String = text
            .chars()
            .map(|c| if c.is_ascii_digit() { '0' } else { c })
            .collect();
        longest = longest.max(ui.p.measure(&widest, style).0);
    }
    // Slack: text laid out at exactly its width gets ellipsised.
    longest + 6.0 + ui.t.padding.small * 2.0
}

pub(super) fn two_line_clock(ui: &mut Ui, rect: Rect) {
    let on = ui.pal.on_surface;
    ui.button(rect, ui.t.rounding.medium, on, Action::ToggleDashboard);
    let lines = two_lines(ui);
    let heights = lines.each_ref().map(|(_, style, _)| style.size * 1.3);
    let mut y = rect.center().1 - (heights[0] + heights[1]) / 2.0;
    for ((text, style, colour), h) in lines.into_iter().zip(heights) {
        ui.p.text(&text, Rect::new(rect.x, y, rect.w, h), style, colour);
        y += h;
    }
}
