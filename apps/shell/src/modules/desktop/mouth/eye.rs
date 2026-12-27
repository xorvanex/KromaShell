//! The eye above the singing mouth: blink timing, eyelid curves, iris threads,
//! veins, shades and glints.

use std::f32::consts::PI;

use kromashell_theme::Color;

use super::{Eye, INK, Jaw, Point, rgb, soft};
use crate::ui::Ui;

/// Seconds in which there is one blink, or two in a row.
pub(super) const BLINK_EVERY: f32 = 4.0;
/// How long one takes.
pub(super) const BLINK: f32 = 0.34;

/// Where the blinks start in the turn of `clock`: never at the same time.
pub(super) fn blinks(turn: f32) -> [f32; 2] {
    let chance = |n: f32| ((turn * 12.9898 + n * 78.233).sin() * 43_758.547).rem_euclid(1.0);
    let first = turn * BLINK_EVERY + 0.3 + chance(1.0) * 2.4;
    // Sometimes it blinks again at once.
    let second = if chance(2.0) > 0.72 {
        first + 0.44
    } else {
        first
    };
    [first, second]
}

/// How shut the lids are at `clock`: quick to fall, slower to rise.
pub(super) fn blink(clock: f32) -> f32 {
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    blinks((clock / BLINK_EVERY).floor())
        .into_iter()
        .map(|start| match clock - start {
            t if (0.0..0.09).contains(&t) => ease(t / 0.09),
            t if (0.09..0.13).contains(&t) => 1.0,
            t if (0.13..BLINK).contains(&t) => 1.0 - ease((t - 0.13) / (BLINK - 0.13)),
            _ => 0.0,
        })
        .fold(0.0, f32::max)
}

pub(super) struct EyeLines {
    pub(super) high: Vec<Point>,
    pub(super) low: Vec<Point>,
    pub(super) shades: [Vec<Point>; 2],
    /// From its edge in: the dark rim, the colour, and the light around the
    /// pupil.
    pub(super) iris: Vec<Point>,
    pub(super) ring: Vec<Point>,
    pub(super) heart: Vec<Point>,
    pub(super) pupil: Vec<Point>,
    /// The pale ones and the dark ones.
    pub(super) threads: (Vec<Vec<Point>>, Vec<Vec<Point>>),
    pub(super) veins: Vec<Vec<Point>>,
    pub(super) glint: Option<Vec<Point>>,
    pub(super) small: Option<Vec<Point>>,
    pub(super) folds: Vec<Vec<Point>>,
}

impl Jaw {
    /// The eye, above. It does not stretch with the mouth.
    pub(super) fn eye(&self, eye: &Eye) -> EyeLines {
        const HALF: f32 = 0.5;
        const LEVEL: f32 = -0.6;
        let open = eye.open.clamp(0.0, 1.0);
        // An almond: round over the eyeball, fine at the corners, highest a
        // little to one side.
        let arch = |x: f32, side: f32, sharp: f32| {
            let t = (x / HALF).clamp(-1.0, 1.0);
            let t = t + side * (1.0 - t * t);
            (1.0 - t * t).max(0.0).powf(sharp)
        };
        // The corners are not level either.
        let tilt = |x: f32| LEVEL - 0.014 * x / HALF;
        // The lower lid rises a little as the upper one falls.
        let low = |x: f32| tilt(x) + 0.125 * arch(x, 0.07, 0.85) * (0.55 + 0.45 * open);
        let high = |x: f32| {
            let top = tilt(x) - 0.29 * arch(x, -0.06, 0.72);
            low(x) + (top - low(x)) * open
        };
        let on = |(x, y): Point| (self.cx + x * self.unit, self.cy + y * self.unit);
        let along = |from: f32, to: f32, y: &dyn Fn(f32) -> f32| -> Vec<Point> {
            (0..=32)
                .map(|n| {
                    // Closer together at the corners, where it bends.
                    let t = 0.5 - 0.5 * (n as f32 / 32.0 * PI).cos();
                    let x = from + (to - from) * t;
                    on((x, y(x)))
                })
                .collect()
        };
        let between = |(x, y): Point| (x, y.clamp(high(x), low(x)));
        // What a round thing leaves between the lids.
        let round = |x: f32, y: f32, radius: f32| -> Vec<Point> {
            (0..=40)
                .map(|n| {
                    let (sin, cos) = (n as f32 / 20.0 * PI).sin_cos();
                    on(between((x + cos * radius, y + sin * radius)))
                })
                .collect()
        };
        let inside = |(x, y): Point| x.abs() < HALF && y > high(x) + 0.004 && y < low(x) - 0.004;
        let (x, y) = (eye.to.0 * 0.21, LEVEL - 0.075 + eye.to.1 * 0.07);
        const IRIS: f32 = 0.18;
        let pupil = 0.078 + 0.03 * eye.pupil;
        // The threads of the iris, from the pupil out, none like the next.
        let mut threads = (Vec::new(), Vec::new());
        for n in 0..44 {
            let uneven = |k: f32| ((n as f32 * 7.13 + k) * 3.7).sin() * 0.5 + 0.5;
            let turn = (n as f32 + 0.5 * uneven(1.0)) / 44.0 * 2.0 * PI;
            let at = |far: f32, turn: f32| {
                let (sin, cos) = turn.sin_cos();
                (x + cos * far, y + sin * far)
            };
            let from = at(pupil + 0.006 + 0.012 * uneven(2.0), turn);
            let to = at(IRIS * (0.72 + 0.22 * uneven(3.0)), turn + 0.05);
            if inside(from) && inside(to) {
                let into = if n % 2 == 0 {
                    &mut threads.0
                } else {
                    &mut threads.1
                };
                into.push(vec![on(from), on(to)]);
            }
        }
        // Fine veins, from the corners in.
        let mut veins = Vec::new();
        for side in [-1.0, 1.0] {
            for (up, long, wave) in [
                (-0.05, 0.17, 0.012),
                (0.0, 0.22, -0.014),
                (0.045, 0.14, 0.01),
            ] {
                let start = HALF * 0.93;
                let vein: Vec<Point> = [0.0, 0.35, 0.7, 1.0]
                    .iter()
                    .enumerate()
                    .map(|(n, t)| {
                        let bend = if n % 2 == 1 { wave } else { -wave };
                        (
                            side * (start - long * t),
                            tilt(side * start) + up * (0.25 + t) + 0.02 * t + bend,
                        )
                    })
                    .collect();
                if vein.iter().all(|&p| inside(p)) {
                    veins.push(soft(&vein.into_iter().map(on).collect::<Vec<_>>(), 4));
                }
            }
        }
        // The shade its lid leaves on the eyeball.
        let shade = |deep: f32| -> Vec<Point> {
            let mut out = along(-HALF, HALF, &high);
            let mut back = along(-HALF, HALF, &|x| {
                (high(x) + deep * arch(x, 0.0, 0.5)).min(low(x))
            });
            back.reverse();
            out.extend(back);
            out
        };
        let glint = (x + 0.055, y - 0.06);
        let small = (x - 0.06, y + 0.065);
        let shine = |(x, y): Point, radius: f32| {
            (inside((x, y - radius)) && inside((x, y + radius))).then(|| round(x, y, radius))
        };
        let corner = |side: f32| {
            let y = tilt(side * HALF);
            let line = [
                (side * HALF, y),
                (side * (HALF + 0.035), y + 0.02),
                (side * (HALF + 0.07), y + 0.06),
            ];
            soft(&line.map(on), 4)
        };
        EyeLines {
            high: along(-HALF, HALF, &high),
            low: along(-HALF, HALF, &low),
            shades: [shade(0.1), shade(0.055)],
            iris: round(x, y, IRIS),
            ring: round(x, y, IRIS * 0.84),
            heart: round(x, y, pupil + 0.03),
            pupil: round(x, y, pupil),
            threads,
            veins,
            // Gone when a lid would cut them.
            glint: shine(glint, 0.032),
            small: shine(small, 0.015),
            // The folds over the lid, those under the eye and the corners.
            folds: vec![
                along(-HALF * 0.86, HALF * 0.8, &|x| high(x) - 0.05 - 0.012 * open),
                along(-HALF * 0.5, HALF * 0.35, &|x| high(x) - 0.095 - 0.01 * open),
                along(-HALF * 0.62, HALF * 0.5, &|x| low(x) + 0.045),
                along(-HALF * 0.3, HALF * 0.42, &|x| low(x) + 0.08),
                corner(-1.0),
                corner(1.0),
            ],
        }
    }
}

/// Ink over the wallpaper itself, with a pale edge so a dark one shows it.
pub(super) fn ink_over(ui: &mut Ui, lines: &[Vec<Point>], width: f32, strong: f32) {
    let pale = rgb(0.92, 0.9, 0.92).with_alpha(0.4 * strong);
    let ink = INK.with_alpha(strong);
    ui.p.polylines(lines, &[(width * 2.2, pale), (width, ink)]);
}

/// The eye in ink and colour.
pub(super) fn draw(ui: &mut Ui, jaw: &Jaw, look: &Eye, colour: Color, line: f32) {
    let all = jaw.eye(look);
    let thin = (line * 0.55).max(0.8);
    let (black, white) = (rgb(0.012, 0.01, 0.014), rgb(1.0, 1.0, 1.0));
    ink_over(ui, &all.folds[..1], thin, 0.9);
    ink_over(ui, &all.folds[1..], thin * 0.8, 0.6);
    ink_over(ui, &[all.high.clone(), all.low.clone()], line, 1.0);
    let mut ball = all.high.clone();
    ball.extend(all.low.iter().rev());
    ui.p.shape(&ball, rgb(0.86, 0.82, 0.8), rgb(0.98, 0.95, 0.92), None);
    let hair = (line * 0.3).max(0.5);
    ui.p.polylines(&all.veins, &[(hair, rgb(0.75, 0.2, 0.2).with_alpha(0.4))]);
    // The iris: dark at its rim, bright below, where the light gets through.
    let (deep, bright) = (colour.mix(black, 0.72), colour.mix(white, 0.22));
    ui.p.shape(&all.iris, colour.mix(black, 0.8), deep, None);
    ui.p.shape(&all.ring, colour.mix(black, 0.45), bright, None);
    ui.p.polylines(
        &all.threads.1,
        &[(hair * 1.5, colour.mix(black, 0.7).with_alpha(0.55))],
    );
    ui.p.polylines(
        &all.threads.0,
        &[(hair * 1.2, colour.mix(white, 0.55).with_alpha(0.6))],
    );
    let warm = colour.mix(rgb(1.0, 0.8, 0.45), 0.45).with_alpha(0.35);
    ui.p.shape(&all.heart, warm, warm, None);
    ui.p.shape(&all.pupil, black, black, None);
    for shade in &all.shades {
        let dark = rgb(0.1, 0.03, 0.06).with_alpha(0.22);
        ui.p.shape(shade, dark, dark, None);
    }
    if let Some(glint) = &all.glint {
        ui.p.shape(glint, white, white, None);
    }
    if let Some(small) = &all.small {
        let soft = white.with_alpha(0.5);
        ui.p.shape(small, soft, soft, None);
    }
    ui.p.polylines(&[all.low], &[(line * 0.7, INK)]);
    ui.p.polylines(&[all.high], &[(line * 1.6, INK)]);
}
