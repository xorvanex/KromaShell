use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    hash::Hash,
};

use kromashell_core::geom::Rect;
use kromashell_shell::icons::IconImage;
use windows::Win32::Graphics::{
    Direct2D::{
        Common::{D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT},
        D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1, ID2D1Bitmap1, ID2D1Effect,
        ID2D1Geometry, ID2D1GradientStopCollection1, ID2D1SolidColorBrush, ID2D1StrokeStyle,
    },
    DirectWrite::{IDWriteTextFormat, IDWriteTextLayout},
    Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
};
use windows_numerics::Matrix3x2;

use super::{FormatKey, Keep, Painter, d2d_rect, hashed, layers::Glow};

/// Caches kept across frames.
pub struct Cache {
    /// The light around neon lines, and the frame each was last used in.
    pub(super) glows: Vec<(Glow, u64)>,
    /// The effects that put a drawing in the wallpaper's light.
    pub(super) lights: Option<(ID2D1Effect, ID2D1Effect)>,
    pub sans: String,
    pub mono: String,
    pub(super) formats: HashMap<FormatKey, IDWriteTextFormat>,
    /// Texts laid out (the costly part of drawing them), and the frame
    /// each was last used in: what moves redraws the same words many times
    /// a second.
    pub(super) layouts: HashMap<u64, (IDWriteTextLayout, u64)>,
    /// The outlines of hollow letters, the same way.
    pub(super) outlines: HashMap<u64, (Vec<ID2D1Geometry>, u64)>,
    /// Pictures of things drawn once and shown as they are for a while
    /// (the lyrics' lines out of focus), the same way.
    pub(super) kept: HashMap<u64, (ID2D1Bitmap1, u64)>,
    /// Pictures uploaded to the GPU, with their size in bytes.
    pub(super) images: HashMap<u64, (ID2D1Bitmap1, usize)>,
    /// The order they were uploaded in, oldest first, to let the oldest go
    /// once they take more than `IMAGE_BUDGET`.
    pub(super) image_order: VecDeque<u64>,
    pub(super) image_bytes: usize,
    /// Offscreen pictures tilted widgets were drawn into, kept for the
    /// next frames (making one each frame for each widget made editing
    /// stutter): their size and the frame they were last used in.
    pub(super) tilt_pool: Vec<(u32, u32, u64, ID2D1Bitmap1)>,
    /// Counts frames, so a picture isn't reused within the frame that
    /// still draws it.
    pub(super) frame: u64,
    /// The colours of gradients, the same way: Direct2D makes a picture of
    /// each, and making them all again every frame filled its memory.
    pub(super) ramps: HashMap<u64, (ID2D1GradientStopCollection1, u64)>,
    pub(super) brush: Option<ID2D1SolidColorBrush>,
    pub(super) round: Option<ID2D1StrokeStyle>,
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            sans: "Rubik".into(),
            mono: "Cascadia Code".into(),
            formats: HashMap::new(),
            layouts: HashMap::new(),
            outlines: HashMap::new(),
            kept: HashMap::new(),
            images: HashMap::new(),
            image_order: VecDeque::new(),
            image_bytes: 0,
            tilt_pool: Vec::new(),
            glows: Vec::new(),
            lights: None,
            frame: 0,
            ramps: HashMap::new(),
            brush: None,
            round: None,
        }
    }
}

impl Cache {
    pub fn clear_fonts(&mut self) {
        self.formats.clear();
        self.layouts.clear();
        self.outlines.clear();
        self.kept.clear();
    }

    /// Drops what is made again quickly.
    pub fn rest(&mut self) {
        self.layouts.clear();
        self.outlines.clear();
        self.kept.clear();
        self.ramps.clear();
        self.tilt_pool.clear();
        self.glows.clear();
        self.lights = None;
    }

    /// A new frame: what has not been drawn for a while goes.
    pub(super) fn next_frame(&mut self) {
        self.frame += 1;
        let now = self.frame;
        self.glows.retain(|(_, used)| now - used < 600);
        if self.layouts.len() > LAYOUTS_KEPT {
            self.layouts
                .retain(|_, (_, used)| now - *used < LAYOUT_FRAMES);
        }
        if self.outlines.len() > OUTLINES_KEPT {
            self.outlines
                .retain(|_, (_, used)| now - *used < LAYOUT_FRAMES);
        }
        if self.kept.len() > PICTURES_KEPT {
            self.kept.retain(|_, (_, used)| now - *used < 16);
        }
        if self.ramps.len() > RAMPS_KEPT {
            self.ramps.retain(|_, (_, used)| now - *used < 16);
        }
    }

    /// The layout under `key`, made by `make` the first time.
    pub(super) fn layout(
        &mut self,
        key: u64,
        make: impl FnOnce() -> Option<IDWriteTextLayout>,
    ) -> Option<IDWriteTextLayout> {
        let now = self.frame;
        if let Some((layout, used)) = self.layouts.get_mut(&key) {
            *used = now;
            return Some(layout.clone());
        }
        let layout = make()?;
        self.layouts.insert(key, (layout.clone(), now));
        Some(layout)
    }
}

/// Past these many, those unused for `LAYOUT_FRAMES` frames are dropped.
const LAYOUTS_KEPT: usize = 600;
const OUTLINES_KEPT: usize = 24;
const PICTURES_KEPT: usize = 24;
const RAMPS_KEPT: usize = 64;
const LAYOUT_FRAMES: u64 = 120;

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

/// Drops a cached image (one that will not be drawn again, or is replaced
/// under the same key).
pub fn forget_image(key: u64) {
    with_cache(|cache| {
        if let Some((_, bytes)) = cache.images.remove(&key) {
            cache.image_bytes = cache.image_bytes.saturating_sub(bytes);
        }
    });
}

/// How much picture memory the cache keeps on the GPU: past it, the
/// pictures uploaded longest ago go (they are uploaded again if drawn).
/// Without a limit every song's cover and every wallpaper ever shown would
/// stay.
const IMAGE_BUDGET: usize = 160 * 1024 * 1024;

/// Runs `f` with the UI thread's paint cache.
pub fn with_cache<R>(f: impl FnOnce(&mut Cache) -> R) -> R {
    CACHE.with(|cache| f(&mut cache.borrow_mut()))
}

impl<'a> Painter<'a> {
    pub(super) fn bitmap(&self, key: u64, image: &IconImage) -> Option<ID2D1Bitmap1> {
        with_cache(|cache| {
            if let Some((bitmap, _)) = cache.images.get(&key) {
                return Some(bitmap.clone());
            }
            if image.width == 0 || image.height == 0 {
                return None;
            }
            // SAFETY: `bgra` holds width*height*4 premultiplied bytes.
            let bitmap = unsafe {
                self.gpu.dc.CreateBitmap(
                    D2D_SIZE_U {
                        width: image.width,
                        height: image.height,
                    },
                    Some(image.bgra.as_ptr().cast()),
                    image.width * 4,
                    &D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: 96.0,
                        dpiY: 96.0,
                        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                        ..Default::default()
                    },
                )
            }
            .ok()?;
            let bytes = image.width as usize * image.height as usize * 4;
            cache.images.insert(key, (bitmap.clone(), bytes));
            cache.image_order.push_back(key);
            cache.image_bytes += bytes;
            // The oldest go first; the one just made always stays.
            while cache.image_bytes > IMAGE_BUDGET && cache.image_order.len() > 1 {
                let Some(old) = cache.image_order.pop_front() else {
                    break;
                };
                if old == key {
                    cache.image_order.push_back(old);
                    continue;
                }
                if let Some((_, size)) = cache.images.remove(&old) {
                    cache.image_bytes = cache.image_bytes.saturating_sub(size);
                }
            }
            // Keys forgotten earlier leave stale entries: drop them now and
            // then so the queue doesn't grow.
            if cache.image_order.len() > cache.images.len() * 2 + 64 {
                let images = &cache.images;
                cache.image_order.retain(|k| images.contains_key(k));
            }
            Some(bitmap)
        })
    }

    /// The key of what `what` describes, at the size it is drawn now.
    pub fn keep_key(&self, what: impl Hash) -> u64 {
        hashed((
            what,
            self.current().M11.to_bits(),
            self.dpi_scale().to_bits(),
        ))
    }

    /// `r` grown to whole pixels, so a picture kept of it stays sharp.
    pub fn whole_pixels(&self, r: Rect) -> Rect {
        let m = self.current();
        let s = m.M11 * self.dpi_scale();
        if s <= 0.0 {
            return r;
        }
        let (ox, oy) = (m.M31 * self.dpi_scale(), m.M32 * self.dpi_scale());
        let (x0, y0) = ((r.x * s + ox).floor(), (r.y * s + oy).floor());
        let (x1, y1) = ((r.right() * s + ox).ceil(), (r.bottom() * s + oy).ceil());
        Rect::new((x0 - ox) / s, (y0 - oy) / s, (x1 - x0) / s, (y1 - y0) / s)
    }

    /// Shows the picture kept under `key` in `r`; `false` when there is
    /// none (yet).
    pub fn draw_kept(&mut self, key: u64, r: Rect) -> bool {
        let Some(bitmap) = with_cache(|cache| {
            let now = cache.frame;
            let (bitmap, used) = cache.kept.get_mut(&key)?;
            *used = now;
            Some(bitmap.clone())
        }) else {
            return false;
        };
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu.dc.DrawBitmap(
                &bitmap,
                Some(&d2d_rect(r)),
                self.opacity,
                windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
        true
    }

    /// Starts drawing what falls inside `r` into a picture to keep under
    /// `key`, until `end_keep`. `None` when it is kept already, or inside a
    /// clip, where it cannot be made.
    pub fn begin_keep(&mut self, key: u64, r: Rect) -> Option<Keep> {
        if !self.clips.is_empty()
            || r.w < 1.0
            || r.h < 1.0
            || with_cache(|cache| cache.kept.contains_key(&key))
        {
            return None;
        }
        let dc = self.gpu.dc.clone();
        let zoom = self.current().M11;
        // SAFETY: The bitmap is this device's; `end_keep` puts the previous
        // target back.
        unsafe {
            let (mut dpi_x, mut dpi_y) = (96.0, 96.0);
            dc.GetDpi(&mut dpi_x, &mut dpi_y);
            let scale = dpi_x / 96.0 * zoom;
            let bitmap = dc
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: (r.w * scale).round().max(1.0) as u32,
                        height: (r.h * scale).round().max(1.0) as u32,
                    },
                    None,
                    0,
                    &D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: dpi_x,
                        dpiY: dpi_y,
                        bitmapOptions:
                            windows::Win32::Graphics::Direct2D::D2D1_BITMAP_OPTIONS_TARGET,
                        ..Default::default()
                    },
                )
                .ok()?;
            let previous = dc.GetTarget().ok()?;
            dc.SetTarget(&bitmap);
            dc.Clear(Some(&D2D1_COLOR_F::default()));
            self.transforms
                .push(Matrix3x2::translation(-r.x, -r.y) * Matrix3x2::scale(zoom, zoom));
            self.apply();
            let keep = Keep {
                key,
                bitmap,
                previous,
                tilted: self.tilted,
                opacity: self.opacity,
            };
            self.tilted = true;
            self.opacity = 1.0;
            Some(keep)
        }
    }

    pub fn end_keep(&mut self, keep: Keep) {
        self.transforms.pop();
        // SAFETY: Puts back the target `begin_keep` replaced.
        unsafe { self.gpu.dc.SetTarget(&keep.previous) };
        self.apply();
        self.tilted = keep.tilted;
        self.opacity = keep.opacity;
        with_cache(|cache| {
            let now = cache.frame;
            cache.kept.insert(keep.key, (keep.bitmap, now));
        });
    }
}
