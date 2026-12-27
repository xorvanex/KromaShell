//! A mouth that sings along: fangs, a tongue inside, no lips and an eye above, in ink and
//! colour over black. The whole of it says the words of what plays: it
//! shuts between syllables, with only its fangs out, drops its jaw with the voice, rounds for dark
//! vowels (o, u) and stretches for clear ones (e, i).
//!
//! Everything is drawn from curves in the mouth's own measure: −1 to 1 from
//! corner to corner, 0 at the corners' height, downwards positive.

mod eye;
mod trace;

use kromashell_core::geom::Rect;
use kromashell_theme::Color;

use crate::ui::Ui;

/// How the mouth is at a moment.
pub struct Pose {
    /// 0 the teeth together – 1 wide open.
    pub open: f32,
    /// 0 round – 1 stretched.
    pub wide: f32,
    pub tongue: Color,
    /// Only its line, in this colour, with nothing behind it.
    pub line: Option<Color>,
    /// That line as a neon tube, brighter with the voice.
    pub neon: bool,
    /// With an eye above it.
    pub eye: Option<Eye>,
}

/// The eye above the mouth at a moment.
#[derive(Clone, Copy)]
pub struct Eye {
    /// 0 its lids together – 1 wide open.
    pub open: f32,
    /// Where it looks: −1 left – 1 right, and −1 up – 1 down.
    pub to: (f32, f32),
    /// How large its pupil is, 0–1.
    pub pupil: f32,
}

impl Eye {
    /// It blinks now and then; its pupil beats with the sound. It looks `to`
    /// where it is told, and its lids go with it.
    pub fn new(level: f32, beat: f32, clock: f32, to: (f32, f32)) -> Self {
        let awake = (level * 6.0).clamp(0.0, 1.0);
        let lids = 0.8 + 0.14 * awake + 0.04 * beat - 0.16 * to.1.max(0.0) - 0.06 * to.1.min(0.0);
        Self {
            open: lids * (1.0 - eye::blink(clock)),
            // While it is awake it is never quite still.
            to: (to.0 + awake * 0.03 * (clock * 1.7).sin(), to.1),
            pupil: 0.15 + 0.1 * (clock * 0.8).sin() + 0.6 * awake * beat,
        }
    }
}

/// Seconds until the next blink; 0 during one.
pub fn until_blink(clock: f32) -> f32 {
    let turn = (clock / eye::BLINK_EVERY).floor();
    eye::blinks(turn)
        .into_iter()
        .chain(eye::blinks(turn + 1.0))
        // A frame more, to leave the eye open.
        .filter(|start| clock < start + eye::BLINK + 0.08)
        .map(|start| (start - clock).max(0.0))
        .fold(f32::MAX, f32::min)
}

pub(super) type Point = (f32, f32);

/// Folds in each cheek.
pub(super) const FOLDS: usize = 15;

pub(super) const INK: Color = Color::rgba(0.045, 0.03, 0.045, 1.0);

/// The right half of the upper edge, from the middle to the corner.
const UPPER: [Point; 6] = [
    (0.0, -0.325),
    (0.24, -0.32),
    (0.42, -0.28),
    (0.62, -0.17),
    (0.82, -0.04),
    (1.0, 0.0),
];
const LOWER: [Point; 7] = [
    (0.0, 0.58),
    (0.22, 0.555),
    (0.42, 0.48),
    (0.6, 0.38),
    (0.74, 0.25),
    (0.9, 0.09),
    (1.0, 0.01),
];

/// Upper teeth, right side: where each starts and ends on the edge, and its
/// free end, from the inside out.
pub(super) const TEETH: [(f32, f32, &[Point]); 5] = [
    (
        0.004,
        0.2,
        &[
            (0.008, -0.12),
            (0.03, -0.1),
            (0.1, -0.092),
            (0.17, -0.1),
            (0.196, -0.12),
        ],
    ),
    (
        0.208,
        0.37,
        &[
            (0.212, -0.13),
            (0.23, -0.108),
            (0.29, -0.1),
            (0.35, -0.108),
            (0.368, -0.13),
        ],
    ),
    (
        0.38,
        0.53,
        &[
            (0.378, -0.1),
            (0.392, 0.0),
            (0.415, 0.1),
            (0.47, 0.02),
            (0.52, -0.07),
        ],
    ),
    (0.54, 0.64, &[(0.535, -0.09), (0.56, -0.01), (0.61, -0.05)]),
    (0.65, 0.74, &[(0.63, -0.05), (0.66, 0.02), (0.72, -0.02)]),
];

/// Where the upper fangs start.
const FANG: f32 = 0.38;

/// Lower teeth, right side, the same way: they stand on the lower edge.
pub(super) const FEET: [(f32, f32, &[Point]); 6] = [
    (
        0.004,
        0.13,
        &[(0.008, 0.45), (0.03, 0.43), (0.1, 0.43), (0.127, 0.45)],
    ),
    (
        0.137,
        0.265,
        &[(0.14, 0.44), (0.16, 0.42), (0.235, 0.41), (0.262, 0.43)],
    ),
    (
        0.272,
        0.395,
        &[(0.275, 0.42), (0.295, 0.395), (0.365, 0.38), (0.392, 0.4)],
    ),
    (
        0.41,
        0.575,
        &[(0.41, 0.36), (0.45, 0.27), (0.48, 0.2), (0.53, 0.27)],
    ),
    (0.59, 0.67, &[(0.565, 0.27), (0.6, 0.21), (0.655, 0.25)]),
    (0.68, 0.755, &[(0.655, 0.2), (0.69, 0.14), (0.735, 0.18)]),
];

/// `y` of the edge at `x` (its right half; the left is the same).
fn edge(line: &[Point], x: f32) -> f32 {
    let x = x.abs().clamp(0.0, 1.0);
    let i = line
        .windows(2)
        .position(|w| x <= w[1].0)
        .unwrap_or(line.len() - 2);
    let (a, b) = (line[i], line[i + 1]);
    let t = ((x - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    // Through the points with the slope of their neighbours.
    let slope = |i: usize| {
        let (p, n) = (line[i.saturating_sub(1)], line[(i + 1).min(line.len() - 1)]);
        if i == 0 {
            0.0
        } else {
            (n.1 - p.1) / (n.0 - p.0)
        }
    };
    let (m0, m1) = (slope(i) * (b.0 - a.0), slope(i + 1) * (b.0 - a.0));
    let (t2, t3) = (t * t, t * t * t);
    a.1 * (2.0 * t3 - 3.0 * t2 + 1.0)
        + m0 * (t3 - 2.0 * t2 + t)
        + b.1 * (3.0 * t2 - 2.0 * t3)
        + m1 * (t3 - t2)
}

/// A soft line through `points`, `steps` between each two.
pub(super) fn soft(points: &[Point], steps: usize) -> Vec<Point> {
    let at = |i: isize| points[i.clamp(0, points.len() as isize - 1) as usize];
    let mut out = Vec::with_capacity(points.len() * steps);
    for i in 0..points.len() as isize - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for n in 0..steps {
            let t = n as f32 / steps as f32;
            let mix = |a: f32, b: f32, c: f32, d: f32| {
                0.5 * (2.0 * b
                    + (c - a) * t
                    + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
                    + (3.0 * b - a - 3.0 * c + d) * t * t * t)
            };
            out.push((mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1)));
        }
    }
    out.extend(points.last());
    out
}

pub(super) fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color::rgba(r, g, b, 1.0)
}

/// The mouth's measure in a pose, on the screen.
pub(super) struct Jaw {
    pub(super) cx: f32,
    pub(super) cy: f32,
    pub(super) unit: f32,
    /// How stretched it is, how far the upper edge rises and the jaw drops.
    pub(super) wide: f32,
    pub(super) up: f32,
    pub(super) down: f32,
    /// How high the tongue lies on the jaw.
    pub(super) tongue: f32,
    /// 1 with both edges together – 0 once it is open.
    pub(super) shut: f32,
    /// How marked the furrows beside it are.
    pub(super) smile: f32,
}

impl Jaw {
    fn new(r: Rect, pose: &Pose) -> Self {
        let open = pose.open.clamp(0.0, 1.0);
        let round = 1.0 - pose.wide.clamp(0.0, 1.0);
        // The widest and the most open it gets fit in the widget.
        // An eye needs its own room above.
        let above = if pose.eye.is_some() { 1.02 } else { 0.38 };
        let unit = (r.w / 2.28).min(r.h / (above + 0.79));
        // A shape shows the more, the more it is open.
        let shape = (open * 2.5).min(1.0);
        let apart = ((open - 0.03) / 0.25).clamp(0.0, 1.0);
        Self {
            shut: 1.0 - apart * apart * (3.0 - 2.0 * apart),
            cx: r.center().0,
            cy: r.y + (r.h - unit * (above + 0.74)) / 2.0 + unit * above,
            smile: shape * (0.35 + 0.65 * pose.wide.clamp(0.0, 1.0)),
            unit,
            wide: 0.93 + shape * (0.07 - 0.36 * round),
            up: 0.6 + 0.42 * open + 0.1 * shape * round,
            // A stretched mouth opens less than a round one.
            down: 0.2 + open * (0.86 + 0.16 * round),
            tongue: open * (0.26 - 0.1 * round),
        }
    }

    pub(super) fn upper(&self, x: f32) -> f32 {
        self.closed(x, edge(&UPPER, x) * self.up)
    }

    pub(super) fn lower(&self, x: f32) -> f32 {
        self.closed(x, edge(&LOWER, x) * self.down)
    }

    /// `y` of an edge at `x`, on its way to where both meet: a line nearly
    /// flat, a little higher in the middle, so it does not smile.
    fn closed(&self, x: f32, y: f32) -> f32 {
        let seam = 0.05 - 0.05 * (1.0 - x * x);
        y + (seam - y) * self.shut
    }

    pub(super) fn on(&self, (x, y): Point) -> Point {
        (self.cx + x * self.wide * self.unit, self.cy + y * self.unit)
    }

    /// A tooth's outline: along its edge, then around its free end, which
    /// never leaves the mouth.
    pub(super) fn tooth(
        &self,
        from: f32,
        to: f32,
        end: &[Point],
        above: bool,
        side: f32,
    ) -> Vec<Point> {
        let line = if above { &UPPER[..] } else { &LOWER[..] };
        let root = |x: f32| if above { self.upper(x) } else { self.lower(x) };
        // Shut, the upper fangs come out over the lower edge.
        let out_by = if above && from == FANG {
            self.shut
        } else {
            0.0
        };
        let mut out: Vec<Point> = (0..=4)
            .map(|n| {
                let x = to + (from - to) * n as f32 / 4.0;
                (x, root(x))
            })
            .collect();
        // Its length is its own, however open the mouth is.
        let mut free = vec![(from, root(from))];
        free.extend(end.iter().map(|&(x, y)| {
            let y = root(x) + (y - edge(line, x)) * (0.94 - 0.3 * out_by);
            let y = y.clamp(
                self.upper(x) + 0.012,
                (self.lower(x) - 0.012).max(self.upper(x) + 0.013) + out_by * 0.4,
            );
            (x, y)
        }));
        free.push((to, root(to)));
        out.extend(soft(&free, 5));
        out.into_iter()
            .map(|(x, y)| self.on((x * side, y)))
            .collect()
    }

    /// Whether the tooth that starts at `from` is behind the edges.
    pub(super) fn hides(&self, from: f32) -> bool {
        self.shut > 0.97 && from != FANG
    }

    /// A fold of a cheek, `n` from the inside to the corner.
    pub(super) fn fold(&self, n: usize, side: f32) -> Vec<Point> {
        let x = 0.63 + 0.024 * n as f32;
        let (top, bottom) = (self.upper(x), self.lower(x));
        // Not all as long, as by hand.
        let short = 0.05 + 0.13 * ((n * 7 % 5) as f32 / 5.0);
        let high = bottom - top;
        let fold = [
            (x, top + high * short * 0.4),
            (x - 0.012 * (high * 2.5).min(1.0), top + high * 0.5),
            (x, bottom - high * short),
        ]
        .map(|(x, y)| self.on((x * side, y)));
        soft(&fold, 4)
    }

    /// The furrows its expression leaves in the face: around each corner, and
    /// one under it. How strong each is goes with it.
    pub(super) fn furrows(&self) -> Vec<(Vec<Point>, f32)> {
        let mut out = Vec::with_capacity(8);
        if self.smile < 0.05 {
            return out;
        }
        for side in [-1.0, 1.0] {
            for n in 0..3 {
                let n = n as f32;
                // Pushed out, and longer, the more it stretches.
                let x = 1.02 + (0.022 + 0.024 * self.smile) * (n + 0.4);
                let long = (0.09 + 0.1 * self.smile) * (1.0 - 0.24 * n);
                let bend = 0.055 - 0.008 * n;
                let line = [
                    (x - bend, -long * 1.1),
                    (x - bend * 0.2, -long * 0.45),
                    (x, 0.02),
                    (x - bend * 0.3, long * 0.6),
                    (x - bend * 1.3, long * 1.25),
                ]
                .map(|(x, y)| self.on((x * side, y)));
                out.push((soft(&line, 4), self.smile * (1.0 - 0.27 * n)));
            }
            let under = [0.56, 0.64, 0.72, 0.8].map(|x| self.on((x * side, self.lower(x) + 0.06)));
            out.push((soft(&under, 4), self.smile * 0.8));
        }
        out
    }
}

/// The mouth in `r`.
pub fn draw(ui: &mut Ui, r: Rect, pose: &Pose) {
    let mut jaw = Jaw::new(r, pose);
    let line = (jaw.unit * 0.017).clamp(1.2, 6.0);
    if pose.neon {
        // Its light fits in the widget too.
        jaw = Jaw::new(r.inset(trace::reach(line)), pose);
    }
    let thin = (line * 0.55).max(0.8);
    let ink = Some((line, INK));
    if let Some(colour) = pose.line {
        return trace::trace(ui, r, &jaw, pose, colour, line);
    }

    for (furrow, strong) in jaw.furrows() {
        eye::ink_over(ui, &[furrow], thin, strong);
    }
    if let Some(look) = &pose.eye {
        eye::draw(ui, &jaw, look, pose.tongue, line);
    }
    let edge = |y: &dyn Fn(f32) -> f32| -> Vec<Point> {
        (0..=40)
            .map(|n| n as f32 / 20.0 - 1.0)
            .map(|x| jaw.on((x, y(x))))
            .collect()
    };
    eye::ink_over(
        ui,
        &[edge(&|x| jaw.upper(x)), edge(&|x| jaw.lower(x))],
        line,
        1.0,
    );

    // The inside, black.
    let across = |n: usize| n as f32 / 20.0 - 1.0;
    let mut inside: Vec<Point> = (0..=40)
        .map(|n| jaw.on((across(n), jaw.upper(across(n)))))
        .collect();
    inside.extend(
        (0..=40)
            .rev()
            .map(|n| jaw.on((across(n), jaw.lower(across(n))))),
    );
    let black = rgb(0.012, 0.01, 0.014);
    ui.p.shape(&inside, black, black, None);

    trace::tongue(ui, &jaw, pose.tongue, line);

    // The cheeks, stretched from edge to edge, with their folds in ink.
    for side in [-1.0, 1.0] {
        let bend = |t: f32| 0.56 + 0.05 * (1.0 - (2.0 * t - 1.0).powi(2));
        let mut cheek: Vec<Point> = (0..=8)
            .map(|n| {
                let x = 0.58 + 0.42 * n as f32 / 8.0;
                (x, jaw.upper(x))
            })
            .collect();
        cheek.extend((0..=8).rev().map(|n| {
            let x = 0.58 + 0.42 * n as f32 / 8.0;
            (x, jaw.lower(x))
        }));
        cheek.extend((1..8).map(|n| {
            let t = 1.0 - n as f32 / 8.0;
            let x = bend(t);
            (x, jaw.upper(x) + (jaw.lower(x) - jaw.upper(x)) * t)
        }));
        let cheek: Vec<Point> = cheek.iter().map(|&(x, y)| jaw.on((x * side, y))).collect();
        ui.p.shape(&cheek, rgb(0.13, 0.12, 0.14), black, None);
        for n in 0..FOLDS {
            let fold = jaw.fold(n, side);
            // Lost in the dark towards the corner.
            let pale = (0.5 - 0.4 * n as f32 / 14.0) * (1.0 - jaw.shut);
            let pale = rgb(0.86, 0.84, 0.86).with_alpha(pale);
            ui.p.polyline(&fold, thin, pale);
        }
    }

    let (ivory, shade) = (rgb(1.0, 0.985, 0.94), rgb(0.79, 0.72, 0.66));
    let (back, back_shade) = (rgb(0.87, 0.81, 0.74), rgb(0.6, 0.5, 0.47));
    for side in [-1.0, 1.0] {
        for (n, (from, to, end)) in FEET.into_iter().enumerate().rev() {
            if jaw.hides(from) {
                continue;
            }
            let tooth = jaw.tooth(from, to, end, false, side);
            let (top, bottom) = if n < 4 {
                (ivory, shade)
            } else {
                (back, back_shade)
            };
            ui.p.shape(&tooth, top, bottom, ink);
        }
    }
    let rim: Vec<Point> = (0..=40)
        .map(|n| jaw.on((across(n), jaw.lower(across(n)))))
        .collect();
    ui.p.polyline(&rim, line, INK);

    // The upper teeth last: shut, they close over the lower ones.
    for side in [-1.0, 1.0] {
        for (n, (from, to, end)) in TEETH.into_iter().enumerate().rev() {
            if jaw.hides(from) {
                continue;
            }
            let tooth = jaw.tooth(from, to, end, true, side);
            let (top, bottom) = if n < 3 {
                (shade, ivory)
            } else {
                (back_shade, back)
            };
            ui.p.shape(&tooth, top, bottom, ink);
        }
    }
    let rim: Vec<Point> = (0..=40)
        .map(|n| jaw.on((across(n), jaw.upper(across(n)))))
        .collect();
    ui.p.polyline(&rim, line, INK);
}

/// How open it is with a voice this strong: shut without one.
pub fn opening(voice: f32, gain: f32) -> f32 {
    (voice * gain).clamp(0.0, 1.0).powf(0.85)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eye::BLINK;
    use trace::{Front, seen, tongue_shape};

    fn jaw(open: f32, wide: f32) -> Jaw {
        let pose = Pose {
            open,
            wide,
            tongue: INK,
            line: None,
            neon: false,
            eye: None,
        };
        Jaw::new(Rect::new(0.0, 0.0, 360.0, 220.0), &pose)
    }

    #[test]
    fn it_stays_in_its_place() {
        for open in [0.0, 0.5, 1.0] {
            for wide in [0.0, 1.0] {
                let jaw = jaw(open, wide);
                let mut all: Vec<Point> = UPPER
                    .iter()
                    .map(|&(x, _)| jaw.on((x, jaw.upper(x))))
                    .collect();
                all.extend(LOWER.iter().map(|&(x, _)| jaw.on((x, jaw.lower(x)))));
                for (x, y) in all {
                    assert!((0.0..=360.0).contains(&x), "x {x} at {open} {wide}");
                    assert!((0.0..=220.0).contains(&y), "y {y} at {open} {wide}");
                }
            }
        }
    }

    #[test]
    fn teeth_never_leave_the_mouth() {
        for open in [0.3, 1.0] {
            let jaw = jaw(open, 0.5);
            for (x, y) in TEETH.into_iter().flat_map(|(_, _, end)| end) {
                assert!(jaw.upper(*x) < jaw.lower(*x), "{x} {y} {open}");
            }
            for (from, to, end) in TEETH {
                for (_, y) in jaw.tooth(from, to, end, true, 1.0) {
                    let low = jaw.on((0.0, jaw.lower(0.0))).1;
                    assert!(y.is_finite() && y < low);
                }
            }
        }
    }

    /// A point that is not a number would leave the whole of it out.
    #[test]
    fn the_tongue_lies_inside() {
        for (open, wide) in [(0.2, 0.5), (1.0, 0.0), (1.0, 1.0)] {
            let jaw = jaw(open, wide);
            let (top, bottom) = (
                jaw.on((0.0, jaw.upper(0.0))).1,
                jaw.on((0.0, jaw.lower(0.0))).1,
            );
            for (x, y) in tongue_shape(&jaw, 1.0) {
                assert!(x.is_finite() && y > top && y <= bottom + 0.01, "{x} {y}");
            }
        }
    }

    /// A line that goes behind a square comes out at its other side.
    #[test]
    fn what_is_behind_is_left_out() {
        let square = Front::new(vec![(2.0, -1.0), (4.0, -1.0), (4.0, 1.0), (2.0, 1.0)]);
        let line: Vec<Point> = (0..=6).map(|x| (x as f32, 0.0)).collect();
        let parts = seen(&line, &[square]);
        assert_eq!(parts.len(), 2, "{parts:?}");
        let (end, start) = (parts[0][parts[0].len() - 1].0, parts[1][0].0);
        assert!((end - 2.0).abs() < 0.05 && (start - 4.0).abs() < 0.05);
        assert_eq!(seen(&line, &[]), vec![line]);
    }

    /// In silence both edges are one line that does not smile, and only the
    /// upper fangs come out.
    #[test]
    fn shut_only_the_fangs_show() {
        let jaw = jaw(opening(0.0, 1.0), 0.5);
        for n in 0..=20 {
            let x = n as f32 / 20.0;
            assert!((jaw.upper(x) - jaw.lower(x)).abs() < 1e-5);
            assert!(jaw.upper(x) <= jaw.upper(1.0) + 1e-5, "smiles at {x}");
        }
        let left: Vec<f32> = TEETH
            .iter()
            .map(|t| t.0)
            .chain(FEET.iter().map(|t| t.0))
            .filter(|&from| !jaw.hides(from))
            .collect();
        assert_eq!(left, [FANG]);
        let (from, to, end) = TEETH[2];
        let tip = jaw
            .tooth(from, to, end, true, 1.0)
            .iter()
            .fold(f32::MIN, |low, p| low.max(p.1));
        assert!(tip > jaw.on((0.0, jaw.lower(0.4))).1 + 0.15 * jaw.unit);
    }

    /// The eye and the furrows stay in the widget, shut or open.
    #[test]
    fn the_eye_and_the_furrows_fit() {
        for (level, clock) in [(0.0, 0.0), (1.0, 0.12), (1.0, 2.0), (0.5, 3.3)] {
            for open in [0.0, 1.0] {
                let eye = Eye::new(level, 1.0, clock, (1.0, -1.0));
                let pose = Pose {
                    open,
                    wide: 1.0,
                    tongue: INK,
                    line: None,
                    neon: false,
                    eye: Some(eye),
                };
                let jaw = Jaw::new(Rect::new(0.0, 0.0, 180.0, 120.0), &pose);
                let lines = jaw.eye(&eye);
                let mut all = lines.folds;
                all.extend([lines.high, lines.low, lines.iris, lines.pupil]);
                all.extend(jaw.furrows().into_iter().map(|f| f.0));
                for (x, y) in all.into_iter().flatten() {
                    assert!((0.0..=180.0).contains(&x), "x {x}");
                    assert!((0.0..=120.0).contains(&y), "y {y}");
                }
                // Nothing marks a face at rest.
                assert_eq!(jaw.furrows().is_empty(), open == 0.0);
            }
        }
        // It blinks at rest too: it shuts, opens again, and it is known when.
        let mut clock = 0.0;
        for _ in 0..20 {
            clock += until_blink(clock) + 0.1;
            assert!(Eye::new(0.0, 0.0, clock, (0.0, 0.0)).open < 0.02);
            clock += BLINK;
            while until_blink(clock) == 0.0 {
                clock += 0.02;
            }
            assert!(Eye::new(0.0, 0.0, clock, (0.0, 0.0)).open > 0.6);
        }
    }

    /// Each vowel has its own shape.
    #[test]
    fn it_says_the_vowels() {
        let size = |open: f32, wide: f32| {
            let jaw = jaw(open, wide);
            let across = jaw.on((1.0, 0.0)).0 - jaw.on((-1.0, 0.0)).0;
            (across, (jaw.lower(0.0) - jaw.upper(0.0)) * jaw.unit)
        };
        let (shut, a, e, o) = (
            size(0.0, 0.5),
            size(1.0, 0.6),
            size(0.4, 1.0),
            size(0.7, 0.0),
        );
        assert!(a.1 > shut.1 * 2.5, "a opens: {a:?} {shut:?}");
        assert!(e.0 > o.0 * 1.3, "e is wide, o is round: {e:?} {o:?}");
        assert!(o.1 > e.1, "o is taller than e");
    }

    #[test]
    fn a_voice_opens_it() {
        assert!(opening(0.0, 1.0) == 0.0);
        assert!(opening(0.8, 1.0) > 0.7);
        assert!(opening(0.4, 1.35) > opening(0.4, 0.65));
    }
}
