//! Direct2D drawing in logical pixels, with the caches that make it cheap
//! to redraw a whole screen every animation frame.

mod cache;
mod effects;
mod images;
mod layers;
mod shapes;
mod text;

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

use kromashell_core::geom::Rect;
use kromashell_theme::Color;
use windows::{
    Win32::{
        Foundation::RECT,
        Graphics::Direct2D::{
            Common::{D2D_RECT_F, D2D1_COLOR_F},
            D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_CAP_STYLE_ROUND, D2D1_LINE_JOIN_ROUND,
            D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES1, ID2D1Bitmap1, ID2D1Image,
            ID2D1SolidColorBrush, ID2D1StrokeStyle,
        },
    },
    core::Interface,
};
use windows_numerics::Matrix3x2;

use super::{Gpu, Liquid};

pub use cache::{Cache, forget_image, with_cache};
pub use effects::turned_point;
pub use layers::Layer;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Start,
    Center,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: f32,
    pub mono: bool,
    /// A font from `kromashell_config::WIDGET_FONTS` (its index + 1); 0 is
    /// the theme's.
    pub face: u8,
    pub align: Align,
    pub wrap: bool,
}

impl TextStyle {
    #[must_use]
    pub const fn new(size: f32) -> Self {
        Self {
            size,
            weight: 400.0,
            mono: false,
            face: 0,
            align: Align::Start,
            wrap: false,
        }
    }

    #[must_use]
    pub const fn weight(mut self, weight: f32) -> Self {
        self.weight = weight;
        self
    }

    #[must_use]
    pub const fn center(mut self) -> Self {
        self.align = Align::Center;
        self
    }

    /// Wraps onto as many lines as the rect holds, from the top, the last
    /// one trimmed with an ellipsis.
    #[must_use]
    pub const fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    /// In the font named `name` (one of `faces()`); the theme's
    /// otherwise.
    #[must_use]
    pub fn face(mut self, name: &str) -> Self {
        self.face = if name.is_empty() {
            0
        } else {
            faces()
                .iter()
                .position(|f| f == name)
                .map_or(0, |i| (i + 1).min(255) as u8)
        };
        self
    }

    #[must_use]
    pub const fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
}

/// Fonts widgets can use: Windows' own picks (`WIDGET_FONTS`), then the
/// ones the user installed, read again at most every half minute.
pub fn faces() -> Vec<String> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static LIST: Mutex<Option<(Instant, Vec<String>)>> = Mutex::new(None);
    let Ok(mut list) = LIST.lock() else {
        return kromashell_config::WIDGET_FONTS
            .iter()
            .map(|f| (*f).to_string())
            .collect();
    };
    if let Some((at, names)) = list.as_ref()
        && at.elapsed() < Duration::from_secs(30)
    {
        return names.clone();
    }
    let mut names: Vec<String> = kromashell_config::WIDGET_FONTS
        .iter()
        .map(|f| (*f).to_string())
        .collect();
    for name in kromashell_shell::user_fonts::installed() {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            names.push(name);
        }
    }
    *list = Some((Instant::now(), names.clone()));
    names
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Family {
    Sans,
    Mono,
    Icon,
    /// A font of `WIDGET_FONTS`, by index + 1.
    Face(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct FormatKey {
    pub(super) family: Family,
    /// Tenths of a DIP.
    pub(super) size: u32,
    pub(super) weight: u16,
    /// Percent.
    pub(super) fill: u8,
}

pub(super) fn hashed(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

pub(super) fn color(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

pub(super) fn d2d_rect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.x + r.w,
        bottom: r.y + r.h,
    }
}

pub(super) fn rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    D2D1_ROUNDED_RECT {
        rect: d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}

pub(super) fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// What tells one laid out text from another.
pub(super) fn layout_key(text: &str, style: TextStyle, max_w: f32, max_h: f32) -> u64 {
    hashed((
        text,
        style.size.to_bits(),
        style.weight.to_bits(),
        (style.mono, style.face, style.wrap),
        style.align == Align::Center,
        max_w.to_bits(),
        max_h.to_bits(),
    ))
}

/// A picture being drawn to be kept (`Painter::begin_keep`).
pub struct Keep {
    pub(super) key: u64,
    pub(super) bitmap: ID2D1Bitmap1,
    pub(super) previous: ID2D1Image,
    pub(super) tilted: bool,
    pub(super) opacity: f32,
}

pub struct Painter<'a> {
    pub(super) gpu: &'a Gpu,
    pub(super) transforms: Vec<Matrix3x2>,
    pub(super) clips: Vec<RECT>,
    /// Drawing into a tilted widget's own bitmap, where lenses cannot go.
    pub(super) tilted: bool,
    pub opacity: f32,
    /// How liquid glass looks in this frame (sizes in logical pixels) and
    /// its colour, while that theme is on.
    pub glass: Option<(Liquid, Color)>,
}

impl<'a> Painter<'a> {
    pub(super) fn new(gpu: &'a Gpu, _dpi: f32) -> Self {
        // SAFETY: Resets the device context's transform for this frame.
        unsafe { gpu.dc.SetTransform(&Matrix3x2::identity()) };
        with_cache(Cache::next_frame);
        Self {
            gpu,
            transforms: Vec::new(),
            clips: Vec::new(),
            tilted: false,
            opacity: 1.0,
            glass: None,
        }
    }

    pub(super) fn brush(&self, c: Color) -> Option<ID2D1SolidColorBrush> {
        let c = c.with_alpha(c.a * self.opacity);
        with_cache(|cache| {
            if cache.brush.is_none() {
                // SAFETY: Creates a brush on this device context.
                cache.brush = unsafe { self.gpu.dc.CreateSolidColorBrush(&color(c), None) }.ok();
            }
            let brush = cache.brush.clone()?;
            // SAFETY: Recolours the shared brush before its single use.
            unsafe { brush.SetColor(&color(c)) };
            Some(brush)
        })
    }

    pub(super) fn round_stroke(&self) -> Option<ID2D1StrokeStyle> {
        with_cache(|cache| {
            if cache.round.is_none() {
                // SAFETY: Plain factory call.
                cache.round = unsafe {
                    self.gpu.d2d_factory.CreateStrokeStyle(
                        &D2D1_STROKE_STYLE_PROPERTIES1 {
                            startCap: D2D1_CAP_STYLE_ROUND,
                            endCap: D2D1_CAP_STYLE_ROUND,
                            dashCap: D2D1_CAP_STYLE_ROUND,
                            lineJoin: D2D1_LINE_JOIN_ROUND,
                            ..Default::default()
                        },
                        None,
                    )
                }
                .ok()
                .and_then(|s| s.cast().ok());
            }
            cache.round.clone()
        })
    }

    pub fn clip(&mut self, r: Rect) {
        // SAFETY: Balanced by `unclip`.
        unsafe {
            self.gpu
                .dc
                .PushAxisAlignedClip(&d2d_rect(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
        let mut clip = self.physical(r);
        if let Some(outer) = self.clips.last() {
            clip.left = clip.left.max(outer.left);
            clip.top = clip.top.max(outer.top);
            clip.right = clip.right.min(outer.right).max(clip.left);
            clip.bottom = clip.bottom.min(outer.bottom).max(clip.top);
        }
        self.clips.push(clip);
    }

    pub fn unclip(&mut self) {
        if self.clips.pop().is_some() {
            // SAFETY: Pops a clip pushed by `clip`.
            unsafe { self.gpu.dc.PopAxisAlignedClip() };
        }
    }

    pub(super) fn current(&self) -> Matrix3x2 {
        self.transforms
            .last()
            .copied()
            .unwrap_or_else(Matrix3x2::identity)
    }

    pub(super) fn apply(&self) {
        // SAFETY: Sets the transform for subsequent drawing.
        unsafe { self.gpu.dc.SetTransform(&self.current()) };
    }

    /// Draws `f` rotated by `degrees` around `(cx, cy)`.
    pub fn rotated(&mut self, degrees: f32, cx: f32, cy: f32, f: impl FnOnce(&mut Self)) {
        let next = Matrix3x2::translation(-cx, -cy)
            * Matrix3x2::rotation(degrees)
            * Matrix3x2::translation(cx, cy)
            * self.current();
        self.transforms.push(next);
        self.apply();
        f(self);
        self.transforms.pop();
        self.apply();
    }

    /// Starts drawing what falls inside `r` into its own bitmap, to be
    /// turned in depth by `end_tilt`: `degrees` around the vertical axis,
    /// `pitch` around the horizontal one. `None` (draw as usual) when flat.
    /// Physical pixels per logical pixel in this frame.
    pub fn dpi_scale(&self) -> f32 {
        let (mut dpi_x, mut dpi_y) = (96.0, 96.0);
        // SAFETY: Reads the device context's DPI.
        unsafe { self.gpu.dc.GetDpi(&mut dpi_x, &mut dpi_y) };
        dpi_x / 96.0
    }

    /// Empties `r` (what was drawn there is gone), for a frame that only
    /// draws some parts again.
    pub fn wipe(&mut self, r: Rect) {
        self.clip(r);
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe { self.gpu.dc.Clear(Some(&D2D1_COLOR_F::default())) };
        self.unclip();
    }

    /// Scales what is drawn next by `scale` around `(cx, cy)`, until
    /// `pop_transform` (for drawing code that cannot be a closure).
    pub fn push_scale(&mut self, scale: f32, cx: f32, cy: f32) {
        let next = Matrix3x2::translation(-cx, -cy)
            * Matrix3x2::scale(scale, scale)
            * Matrix3x2::translation(cx, cy)
            * self.current();
        self.transforms.push(next);
        self.apply();
    }

    /// Like `push_scale`, with its own scale across (`sx`) and down (`sy`).
    pub fn push_scale_xy(&mut self, sx: f32, sy: f32, cx: f32, cy: f32) {
        let next = Matrix3x2::translation(-cx, -cy)
            * Matrix3x2::scale(sx, sy)
            * Matrix3x2::translation(cx, cy)
            * self.current();
        self.transforms.push(next);
        self.apply();
    }

    /// Undoes the last `push_scale`.
    pub fn pop_transform(&mut self) {
        self.transforms.pop();
        self.apply();
    }

    /// Draws `f` scaled by `scale` around `(cx, cy)`.
    pub fn scaled(&mut self, scale: f32, cx: f32, cy: f32, f: impl FnOnce(&mut Self)) {
        if (scale - 1.0).abs() < 0.001 {
            f(self);
            return;
        }
        let next = Matrix3x2::translation(-cx, -cy)
            * Matrix3x2::scale(scale, scale)
            * Matrix3x2::translation(cx, cy)
            * self.current();
        self.transforms.push(next);
        self.apply();
        f(self);
        self.transforms.pop();
        self.apply();
    }

    /// Draws `f` at `opacity` (multiplied with the current opacity).
    pub fn faded(&mut self, opacity: f32, f: impl FnOnce(&mut Self)) {
        let before = self.opacity;
        self.opacity *= opacity.clamp(0.0, 1.0);
        if self.opacity > 0.003 {
            f(self);
        }
        self.opacity = before;
    }
}

impl Drop for Painter<'_> {
    fn drop(&mut self) {
        while !self.clips.is_empty() {
            self.unclip();
        }
        // SAFETY: Leaves the context untransformed for the next frame.
        unsafe { self.gpu.dc.SetTransform(&Matrix3x2::identity()) };
    }
}
