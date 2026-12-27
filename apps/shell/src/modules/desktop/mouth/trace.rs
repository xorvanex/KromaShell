//! Line-only / neon rendering and hidden-line clipping for the singing mouth,
//! plus the tongue geometry.

use std::f32::consts::PI;

use kromashell_core::geom::Rect;
use kromashell_theme::Color;

use super::{FEET, FOLDS, INK, Jaw, Point, Pose, TEETH, rgb, soft};
use crate::ui::Ui;

/// A shape that hides the lines behind it, and the box around it.
pub(super) struct Front {
    pub(super) outline: Vec<Point>,
    from: Point,
    to: Point,
}

impl Front {
    pub(super) fn new(outline: Vec<Point>) -> Self {
        let far = (f32::MAX, f32::MIN);
        let (x, y) = outline.iter().fold((far, far), |(x, y), p| {
            ((x.0.min(p.0), x.1.max(p.0)), (y.0.min(p.1), y.1.max(p.1)))
        });
        Self {
            outline,
            from: (x.0, y.0),
            to: (x.1, y.1),
        }
    }

    fn hides(&self, (x, y): Point) -> bool {
        if x < self.from.0 || x > self.to.0 || y < self.from.1 || y > self.to.1 {
            return false;
        }
        let mut inside = false;
        let mut before = self.outline[self.outline.len() - 1];
        for &now in &self.outline {
            if (now.1 > y) != (before.1 > y)
                && x < (before.0 - now.0) * (y - now.1) / (before.1 - now.1) + now.0
            {
                inside = !inside;
            }
            before = now;
        }
        inside
    }
}

/// The parts of `line` that nothing in `fronts` hides.
pub(super) fn seen(line: &[Point], fronts: &[Front]) -> Vec<Vec<Point>> {
    let hidden = |p: Point| fronts.iter().any(|f| f.hides(p));
    let mut parts = Vec::new();
    let mut part: Vec<Point> = Vec::new();
    let mut before: Option<(Point, bool)> = None;
    for &now in line {
        let covered = hidden(now);
        if let Some((last, was)) = before
            && was != covered
        {
            // Where it goes behind, or comes out: closer each time.
            let (mut out, mut under) = if covered { (last, now) } else { (now, last) };
            for _ in 0..6 {
                let middle = ((out.0 + under.0) / 2.0, (out.1 + under.1) / 2.0);
                if hidden(middle) {
                    under = middle;
                } else {
                    out = middle;
                }
            }
            part.push(out);
            if covered {
                parts.push(std::mem::take(&mut part));
            }
        }
        if !covered {
            part.push(now);
        }
        before = Some((now, covered));
    }
    parts.push(part);
    parts.retain(|p| p.len() > 1);
    parts
}

/// Points of a tooth's outline along its edge, before its free end.
const ROOT: usize = 4;

/// The mouth as a drawing in one colour, with nothing filled: what is
/// behind a tooth is left out, so no line crosses another.
pub(super) fn trace(ui: &mut Ui, r: Rect, jaw: &Jaw, pose: &Pose, colour: Color, width: f32) {
    let teeth = |all: &[(f32, f32, &[Point])], above: bool| -> Vec<Front> {
        [-1.0, 1.0]
            .into_iter()
            .flat_map(|side| {
                all.iter()
                    .filter(|tooth| !jaw.hides(tooth.0))
                    .map(move |&(from, to, end)| jaw.tooth(from, to, end, above, side))
            })
            .map(Front::new)
            .collect()
    };
    let mut fronts = teeth(&TEETH, true);
    let feet = teeth(&FEET, false);
    let thin = (width * 0.55).max(0.8);
    let mut lines: Vec<Vec<Point>> = Vec::new();
    for tooth in &fronts {
        lines.push(tooth.outline[ROOT..].to_vec());
    }
    for tooth in &feet {
        lines.extend(seen(&tooth.outline[ROOT..], &fronts));
    }
    let upper = fronts.len();
    fronts.extend(feet);
    let across = |n: usize| n as f32 / 20.0 - 1.0;
    let rim = |y: &dyn Fn(f32) -> f32| -> Vec<Point> {
        (0..=40)
            .map(|n| jaw.on((across(n), y(across(n)))))
            .collect()
    };
    lines.push(rim(&|x| jaw.upper(x)));
    if jaw.shut < 1.0 {
        // The fangs come out over it as it shuts.
        lines.extend(seen(&rim(&|x| jaw.lower(x)), &fronts[..upper]));
    }
    let (mut tongue, mut furrow) = (Vec::new(), Vec::new());
    if jaw.tongue >= 0.03 {
        // Its top; the rest is behind the teeth.
        tongue = seen(&tongue_shape(jaw, 1.0)[..=32], &fronts);
        furrow = seen(&soft(&tongue_furrow(jaw), 8), &fronts);
    }
    // The eye's lines, those behind the glint left out.
    let mut faint = Vec::new();
    if let Some(eye) = &pose.eye {
        let eye = jaw.eye(eye);
        lines.extend([eye.high, eye.low, eye.iris]);
        faint = eye.folds;
        faint.extend(eye.threads.1);
        let glint: Vec<Front> = eye.glint.into_iter().map(Front::new).collect();
        lines.extend(seen(&eye.pupil, &glint));
        lines.extend(glint.into_iter().map(|g| g.outline));
    }
    let folds = |n: usize| -> Vec<Vec<Point>> {
        if jaw.shut > 0.9 {
            return Vec::new();
        }
        [-1.0, 1.0]
            .into_iter()
            .flat_map(|side| seen(&jaw.fold(n, side), &fronts))
            .collect()
    };
    ui.p.polylines(&faint, &[(thin, colour.with_alpha(0.75))]);
    for (furrow, strong) in jaw.furrows() {
        ui.p.polylines(&[furrow], &[(thin, colour.with_alpha(0.8 * strong))]);
    }
    if !pose.neon {
        for n in 0..FOLDS {
            let faint =
                colour.with_alpha((0.65 - 0.4 * n as f32 / FOLDS as f32) * (1.0 - jaw.shut));
            ui.p.polylines(&folds(n), &[(thin, faint)]);
        }
        ui.p.polylines(&furrow, &[(thin, colour.with_alpha(0.7))]);
        ui.p.polylines(&tongue, &[(width * 0.8, colour)]);
        ui.p.polylines(&lines, &[(width, colour)]);
        return;
    }
    // The tube: a pale core and its light around it, as far as it reaches.
    let power = 0.7 + 0.45 * pose.open;
    // A dark colour has no light to give: its core stays dark.
    let bright = colour.r.max(colour.g).max(colour.b);
    let core = colour.mix(rgb(1.0, 1.0, 1.0), 0.65 * bright);
    // Fewer folds, further apart: their light would fill the cheeks.
    let far: Vec<Vec<Point>> = (0..FOLDS)
        .step_by(2)
        .flat_map(folds)
        .chain(furrow)
        .collect();
    let faint = colour.with_alpha(0.6 * (1.0 - jaw.shut));
    ui.p.polylines(&far, &[(thin, faint)]);
    lines.extend(tongue);
    let light = (width * 2.0, colour.with_alpha((0.85 * power).min(1.0)));
    ui.p.glow_lines(&lines, r, reach(width) / 3.4, light);
    let near = colour.with_alpha((0.35 * power).min(1.0));
    ui.p.polylines(&lines, &[(width * 1.7, near), (width * 0.8, core)]);
}

/// How far the light of a neon line of `width` gets.
pub(super) fn reach(width: f32) -> f32 {
    (width * 4.5).min(20.0)
}

/// The furrow along the tongue.
fn tongue_furrow(jaw: &Jaw) -> [Point; 2] {
    let top = jaw.lower(0.0) - 0.15 * jaw.down - jaw.tongue * 0.68;
    [(0.0, top), (0.0, jaw.lower(0.0) - 0.12)].map(|p| jaw.on(p))
}

/// Its outline, `scale` of its size.
pub(super) fn tongue_shape(jaw: &Jaw, scale: f32) -> Vec<Point> {
    const HALF: f32 = 0.5;
    let mut out: Vec<Point> = (0..=32)
        .map(|n| {
            // Even around its sides, where it bends the most.
            let turn = PI * (1.0 - n as f32 / 32.0);
            let (sin, cos) = turn.sin_cos();
            let dome = sin.max(0.0).powf(0.6) - 0.13 * (1.0 - cos.abs()).powi(3);
            let x = cos * HALF * scale;
            let floor = jaw.lower(0.0) - 0.15 * jaw.down;
            (x, floor - jaw.tongue * dome * scale)
        })
        .collect();
    out.extend((0..=8).map(|n| {
        let x = HALF * scale * (1.0 - n as f32 / 4.0);
        (x, jaw.lower(x))
    }));
    out.into_iter().map(|p| jaw.on(p)).collect()
}

/// The tongue, lying on the jaw behind the lower teeth.
pub(super) fn tongue(ui: &mut Ui, jaw: &Jaw, main: Color, line: f32) {
    if jaw.tongue < 0.03 {
        return;
    }
    let black = rgb(0.0, 0.0, 0.0);
    ui.p.shape(
        &tongue_shape(jaw, 1.0),
        main,
        main.mix(black, 0.45),
        Some((line * 0.8, INK)),
    );
    let light = main.mix(rgb(1.0, 1.0, 1.0), 0.3);
    ui.p.shape(
        &tongue_shape(jaw, 0.76),
        light.with_alpha(0.6),
        light.with_alpha(0.0),
        None,
    );
    let dark = main.mix(black, 0.55).with_alpha(0.6);
    ui.p.polyline(&tongue_furrow(jaw), line * 1.4, dark);
}
