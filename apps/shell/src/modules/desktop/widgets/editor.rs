use kromashell_core::geom::Rect;
use kromashell_theme::Color;

use crate::{
    actions::{Action, Desk},
    icons,
    render::paint::TextStyle,
    state,
    strings::text,
    ui::Ui,
};

use super::{GRID, KINDS, common::liquid_glass};

// ---- edit mode -----------------------------------------------------------

pub(super) fn grid(ui: &mut Ui, bounds: Rect) {
    // Thousands of dots each frame made editing stutter: they are drawn
    // once into a picture (at the screen's real pixels) and that is shown.
    let dot = ui.pal.on_surface.with_alpha(0.12);
    let scale = ui.p.dpi_scale();
    let (w, h) = (
        (bounds.w * scale).ceil() as u32,
        (bounds.h * scale).ceil() as u32,
    );
    let name = format!("edit-grid:{w}x{h}:{}:{scale}", dot.hex());
    let image = GRID_PICTURE.with(|cell| {
        let mut cell = cell.borrow_mut();
        match cell.as_ref() {
            Some((made, image)) if *made == name => image.clone(),
            _ => {
                let image = std::sync::Arc::new(grid_picture(w, h, scale, dot));
                *cell = Some((name.clone(), image.clone()));
                image
            }
        }
    });
    ui.p.image(state::image_key(&name), &image, bounds, 0.0);
}

thread_local! {
    /// The editor's grid as a picture, and what it was made for.
    static GRID_PICTURE: std::cell::RefCell<Option<(String, std::sync::Arc<kromashell_shell::icons::IconImage>)>> =
        const { std::cell::RefCell::new(None) };
}

/// The editor's dots, `w`×`h` pixels at `scale`, in `dot`'s colour.
fn grid_picture(w: u32, h: u32, scale: f32, dot: Color) -> kromashell_shell::icons::IconImage {
    let mut bgra = vec![0u8; w as usize * h as usize * 4];
    let step = GRID * 4.0 * scale;
    let radius = 1.2 * scale;
    let mut y = step;
    while y < h as f32 {
        let mut x = step;
        while x < w as f32 {
            let (x0, x1) = (
                (x - radius - 1.0).max(0.0) as u32,
                ((x + radius + 1.0) as u32).min(w),
            );
            let (y0, y1) = (
                (y - radius - 1.0).max(0.0) as u32,
                ((y + radius + 1.0) as u32).min(h),
            );
            for py in y0..y1 {
                for px in x0..x1 {
                    let d = ((px as f32 + 0.5 - x).powi(2) + (py as f32 + 0.5 - y).powi(2)).sqrt();
                    let cover = (radius + 0.5 - d).clamp(0.0, 1.0);
                    if cover <= 0.0 {
                        continue;
                    }
                    let a = dot.a * cover;
                    let o = (py as usize * w as usize + px as usize) * 4;
                    // Premultiplied.
                    bgra[o] = (dot.b * a * 255.0) as u8;
                    bgra[o + 1] = (dot.g * a * 255.0) as u8;
                    bgra[o + 2] = (dot.r * a * 255.0) as u8;
                    bgra[o + 3] = (a * 255.0) as u8;
                }
            }
            x += step;
        }
        y += step;
    }
    kromashell_shell::icons::IconImage {
        width: w,
        height: h,
        bgra,
    }
}

/// Size of the resize grip in the bottom-right corner.
pub fn grip(r: Rect) -> Rect {
    Rect::new(r.right() - 22.0, r.bottom() - 22.0, 22.0, 22.0)
}

pub(super) fn handles(ui: &mut Ui, r: Rect, focused: bool) {
    let p = *ui.pal;
    let radius = ui.t.rounding.extra_large;
    if focused {
        // Chosen: lit in the accent, with the corner to resize it.
        ui.p.glow(r, radius, p.primary.with_alpha(0.45), 12.0);
        ui.p.outline(r.inset(-3.0), radius + 3.0, 2.0, p.primary);
        let g = grip(r);
        let (cx, cy) = (g.right() - 6.0, g.bottom() - 6.0);
        ui.p.circle(cx, cy, 9.0, p.primary);
        ui.p.line(
            (cx - 3.5, cy + 1.5),
            (cx + 1.5, cy - 3.5),
            1.6,
            p.on_primary,
        );
        ui.p.line(
            (cx - 0.5, cy + 3.0),
            (cx + 3.0, cy - 0.5),
            1.6,
            p.on_primary,
        );
    } else {
        ui.p.outline(
            r.inset(-2.0),
            radius + 2.0,
            1.2,
            Color::rgba(1.0, 1.0, 1.0, 0.35),
        );
        if ui.hovered(r) {
            ui.p.rect(r, radius, Color::rgba(1.0, 1.0, 1.0, 0.06));
        }
    }
}

/// The bar of buttons that adds widgets and ends editing: liquid glass,
/// each kind with its icon.
/// The editor's toolbar, at the bottom of the part of the screen the bar
/// and frame leave free (above a bottom bar, not under it).
pub(super) fn toolbar(ui: &mut Ui, bounds: Rect, safe: Rect, screen: u32) -> Rect {
    let p = *ui.pal;
    let s = text();
    let kinds: [(&str, char); KINDS.len()] = [
        (s.w_clock, icons::SCHEDULE),
        (s.w_music, icons::MUSIC_NOTE),
        (crate::strings::word("lyrics"), icons::CHAT),
        (s.w_calendar, icons::APPS),
        (s.w_notes, icons::CONTENT_PASTE),
        (s.w_system, icons::MEMORY),
        ("Claude", icons::TERMINAL),
        (crate::strings::word("visualizer"), icons::GRAPHIC_EQ),
        (crate::strings::word("w_date"), icons::APPS),
        (crate::strings::word("w_text"), icons::EDIT),
    ];
    let style = TextStyle::new(13.0).weight(600.0);
    let chip_h = 40.0;
    let mut widths: Vec<f32> = kinds
        .iter()
        .map(|(name, _)| ui.p.measure(name, style).0 + 46.0)
        .collect();
    widths.push(ui.p.measure(s.desk_done, style).0 + 36.0);
    let gap = 8.0;
    let around = gap * (widths.len() as f32 - 1.0) + 20.0;
    // On a narrow screen only the icons stay.
    let named = widths.iter().sum::<f32>() + around <= safe.w - 16.0;
    if !named {
        widths[..kinds.len()].fill(chip_h);
    }
    let total: f32 = widths.iter().sum::<f32>() + around;
    let bar = Rect::new(
        safe.x + (safe.w - total) / 2.0,
        safe.bottom() - chip_h - 20.0 - 24.0,
        total,
        chip_h + 20.0,
    );
    ui.p.glow(bar, bar.h / 2.0, Color::rgba(0.0, 0.0, 0.0, 0.4), 16.0);
    liquid_glass(ui, bar, bar.h / 2.0, bounds);
    ui.p.rect(bar, bar.h / 2.0, p.surface_container.fade(0.6));
    let mut x = bar.x + 10.0;
    for (i, (name, glyph)) in kinds.iter().enumerate() {
        let chip = Rect::new(x, bar.y + 10.0, widths[i], chip_h);
        ui.p.rect(chip, chip_h / 2.0, p.on_surface.with_alpha(0.08));
        ui.button(
            chip,
            chip_h / 2.0,
            p.on_surface,
            Action::Desk(Desk::Add(KINDS[i].to_string(), screen)),
        );
        ui.p.icon(
            *glyph,
            chip.x + 20.0,
            chip.y + chip_h / 2.0,
            18.0,
            1.0,
            p.primary,
        );
        if named {
            ui.p.text(
                name,
                Rect::new(chip.x + 34.0, chip.y, widths[i] - 40.0, chip_h),
                style,
                p.on_surface,
            );
        }
        x += widths[i] + gap;
    }
    let done = Rect::new(x, bar.y + 10.0, widths[kinds.len()], chip_h);
    ui.p.glow(done, chip_h / 2.0, p.primary.with_alpha(0.4), 8.0);
    ui.p.rect(done, chip_h / 2.0, p.primary);
    ui.button(
        done,
        chip_h / 2.0,
        p.on_primary,
        Action::Desk(Desk::Edit(false)),
    );
    ui.p.text(s.desk_done, done, style.center(), p.on_primary);
    bar
}
