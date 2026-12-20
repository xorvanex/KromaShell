use kromashell_core::{
    geom::Rect,
    sdf::{Blob, Scene},
};
use kromashell_shell::icons::IconImage;
use windows::{
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct2D::{
                Common::{
                    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
                    D2D1_PIXEL_FORMAT,
                },
                D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, ID2D1Bitmap1, ID2D1Image,
            },
            Direct3D11::{ID3D11RenderTargetView, ID3D11Texture2D},
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
    },
    core::Interface,
};
use windows_numerics::Matrix3x2;

use super::{Painter, color, with_cache};
use crate::render::{BlobScene, Liquid};

impl<'a> Painter<'a> {
    /// `r` in the target's physical pixels.
    fn physical(&self, r: Rect) -> RECT {
        let m = self.current();
        let s = self.dpi_scale();
        RECT {
            left: ((r.x * m.M11 + m.M31) * s).floor() as i32,
            top: ((r.y * m.M22 + m.M32) * s).floor() as i32,
            right: ((r.right() * m.M11 + m.M31) * s).ceil() as i32,
            bottom: ((r.bottom() * m.M22 + m.M32) * s).ceil() as i32,
        }
    }

    /// A pane of liquid glass over what was drawn so far. `false` when the
    /// theme is off or it cannot go here (a widget turned in depth): the
    /// caller draws its usual card.
    pub fn lens(&mut self, r: Rect, radius: f32) -> bool {
        let Some((look, colour)) = self.glass.clone() else {
            return false;
        };
        let m = self.current();
        if self.tilted || m.M12.abs() > 1.0e-4 || m.M21.abs() > 1.0e-4 {
            return false;
        }
        let Some((rtv, width, height)) = self.gpu.target.borrow().clone() else {
            return false;
        };
        if r.w < 1.0 || r.h < 1.0 || self.opacity <= 0.003 {
            return true;
        }
        let s = self.dpi_scale() * m.M11;
        let dpi = self.dpi_scale();
        let rect = Rect::new(
            (r.x * m.M11 + m.M31) * dpi,
            (r.y * m.M22 + m.M32) * dpi,
            r.w * s,
            r.h * m.M22 * dpi,
        );
        let half = rect.w.min(rect.h) / 2.0;
        let shadow = 16.0 * s;
        let mut clip = RECT {
            left: ((rect.x - shadow).floor() as i32).max(0),
            top: ((rect.y - shadow).floor() as i32).max(0),
            right: ((rect.right() + shadow).ceil() as i32).min(width as i32),
            bottom: ((rect.bottom() + shadow).ceil() as i32).min(height as i32),
        };
        if let Some(outer) = self.clips.last() {
            clip.left = clip.left.max(outer.left);
            clip.top = clip.top.max(outer.top);
            clip.right = clip.right.min(outer.right);
            clip.bottom = clip.bottom.min(outer.bottom);
        }
        if clip.right <= clip.left || clip.bottom <= clip.top {
            return true;
        }
        let scene = BlobScene {
            scene: Scene {
                blobs: vec![Blob {
                    rect,
                    radius: (radius * s).min(half),
                }],
                ..Default::default()
            },
            color: colour,
            shadow_size: shadow,
            shadow_alpha: 0.28,
            liquid: Some(Liquid {
                bezel: (look.bezel * s).min(half * 0.9),
                depth: look.depth * s,
                blur: look.blur * s,
                ..look
            }),
            ..Default::default()
        };
        // Direct2D's work so far goes first: the pane is drawn on it.
        // SAFETY: Between BeginDraw and EndDraw, on the shared device.
        let flushed = unsafe { self.gpu.dc.Flush(None, None) };
        flushed.is_ok()
            && self
                .gpu
                .blob
                .paint(
                    &self.gpu.ctx,
                    &rtv,
                    width,
                    height,
                    &scene,
                    Some((clip, self.opacity)),
                    None,
                )
                .is_ok()
    }

    /// Liquid that drips, over what was drawn so far, inside `within`; a
    /// widget turned in depth can have it too. `false` when it cannot be
    /// drawn.
    pub fn gel(
        &mut self,
        what: &super::gel::Gel,
        cover: Option<(u64, &IconImage)>,
        within: Rect,
    ) -> bool {
        let m = self.current();
        if m.M12.abs() > 1.0e-4 || m.M21.abs() > 1.0e-4 {
            return false;
        }
        if self.opacity <= 0.003 {
            return true;
        }
        if !super::gel::ready() {
            return false;
        }
        let made = self.gpu.gel.get_or_init(|| {
            super::gel::Pipeline::new(&self.gpu.d3d)
                .inspect_err(|error| {
                    kromashell_shell::log::line(&format!("the liquid's shader failed: {error:#}"));
                })
                .ok()
        });
        let Some(pipeline) = made else { return false };
        // Direct2D's work so far goes first: the liquid is drawn on it.
        // SAFETY: Between BeginDraw and EndDraw, on the shared device.
        if unsafe { self.gpu.dc.Flush(None, None) }.is_err() {
            return false;
        }
        let Some((rtv, width, height)) = (if self.tilted {
            self.own_target()
        } else {
            self.gpu.target.borrow().clone()
        }) else {
            return false;
        };
        let dpi = self.dpi_scale();
        let place = super::gel::Place {
            scale: m.M11 * dpi,
            offset: (m.M31 * dpi, m.M32 * dpi),
        };
        let edge = |v: f32, o: f32| v * place.scale + o;
        let mut clip = RECT {
            left: (edge(within.x, place.offset.0).floor() as i32).max(0),
            top: (edge(within.y, place.offset.1).floor() as i32).max(0),
            right: (edge(within.right(), place.offset.0).ceil() as i32).min(width as i32),
            bottom: (edge(within.bottom(), place.offset.1).ceil() as i32).min(height as i32),
        };
        if let Some(outer) = self.clips.last() {
            clip.left = clip.left.max(outer.left);
            clip.top = clip.top.max(outer.top);
            clip.right = clip.right.min(outer.right);
            clip.bottom = clip.bottom.min(outer.bottom);
        }
        if clip.right <= clip.left || clip.bottom <= clip.top {
            return true;
        }
        pipeline
            .paint(
                &self.gpu.d3d,
                &self.gpu.ctx,
                &self.gpu.blob,
                &rtv,
                (width, height),
                what,
                cover,
                place,
                clip,
                self.opacity,
            )
            .is_ok()
    }

    /// The bitmap Direct2D draws into now, as Direct3D sees it.
    fn own_target(&self) -> Option<(ID3D11RenderTargetView, u32, u32)> {
        let mut view = None;
        // SAFETY: The bitmap was made on this device as a target.
        unsafe {
            let bitmap: ID2D1Bitmap1 = self.gpu.dc.GetTarget().ok()?.cast().ok()?;
            let size = bitmap.GetPixelSize();
            let texture: ID3D11Texture2D = bitmap.GetSurface().ok()?.cast().ok()?;
            self.gpu
                .d3d
                .CreateRenderTargetView(&texture, None, Some(&mut view))
                .ok()?;
            Some((view?, size.width, size.height))
        }
    }

    pub fn begin_tilt(&mut self, r: Rect, degrees: f32, pitch: f32) -> Option<Tilt> {
        if (degrees.abs() < 0.5 && pitch.abs() < 0.5)
            || !self.clips.is_empty()
            || r.w < 1.0
            || r.h < 1.0
        {
            return None;
        }
        let dc = self.gpu.dc.clone();
        // SAFETY: The bitmap is this device's; `end_tilt` puts the previous
        // target back.
        unsafe {
            let (mut dpi_x, mut dpi_y) = (96.0, 96.0);
            dc.GetDpi(&mut dpi_x, &mut dpi_y);
            let scale = dpi_x / 96.0;
            let size = D2D_SIZE_U {
                width: (r.w * scale).ceil() as u32 + 1,
                height: (r.h * scale).ceil() as u32 + 1,
            };
            let properties = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi_x,
                dpiY: dpi_y,
                bitmapOptions: windows::Win32::Graphics::Direct2D::D2D1_BITMAP_OPTIONS_TARGET,
                ..Default::default()
            };
            let reused = with_cache(|cache| {
                let frame = cache.frame;
                let at = cache.tilt_pool.iter().position(|(w, h, used, _)| {
                    *w == size.width && *h == size.height && *used != frame
                })?;
                Some(cache.tilt_pool.swap_remove(at).3)
            });
            let bitmap = match reused {
                Some(bitmap) => bitmap,
                None => dc.CreateBitmap(size, None, 0, &properties).ok()?,
            };
            let previous = dc.GetTarget().ok()?;
            dc.SetTarget(&bitmap);
            self.tilted = true;
            dc.Clear(Some(&D2D1_COLOR_F::default()));
            self.transforms
                .push(Matrix3x2::translation(-r.x, -r.y) * self.current());
            self.apply();
            Some(Tilt {
                bitmap,
                previous,
                rect: r,
                degrees,
                pitch,
            })
        }
    }

    /// Draws what was drawn since `begin_tilt`, turned in depth, in
    /// perspective: positive degrees bring the left side closer and send the
    /// right side back; positive pitch brings the top closer.
    pub fn end_tilt(&mut self, tilt: Option<Tilt>) {
        let Some(Tilt {
            bitmap,
            previous,
            rect: r,
            degrees,
            pitch,
        }) = tilt
        else {
            return;
        };
        self.transforms.pop();
        let dc = self.gpu.dc.clone();
        // SAFETY: Puts back the target `begin_tilt` replaced, then draws.
        unsafe {
            dc.SetTarget(&previous);
            self.tilted = false;
            // Drawn at the origin so the turn is about the widget's middle.
            self.transforms
                .push(Matrix3x2::translation(r.x, r.y) * self.current());
            self.apply();
            let turn = turned(r, degrees, pitch);
            dc.DrawBitmap(
                &bitmap,
                Some(&D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: r.w,
                    bottom: r.h,
                }),
                self.opacity,
                // Perspective draws refuse the cubic filters (E_INVALIDARG).
                windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                Some(&turn),
            );
            self.transforms.pop();
            self.apply();
        }
        // Kept for the next frames; the oldest go past a handful.
        // SAFETY: Reads the bitmap's size.
        let size = unsafe { bitmap.GetPixelSize() };
        with_cache(|cache| {
            let frame = cache.frame;
            cache
                .tilt_pool
                .push((size.width, size.height, frame, bitmap));
            while cache.tilt_pool.len() > 16 {
                let oldest = cache
                    .tilt_pool
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, (_, _, used, _))| *used)
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                cache.tilt_pool.swap_remove(oldest);
            }
        });
    }
}

/// A widget being drawn for a turn in depth (see `Painter::begin_tilt`).
pub struct Tilt {
    bitmap: ID2D1Bitmap1,
    previous: windows::Win32::Graphics::Direct2D::ID2D1Image,
    rect: Rect,
    degrees: f32,
    pitch: f32,
}

/// The turn in depth of a widget in `r`, drawn at the origin.
fn turned(r: Rect, degrees: f32, pitch: f32) -> windows_numerics::Matrix4x4 {
    let (cx, cy) = (r.w / 2.0, r.h / 2.0);
    windows_numerics::Matrix4x4::translation(-cx, -cy, 0.0)
        * windows_numerics::Matrix4x4::rotation_y(degrees)
        * rotation_x(pitch)
        * windows_numerics::Matrix4x4::perspective_projection(r.w.max(r.h) * 1.6)
        * windows_numerics::Matrix4x4::translation(cx, cy, 0.0)
}

/// Where the point `(x, y)` of a widget in `r` shows once it is turned.
pub fn turned_point(r: Rect, degrees: f32, pitch: f32, (x, y): (f32, f32)) -> (f32, f32) {
    if degrees.abs() < 0.5 && pitch.abs() < 0.5 {
        return (x, y);
    }
    let m = turned(r, degrees, pitch);
    let (px, py) = (x - r.x, y - r.y);
    let w = (px * m.M14 + py * m.M24 + m.M44).max(0.05);
    (
        r.x + (px * m.M11 + py * m.M21 + m.M41) / w,
        r.y + (px * m.M12 + py * m.M22 + m.M42) / w,
    )
}

/// A turn of `degrees` around the horizontal axis (row vectors, as
/// Direct2D's): positive brings the top closer.
fn rotation_x(degrees: f32) -> windows_numerics::Matrix4x4 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    windows_numerics::Matrix4x4 {
        M11: 1.0,
        M12: 0.0,
        M13: 0.0,
        M14: 0.0,
        M21: 0.0,
        M22: cos,
        M23: -sin,
        M24: 0.0,
        M31: 0.0,
        M32: sin,
        M33: cos,
        M34: 0.0,
        M41: 0.0,
        M42: 0.0,
        M43: 0.0,
        M44: 1.0,
    }
}
