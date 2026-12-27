use kromashell_core::geom::Rect;
use kromashell_theme::Color;
use windows::Win32::Graphics::Direct2D::{
    Common::{
        D2D_SIZE_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
        D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
    },
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_BUFFER_PRECISION_8BPC_UNORM,
    D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED, D2D1_COLOR_SPACE_SRGB, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE, ID2D1Brush,
    ID2D1GradientStopCollection1, ID2D1LinearGradientBrush, ID2D1PathGeometry1,
};
use windows_numerics::Vector2;

use super::{Painter, color, d2d_rect, hashed, rounded, with_cache};

impl<'a> Painter<'a> {
    pub fn rect(&mut self, r: Rect, radius: f32, c: Color) {
        if c.a <= 0.0 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let Some(brush) = self.brush(c) else { return };
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            if radius <= 0.0 {
                self.gpu.dc.FillRectangle(&d2d_rect(r), &brush);
            } else {
                self.gpu
                    .dc
                    .FillRoundedRectangle(&rounded(r, radius), &brush);
            }
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, c: Color) {
        if c.a <= 0.0 || radius <= 0.0 {
            return;
        }
        let Some(brush) = self.brush(c) else { return };
        // SAFETY: As in `rect`.
        unsafe {
            self.gpu.dc.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: radius,
                    radiusY: radius,
                },
                &brush,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    /// An arc around `(cx, cy)` starting at `start` radians (0 = 12 o'clock,
    /// clockwise) and spanning `sweep` radians, with round caps.
    pub fn arc(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        start: f32,
        sweep: f32,
        width: f32,
        c: Color,
    ) {
        if sweep.abs() < 0.001 || c.a <= 0.0 {
            return;
        }
        if sweep.abs() >= std::f32::consts::TAU - 0.001 {
            let Some(brush) = self.brush(c) else { return };
            // SAFETY: As in `rect`.
            unsafe {
                self.gpu.dc.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: cx, Y: cy },
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &brush,
                    width,
                    None,
                );
            }
            return;
        }
        let point = |angle: f32| Vector2 {
            X: cx + radius * angle.sin(),
            Y: cy - radius * angle.cos(),
        };
        let Some(brush) = self.brush(c) else { return };
        let style = self.round_stroke();
        // SAFETY: Geometry is built and drawn within this frame.
        unsafe {
            let Ok(path) = self.gpu.d2d_factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = path.Open() else { return };
            sink.BeginFigure(point(start), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: point(start + sweep),
                size: D2D_SIZE_F {
                    width: radius,
                    height: radius,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if sweep > std::f32::consts::PI {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            if sink.Close().is_err() {
                return;
            }
            self.gpu
                .dc
                .DrawGeometry(&path, &brush, width, style.as_ref());
        }
    }

    /// The edge of a rounded rectangle, `width` thick.
    pub fn outline(&mut self, r: Rect, radius: f32, width: f32, c: Color) {
        if c.a <= 0.0 || width <= 0.0 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let Some(brush) = self.brush(c) else { return };
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu
                .dc
                .DrawRoundedRectangle(&rounded(r, radius), &brush, width, None);
        }
    }

    /// A straight line from `a` to `b` with round ends.
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, c: Color) {
        if c.a <= 0.0 || width <= 0.0 {
            return;
        }
        let Some(brush) = self.brush(c) else { return };
        let stroke = self.round_stroke();
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu.dc.DrawLine(
                Vector2 { X: a.0, Y: a.1 },
                Vector2 { X: b.0, Y: b.1 },
                &brush,
                width,
                stroke.as_ref(),
            );
        }
    }

    /// The colours from stop to stop, kept for the next frames.
    fn ramp(&self, stops: &[D2D1_GRADIENT_STOP]) -> Option<ID2D1GradientStopCollection1> {
        // To a 255th: a smaller difference does not show.
        let part = |v: f32| (v * 255.0).round() as i32;
        let key = hashed(
            stops
                .iter()
                .map(|s| {
                    let c = s.color;
                    (
                        (s.position * 1000.0).round() as i32,
                        [part(c.r), part(c.g), part(c.b), part(c.a)],
                    )
                })
                .collect::<Vec<_>>(),
        );
        with_cache(|cache| {
            let now = cache.frame;
            if let Some((ramp, used)) = cache.ramps.get_mut(&key) {
                *used = now;
                return Some(ramp.clone());
            }
            // SAFETY: Creates a resource of this device from a valid slice.
            let ramp = unsafe {
                self.gpu.dc.CreateGradientStopCollection(
                    stops,
                    D2D1_COLOR_SPACE_SRGB,
                    D2D1_COLOR_SPACE_SRGB,
                    D2D1_BUFFER_PRECISION_8BPC_UNORM,
                    D2D1_EXTEND_MODE_CLAMP,
                    D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
                )
            }
            .ok()?;
            cache.ramps.insert(key, (ramp.clone(), now));
            Some(ramp)
        })
    }

    /// A linear gradient brush from `from` at `(x1, y1)` to `to` at `(x2, y2)`.
    pub(super) fn gradient(
        &self,
        (x1, y1): (f32, f32),
        (x2, y2): (f32, f32),
        from: Color,
        to: Color,
    ) -> Option<ID2D1LinearGradientBrush> {
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: color(from),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: color(to),
            },
        ];
        // SAFETY: Creates brush resources on this device context for one draw.
        unsafe {
            let collection = self.ramp(&stops)?;
            let brush = self
                .gpu
                .dc
                .CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2 { X: x1, Y: y1 },
                        endPoint: Vector2 { X: x2, Y: y2 },
                    },
                    None,
                    &collection,
                )
                .ok()?;
            brush.SetOpacity(self.opacity);
            Some(brush)
        }
    }

    /// A rounded rectangle filled with a diagonal gradient (top-left `from`,
    /// bottom-right `to`).
    /// `r` filled from `from` at its top to `to` at its bottom.
    pub fn rect_vgradient(&mut self, r: Rect, radius: f32, from: Color, to: Color) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let o = self.opacity;
        let (from, to) = (from.with_alpha(from.a * o), to.with_alpha(to.a * o));
        let Some(brush) = self.gradient((r.x, r.y), (r.x, r.bottom()), from, to) else {
            return;
        };
        let brush: ID2D1Brush = brush.into();
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu
                .dc
                .FillRoundedRectangle(&rounded(r, radius), &brush)
        };
    }

    /// `r` filled from `from` at its left to `to` at its right.
    pub fn rect_hgradient(&mut self, r: Rect, radius: f32, from: Color, to: Color) {
        let Some(brush) = self.gradient((r.x, r.y), (r.right(), r.y), from, to) else {
            return;
        };
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu
                .dc
                .FillRoundedRectangle(&rounded(r, radius), &brush)
        };
    }

    /// Many bars, each filled from `from` at its top to `to` at its bottom,
    /// with one brush for all of them.
    pub fn bars_vgradient(&mut self, bars: &[Rect], from: Color, to: Color) {
        let Some(brush) = self.gradient((0.0, 0.0), (0.0, 1.0), from, to) else {
            return;
        };
        for r in bars.iter().filter(|r| r.w > 0.0 && r.h > 0.0) {
            // SAFETY: Drawing between BeginDraw and EndDraw; each draw takes
            // the brush as it is at that moment.
            unsafe {
                brush.SetStartPoint(Vector2 { X: r.x, Y: r.y });
                brush.SetEndPoint(Vector2 {
                    X: r.x,
                    Y: r.bottom(),
                });
                self.gpu
                    .dc
                    .FillRoundedRectangle(&rounded(*r, r.w / 2.0), &brush);
            }
        }
    }

    /// `r` filled from `from` at its top-left corner to `to` at its
    /// bottom-right one.
    pub fn rect_gradient(&mut self, r: Rect, radius: f32, from: Color, to: Color) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let Some(brush) = self.gradient((r.x, r.y), (r.right(), r.bottom()), from, to) else {
            return;
        };
        let brush: ID2D1Brush = brush.into();
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu
                .dc
                .FillRoundedRectangle(&rounded(r, radius), &brush)
        };
    }

    /// A disc around `(cx, cy)` filled with light: `stops` go from the
    /// middle (0) to the rim (1).
    pub fn radial(&mut self, cx: f32, cy: f32, radius: f32, stops: &[(f32, Color)]) {
        if radius <= 0.0 || stops.is_empty() {
            return;
        }
        let stops: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|&(position, c)| D2D1_GRADIENT_STOP {
                position,
                color: color(c),
            })
            .collect();
        let centre = Vector2 { X: cx, Y: cy };
        // SAFETY: Creates brush resources on this device context for one
        // draw, between BeginDraw and EndDraw.
        unsafe {
            let Some(collection) = self.ramp(&stops) else {
                return;
            };
            let Ok(brush) = self.gpu.dc.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: centre,
                    gradientOriginOffset: Vector2 { X: 0.0, Y: 0.0 },
                    radiusX: radius,
                    radiusY: radius,
                },
                None,
                &collection,
            ) else {
                return;
            };
            brush.SetOpacity(self.opacity);
            let brush: ID2D1Brush = brush.into();
            self.gpu.dc.FillEllipse(
                &D2D1_ELLIPSE {
                    point: centre,
                    radiusX: radius,
                    radiusY: radius,
                },
                &brush,
            );
        }
    }

    /// Builds a path through `points`, closed and filled or open.
    pub(super) fn path_through(
        &self,
        points: &[(f32, f32)],
        closed: bool,
    ) -> Option<windows::Win32::Graphics::Direct2D::ID2D1PathGeometry1> {
        let (&first, rest) = points.split_first()?;
        let to = |(x, y): (f32, f32)| Vector2 { X: x, Y: y };
        // SAFETY: Geometry is built within this frame.
        unsafe {
            let path = self.gpu.d2d_factory.CreatePathGeometry().ok()?;
            let sink = path.Open().ok()?;
            sink.BeginFigure(
                to(first),
                if closed {
                    D2D1_FIGURE_BEGIN_FILLED
                } else {
                    D2D1_FIGURE_BEGIN_HOLLOW
                },
            );
            let rest: Vec<Vector2> = rest.iter().map(|&p| to(p)).collect();
            sink.AddLines(&rest);
            sink.EndFigure(if closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            sink.Close().ok()?;
            Some(path)
        }
    }

    /// The shape through `points`, filled from `top` at its highest point
    /// to `bottom` at its lowest, with a rim of `outline` (width, colour).
    pub fn shape(
        &mut self,
        points: &[(f32, f32)],
        top: Color,
        bottom: Color,
        outline: Option<(f32, Color)>,
    ) {
        if points.len() < 3 {
            return;
        }
        let Some(path) = self.path_through(points, true) else {
            return;
        };
        let (y0, y1) = points.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| {
            (lo.min(p.1), hi.max(p.1))
        });
        let x = points[0].0;
        if let Some(fill) = self.gradient((x, y0), (x, y1.max(y0 + 1.0)), top, bottom) {
            let fill: ID2D1Brush = fill.into();
            // SAFETY: Drawing between BeginDraw and EndDraw.
            unsafe { self.gpu.dc.FillGeometry(&path, &fill, None) };
        }
        if let Some((width, c)) = outline
            && let Some(brush) = self.brush(c)
        {
            let style = self.round_stroke();
            // SAFETY: As above.
            unsafe {
                self.gpu
                    .dc
                    .DrawGeometry(&path, &brush, width, style.as_ref())
            };
        }
    }

    /// A line through `points`, with round joins and caps.
    pub fn polyline(&mut self, points: &[(f32, f32)], width: f32, c: Color) {
        if points.len() < 2 || c.a <= 0.0 {
            return;
        }
        let Some(path) = self.path_through(points, false) else {
            return;
        };
        let Some(brush) = self.brush(c) else { return };
        let style = self.round_stroke();
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu
                .dc
                .DrawGeometry(&path, &brush, width, style.as_ref())
        };
    }

    /// Many lines drawn as one, once for each width and colour: where they
    /// meet or cross, their colour does not add up.
    pub fn polylines(&mut self, lines: &[Vec<(f32, f32)>], strokes: &[(f32, Color)]) {
        let Some(path) = self.lines_path(lines) else {
            return;
        };
        let style = self.round_stroke();
        for &(width, c) in strokes.iter().filter(|(_, c)| c.a > 0.0) {
            let Some(brush) = self.brush(c) else { return };
            // SAFETY: Drawing between BeginDraw and EndDraw.
            unsafe {
                self.gpu
                    .dc
                    .DrawGeometry(&path, &brush, width, style.as_ref())
            };
        }
    }

    pub(super) fn lines_path(&self, lines: &[Vec<(f32, f32)>]) -> Option<ID2D1PathGeometry1> {
        let to = |&(x, y): &(f32, f32)| Vector2 { X: x, Y: y };
        // SAFETY: Geometry is built within this frame.
        unsafe {
            let path = self.gpu.d2d_factory.CreatePathGeometry().ok()?;
            let sink = path.Open().ok()?;
            for line in lines.iter().filter(|l| l.len() > 1) {
                sink.BeginFigure(to(&line[0]), D2D1_FIGURE_BEGIN_HOLLOW);
                let rest: Vec<Vector2> = line[1..].iter().map(to).collect();
                sink.AddLines(&rest);
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close().ok()?;
            Some(path)
        }
    }

    /// A soft glow around `r`: stacked, fading outlines.
    pub fn glow(&mut self, r: Rect, radius: f32, c: Color, spread: f32) {
        const STEPS: usize = 7;
        for i in (1..=STEPS).rev() {
            let k = i as f32 / STEPS as f32;
            let grow = spread * k;
            let alpha = c.a * (1.0 - k).powi(2) * 0.35;
            self.rect(
                Rect::new(r.x - grow, r.y - grow, r.w + grow * 2.0, r.h + grow * 2.0),
                radius + grow,
                c.with_alpha(alpha),
            );
        }
    }
}
