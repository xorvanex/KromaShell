//! The vertical bar on the left edge.
//!
//! Its look is KromaShell's own: two gradient orbs (the logo and power) close
//! the bar at each end; workspaces are numbered orbs, the current one glowing
//! in the wallpaper's colours, each with tiles for the apps on it; a record
//! disc for what is playing, with its progress ring; large gradient clock
//! digits; and a battery drawn as a capsule of liquid. Everything takes its
//! colours from the Material You scheme.

pub mod tray;
pub mod window_list;

mod clock;
mod quota;
mod status;
mod workspaces;

use self::clock::{clock, clock_height, clock_length};
use self::quota::{claude_quota, quota_label, quota_length, quota_style};
pub use self::status::{avatar, network_icon, power_button, volume_icon};
use self::status::{keyboard_width, status_height, status_icons};
#[cfg(test)]
use self::workspaces::count_label;
pub use self::workspaces::windows_badge;
use self::workspaces::{active_label, active_window, workspaces, workspaces_height};

use std::time::Instant;

use kromashell_config::Config;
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
    width(t.bar_inner, config.border.thickness, t.padding.small)
}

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

pub fn draw(ui: &mut Ui, bar: Rect, state: &mut BarState, monitor: isize) {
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
    let vertical = matches!(along, Along::Vertical);
    let weather_len = if entries.iter().any(|e| matches!(e, Entry::Weather)) {
        crate::modules::weather::chip_length(ui, vertical)
    } else {
        0.0
    };
    let quota = match &ui.state.claude_quota {
        Some(quota) if entries.iter().any(|e| matches!(e, Entry::ClaudeQuota)) => quota.bar_rows(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs() as i64),
        ),
        _ => Vec::new(),
    };
    let quota_widths: Vec<f32> = quota
        .iter()
        .map(|(name, percent, _)| {
            if vertical {
                0.0
            } else {
                ui.p.measure(&quota_label(name, percent), quota_style(&t)).0
            }
        })
        .collect();
    let quota_len = quota_length(&t, vertical, &quota_widths);
    let clock_len = if !vertical && entries.iter().any(|e| matches!(e, Entry::Clock)) {
        clock_length(ui)
    } else {
        0.0
    };
    let keyboard_w = if vertical { 0.0 } else { keyboard_width(ui) };
    let spacing = t.spacing.medium;
    let centered = ui.config.bar.centered;
    let v_padding = t.padding.large;
    let apps = ui.state.bar_apps(ui.config, monitor);
    let music_len = if entries.iter().any(|e| matches!(e, Entry::Music)) {
        music_length(ui, vertical)
    } else {
        0.0
    };
    let heights_for = |fit: Fit| -> Vec<Option<f32>> {
        entries
            .iter()
            .map(|e| match e {
                // Gathered in the middle: no room between the items.
                Entry::Spacer if centered => Some(0.0),
                Entry::Spacer | Entry::ActiveWindow => None,
                Entry::Music => Some(music_len),
                Entry::Logo => Some(inner),
                Entry::Workspaces => Some(workspaces_height(ui, &apps, fit)),
                Entry::Tray => Some(if fit.no_tray { 0.0 } else { inner * 0.6 }),
                Entry::Weather => Some(weather_len),
                Entry::ClaudeQuota => Some(quota_len),
                Entry::Clock => Some(if vertical {
                    clock_height(ui, fit)
                } else {
                    clock_len
                }),
                Entry::StatusIcons => Some(status_height(ui, along, keyboard_w)),
                Entry::Power => Some(inner),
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
    let (first_half, second_half) = match along {
        Along::Vertical => (
            Rect::new(bar.x, bar.y, bar.w, bar.h / 2.0),
            Rect::new(bar.x, bar.y + bar.h / 2.0, bar.w, bar.h / 2.0),
        ),
        Along::Horizontal => (
            Rect::new(bar.x, bar.y, bar.w / 2.0, bar.h),
            Rect::new(bar.x + bar.w / 2.0, bar.y, bar.w / 2.0, bar.h),
        ),
    };
    if ui.config.bar.scroll_actions.volume {
        ui.scroll(first_half, Action::VolumeStep(0));
    }
    if ui.config.bar.scroll_actions.brightness {
        ui.scroll(second_half, Action::BrightnessStep(monitor, 0));
    }

    state.app_tiles.clear();
    state.folder_tiles.clear();
    state.hidden.clear();
    state.add_folder = None;
    state.tray = None;
    state.network = None;
    state.bluetooth = None;
    state.keyboard = None;
    state.battery = None;
    state.power = None;
    state.logo = None;
    // The items sit in the frame itself, whole or gathered in the middle:
    // the bar is one with it, with no pane, edge or island of its own.
    for (entry, slot) in entries.iter().zip(&slots) {
        let Some(slot) = *slot else { continue };
        let rect = along.rect(slot, (cross, inner));
        match entry {
            Entry::Logo => {
                state.logo = Some(rect);
                logo(ui, rect);
            }
            Entry::Workspaces => {
                workspaces(ui, rect, state, &apps, fit, along, monitor);
            }
            Entry::Spacer => {}
            Entry::ActiveWindow => active_window(ui, rect, along),
            Entry::Tray => {
                state.tray = Some(rect);
                tray(ui, rect);
            }
            Entry::Weather => crate::modules::weather::chip(ui, rect, vertical),
            Entry::ClaudeQuota => claude_quota(ui, rect, &quota, &quota_widths, along),
            Entry::Clock => clock(ui, rect, fit, along),
            Entry::StatusIcons => status_icons(ui, rect, state, along, keyboard_w),
            Entry::Power => {
                state.power = Some(rect);
                power_button(ui, rect);
            }
            Entry::Music => music(ui, rect, along),
        }
    }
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
    let lit = if hovered { 0.12 } else { 0.06 };
    ui.p.rect(rect, rect.h / 2.0, pal.on_surface.with_alpha(lit));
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

#[cfg(test)]
mod tests {
    use super::*;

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
