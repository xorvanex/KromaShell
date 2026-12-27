use kromashell_core::geom::Rect;
use kromashell_shell::icons::IconImage;
use windows::Win32::Graphics::Direct2D::{
    Common::D2D_RECT_F, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_INTERPOLATION_MODE_LINEAR,
    ID2D1Bitmap1, ID2D1BitmapBrush1,
};
use windows_numerics::Matrix3x2;

use super::{Painter, d2d_rect, rounded, with_cache};

impl<'a> Painter<'a> {
    pub fn image(&mut self, key: u64, image: &IconImage, rect: Rect, radius: f32) {
        let Some(bitmap) = self.bitmap(key, image) else {
            return;
        };
        let (iw, ih) = (image.width as f32, image.height as f32);
        let scale = (rect.w / iw).max(rect.h / ih);
        let (dw, dh) = (iw * scale, ih * scale);
        let ox = rect.x + (rect.w - dw) / 2.0;
        let oy = rect.y + (rect.h - dh) / 2.0;
        // SAFETY: Brush and bitmap belong to this device context.
        unsafe {
            let Ok(brush): windows::core::Result<ID2D1BitmapBrush1> =
                self.gpu.dc.CreateBitmapBrush(&bitmap, None, None)
            else {
                return;
            };
            // Pixel for pixel, the quick way looks the same.
            brush.SetInterpolationMode1(if (scale * self.dpi_scale() - 1.0).abs() < 1.0e-4 {
                D2D1_INTERPOLATION_MODE_LINEAR
            } else {
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC
            });
            brush.SetOpacity(self.opacity);
            brush.SetTransform(&(Matrix3x2::scale(scale, scale) * Matrix3x2::translation(ox, oy)));
            self.gpu
                .dc
                .FillRoundedRectangle(&rounded(rect, radius), &brush);
        }
    }

    /// Fills `rect` (rounded) with the part of `image` that falls there
    /// when the whole image covers `full`: a window onto a picture laid
    /// over the screen, as frosted glass shows the wallpaper behind it.
    pub fn image_window(
        &mut self,
        key: u64,
        image: &IconImage,
        full: Rect,
        rect: Rect,
        radius: f32,
    ) {
        if let Some(bitmap) = self.bitmap(key, image) {
            self.window(&bitmap, (image.width, image.height), full, rect, radius);
        }
    }

    /// The same with only a `part` of a picture of `size`, made by `make`
    /// when it has to be uploaded: nothing else keeps it.
    pub fn image_part_of(
        &mut self,
        key: u64,
        size: (u32, u32),
        part: kromashell_shell::subject::Part,
        make: impl FnOnce() -> Option<IconImage>,
        full: Rect,
        rect: Rect,
    ) {
        // Where that part lies, laid out as the whole picture.
        let (w, h) = (size.0 as f32, size.1 as f32);
        let scale = (full.w / w).max(full.h / h);
        let place = Rect::new(
            full.x + (full.w - w * scale) / 2.0 + part.x as f32 * scale,
            full.y + (full.h - h * scale) / 2.0 + part.y as f32 * scale,
            part.width as f32 * scale,
            part.height as f32 * scale,
        );
        let (x, y) = (rect.x.max(place.x), rect.y.max(place.y));
        let shown = Rect::new(
            x,
            y,
            rect.right().min(place.right()) - x,
            rect.bottom().min(place.bottom()) - y,
        );
        if shown.w <= 0.0 || shown.h <= 0.0 {
            return;
        }
        let bitmap = with_cache(|cache| cache.images.get(&key).map(|(b, _)| b.clone()))
            .or_else(|| self.bitmap(key, &make()?));
        if let Some(bitmap) = bitmap {
            self.window(&bitmap, (part.width, part.height), place, shown, 0.0);
        }
    }

    fn window(
        &mut self,
        bitmap: &ID2D1Bitmap1,
        (iw, ih): (u32, u32),
        full: Rect,
        rect: Rect,
        radius: f32,
    ) {
        let (iw, ih) = (iw as f32, ih as f32);
        let scale = (full.w / iw).max(full.h / ih);
        let ox = full.x + (full.w - iw * scale) / 2.0;
        let oy = full.y + (full.h - ih * scale) / 2.0;
        // SAFETY: As in `image`.
        unsafe {
            let Ok(brush): windows::core::Result<ID2D1BitmapBrush1> =
                self.gpu.dc.CreateBitmapBrush(bitmap, None, None)
            else {
                return;
            };
            // Pixel for pixel, the quick way looks the same.
            brush.SetInterpolationMode1(if (scale * self.dpi_scale() - 1.0).abs() < 1.0e-4 {
                D2D1_INTERPOLATION_MODE_LINEAR
            } else {
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC
            });
            brush.SetOpacity(self.opacity);
            brush.SetTransform(&(Matrix3x2::scale(scale, scale) * Matrix3x2::translation(ox, oy)));
            self.gpu
                .dc
                .FillRoundedRectangle(&rounded(rect, radius), &brush);
        }
    }

    pub fn bitmap_cover(&mut self, bitmap: &ID2D1Bitmap1, rect: Rect) {
        // SAFETY: The bitmap belongs to this device context.
        unsafe {
            let size = bitmap.GetSize();
            if size.width <= 0.0 || size.height <= 0.0 || rect.w <= 0.0 || rect.h <= 0.0 {
                return;
            }
            let scale = (rect.w / size.width).max(rect.h / size.height);
            let (sw, sh) = (rect.w / scale, rect.h / scale);
            let sx = (size.width - sw) / 2.0;
            let sy = (size.height - sh) / 2.0;
            let source = D2D_RECT_F {
                left: sx,
                top: sy,
                right: sx + sw,
                bottom: sy + sh,
            };
            let dest = D2D_RECT_F {
                left: rect.x,
                top: rect.y,
                right: rect.right(),
                bottom: rect.bottom(),
            };
            self.gpu.dc.DrawBitmap(
                bitmap,
                Some(&dest),
                self.opacity,
                windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_LINEAR,
                Some(&source),
                None,
            );
        }
    }

    /// Draws `image` fitted inside `rect` without cropping (app icons).
    pub fn image_fit(&mut self, key: u64, image: &IconImage, rect: Rect) {
        let Some(bitmap) = self.bitmap(key, image) else {
            return;
        };
        let (iw, ih) = (image.width as f32, image.height as f32);
        let scale = (rect.w / iw).min(rect.h / ih);
        let (dw, dh) = (iw * scale, ih * scale);
        let dest = Rect::new(
            rect.x + (rect.w - dw) / 2.0,
            rect.y + (rect.h - dh) / 2.0,
            dw,
            dh,
        );
        // SAFETY: As in `image`.
        unsafe {
            self.gpu.dc.DrawBitmap(
                &bitmap,
                Some(&d2d_rect(dest)),
                self.opacity,
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                None,
                None,
            );
        }
    }

    /// Fills `rect` (rounded) with `image` enlarged by `zoom` and turned by
    /// `degrees` around the rectangle's middle: a slowly turning backdrop.
    pub fn image_turned(
        &mut self,
        key: u64,
        image: &IconImage,
        rect: Rect,
        radius: f32,
        degrees: f32,
        zoom: f32,
    ) {
        let Some(bitmap) = self.bitmap(key, image) else {
            return;
        };
        let (iw, ih) = (image.width as f32, image.height as f32);
        let scale = (rect.w / iw).max(rect.h / ih) * zoom;
        let (cx, cy) = rect.center();
        // SAFETY: As in `image`.
        unsafe {
            let Ok(brush): windows::core::Result<ID2D1BitmapBrush1> =
                self.gpu.dc.CreateBitmapBrush(&bitmap, None, None)
            else {
                return;
            };
            // Pixel for pixel, the quick way looks the same.
            brush.SetInterpolationMode1(if (scale * self.dpi_scale() - 1.0).abs() < 1.0e-4 {
                D2D1_INTERPOLATION_MODE_LINEAR
            } else {
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC
            });
            brush.SetOpacity(self.opacity);
            brush.SetTransform(
                &(Matrix3x2::translation(-iw / 2.0, -ih / 2.0)
                    * Matrix3x2::scale(scale, scale)
                    * Matrix3x2::rotation(degrees)
                    * Matrix3x2::translation(cx, cy)),
            );
            self.gpu
                .dc
                .FillRoundedRectangle(&rounded(rect, radius), &brush);
        }
    }
}
