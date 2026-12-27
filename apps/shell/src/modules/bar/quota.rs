use kromashell_core::geom::Rect;

use crate::{
    icons,
    layout::{self, Item, Justify},
    render::paint::TextStyle,
    ui::Ui,
};

use super::{Along, accents};

const QUOTA_LINE: f32 = 3.0;
const QUOTA_SLACK: f32 = 8.0;

pub(super) fn quota_style(t: &crate::tokens::Tokens) -> TextStyle {
    TextStyle::new(t.font.small * 0.85).weight(700.0).center()
}

pub(super) fn quota_text_line(t: &crate::tokens::Tokens) -> f32 {
    t.font.small * 1.3
}

pub(super) fn quota_label(name: &str, percent: &str) -> String {
    format!("{name} {percent}")
}

pub(super) fn quota_items(t: &crate::tokens::Tokens, vertical: bool, widths: &[f32]) -> Vec<Item> {
    let stacked = quota_text_line(t) * 2.0 + QUOTA_LINE;
    std::iter::once(t.icon.small)
        .chain(
            widths
                .iter()
                .map(|&w| if vertical { stacked } else { w + QUOTA_SLACK }),
        )
        .map(Item::fixed)
        .collect()
}

pub(super) fn quota_length(t: &crate::tokens::Tokens, vertical: bool, widths: &[f32]) -> f32 {
    if widths.is_empty() {
        return 0.0;
    }
    layout::needed(&quota_items(t, vertical, widths), t.spacing.small) + t.padding.small * 2.0
}

/// Claude Code's plan quota: its icon, then each window's name and percent
/// (`7d 27%` along a top or bottom bar, stacked on a side bar) over a thin
/// line filled as far as the window is used.
pub(super) fn claude_quota(
    ui: &mut Ui,
    rect: Rect,
    quota: &[(&str, String, f32)],
    widths: &[f32],
    along: Along,
) {
    let t = *ui.t;
    let pal = *ui.pal;
    let (a, _) = accents(ui);
    let vertical = along == Along::Vertical;
    let style = quota_style(&t);
    let line = quota_text_line(&t);
    let (start, length) = along.span(rect);
    let slots = layout::flex(
        &quota_items(&t, vertical, widths),
        start + t.padding.small,
        length - t.padding.small * 2.0,
        t.spacing.small,
        Justify::Start,
    );
    let mut cells = slots
        .into_iter()
        .flatten()
        .map(|slot| along.rect(slot, along.cross(rect)));
    if let Some(icon) = cells.next() {
        let (cx, cy) = icon.center();
        ui.p.icon(icons::TERMINAL, cx, cy, t.icon.small, 1.0, a);
    }
    for (cell, (name, percent, used)) in cells.zip(quota) {
        let words = if vertical {
            vec![
                (name.to_string(), pal.on_surface_variant),
                (percent.clone(), pal.on_surface),
            ]
        } else {
            vec![(quota_label(name, percent), pal.on_surface)]
        };
        let below = line * words.len() as f32;
        let top = cell.center().1 - (below + QUOTA_LINE) / 2.0;
        for (n, (text, colour)) in words.iter().enumerate() {
            let at = Rect::new(cell.x, top + line * n as f32, cell.w, line);
            ui.p.text(text, at, style, *colour);
        }
        let w = if vertical {
            cell.w * 0.6
        } else {
            cell.w - QUOTA_SLACK
        };
        let track = Rect::new(cell.center().0 - w / 2.0, top + below, w, QUOTA_LINE);
        ui.p.rect(track, QUOTA_LINE / 2.0, pal.on_surface.with_alpha(0.12));
        ui.p.rect(
            Rect::new(track.x, track.y, w * used, QUOTA_LINE),
            QUOTA_LINE / 2.0,
            pal.primary,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens() -> crate::tokens::Tokens {
        crate::tokens::Tokens::new(&kromashell_config::Config::default())
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn the_claude_quota_label_is_the_window_then_its_percent() {
        assert_eq!(quota_label("7d", "27%"), "7d 27%");
        assert_eq!(quota_label("5h", "100%"), "5h 100%");
    }

    #[test]
    fn the_claude_quota_takes_no_room_without_a_window() {
        let t = tokens();
        assert_eq!(quota_length(&t, false, &[]), 0.0);
        assert_eq!(quota_length(&t, true, &[]), 0.0);
    }

    #[test]
    fn the_claude_quota_has_its_icon_then_each_window_along_a_top_bar() {
        let t = tokens();
        let (pad, gap) = (t.padding.small, t.spacing.small);
        let one = quota_length(&t, false, &[40.0]);
        assert!(close(
            one,
            pad * 2.0 + t.icon.small + gap + 40.0 + QUOTA_SLACK
        ));
        let two = quota_length(&t, false, &[40.0, 30.0]);
        assert!(close(two, one + gap + 30.0 + QUOTA_SLACK));
    }

    #[test]
    fn the_claude_quota_stacks_each_window_on_a_side_bar() {
        let t = tokens();
        let (pad, gap) = (t.padding.small, t.spacing.small);
        let stacked = quota_text_line(&t) * 2.0 + QUOTA_LINE;
        let one = quota_length(&t, true, &[40.0]);
        assert!(close(one, pad * 2.0 + t.icon.small + gap + stacked));
        assert_eq!(quota_length(&t, true, &[90.0]), one);
        let two = quota_length(&t, true, &[40.0, 90.0]);
        assert!(close(two, one + gap + stacked));
    }

    #[test]
    fn the_claude_quota_pieces_end_where_its_length_does() {
        let t = tokens();
        let pad = t.padding.small;
        for vertical in [false, true] {
            let widths = [42.0, 51.5];
            let length = quota_length(&t, vertical, &widths);
            let slots = layout::flex(
                &quota_items(&t, vertical, &widths),
                10.0 + pad,
                length - pad * 2.0,
                t.spacing.small,
                Justify::Start,
            );
            let ends: Vec<f32> = slots.iter().flatten().map(|(at, len)| at + len).collect();
            assert_eq!(ends.len(), 3);
            assert!(close(ends[2] + pad, 10.0 + length));
        }
    }
}
