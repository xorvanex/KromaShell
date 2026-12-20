use kromashell_config::Widget;
use kromashell_core::geom::Rect;
use kromashell_theme::Color;

use crate::{
    actions::{Action, Desk},
    icons,
    render::paint::TextStyle,
    strings::text,
    ui::Ui,
};

use super::{DeskView, common::accent};

// ---- notes ---------------------------------------------------------------

/// Notes in their style: paper (a band and the text), list (a ruled card
/// with a title and dotted items), sticky (a sticky note held by tape) or
/// terminal (a prompt in monospace). A click starts writing.
/// Width of a kept note's card in a notes widget's strip, and the gap
/// between cards.
pub const NOTE_CHIP: f32 = 104.0;
pub const NOTE_GAP: f32 = 6.0;
/// Height of that strip, with its divider.
const NOTE_STRIP: f32 = 40.0;

pub(super) fn notes(
    ui: &mut Ui,
    widget: &Widget,
    card: Rect,
    r: Rect,
    index: usize,
    view: DeskView,
) {
    let writing = view.note == Some(index);
    if !view.editing {
        ui.click(card, Action::Desk(Desk::WriteNote(index)));
    }
    // Below the note: the other kept notes, to open one, and a new one.
    let strip = (!view.editing && r.h > 110.0)
        .then(|| Rect::new(r.x, r.bottom() - NOTE_STRIP + 8.0, r.w, NOTE_STRIP - 8.0));
    let r = if strip.is_some() {
        Rect::new(r.x, r.y, r.w, r.h - NOTE_STRIP)
    } else {
        r
    };
    let empty = widget.text.is_empty() && !writing;
    let mut shown = widget.text.clone();
    if writing && view.caret {
        shown.push('▏');
    }
    match widget.style.as_str() {
        "list" => notes_list(ui, widget, card, r, &shown, empty),
        "sticky" => notes_sticky(ui, widget, card, r, &shown, empty),
        "terminal" => notes_terminal(ui, widget, r, &shown, empty),
        _ => notes_paper(ui, widget, r, &shown, empty),
    }
    if let Some(strip) = strip {
        note_strip(ui, widget, strip, index);
    }
}

/// The strip of kept notes under a note: a button for a new note, then
/// the others as cards that scroll sideways (the wheel). A card opens its
/// note here; its × deletes it for good.
fn note_strip(ui: &mut Ui, widget: &Widget, strip: Rect, index: usize) {
    let light = matches!(widget.style.as_str(), "list" | "sticky");
    let ink = if light {
        Color::rgba(0.22, 0.17, 0.12, 1.0)
    } else {
        ui.pal.on_surface
    };
    let (main, _, _) = accent(ui, widget);
    let h = strip.h;
    let radius = h * 0.3;
    ui.p.rect(
        Rect::new(strip.x, strip.y - 5.0, strip.w, 1.0),
        0.5,
        ink.with_alpha(0.12),
    );
    ui.scroll(strip, Action::Desk(Desk::ScrollNotes(index, 0)));
    let plus = Rect::new(strip.x, strip.y, h, h);
    ui.p.rect(plus, radius, main.with_alpha(0.2));
    ui.button(plus, radius, ink, Action::Desk(Desk::NewNote(index)));
    let (px, py) = plus.center();
    ui.p.icon(
        icons::ADD,
        px,
        py,
        h * 0.6,
        0.0,
        if light { ink } else { main },
    );
    let lane = Rect::new(
        plus.right() + NOTE_GAP,
        strip.y,
        strip.right() - plus.right() - NOTE_GAP,
        h,
    );
    let others: Vec<&crate::notes::Note> = ui
        .state
        .notes
        .list
        .iter()
        .filter(|n| n.id != widget.note)
        .collect();
    if others.is_empty() {
        ui.p.text(
            crate::strings::word("notes_none"),
            lane,
            TextStyle::new(h * 0.36),
            ink.with_alpha(0.45),
        );
        return;
    }
    let total = others.len() as f32 * (NOTE_CHIP + NOTE_GAP) - NOTE_GAP;
    let reach = (total - lane.w).max(0.0);
    let offset = ui
        .state
        .notes
        .scroll
        .get(&index)
        .copied()
        .unwrap_or(0.0)
        .min(reach);
    ui.p.clip(lane);
    for (k, note) in others.iter().enumerate() {
        let chip = Rect::new(
            lane.x + k as f32 * (NOTE_CHIP + NOTE_GAP) - offset,
            lane.y,
            NOTE_CHIP,
            h,
        );
        let left = chip.x.max(lane.x);
        let right = chip.right().min(lane.right());
        if right <= left {
            continue;
        }
        let shown = Rect::new(left, chip.y, right - left, h);
        let hovered = ui.hovered(shown);
        ui.p.rect(
            chip,
            radius,
            ink.with_alpha(if hovered { 0.14 } else { 0.08 }),
        );
        ui.click(shown, Action::Desk(Desk::OpenNote(index, note.id)));
        let room = if hovered { h * 0.75 } else { h * 0.3 };
        ui.p.text(
            &crate::notes::title(&note.text),
            Rect::new(chip.x + h * 0.3, chip.y, chip.w - h * 0.3 - room, h),
            TextStyle::new(h * 0.36).weight(500.0),
            ink.with_alpha(0.85),
        );
        if hovered {
            let side = h * 0.5;
            let close = Rect::new(
                chip.right() - side - h * 0.2,
                chip.y + (h - side) / 2.0,
                side,
                side,
            );
            if close.x >= lane.x && close.right() <= lane.right() {
                ui.icon_button(
                    close,
                    icons::CLOSE,
                    side * 0.75,
                    0.0,
                    None,
                    ink,
                    Action::Desk(Desk::DeleteNote(note.id)),
                );
            }
        }
    }
    ui.p.unclip();
    // Hints that there is more to either side.
    let fade = ink.with_alpha(0.5);
    if offset > 0.5 {
        ui.p.icon(
            icons::CHEVRON_LEFT,
            lane.x + 6.0,
            lane.y + h / 2.0,
            h * 0.5,
            0.0,
            fade,
        );
    }
    if offset < reach - 0.5 {
        ui.p.icon(
            icons::CHEVRON_RIGHT,
            lane.right() - 6.0,
            lane.y + h / 2.0,
            h * 0.5,
            0.0,
            fade,
        );
    }
}

/// The note's own font, or `fallback` when none was chosen.
fn note_face<'a>(widget: &'a Widget, fallback: &'a str) -> &'a str {
    if widget.font.is_empty() {
        fallback
    } else {
        &widget.font
    }
}

fn notes_paper(ui: &mut Ui, widget: &Widget, r: Rect, shown: &str, empty: bool) {
    let t = *ui.t;
    let p = *ui.pal;
    let (main, _, _) = accent(ui, widget);
    // A coloured band on top, like a sticky note's.
    ui.p.rect(Rect::new(r.x, r.y, r.w.min(48.0), 4.0), 2.0, main);
    let area = Rect::new(r.x, r.y + t.spacing.medium, r.w, r.h - t.spacing.medium);
    let style = TextStyle::new(t.font.normal * 1.1)
        .wrap()
        .face(&widget.font);
    if empty {
        ui.p.text(
            text().notes_hint,
            area,
            style,
            p.on_surface_variant.with_alpha(0.7),
        );
    } else {
        ui.p.text(shown, area, style, p.on_surface);
    }
}

/// List: a cream card, the first line as its title and the rest as items
/// on ruled lines, each with a dot.
fn notes_list(ui: &mut Ui, widget: &Widget, card: Rect, r: Rect, shown: &str, empty: bool) {
    let t = *ui.t;
    let (main, _, _) = accent(ui, widget);
    let radius = t.rounding.extra_large;
    let paper = Color::rgba(0.995, 0.965, 0.885, 0.97);
    let ink = Color::rgba(0.33, 0.23, 0.15, 1.0);
    ui.p.glow(card, radius, Color::rgba(0.0, 0.0, 0.0, 0.3), 10.0);
    ui.p.rect(card, radius, paper);
    let face = note_face(widget, "Ink Free");
    let title_style = TextStyle::new(t.font.normal * 1.3).weight(700.0).face(face);
    let item_style = TextStyle::new(t.font.normal * 1.12)
        .weight(500.0)
        .face(face);
    let rule = ink.with_alpha(0.12);
    let mut lines = shown.lines();
    let title = if empty {
        text().notes_hint.to_string()
    } else {
        lines.next().unwrap_or_default().to_string()
    };
    let title_h = t.font.normal * 1.3 * 1.6;
    ui.p.text(
        &title,
        Rect::new(r.x, r.y, r.w, title_h),
        title_style,
        if empty {
            ink.with_alpha(0.5)
        } else {
            ink.mix(main, 0.3)
        },
    );
    let mut y = r.y + title_h;
    ui.p.line((card.x, y), (card.right(), y), 1.0, rule);
    let lh = t.font.normal * 1.12 * 1.7;
    // The rest: the items, then empty ruled lines down the card.
    let mut items = lines.map(|l| {
        let l = l.trim_start();
        let bare = l
            .strip_prefix("- ")
            .or_else(|| l.strip_prefix("* "))
            .or_else(|| l.strip_prefix("• "))
            .or_else(|| l.strip_prefix("· "))
            .unwrap_or(l);
        if bare.is_empty() {
            String::new()
        } else {
            format!("· {bare}")
        }
    });
    while y + lh <= r.bottom() + t.padding.large * 0.5 {
        if let Some(item) = items.next() {
            ui.p.text(&item, Rect::new(r.x, y, r.w, lh), item_style, ink);
        }
        y += lh;
        ui.p.line((card.x, y), (card.right(), y), 1.0, rule);
    }
}

/// Sticky: a sticky note in the widget's colour, a little askew, held by a
/// strip of tape, with the text in a hand.
fn notes_sticky(ui: &mut Ui, widget: &Widget, card: Rect, r: Rect, shown: &str, empty: bool) {
    let t = *ui.t;
    let (main, _, _) = accent(ui, widget);
    let paper = main
        .mix(Color::rgba(1.0, 0.98, 0.9, 1.0), 0.55)
        .with_alpha(1.0);
    let ink = Color::rgba(0.12, 0.1, 0.08, 0.9);
    let (cx, cy) = card.center();
    let face = note_face(widget, "Ink Free").to_string();
    let hint = text().notes_hint;
    ui.p.rotated(-2.0, cx, cy, |painter| {
        painter.glow(
            Rect::new(card.x + 6.0, card.y + 10.0, card.w - 12.0, card.h - 8.0),
            6.0,
            Color::rgba(0.0, 0.0, 0.0, 0.4),
            12.0,
        );
        painter.rect(card, 6.0, paper);
        // A darker fold towards the foot.
        painter.rect_vgradient(
            Rect::new(card.x, card.bottom() - card.h * 0.3, card.w, card.h * 0.3),
            6.0,
            Color::rgba(0.0, 0.0, 0.0, 0.0),
            Color::rgba(0.0, 0.0, 0.0, 0.08),
        );
        // The tape.
        let tape = Rect::new(cx - 38.0, card.y - 9.0, 76.0, 20.0);
        painter.rect(tape, 2.0, Color::rgba(1.0, 1.0, 1.0, 0.45));
        painter.rect(tape.inset(1.0), 2.0, Color::rgba(0.9, 0.9, 0.85, 0.2));
        let area = Rect::new(r.x, r.y + t.spacing.medium, r.w, r.h - t.spacing.medium);
        let style = TextStyle::new(t.font.normal * 1.25)
            .weight(500.0)
            .face(&face)
            .wrap();
        if empty {
            painter.text(hint, area, style, ink.with_alpha(0.45));
        } else {
            painter.text(shown, area, style, ink);
        }
    });
}

/// Terminal: a title bar with three lights and each line after a prompt,
/// in monospace.
fn notes_terminal(ui: &mut Ui, widget: &Widget, r: Rect, shown: &str, empty: bool) {
    let t = *ui.t;
    let p = *ui.pal;
    let (main, _, _) = accent(ui, widget);
    let dot = 5.0;
    let bar_cy = r.y + dot + 1.0;
    for (k, c) in [
        Color::rgba(1.0, 0.37, 0.34, 1.0),
        Color::rgba(1.0, 0.74, 0.18, 1.0),
        Color::rgba(0.16, 0.78, 0.25, 1.0),
    ]
    .into_iter()
    .enumerate()
    {
        ui.p.circle(r.x + dot + k as f32 * (dot * 2.0 + 6.0), bar_cy, dot, c);
    }
    let small = TextStyle::new(t.font.smaller).mono().face(&widget.font);
    let label = "notes.txt";
    let (lw, _) = ui.p.measure(label, small);
    ui.p.text(
        label,
        Rect::new(
            r.x + (r.w - lw) / 2.0,
            bar_cy - t.font.smaller * 0.7,
            lw,
            t.font.smaller * 1.4,
        ),
        small,
        p.on_surface_variant,
    );
    let style = TextStyle::new(t.font.normal).mono().face(&widget.font);
    let lh = t.font.normal * 1.6;
    let (pw, _) = ui.p.measure("> ", style);
    let mut y = r.y + dot * 2.0 + t.spacing.medium;
    let lines: Vec<String> = if empty {
        vec![String::new()]
    } else {
        shown
            .replace('▏', "█")
            .lines()
            .map(str::to_string)
            .collect()
    };
    for line in &lines {
        if y + lh > r.bottom() + 2.0 {
            break;
        }
        ui.p.text(">", Rect::new(r.x, y, pw, lh), style.weight(700.0), main);
        if empty {
            ui.p.text(
                text().notes_hint,
                Rect::new(r.x + pw, y, r.w - pw, lh),
                style,
                p.on_surface_variant.with_alpha(0.6),
            );
        } else {
            ui.p.text(
                line,
                Rect::new(r.x + pw, y, r.w - pw, lh),
                style,
                p.on_surface,
            );
        }
        y += lh;
    }
}
