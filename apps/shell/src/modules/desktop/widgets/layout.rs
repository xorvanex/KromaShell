use kromashell_config::{Config, Side, Widget};
use kromashell_core::geom::Rect;

use super::{GRID, icons::CELL};

/// The key of an arrangement of screens: their logical sizes, main first.
#[must_use]
pub fn screens_key(sizes: &[(f32, f32)]) -> String {
    sizes
        .iter()
        .map(|(w, h)| format!("{}x{}", w.round() as i32, h.round() as i32))
        .collect::<Vec<_>>()
        .join("+")
}

/// The screen sizes a `screens_key` names.
#[must_use]
pub fn key_sizes(key: &str) -> Vec<(f32, f32)> {
    key.split('+')
        .filter_map(|size| {
            let (w, h) = size.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .collect()
}

/// `widgets` laid out for screens of sizes `from`, fitted to screens of
/// sizes `to`: those on a screen that is gone move to the main one, sizes
/// follow the screen's (never under the style's least), and each is moved
/// aside where it would cover another or leave its screen.
#[must_use]
pub fn fit_layout(widgets: &[Widget], from: &[(f32, f32)], to: &[(f32, f32)]) -> Vec<Widget> {
    let mut placed: Vec<Vec<Rect>> = vec![Vec::new(); to.len()];
    let mut out = Vec::with_capacity(widgets.len());
    for widget in widgets {
        let mut w = widget.clone();
        let target = if (w.screen as usize) < to.len() {
            w.screen as usize
        } else {
            0
        };
        let Some(&(tw, th)) = to.get(target) else {
            out.push(w);
            continue;
        };
        let (fw, fh) = from
            .get(w.screen as usize)
            .copied()
            .filter(|(fw, fh)| *fw > 0.0 && *fh > 0.0)
            .unwrap_or((tw, th));
        let ratio = (tw / fw).min(th / fh);
        let (mw, mh) = kromashell_config::widget_min_size(&w.kind, &w.style);
        w.width = (w.width * ratio).max(mw).min(tw * 0.9).max(1.0);
        w.height = (w.height * ratio).max(mh).min(th * 0.9).max(1.0);
        w.minutes_w *= ratio;
        w.minutes_h *= ratio;
        w.screen = target as u32;
        let bounds = Rect::new(0.0, 0.0, tw, th);
        let want = rect_of(&w, bounds, bounds);
        let spot = free_spot(want, bounds, &placed[target]).unwrap_or(want);
        w.x = spot.x / tw;
        w.y = spot.y / th;
        placed[target].push(spot);
        out.push(w);
    }
    out
}

/// Where a widget sits on a screen of `bounds`.
/// Where a widget goes: its place is kept as a fraction of the whole
/// screen (`bounds`), and it is kept inside `safe`, the part of the screen
/// the bar and the frame leave free.
pub fn rect_of(widget: &Widget, bounds: Rect, safe: Rect) -> Rect {
    let w = widget.width.min(safe.w);
    let h = widget.height.min(safe.h);
    let x = (bounds.x + widget.x * bounds.w).clamp(safe.x, (safe.right() - w).max(safe.x));
    let y = (bounds.y + widget.y * bounds.h).clamp(safe.y, (safe.bottom() - h).max(safe.y));
    Rect::new(x, y, w, h)
}

/// The part of the screen `bounds` where widgets can go: without the bar,
/// on whichever edge it is, and the frame on the other edges, with a
/// little room to breathe. Worked out from the settings, so it holds
/// whether or not Windows keeps the reserved work area.
pub fn safe_area(config: &Config, t: &crate::tokens::Tokens, bounds: Rect) -> Rect {
    safe_area_with_bar(config, t, bounds, true)
}

/// Like [`safe_area`], for a screen that shows the bar (`has_bar`) or not:
/// without a bar every edge only keeps the frame's border free.
pub fn safe_area_with_bar(
    config: &Config,
    t: &crate::tokens::Tokens,
    bounds: Rect,
    has_bar: bool,
) -> Rect {
    let border = config.border.thickness;
    let bar = if has_bar && config.bar.persistent {
        crate::modules::bar::width(
            t.bar_inner * config.bar.scale,
            border,
            t.padding.small * config.bar.scale,
        )
    } else {
        border
    };
    let edge = |side: Side| if config.bar.side == side { bar } else { border };
    let gap = t.padding.small;
    let (left, top) = (edge(Side::Left) + gap, edge(Side::Top) + gap);
    let (right, bottom) = (edge(Side::Right) + gap, edge(Side::Bottom) + gap);
    Rect::new(
        bounds.x + left,
        bounds.y + top,
        (bounds.w - left - right).max(1.0),
        (bounds.h - top - bottom).max(1.0),
    )
}

/// Whether `r` comes closer than a small gap to any of `others`: widgets
/// never sit on top of each other.
pub fn overlaps(r: Rect, others: &[Rect]) -> bool {
    let gap = GRID / 2.0;
    others.iter().any(|o| {
        r.x < o.right() + gap
            && r.right() + gap > o.x
            && r.y < o.bottom() + gap
            && r.bottom() + gap > o.y
    })
}

/// The place nearest `want` (same size, inside `bounds`) that touches none
/// of `others`, searched outwards on the grid.
pub fn free_spot(want: Rect, bounds: Rect, others: &[Rect]) -> Option<Rect> {
    let fit = |x: f32, y: f32| {
        Rect::new(
            x.clamp(bounds.x, (bounds.right() - want.w).max(bounds.x)),
            y.clamp(bounds.y, (bounds.bottom() - want.h).max(bounds.y)),
            want.w,
            want.h,
        )
    };
    let first = fit(want.x, want.y);
    if !overlaps(first, others) {
        return Some(first);
    }
    let step = GRID * 2.0;
    let rings = (bounds.w.max(bounds.h) / step).ceil() as i32;
    for k in 1..=rings {
        let mut best: Option<(f32, Rect)> = None;
        for dx in -k..=k {
            for dy in -k..=k {
                if dx.abs() != k && dy.abs() != k {
                    continue;
                }
                let r = fit(want.x + dx as f32 * step, want.y + dy as f32 * step);
                if overlaps(r, others) {
                    continue;
                }
                let d = (r.x - want.x).powi(2) + (r.y - want.y).powi(2);
                if best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, r));
                }
            }
        }
        if let Some((_, r)) = best {
            return Some(r);
        }
    }
    None
}

/// Cells of a `cols`×`rows` icon grid that widgets cover: icons never sit
/// behind a widget. Cells are numbered column by column.
pub fn blocked_cells(
    origin: (f32, f32),
    cols: u32,
    rows: u32,
    widgets: &[Rect],
    cell_size: (f32, f32),
) -> Vec<bool> {
    let mut blocked = vec![false; (cols * rows) as usize];
    let scale = cell_size.0 / CELL.0;
    for c in 0..cols {
        for r in 0..rows {
            let cell = Rect::new(
                origin.0 + c as f32 * cell_size.0,
                origin.1 + r as f32 * cell_size.1,
                cell_size.0,
                cell_size.1,
            )
            .inset(6.0 * scale);
            blocked[(c * rows + r) as usize] = widgets.iter().any(|w| {
                cell.x < w.right()
                    && cell.right() > w.x
                    && cell.y < w.bottom()
                    && cell.bottom() > w.y
            });
        }
    }
    blocked
}

/// The free cell nearest `want` (column, row), if any.
pub fn nearest_free(want: (u32, u32), rows: u32, free: &[bool]) -> Option<(u32, u32)> {
    (0..free.len() as u32)
        .filter(|&n| free[n as usize])
        .map(|n| (n / rows, n % rows))
        .min_by_key(|&(c, r)| {
            let dc = i64::from(c) - i64::from(want.0);
            let dr = i64::from(r) - i64::from(want.1);
            // Prefer staying in the same column, as a list would.
            dc * dc * 4 + dr * dr
        })
}

/// Where each icon goes: its saved cell when free; else, if it had one,
/// the free cell nearest it (a widget took its place); else the first free
/// cell, column by column as Windows fills them.
pub fn place_icons(
    cols: u32,
    rows: u32,
    blocked: &[bool],
    saved: &[Option<(u32, u32)>],
) -> Vec<Option<(u32, u32)>> {
    let mut free: Vec<bool> = blocked.iter().map(|b| !b).collect();
    let mut cells: Vec<Option<(u32, u32)>> = vec![None; saved.len()];
    let fits = |c: u32, r: u32| c < cols && r < rows;
    for (i, cell) in saved.iter().enumerate() {
        if let Some((c, r)) = *cell
            && fits(c, r)
            && free[(c * rows + r) as usize]
        {
            free[(c * rows + r) as usize] = false;
            cells[i] = Some((c, r));
        }
    }
    for (i, cell) in saved.iter().enumerate() {
        if cells[i].is_some() {
            continue;
        }
        let spot = match *cell {
            Some((c, r)) => nearest_free((c.min(cols - 1), r.min(rows - 1)), rows, &free),
            None => (0..free.len() as u32)
                .find(|&n| free[n as usize])
                .map(|n| (n / rows, n % rows)),
        };
        if let Some((c, r)) = spot {
            free[(c * rows + r) as usize] = false;
            cells[i] = Some((c, r));
        }
    }
    cells
}
