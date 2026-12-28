use serde::{Deserialize, Serialize};

use super::types::{Entry, Language, Side, entries};

/// What the bar's active-window item reads on the bare desktop unless the
/// user picks another [`Bar::default_title`].
pub const DEFAULT_BAR_TITLE: &str = "KromaShell";

section!(General {
    language: Language = Language::System,
    /// Hide the Windows taskbar while the shell runs.
    replace_taskbar: bool = true,
    /// Nothing of the Windows taskbar can show or take the mouse, even if
    /// Windows brings it up (with the taskbar replaced).
    taskbar_off: bool = false,
    /// Windows' Start menu never shows while the shell runs (with its own
    /// launcher on and the taskbar replaced).
    hide_start: bool = true,
    /// Keep maximized windows inside the frame.
    reserve_space: bool = true,
    /// Look for a newer version while Settings is open, and once a day in
    /// the background (the shell shows a bubble when there is one).
    check_updates: bool = true,
    /// Install updates in the background, once a day.
    auto_update: bool = false,
});

section!(
    /// The frame drawn around every screen.
    Border {
        thickness: f32 = 10.0,
        rounding: f32 = 25.0,
        /// How softly drawers melt into the frame.
        smoothing: f32 = 20.0,
    }
);

section!(Workspaces {
    shown: u32 = 3,
    active_indicator: bool = true,
    show_windows: bool = true,
    max_window_icons: u32 = 10,
    /// With several monitors, each bar shows the apps open on its own (and
    /// the pins); otherwise every bar shows them all.
    per_monitor: bool = true,
});

section!(BarClock {
    show_icon: bool = true,
    show_date: bool = false,
    show_seconds: bool = false,
});

section!(ScrollActions {
    workspaces: bool = true,
    volume: bool = true,
    brightness: bool = true,
});

section!(BarPopouts {
    active_window: bool = true,
    tray: bool = true,
    status_icons: bool = true,
});

/// Which monitors show the bar (`bar.monitors.mode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BarMonitorsMode {
    /// Every connected monitor (the default).
    #[default]
    All,
    /// Only Windows' main monitor.
    Primary,
    /// The monitors listed in `BarMonitors::selected`.
    Selected,
}

section!(
    /// Which monitors show the bar.
    BarMonitors {
        mode: BarMonitorsMode = BarMonitorsMode::All,
        /// Stable monitor ids (device interface paths such as
        /// `\\?\DISPLAY#…`, or `\\.\DISPLAY1` when Windows has none) that
        /// show the bar in `selected` mode.
        selected: Vec<String> = Vec::new(),
    }
);

impl BarMonitors {
    /// Which of `monitors` (stable id, whether it is Windows' primary one)
    /// show the bar, in the same order.
    #[must_use]
    pub fn visible(&self, monitors: &[(&str, bool)]) -> Vec<bool> {
        let primary = || {
            let mut shown = vec![false; monitors.len()];
            if let Some(at) = monitors
                .iter()
                .position(|&(_, is_primary)| is_primary)
                .or_else(|| (!monitors.is_empty()).then_some(0))
            {
                shown[at] = true;
            }
            shown
        };
        match self.mode {
            BarMonitorsMode::All => vec![true; monitors.len()],
            BarMonitorsMode::Primary => primary(),
            BarMonitorsMode::Selected => {
                let shown: Vec<bool> = monitors
                    .iter()
                    .map(|&(id, _)| {
                        self.selected
                            .iter()
                            .any(|chosen| chosen.eq_ignore_ascii_case(id))
                    })
                    .collect();
                if shown.iter().any(|&on| on) {
                    shown
                } else {
                    primary()
                }
            }
        }
    }

    /// Whether `monitors` (stable id, primary flag) show the bar on the
    /// monitor at `index`.
    #[must_use]
    pub fn shown_at(&self, monitors: &[(&str, bool)], index: usize) -> bool {
        self.visible(monitors).get(index).copied().unwrap_or(false)
    }
}

section!(
    /// The bar along one screen edge.
    Bar {
        /// The edge it sits on: left (the default), right, top or bottom.
        side: Side = Side::Left,
        /// How it looks: `frame` (the default) is one with the frame around
        /// the screen; `islands`, `glass`, `float` and `dock` have no frame
        /// at all, only pieces of their own over the desktop.
        style: String = "frame".into(),
        /// Its items gathered in the middle on a soft glass island (as a
        /// dock) instead of spread along the edge. Without a frame, the
        /// logo and the apps in the middle instead of at the bar's start.
        centered: bool = false,
        /// Always shown and reserved; otherwise it slides out on hover.
        persistent: bool = true,
        /// Size of the bar, 1 = normal.
        scale: f32 = 1.0,
        /// How large its app icons are: `small`, `medium`, `large` or
        /// `custom` (`custom_icon_size`).
        icon_size: String = "medium".into(),
        /// 20 to 100; 50 is `medium`.
        custom_icon_size: u32 = 50,
        /// Which monitors show the bar: all (the default), only the main
        /// one, or the chosen ones.
        monitors: BarMonitors = BarMonitors::default(),
        /// What the bar's active-window item reads when no window is open
        /// (the bare desktop). Blank falls back to "KromaShell".
        default_title: String = DEFAULT_BAR_TITLE.into(),
        /// An image file for the logo at the top (PNG with transparency
        /// works best); empty uses KromaShell's.
        logo: String = String::new(),
        /// How that image sits in its square: `cover` fills it, cropping
        /// what is left over; `contain` shows it whole.
        logo_fit: String = "cover".into(),
        /// How round its corners are: 0 is a square, 100 a circle.
        logo_rounding: u32 = 30,
        show_on_hover: bool = true,
        drag_threshold: f32 = 20.0,
        entries: Vec<Entry> = entries(&[
            ("logo", true),
            ("workspaces", true),
            ("spacer", true),
            ("activeWindow", true),
            ("spacer", true),
            // The song playing: its cover, title, play/pause and progress.
            ("music", true),
            ("tray", true),
            // Off until switched on: it looks the weather up by the
            // machine's address.
            ("weather", false),
            ("claudeQuota", false),
            ("clock", true),
            ("statusIcons", true),
            // The bell: KromaShell's own notices, to read later.
            ("notifications", true),
            // The user's picture: the control centre comes out of it.
            ("power", true),
        ]),
        status_icons: Vec<Entry> = entries(&[
            // Only the battery: the rest is in the control centre.
            ("lockStatus", false),
            ("audio", false),
            ("microphone", false),
            // Only shows with two or more keyboard layouts installed.
            ("kbLayout", true),
            ("network", false),
            ("bluetooth", false),
            ("battery", true),
        ]),
        workspaces: Workspaces = Workspaces::default(),
        clock: BarClock = BarClock::default(),
        scroll_actions: ScrollActions = ScrollActions::default(),
        popouts: BarPopouts = BarPopouts::default(),
        /// Apps pinned to the bar, in order (`shell:AppsFolder\…` ids or
        /// program paths). Unset, the bar shows Windows' taskbar pins; the
        /// first pin or unpin in the bar starts this list from them.
        #[serde(skip_serializing_if = "Option::is_none")]
        pins: Option<Vec<String>> = None,
        /// The user's app folders beside the pins (Games, Office…), each
        /// opening as a bubble of its apps.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        folders: Vec<BarFolder> = Vec::new(),
    }
);

/// An app folder in the bar: a name the user gave it and its apps' ids.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarFolder {
    pub name: String,
    pub apps: Vec<String>,
}

impl Bar {
    /// The looks with no frame around the screen.
    pub const FRAMELESS: [&str; 4] = ["islands", "glass", "float", "dock"];

    /// Whether the bar's look goes without the frame around the screen.
    #[must_use]
    pub fn frameless(&self) -> bool {
        Self::FRAMELESS.contains(&self.style.as_str())
    }

    /// Whether the logo's image fills its square (else it shows whole).
    #[must_use]
    pub fn logo_covers(&self) -> bool {
        self.logo_fit != "contain"
    }

    /// How large the app icons are, from 20 to 100.
    #[must_use]
    pub fn icon_step(&self) -> u32 {
        match self.icon_size.as_str() {
            "small" => 35,
            "large" => 75,
            "custom" => self.custom_icon_size,
            _ => 50,
        }
    }
}
