use kromashell_core::geom::Rect;
use kromashell_theme::{Color, Palette};

use crate::{icons, render::paint::TextStyle, state, ui::Ui};

use super::common::{anim_time, backdrop_luma, liquid_glass, still_backdrop};

/// Size of an icon's cell on the desktop, in logical pixels.
pub const CELL: (f32, f32) = (84.0, 96.0);

/// Scale the desktop icon cell and its surrounding spacing with its image.
#[must_use]
pub fn icon_scale(size: u32) -> f32 {
    size as f32 / 46.0
}

/// Keep text legible when the icon itself is very small.
#[must_use]
pub fn icon_label_font_size(size: u32) -> f32 {
    (12.0 * icon_scale(size)).max(9.0)
}

/// Keep category headings and their controls usable at the smallest icon size.
#[must_use]
pub fn category_scale(size: u32) -> f32 {
    icon_scale(size).max(0.75)
}

/// Keep category controls at least as large as their existing medium-size hit areas.
#[must_use]
pub fn category_hit_scale(size: u32) -> f32 {
    icon_scale(size).max(1.0)
}

/// Desktop icon cell size at the selected icon size.
#[must_use]
pub fn icon_cell(size: u32) -> (f32, f32) {
    let scale = icon_scale(size);
    (CELL.0 * scale, CELL.1 * scale)
}

/// A box grouping a category's items on the desktop.
pub struct Fence {
    pub rect: Rect,
    pub title: String,
    pub glyph: char,
    /// The category's key (see `DeskGroup::key`).
    pub key: &'static str,
    pub count: usize,
    /// Only the title shows.
    pub collapsed: bool,
    /// `glass`, `liquid`, `solid` or `none`.
    pub background: String,
    /// Kept in place: no dragging or sizing.
    pub locked: bool,
    /// Rolls up unless hovered.
    pub auto_hide: bool,
}

/// What the desktop draws under its widgets: the items, their category
/// boxes, a selection rectangle, and items being dragged (their indices
/// and how far they moved).
pub struct DeskExtras<'a> {
    pub icons: &'a [DeskIcon],
    pub fences: &'a [Fence],
    pub band: Option<Rect>,
    pub dragged: Option<(Vec<usize>, (f32, f32))>,
    /// The item under the pointer and how far its hover effect has come
    /// (0–1), and the one it left, fading out.
    pub hover: Option<(String, f32)>,
    pub hover_left: Option<(String, f32)>,
    /// While items are dragged: the free cells, the cells they will take,
    /// the category box under the pointer, and how far they have faded in.
    pub slots: &'a [Rect],
    pub targets: &'a [Rect],
    pub drop_fence: Option<&'a str>,
    pub drop_fade: f32,
    /// The theme's palette, the other mode's, and whether the theme is
    /// dark: text right on the wallpaper takes whichever reads there.
    pub palettes: (Palette, Palette, bool),
}

/// How long an icon's hover effect takes to come in or go.
pub const HOVER_TIME: std::time::Duration = std::time::Duration::from_millis(160);

/// One item of the Desktop folder as the desktop draws it.
pub struct DeskIcon {
    pub id: String,
    pub name: String,
    pub rect: Rect,
    pub selected: bool,
    /// A folder: drawn in the theme's colours when the user wants.
    pub folder: bool,
}

/// How long a new wallpaper takes to show over the one before.
pub const WALLPAPER_FADE: std::time::Duration = std::time::Duration::from_millis(450);

/// The wallpaper over the whole screen, filled as Windows shows it.
pub fn wallpaper(ui: &mut Ui, bounds: Rect) {
    let key = |number: u32| state::image_key(&format!("desk-wallpaper:{number}"));
    let mut shown = 1.0;
    if let Some((number, image, since)) = &ui.state.wallpaper_before {
        let t = ui.now.saturating_duration_since(*since).as_secs_f32();
        let t = (t / WALLPAPER_FADE.as_secs_f32()).min(1.0);
        if t < 1.0 {
            ui.p.image(key(*number), image, bounds, 0.0);
            shown = t * t * (3.0 - 2.0 * t);
        }
    }
    match ui.state.wallpaper.clone() {
        Some((number, image)) => {
            ui.p.faded(shown, |p| p.image(key(number), &image, bounds, 0.0));
        }
        None => ui.p.rect(bounds, 0.0, ui.pal.surface_dim),
    }
}

/// A category box: frosted glass with the category's icon, name and count.
pub(super) fn draw_fence(
    ui: &mut Ui,
    fence: &Fence,
    bounds: Rect,
    palettes: (Palette, Palette, bool),
) {
    let p = *ui.pal;
    let r = fence.rect;
    let scale = category_scale(ui.config.desktop.icon_size_px());
    let hit_scale = category_hit_scale(ui.config.desktop.icon_size_px());
    let radius = 18.0 * scale * ui.config.appearance.rounding.scale;
    match fence.background.as_str() {
        "none" => {}
        _ if ui.p.glass.is_some() => liquid_glass(ui, r, radius, bounds),
        "liquid" => liquid_glass(ui, r, radius, bounds),
        "frosted" => {
            // The reference's Frosted Glass: the same glass, veiled by the
            // blurred picture.
            liquid_glass(ui, r, radius, bounds);
            if let Some((generation, image)) = still_backdrop(ui) {
                let key = state::image_key(&format!("desk-glass:{generation}"));
                ui.p.faded(0.9, |painter| {
                    painter.image_window(key, &image, bounds, r, radius)
                });
            }
        }
        "dark" => {
            // Frosted, darker (brightness -0.3), same blur.
            liquid_glass(ui, r, radius, bounds);
            if let Some((generation, image)) = still_backdrop(ui) {
                let key = state::image_key(&format!("desk-glass:{generation}"));
                ui.p.faded(0.9, |painter| {
                    painter.image_window(key, &image, bounds, r, radius)
                });
            }
            ui.p.rect(r, radius, Color::rgba(0.0, 0.0, 0.0, 0.3));
        }
        "solid" => ui.p.rect(r, radius, p.surface_container.fade(0.92)),
        _ => {
            match still_backdrop(ui) {
                Some((generation, image)) => {
                    let key = state::image_key(&format!("desk-glass:{generation}"));
                    ui.p.image_window(key, &image, bounds, r, radius);
                    ui.p.rect(r, radius, p.surface.with_alpha(0.42));
                }
                None => ui.p.rect(r, radius, p.surface.with_alpha(0.5)),
            }
            ui.p.rect_vgradient(
                r,
                radius,
                p.on_surface.with_alpha(0.06),
                p.on_surface.with_alpha(0.0),
            );
        }
    }
    // The corner sizes it: short diagonal lines, as on a widget. Nothing to
    // size while it is locked or rolls itself away.
    if !fence.collapsed && !fence.locked && !fence.auto_hide {
        let ink = p.on_surface.with_alpha(0.4);
        for step in 0..3 {
            let off = (5.0 + step as f32 * 5.0) * scale;
            ui.p.line(
                (r.right() - off, r.bottom() - 4.0 * scale),
                (r.right() - 4.0 * scale, r.bottom() - off),
                1.5 * scale,
                ink,
            );
        }
    }
    let head = Rect::new(
        r.x + 12.0 * scale,
        r.y + 4.0 * scale,
        r.w - 24.0 * scale,
        28.0 * scale,
    );
    ui.p.icon(
        fence.glyph,
        head.x + 9.0 * scale,
        head.y + head.h / 2.0,
        17.0 * scale,
        1.0,
        p.primary,
    );
    let style = TextStyle::new(13.0 * scale).weight(650.0);
    let count = fence.count.to_string();
    let (cw, _) = ui.p.measure(&count, style);
    // Readable over whatever the box shows: the dark or the light palette,
    // whichever stands out from the wallpaper under the title.
    let (theme_p, other_p, dark) = palettes;
    let (dark_p, light_p) = if dark {
        (theme_p, other_p)
    } else {
        (other_p, theme_p)
    };
    let moving = !crate::ui::still_wallpaper(ui.config, ui.state);
    let ink = if moving && fence.background == "none" {
        dark_p.on_surface
    } else if moving || fence.background == "solid" {
        // Over the theme's own colour, whole or as a veil.
        p.on_surface
    } else {
        match backdrop_luma(ui, bounds, head) {
            Some(l) if l < 0.55 => dark_p.on_surface,
            Some(_) => light_p.on_surface,
            None => p.on_surface,
        }
    };
    let soft = ink.with_alpha(0.75);
    // The fold arrow at the end of the title; the title is the handle
    // that moves the box.
    let arrow = (head.right() - 8.0 * scale, head.y + head.h / 2.0);
    let hovered = ui.hovered(Rect::new(
        r.right() - 30.0 * hit_scale,
        r.y,
        30.0 * hit_scale,
        34.0 * hit_scale,
    ));
    let turn = if fence.collapsed { 180.0 } else { 0.0 };
    ui.p.rotated(turn, arrow.0, arrow.1, |painter| {
        painter.icon(
            icons::EXPAND_LESS,
            arrow.0,
            arrow.1,
            18.0 * scale,
            0.0,
            if hovered { p.primary } else { soft },
        );
    });
    let head = Rect::new(head.x, head.y, head.w - 22.0 * scale, head.h);
    ui.p.text(
        &fence.title,
        Rect::new(
            head.x + 24.0 * scale,
            head.y,
            head.w - 24.0 * scale - cw - 8.0 * scale,
            head.h,
        ),
        style,
        ink,
    );
    ui.p.text(
        &count,
        Rect::new(head.right() - cw, head.y, cw, head.h),
        style.weight(500.0),
        soft,
    );
}

/// Where dragged items can land: a soft glass slot in every free cell, and
/// the cells they will take lit in the accent.
pub(super) fn drop_places(ui: &mut Ui, slots: &[Rect], targets: &[Rect], fade: f32) {
    if fade <= 0.0 || (slots.is_empty() && targets.is_empty()) {
        return;
    }
    let p = *ui.pal;
    let rounding = ui.config.appearance.rounding.scale;
    let Some((px, py)) = ui.pointer else {
        return;
    };
    // Cells light up around the pointer only, brighter the nearer they
    // are (and farther out than before), their edges glowing in a ripple
    // that runs outwards from it.
    const REACH: f32 = 400.0;
    let time = anim_time(ui.now);
    for slot in slots {
        let (cx, cy) = slot.center();
        let d = ((cx - px).powi(2) + (cy - py).powi(2)).sqrt();
        let near = (1.0 - d / REACH).clamp(0.0, 1.0);
        if near <= 0.0 {
            continue;
        }
        let near = near.powf(1.5) * fade;
        let ripple = 0.5 + 0.5 * (time * 7.0 - d / 42.0).sin();
        let r = slot.inset(7.0);
        ui.p.glow(
            r,
            16.0 * rounding,
            p.primary.with_alpha((0.18 + 0.3 * ripple) * near),
            10.0,
        );
        ui.p.rect(r, 16.0 * rounding, p.primary.with_alpha(0.13 * near));
        ui.p.outline(
            r,
            16.0 * rounding,
            1.8,
            p.primary.with_alpha((0.45 + 0.55 * ripple) * near),
        );
    }
    // Where the items will land: lit, with a bright, breathing edge.
    let breath = 0.5 + 0.5 * (time * 5.0).sin();
    for target in targets {
        let r = target.inset(5.0);
        ui.p.glow(
            r,
            18.0 * rounding,
            p.primary.with_alpha((0.6 + 0.3 * breath) * fade),
            22.0,
        );
        ui.p.rect(r, 18.0 * rounding, p.primary.with_alpha(0.3 * fade));
        ui.p.outline(
            r,
            16.0 * rounding,
            2.2,
            p.primary.with_alpha((0.75 + 0.25 * breath) * fade),
        );
    }
}

/// The outline through these corners, each rounded by its own radius.
fn rounded_shape(corners: &[(f32, f32, f32)]) -> Vec<(f32, f32)> {
    const STEPS: usize = 8;
    let n = corners.len();
    let mut points = Vec::with_capacity(n * (STEPS + 1));
    for (i, &(x, y, radius)) in corners.iter().enumerate() {
        // Where the curve leaves each side: never past its middle.
        let towards = |(ox, oy, _): (f32, f32, f32)| {
            let (dx, dy) = (ox - x, oy - y);
            let length = dx.hypot(dy).max(1.0e-3);
            let k = radius.min(length / 2.0) / length;
            (x + dx * k, y + dy * k)
        };
        let from = towards(corners[(i + n - 1) % n]);
        let to = towards(corners[(i + 1) % n]);
        for step in 0..=STEPS {
            let t = step as f32 / STEPS as f32;
            let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            points.push((a * from.0 + b * x + c * to.0, a * from.1 + b * y + c * to.1));
        }
    }
    points
}

/// A folder drawn in the theme's colours: the back with its tab, a sheet
/// peeking out, and the front lit from the top; or all of it in clear glass.
fn themed_folder(ui: &mut Ui, r: Rect) {
    let p = *ui.pal;
    let r = r.inset(r.w * 0.06);
    let (w, h) = (r.w, r.h);
    let tab = Rect::new(r.x, r.y + h * 0.1, w * 0.46, h * 0.2);
    let back = Rect::new(r.x, r.y + h * 0.18, w, h * 0.72);
    let sheet = Rect::new(r.x + w * 0.1, r.y + h * 0.24, w * 0.8, h * 0.3);
    let front = Rect::new(r.x, r.y + h * 0.32, w, h * 0.6);
    let white = |a: f32| Color::rgba(1.0, 1.0, 1.0, a);
    let edge = Rect::new(front.x + w * 0.08, front.y + 1.5, front.w - w * 0.16, 1.5);
    if !ui.config.desktop.glass_folders {
        ui.p.rect(tab, h * 0.07, p.primary_container);
        ui.p.rect(back, h * 0.1, p.primary_container);
        ui.p.rect(sheet, h * 0.05, p.on_primary_container.with_alpha(0.55));
        ui.p.glow(front, h * 0.1, Color::rgba(0.0, 0.0, 0.0, 0.25), 4.0);
        ui.p.rect_gradient(front, h * 0.1, p.primary, p.tertiary);
        ui.p.rect(edge, 0.75, white(0.35));
        return;
    }
    // Clear glass, like the glass clock: what is behind shows through, the
    // wallpaper moving or not, and the edges catch the light.
    let tab = (r.x + w * 0.40, r.x + w * 0.50);
    let (top, lid, floor) = (r.y + h * 0.10, r.y + h * 0.21, r.y + h * 0.90);
    let round = h * 0.09;
    let whole = Rect::new(r.x, top, w, floor - top);
    let back = rounded_shape(&[
        (r.x, top, round),
        (tab.0, top, round * 0.7),
        (tab.1, lid, round * 0.7),
        (r.right(), lid, round),
        (r.right(), floor, round),
        (r.x, floor, round),
    ]);
    ui.p.shape_glass(
        &back,
        whole,
        (p.primary.with_alpha(0.50), p.primary.with_alpha(0.16)),
    );
    // The sheet: crisp where it peeks out, lost in the frost of the front.
    let sheet = Rect::new(r.x + w * 0.11, r.y + h * 0.27, w * 0.78, h * 0.36);
    ui.p.rect_vgradient(sheet, h * 0.04, white(0.95), white(0.0));
    // The front, a little wider at its top as if it leaned out.
    let face = Rect::new(r.x, r.y + h * 0.37, w, h * 0.55);
    let lean = w * 0.025;
    let front = rounded_shape(&[
        (face.x - lean, face.y, round),
        (face.right() + lean, face.y, round),
        (face.right(), face.bottom(), round),
        (face.x, face.bottom(), round),
    ]);
    ui.p.shape_glass(
        &front,
        face,
        (
            white(0.34).mix(p.primary.with_alpha(0.5), 0.45),
            p.primary.with_alpha(0.22),
        ),
    );
}

/// An item of the Desktop folder: its icon and name, highlighted when
/// selected, and the hover effect chosen in the settings (`amount` 0–1).
pub(super) fn desk_icon(ui: &mut Ui, icon: &DeskIcon, r: Rect, amount: f32) {
    let p = *ui.pal;
    let effect = ui.config.desktop.hover_effect.as_str();
    let scale = icon_scale(ui.config.desktop.icon_size_px());
    if icon.selected {
        ui.p.rect(
            r.inset(2.0 * scale),
            10.0 * scale,
            p.primary.with_alpha(0.35),
        );
    }
    let a = amount.clamp(0.0, 1.0);
    let (grow, rise) = match effect {
        "lift" => (0.12 * a, -5.0 * scale * a),
        "tile" => (0.05 * a, 0.0),
        _ => (0.0, 0.0),
    };
    if a > 0.0 {
        match effect {
            "tile" => {
                let tile = r.inset(3.0 * scale);
                ui.p.rect(tile, 14.0 * scale, p.surface_container_high.fade(0.55 * a));
                ui.p.rect_vgradient(
                    tile,
                    14.0 * scale,
                    p.on_surface.with_alpha(0.12 * a),
                    p.on_surface.with_alpha(0.0),
                );
            }
            "none" if !icon.selected => ui.p.rect(
                r.inset(2.0 * scale),
                10.0 * scale,
                p.on_surface.with_alpha(0.14 * a),
            ),
            _ => {}
        }
    }
    let side = ui.config.desktop.icon_size_px() as f32 * (1.0 + grow);
    let image_rect = Rect::new(
        r.x + (r.w - side) / 2.0,
        r.y + 6.0 * scale + rise - (side - ui.config.desktop.icon_size_px() as f32) / 2.0,
        side,
        side,
    );
    if a > 0.0 {
        match effect {
            "lift" => {
                // A shadow that stays on the desk as the icon rises.
                let shadow = Rect::new(
                    image_rect.x + 6.0 * scale,
                    r.y + 6.0 * scale + side - 6.0 * scale,
                    image_rect.w - 12.0 * scale,
                    8.0 * scale,
                );
                ui.p.glow(
                    shadow,
                    4.0 * scale,
                    Color::rgba(0.0, 0.0, 0.0, 0.45 * a),
                    8.0 * scale,
                );
            }
            "glow" => {
                ui.p.glow(
                    image_rect.inset(4.0 * scale),
                    side / 2.0,
                    p.primary.with_alpha(0.7 * a),
                    16.0 * scale * a,
                );
            }
            _ => {}
        }
    }
    if icon.folder && ui.config.desktop.themed_folders {
        themed_folder(ui, image_rect);
    } else {
        match ui.state.icons.get(&icon.id) {
            Some(image) => {
                ui.p.image_fit(state::image_key(&icon.id), &image, image_rect)
            }
            None => ui.p.rect(
                image_rect.inset(6.0 * scale),
                8.0 * scale,
                p.surface_container_high,
            ),
        }
    }
    let label = Rect::new(
        r.x + 2.0 * scale,
        image_rect.bottom() + 2.0 * scale,
        r.w - 4.0 * scale,
        r.bottom() - image_rect.bottom() - 4.0 * scale,
    );
    let style = TextStyle::new(icon_label_font_size(ui.config.desktop.icon_size_px()))
        .weight(500.0)
        .center()
        .wrap();
    // A soft shadow keeps names readable on any wallpaper.
    let shadow = Color::rgba(0.0, 0.0, 0.0, 0.75);
    ui.p.text(
        &icon.name,
        Rect::new(label.x + scale, label.y + scale, label.w, label.h),
        style,
        shadow,
    );
    ui.p.text(&icon.name, label, style, Color::rgba(1.0, 1.0, 1.0, 1.0));
}
