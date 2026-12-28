macro_rules! section {
    ($(#[$meta:meta])* $name:ident { $($(#[$fmeta:meta])* $field:ident : $ty:ty = $default:expr),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        pub struct $name {
            $($(#[$fmeta])* pub $field: $ty,)*
        }

        impl Default for $name {
            fn default() -> Self {
                Self { $($field: $default,)* }
            }
        }
    };
}

mod appearance;
mod bar;
mod desktop;
mod shell;
mod types;

pub use appearance::{Appearance, Performance, ThemeConfig};
pub use bar::{
    Bar, BarClock, BarFolder, BarMonitors, BarMonitorsMode, BarPopouts, Border, DEFAULT_BAR_TITLE,
    General, ScrollActions, Workspaces,
};
pub use desktop::{Desktop, DesktopTheme, FenceSetting, MusicLook, ScreenLook, Visual, Widget};
pub use shell::{Dashboard, LYRICS_SOURCES, Launcher, Osd, Paths, Services, Session};
pub use types::{
    Entry, FontConfig, FontFamily, GalleryStyle, Language, Mode, Scale, SchemeSource, Side,
    Transparency, swap_apps_and_name,
};

pub const CURRENT_VERSION: u32 = 4;

section!(
    /// The whole configuration.
    Config {
        version: u32 = CURRENT_VERSION,
        appearance: Appearance = Appearance::default(),
        theme: ThemeConfig = ThemeConfig::default(),
        general: General = General::default(),
        border: Border = Border::default(),
        bar: Bar = Bar::default(),
        dashboard: Dashboard = Dashboard::default(),
        launcher: Launcher = Launcher::default(),
        osd: Osd = Osd::default(),
        session: Session = Session::default(),
        services: Services = Services::default(),
        paths: Paths = Paths::default(),
        desktop: Desktop = Desktop::default(),
    }
);

impl Config {
    /// Whether the bar shows the keyboard language, and so the shell (not
    /// Windows) answers Win+Space.
    #[must_use]
    pub fn keyboard_switcher(&self) -> bool {
        self.bar
            .status_icons
            .iter()
            .any(|e| e.id == "kbLayout" && e.enabled)
    }

    /// How deep the frame around the screen is, on the edges without the
    /// bar: none with a bar that goes without it.
    #[must_use]
    pub fn frame_depth(&self) -> f32 {
        if self.bar.frameless() {
            0.0
        } else {
            self.border.thickness
        }
    }

    /// Clamps values the shell cannot draw sensibly.
    #[must_use]
    pub fn sanitized(self) -> Self {
        crate::migrate::sanitize(self)
    }
}
