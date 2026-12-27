//! KromaShell's desktop: the wallpaper, the Desktop folder's icons and the
//! widgets (clocks, what is playing and its lyrics, the month, notes and
//! the system's load), drawn in the theme's colours over frosted glass,
//! flat or turned in depth.
//!
//! In edit mode each widget can be dragged, resized from its corner,
//! restyled, recoloured or removed, and a toolbar adds new ones.

mod clock;
mod common;
mod editor;
mod icons;
mod layout;
mod lyrics;
mod music;
mod music_cards;
mod notes;
mod stats;

use kromashell_config::Widget;
use kromashell_core::geom::Rect;
use kromashell_theme::{Color, Palette};

use crate::{
    actions::{Action, DeskList},
    ui::Ui,
};

use self::{
    clock::clock,
    common::{accent, card, palette_for},
    editor::{grid, handles, toolbar},
    icons::{desk_icon, draw_fence, drop_places},
    lyrics::lyrics,
    music::music,
    notes::notes,
    stats::{claude, month, system},
};

pub use common::anim_time;
pub(crate) use common::liquid_glass;
pub(in crate::modules) use common::{accent, accent_of};
pub use editor::grip;
#[cfg(test)]
use icons::CELL;
pub use icons::{
    DeskExtras, DeskIcon, Fence, HOVER_TIME, WALLPAPER_FADE, category_hit_scale, category_scale,
    icon_cell, icon_scale, wallpaper,
};
pub use layout::{
    blocked_cells, fit_layout, free_spot, key_sizes, nearest_free, overlaps, place_icons, rect_of,
    safe_area, safe_area_with_bar, screens_key,
};
pub use music::player_card;
pub(crate) use music_cards::music_front_at;
pub use notes::{NOTE_CHIP, NOTE_GAP};

/// Kinds the toolbar can add, in its order.
pub const KINDS: [&str; 10] = [
    "clock",
    "music",
    "lyrics",
    "calendar",
    "notes",
    "system",
    "claude",
    "visualizer",
    "date",
    "text",
];

/// Grid widgets snap to while moved or resized, in logical pixels.
pub const GRID: f32 = 8.0;

/// What the desktop draws besides the widgets.
#[derive(Clone, Copy, Default)]
pub struct DeskView {
    /// The desktop is being edited.
    pub editing: bool,
    /// The note being written, if any.
    pub note: Option<usize>,
    /// This screen's number among the screens (0 = main).
    pub screen: u32,
    /// The caret blinks: shown this frame.
    pub caret: bool,
    /// The widget the editor's inspector shows.
    pub focus: Option<usize>,
    /// How far the inspector is scrolled.
    pub panel_scroll: f32,
    /// The inspector's open list, and how far it is scrolled.
    pub list: Option<DeskList>,
    pub list_scroll: f32,
    /// This screen shows no bar: widgets may use the bar's edge too, the
    /// way they already use the rest of the frame.
    pub no_bar: bool,
}

/// Draws every widget of this screen and, while editing, the grid, the
/// handles and the toolbar. Returns where each widget went.
pub fn draw(
    ui: &mut Ui,
    bounds: Rect,
    widgets: &[Widget],
    view: DeskView,
    extras: DeskExtras,
) -> Vec<(usize, Rect)> {
    let mut placed = Vec::new();
    let safe = safe_area_with_bar(ui.config, ui.t, bounds, !view.no_bar);
    if let Some(brush) = ui
        .state
        .brush
        .as_ref()
        .filter(|brush| brush.screen == ui.state.screen)
    {
        super::depth::draw(ui, bounds, safe, brush);
        return placed;
    }
    // Wallpaper Engine's wallpaper, when it runs, has priority: nothing is
    // drawn over it (its moving picture shows through).
    // Nor over the animated one, already painted.
    let music = crate::ui::music_wall(ui.config, ui.state);
    if music {
        super::music_wall::draw(ui, bounds);
    } else if crate::ui::paints_wallpaper(ui.config, ui.state) && !ui.state.live {
        wallpaper(ui, bounds);
    }
    // The wallpaper's subject covers the widgets in depth, and nothing else:
    // they go before everything. (Edited, they go over the editor's shade.)
    let order = drawing_order(widgets);
    let mut order = order.as_slice();
    if !view.editing {
        let (behind, rest) = order.split_at(order.partition_point(|&i| widgets[i].in_depth()));
        for &i in behind.iter().filter(|_| !music) {
            draw_placed(ui, widgets, i, bounds, view, extras.palettes, &mut placed);
        }
        order = rest;
    }
    let dragging = extras.dragged.is_some();
    for fence in extras.fences {
        draw_fence(ui, fence, bounds, extras.palettes);
        if dragging {
            // Every box takes items; the one under the pointer glows.
            let target = extras.drop_fence == Some(fence.key);
            let f = extras.drop_fade;
            let (glow, fill) = if target { (0.65, 0.16) } else { (0.22, 0.04) };
            let scale = category_scale(ui.config.desktop.icon_size_px());
            ui.p.glow(
                fence.rect,
                18.0 * scale,
                ui.pal.primary.with_alpha(glow * f),
                (if target { 16.0 } else { 8.0 }) * scale,
            );
            ui.p.rect(
                fence.rect,
                18.0 * scale,
                ui.pal.primary.with_alpha(fill * f),
            );
        }
    }
    drop_places(ui, extras.slots, extras.targets, extras.drop_fade);
    let desk_icons = extras.icons;
    let amount = |id: &str| {
        let ease = |t: f32| 1.0 - (1.0 - t).powi(3);
        match (&extras.hover, &extras.hover_left) {
            (Some((h, t)), _) if h == id => ease(*t),
            (_, Some((h, t))) if h == id => ease(*t),
            _ => 0.0,
        }
    };
    let (moving, shift) = extras.dragged.unwrap_or_default();
    let icon_scale_factor = icon_scale(ui.config.desktop.icon_size_px());
    // Items staying put first, then the dragged ones above them.
    for (i, icon) in desk_icons.iter().enumerate() {
        if !moving.contains(&i) {
            desk_icon(ui, icon, icon.rect, amount(&icon.id));
        }
    }
    for &i in &moving {
        let icon = &desk_icons[i];
        let moved = Rect::new(
            icon.rect.x + shift.0,
            icon.rect.y + shift.1,
            icon.rect.w,
            icon.rect.h,
        );
        // Held up: a little larger, a shadow under it, a soft glow.
        let (cx, cy) = moved.center();
        ui.p.glow(
            Rect::new(
                moved.x + 14.0 * icon_scale_factor,
                moved.y + 18.0 * icon_scale_factor,
                moved.w - 28.0 * icon_scale_factor,
                moved.h - 26.0 * icon_scale_factor,
            ),
            16.0 * icon_scale_factor,
            Color::rgba(0.0, 0.0, 0.0, 0.45),
            14.0 * icon_scale_factor,
        );
        ui.p.glow(
            moved.inset(10.0 * icon_scale_factor),
            16.0 * icon_scale_factor,
            ui.pal.primary.with_alpha(0.35),
            12.0 * icon_scale_factor,
        );
        ui.p.push_scale(1.1, cx, cy);
        desk_icon(ui, icon, moved, 0.0);
        ui.p.pop_transform();
    }
    if let Some(band) = extras.band {
        ui.p.rect(band, 4.0, ui.pal.primary.with_alpha(0.18));
        ui.p.rect(band.inset(-1.0), 5.0, ui.pal.primary.with_alpha(0.0));
        let edge = ui.pal.primary.with_alpha(0.7);
        ui.p.line((band.x, band.y), (band.right(), band.y), 1.0, edge);
        ui.p.line(
            (band.x, band.bottom()),
            (band.right(), band.bottom()),
            1.0,
            edge,
        );
        ui.p.line((band.x, band.y), (band.x, band.bottom()), 1.0, edge);
        ui.p.line(
            (band.right(), band.y),
            (band.right(), band.bottom()),
            1.0,
            edge,
        );
    }
    if view.editing {
        ui.p.rect(bounds, 0.0, Color::rgba(0.0, 0.0, 0.0, 0.3));
        grid(ui, bounds);
    }
    for &i in order {
        if music && !view.editing && gives_way(&widgets[i]) {
            continue;
        }
        draw_placed(ui, widgets, i, bounds, view, extras.palettes, &mut placed);
    }
    if view.editing {
        let bar = toolbar(ui, bounds, safe, view.screen);
        if let Some(focus) = view.focus
            && let Some(widget) = widgets.get(focus).filter(|w| w.screen == view.screen)
        {
            let top = safe.y + 8.0;
            let area = Rect::new(safe.x, top, safe.w, (bar.y - 12.0 - top).max(1.0));
            let at = rect_of(widget, bounds, safe);
            crate::modules::inspector::draw(ui, bounds, area, focus, widget, at, view);
        }
    }
    placed
}

/// Draws widget `i` where it goes, if it is on this screen, with its handles
/// while editing.
fn draw_placed(
    ui: &mut Ui,
    widgets: &[Widget],
    i: usize,
    bounds: Rect,
    view: DeskView,
    palettes: (Palette, Palette, bool),
    placed: &mut Vec<(usize, Rect)>,
) {
    let widget = &widgets[i];
    if widget.screen != view.screen {
        return;
    }
    let safe = safe_area_with_bar(ui.config, ui.t, bounds, !view.no_bar);
    let r = rect_of(widget, bounds, safe);
    placed.push((i, r));
    // A clock with its time apart: the hours here, the minutes on their own.
    let split = widget.split_time();
    let hours;
    let widget = if split {
        hours = Widget {
            piece: 1,
            ..widget.clone()
        };
        &hours
    } else {
        widget
    };
    if view.editing && widget.in_depth() && ui.state.subject.is_some() {
        // Its piece of the subject is drawn as the wallpaper has it: so
        // is the rest of its place, not under the editor's shade.
        ui.p.clip(reach(widget, r, 0.0));
        wallpaper(ui, bounds);
        ui.p.unclip();
    }
    draw_one(ui, widget, i, r, bounds, view, palettes);
    if view.editing {
        ui.hits
            .retain(|h| !matches!(&h.kind, crate::ui::HitKind::Click(Action::OpenPlayer)));
        handles(ui, r, view.focus == Some(i));
    }
    if split {
        let m = minutes_rect(widget, r, bounds, safe);
        placed.push((i, m));
        let minutes = Widget {
            piece: 2,
            ..widget.clone()
        };
        if view.editing && minutes.in_depth() && ui.state.subject.is_some() {
            ui.p.clip(reach(&minutes, m, 0.0));
            wallpaper(ui, bounds);
            ui.p.unclip();
        }
        draw_one(ui, &minutes, i, m, bounds, view, palettes);
        if view.editing {
            handles(ui, m, view.focus == Some(i));
        }
    }
}

/// Where the minutes of a clock whose time is apart go, the hours being at
/// `r`: where the user left them, or just right of the hours.
#[must_use]
pub fn minutes_rect(widget: &Widget, r: Rect, bounds: Rect, safe: Rect) -> Rect {
    let size = |own: f32, whole: f32| if own > 0.0 { own } else { whole };
    let w = size(widget.minutes_w, widget.width).min(safe.w);
    let h = size(widget.minutes_h, widget.height).min(safe.h);
    let (x, y) = if widget.minutes_x < 0.0 || widget.minutes_y < 0.0 {
        (r.right() + 8.0, r.y)
    } else {
        (
            bounds.x + widget.minutes_x * bounds.w,
            bounds.y + widget.minutes_y * bounds.h,
        )
    };
    Rect::new(
        x.clamp(safe.x, (safe.right() - w).max(safe.x)),
        y.clamp(safe.y, (safe.bottom() - h).max(safe.y)),
        w,
        h,
    )
}

/// How far a widget's shadow and light go.
const SHADOW: f32 = 24.0;

fn is_turned(widget: &Widget) -> bool {
    widget.tilt.abs() >= 0.5 || widget.tilt_y.abs() >= 0.5
}

/// `r`, the widget's place, with `more` around it, and the side that a
/// turned one brings closer.
fn reach(widget: &Widget, r: Rect, more: f32) -> Rect {
    let turned = if is_turned(widget) {
        r.w.max(r.h) * 0.3
    } else {
        0.0
    };
    r.inset(-(turned + more))
}

/// Draws one widget in `r`, turned in depth if it is.
fn draw_one(
    ui: &mut Ui,
    widget: &Widget,
    i: usize,
    r: Rect,
    bounds: Rect,
    view: DeskView,
    palettes: (Palette, Palette, bool),
) {
    // Each widget in the palette that reads over what is behind it.
    let palette = palette_for(ui, widget, bounds, r, palettes);
    let mut w_ui = Ui {
        p: &mut *ui.p,
        pal: &palette,
        t: ui.t,
        config: ui.config,
        state: ui.state,
        hits: &mut *ui.hits,
        pointer: ui.pointer,
        pressed: ui.pressed,
        now: ui.now,
        layer: ui.layer,
    };
    // Turned in depth, while editing too: what is seen is what it is.
    let tilt = w_ui.p.begin_tilt(r, widget.tilt, widget.tilt_y);
    // Paper notes are their own card.
    let paper = (widget.kind == "notes" && matches!(widget.style.as_str(), "list" | "sticky"))
        // The drip card is its own melting shape.
        || (widget.kind == "music" && widget.style == "drip");
    if !paper {
        card(&mut w_ui, widget, r, bounds);
    }
    let inner = r.inset(w_ui.t.padding.large);
    let mut covered = None;
    match widget.kind.as_str() {
        "clock" => covered = clock(&mut w_ui, widget, inner, bounds),
        "music" => music(&mut w_ui, widget, r, inner),
        "lyrics" => lyrics(&mut w_ui, widget, r, inner),
        "calendar" => month(&mut w_ui, widget, inner),
        "notes" => notes(&mut w_ui, widget, r, inner, i, view),
        "system" => system(&mut w_ui, widget, inner),
        "claude" => claude(&mut w_ui, widget, inner),
        "visualizer" => super::visualizer::draw(&mut w_ui, widget, inner, bounds),
        "date" => {
            let (ink, _, _) = accent(&w_ui, widget);
            crate::modules::clocks::date_widget(&mut w_ui, widget, inner, ink);
        }
        "text" => super::text::draw(&mut w_ui, widget, r, bounds, i, view),
        _ => {}
    }
    w_ui.p.end_tilt(tilt);
    if widget.in_depth() {
        let covered = covered.filter(|_| !is_turned(widget)).unwrap_or_else(|| {
            let more = if view.editing { 0.0 } else { SHADOW };
            reach(widget, r, more)
        });
        crate::modules::depth::subject_over(&mut w_ui, covered, bounds);
    }
}

/// Whether the widget moves all the time while a song plays, within its own
/// place.
pub fn moves_with_music(widget: &Widget) -> bool {
    match widget.kind.as_str() {
        "lyrics" | "visualizer" => true,
        "music" => matches!(
            widget.style.as_str(),
            "crystal" | "wave" | "vinyl" | "pill" | "spectrum" | "record" | "drip"
        ),
        _ => false,
    }
}

/// Whether a widget is put away while the musical wallpaper shows: it is
/// where those in depth would be, and it says the lyrics itself.
#[must_use]
pub fn gives_way(widget: &Widget) -> bool {
    widget.in_depth() || widget.kind == "lyrics"
}

/// The widgets that move with the music among those `placed`: their index,
/// their place and how far what they draw reaches. None when something else
/// (`around`, another widget) is within that reach, as it would be wiped
/// with it.
pub fn moving(
    widgets: &[Widget],
    placed: &[(usize, Rect)],
    around: &[Rect],
    bounds: Rect,
) -> Vec<(usize, Rect, Rect)> {
    let touch = |a: &Rect, b: &Rect| {
        a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
    };
    let mut out = Vec::new();
    for &(i, r) in placed {
        let Some(widget) = widgets.get(i) else {
            return Vec::new();
        };
        if !moves_with_music(widget) {
            continue;
        }
        let all = reach(widget, r, SHADOW);
        let (x, y) = (all.x.max(bounds.x), all.y.max(bounds.y));
        let reach = Rect::new(
            x.floor(),
            y.floor(),
            all.right().min(bounds.right()).ceil() - x.floor(),
            all.bottom().min(bounds.bottom()).ceil() - y.floor(),
        );
        if around.iter().any(|a| touch(a, &reach))
            || placed
                .iter()
                .any(|(j, other)| *j != i && touch(other, &reach))
            || out.iter().any(|(_, _, other)| touch(other, &reach))
        {
            return Vec::new();
        }
        out.push((i, r, reach));
    }
    out
}

/// The widgets' indices from the one drawn first (at the back) to the one
/// drawn last (in front): those in depth, then by layer, then in the list's
/// order.
#[must_use]
pub fn drawing_order(widgets: &[Widget]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..widgets.len()).collect();
    order.sort_by_key(|&i| (!widgets[i].in_depth(), widgets[i].layer));
    order
}

/// `r` in physical pixels.
pub fn pixels(r: Rect, scale: f32) -> windows::Win32::Foundation::RECT {
    windows::Win32::Foundation::RECT {
        left: (r.x * scale).floor() as i32,
        top: (r.y * scale).floor() as i32,
        right: (r.right() * scale).ceil() as i32,
        bottom: (r.bottom() * scale).ceil() as i32,
    }
}

/// Draws again only `which` (from [`moving`]): what is under each, then it.
pub fn draw_moving(
    ui: &mut Ui,
    bounds: Rect,
    widgets: &[Widget],
    which: &[(usize, Rect, Rect)],
    palettes: (Palette, Palette, bool),
    view: DeskView,
) {
    for &(i, r, reach) in which {
        ui.p.wipe(reach);
        if crate::ui::music_wall(ui.config, ui.state) {
            ui.p.clip(reach);
            super::music_wall::draw(ui, bounds);
            ui.p.unclip();
        } else if crate::ui::paints_wallpaper(ui.config, ui.state) && !ui.state.live {
            ui.p.clip(reach);
            wallpaper(ui, bounds);
            ui.p.unclip();
        }
        if let Some(widget) = widgets.get(i) {
            draw_one(ui, widget, i, r, bounds, view, palettes);
        }
    }
}

#[cfg(test)]
mod tests {
    use kromashell_config::{Config, Side};

    use super::*;

    #[test]
    fn the_minutes_start_beside_the_hours_and_stay_on_the_screen() {
        let bounds = Rect::new(0.0, 0.0, 1000.0, 600.0);
        let clock = Widget {
            kind: "clock".into(),
            width: 200.0,
            height: 100.0,
            ..Widget::default()
        };
        let hours = Rect::new(100.0, 50.0, 200.0, 100.0);
        assert_eq!(
            minutes_rect(&clock, hours, bounds, bounds),
            Rect::new(308.0, 50.0, 200.0, 100.0)
        );
        let moved = Widget {
            minutes_x: 0.95,
            minutes_y: 0.5,
            minutes_w: 120.0,
            minutes_h: 80.0,
            ..clock
        };
        assert_eq!(
            minutes_rect(&moved, hours, bounds, bounds),
            Rect::new(880.0, 300.0, 120.0, 80.0)
        );
    }

    #[test]
    fn widgets_in_front_are_drawn_last() {
        let at = |layer: i32| Widget {
            layer,
            ..Widget::default()
        };
        assert_eq!(drawing_order(&[at(0), at(0), at(0)]), [0, 1, 2]);
        assert_eq!(drawing_order(&[at(2), at(0), at(-1), at(0)]), [2, 1, 3, 0]);
        // Behind the wallpaper's subject, behind the rest too.
        let deep = Widget {
            depth: true,
            ..at(5)
        };
        assert_eq!(drawing_order(&[at(2), deep, at(-1)]), [1, 2, 0]);
    }

    #[test]
    fn icons_keep_out_of_widgets() {
        // A 3×3 grid; a widget covers the middle column.
        let widget = Rect::new(CELL.0, 0.0, CELL.0, CELL.1 * 3.0);
        let blocked = blocked_cells((0.0, 0.0), 3, 3, &[widget], CELL);
        assert_eq!(
            blocked,
            [false, false, false, true, true, true, false, false, false]
        );
        // One icon saved in the middle column moves next to it; one saved
        // freely stays; a new one takes the first free cell.
        let cells = place_icons(3, 3, &blocked, &[Some((1, 1)), Some((2, 2)), None]);
        assert_eq!(cells[1], Some((2, 2)));
        assert!(matches!(cells[0], Some((c, 1)) if c != 1));
        assert_eq!(cells[2], Some((0, 0)));
    }

    #[test]
    fn icon_cells_scale_with_the_selected_size() {
        let size = 32;
        let scale = icon_scale(size);
        let cell = icon_cell(size);

        assert!(
            (cell.0 / CELL.0 - scale).abs() < 0.0001 && (cell.1 / CELL.1 - scale).abs() < 0.0001
        );
    }

    #[test]
    fn icon_labels_keep_a_legible_minimum_size() {
        assert_eq!(icons::icon_label_font_size(16), 9.0);
    }

    #[test]
    fn category_controls_keep_their_minimum_size() {
        assert_eq!(category_scale(16), 0.75);
        assert_eq!(category_hit_scale(16), 1.0);
    }

    #[test]
    fn widgets_find_room_beside_each_other() {
        let bounds = Rect::new(0.0, 0.0, 1000.0, 600.0);
        let other = Rect::new(100.0, 100.0, 300.0, 150.0);
        let want = Rect::new(150.0, 120.0, 200.0, 100.0);
        assert!(overlaps(want, &[other]));
        let spot = free_spot(want, bounds, &[other]);
        assert!(spot.is_some_and(|spot| !overlaps(spot, &[other])
            && spot.right() <= bounds.right()
            && spot.bottom() <= bounds.bottom()));
        // Already free: it stays.
        let free = Rect::new(600.0, 300.0, 100.0, 100.0);
        assert_eq!(free_spot(free, bounds, &[other]), Some(free));
    }

    fn sample(screen: u32, x: f32, y: f32, w: f32, h: f32) -> Widget {
        Widget {
            kind: "notes".into(),
            style: "paper".into(),
            screen,
            x,
            y,
            width: w,
            height: h,
            ..Widget::default()
        }
    }

    #[test]
    fn screen_keys_round_trip() {
        let sizes = [(1536.0, 864.0), (1920.0, 1080.0)];
        let key = screens_key(&sizes);
        assert_eq!(key, "1536x864+1920x1080");
        assert_eq!(key_sizes(&key), sizes);
    }

    #[test]
    fn layouts_fit_a_smaller_set_of_screens() {
        // Two big screens → one laptop screen.
        let from = [(2560.0, 1440.0), (1920.0, 1080.0)];
        let to = [(1280.0, 720.0)];
        let widgets = [
            sample(0, 0.1, 0.1, 600.0, 400.0),
            sample(1, 0.1, 0.1, 500.0, 300.0),
            sample(0, 0.9, 0.9, 400.0, 300.0),
        ];
        let fitted = fit_layout(&widgets, &from, &to);
        let bounds = Rect::new(0.0, 0.0, 1280.0, 720.0);
        let rects: Vec<Rect> = fitted.iter().map(|w| rect_of(w, bounds, bounds)).collect();
        for (i, (w, r)) in fitted.iter().zip(&rects).enumerate() {
            // All on the one screen, inside it, smaller than before.
            assert_eq!(w.screen, 0);
            assert!(r.x >= 0.0 && r.y >= 0.0 && r.right() <= 1280.0 && r.bottom() <= 720.0);
            assert!(w.width <= widgets[i].width);
            // Not under the style's least size.
            let (mw, mh) = kromashell_config::widget_min_size("notes", "paper");
            assert!(w.width >= mw && w.height >= mh);
            // None covers another.
            let others: Vec<Rect> = rects
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, r)| *r)
                .collect();
            assert!(!overlaps(*r, &others), "widget {i} covers another");
        }
    }

    #[test]
    fn layouts_keep_their_place_on_the_same_screens() {
        let sizes = [(1920.0, 1080.0)];
        let widgets = [sample(0, 0.2, 0.3, 300.0, 200.0)];
        let fitted = fit_layout(&widgets, &sizes, &sizes);
        assert!((fitted[0].x - 0.2).abs() < 1e-4 && (fitted[0].y - 0.3).abs() < 1e-4);
        assert!((fitted[0].width - 300.0).abs() < 1e-4);
    }

    #[test]
    fn widgets_touching_cells_do_not_block_them() {
        let widget = Rect::new(CELL.0, 0.0, CELL.0, CELL.1);
        let blocked = blocked_cells((0.0, 0.0), 3, 1, &[widget], CELL);
        assert_eq!(blocked, [false, true, false]);
    }

    #[test]
    fn widget_blocking_uses_the_scaled_icon_cells() {
        let cell = icon_cell(32);
        let widget = Rect::new(cell.0, 0.0, cell.0, cell.1);

        let blocked = blocked_cells((0.0, 0.0), 3, 1, &[widget], cell);

        assert_eq!(blocked, [false, true, false]);
    }

    #[test]
    fn scaled_icon_cells_place_items_clear_of_widgets() {
        for size in [16, 32, 46, 64] {
            let cell = icon_cell(size);
            let widget = Rect::new(cell.0, 0.0, cell.0, cell.1);
            let blocked = blocked_cells((0.0, 0.0), 3, 1, &[widget], cell);
            let placed = place_icons(3, 1, &blocked, &[Some((1, 0)), None]);

            assert!(
                placed
                    .iter()
                    .all(|cell| cell.is_some_and(|cell| cell != (1, 0))),
                "icon size {size}"
            );
            assert_ne!(placed[0], placed[1], "icon size {size}");
        }
    }

    #[test]
    fn widgets_stay_on_screen() {
        let bounds = Rect::new(0.0, 0.0, 1000.0, 600.0);
        let widget = Widget {
            x: 0.95,
            y: 0.9,
            width: 300.0,
            height: 200.0,
            ..Widget::default()
        };
        let r = rect_of(&widget, bounds, bounds);
        assert!(r.right() <= 1000.0 && r.bottom() <= 600.0);
        assert_eq!((r.w, r.h), (300.0, 200.0));
    }

    #[test]
    fn widgets_stay_clear_of_the_bar_on_any_edge() {
        let bounds = Rect::new(0.0, 0.0, 1366.0, 768.0);
        // Placed hard against every corner.
        let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
        for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
            for scale in [1.0, 1.5] {
                let mut config = Config::default();
                config.bar.side = side;
                config.bar.persistent = true;
                config.bar.scale = scale;
                let t = crate::tokens::Tokens::for_scale(&config, 1.0);
                let safe = safe_area(&config, &t, bounds);
                let bar = crate::modules::bar::width_for(&config, 1.0);
                for (x, y) in corners {
                    let widget = Widget {
                        x,
                        y,
                        width: 200.0,
                        height: 120.0,
                        ..Widget::default()
                    };
                    let r = rect_of(&widget, bounds, safe);
                    match side {
                        Side::Left => assert!(r.x >= bar),
                        Side::Right => assert!(r.right() <= bounds.w - bar),
                        Side::Top => assert!(r.y >= bar),
                        Side::Bottom => assert!(r.bottom() <= bounds.h - bar),
                    }
                    assert!(r.x >= safe.x && r.right() <= safe.right());
                    assert!(r.y >= safe.y && r.bottom() <= safe.bottom());
                }
            }
        }
    }

    #[test]
    fn widgets_use_the_bar_edge_on_a_screen_without_bar() {
        let bounds = Rect::new(0.0, 0.0, 1366.0, 768.0);
        for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
            let mut config = Config::default();
            config.bar.side = side;
            config.bar.persistent = true;
            let t = crate::tokens::Tokens::for_scale(&config, 1.0);
            let with = safe_area_with_bar(&config, &t, bounds, true);
            let without = safe_area_with_bar(&config, &t, bounds, false);
            let gap = t.padding.small;
            let border = config.border.thickness;
            // Without a bar only the border and the breathing room remain.
            assert!((without.x - (border + gap)).abs() < 0.001);
            assert!((without.y - (border + gap)).abs() < 0.001);
            assert!((without.right() - (bounds.w - border - gap)).abs() < 0.001);
            assert!((without.bottom() - (bounds.h - border - gap)).abs() < 0.001);
            // With the bar on this edge, its edge is inset by the bar's width.
            match side {
                Side::Left => assert!(with.x > without.x),
                Side::Right => assert!(with.right() < without.right()),
                Side::Top => assert!(with.y > without.y),
                Side::Bottom => assert!(with.bottom() < without.bottom()),
            }
        }
    }
}
