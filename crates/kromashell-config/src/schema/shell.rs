use super::types::{GalleryStyle, Side};

/// The values of `dashboard.lyrics_source`.
pub const LYRICS_SOURCES: &[&str] = &[
    "auto",
    "lrclib",
    "unison",
    "betterLyrics",
    "netease",
    "kugou",
    "qq",
];

section!(
    /// The drawer at the top: date, calendar, media, resources.
    Dashboard {
        enabled: bool = true,
        /// Deprecated since v1.3.0; retained temporarily until settings/shell cleanup completes.
        #[serde(skip_serializing)]
        sections: Vec<String> = vec!["dashboard".into(), "media".into(), "performance".into(), "weather".into(), "workspaces".into()],
        show_on_hover: bool = true,
        drag_threshold: f32 = 50.0,
        /// The edge it opens from: top (the default), bottom, left or right.
        side: Side = Side::Top,
        /// Refresh interval of the resource meters, in milliseconds.
        resource_update_interval: u32 = 1000,
        /// A small island at the top shows the playing song's synced lyrics.
        /// Off by default: it looks the song up on lrclib.net and on
        /// Better Lyrics (Unison and its API).
        lyrics: bool = false,
        /// How the lyrics move: `sweep` (colour fills word by word), `word`
        /// (the word being sung stands out), `line` (whole lines slide in)
        /// or `fade` (lines fade into each other).
        lyrics_animation: String = "sweep".into(),
        /// Where the lyrics are looked up: `auto` (every service at once) or
        /// only one of them: `lrclib`, `unison`, `betterLyrics`, `netease`,
        /// `kugou` or `qq`.
        lyrics_source: String = "auto".into(),
        /// How the playing song looks: `front` (the cover fills the card,
        /// the title over it) or `classic` (a round cover in a progress arc).
        media_style: String = "front".into(),
        /// Performance page arrangement: `rings`, `tiles` or `caelestia`.
        performance_style: String = "rings".into(),
        /// Size of the dashboard, 1 = normal.
        scale: f32 = 1.0,
    }
);

section!(
    /// The app launcher at the bottom.
    Launcher {
        enabled: bool = true,
        show_on_hover: bool = false,
        drag_threshold: f32 = 50.0,
        /// The edge it opens from: bottom (the default), top, left or right.
        side: Side = Side::Bottom,
        action_prefix: String = ">".into(),
        /// `super` (tap the Windows key), `alt+space`, `ctrl+space`, or `none`.
        hotkey: String = "super".into(),
        /// Shortcuts that run a launcher command from anywhere: the
        /// command's id (`wallpaper`, `neon`…) and its keys
        /// (`ctrl+shift+w`).
        shortcuts: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new(),
        /// What Win+1 … Win+9 do: `apps` (that app of the bar) or
        /// `desktops` (go to that desktop). Ctrl+Win+number does the other.
        win_numbers: String = "apps".into(),
        enable_calculator: bool = true,
        /// Wallpaper gallery selection style.
        gallery_style: GalleryStyle = GalleryStyle::Cinematic,
        /// Enables the gallery's selection animation and motion effects.
        gallery_animation: bool = true,
        /// Whether Settings has been opened: until then its button in the
        /// launcher glows, so it is found.
        settings_seen: bool = false,
    }
);

section!(
    /// Volume and brightness sliders on the right edge (the left one when
    /// the bar is on the right).
    Osd {
        enabled: bool = true,
        hide_delay: u32 = 2000,
        enable_brightness: bool = true,
        enable_microphone: bool = false,
        /// Each app's volume beside the main one, as Windows' mixer.
        enable_mixer: bool = true,
        /// Clicking the bar's volume icon opens the volume mixer instead of
        /// muting. While the mixer is enabled this also turns the audio
        /// status icon on in the bar.
        volume_icon_opens_mixer: bool = false,
        /// Where along the edge they come out, and so where resting the
        /// pointer opens them: `top`, `center` or `bottom`.
        position: String = "center".into(),
    }
);

section!(
    /// The control centre beside the user's picture: Wi-Fi, music, sliders,
    /// tiles, the timer and the session buttons.
    Session {
        enabled: bool = true,
        drag_threshold: f32 = 30.0,
        /// `ctrl+alt+delete`-free shortcut for the session menu.
        hotkey: String = "ctrl+alt+end".into(),
        /// Ask for confirmation in KromaShell's own UI before shutting down or
        /// restarting (not for lock, sleep, hibernate or sign out).
        confirm_power: bool = true,
    }
);

section!(Services {
    use_twelve_hour_clock: bool = false,
    /// Maximum volume the sliders reach, 1 = 100 %.
    max_volume: f32 = 1.0,
    audio_increment: f32 = 0.05,
    brightness_increment: f32 = 0.1,
    weather_location: String = String::new(),
    use_fahrenheit: bool = false,
});

section!(Paths {
    /// Folder the wallpaper switcher lists; empty means Pictures\Wallpapers.
    wallpaper_dir: String = String::new(),
});
