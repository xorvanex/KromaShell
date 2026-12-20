use std::f32::consts::TAU;

use kromashell_config::Widget;
use kromashell_core::geom::Rect;
use kromashell_theme::Color;

use crate::{render::paint::TextStyle, state::format_date, ui::Ui};

use super::common::{accent, capitalize};

pub(super) fn clock(ui: &mut Ui, widget: &Widget, r: Rect, bounds: Rect) -> Option<Rect> {
    let c = ui.state.clock;
    let twelve = ui.config.services.use_twelve_hour_clock;
    let (main, _, _) = accent(ui, widget);
    let p = *ui.pal;
    if widget.style == "huge" {
        return Some(crate::modules::clocks::huge(ui, widget, r, main));
    }
    if widget.style == "liquid" {
        crate::modules::clocks::liquid(ui, widget, r, bounds);
        return None;
    }
    if crate::modules::clocks::draw(ui, widget, r, main) {
        return None;
    }
    match widget.style.as_str() {
        "analog" => {
            let radius = r.w.min(r.h) / 2.0;
            let (cx, cy) = r.center();
            ui.p.circle(cx, cy, radius, p.surface_container_high.fade(0.6));
            for i in 0..60 {
                let angle = i as f32 / 60.0 * TAU;
                let major = i % 5 == 0;
                let (outer, inner) = (radius * 0.92, radius * if major { 0.8 } else { 0.86 });
                let at = |len: f32| (cx + angle.sin() * len, cy - angle.cos() * len);
                let colour = if major { p.on_surface } else { p.outline };
                ui.p.line(at(inner), at(outer), if major { 2.5 } else { 1.0 }, colour);
            }
            let seconds = c.second as f32;
            let minutes = c.minute as f32 + seconds / 60.0;
            let hours = (c.hour % 12) as f32 + minutes / 60.0;
            let hand = |ui: &mut Ui, turn: f32, len: f32, width: f32, colour: Color| {
                let angle = turn * TAU;
                let tip = (cx + angle.sin() * len, cy - angle.cos() * len);
                let tail = (cx - angle.sin() * len * 0.12, cy + angle.cos() * len * 0.12);
                ui.p.line(tail, tip, width, colour);
            };
            hand(ui, hours / 12.0, radius * 0.5, radius * 0.07, p.on_surface);
            hand(
                ui,
                minutes / 60.0,
                radius * 0.75,
                radius * 0.05,
                p.on_surface,
            );
            if widget.shows("seconds") {
                hand(ui, seconds / 60.0, radius * 0.82, radius * 0.02, main);
            }
            ui.p.circle(cx, cy, radius * 0.06, main);
        }
        "stacked" => {
            let line = (r.h / 2.3).min(r.w / 1.6);
            let style = TextStyle::new(line * 0.95)
                .weight(700.0)
                .center()
                .face(&widget.font);
            let top = r.y + (r.h - line * 2.0 - line * 0.3) / 2.0;
            ui.p.text_gradient(
                &c.hour_text(twelve),
                Rect::new(r.x, top, r.w, line),
                style,
                main,
                p.secondary,
            );
            ui.p.text(
                &format!("{:02}", c.minute),
                Rect::new(r.x, top + line, r.w, line),
                style,
                p.on_surface,
            );
            if widget.shows("date") {
                // In the hour's gradient, like the time.
                ui.p.text_gradient(
                    &capitalize(&format_date(c.year, c.month, c.day, "dddd d")),
                    Rect::new(r.x, top + line * 2.0, r.w, line * 0.3),
                    TextStyle::new(line * 0.2).weight(700.0).center(),
                    main,
                    p.secondary,
                );
            }
        }
        _ => {
            let seconds = widget.shows("seconds");
            let size = (r.h * 0.55).min(r.w / if seconds { 4.6 } else { 3.2 });
            let time = if seconds {
                format!("{}:{:02}:{:02}", c.hour_text(twelve), c.minute, c.second)
            } else {
                format!("{}:{:02}", c.hour_text(twelve), c.minute)
            };
            let date = format_date(c.year, c.month, c.day, "dddd, d MMMM");
            let date_h = if widget.shows("date") {
                size * 0.32
            } else {
                0.0
            };
            let top = r.y + (r.h - size * 1.15 - date_h * 1.4) / 2.0;
            ui.p.text_gradient(
                &time,
                Rect::new(r.x, top, r.w, size * 1.15),
                TextStyle::new(size)
                    .weight(650.0)
                    .center()
                    .face(&widget.font),
                main,
                p.secondary,
            );
            if date_h > 0.0 {
                // In the time's gradient.
                ui.p.text_gradient(
                    &capitalize(&date),
                    Rect::new(r.x, top + size * 1.15, r.w, date_h * 1.4),
                    TextStyle::new(date_h).weight(650.0).center(),
                    main,
                    p.secondary,
                );
            }
        }
    }
    None
}
