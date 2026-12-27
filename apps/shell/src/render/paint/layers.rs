use kromashell_core::geom::Rect;
use kromashell_theme::Color;
use windows::Win32::Graphics::{
    Direct2D::{
        CLSID_D2D1ArithmeticComposite, CLSID_D2D1ColorMatrix, CLSID_D2D1GaussianBlur,
        Common::{
            D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
            D2D1_COMPOSITE_MODE_SOURCE_OVER, D2D1_PIXEL_FORMAT,
        },
        D2D1_ARITHMETICCOMPOSITE_PROP_COEFFICIENTS, D2D1_BITMAP_OPTIONS_TARGET,
        D2D1_BITMAP_PROPERTIES1, D2D1_COLORMANAGEMENT_ALPHA_MODE_STRAIGHT,
        D2D1_COLORMATRIX_PROP_ALPHA_MODE, D2D1_COLORMATRIX_PROP_COLOR_MATRIX,
        D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION,
        D2D1_INTERPOLATION_MODE_LINEAR, D2D1_PROPERTY_TYPE, D2D1_PROPERTY_TYPE_ENUM,
        D2D1_PROPERTY_TYPE_FLOAT, D2D1_PROPERTY_TYPE_MATRIX_5X4, D2D1_PROPERTY_TYPE_VECTOR4,
        ID2D1Bitmap1, ID2D1DeviceContext, ID2D1Effect, ID2D1Image, ID2D1PathGeometry1,
        ID2D1SolidColorBrush, ID2D1StrokeStyle,
    },
    Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
};
use windows_numerics::Matrix3x2;

use super::{Painter, color, d2d_rect, with_cache};

/// A drawing being made apart.
pub struct Layer {
    bitmap: ID2D1Bitmap1,
    previous: ID2D1Image,
    tilted: bool,
    opacity: f32,
}

/// Sets a property of `effect` made of numbers.
///
/// # Safety
/// The caller must supply the `index` and `kind` matching the float slice layout
/// expected by `effect`.
unsafe fn set_floats(
    effect: &ID2D1Effect,
    index: u32,
    kind: D2D1_PROPERTY_TYPE,
    values: &[f32],
) -> windows::core::Result<()> {
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_ne_bytes()).collect();
    // SAFETY: The caller names a property of this kind.
    unsafe { effect.SetValue(index, kind, &bytes) }
}

/// Two small pictures and their own context: drawing in them leaves the
/// frame's target, clips and transforms alone.
pub(super) struct Glow {
    size: (u32, u32),
    dc: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    blur: ID2D1Effect,
    sharp: ID2D1Bitmap1,
    blurred: ID2D1Bitmap1,
}

impl Glow {
    fn new(frame: &ID2D1DeviceContext, size: (u32, u32)) -> windows::core::Result<Self> {
        // SAFETY: Everything is made on the frame's own device.
        unsafe {
            let dc = frame
                .GetDevice()?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let picture = || {
                dc.CreateBitmap(
                    D2D_SIZE_U {
                        width: size.0,
                        height: size.1,
                    },
                    None,
                    0,
                    &D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: 96.0,
                        dpiY: 96.0,
                        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                        ..Default::default()
                    },
                )
            };
            let (sharp, blurred) = (picture()?, picture()?);
            let blur = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            blur.SetInput(0, &sharp, true);
            let brush = dc.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            Ok(Self {
                size,
                dc,
                brush,
                blur,
                sharp,
                blurred,
            })
        }
    }

    fn fill(
        &self,
        path: &ID2D1PathGeometry1,
        style: Option<&ID2D1StrokeStyle>,
        place: Matrix3x2,
        width: f32,
        c: Color,
        spread: f32,
    ) -> windows::core::Result<()> {
        // SAFETY: A drawing of its own, from BeginDraw to EndDraw.
        unsafe {
            self.brush.SetColor(&color(c));
            self.blur.SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &spread.to_ne_bytes(),
            )?;
            self.dc.SetTarget(&self.sharp);
            self.dc.BeginDraw();
            self.dc.Clear(Some(&D2D1_COLOR_F::default()));
            self.dc.SetTransform(&place);
            self.dc.DrawGeometry(path, &self.brush, width, style);
            self.dc.SetTransform(&Matrix3x2::identity());
            self.dc.SetTarget(&self.blurred);
            self.dc.Clear(Some(&D2D1_COLOR_F::default()));
            self.dc.DrawImage(
                &self.blur.GetOutput()?,
                None,
                None,
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            let done = self.dc.EndDraw(None, None);
            self.dc.SetTarget(None);
            done
        }
    }
}

impl<'a> Painter<'a> {
    /// The light of lines, spread by `spread` and kept inside `r`: drawn once
    /// in a small picture that the graphics card blurs, which costs far less
    /// than many wide strokes.
    pub fn glow_lines(
        &mut self,
        lines: &[Vec<(f32, f32)>],
        r: Rect,
        spread: f32,
        (width, c): (f32, Color),
    ) {
        let real = self.current().M11.abs() * self.dpi_scale();
        // As small as the blur lets it be without showing.
        let scale = real / (spread * real / 2.0).clamp(1.0, 4.0);
        let size = ((r.w * scale).ceil() as u32, (r.h * scale).ceil() as u32);
        if size.0 == 0 || size.1 == 0 || spread <= 0.0 {
            return;
        }
        let Some(path) = self.lines_path(lines) else {
            return;
        };
        // One not drawn from yet in this frame, or a new one.
        let reused = with_cache(|cache| {
            let frame = cache.frame;
            let at = cache
                .glows
                .iter()
                .position(|(glow, used)| glow.size == size && *used != frame)?;
            Some(cache.glows.swap_remove(at).0)
        });
        let Some(glow) = reused.or_else(|| Glow::new(&self.gpu.dc, size).ok()) else {
            return;
        };
        let place = Matrix3x2::translation(-r.x, -r.y) * Matrix3x2::scale(scale, scale);
        let style = self.round_stroke();
        if glow
            .fill(&path, style.as_ref(), place, width, c, spread * scale)
            .is_err()
        {
            return;
        }
        let shown = Rect::new(r.x, r.y, size.0 as f32 / scale, size.1 as f32 / scale);
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu.dc.DrawBitmap(
                &glow.blurred,
                Some(&d2d_rect(shown)),
                self.opacity,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
        with_cache(|cache| {
            let now = cache.frame;
            cache.glows.push((glow, now));
            if cache.glows.len() > 4 {
                cache.glows.remove(0);
            }
        });
    }

    /// Starts drawing what falls inside `r` apart, until `end_layer`. `None`
    /// inside a clip, where it cannot be.
    pub fn begin_layer(&mut self, r: Rect) -> Option<Layer> {
        if !self.clips.is_empty() || r.w < 1.0 || r.h < 1.0 {
            return None;
        }
        let dc = self.gpu.dc.clone();
        let zoom = self.current().M11;
        let dpi = self.dpi_scale();
        let size = (
            (r.w * dpi * zoom).round().max(1.0) as u32,
            (r.h * dpi * zoom).round().max(1.0) as u32,
        );
        let reused = with_cache(|cache| {
            let frame = cache.frame;
            let at = cache
                .tilt_pool
                .iter()
                .position(|(w, h, used, _)| (*w, *h) == size && *used != frame)?;
            Some(cache.tilt_pool.swap_remove(at).3)
        });
        // SAFETY: The bitmap is this device's; `end_layer` puts the previous
        // target back.
        unsafe {
            let bitmap = match reused {
                Some(bitmap) => bitmap,
                None => dc
                    .CreateBitmap(
                        D2D_SIZE_U {
                            width: size.0,
                            height: size.1,
                        },
                        None,
                        0,
                        &D2D1_BITMAP_PROPERTIES1 {
                            pixelFormat: D2D1_PIXEL_FORMAT {
                                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                            },
                            dpiX: dpi * 96.0,
                            dpiY: dpi * 96.0,
                            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                            ..Default::default()
                        },
                    )
                    .ok()?,
            };
            let previous = dc.GetTarget().ok()?;
            dc.SetTarget(&bitmap);
            dc.Clear(Some(&D2D1_COLOR_F::default()));
            self.transforms
                .push(Matrix3x2::translation(-r.x, -r.y) * Matrix3x2::scale(zoom, zoom));
            self.apply();
            let layer = Layer {
                bitmap,
                previous,
                tilted: self.tilted,
                opacity: self.opacity,
            };
            self.tilted = true;
            self.opacity = 1.0;
            Some(layer)
        }
    }

    /// What was drawn since `begin_layer`; it is good for this frame.
    pub fn end_layer(&mut self, layer: Layer) -> ID2D1Bitmap1 {
        self.transforms.pop();
        // SAFETY: Puts back the target `begin_layer` replaced, and reads the
        // bitmap's size.
        let size = unsafe {
            self.gpu.dc.SetTarget(&layer.previous);
            layer.bitmap.GetPixelSize()
        };
        self.apply();
        self.tilted = layer.tilted;
        self.opacity = layer.opacity;
        with_cache(|cache| {
            let entry = (size.width, size.height, cache.frame, layer.bitmap.clone());
            cache.tilt_pool.push(entry);
            if cache.tilt_pool.len() > 16 {
                cache.tilt_pool.remove(0);
            }
        });
        layer.bitmap
    }

    pub fn show_layer(&mut self, layer: &ID2D1Bitmap1, r: Rect) {
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu.dc.DrawBitmap(
                layer,
                Some(&d2d_rect(r)),
                self.opacity,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
    }

    /// A drawing in `r` in the `light` of what is behind it, lifted by
    /// `gain`: `much` of it (0–1), and as `solid` as told.
    pub fn lit_layer(
        &mut self,
        drawing: &ID2D1Bitmap1,
        light: &ID2D1Bitmap1,
        r: Rect,
        gain: f32,
        much: f32,
        solid: f32,
    ) {
        if self.light(drawing, light, r, gain, much, solid).is_err() {
            self.show_layer(drawing, r);
        }
    }

    fn light(
        &mut self,
        drawing: &ID2D1Bitmap1,
        light: &ID2D1Bitmap1,
        r: Rect,
        gain: f32,
        much: f32,
        solid: f32,
    ) -> windows::core::Result<()> {
        let dc = self.gpu.dc.clone();
        let made = with_cache(|cache| cache.lights.clone());
        // SAFETY: Effects of this device context, over bitmaps of its own.
        unsafe {
            let (level, both) = match made {
                Some(made) => made,
                None => {
                    let made = (
                        dc.CreateEffect(&CLSID_D2D1ColorMatrix)?,
                        dc.CreateEffect(&CLSID_D2D1ArithmeticComposite)?,
                    );
                    with_cache(|cache| cache.lights = Some(made.clone()));
                    made
                }
            };
            // The light at half its strength, see through by half: doubled
            // below, a shine can go over a drawing's own colour and its
            // edges stay as they are.
            let half = gain / 2.0;
            let matrix: [f32; 20] = [
                half, 0.0, 0.0, 0.0, //
                0.0, half, 0.0, 0.0, //
                0.0, 0.0, half, 0.0, //
                0.0, 0.0, 0.0, 0.5, //
                0.0, 0.0, 0.0, 0.0,
            ];
            set_floats(
                &level,
                D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0 as u32,
                D2D1_PROPERTY_TYPE_MATRIX_5X4,
                &matrix,
            )?;
            let as_kept = D2D1_COLORMANAGEMENT_ALPHA_MODE_STRAIGHT.0 as u32;
            level.SetValue(
                D2D1_COLORMATRIX_PROP_ALPHA_MODE.0 as u32,
                D2D1_PROPERTY_TYPE_ENUM,
                &as_kept.to_ne_bytes(),
            )?;
            level.SetInput(0, light, true);
            both.SetInput(0, drawing, true);
            both.SetInput(1, &level.GetOutput()?, true);
            let solid = solid * self.opacity;
            let mix = [2.0 * much * solid, (1.0 - much) * solid, 0.0, 0.0];
            set_floats(
                &both,
                D2D1_ARITHMETICCOMPOSITE_PROP_COEFFICIENTS.0 as u32,
                D2D1_PROPERTY_TYPE_VECTOR4,
                &mix,
            )?;
            let size = drawing.GetSize();
            self.transforms.push(
                Matrix3x2::scale(r.w / size.width, r.h / size.height)
                    * Matrix3x2::translation(r.x, r.y)
                    * self.current(),
            );
            self.apply();
            dc.DrawImage(
                &both.GetOutput()?,
                None,
                None,
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            self.transforms.pop();
            self.apply();
            both.SetInput(0, None, true);
            level.SetInput(0, None, true);
        }
        Ok(())
    }
}
