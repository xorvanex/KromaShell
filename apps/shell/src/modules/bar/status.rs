use kromashell_core::geom::Rect;
use kromashell_shell::status::Network;
use kromashell_theme::Color;

use crate::{actions::Action, icons, render::paint::TextStyle, ui::Ui};

use super::{Along, BarState, accents};

#[derive(Clone, Copy)]
enum Status {
    Lock,
    Audio,
    Microphone,
    KbLayout,
    Network,
    Bluetooth,
    Battery,
}

fn statuses(ui: &Ui) -> Vec<Status> {
    let osd = &ui.config.osd;
    let force_audio = osd.enabled && osd.enable_mixer && osd.volume_icon_opens_mixer;
    let icons = &ui.config.bar.status_icons;
    let mut shown: Vec<Status> = icons
        .iter()
        .filter(|e| e.enabled || (force_audio && e.id == "audio"))
        .filter_map(|e| {
            Some(match e.id.as_str() {
                "lockStatus" if ui.state.caps_lock || ui.state.num_lock => Status::Lock,
                "audio" => Status::Audio,
                "microphone" => Status::Microphone,
                "kbLayout" if ui.state.keyboard.code().is_some() => Status::KbLayout,
                "network" => Status::Network,
                "bluetooth" if ui.state.bluetooth.is_some() => Status::Bluetooth,
                "battery" if ui.state.battery.is_some() => Status::Battery,
                _ => return None,
            })
        })
        .collect();
    if force_audio
        && !icons.iter().any(|e| e.id == "audio")
        && !shown.iter().any(|s| matches!(s, Status::Audio))
    {
        let at = shown
            .iter()
            .position(|s| matches!(s, Status::Lock))
            .map_or(0, |i| i + 1);
        shown.insert(at, Status::Audio);
    }
    shown
}

/// Height of one status row; the battery capsule is taller.
fn status_row(t: &crate::tokens::Tokens, status: Status, along: Along, keyboard_w: f32) -> f32 {
    match (status, along) {
        // Standing: the capsule with the percentage under it.
        (Status::Battery, Along::Vertical) => {
            t.icon.small * 1.1 + t.spacing.extra_small + t.font.small * 1.3
        }
        // Lying down: the capsule, its terminal, then the percentage.
        (Status::Battery, Along::Horizontal) => {
            t.icon.small * 1.1 + 3.0 + t.spacing.extra_small * 2.0 + t.font.small * 1.7
        }
        (Status::KbLayout, Along::Horizontal) => {
            t.icon.small.max(keyboard_w + t.padding.small) + t.spacing.small
        }
        _ => t.icon.small + t.spacing.small,
    }
}

fn keyboard_style(t: &crate::tokens::Tokens, code: &str) -> TextStyle {
    let size = if code.len() > 2 {
        t.font.small * 0.95
    } else {
        t.font.smaller
    };
    TextStyle::new(size).weight(700.0).center()
}

pub(super) fn keyboard_width(ui: &mut Ui) -> f32 {
    let code = ui.state.keyboard.code().unwrap_or_default();
    let (w, _) = ui.p.measure(code, keyboard_style(ui.t, code));
    w
}

pub(super) fn status_height(ui: &Ui, along: Along, keyboard_w: f32) -> f32 {
    let t = ui.t;
    let shown = statuses(ui);
    // With nothing to show, the group takes no place.
    if shown.is_empty() {
        return 0.0;
    }
    let rows: f32 = shown
        .iter()
        .map(|&s| status_row(t, s, along, keyboard_w))
        .sum();
    rows.max(t.icon.small) + t.padding.medium * 2.0
}

pub fn network_icon(network: Option<Network>) -> char {
    match network {
        Some(Network::Ethernet) => icons::LAN,
        Some(Network::Wifi { bars, .. }) => match bars {
            0 => icons::SIGNAL_WIFI_0_BAR,
            1 => icons::NETWORK_WIFI_1_BAR,
            2 => icons::NETWORK_WIFI_2_BAR,
            3 => icons::NETWORK_WIFI_3_BAR,
            _ => icons::SIGNAL_WIFI_4_BAR,
        },
        Some(Network::Offline) | None => icons::WIFI_OFF,
    }
}

pub fn volume_icon(percent: f32, muted: bool) -> char {
    if muted {
        icons::VOLUME_OFF
    } else if percent >= 0.5 {
        icons::VOLUME_UP
    } else if percent > 0.0 {
        icons::VOLUME_DOWN
    } else {
        icons::VOLUME_MUTE
    }
}

/// A lightning bolt in a unit square, standing.
const BOLT: [(f32, f32); 6] = [
    (0.62, 0.0),
    (0.08, 0.58),
    (0.46, 0.58),
    (0.38, 1.0),
    (0.92, 0.40),
    (0.54, 0.40),
];

/// The battery as a capsule of liquid: standing on a vertical bar, with the
/// percentage under it; lying down on a horizontal one, with the percentage
/// beside it.
fn battery_capsule(ui: &mut Ui, area: Rect, percent: u8, charging: bool, along: Along) {
    let t = *ui.t;
    let pal = *ui.pal;
    let (a, b) = accents(ui);
    let low = percent <= 15 && !charging;
    let (from, to) = if low { (pal.error, pal.error) } else { (b, a) };
    let long = t.icon.small * 1.1;
    let thick = long * 0.58;
    let standing = along == Along::Vertical;
    let (cx, cy) = area.center();
    let (body, nub) = if standing {
        let body = Rect::new(
            cx - thick / 2.0,
            area.y + t.spacing.extra_small,
            thick,
            long,
        );
        let nub = Rect::new(cx - thick * 0.2, body.y - 2.5, thick * 0.4, 3.0);
        (body, nub)
    } else {
        let body = Rect::new(
            area.x + t.spacing.extra_small,
            cy - thick / 2.0,
            long,
            thick,
        );
        let nub = Rect::new(body.right() - 0.5, cy - thick * 0.2, 3.0, thick * 0.4);
        (body, nub)
    };
    // Terminal nub, shell, then the liquid.
    ui.p.rect(nub, 1.5, pal.outline);
    ui.p.rect(body, thick * 0.3, pal.surface_container_highest);
    let inner = body.inset(2.5);
    let fill = f32::from(percent.min(100)) / 100.0;
    let level = if standing { inner.h } else { inner.w } * fill;
    // The charger just plugged in or out: a few seconds of animation.
    let plug = crate::modules::battery::plug_phase(ui.state, ui.now);
    if let Some((plugged, t)) = plug {
        let fade = (1.0 - t).powf(0.6);
        let colour = if plugged { a } else { pal.outline };
        ui.p.glow(
            body,
            thick * 0.3,
            colour.with_alpha(0.55 * fade),
            6.0 + 4.0 * fade,
        );
    }
    if level > 0.5 {
        // Filling up from the bottom, or from the left.
        let liquid = if standing {
            Rect::new(inner.x, inner.bottom() - level, inner.w, level)
        } else {
            Rect::new(inner.x, inner.y, level, inner.h)
        };
        let radius = (inner.w.min(inner.h) * 0.3).min(level / 2.0);
        ui.p.rect_gradient(liquid, radius, from, to);
        // Plugged in: light runs along the liquid, twice.
        if let Some((true, t)) = plug {
            let run = (t * 2.0).fract();
            let clear = Color::rgba(1.0, 1.0, 1.0, 0.0);
            let light = Color::rgba(1.0, 1.0, 1.0, 0.55 * (1.0 - t));
            ui.p.clip(liquid);
            if standing {
                let band = inner.h * 0.35;
                let top = inner.bottom() - run * (inner.h + band);
                ui.p.rect_vgradient(Rect::new(inner.x, top, inner.w, band), 0.0, clear, light);
            } else {
                let band = inner.w * 0.35;
                let left = inner.x - band + run * (inner.w + band);
                ui.p.rect_gradient(Rect::new(left, inner.y, band, inner.h), 0.0, clear, light);
            }
            ui.p.unclip();
        }
    }
    // The bolt: beats in when plugged in, shrinks away when plugged out.
    let bolt = match plug {
        Some((true, t)) => Some(1.0 + 0.3 * (-((t - 0.08) * 14.0).powi(2)).exp()),
        Some((false, t)) => Some((1.0 - t * 3.0).max(0.0)),
        None => charging.then_some(1.0),
    };
    if let Some(scale) = bolt.filter(|s| *s > 0.01) {
        let (lx, ly) = body.center();
        // A small bolt lying along the battery, inside it, as light or dark
        // as what is under it asks.
        let tall = thick * 1.02 * scale;
        let points = BOLT.map(|(x, y)| {
            let (x, y) = ((x - 0.5) * tall * 0.72, (y - 0.5) * tall * 1.25);
            if standing {
                (lx + x, ly + y)
            } else {
                (lx + y, ly - x)
            }
        });
        // Dark on bright liquid, white on dark; where there is little
        // liquid, as the text.
        let light = 0.2126 * (from.r + to.r) + 0.7152 * (from.g + to.g) + 0.0722 * (from.b + to.b);
        let ink = if fill <= 0.5 {
            pal.on_surface
        } else if light > 0.9 {
            Color::rgba(0.06, 0.06, 0.07, 1.0)
        } else {
            Color::rgba(1.0, 1.0, 1.0, 1.0)
        };
        ui.p.shape(&points, ink, ink, None);
    }
    let label = if standing {
        Rect::new(area.x, body.bottom() + 2.0, area.w, t.font.small * 1.3)
    } else {
        let x = nub.right() + t.spacing.extra_small;
        Rect::new(x, area.y, (area.right() - x).max(0.0), area.h)
    };
    ui.p.text(
        &percent.to_string(),
        label,
        TextStyle::new(t.font.small * 0.85).weight(700.0).center(),
        if low { pal.error } else { pal.on_surface },
    );
}

pub(super) fn status_icons(
    ui: &mut Ui,
    rect: Rect,
    state: &mut BarState,
    along: Along,
    keyboard_w: f32,
) {
    let t = *ui.t;
    let pal = *ui.pal;
    let (a, _) = accents(ui);
    ui.p.rect(rect, t.full, ui.layer);
    let mut pos = along.span(rect).0 + t.padding.medium;
    for status in statuses(ui) {
        let len = status_row(&t, status, along, keyboard_w);
        let (cell, cx, cy) = match along {
            Along::Vertical => (
                Rect::new(rect.x, pos, rect.w, len),
                rect.center().0,
                pos + t.icon.small / 2.0,
            ),
            Along::Horizontal => (
                Rect::new(pos, rect.y, len, rect.h),
                pos + t.icon.small / 2.0,
                rect.center().1,
            ),
        };
        match status {
            Status::Lock => {
                ui.p.icon(icons::KEYBOARD_CAPSLOCK, cx, cy, t.icon.small, 1.0, a);
            }
            Status::Audio => {
                let (percent, muted) = ui
                    .state
                    .volume
                    .map_or((0.0, true), |v| (f32::from(v.percent) / 100.0, v.muted));
                ui.p.icon(volume_icon(percent, muted), cx, cy, t.icon.small, 1.0, a);
                let osd = &ui.config.osd;
                let action = if osd.enabled && osd.enable_mixer && osd.volume_icon_opens_mixer {
                    Action::OpenVolumeMixer
                } else {
                    Action::ToggleMute
                };
                ui.click(cell, action);
            }
            Status::Microphone => {
                ui.p.icon(icons::MIC, cx, cy, t.icon.small, 1.0, a);
                ui.click(cell, Action::OpenSoundSettings);
            }
            Status::KbLayout => {
                let code = ui.state.keyboard.code().unwrap_or_default();
                let slot = match along {
                    Along::Vertical => cell,
                    Along::Horizontal => {
                        Rect::new(cell.x, cell.y, cell.w - t.spacing.small, cell.h)
                    }
                };
                ui.p.text(code, slot, keyboard_style(&t, code), a);
                // The languages come out beside it.
                state.keyboard = Some(cell);
                ui.click(cell, Action::ToggleKeyboard);
            }
            Status::Network => {
                let online = !matches!(ui.state.network, Some(Network::Offline) | None);
                let colour = if online { a } else { pal.outline };
                let icon = network_icon(ui.state.network);
                ui.p.icon(icon, cx, cy, t.icon.small, 1.0, colour);
                // The Wi-Fi panel comes out beside it.
                state.network = Some(cell);
                ui.click(cell, Action::ToggleWifi);
            }
            Status::Bluetooth => {
                let (icon, colour) = if ui.state.bluetooth == Some(true) {
                    (icons::BLUETOOTH, a)
                } else {
                    (icons::BLUETOOTH_DISABLED, pal.outline)
                };
                ui.p.icon(icon, cx, cy, t.icon.small, 1.0, colour);
                // The Bluetooth panel comes out beside it.
                state.bluetooth = Some(cell);
                ui.click(cell, Action::ToggleBluetooth);
            }
            Status::Battery => {
                if let Some(battery) = ui.state.battery {
                    battery_capsule(ui, cell, battery.percent, battery.charging, along);
                    state.battery = Some(cell);
                    ui.click(cell, Action::ToggleBattery);
                }
            }
        }
        pos += len;
    }
}

/// The user's picture in a gradient ring, brighter under the pointer.
pub fn avatar(
    ui: &mut Ui,
    shape: Rect,
    picture: &kromashell_shell::icons::IconImage,
    (a, b): (Color, Color),
    hovered: bool,
) {
    let side = shape.w;
    ui.p.glow(
        shape,
        side / 2.0,
        a.with_alpha(if hovered { 0.75 } else { 0.2 }),
        if hovered { 12.0 } else { 5.0 },
    );
    ui.p.rect_gradient(shape, side / 2.0, a, b);
    let inner = shape.inset((side * 0.07).max(2.0));
    ui.p.image(
        crate::state::image_key("avatar"),
        picture,
        inner,
        inner.w / 2.0,
    );
}

/// The power button: the user's picture in a ring, or, without
/// one, a dark well with the power symbol drawn in. The pointer over it
/// opens the control centre beside it; a click keeps it open.
pub fn power_button(ui: &mut Ui, rect: Rect) {
    let pal = *ui.pal;
    let (a, b) = accents(ui);
    let hovered = ui.hovered(rect);
    ui.click(rect, Action::ToggleSession);
    let side = rect.w.min(rect.h) * 0.9;
    let shape = rect.centered(side, side);
    let (cx, cy) = shape.center();
    if let Some(picture) = ui.state.avatar.clone() {
        avatar(ui, shape, &picture, (a, b), hovered);
        return;
    }
    // A gradient ring around a dark well; under the pointer the well turns
    // to the error colour, warning that this ends the session.
    let (inner, ink, ink2) = if hovered {
        ui.p.glow(shape, side / 2.0, pal.error, 10.0);
        (pal.error_container, pal.error, pal.error)
    } else {
        (pal.surface_container_high, a, b)
    };
    ui.p.rect_gradient(shape, side / 2.0, a, b);
    ui.p.circle(cx, cy, side / 2.0 - 2.5, inner);
    // The power symbol, drawn: an open ring and a stem through its gap.
    let r = side * 0.24;
    let stroke = (side * 0.075).max(2.0);
    let gap = 0.75;
    ui.p.arc(
        cx,
        cy,
        r,
        gap,
        std::f32::consts::TAU - gap * 2.0,
        stroke,
        ink,
    );
    ui.p.rect(
        Rect::new(cx - stroke / 2.0, cy - r * 1.3, stroke, r * 1.1),
        stroke / 2.0,
        ink2,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_keyboard_code_widens_its_cell_only_on_a_horizontal_bar() {
        let t = crate::tokens::Tokens::new(&kromashell_config::Config::default());
        let icon_cell = t.icon.small + t.spacing.small;
        let wide = t.icon.small * 2.0;
        assert_eq!(
            status_row(&t, Status::KbLayout, Along::Horizontal, 0.0),
            icon_cell
        );
        assert_eq!(
            status_row(&t, Status::KbLayout, Along::Horizontal, wide),
            wide + t.padding.small + t.spacing.small
        );
        assert_eq!(
            status_row(&t, Status::KbLayout, Along::Vertical, wide),
            icon_cell
        );
    }
}
