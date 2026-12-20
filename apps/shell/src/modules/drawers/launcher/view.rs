use std::path::PathBuf;

use kromashell_core::{geom::Rect, sdf::Blob};

use crate::modules::gallery;
use crate::{
    actions::Action,
    icons,
    render::paint::TextStyle,
    state,
    strings::text,
    ui::{Ctx, Ui},
};

use super::{
    CATEGORY_COLUMNS, GRID_COLUMNS, GRID_ROWS, Item, Kind, LauncherState, Row, STATUS_SHOWN,
    Status, View, commands::ENDING, info::app_info_panel,
};

/// Sizes shared by `size`, `backdrop` and `draw`.
pub(super) struct Metrics {
    pub(super) d: f32,
    width: f32,
    height: f32,
    pub(super) pad: f32,
    search: f32,
    pub(super) title: f32,
    pub(super) cell_h: f32,
    pub(super) icon: f32,
    tile_h: f32,
    pub(super) gap: f32,
    strip: f32,
    row: f32,
    header: f32,
}

fn metrics(ui: &Ctx) -> Metrics {
    let d = ui.t.bar_inner / 44.0;
    let pad = 22.0 * d;
    let search = 42.0 * d;
    let title = 34.0 * d;
    let cell_h = 84.0 * d;
    let tile_h = 118.0 * d;
    let gap = 10.0 * d;
    let strip = 60.0 * d;
    let width = 640.0 * d;
    let height = pad
        + search
        + 8.0 * d
        + title
        + cell_h * GRID_ROWS as f32
        + 6.0 * d
        + title
        + tile_h * 2.0
        + gap
        + pad
        + strip;
    Metrics {
        d,
        width,
        height,
        pad,
        search,
        title,
        cell_h,
        icon: 36.0 * d,
        tile_h,
        gap,
        strip,
        row: 44.0 * d,
        header: 28.0 * d,
    }
}

/// The same size whatever is shown, so the drawer never jumps.
pub fn size(ui: &Ctx, launcher: &LauncherState) -> (f32, f32) {
    let m = metrics(ui);
    if launcher.in_gallery() {
        // The cards under the search field.
        let height = m.pad + gallery::height(m.d) + m.search + m.pad + m.strip;
        return (m.width, height);
    }
    (m.width, m.height)
}

/// Over the glass (drawn by the surface shader), which keeps one tone
/// throughout: a hairline above the bottom strip.
pub fn backdrop(ui: &mut Ui, blob: Blob, content: Rect) {
    let pal = *ui.pal;
    let m = metrics(&ui.ctx());
    let strip_y = content.bottom() - m.strip;
    if strip_y > blob.rect.y {
        ui.p.rect(
            Rect::new(blob.rect.x, strip_y, blob.rect.w, 1.0),
            0.0,
            pal.outline_variant.fade(0.5),
        );
    }
}

pub fn draw(ui: &mut Ui, rect: Rect, launcher: &LauncherState) {
    let ctx = ui.ctx();
    let m = metrics(&ctx);
    let inner = Rect::new(
        rect.x + m.pad,
        rect.y + m.pad,
        rect.w - m.pad * 2.0,
        rect.h - m.pad - m.strip,
    );
    let wallpaper_gallery = launcher.in_gallery();
    let search = Rect::new(inner.x, inner.y, inner.w, m.search);
    search_field(ui, search, launcher);
    let body = if wallpaper_gallery {
        let top = search.bottom();
        Rect::new(inner.x, top, inner.w, inner.bottom() - m.pad - top)
    } else {
        Rect::new(
            inner.x,
            search.bottom() + 8.0 * m.d,
            inner.w,
            inner.bottom() - search.bottom() - 8.0 * m.d - m.pad,
        )
    };
    if wallpaper_gallery && let Some(gallery) = &launcher.gallery {
        gallery::draw(ui, body, m.d, launcher, gallery);
    } else if !launcher.home {
        results(ui, body, &m, launcher);
    } else {
        match launcher.view {
            View::Categories => {
                let pinned_h = m.title + m.cell_h * GRID_ROWS as f32;
                pinned(
                    ui,
                    Rect::new(body.x, body.y, body.w, pinned_h),
                    &m,
                    launcher,
                );
                let rest = Rect::new(
                    body.x,
                    body.y + pinned_h + 6.0 * m.d,
                    body.w,
                    body.h - pinned_h - 6.0 * m.d,
                );
                category_tiles(ui, rest, &m, launcher);
            }
            View::Category(index) => category_view(ui, body, &m, launcher, index),
            View::List => list_view(ui, body, &m, launcher),
        }
    }
    strip(
        ui,
        Rect::new(
            rect.x + m.pad,
            rect.bottom() - m.strip,
            rect.w - m.pad * 2.0,
            m.strip,
        ),
        &m,
    );
    status(
        ui,
        Rect::new(inner.x, rect.bottom() - m.strip - m.pad, inner.w, m.pad),
        &m,
        launcher,
    );
}

/// The last command's status, a pill over the bottom of the launcher: a
/// spinner while it works, then a tick (or a warning) that fades.
fn status(ui: &mut Ui, area: Rect, m: &Metrics, launcher: &LauncherState) {
    let Some((status, since)) = &launcher.status else {
        return;
    };
    let t = *ui.t;
    let pal = *ui.pal;
    let age = ui.now.saturating_duration_since(*since).as_secs_f32();
    let (label, glyph, colour) = match status {
        Status::Working(label) => (label, None, pal.primary),
        Status::Done(label) => (label, Some(icons::CHECK), pal.primary),
        Status::Failed(label) => (label, Some(icons::ERROR), pal.error),
    };
    let shown = STATUS_SHOWN.as_secs_f32();
    let fade = if glyph.is_some() {
        (1.0 - (age - shown) / 0.3).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let appear = (age / 0.18).clamp(0.0, 1.0);
    let alpha = fade * appear;
    if alpha <= 0.0 {
        return;
    }
    let style = TextStyle::new(t.font.small).weight(600.0);
    let (tw, _) = ui.p.measure(label, style);
    let h = 30.0 * m.d;
    let w = tw + h + 26.0 * m.d;
    let pill = Rect::new(
        area.x + (area.w - w) / 2.0,
        area.y + (area.h - h) / 2.0 + (1.0 - appear) * 6.0,
        w,
        h,
    );
    let before = ui.p.opacity;
    ui.p.opacity = before * alpha;
    ui.p.glow(pill, h / 2.0, pal.shadow.with_alpha(0.35), 10.0);
    ui.p.rect(pill, h / 2.0, pal.surface_container_high);
    ui.p.outline(pill, h / 2.0, 1.0, colour.with_alpha(0.45));
    let (icx, cy) = (pill.x + h * 0.62, pill.y + h / 2.0);
    match glyph {
        Some(glyph) => ui.p.icon(glyph, icx, cy, h * 0.55, 1.0, colour),
        None => {
            // A spinner: an arc going round.
            let turn = age * std::f32::consts::TAU * 1.2;
            ui.p.arc(icx, cy, h * 0.22, turn, 4.2, 2.2 * m.d, colour);
        }
    }
    ui.p.text(
        label,
        Rect::new(pill.x + h * 1.05, pill.y, tw + 8.0, h),
        style,
        pal.on_surface,
    );
    ui.p.opacity = before;
}

fn title(ui: &mut Ui, rect: Rect, text: &str) {
    let t = *ui.t;
    let pal = *ui.pal;
    ui.p.text(
        text,
        rect,
        TextStyle::new(t.font.smaller).weight(700.0),
        pal.on_surface,
    );
}

/// A title (with an icon, if any) after a "‹" button that goes back to
/// the categories.
fn back_title(ui: &mut Ui, rect: Rect, m: &Metrics, text: &str, glyph: Option<char>) {
    let t = *ui.t;
    let pal = *ui.pal;
    let side = rect.h;
    let back = Rect::new(rect.x - 6.0 * m.d, rect.y, side, side);
    ui.button(
        back,
        t.rounding.small,
        pal.on_surface,
        Action::LauncherView(View::Categories),
    );
    ui.p.icon(
        icons::CHEVRON_LEFT,
        back.center().0,
        back.center().1,
        side * 0.7,
        0.0,
        pal.on_surface,
    );
    let mut x = back.right();
    if let Some(glyph) = glyph {
        ui.p.icon(
            glyph,
            x + side * 0.4,
            rect.y + rect.h / 2.0,
            side * 0.62,
            1.0,
            pal.primary,
        );
        x += side * 0.9;
    }
    title(ui, Rect::new(x, rect.y, rect.right() - x, rect.h), text);
}

/// An app's icon (or the item's glyph) centred in `rect`.
pub(super) fn item_icon(ui: &mut Ui, item: &Item, rect: Rect) {
    let pal = *ui.pal;
    if let Kind::App(id) = &item.kind
        && let Some(image) = ui.state.icons.get(id)
    {
        ui.p.image_fit(state::image_key(id), &image, rect);
        return;
    }
    let (cx, cy) = rect.center();
    ui.p.icon(item.glyph, cx, cy, rect.w * 0.8, 1.0, pal.primary);
}

/// What clicking an item does.
pub(super) fn item_action(item: &Item, index: usize) -> Action {
    match &item.kind {
        Kind::App(id) => Action::LauncherApp(id.clone()),
        _ => Action::LauncherRun(index),
    }
}

/// An app as a large icon over its name (up to two lines).
pub(super) fn app_cell(
    ui: &mut Ui,
    cell: Rect,
    m: &Metrics,
    item: &Item,
    action: Action,
    selected: bool,
) {
    let t = *ui.t;
    let pal = *ui.pal;
    let hovered = ui.hovered(cell);
    if selected {
        ui.p.rect(cell, t.rounding.small, pal.primary.with_alpha(0.16));
    } else if hovered {
        ui.p.rect(cell, t.rounding.small, pal.on_surface.with_alpha(0.07));
    }
    ui.click(cell, action);
    let icon = Rect::new(
        cell.x + (cell.w - m.icon) / 2.0,
        cell.y + 8.0 * m.d,
        m.icon,
        m.icon,
    );
    item_icon(ui, item, icon);
    ui.p.text(
        &item.title,
        Rect::new(
            cell.x + 2.0,
            icon.bottom() + 5.0 * m.d,
            cell.w - 4.0,
            t.font.small * 2.6,
        ),
        TextStyle::new(t.font.small).center().wrap(),
        pal.on_surface,
    );
}

/// The pinned apps, two rows.
fn pinned(ui: &mut Ui, area: Rect, m: &Metrics, launcher: &LauncherState) {
    let s = text();
    title(ui, Rect::new(area.x, area.y, area.w, m.title), s.pinned);
    let top = area.y + m.title;
    let cell_w = area.w / GRID_COLUMNS as f32;
    for (index, item) in launcher.pinned.iter().enumerate() {
        let cell = Rect::new(
            area.x + (index % GRID_COLUMNS) as f32 * cell_w,
            top + (index / GRID_COLUMNS) as f32 * m.cell_h,
            cell_w,
            m.cell_h,
        )
        .inset(2.0 * m.d);
        let selected = index == launcher.selected;
        app_cell(ui, cell, m, item, item_action(item, index), selected);
    }
}

/// "All" with the view switch on the right, and the category tiles.
fn category_tiles(ui: &mut Ui, area: Rect, m: &Metrics, launcher: &LauncherState) {
    let t = *ui.t;
    let pal = *ui.pal;
    let s = text();
    let head = Rect::new(area.x, area.y, area.w, m.title);
    title(ui, head, s.everything);
    // The switch: a pill with the A–Z list.
    let style = TextStyle::new(t.font.small).weight(600.0);
    let (w, _) = ui.p.measure(s.view_list, style);
    let pill_w = w + t.icon.small + 22.0 * m.d;
    let pill = Rect::new(
        head.right() - pill_w,
        head.y + head.h * 0.14,
        pill_w,
        head.h * 0.72,
    );
    ui.p.rect(
        pill,
        t.rounding.small,
        pal.surface_container_highest.fade(0.6),
    );
    ui.button(
        pill,
        t.rounding.small,
        pal.on_surface,
        Action::LauncherView(View::List),
    );
    ui.p.icon(
        icons::SORT_BY_ALPHA,
        pill.x + 8.0 * m.d + t.icon.small / 2.0,
        pill.center().1,
        t.icon.small * 0.9,
        0.0,
        pal.primary,
    );
    ui.p.text(
        s.view_list,
        Rect::new(pill.x + 12.0 * m.d + t.icon.small, pill.y, w + 4.0, pill.h),
        style,
        pal.on_surface,
    );

    let top = head.bottom();
    let columns = 4;
    let tile_w = (area.w - m.gap * (columns as f32 - 1.0)) / columns as f32;
    for (index, (category, items)) in launcher.categories.iter().enumerate().take(8) {
        let tile = Rect::new(
            area.x + (index % columns) as f32 * (tile_w + m.gap),
            top + (index / columns) as f32 * (m.tile_h + m.gap),
            tile_w,
            m.tile_h,
        );
        let hovered = ui.hovered(tile);
        ui.p.rect(
            tile,
            t.rounding.medium,
            pal.surface_container_highest
                .fade(if hovered { 0.75 } else { 0.5 }),
        );
        ui.click(tile, Action::LauncherView(View::Category(index)));
        // Up to four app icons, two by two; the fourth spot counts the
        // rest when there are more.
        let label_h = t.font.small * 1.9;
        let grid = Rect::new(
            tile.x + tile.w * 0.18,
            tile.y + 10.0 * m.d,
            tile.w * 0.64,
            tile.h - label_h - 14.0 * m.d,
        );
        let side = (grid.w / 2.0).min(grid.h / 2.0);
        let icon = side * 0.62;
        let more = items.len() > 4;
        for (k, item) in items.iter().take(if more { 3 } else { 4 }).enumerate() {
            let cx = grid.x + grid.w / 4.0 + (k % 2) as f32 * grid.w / 2.0;
            let cy = grid.y + side / 2.0 + (k / 2) as f32 * side;
            item_icon(
                ui,
                item,
                Rect::new(cx - icon / 2.0, cy - icon / 2.0, icon, icon),
            );
        }
        if more {
            let cx = grid.x + grid.w * 0.75;
            let cy = grid.y + side * 1.5;
            // Wide enough for "+12".
            let w = icon * 1.3;
            let r = Rect::new(cx - w / 2.0, cy - icon / 2.0, w, icon);
            ui.p.rect(r, t.rounding.small, pal.primary.with_alpha(0.18));
            ui.p.text(
                &format!("+{}", items.len() - 3),
                r,
                TextStyle::new(t.font.small * 0.9).weight(700.0).center(),
                pal.primary,
            );
        }
        ui.p.text(
            category.label(),
            Rect::new(
                tile.x + 6.0,
                tile.bottom() - label_h - 4.0 * m.d,
                tile.w - 12.0,
                label_h,
            ),
            TextStyle::new(t.font.small).weight(600.0).center(),
            pal.on_surface,
        );
    }
}

/// One category's apps as a scrolling grid.
fn category_view(ui: &mut Ui, area: Rect, m: &Metrics, launcher: &LauncherState, index: usize) {
    let t = *ui.t;
    let pal = *ui.pal;
    let s = text();
    let Some((category, items)) = launcher.categories.get(index) else {
        return;
    };
    let head = Rect::new(area.x, area.y, area.w, m.title);
    back_title(ui, head, m, category.label(), Some(category.glyph()));
    let count = s.apps_count.replace("{}", &items.len().to_string());
    ui.p.text(
        &count,
        Rect::new(head.right() - 120.0 * m.d, head.y, 120.0 * m.d, head.h),
        TextStyle::new(t.font.small),
        pal.on_surface_variant,
    );
    let grid = Rect::new(area.x, head.bottom(), area.w, area.bottom() - head.bottom());
    ui.scroll(grid, Action::LauncherListScroll(0));
    let cell_w = grid.w / CATEGORY_COLUMNS as f32;
    let rows = ((grid.h / m.cell_h).floor() as usize).max(1);
    let first = launcher.list_first * CATEGORY_COLUMNS;
    for (k, item) in items
        .iter()
        .enumerate()
        .skip(first)
        .take(rows * CATEGORY_COLUMNS)
    {
        let slot = k - first;
        let cell = Rect::new(
            grid.x + (slot % CATEGORY_COLUMNS) as f32 * cell_w,
            grid.y + (slot / CATEGORY_COLUMNS) as f32 * m.cell_h,
            cell_w,
            m.cell_h,
        )
        .inset(2.0 * m.d);
        app_cell(ui, cell, m, item, item_action(item, 0), false);
    }
}

/// Every app A–Z in a single linear column on the left, with the focused
/// app's details and actions on the right.
fn list_view(ui: &mut Ui, area: Rect, m: &Metrics, launcher: &LauncherState) {
    let t = *ui.t;
    let pal = *ui.pal;
    let s = text();
    let head = Rect::new(area.x, area.y, area.w, m.title);
    back_title(ui, head, m, s.all_apps, None);
    let body = Rect::new(area.x, head.bottom(), area.w, area.bottom() - head.bottom());
    let left_w = ((body.w - m.gap) * 0.46).max(200.0 * m.d);
    let left = Rect::new(body.x, body.y, left_w, body.h);
    let right = Rect::new(
        left.right() + m.gap,
        body.y,
        (body.right() - left.right() - m.gap).max(0.0),
        body.h,
    );

    let mut focused = launcher.list_focus.get();
    if !matches!(launcher.list.get(focused), Some(Row::App(_))) {
        focused = launcher
            .list
            .iter()
            .position(|row| matches!(row, Row::App(_)))
            .unwrap_or(0);
        launcher.list_focus.set(focused);
    }

    ui.scroll(left, Action::LauncherListScroll(0));
    ui.p.clip(left);
    let list_w = left.w - 10.0 * m.d;
    let mut y = left.y;
    let mut shown = 0;
    for (offset, row) in launcher.list.iter().skip(launcher.list_first).enumerate() {
        let index = launcher.list_first + offset;
        let h = match row {
            Row::Header(_) => m.header,
            Row::App(_) => m.row,
        };
        if y + h > left.bottom() + 0.5 {
            break;
        }
        shown += 1;
        match row {
            Row::Header(label) => ui.p.text(
                label,
                Rect::new(left.x + 4.0 * m.d, y, list_w, h),
                TextStyle::new(t.font.smaller).weight(700.0),
                pal.primary,
            ),
            Row::App(item) => {
                let row_rect = Rect::new(left.x, y, list_w, h).inset_xy(0.0, 1.0);
                if ui.hovered(row_rect) {
                    focused = index;
                    launcher.list_focus.set(index);
                }
                app_row(
                    ui,
                    row_rect,
                    m,
                    item,
                    item_action(item, 0),
                    index == focused,
                );
            }
        }
        y += h;
    }
    ui.p.unclip();
    scroll_mark(ui, left, launcher.list_first, shown, launcher.list.len());

    if let Some(Row::App(item)) = launcher.list.get(focused)
        && right.w > 120.0 * m.d
    {
        app_info_panel(ui, right, m, launcher, item);
    }
}

fn search_field(ui: &mut Ui, search: Rect, launcher: &LauncherState) {
    let t = *ui.t;
    let pal = *ui.pal;
    let a = pal.primary;
    let s = text();
    ui.p.rect(
        search,
        search.h / 2.0,
        pal.surface_container_highest.fade(0.8),
    );
    let icon_x = search.x + t.padding.large + t.icon.small / 2.0;
    let (_, cy) = search.center();
    ui.p.icon(icons::SEARCH, icon_x, cy, t.icon.small, 0.0, a);
    let text_x = icon_x + t.icon.small / 2.0 + t.spacing.medium;
    let text_rect = Rect::new(
        text_x,
        search.y,
        search.right() - t.padding.large - text_x,
        search.h,
    );
    let style = TextStyle::new(t.font.smaller);
    let caret = |x: f32| Rect::new(x, search.y + search.h * 0.28, 1.5, search.h * 0.44);
    if launcher.query.is_empty() {
        ui.p.rect(caret(text_rect.x), 0.75, a);
        ui.p.text(
            s.launcher_placeholder,
            text_rect.offset(t.spacing.small, 0.0),
            style,
            pal.on_surface_variant,
        );
    } else {
        ui.p.text(&launcher.query, text_rect, style, pal.on_surface);
        let (w, _) = ui.p.measure(&launcher.query, style);
        ui.p.rect(
            caret((text_rect.x + w + 1.0).min(text_rect.right())),
            0.75,
            a,
        );
    }
}

/// An app (or result) row: icon and name, highlighted when `selected`.
fn app_row(ui: &mut Ui, r: Rect, m: &Metrics, item: &Item, action: Action, selected: bool) {
    let t = *ui.t;
    let pal = *ui.pal;
    let hovered = ui.hovered(r);
    if selected {
        ui.p.rect(r, t.rounding.small, pal.primary.with_alpha(0.16));
    } else if hovered {
        ui.p.rect(r, t.rounding.small, pal.on_surface.with_alpha(0.07));
    }
    ui.click(r, action);
    let side = 28.0 * m.d;
    let icon = Rect::new(r.x + 8.0 * m.d, r.y + (r.h - side) / 2.0, side, side);
    let mut right = r.right() - 6.0 * m.d;
    if item.tag.is_empty() {
        item_icon(ui, item, icon);
    } else {
        // A command: its glyph on a tinted tile (the error colour for
        // those that end the session), and what to type on the right.
        let ink = if item.group == ENDING {
            pal.error
        } else {
            pal.primary
        };
        ui.p.rect(
            icon,
            8.0 * m.d,
            ink.with_alpha(if selected { 0.24 } else { 0.14 }),
        );
        let (cx, cy) = icon.center();
        ui.p.icon(item.glyph, cx, cy, side * 0.62, 1.0, ink);
        let label = format!("{}{}", ui.config.launcher.action_prefix, item.tag);
        let style = TextStyle::new(t.font.small * 0.92).weight(600.0).mono();
        let (w, _) = ui.p.measure(&label, style);
        let chip_h = 20.0 * m.d;
        let chip = Rect::new(
            right - w - 14.0 * m.d,
            r.y + (r.h - chip_h) / 2.0,
            w + 14.0 * m.d,
            chip_h,
        );
        ui.p.rect(
            chip,
            chip_h / 2.0,
            pal.on_surface
                .with_alpha(if selected { 0.12 } else { 0.06 }),
        );
        ui.p.text(
            &label,
            chip,
            style.center(),
            if selected {
                pal.on_surface
            } else {
                pal.on_surface_variant
            },
        );
        right = chip.x - 8.0 * m.d;
    }
    let tx = icon.right() + 12.0 * m.d;
    let tw = right - tx;
    let style = TextStyle::new(t.font.smaller).weight(if selected { 600.0 } else { 500.0 });
    if item.subtitle.is_empty() {
        ui.p.text(
            &item.title,
            Rect::new(tx, r.y, tw, r.h),
            style,
            pal.on_surface,
        );
    } else {
        let half = r.h / 2.0;
        ui.p.text(
            &item.title,
            Rect::new(tx, r.y + half * 0.15, tw, half),
            style,
            pal.on_surface,
        );
        ui.p.text(
            &item.subtitle,
            Rect::new(tx, r.y + half * 0.95, tw, half * 0.8),
            TextStyle::new(t.font.small),
            pal.on_surface_variant,
        );
    }
}

/// Something typed: the matches, the selected one highlighted, in two
/// columns.
fn results(ui: &mut Ui, area: Rect, m: &Metrics, launcher: &LauncherState) {
    let t = *ui.t;
    let pal = *ui.pal;
    let s = text();
    if launcher.items.is_empty() {
        ui.p.text(
            s.no_results,
            Rect::new(area.x, area.y, area.w, m.row),
            TextStyle::new(t.font.smaller).center(),
            pal.on_surface_variant,
        );
        return;
    }
    ui.scroll(area, Action::LauncherSelect(usize::MAX));
    let fit = ((area.h / m.row).floor() as usize).max(1);
    launcher.fit.set(fit);
    scroll_mark(ui, area, launcher.first, fit, launcher.items.len());
    let area = Rect::new(area.x, area.y, area.w - 10.0 * m.d, area.h);
    for (row, index) in (launcher.first..launcher.items.len()).take(fit).enumerate() {
        let item = &launcher.items[index];
        let r = Rect::new(area.x, area.y + row as f32 * m.row, area.w, m.row).inset_xy(0.0, 1.0);
        // Commands in groups: a thin line where a new group starts.
        if row > 0
            && item.group != 0
            && launcher.items[index - 1].group != 0
            && launcher.items[index - 1].group != item.group
        {
            ui.p.rect(
                Rect::new(r.x + 44.0 * m.d, r.y - 1.0, r.w - 52.0 * m.d, 1.0),
                0.0,
                pal.outline_variant.fade(0.6),
            );
        }
        app_row(
            ui,
            r,
            m,
            item,
            Action::LauncherRun(index),
            index == launcher.selected,
        );
    }
}

/// Where the rows shown are among all of them: a thin mark on the right
/// edge of `area`. Nothing when they all fit.
pub fn scroll_mark(ui: &mut Ui, area: Rect, first: usize, shown: usize, total: usize) {
    if total <= shown || shown == 0 {
        return;
    }
    let pal = *ui.pal;
    let w = 3.0;
    let track = Rect::new(area.right() - w, area.y, w, area.h);
    let h = (track.h * shown as f32 / total as f32).max(18.0);
    let at = first as f32 / (total - shown) as f32;
    ui.p.rect(track, w / 2.0, pal.on_surface.with_alpha(0.06));
    ui.p.rect(
        Rect::new(track.x, track.y + (track.h - h) * at.min(1.0), w, h),
        w / 2.0,
        pal.primary.with_alpha(0.6),
    );
}

/// How lit the Settings button is now (0–1), breathing every 1.6 s.
fn settings_pulse(now: std::time::Instant) -> f32 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let t = now.duration_since(*START.get_or_init(|| now)).as_secs_f32();
    0.5 - 0.5 * (t * std::f32::consts::TAU / 1.6).cos()
}

/// The account on the left; tools, files, settings and power on the right.
fn strip(ui: &mut Ui, rect: Rect, m: &Metrics) {
    let t = *ui.t;
    let pal = *ui.pal;
    let side = 34.0 * m.d;
    let cy = rect.y + rect.h / 2.0;
    let avatar = Rect::new(rect.x, cy - side / 2.0, side, side);
    if let Some(image) = ui.state.avatar.clone() {
        ui.p.image(state::image_key("avatar"), &image, avatar, side / 2.0);
    } else {
        ui.p.rect(avatar, side / 2.0, pal.primary_container);
        ui.p.icon(
            icons::ACCOUNT_CIRCLE,
            avatar.center().0,
            cy,
            side * 0.8,
            1.0,
            pal.on_primary_container,
        );
    }
    let name = ui.state.user_name.clone();
    let buttons = [
        (icons::SCREENSHOT_REGION, Action::Screenshot),
        (icons::CONTENT_PASTE, Action::ClipboardHistory),
        (icons::MOOD, Action::EmojiPanel),
        (
            icons::FOLDER,
            Action::OpenPath(PathBuf::from("explorer.exe")),
        ),
        (icons::SETTINGS, Action::OpenSettings),
        // Back to Windows as it was (asks first).
        (icons::LOGOUT, Action::ReturnToWindows),
        (icons::POWER_SETTINGS_NEW, Action::ToggleSession),
    ];
    let gap = 4.0 * m.d;
    let total = buttons.len() as f32 * (side + gap) - gap + 10.0 * m.d;
    ui.p.text(
        &name,
        Rect::new(
            avatar.right() + 10.0 * m.d,
            rect.y,
            rect.w - side - 20.0 * m.d - total,
            rect.h,
        ),
        TextStyle::new(t.font.smaller).weight(600.0),
        pal.on_surface,
    );
    let mut x = rect.right() - total;
    for (k, (glyph, action)) in buttons.into_iter().enumerate() {
        // A thin divider between the tools and the system buttons.
        if k == 3 {
            ui.p.rect(
                Rect::new(x + 4.0 * m.d, cy - side * 0.3, 1.0, side * 0.6),
                0.0,
                pal.outline_variant,
            );
            x += 10.0 * m.d;
        }
        let r = Rect::new(x, cy - side / 2.0, side, side);
        let hovered = ui.hovered(r);
        // Settings breathes until it has been opened once: the gear itself
        // fills, takes the accent, turns a little and glows (a halo of the
        // same glyph), with no box behind it.
        let beckon = glyph == icons::SETTINGS && !ui.config.launcher.settings_seen;
        if hovered {
            ui.p.rect(r, t.rounding.small, pal.on_surface.with_alpha(0.08));
        }
        ui.click(r, action);
        let (icx, size) = (r.center().0, side * 0.56);
        if beckon {
            let pulse = settings_pulse(ui.now);
            let ink = pal.on_surface.mix(pal.primary, 0.35 + 0.65 * pulse);
            ui.p.rotated(pulse * 45.0, icx, cy, |p| {
                for (grow, alpha) in [(1.5, 0.12), (1.3, 0.2), (1.14, 0.3)] {
                    p.icon(
                        glyph,
                        icx,
                        cy,
                        size * (1.0 + (grow - 1.0) * pulse),
                        1.0,
                        pal.primary.with_alpha(alpha * pulse),
                    );
                }
                p.icon(glyph, icx, cy, size * (1.0 + 0.08 * pulse), pulse, ink);
            });
        } else {
            ui.p.icon(
                glyph,
                icx,
                cy,
                size,
                0.0,
                if hovered { pal.primary } else { pal.on_surface },
            );
        }
        x += side + gap;
    }
}
