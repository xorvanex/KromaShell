use std::time::Instant;

use kromashell_config::Widget;
use kromashell_core::geom::Rect;
use kromashell_theme::{Color, Palette};

use crate::{render::paint::TextStyle, state, ui::Ui};

/// The theme colour a widget is drawn in, and the one on top of it.
pub(super) fn accent(ui: &Ui, widget: &Widget) -> (Color, Color, Color) {
    let p = ui.pal;
    // A colour of the user's own: dark or light text on it, as it reads.
    if let Some(rgb) = kromashell_config::parse_hex(&widget.color) {
        let main = Color::from_u32(rgb);
        let on = if luma(main) > 0.55 {
            Color::rgba(0.08, 0.08, 0.1, 1.0)
        } else {
            Color::rgba(1.0, 1.0, 1.0, 1.0)
        };
        return (main, on, main.with_alpha(0.3));
    }
    match widget.color.as_str() {
        "secondary" => (p.secondary, p.on_secondary, p.secondary_container),
        "tertiary" => (p.tertiary, p.on_tertiary, p.tertiary_container),
        _ => (p.primary, p.on_primary, p.primary_container),
    }
}

/// Seconds since the shell started, for animations that run on their own.
pub(super) fn anim_time(now: Instant) -> f32 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    now.duration_since(*START.get_or_init(Instant::now))
        .as_secs_f32()
}

/// The card behind a widget: frosted wallpaper, a solid surface, or none.
pub(super) fn card(ui: &mut Ui, widget: &Widget, r: Rect, bounds: Rect) {
    let radius = ui.t.rounding.extra_large;
    let p = *ui.pal;
    match widget.background.as_str() {
        "none" => {}
        // The theme's own glass takes every card.
        _ if ui.p.glass.is_some() => liquid_glass(ui, r, radius, bounds),
        "liquid" => liquid_glass(ui, r, radius, bounds),
        "solid" => ui.p.rect(r, radius, p.surface_container.fade(0.92)),
        _ => {
            match still_backdrop(ui) {
                Some((generation, image)) => {
                    let key = state::image_key(&format!("desk-glass:{generation}"));
                    ui.p.image_window(key, &image, bounds, r, radius);
                    ui.p.rect(r, radius, p.surface.with_alpha(0.45));
                }
                None => ui.p.rect(r, radius, p.surface.with_alpha(0.5)),
            }
            ui.p.rect(r, radius, p.on_surface.with_alpha(0.03));
        }
    }
}

/// The blurred wallpaper for the frosted cards; `None` while the wallpaper
/// moves (Wallpaper Engine, a video): a still picture of it, or of the one
/// under it, would show behind the card as a second wallpaper.
pub(super) fn still_backdrop(
    ui: &Ui,
) -> Option<(u32, std::sync::Arc<kromashell_shell::icons::IconImage>)> {
    crate::ui::still_wallpaper(ui.config, ui.state)
        .then(|| ui.state.backdrop.clone())
        .flatten()
}

/// Liquid glass: the wallpaper seen through the card slightly magnified,
/// as through a lens, a little frost, light caught along the top edge and
/// rim, a shade at the bottom and a shadow under it.
pub(crate) fn liquid_glass(ui: &mut Ui, r: Rect, radius: f32, bounds: Rect) {
    if ui.p.lens(r, radius) {
        return;
    }
    let white = |a: f32| Color::rgba(1.0, 1.0, 1.0, a);
    let black = |a: f32| Color::rgba(0.0, 0.0, 0.0, a);
    ui.p.glow(
        Rect::new(r.x + 6.0, r.y + 10.0, r.w - 12.0, r.h - 6.0),
        radius,
        black(0.3),
        14.0,
    );
    // The wallpaper behind, magnified about the card's middle.
    let (cx, cy) = r.center();
    let zoom = 1.07;
    let lens = Rect::new(
        cx - (cx - bounds.x) * zoom,
        cy - (cy - bounds.y) * zoom,
        bounds.w * zoom,
        bounds.h * zoom,
    );
    // What is behind, as fresh as it gets: the sharp picture when there is
    // one (with a screen sample it is the capture itself, so it matches the
    // screen), the blurred copy as the fallback.
    let live = if !crate::ui::still_wallpaper(ui.config, ui.state) {
        None
    } else if let Some((g, i)) = ui.state.wallpaper.clone() {
        Some((false, g, i))
    } else {
        still_backdrop(ui).map(|(g, i)| (true, g, i))
    };
    match live {
        Some((true, generation, image)) => {
            // Only the blurred picture exists: it is the whole card.
            let key = state::image_key(&format!("desk-glass:{generation}"));
            ui.p.image_window(key, &image, bounds, r, radius);
        }
        Some((false, generation, image)) => {
            let key = state::image_key(&format!("desk-wallpaper:{generation}"));
            // Magnified about the card's middle. The bevel's extra bend at
            // the rim would need a real shader; one clean lens beats a
            // rim band that does not line up with the middle.
            ui.p.image_window(key, &image, lens, r, radius);
        }
        // A moving wallpaper shows through live, under a veil of the theme's
        // colour so the words on it read.
        None => ui.p.rect(r, radius, ui.pal.surface.with_alpha(0.3)),
    }
    // A little frost and the glass's own faint tint: the least of it, so the
    // refracted picture stays the star.
    if let Some((generation, image)) = still_backdrop(ui) {
        let key = state::image_key(&format!("desk-glass:{generation}"));
        ui.p.faded(0.07, |painter| {
            painter.image_window(key, &image, bounds, r, radius)
        });
    }
    ui.p.rect(r, radius, white(0.04));
    // Light caught on the top and a shade towards the bottom.
    ui.p.rect_vgradient(
        Rect::new(r.x, r.y, r.w, r.h * 0.45),
        radius,
        white(0.22),
        white(0.0),
    );
    ui.p.rect_vgradient(
        Rect::new(r.x, r.bottom() - r.h * 0.3, r.w, r.h * 0.3),
        radius,
        black(0.0),
        black(0.14),
    );
    // The rim, split like a prism: warm outside, cool inside, with a darker
    // line under them for thickness.
    ui.p.outline(
        r.inset(0.5),
        radius,
        1.3,
        Color::rgba(1.0, 0.62, 0.45, 0.42),
    );
    ui.p.outline(
        r.inset(1.6),
        radius - 1.1,
        0.9,
        Color::rgba(0.55, 0.78, 1.0, 0.45),
    );
    ui.p.outline(r.inset(2.6), radius - 2.0, 1.0, black(0.12));
    // A sheen along the top-left edge, brightest at the corner.
    ui.p.rect_gradient(
        Rect::new(r.x + radius * 0.6, r.y + 2.0, r.w * 0.5, 2.0),
        1.0,
        white(0.85),
        white(0.0),
    );
    ui.p.glow(
        Rect::new(r.x + 2.0, r.y + 2.0, r.w * 0.3, r.h * 0.15),
        radius * 0.4,
        white(0.10),
        16.0,
    );
}

// ---- clock ---------------------------------------------------------------

/// Draws a clock. Returns the only part of it the wallpaper's subject may
/// cover, when that is not all of it.

pub(super) fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + chars.as_str()
    })
}

// ---- music ---------------------------------------------------------------

pub(super) fn format_time(seconds: f32) -> String {
    let total = seconds.max(0.0) as u32;
    format!("{}:{:02}", total / 60, total % 60)
}

/// The size of a widget's times: the theme's small text at a usual width,
/// shrinking and growing with the room they have (`width`), so a small
/// player does not get big numbers.
pub(super) fn time_size(ui: &Ui, width: f32) -> f32 {
    ui.t.font.smaller * (width / 300.0).clamp(0.65, 1.3)
}

/// A compact player: the cover beside the names, the song as a row of bars
/// and the controls under them, in `r`. For panels outside the desktop

pub(super) fn style_sized(style: TextStyle, size: f32) -> TextStyle {
    TextStyle { size, ..style }
}

/// A colour's lightness, 0–1.
pub(super) fn luma(c: Color) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}

/// How light the wallpaper is under `r` (0 dark – 1 light), from its
/// blurred copy.
pub(super) fn backdrop_luma(ui: &Ui, bounds: Rect, r: Rect) -> Option<f32> {
    let (_, image) = ui.state.backdrop.clone()?;
    let (iw, ih) = (image.width as f32, image.height as f32);
    if iw < 1.0 || ih < 1.0 {
        return None;
    }
    let scale = (bounds.w / iw).max(bounds.h / ih);
    let ox = bounds.x + (bounds.w - iw * scale) / 2.0;
    let oy = bounds.y + (bounds.h - ih * scale) / 2.0;
    let mut total = 0.0;
    let mut n = 0.0;
    for sy in 0..5 {
        for sx in 0..5 {
            let x = r.x + r.w * (sx as f32 + 0.5) / 5.0;
            let y = r.y + r.h * (sy as f32 + 0.5) / 5.0;
            let px = (((x - ox) / scale) as usize).min(image.width as usize - 1);
            let py = (((y - oy) / scale) as usize).min(image.height as usize - 1);
            let o = (py * image.width as usize + px) * 4;
            if let Some(p) = image.bgra.get(o..o + 3) {
                let (b, g, rr) = (f32::from(p[0]), f32::from(p[1]), f32::from(p[2]));
                total += (0.2126 * rr + 0.7152 * g + 0.0722 * b) / 255.0;
                n += 1.0;
            }
        }
    }
    (n > 0.0).then(|| total / n)
}

/// The palette a widget is drawn with: the theme's over its own card; on
/// the bare wallpaper (no card, or clear liquid glass), whichever of the
/// light and dark palettes reads over what lies behind it.
pub(super) fn palette_for(
    ui: &Ui,
    widget: &Widget,
    bounds: Rect,
    r: Rect,
    palettes: (Palette, Palette, bool),
) -> Palette {
    let (theme, other, dark) = palettes;
    let (dark_p, light_p) = if dark { (theme, other) } else { (other, theme) };
    let on_wallpaper = matches!(widget.background.as_str(), "none" | "liquid");
    if widget.kind == "lyrics" && widget.style == "beautiful" && !on_wallpaper {
        // Beautiful lyrics darken their card: light letters always.
        return dark_p;
    }
    if !on_wallpaper {
        return theme;
    }
    // What moves under it may be anything: the glass's veil is the theme's,
    // and with no card the letters are light, as the icons' names.
    if !crate::ui::still_wallpaper(ui.config, ui.state) {
        return if widget.background == "liquid" {
            theme
        } else {
            dark_p
        };
    }
    match backdrop_luma(ui, bounds, r) {
        Some(l) if l < 0.55 => dark_p,
        Some(_) => light_p,
        None => theme,
    }
}
