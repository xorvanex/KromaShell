use super::types::{FontConfig, Mode, Scale, SchemeSource, Transparency};

section!(
    /// Colours.
    ThemeConfig {
        source: SchemeSource = SchemeSource::Wallpaper,
        /// `#rrggbb`, used when `source` is `custom`.
        source_color: String = "#9ccbfb".into(),
        /// More `#rrggbb` colours for the `custom` source; empty ones come
        /// from `source_color`.
        custom_secondary: String = String::new(),
        custom_tertiary: String = String::new(),
        custom_surface: String = String::new(),
        custom_text: String = String::new(),
        mode: Mode = Mode::Dark,
        /// Material scheme variant: tonalSpot, vibrant, expressive, neutral,
        /// monochrome, fidelity, content, rainbow, fruitSalad.
        variant: String = "tonalSpot".into(),
        /// Liquid glass: the whole shell as clear glass that bends what is
        /// behind it, over the light or the dark mode.
        liquid_glass: bool = false,
        /// How much the glass is coloured, so words on it read: 0 is clear.
        glass_tint: f32 = 0.22,
        /// The glass around the windows: "soft" (it blurs and bends what is
        /// behind), "clear" (only its edge shows) or "pane" (clear, with the
        /// bar and its groups as panes of the menus' glass).
        glass_frame: String = "soft".into(),
        /// How much shows through the glass of the bar and the frame: 1 is
        /// all of it, 0 the theme's solid colour.
        frame_transparency: f32 = 1.0,
    }
);

section!(
    /// Global looks.
    Appearance {
        rounding: Scale = Scale::default(),
        spacing: Scale = Scale::default(),
        padding: Scale = Scale::default(),
        font: FontConfig = FontConfig::default(),
        /// Multiplies every animation duration; 0 turns animations off.
        anim_scale: f32 = 1.0,
        /// Star Play, the arcade start screen, while the shell starts.
        startup_animation: bool = true,
        /// The "Game Over" screens before shutting down, restarting,
        /// signing out or sleeping.
        shutdown_animation: bool = true,
        /// A soft neon light around the windows' area, beating with the
        /// music.
        neon_frame: bool = true,
        /// Its colour (`#rrggbb`), lit without music too; empty follows the
        /// playing song's cover, and goes out with it.
        neon_color: String = String::new(),
        /// How fast the neon wave travels (1 = the design's rhythm).
        neon_speed: f32 = 1.0,
        /// Thickness multiplier of the neon tube (1 = the design's width).
        neon_width: f32 = 1.0,
        /// How far the neon glow reaches inward (1 = the design's reach).
        neon_height: f32 = 1.0,
        /// How strongly the music expands the neon glow (0 = none).
        neon_expand: f32 = 1.0,
        /// Brightness multiplier of the neon light (1 = the design's).
        neon_intensity: f32 = 1.0,
        /// How hard the shell works for its looks: `max` (performance
        /// first), `balanced` or `visual` (looks first). See
        /// `Appearance::performance`.
        performance: String = "balanced".into(),
        transparency: Transparency = Transparency::default(),
    }
);

/// How hard the shell works for its looks (`appearance.performance`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Performance {
    /// Fewer frames, shorter animations, no glass blur and no neon frame.
    Max,
    Balanced,
    /// Every effect, at the smoothest rate.
    Visual,
}

impl Appearance {
    #[must_use]
    pub fn performance(&self) -> Performance {
        match self.performance.as_str() {
            "max" => Performance::Max,
            "visual" => Performance::Visual,
            _ => Performance::Balanced,
        }
    }

    /// The animation durations' multiplier, the profile's included: the
    /// performance profile shortens them.
    #[must_use]
    pub fn anim(&self) -> f32 {
        match self.performance() {
            Performance::Max => self.anim_scale * 0.6,
            _ => self.anim_scale,
        }
    }

    /// Milliseconds between frames of the desktop's moving widgets;
    /// `smooth` for the ones that move every frame (Beautiful lyrics).
    #[must_use]
    pub fn frame_ms(&self, smooth: bool) -> u32 {
        match (self.performance(), smooth) {
            (Performance::Max, true) => 33,
            (Performance::Max, false) => 50,
            (Performance::Balanced, true) | (Performance::Visual, _) => 16,
            (Performance::Balanced, false) => 33,
        }
    }

    /// Whether the neon frame shows (on, and not in the performance
    /// profile).
    #[must_use]
    pub fn neon(&self) -> bool {
        self.neon_frame && self.performance() != Performance::Max
    }

    /// Whether panels are frosted glass (the blurred wallpaper under them);
    /// the performance profile draws them plain.
    #[must_use]
    pub fn glass(&self) -> bool {
        self.performance() != Performance::Max
    }
}
