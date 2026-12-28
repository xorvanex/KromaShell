//! The vertical bar on the left edge.
//!
//! Its look is KromaShell's own: two gradient orbs (the logo and power) close
//! the bar at each end; workspaces are numbered orbs, the current one glowing
//! in the wallpaper's colours, each with tiles for the apps on it; a record
//! disc for what is playing, with its progress ring; large gradient clock
//! digits; and a battery drawn as a capsule of liquid. Everything takes its
//! colours from the Material You scheme.

//! With `bar.style` it goes without the frame instead: [`draw_pieces`] lays
//! the same items out in panes of their own over the bare desktop.

pub mod tray;
pub mod window_list;

mod clock;
mod quota;
mod status;
mod workspaces;

use self::clock::{clock, clock_height, clock_length, two_line_clock, two_line_clock_length};
use self::quota::{claude_quota, quota_label, quota_length, quota_style};
pub use self::status::{avatar, network_icon, power_button, volume_icon};
use self::status::{keyboard_width, status_height, status_icons};
use self::workspaces::count_label;
pub use self::workspaces::windows_badge;
use self::workspaces::{
    Corner, active_label, active_window, corner_badge, workspaces, workspaces_height,
};

use std::time::Instant;

use kromashell_config::{Config, Side};
use kromashell_core::{
    anim::{Anim, logo_key},
    geom::Rect,
};
use kromashell_theme::Color;

use crate::{
    actions::Action,
    icons,
    layout::{self, Item, Justify},
    render::paint::TextStyle,
    state::{DesktopApp, image_key},
    ui::Ui,
};

/// Per-screen bar state that outlives a frame.
pub struct BarState {
    /// Where the active app's selector sits, relative to the workspace
    /// island; it slides between tiles.
    pub(super) selector: Anim,
    pub(super) selector_shown: bool,
    /// The current workspace's app tiles last frame, for the windows panel.
    pub app_tiles: Vec<(Rect, DesktopApp)>,
    /// The tray button last frame, for the background apps bubble.
    pub tray: Option<Rect>,
    /// The network icon last frame, for the Wi-Fi panel.
    pub network: Option<Rect>,
    /// The Bluetooth icon last frame, for the Bluetooth panel.
    pub bluetooth: Option<Rect>,
    /// The keyboard language last frame, for its bubble.
    pub keyboard: Option<Rect>,
    /// The battery icon last frame, for the battery panel.
    pub battery: Option<Rect>,
    /// The bell last frame, for the notification centre.
    pub inbox: Option<Rect>,
    /// The power button (the user's picture) last frame, for the session
    /// bubble.
    pub power: Option<Rect>,
    /// The logo last frame, which an animated GIF redraws as it moves.
    pub logo: Option<Rect>,
    /// The app folders' tiles last frame (with each folder's place), and
    /// the + that makes one.
    pub folder_tiles: Vec<(Rect, usize)>,
    pub add_folder: Option<Rect>,
    /// The folder whose bubble is open (or closing), or [`MORE`].
    pub folder_open: Option<usize>,
    /// The apps there was no room for, each with its desktop: the [`MORE`]
    /// bubble shows them.
    pub hidden: Vec<(usize, DesktopApp)>,
}

/// The place, among the app folders', of the button that shows the apps the
/// bar has no room for.
pub const MORE: usize = usize::MAX;

/// Each desktop's apps as this bar shows them.
pub(super) type Apps = [Vec<DesktopApp>];

impl Default for BarState {
    fn default() -> Self {
        Self {
            selector: Anim::new(0.0),
            selector_shown: false,
            app_tiles: Vec::new(),
            tray: None,
            network: None,
            bluetooth: None,
            keyboard: None,
            battery: None,
            inbox: None,
            power: None,
            logo: None,
            folder_tiles: Vec::new(),
            add_folder: None,
            folder_open: None,
            hidden: Vec::new(),
        }
    }
}

impl BarState {
    pub fn animating(&self, now: Instant) -> bool {
        self.selector.animating(now)
    }

    /// Forgets where its items were last drawn: for a screen whose bar is
    /// hidden, so none of its hover spots or drop targets linger.
    pub fn clear(&mut self) {
        self.app_tiles.clear();
        self.tray = None;
        self.network = None;
        self.bluetooth = None;
        self.keyboard = None;
        self.battery = None;
        self.inbox = None;
        self.power = None;
        self.folder_tiles.clear();
        self.add_folder = None;
        self.folder_open = None;
        self.hidden.clear();
    }
}

/// The bar's full width for these tokens and border.
pub fn width(ui_inner: f32, border: f32, padding_small: f32) -> f32 {
    ui_inner + padding_small.max(border) * 2.0
}

/// The bar's full width on a screen Windows scales by `screen_scale`, at
/// the user's size for it.
pub fn width_for(config: &Config, screen_scale: f32) -> f32 {
    let t = crate::tokens::Tokens::for_bar(config, screen_scale);
    width(t.bar_inner, config.frame_depth(), t.padding.small)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Entry {
    Logo,
    Workspaces,
    Spacer,
    ActiveWindow,
    Tray,
    Weather,
    ClaudeQuota,
    Clock,
    StatusIcons,
    Inbox,
    Power,
    Music,
}

fn entry(id: &str) -> Option<Entry> {
    Some(match id {
        "logo" => Entry::Logo,
        "workspaces" => Entry::Workspaces,
        "spacer" => Entry::Spacer,
        "activeWindow" => Entry::ActiveWindow,
        "tray" => Entry::Tray,
        "weather" => Entry::Weather,
        "claudeQuota" => Entry::ClaudeQuota,
        "clock" => Entry::Clock,
        "statusIcons" => Entry::StatusIcons,
        "notifications" => Entry::Inbox,
        "power" => Entry::Power,
        "music" => Entry::Music,
        _ => return None,
    })
}

/// What the bar leaves out when the screen is too short for everything.
/// The open apps go last: first the weekday and the tray button, then fewer
/// app tiles. Weather stays visible because it is a configured bar item.
#[derive(Clone, Copy, Debug)]
pub(super) struct Fit {
    pub(super) max_tiles: usize,
    pub(super) no_tray: bool,
    pub(super) no_weekday: bool,
}

impl Fit {
    /// From roomiest to tightest.
    fn levels(max_tiles: usize) -> Vec<Self> {
        let full = Self {
            max_tiles,
            no_tray: false,
            no_weekday: false,
        };
        let mut levels = vec![
            full,
            Self {
                no_weekday: true,
                ..full
            },
            Self {
                no_weekday: true,
                no_tray: true,
                ..full
            },
        ];
        let tightest = levels[levels.len() - 1];
        for tiles in (0..max_tiles).rev() {
            levels.push(Self {
                max_tiles: tiles,
                ..tightest
            });
        }
        levels
    }
}

/// The bar's two accents, for its gradients: the main colour and the
/// tertiary, each as it is whenever it stands out on the bar. A tertiary that
/// does not (a dark grey on a black bar) gives way to a lighter main colour,
/// so a gradient never fades into the bar.
pub(super) fn accents(ui: &Ui) -> (Color, Color) {
    let ground = ui.pal.surface;
    let a = ui.pal.primary.legible_large_on(ground);
    let b = if ui.pal.tertiary.stands_out_on(ground) {
        ui.pal.tertiary
    } else {
        a.towards_ink_of(ground, 0.4)
    };
    (a, b)
}

/// The bar's long axis: vertical on the left and right edges, horizontal on
/// the top and bottom ones.
pub(super) use layout::Axis as Along;

/// How long each item is, but for what depends on the [`Fit`].
struct Sizes<'a> {
    weather: f32,
    quota: Vec<(&'a str, String, f32)>,
    quota_widths: Vec<f32>,
    clock: f32,
    keyboard: f32,
    music: f32,
    apps: Vec<Vec<DesktopApp>>,
}

impl<'a> Sizes<'a> {
    fn of(ui: &mut Ui<'a, '_>, entries: &[Entry], along: Along, monitor: isize) -> Self {
        let t = *ui.t;
        let vertical = matches!(along, Along::Vertical);
        let has = |entry| entries.contains(&entry);
        let weather = if has(Entry::Weather) {
            crate::modules::weather::chip_length(ui, vertical)
        } else {
            0.0
        };
        let system = ui.state;
        let quota = match &system.claude_quota {
            Some(quota) if has(Entry::ClaudeQuota) => quota.bar_rows(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |since| since.as_secs() as i64),
            ),
            _ => Vec::new(),
        };
        let quota_widths = quota
            .iter()
            .map(|(name, percent, _)| {
                if vertical {
                    0.0
                } else {
                    ui.p.measure(&quota_label(name, percent), quota_style(&t)).0
                }
            })
            .collect();
        let clock = if vertical || !has(Entry::Clock) {
            0.0
        } else if ui.config.bar.frameless() {
            two_line_clock_length(ui)
        } else {
            clock_length(ui)
        };
        Self {
            weather,
            quota,
            quota_widths,
            clock,
            keyboard: if vertical { 0.0 } else { keyboard_width(ui) },
            music: if has(Entry::Music) {
                music_length(ui, vertical)
            } else {
                0.0
            },
            apps: ui.state.bar_apps(ui.config, monitor),
        }
    }

    /// The length of `entry`; `None` for those that take what is left.
    fn length(&self, ui: &Ui, entry: Entry, fit: Fit, along: Along) -> Option<f32> {
        let inner = ui.t.bar_inner;
        let vertical = matches!(along, Along::Vertical);
        Some(match entry {
            Entry::Spacer | Entry::ActiveWindow => return None,
            Entry::Music => self.music,
            Entry::Logo | Entry::Power => inner,
            Entry::Workspaces => workspaces_height(ui, &self.apps, fit),
            Entry::Tray if fit.no_tray => 0.0,
            Entry::Tray => inner * 0.6,
            Entry::Inbox => inner * 0.72,
            Entry::Weather => self.weather,
            Entry::ClaudeQuota => quota_length(ui.t, vertical, &self.quota_widths),
            Entry::Clock if vertical => clock_height(ui, fit),
            Entry::Clock => self.clock,
            Entry::StatusIcons => status_height(ui, along, self.keyboard),
        })
    }
}

struct BarItemCtx<'a, 'b> {
    sizes: &'a Sizes<'b>,
    fit: Fit,
    along: Along,
    monitor: isize,
}

/// Draws one item in its place.
fn item(ui: &mut Ui, entry: Entry, rect: Rect, state: &mut BarState, ctx: &BarItemCtx<'_, '_>) {
    match entry {
        Entry::Logo => {
            state.logo = Some(rect);
            logo(ui, rect);
        }
        Entry::Workspaces => {
            workspaces(
                ui,
                rect,
                state,
                &ctx.sizes.apps,
                ctx.fit,
                ctx.along,
                ctx.monitor,
            );
        }
        Entry::Spacer => {}
        Entry::ActiveWindow => active_window(ui, rect, ctx.along),
        Entry::Tray => {
            state.tray = Some(rect);
            tray(ui, rect);
        }
        Entry::Weather => {
            crate::modules::weather::chip(ui, rect, matches!(ctx.along, Along::Vertical));
        }
        Entry::ClaudeQuota => {
            claude_quota(
                ui,
                rect,
                &ctx.sizes.quota,
                &ctx.sizes.quota_widths,
                ctx.along,
            );
        }
        Entry::Clock if ctx.along == Along::Horizontal && ui.config.bar.frameless() => {
            two_line_clock(ui, rect);
        }
        Entry::Clock => clock(ui, rect, ctx.fit, ctx.along),
        Entry::StatusIcons => status_icons(ui, rect, state, ctx.along, ctx.sizes.keyboard),
        Entry::Inbox => {
            state.inbox = Some(rect);
            bell(ui, rect);
        }
        Entry::Power => {
            state.power = Some(rect);
            power_button(ui, rect);
        }
        Entry::Music => music(ui, rect, ctx.along),
    }
}

/// The two halves of the bar: scrolling over the first one changes the
/// volume, over the second the brightness.
fn halves(bar: Rect, along: Along) -> (Rect, Rect) {
    match along {
        Along::Vertical => (
            Rect::new(bar.x, bar.y, bar.w, bar.h / 2.0),
            Rect::new(bar.x, bar.y + bar.h / 2.0, bar.w, bar.h / 2.0),
        ),
        Along::Horizontal => (
            Rect::new(bar.x, bar.y, bar.w / 2.0, bar.h),
            Rect::new(bar.x + bar.w / 2.0, bar.y, bar.w / 2.0, bar.h),
        ),
    }
}

pub fn draw(ui: &mut Ui, bar: Rect, state: &mut BarState, monitor: isize) {
    state.app_tiles.clear();
    state.folder_tiles.clear();
    state.hidden.clear();
    state.add_folder = None;
    state.tray = None;
    state.network = None;
    state.bluetooth = None;
    state.keyboard = None;
    state.battery = None;
    state.inbox = None;
    state.power = None;
    state.logo = None;
    if let Some(style) = Pieces::of(ui.config) {
        draw_pieces(ui, bar, state, monitor, style);
        return;
    }
    let t = *ui.t;
    let inner = t.bar_inner;
    let along = Along::of(bar);
    let (cross_start, cross_len) = along.cross(bar);
    let cross = cross_start + (cross_len - inner) / 2.0;
    let entries: Vec<Entry> = ui
        .config
        .bar
        .entries
        .iter()
        .filter(|e| e.enabled)
        .filter_map(|e| entry(&e.id))
        .collect();

    // Heights of fixed entries. The active window takes what its name
    // needs (up to what is left); spacers share the rest. Entries with
    // nothing to show take no room at all.
    let active_natural = {
        let style = TextStyle::new(t.font.normal).weight(600.0);
        let (w, _) = ui.p.measure(&active_label(ui), style);
        // A little slack: text laid out at exactly its width gets ellipsised.
        w + 6.0
    };
    let has_active = entries.iter().any(|e| matches!(e, Entry::ActiveWindow));
    let spacing = t.spacing.medium;
    let centered = ui.config.bar.centered;
    let v_padding = t.padding.large;
    let sizes = Sizes::of(ui, &entries, along, monitor);
    let heights_for = |fit: Fit| -> Vec<Option<f32>> {
        entries
            .iter()
            .map(|e| match e {
                // Gathered in the middle: no room between the items.
                Entry::Spacer if centered => Some(0.0),
                e => sizes.length(ui, *e, fit, along),
            })
            .collect()
    };
    // The app's name at an end of the bar with a spacer beside it (the
    // icons and the name swapped): the name takes that spacer's room and
    // sits in the middle of the gap, not against the edge.
    let last = entries.len().saturating_sub(1);
    let absorbed = if centered || entries.len() < 2 {
        None
    } else if matches!(entries[0], Entry::ActiveWindow) && matches!(entries[1], Entry::Spacer) {
        Some(1)
    } else if matches!(entries[last], Entry::ActiveWindow)
        && matches!(entries[last - 1], Entry::Spacer)
    {
        Some(last - 1)
    } else {
        None
    };
    // Each entry as a flex item: a fixed length, or a share of the rest.
    let items_for = |heights: &[Option<f32>], active_h: f32| -> Vec<Item> {
        entries
            .iter()
            .zip(heights)
            .enumerate()
            .map(|(n, (entry, height))| match (entry, height) {
                _ if absorbed == Some(n) => Item::fixed(0.0),
                (_, Some(h)) => Item::fixed(*h),
                (Entry::ActiveWindow, None) if absorbed.is_some() => Item::grow(1.0),
                (Entry::ActiveWindow, None) => Item::fixed(active_h),
                _ => Item::grow(1.0),
            })
            .collect()
    };
    let fixed_for = |heights: &[Option<f32>]| layout::needed(&items_for(heights, 0.0), spacing);
    // The app's name counts when choosing what to leave out (up to a
    // reasonable length), so it is not the first thing squeezed.
    let wanted_name = if has_active {
        active_natural.min(t.bar_inner * 4.0) + spacing
    } else {
        0.0
    };
    // The roomiest layout that fits.
    let available = along.span(bar).1 - v_padding * 2.0;
    let levels = Fit::levels(ui.config.bar.workspaces.max_window_icons as usize);
    let (fit, heights) = levels
        .iter()
        .map(|&fit| (fit, heights_for(fit)))
        .find(|(_, heights)| fixed_for(heights) + wanted_name <= available)
        .unwrap_or_else(|| {
            let fit = levels[levels.len() - 1];
            (fit, heights_for(fit))
        });
    let fixed = fixed_for(&heights);
    let left = (available - fixed).max(0.0);
    let active_h = if has_active {
        active_natural.min(left)
    } else {
        0.0
    };
    let items = items_for(&heights, active_h);
    let slots = layout::flex(
        &items,
        along.span(bar).0 + v_padding,
        available,
        spacing,
        if centered {
            Justify::Center
        } else {
            Justify::Start
        },
    );

    // Scrolling: workspaces over the workspace island, volume over the
    // first half, brightness over the second.
    let (first_half, second_half) = halves(bar, along);
    if ui.config.bar.scroll_actions.volume {
        ui.scroll(first_half, Action::VolumeStep(0));
    }
    if ui.config.bar.scroll_actions.brightness {
        ui.scroll(second_half, Action::BrightnessStep(monitor, 0));
    }

    // The items sit in the frame itself, whole or gathered in the middle:
    // the bar is one with it, with no pane, edge or island of its own.
    let item_ctx = BarItemCtx {
        sizes: &sizes,
        fit,
        along,
        monitor,
    };
    for (entry, slot) in entries.iter().zip(&slots) {
        let Some(slot) = *slot else { continue };
        let rect = along.rect(slot, (cross, inner));
        item(ui, *entry, rect, state, &item_ctx);
    }
}

/// The looks without a frame (`bar.style`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Pieces {
    /// Every app, and every item at the start, on a square of its own; the
    /// rest together at the end.
    Islands,
    /// See-through panes with a thin line of light around.
    Glass,
    /// One pane along the whole edge, away from it.
    Float,
    /// The apps on a dock that stands on the edge; the rest beside it.
    Dock,
}

/// What an item goes with in the looks without a frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Zone {
    /// The logo and the apps: at the bar's start, or in its middle when the
    /// user has it centred.
    Apps,
    /// What tells something (the weather, the music): at the start with the
    /// apps centred, else after them.
    Info,
    /// The rest, at the bar's end.
    End,
}

impl Pieces {
    pub(super) fn of(config: &Config) -> Option<Self> {
        Some(match config.bar.style.as_str() {
            "islands" => Self::Islands,
            "glass" => Self::Glass,
            "float" => Self::Float,
            "dock" => Self::Dock,
            _ => return None,
        })
    }

    /// The items keep the user's order inside their zone. The name of the
    /// app in front and the spacers have no place in these.
    fn zone(self, entry: Entry) -> Option<Zone> {
        Some(match (entry, self) {
            (Entry::Spacer | Entry::ActiveWindow, _) => return None,
            (Entry::Logo | Entry::Workspaces, _) => Zone::Apps,
            (Entry::Weather | Entry::Music | Entry::ClaudeQuota, Self::Float) => Zone::End,
            (Entry::Weather | Entry::Music | Entry::ClaudeQuota, _) => Zone::Info,
            _ => Zone::End,
        })
    }

    /// Whether the items of `zone` are each on a pane of their own.
    fn apart(self, zone: Zone) -> bool {
        match zone {
            Zone::Info => self != Self::Float,
            Zone::Apps => self == Self::Islands,
            Zone::End => false,
        }
    }
}

/// How the apps are set out: the side of each one's cell, the gap between
/// them and the room at both ends.
#[derive(Clone, Copy)]
pub(super) struct Cells {
    pub(super) side: f32,
    pub(super) gap: f32,
    pub(super) pad: f32,
}

pub(super) fn cells(ui: &Ui) -> Cells {
    let t = ui.t;
    match Pieces::of(ui.config) {
        None => Cells {
            side: t.bar_tile,
            gap: 2.0,
            pad: t.padding.small,
        },
        Some(Pieces::Islands) => Cells {
            side: t.bar_inner,
            gap: t.spacing.small * 0.75,
            pad: 0.0,
        },
        Some(_) => Cells {
            side: t.bar_tile,
            gap: t.spacing.small * 0.75,
            pad: t.padding.extra_small,
        },
    }
}

/// Where the three zones, `lengths` long, start in `length` from `start`:
/// the second one right after the first or, `centred`, in the very middle,
/// moved only as far as the others need.
fn zone_starts(start: f32, length: f32, lengths: [f32; 3], gap: f32, centred: bool) -> [f32; 3] {
    let [first, middle, last] = lengths;
    let last_at = start + length - last;
    let after = |len: f32| if len > 0.0 { len + gap } else { 0.0 };
    let low = start + after(first);
    if !centred {
        return [start, low, last_at];
    }
    let high = start + length - after(last) - middle;
    let middle_at = (start + (length - middle) / 2.0).min(high).max(low);
    [start, middle_at, last_at]
}

/// One of the panes the items stand on.
pub(super) fn pane(ui: &mut Ui, r: Rect, radius: f32, style: Pieces) {
    let pal = *ui.pal;
    let radius = radius.min(r.w.min(r.h) / 2.0);
    if style == Pieces::Glass {
        if !ui.p.lens(r, radius) {
            // Dark words need more behind them than light ones.
            let s = pal.surface;
            let dark = 0.2126 * s.r + 0.7152 * s.g + 0.0722 * s.b < 0.5;
            ui.p.rect(r, radius, s.with_alpha(if dark { 0.42 } else { 0.62 }));
        }
        ui.p.outline(r.inset(0.5), radius, 1.0, pal.on_surface.with_alpha(0.26));
    } else {
        ui.p.rect(r, radius, pal.surface.with_alpha(0.92));
        ui.p.outline(r.inset(0.5), radius, 1.0, pal.outline_variant.fade(0.5));
    }
}

/// The line or dot, `long` along the bar around `middle`, that tells an app
/// is open. In the frame it is where it has always been; on a bar without
/// one, on the side of the screen's edge.
pub(super) fn mark(config: &Config, rect: Rect, along: Along, middle: f32, long: f32) -> Rect {
    const THICK: f32 = 3.0;
    let (from, depth) = along.cross(rect);
    let far = config.bar.frameless() && matches!(config.bar.side, Side::Right | Side::Bottom);
    let cross = if far {
        from + depth - 1.5 - THICK
    } else {
        from + 1.5
    };
    along.rect((middle - long / 2.0, long), (cross, THICK))
}

/// The bar without a frame: its items on panes over the bare desktop, on any
/// edge of the screen. Only the panes take the mouse; between them it is the
/// desktop's.
fn draw_pieces(ui: &mut Ui, bar: Rect, state: &mut BarState, monitor: isize, style: Pieces) {
    let t = *ui.t;
    let inner = t.bar_inner;
    let along = Along::of(bar);
    let (cross_start, cross_len) = along.cross(bar);
    let margin = (cross_len - inner) / 2.0;
    let cross = cross_start + margin;
    // The panes are the items' background: no other inside them.
    ui.layer = ui.layer.with_alpha(0.0);
    let entries: Vec<Entry> = ui
        .config
        .bar
        .entries
        .iter()
        .filter(|e| e.enabled)
        .filter_map(|e| entry(&e.id))
        .collect();
    let sizes = Sizes::of(ui, &entries, along, monitor);
    let gap = t.spacing.small;
    let cells = cells(ui);
    let pad = t.padding.extra_small;
    let centred = ui.config.bar.centered;
    let zones = if centred {
        [Zone::Info, Zone::Apps, Zone::End]
    } else {
        [Zone::Apps, Zone::Info, Zone::End]
    };
    let spacing = |zone| {
        if style == Pieces::Islands && zone == Zone::Apps {
            cells.gap
        } else {
            gap
        }
    };
    // Each zone's items with their lengths, and the length of it all.
    let measured = |fit: Fit| {
        zones.map(|zone| {
            let items: Vec<(Entry, f32)> = entries
                .iter()
                .filter(|e| style.zone(**e) == Some(zone))
                .filter_map(|e| Some((*e, sizes.length(ui, *e, fit, along)?)))
                .filter(|(_, len)| *len > 0.0)
                .collect();
            let ends = if style.apart(zone) || items.is_empty() {
                0.0
            } else {
                pad * 2.0
            };
            let between = spacing(zone) * items.len().saturating_sub(1) as f32;
            let length = items.iter().map(|(_, len)| len).sum::<f32>() + between + ends;
            (items, length)
        })
    };
    let (start, length) = along.span(bar);
    let (start, available) = (start + margin, length - margin * 2.0);
    let needs = |zones: &[(Vec<(Entry, f32)>, f32); 3]| {
        let shown = zones.iter().filter(|(_, len)| *len > 0.0).count();
        zones.iter().map(|(_, len)| len).sum::<f32>() + gap * shown.saturating_sub(1) as f32
    };
    let levels = Fit::levels(ui.config.bar.workspaces.max_window_icons as usize);
    let (fit, groups) = levels
        .iter()
        .map(|&fit| (fit, measured(fit)))
        .find(|(_, zones)| needs(zones) <= available)
        .unwrap_or_else(|| {
            let fit = levels[levels.len() - 1];
            (fit, measured(fit))
        });
    let lengths = [groups[0].1, groups[1].1, groups[2].1];
    let starts = zone_starts(start, available, lengths, gap, centred);

    let (first_half, second_half) = halves(bar, along);
    let on_pane = |ui: &mut Ui, r: Rect, radius: f32| {
        pane(ui, r, radius, style);
        let scroll = &ui.config.bar.scroll_actions;
        let (volume, brightness) = (scroll.volume, scroll.brightness);
        if let Some(r) = shared(r, first_half).filter(|_| volume) {
            ui.scroll(r, Action::VolumeStep(0));
        }
        if let Some(r) = shared(r, second_half).filter(|_| brightness) {
            ui.scroll(r, Action::BrightnessStep(monitor, 0));
        }
    };
    let radius = t.rounding.large;
    if style == Pieces::Float {
        on_pane(ui, along.rect((start, available), (cross, inner)), radius);
    }
    let item_ctx = BarItemCtx {
        sizes: &sizes,
        fit,
        along,
        monitor,
    };
    for ((zone, (items, length)), at) in zones.into_iter().zip(groups).zip(starts) {
        if items.is_empty() {
            continue;
        }
        let mut cross = cross;
        let mut pos = at;
        if !style.apart(zone) {
            pos += pad;
            if style == Pieces::Dock && zone == Zone::Apps {
                // It goes on past the screen's edge, so only the corners on
                // the inside are round; its items stand nearer to the edge.
                let beyond = margin + t.rounding.extra_large;
                let near = matches!(ui.config.bar.side, Side::Left | Side::Top);
                let from = if near { cross - beyond } else { cross };
                cross += margin / 2.0 * if near { -1.0 } else { 1.0 };
                let dock = along.rect((at, length), (from, inner + beyond));
                on_pane(ui, dock, t.rounding.large_increased);
            } else if style != Pieces::Float {
                on_pane(ui, along.rect((at, length), (cross, inner)), radius);
            }
        }
        for (entry, len) in items {
            let rect = along.rect((pos, len), (cross, inner));
            pos += len + spacing(zone);
            // The apps on islands have each a square of its own.
            if style.apart(zone) && entry != Entry::Workspaces {
                let radius = if entry == Entry::Logo {
                    t.rounding.medium
                } else {
                    radius
                };
                on_pane(ui, rect, radius);
            }
            item(ui, entry, rect, state, &item_ctx);
        }
    }
}

/// What two rectangles have in common, if anything.
fn shared(a: Rect, b: Rect) -> Option<Rect> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let (w, h) = (a.right().min(b.right()) - x, a.bottom().min(b.bottom()) - y);
    (w > 0.0 && h > 0.0).then(|| Rect::new(x, y, w, h))
}

/// The corners of the apps' group: squarer than a pill, so the tiles inside
/// read as tiles.
pub(super) fn group_radius(t: &crate::tokens::Tokens, rect: Rect) -> f32 {
    t.rounding.medium.min(rect.w / 2.0)
}

/// How long the music item is: its cover, words and button along a top or
/// bottom bar; nothing on a side bar or while nothing plays.
fn music_length(ui: &Ui, vertical: bool) -> f32 {
    // Only on a top or bottom bar: a side bar has no room for it.
    if vertical || ui.state.media.is_none() {
        return 0.0;
    }
    // Room for previous, play/pause and next too.
    ui.t.bar_inner * 7.6
}

/// Three little bars dancing to what plays: the sound when it is analysed,
/// otherwise a gentle dance; still while paused.
pub fn equalizer(ui: &mut Ui, eq: Rect, main: Color, playing: bool) {
    const BARS: usize = 3;
    let sound = ui.state.spectrum;
    let clock = ui
        .now
        .duration_since(*EQ_START.get_or_init(Instant::now))
        .as_secs_f32();
    for k in 0..BARS {
        let v = if !playing {
            0.2
        } else if sound.level > 0.01 {
            sound.bands[[6, 28, 60][k]].clamp(0.15, 1.0)
        } else {
            0.35 + 0.3 * (clock * (5.0 + k as f32 * 1.7) + k as f32).sin().abs()
        };
        let bw = eq.w / (BARS as f32 * 1.6);
        let h = eq.h * v;
        let x = eq.x + k as f32 * bw * 1.6;
        ui.p.rect(Rect::new(x, eq.bottom() - h, bw, h), bw / 2.0, main);
    }
}

/// The song playing: its cover (with a little equalizer while it plays),
/// title and artist, play/pause, and its progress as a thin line. A click
/// on it brings the player forward.
fn music(ui: &mut Ui, rect: Rect, along: Along) {
    let Some(track) = ui.state.media.clone() else {
        return;
    };
    let t = *ui.t;
    let pal = *ui.pal;
    let now = ui.now;
    let main = ui.state.cover_color.unwrap_or(pal.primary);
    let progress = track
        .timeline
        .map(|line| line.position_at(now).as_secs_f32() / line.duration.as_secs_f32().max(1.0));
    let side = rect.w.min(rect.h);
    let cover = Rect::new(rect.x, rect.y + (rect.h - side) / 2.0, side, side);
    let radius = side * 0.28;
    let hovered = ui.hovered(rect);
    let art_key = image_key(&format!(
        "barcover:{}:{}",
        track.title,
        track.artwork.as_ref().map_or(0, |a| a.width)
    ));
    let draw_cover = |ui: &mut Ui, r: Rect| match track.artwork.clone() {
        Some(art) => ui.p.image(art_key, &art, r, radius),
        None => {
            ui.p.rect(r, radius, main.with_alpha(0.85));
            ui.p.icon(
                icons::MUSIC_NOTE,
                r.center().0,
                r.center().1,
                r.w * 0.5,
                1.0,
                pal.on_primary,
            );
        }
    };
    if matches!(along, Along::Vertical) {
        return;
    }
    // A soft glass pill under it all; it lights up under the pointer.
    // On a bar without a frame its pane is there already.
    let (lit, round) = match (ui.config.bar.frameless(), hovered) {
        (false, true) => (0.12, rect.h / 2.0),
        (false, false) => (0.06, rect.h / 2.0),
        (true, true) => (0.08, t.rounding.large.min(rect.h / 2.0)),
        (true, false) => (0.0, 0.0),
    };
    ui.p.rect(rect, round, pal.on_surface.with_alpha(lit));
    let art = cover.inset(side * 0.12);
    draw_cover(ui, art);
    // The equalizer beside the cover: the sound when it is analysed,
    // otherwise a gentle dance; still while paused.
    let eq_w = side * 0.32;
    let eq = Rect::new(
        art.right() + side * 0.18,
        rect.y + side * 0.3,
        eq_w,
        side * 0.4,
    );
    equalizer(ui, eq, main, track.playing);
    // The words, then previous, play/pause and next.
    let small = side * 0.78;
    let next = Rect::new(
        rect.right() - small - side * 0.12,
        rect.y + (side - small) / 2.0,
        small,
        small,
    );
    let button = Rect::new(next.x - side, rect.y, side, side);
    let previous = Rect::new(button.x - small, next.y, small, small);
    let text_x = eq.right() + side * 0.22;
    let text_w = (previous.x - text_x - 4.0).max(0.0);
    let two_lines = rect.h >= 30.0;
    if two_lines {
        let line = rect.h * 0.36;
        ui.p.text(
            &track.title,
            Rect::new(text_x, rect.y + rect.h * 0.13, text_w, line),
            TextStyle::new(t.font.small).weight(650.0),
            pal.on_surface,
        );
        ui.p.text(
            &track.artist,
            Rect::new(text_x, rect.y + rect.h * 0.13 + line, text_w, line),
            TextStyle::new(t.font.small * 0.92),
            pal.on_surface_variant,
        );
    } else {
        ui.p.text(
            &format!("{} · {}", track.title, track.artist),
            Rect::new(text_x, rect.y, text_w, rect.h),
            TextStyle::new(t.font.small).weight(600.0),
            pal.on_surface,
        );
    }
    ui.click(
        Rect::new(rect.x, rect.y, previous.x - rect.x, rect.h),
        Action::OpenPlayer,
    );
    // The wheel moves between the apps playing (music, a video in a browser).
    ui.scroll(rect, Action::Media(crate::media::Control::Source(0)));
    // Skipping back and forward, dimmed when the player can't.
    for (r, glyph, can, control) in [
        (
            previous,
            icons::SKIP_PREVIOUS,
            track.previous,
            crate::media::Control::Previous,
        ),
        (
            next,
            icons::SKIP_NEXT,
            track.next,
            crate::media::Control::Next,
        ),
    ] {
        if can && ui.hovered(r) {
            ui.p.circle(
                r.center().0,
                r.center().1,
                r.w * 0.42,
                pal.on_surface.with_alpha(0.1),
            );
        }
        ui.p.icon(
            glyph,
            r.center().0,
            r.center().1,
            r.w * 0.55,
            1.0,
            pal.on_surface.with_alpha(if can { 0.9 } else { 0.3 }),
        );
        if can {
            ui.click(r, Action::Media(control));
        }
    }
    let button_hovered = ui.hovered(button);
    if button_hovered {
        ui.p.circle(
            button.center().0,
            button.center().1,
            side * 0.38,
            pal.on_surface.with_alpha(0.1),
        );
    }
    ui.p.icon(
        if track.playing {
            icons::PAUSE
        } else {
            icons::PLAY_ARROW
        },
        button.center().0,
        button.center().1,
        side * 0.55,
        1.0,
        pal.on_surface,
    );
    if track.toggle {
        ui.click(button, Action::Media(crate::media::Control::PlayPause));
    }
    // The progress, a thin line along the bottom of the pill.
    if let Some(progress) = progress {
        let inset = rect.h / 2.0;
        let y = rect.bottom() - 2.5;
        let w = rect.w - inset * 2.0;
        ui.p.rect(
            Rect::new(rect.x + inset, y, w, 1.5),
            0.75,
            pal.on_surface.with_alpha(0.12),
        );
        ui.p.rect(
            Rect::new(rect.x + inset, y, w * progress.clamp(0.0, 1.0), 1.5),
            0.75,
            main,
        );
    }
}

static EQ_START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// The logo, on its own (no background): the image set in `bar.logo`, or
/// KromaShell's, with the corners set in `bar.logo_rounding`. It grows a little under the pointer. Click: the launcher.
fn logo(ui: &mut Ui, rect: Rect) {
    let hovered = ui.hovered(rect);
    ui.click(rect, Action::ToggleLauncher);
    let side = rect.w.min(rect.h) * if hovered { 0.92 } else { 0.82 };
    let image = rect.centered(side, side);
    if let Some((n, logo)) = ui.state.logo.clone() {
        let rounding = if logo.own {
            0.0
        } else {
            ui.config.bar.logo_rounding as f32 / 100.0
        };
        let (i, _) = logo.frame(ui.now);
        if let Some(frame) = logo.frames.get(i) {
            let key = image_key(&logo_key(n, i));
            ui.p.image(key, frame, image, side / 2.0 * rounding);
        }
    } else {
        let (cx, cy) = rect.center();
        let colour = ui.pal.primary;
        ui.p.icon(icons::DEPLOYED_CODE, cx, cy, side * 0.8, 1.0, colour);
    }
}

/// The workspaces holding windows, in order. A new one appears as soon as
/// something opens on it.
fn tray(ui: &mut Ui, rect: Rect) {
    let pal = *ui.pal;
    let t = *ui.t;
    let side = rect.w.min(rect.h) * 0.75;
    ui.icon_button(
        rect.centered(side, side),
        icons::EXPAND_LESS,
        t.icon.medium * 0.9,
        0.0,
        None,
        pal.outline,
        Action::ShowTrayBubble,
    );
}

/// The bell of the notification centre, with how many notices are unread.
fn bell(ui: &mut Ui, rect: Rect) {
    let pal = *ui.pal;
    let side = ui.t.bar_inner * 0.72;
    let unread = ui.state.inbox.unread();
    let (colour, fill) = if unread > 0 {
        (accents(ui).0, 1.0)
    } else {
        (pal.on_surface_variant, 0.0)
    };
    let at = rect.centered(side, side);
    ui.icon_button(
        at,
        icons::NOTIFICATIONS,
        ui.t.icon.medium,
        fill,
        None,
        colour,
        Action::ToggleInbox,
    );
    if unread > 0 {
        let ink = (pal.error, pal.on_error);
        let tile = at.centered(side * 0.95, side * 0.95);
        corner_badge(ui.p, tile, Corner::Top, &count_label(unread), ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_zone_stays_in_the_middle_while_it_fits() {
        // Room on both sides: the very middle.
        assert_eq!(
            zone_starts(10.0, 1000.0, [100.0, 200.0, 300.0], 8.0, true),
            [10.0, 410.0, 710.0]
        );
        // The end is long: moved just clear of it, and the other way round.
        assert_eq!(
            zone_starts(0.0, 1000.0, [100.0, 400.0, 400.0], 8.0, true)[1],
            192.0
        );
        assert_eq!(
            zone_starts(0.0, 1000.0, [400.0, 400.0, 100.0], 8.0, true)[1],
            408.0
        );
        // Nothing at the sides takes no room.
        assert_eq!(
            zone_starts(0.0, 500.0, [0.0, 500.0, 0.0], 8.0, true),
            [0.0, 0.0, 500.0]
        );
    }

    #[test]
    fn nothing_is_left_empty_at_the_start_unless_centred() {
        assert_eq!(
            zone_starts(10.0, 1000.0, [200.0, 100.0, 300.0], 8.0, false),
            [10.0, 218.0, 710.0]
        );
        // With no apps shown the next ones are first.
        assert_eq!(
            zone_starts(10.0, 1000.0, [0.0, 100.0, 300.0], 8.0, false)[1],
            10.0
        );
    }

    #[test]
    fn every_item_has_its_zone_in_the_looks_without_a_frame() {
        use Zone::{Apps, End, Info};
        for style in [Pieces::Islands, Pieces::Glass, Pieces::Dock] {
            assert_eq!(style.zone(Entry::Logo), Some(Apps));
            assert_eq!(style.zone(Entry::Workspaces), Some(Apps));
            assert_eq!(style.zone(Entry::Weather), Some(Info));
            assert_eq!(style.zone(Entry::Clock), Some(End));
            assert_eq!(style.zone(Entry::Spacer), None);
        }
        assert_eq!(Pieces::Float.zone(Entry::Workspaces), Some(Apps));
        assert_eq!(Pieces::Float.zone(Entry::Music), Some(End));
        // Every one the settings know has its drawing.
        for name in kromashell_config::Bar::FRAMELESS {
            let mut config = Config::default();
            config.bar.style = name.into();
            assert!(Pieces::of(&config).is_some(), "{name}");
        }
        assert!(Pieces::of(&Config::default()).is_none());
    }

    #[test]
    fn the_marks_are_on_the_side_of_the_edge_without_a_frame() {
        let rect = Rect::new(100.0, 1028.0, 300.0, 44.0);
        let mut config = Config::default();
        config.bar.side = Side::Bottom;
        let y = |config: &Config| mark(config, rect, Along::Horizontal, 200.0, 5.0).y;
        // In the frame, as always.
        assert_eq!(y(&config), 1029.5);
        config.bar.style = "dock".into();
        assert_eq!(y(&config), 1067.5);
        config.bar.side = Side::Top;
        assert_eq!(y(&config), 1029.5);
    }

    #[test]
    fn many_windows_fit_the_badge() {
        assert_eq!(count_label(2), "2");
        assert_eq!(count_label(9), "9");
        assert_eq!(count_label(23), "9+");
    }

    #[test]
    fn the_axis_follows_the_bar_shape() {
        let tall = Rect::new(0.0, 0.0, 40.0, 800.0);
        let wide = Rect::new(0.0, 0.0, 800.0, 40.0);
        assert!(matches!(Along::of(tall), Along::Vertical));
        assert!(matches!(Along::of(wide), Along::Horizontal));
        assert_eq!(Along::Vertical.span(tall), (0.0, 800.0));
        assert_eq!(Along::Horizontal.span(wide), (0.0, 800.0));
    }

    #[test]
    fn fit_levels_keep_weather_and_reduce_optional_content() {
        let levels = Fit::levels(3);
        assert_eq!(levels.len(), 6);
        assert_eq!(
            (levels[0].max_tiles, levels[0].no_weekday, levels[0].no_tray),
            (3, false, false)
        );
        assert_eq!(
            (levels[1].max_tiles, levels[1].no_weekday, levels[1].no_tray),
            (3, true, false)
        );
        assert_eq!(
            (levels[2].max_tiles, levels[2].no_weekday, levels[2].no_tray),
            (3, true, true)
        );
        assert_eq!(
            levels
                .iter()
                .skip(3)
                .map(|fit| fit.max_tiles)
                .collect::<Vec<_>>(),
            vec![2, 1, 0]
        );
    }
}
