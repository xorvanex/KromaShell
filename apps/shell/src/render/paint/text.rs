use kromashell_core::geom::Rect;
use kromashell_shell::icons::IconImage;
use kromashell_theme::Color;
use windows::{
    Win32::Graphics::{
        Direct2D::{
            Common::D2D_RECT_F, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_CAP_STYLE_ROUND,
            D2D1_DASH_STYLE_CUSTOM, D2D1_DRAW_TEXT_OPTIONS_CLIP,
            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
            D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1, D2D1_LINE_JOIN_ROUND,
            D2D1_STROKE_STYLE_PROPERTIES1, ID2D1Brush, ID2D1Geometry,
        },
        DirectWrite::{
            DWRITE_FONT_AXIS_VALUE, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS, DWRITE_TRIMMING,
            DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
            DWRITE_WORD_WRAPPING_WRAP, IDWriteTextFormat, IDWriteTextLayout,
        },
    },
    core::Interface,
};
use windows_numerics::{Matrix3x2, Vector2};

use super::{
    Align, Family, FormatKey, Painter, TextStyle, faces, hashed, layout_key, utf16, with_cache,
};
use crate::render::{fonts, outline};

impl<'a> Painter<'a> {
    fn format(
        &self,
        family: Family,
        size: f32,
        weight: f32,
        fill: f32,
    ) -> Option<IDWriteTextFormat> {
        let key = FormatKey {
            family,
            size: (size * 10.0).round() as u32,
            weight: weight.round() as u16,
            fill: (fill * 100.0).round() as u8,
        };
        with_cache(|cache| {
            if let Some(format) = cache.formats.get(&key) {
                return Some(format.clone());
            }
            let name = match family {
                Family::Sans => cache.sans.clone(),
                Family::Mono => cache.mono.clone(),
                Family::Icon => fonts::ICON_FAMILY.to_string(),
                Family::Face(n) => faces()
                    .get(usize::from(n.saturating_sub(1)))
                    .cloned()
                    .unwrap_or_else(|| cache.sans.clone()),
            };
            let mut axes = vec![DWRITE_FONT_AXIS_VALUE {
                axisTag: fonts::WEIGHT,
                value: weight,
            }];
            if family == Family::Icon {
                axes.push(DWRITE_FONT_AXIS_VALUE {
                    axisTag: fonts::FILL,
                    value: fill,
                });
            }
            let format: IDWriteTextFormat = self
                .gpu
                .fonts
                .format(&self.gpu.dwrite, &name, size, &axes)
                .ok()?
                .cast()
                .ok()?;
            cache.formats.insert(key, format.clone());
            Some(format)
        })
    }

    fn layout(
        &self,
        text: &str,
        style: TextStyle,
        max_w: f32,
        max_h: f32,
    ) -> Option<IDWriteTextLayout> {
        let family = if style.face > 0 {
            Family::Face(style.face)
        } else if style.mono {
            Family::Mono
        } else {
            Family::Sans
        };
        let format = self.format(family, style.size, style.weight, 0.0)?;
        let key = layout_key(text, style, max_w, max_h);
        // SAFETY: Plain factory calls on owned objects.
        let make = || unsafe {
            let layout = self
                .gpu
                .dwrite
                .CreateTextLayout(&utf16(text), &format, max_w.max(1.0), max_h.max(1.0))
                .ok()?;
            let align: DWRITE_TEXT_ALIGNMENT = match style.align {
                Align::Start => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            };
            let _ = layout.SetTextAlignment(align);
            let _ = layout.SetWordWrapping(if style.wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });
            if let Ok(sign) = self.gpu.dwrite.CreateEllipsisTrimmingSign(&format) {
                let _ = layout.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &sign,
                );
            }
            Some(layout)
        };
        with_cache(|cache| cache.layout(key, make))
    }

    /// Width and height `text` takes in `style`, unconstrained.
    pub fn measure(&mut self, text: &str, style: TextStyle) -> (f32, f32) {
        let Some(layout) = self.layout(
            text,
            TextStyle {
                wrap: false,
                ..style
            },
            8192.0,
            2048.0,
        ) else {
            return (0.0, style.size * 1.2);
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: Out-pointer is a valid local.
        if unsafe { layout.GetMetrics(&mut metrics) }.is_err() {
            return (0.0, style.size * 1.2);
        }
        (metrics.widthIncludingTrailingWhitespace, metrics.height)
    }

    /// Draws `text` in `rect`, vertically centred, aligned horizontally per
    /// `style`, ellipsised if too wide.
    pub fn text(&mut self, text: &str, rect: Rect, style: TextStyle, c: Color) {
        if text.is_empty() || c.a <= 0.0 {
            return;
        }
        let Some(layout) = self.layout(text, style, rect.w, rect.h) else {
            return;
        };
        let Some(brush) = self.brush(c) else { return };
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            let _ = layout.SetParagraphAlignment(if style.wrap {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            });
            self.gpu.dc.DrawTextLayout(
                Vector2 {
                    X: rect.x,
                    Y: rect.y,
                },
                &layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }

    /// The letters of `text` as shapes, laid out like [`text`].
    fn letters(&self, text: &str, rect: Rect, style: TextStyle) -> Vec<ID2D1Geometry> {
        let Some(layout) = self.layout(text, style, rect.w, rect.h) else {
            return Vec::new();
        };
        // SAFETY: Plain layout setter on an owned object.
        unsafe {
            let _ = layout.SetParagraphAlignment(if style.wrap {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            });
        }
        let key = hashed((
            layout_key(text, style, rect.w, rect.h),
            rect.x.to_bits(),
            rect.y.to_bits(),
        ));
        with_cache(|cache| {
            let now = cache.frame;
            let (shapes, used) = cache.outlines.entry(key).or_insert_with(|| {
                let shapes = outline::shapes(&self.gpu.d2d_factory, &layout, rect.x, rect.y);
                (shapes, now)
            });
            *used = now;
            shapes.clone()
        })
    }

    /// `text` as large as `area` lets it be, its ink (not its line) right in
    /// the middle. Letters that reach both sides first may be up to
    /// `stretch` times taller than drawn; a mark lower than a letter stays as
    /// low as it is. `rim` goes around them, if any.
    pub fn text_filling(
        &mut self,
        text: &str,
        style: TextStyle,
        area: Rect,
        stretch: f32,
        c: Color,
        rim: Option<Color>,
    ) {
        let size = style.size;
        let room = Rect::new(0.0, 0.0, 100_000.0, size * 2.0);
        let ink = |shapes: &[ID2D1Geometry]| {
            shapes
                .iter()
                // SAFETY: Read-only query on a closed geometry.
                .filter_map(|shape| unsafe { shape.GetBounds(None) }.ok())
                .filter(|b| b.right > b.left && b.bottom > b.top)
                .reduce(|a, b| D2D_RECT_F {
                    left: a.left.min(b.left),
                    top: a.top.min(b.top),
                    right: a.right.max(b.right),
                    bottom: a.bottom.max(b.bottom),
                })
        };
        let shapes = self.letters(text, room, style);
        let Some(b) = ink(&shapes) else { return };
        let letter = ink(&self.letters("H", room, style)).map_or(0.0, |b| b.bottom - b.top);
        let (w, h) = (b.right - b.left, b.bottom - b.top);
        let tall = area.h / h.max(letter);
        let across = (area.w / w).min(tall);
        let down = (across * stretch).min(tall);
        let (cx, cy) = area.center();
        let next = Matrix3x2::translation(-(b.left + w / 2.0), -(b.top + h / 2.0))
            * Matrix3x2::scale(across, down)
            * Matrix3x2::translation(cx, cy)
            * self.current();
        self.transforms.push(next);
        self.apply();
        if let Some(rim) = rim.and_then(|rim| self.brush(rim)) {
            let style = self.round_stroke();
            for shape in &shapes {
                // SAFETY: Drawing between BeginDraw and EndDraw.
                unsafe {
                    self.gpu
                        .dc
                        .DrawGeometry(shape, &rim, size * 0.05, style.as_ref())
                };
            }
        }
        // After the rim's: both are the same brush, in another colour.
        let brush = self.brush(c);
        for shape in &shapes {
            let Some(brush) = &brush else { break };
            // SAFETY: Drawing between BeginDraw and EndDraw.
            unsafe { self.gpu.dc.FillGeometry(shape, brush, None) };
        }
        self.pop_transform();
    }

    /// `text` in letters of clear glass: what is under them shows through
    /// (or `wall`, a picture of it laid over a rectangle, when there is
    /// one), their rounded edge lit from the top left and shaded at the
    /// bottom right. `size` is the letters' height.
    pub fn text_glass(
        &mut self,
        text: &str,
        rect: Rect,
        style: TextStyle,
        size: f32,
        wall: Option<(u64, &IconImage, Rect)>,
    ) {
        if text.is_empty() || self.opacity <= 0.003 {
            return;
        }
        let shapes = self.letters(text, rect, style);
        self.glass_shapes(&shapes, rect, size, wall, None);
    }

    /// The shape through `points` (which fills `rect`) in the same glass,
    /// coloured `tint` from its top to its bottom.
    pub fn shape_glass(&mut self, points: &[(f32, f32)], rect: Rect, tint: (Color, Color)) {
        if points.len() < 3 || self.opacity <= 0.003 {
            return;
        }
        let shape = self
            .path_through(points, true)
            .and_then(|path| path.cast::<ID2D1Geometry>().ok());
        if let Some(shape) = shape {
            self.glass_shapes(&[shape], rect, rect.h, None, Some(tint));
        }
    }

    fn glass_shapes(
        &mut self,
        shapes: &[ID2D1Geometry],
        rect: Rect,
        size: f32,
        wall: Option<(u64, &IconImage, Rect)>,
        tint: Option<(Color, Color)>,
    ) {
        let white = |a: f32| Color::rgba(1.0, 1.0, 1.0, a);
        let black = |a: f32| Color::rgba(0.0, 0.0, 0.0, a);
        let (top, bottom) = ((rect.x, rect.y), (rect.x, rect.bottom()));
        let end = (rect.x + rect.w, rect.bottom());
        let seen = wall.and_then(|(key, image, full)| {
            let bitmap = self.bitmap(key, image)?;
            let (iw, ih) = (image.width as f32, image.height as f32);
            let scale = (full.w / iw).max(full.h / ih);
            let ox = full.x + (full.w - iw * scale) / 2.0;
            let oy = full.y + (full.h - ih * scale) / 2.0;
            // SAFETY: Brush and bitmap belong to this device context.
            unsafe {
                let brush = self.gpu.dc.CreateBitmapBrush(&bitmap, None, None).ok()?;
                brush.SetInterpolationMode1(D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC);
                brush.SetOpacity(self.opacity);
                brush.SetTransform(
                    &(Matrix3x2::scale(scale, scale) * Matrix3x2::translation(ox, oy)),
                );
                brush.cast::<ID2D1Brush>().ok()
            }
        });
        let (from, to) = tint.unwrap_or((white(0.42), white(0.2)));
        let (Some(body), Some(rim), Some(light), Some(shade), Some(inner), Some(shadow)) = (
            self.gradient(top, bottom, from, to),
            self.gradient(top, end, white(0.95), white(0.45)),
            self.brush(white(0.45)),
            self.brush(black(0.22)),
            self.brush(white(0.10)),
            self.brush(black(0.022)),
        ) else {
            return;
        };
        let join = self.round_stroke();
        let dc = &self.gpu.dc;
        let here = self.current();
        let bevel = (size * 0.022).max(1.0);
        for shape in shapes {
            // SAFETY: Drawing between BeginDraw and EndDraw, on objects of
            // this device; every layer pushed is popped.
            unsafe {
                // A soft shadow under the letters, for light wallpapers.
                dc.SetTransform(&(Matrix3x2::translation(0.0, bevel * 0.8) * here));
                for step in 1..=12 {
                    dc.DrawGeometry(shape, &shadow, bevel * 0.75 * step as f32, join.as_ref());
                }
                dc.SetTransform(&here);
                if let Some(seen) = &seen {
                    dc.FillGeometry(shape, seen, None);
                }
                dc.FillGeometry(shape, &body, None);
                // The bevel, only inside the letters: strokes moved towards
                // the light and away from it leave a lit and a dark edge.
                let mut layer = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: D2D_RECT_F {
                        left: rect.x - size,
                        top: rect.y - size,
                        right: rect.right() + size,
                        bottom: rect.bottom() + size,
                    },
                    geometricMask: std::mem::ManuallyDrop::new(Some(shape.clone())),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: 1.0,
                    opacityBrush: std::mem::ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                };
                dc.PushLayer(&layer, None);
                dc.DrawGeometry(shape, &inner, bevel * 7.0, join.as_ref());
                dc.SetTransform(&(Matrix3x2::translation(-bevel * 0.7, -bevel * 0.7) * here));
                dc.DrawGeometry(shape, &shade, bevel * 2.4, join.as_ref());
                dc.SetTransform(&(Matrix3x2::translation(bevel * 0.7, bevel * 0.7) * here));
                dc.DrawGeometry(shape, &light, bevel * 2.4, join.as_ref());
                dc.SetTransform(&here);
                dc.DrawGeometry(shape, &rim, (bevel * 1.1).max(2.0), join.as_ref());
                dc.PopLayer();
                std::mem::ManuallyDrop::drop(&mut layer.geometricMask);
            }
        }
        self.apply();
    }

    /// Draws only the edges of `text`'s letters, laid out like [`text`]:
    /// hollow letters with a `width` stroke. `dotted` strokes them with
    /// round dots instead of a line.
    pub fn text_outline(
        &mut self,
        text: &str,
        rect: Rect,
        style: TextStyle,
        width: f32,
        c: Color,
        dotted: bool,
    ) {
        if text.is_empty() || c.a <= 0.0 || width <= 0.0 {
            return;
        }
        let shapes = self.letters(text, rect, style);
        let Some(brush) = self.brush(c) else { return };
        let stroke = if dotted {
            let dashes = [0.0, 2.2];
            // SAFETY: Plain factory call; the dashes outlive it.
            unsafe {
                self.gpu.d2d_factory.CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES1 {
                        startCap: D2D1_CAP_STYLE_ROUND,
                        endCap: D2D1_CAP_STYLE_ROUND,
                        dashCap: D2D1_CAP_STYLE_ROUND,
                        lineJoin: D2D1_LINE_JOIN_ROUND,
                        dashStyle: D2D1_DASH_STYLE_CUSTOM,
                        ..Default::default()
                    },
                    Some(&dashes),
                )
            }
            .ok()
            .and_then(|s| s.cast().ok())
        } else {
            self.round_stroke()
        };
        for shape in &shapes {
            // SAFETY: Drawing between BeginDraw and EndDraw.
            unsafe {
                self.gpu
                    .dc
                    .DrawGeometry(shape, &brush, width, stroke.as_ref())
            };
        }
    }

    /// A Material Symbols glyph centred on `(cx, cy)`. `fill` 0–1 morphs
    /// between the outlined and filled styles.
    pub fn icon(&mut self, glyph: char, cx: f32, cy: f32, size: f32, fill: f32, c: Color) {
        self.icon_weighted(glyph, cx, cy, size, fill, 400.0, c);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn icon_weighted(
        &mut self,
        glyph: char,
        cx: f32,
        cy: f32,
        size: f32,
        fill: f32,
        weight: f32,
        c: Color,
    ) {
        if c.a <= 0.0 {
            return;
        }
        let Some(format) = self.format(Family::Icon, size, weight, fill.clamp(0.0, 1.0)) else {
            return;
        };
        let Some(brush) = self.brush(c) else { return };
        let mut buffer = [0u16; 2];
        let text = glyph.encode_utf16(&mut buffer);
        let box_size = size * 2.0;
        let key = hashed((
            "icon",
            glyph,
            size.to_bits(),
            weight.to_bits(),
            fill.to_bits(),
        ));
        // SAFETY: Plain factory calls on owned objects.
        let make = || unsafe {
            let layout = self
                .gpu
                .dwrite
                .CreateTextLayout(text, &format, box_size, box_size)
                .ok()?;
            let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            Some(layout)
        };
        let Some(layout) = with_cache(|cache| cache.layout(key, make)) else {
            return;
        };
        // SAFETY: As in `text`.
        unsafe {
            self.gpu.dc.DrawTextLayout(
                Vector2 {
                    X: cx - box_size / 2.0,
                    Y: cy - box_size / 2.0,
                },
                &layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        }
    }

    /// Text filled with a vertical gradient.
    pub fn text_gradient(
        &mut self,
        text: &str,
        rect: Rect,
        style: TextStyle,
        from: Color,
        to: Color,
    ) {
        self.text_gradient_within(text, rect, style, (rect.y, rect.bottom()), from, to);
    }

    /// Text filled with a gradient from `from` at `top` to `to` at `bottom`,
    /// which may be only part of `rect`.
    pub fn text_gradient_within(
        &mut self,
        text: &str,
        rect: Rect,
        style: TextStyle,
        (top, bottom): (f32, f32),
        from: Color,
        to: Color,
    ) {
        if text.is_empty() {
            return;
        }
        let Some(layout) = self.layout(text, style, rect.w, rect.h) else {
            return;
        };
        let Some(brush) = self.gradient((rect.x, top), (rect.x, bottom), from, to) else {
            return;
        };
        let brush: ID2D1Brush = brush.into();
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            self.gpu.dc.DrawTextLayout(
                Vector2 {
                    X: rect.x,
                    Y: rect.y,
                },
                &layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }

    /// Text coloured `from` up to `x1` and `to` from `x2`, blending in
    /// between: a soft edge sweeping across a word as it is sung.
    #[allow(clippy::too_many_arguments)]
    pub fn text_sweep(
        &mut self,
        text: &str,
        rect: Rect,
        style: TextStyle,
        (x1, x2): (f32, f32),
        from: Color,
        to: Color,
    ) {
        if text.is_empty() {
            return;
        }
        let Some(layout) = self.layout(text, style, rect.w, rect.h) else {
            return;
        };
        let o = self.opacity;
        let (from, to) = (from.with_alpha(from.a * o), to.with_alpha(to.a * o));
        let Some(brush) = self.gradient((x1, rect.y), (x2.max(x1 + 0.5), rect.y), from, to) else {
            return;
        };
        let brush: ID2D1Brush = brush.into();
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            self.gpu.dc.DrawTextLayout(
                Vector2 {
                    X: rect.x,
                    Y: rect.y,
                },
                &layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }
}
