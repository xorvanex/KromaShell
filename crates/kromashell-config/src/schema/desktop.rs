use crate::defaults::{WIDGET_PARTS, widget};

section!(
    /// One widget on the desktop.
    Widget {
        /// `clock`, `music`, `lyrics`, `calendar`, `notes`, `system`,
        /// `claude` (Claude Code's tokens) or `text` (the user's own words).
        kind: String = "clock".into(),
        /// How it looks; each kind has its own (see `WIDGET_STYLES`).
        style: String = String::new(),
        /// Theme colour it is drawn in: `primary`, `secondary` or `tertiary`.
        color: String = "primary".into(),
        /// The colour a `duotone` text ends in, as `color`.
        color2: String = "tertiary".into(),
        /// Card behind it: `glass` (frosted wallpaper), `solid` or `none`.
        background: String = "glass".into(),
        /// Which screen: 0 is the main one, then the others left to right.
        screen: u32 = 0,
        /// Top-left corner as a fraction of the screen (0–1), so widgets keep
        /// their place when the resolution changes.
        x: f32 = 0.1,
        y: f32 = 0.1,
        /// Size in logical pixels.
        width: f32 = 300.0,
        height: f32 = 160.0,
        /// The text of a `notes` or a `text` widget.
        text: String = String::new(),
        /// Which kept note a `notes` widget shows (the shell keeps every
        /// note apart from the widgets, in `notes\notes.json`); 0 = none yet.
        note: u64 = 0,
        /// The pieces it shows (see `WIDGET_PARTS`); empty shows its defaults.
        parts: Vec<String> = Vec::new(),
        /// The font of its main text (a clock's time): empty is the
        /// theme's; otherwise one of `WIDGET_FONTS`.
        font: String = String::new(),
        /// Turned in depth, in degrees: positive brings its left side
        /// closer and sends the right side back; 0 is flat.
        tilt: f32 = 0.0,
        /// Turned in depth around the horizontal axis, in degrees: positive
        /// brings its top closer and sends the bottom back. Combines with
        /// `tilt`.
        tilt_y: f32 = 0.0,
        /// Which widgets are drawn over which where they overlap: a higher
        /// layer is in front; equal layers keep the list's order.
        layer: i32 = 0,
        /// How fast a `drip` music widget drips:
        /// `slow`, `normal` or `fast`.
        drip: String = "normal".into(),
        /// How it shows the sound, for the ones that do (see [`Visual`]):
        /// how many bars; 0 is as many as fit.
        bars: u32 = 0,
        /// Where the low end is, from which it spreads: `right` (left to
        /// right), `left`, `center` (outwards) or `edges` (inwards); empty
        /// is the style's own.
        flow: String = String::new(),
        /// What the bars grow from: `bottom`, `middle` or `top`.
        grow: String = "bottom".into(),
        /// How much it moves: `low`, `normal` or `high`.
        sense: String = "normal".into(),
        /// What it brings out: `even`, `bass`, `voice` or `treble`.
        tone: String = "even".into(),
        /// A mouth in full `color`, only its `line`, or that line in `neon`.
        look: String = "color".into(),
        /// How much of the wallpaper's light and shade a mouth takes: `none`,
        /// `soft` or `strong`.
        blend: String = "none".into(),
        /// It goes behind what stands out in the wallpaper.
        depth: bool = false,
        /// Legacy field read only to migrate detached clock dates into `date` widgets.
        #[serde(skip_serializing)]
        date_free: bool = false,
        #[serde(skip_serializing)]
        date_x: f32 = -1.0,
        #[serde(skip_serializing)]
        date_y: f32 = -1.0,
        #[serde(skip_serializing)]
        date_size: f32 = 22.0,
        /// A clock's hours and minutes apart, each moved and sized on its own.
        split: bool = false,
        /// Where the minutes are (top-left corner, as a fraction of the
        /// screen); below 0, beside the hours.
        minutes_x: f32 = -1.0,
        minutes_y: f32 = -1.0,
        /// Their size in logical pixels; 0, the clock's own.
        minutes_w: f32 = 0.0,
        minutes_h: f32 = 0.0,
        /// While drawn: the whole time (0), only the hours (1) or only the
        /// minutes (2). Never saved.
        #[serde(skip)]
        piece: u8 = 0,
    }
);

/// A choice about how a widget shows the sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visual {
    Bars,
    Flow,
    Grow,
    Sense,
    Tone,
    Look,
    Blend,
}

impl Visual {
    /// The ones a widget of this kind and style has.
    #[must_use]
    pub fn of(kind: &str, style: &str) -> &'static [Self] {
        use Visual::{Bars, Blend, Flow, Grow, Look, Sense, Tone};
        match (kind, style) {
            ("visualizer", "wave") => &[Flow, Sense, Tone],
            ("visualizer", "circle" | "minimal") => &[Bars, Flow, Sense, Tone],
            ("visualizer", "fluid") => &[Flow, Grow, Sense, Tone],
            ("visualizer", "pulse") => &[Sense, Tone],
            ("visualizer", "mouth") => &[Look, Blend, Sense],
            ("visualizer", _) => &[Bars, Flow, Grow, Sense, Tone],
            ("music", "spectrum") => &[Bars, Flow, Sense, Tone],
            _ => &[],
        }
    }

    /// What can be chosen, as it is kept.
    #[must_use]
    pub fn choices(self) -> &'static [&'static str] {
        match self {
            Self::Bars => &["0", "16", "24", "32", "48", "64", "96", "128"],
            Self::Flow => &["right", "left", "center", "edges"],
            Self::Grow => &["bottom", "middle", "top"],
            Self::Sense => &["low", "normal", "high"],
            Self::Tone => &["even", "bass", "voice", "treble"],
            Self::Look => &["color", "line", "neon"],
            Self::Blend => &["none", "soft", "strong"],
        }
    }

    /// Whether `widget` has this choice made.
    #[must_use]
    pub fn chosen(self, widget: &Widget, choice: &str) -> bool {
        match self {
            Self::Bars => choice == widget.bars.to_string(),
            Self::Flow => choice == widget.flow(),
            Self::Grow => choice == widget.grow,
            Self::Sense => choice == widget.sense,
            Self::Tone => choice == widget.tone,
            Self::Look => choice == widget.look,
            Self::Blend => choice == widget.blend,
        }
    }

    pub fn choose(self, widget: &mut Widget, choice: &str) {
        if !self.choices().contains(&choice) {
            return;
        }
        match self {
            Self::Bars => widget.bars = choice.parse().unwrap_or(0),
            Self::Flow => widget.flow = choice.into(),
            Self::Grow => widget.grow = choice.into(),
            Self::Sense => widget.sense = choice.into(),
            Self::Tone => widget.tone = choice.into(),
            Self::Blend => widget.blend = choice.into(),
            Self::Look => {
                widget.look = choice.into();
                if choice != "color" {
                    widget.background = "none".into();
                }
            }
        }
    }
}

impl Widget {
    /// Whether it goes behind the wallpaper's subject.
    #[must_use]
    pub fn in_depth(&self) -> bool {
        self.depth
    }

    /// Which way the sound spreads over it: the user's choice, or the
    /// style's own.
    #[must_use]
    pub fn flow(&self) -> &str {
        match (self.flow.as_str(), self.style.as_str()) {
            ("", "circle" | "wave" | "pulse") => "center",
            ("", _) => "right",
            (flow, _) => flow,
        }
    }

    /// Whether its hours and minutes go apart.
    #[must_use]
    pub fn split_time(&self) -> bool {
        self.split && self.kind == "clock"
    }

    /// Legacy shim retained until Wave 4 updates clock callers.
    #[must_use]
    pub fn free_date(&self) -> bool {
        self.date_free && self.kind == "clock" && self.shows("date")
    }

    /// The date an older version let the user move apart from this clock,
    /// as a widget of its own where they had put it.
    pub(crate) fn take_date(&mut self) -> Option<Self> {
        let shown = self.parts.is_empty() || self.parts.iter().any(|p| p == "date");
        let moved = self.date_x >= 0.0 && self.date_y >= 0.0;
        let apart = std::mem::take(&mut self.date_free) || self.split;
        let (x, y) = (self.date_x, self.date_y);
        (self.date_x, self.date_y) = (-1.0, -1.0);
        if self.kind != "clock" || !(shown && moved && apart) {
            return None;
        }
        let size = self.date_size.clamp(10.0, 160.0);
        Some(Self {
            kind: "date".into(),
            style: String::new(),
            x,
            y,
            width: (size * 13.0 + 30.0).max(120.0),
            height: (size * 1.62 + 30.0).max(36.0),
            background: "none".into(),
            color: self.color.clone(),
            font: self.font.clone(),
            screen: self.screen,
            layer: self.layer,
            ..Self::default()
        })
    }

    /// Whether it shows `part` (its own choice, or the kind's default).
    #[must_use]
    pub fn shows(&self, part: &str) -> bool {
        if self.parts.is_empty() {
            WIDGET_PARTS
                .iter()
                .find(|(kind, _)| *kind == self.kind)
                .and_then(|(_, parts)| parts.iter().find(|(p, _)| *p == part))
                .is_some_and(|(_, on)| *on)
        } else {
            self.parts.iter().any(|p| p == part)
        }
    }

    /// Shows or hides `part`, starting from the defaults.
    pub fn set_part(&mut self, part: &str, on: bool) {
        if self.parts.is_empty() {
            self.parts = WIDGET_PARTS
                .iter()
                .find(|(kind, _)| *kind == self.kind)
                .map(|(_, parts)| {
                    parts
                        .iter()
                        .filter(|(_, on)| *on)
                        .map(|(p, _)| (*p).to_string())
                        .collect()
                })
                .unwrap_or_default();
        }
        self.parts.retain(|p| p != part);
        if on {
            self.parts.push(part.to_string());
        }
        // Nothing left: a marker keeps "all hidden" from meaning defaults.
        if self.parts.is_empty() {
            self.parts.push("none".into());
        }
    }
}

section!(
    /// A category box on the desktop, as the user left it.
    FenceSetting {
        /// Top-left corner as a fraction of the screen; below 0 the shell
        /// places it.
        x: f32 = -1.0,
        y: f32 = -1.0,
        /// Columns of icons; 0 picks them from how many there are.
        columns: u32 = 0,
        /// Only the title shows.
        collapsed: bool = false,
        /// Kept where it is: no dragging.
        locked: bool = false,
        /// Rows of icons shown before it scrolls; 0 fits the content.
        rows: u32 = 0,
        /// What its surface looks like: `glass`, `liquid`, `solid` or `none`.
        background: String = "glass".into(),
        /// Rolls up to its title unless the pointer is over it.
        auto_hide: bool = false,
        /// Which screen it is on, numbered as the widgets' are.
        #[serde(skip_serializing_if = "is_main")]
        screen: u32 = 0,
    }
);

section!(
    /// What one screen has of its own.
    ScreenLook {
        /// Its own wallpaper: a picture, a GIF or a video. Empty: the one
        /// every screen shows.
        wallpaper: String = String::new(),
        /// Whether it shows the musical wallpaper: `on` or `off`. Empty: as
        /// the main one, unless it has its own wallpaper.
        music: String = String::new(),
        /// Its colours, as the ones every screen shows; empty for those.
        music_color: String = String::new(),
        music_left: String = String::new(),
        music_right: String = String::new(),
    }
);

fn is_main(screen: &u32) -> bool {
    *screen == 0
}

section!(
    /// A saved arrangement of the desktop, applied from Settings.
    DesktopTheme {
        name: String = String::new(),
        widgets: Vec<Widget> = Vec::new(),
        arrange: String = "free".into(),
        hover_effect: String = "lift".into(),
    }
);

section!(
    /// KromaShell's own desktop: widgets over the wallpaper, behind windows.
    Desktop {
        /// KromaShell's own desktop in place of Windows': the wallpaper, the
        /// Desktop folder's icons and widgets.
        enabled: bool = true,
        /// Draw the wallpaper behind the desktop. Off, the real one shows
        /// through (Wallpaper Engine's included).
        wallpaper: bool = true,
        /// Take the colours and the glass from the screen itself, so they
        /// match what a wallpaper program draws; off, from the wallpaper
        /// file (cheaper, but only as faithful as its preview).
        sample_screen: bool = true,
        /// Show the Desktop folder's files and shortcuts.
        icons: bool = true,
        /// Desktop icon size preset: `small`, `medium`, `large` or `custom`.
        icon_size: String = "medium".into(),
        /// Custom desktop icon size, in logical pixels (16–64).
        custom_icon_size: u32 = 46,
        /// What an icon does under the pointer: `lift`, `glow`, `tile` or
        /// `none`.
        hover_effect: String = "lift".into(),
        /// Folders drawn in the theme's colours instead of Windows' yellow.
        themed_folders: bool = true,
        /// Those folders as panes of glass: the wallpaper, blurred, shows
        /// through them.
        glass_folders: bool = true,
        /// Where each desktop item sits: its id (path, lowercase) and its
        /// cell (column, row). Unknown items fill the first free cells; at
        /// first the layout comes from Windows' desktop.
        icon_cells: std::collections::BTreeMap<String, [u32; 2]> = std::collections::BTreeMap::new(),
        /// The screen of each desktop item that is not on the main one (id,
        /// lowercase -> number). With that screen away it shows on the main
        /// one, and goes back when the screen does.
        icon_screens: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new(),
        /// With several screens, new items and boxes go on to the next one
        /// once they fill half of the main one. Off, only when it is full.
        spread: bool = true,
        /// What each screen but the main one has of its own, by its number (1
        /// and on, left to right).
        screens: std::collections::BTreeMap<String, ScreenLook> = std::collections::BTreeMap::new(),
        /// How icons are laid out: `free` (where the user puts them) or
        /// `categories` (grouped in a box per category, placed by the shell).
        arrange: String = "free".into(),
        /// Categories the user gave items (id, lowercase → category key),
        /// over the ones guessed from their names.
        icon_categories: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new(),
        /// Each category box's place, columns and state, by category key.
        fences: std::collections::BTreeMap<String, FenceSetting> = std::collections::BTreeMap::new(),
        /// An animated wallpaper behind the icons and widgets: a GIF or a
        /// video file. Empty: Windows' wallpaper shows. Wallpaper Engine,
        /// while it runs, always comes first.
        #[serde(skip_serializing_if = "String::is_empty")]
        live_wallpaper: String = String::new(),
        /// The musical wallpaper: the word being sung over a gradient, in
        /// place of any other wallpaper but Wallpaper Engine's.
        music_wallpaper: bool = false,
        /// Its colours: `song` (the cover's), `theme`, or the user's `own`.
        music_color: String = "song".into(),
        /// The user's own, at the left and at the right (`#rrggbb`).
        music_left: String = String::new(),
        music_right: String = String::new(),
        /// Arrangements the user saved as themes.
        themes: Vec<DesktopTheme> = Vec::new(),
        /// The widgets of each arrangement of screens (keyed by their sizes,
        /// main screen first: `1536x864+1920x1080`), so the laptop alone
        /// and the laptop with a monitor each keep their own desk.
        layouts: std::collections::BTreeMap<String, Vec<Widget>> = std::collections::BTreeMap::new(),
        /// Widgets may be dropped on or against each other; off, one let go
        /// on another moves to the nearest free place.
        overlap: bool = false,
        /// The depth editor's tools show only their icons.
        tools_compact: bool = false,
        /// Where they are (top-left corner, as a fraction of the screen);
        /// below 0, at the left.
        tools_x: f32 = -1.0,
        tools_y: f32 = -1.0,
        /// The arrangement `widgets` belongs to.
        layout_key: String = String::new(),
        widgets: Vec<Widget> = vec![
            widget("clock", 0.05, 0.08, 330.0, 170.0),
            widget("music", 0.05, 0.3, 360.0, 150.0),
        ],
    }
);

/// Where the musical wallpaper's colours come from, and the user's own two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MusicLook<'a> {
    pub color: &'a str,
    pub left: &'a str,
    pub right: &'a str,
}

impl Desktop {
    /// Whether screen `number` is to show the musical wallpaper; `own`: its
    /// own wallpaper shows.
    #[must_use]
    pub fn music_on(&self, number: u32, own: bool) -> bool {
        let look = self.screens.get(&number.to_string());
        match look.filter(|_| number > 0).map(|look| look.music.as_str()) {
            Some("on") => true,
            Some("off") => false,
            _ => self.music_wallpaper && !own,
        }
    }

    /// The colours of screen `number`'s musical wallpaper.
    #[must_use]
    pub fn music_look(&self, number: u32) -> MusicLook<'_> {
        match self.screens.get(&number.to_string()) {
            Some(look) if number > 0 && !look.music_color.is_empty() => MusicLook {
                color: &look.music_color,
                left: &look.music_left,
                right: &look.music_right,
            },
            _ => MusicLook {
                color: &self.music_color,
                left: &self.music_left,
                right: &self.music_right,
            },
        }
    }

    /// Sets the colours of screen `number`'s musical wallpaper.
    pub fn set_music_look(&mut self, number: u32, color: &str, left: &str, right: &str) {
        if number == 0 {
            self.music_color = color.into();
            self.music_left = left.into();
            self.music_right = right.into();
        } else {
            let look = self.screens.entry(number.to_string()).or_default();
            look.music_color = color.into();
            look.music_left = left.into();
            look.music_right = right.into();
        }
    }

    /// Gives screen `number` as its own all it takes from the main one now
    /// (`shared`: the wallpaper there is), so that either can change without
    /// the other. Nothing it shows changes.
    pub fn keep_screen(&mut self, number: u32, shared: &str) {
        if number == 0 {
            return;
        }
        let musical = self.music_on(number, !self.own_wallpaper(number).is_empty());
        let colours = self.music_look(number);
        let (color, left, right) = (
            colours.color.to_string(),
            colours.left.to_string(),
            colours.right.to_string(),
        );
        if musical {
            self.set_music_look(number, &color, &left, &right);
        }
        let look = self.screens.entry(number.to_string()).or_default();
        look.music = if musical { "on" } else { "off" }.into();
        if look.wallpaper.is_empty() {
            look.wallpaper = shared.into();
        }
    }

    /// The wallpaper screen `number` has of its own; empty for none. The
    /// main one never does: it shows the wallpaper itself, which gives the
    /// colours.
    #[must_use]
    pub fn own_wallpaper(&self, number: u32) -> &str {
        if number == 0 {
            return "";
        }
        self.screens
            .get(&number.to_string())
            .map_or("", |look| look.wallpaper.as_str())
    }

    /// The desktop icon image size selected by the user, in logical pixels.
    #[must_use]
    pub fn icon_size_px(&self) -> u32 {
        match self.icon_size.as_str() {
            "small" => 32,
            "large" => 64,
            "custom" => self.custom_icon_size,
            _ => 46,
        }
    }
}
