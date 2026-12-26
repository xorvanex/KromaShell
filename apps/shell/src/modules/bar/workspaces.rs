use kromashell_core::geom::Rect;
use kromashell_theme::Color;

use crate::{
    actions::Action, icons, layout::Item, render::paint::TextStyle, state::image_key, ui::Ui,
};

use super::{Along, BarState, Fit, accents, group_radius};

fn visible_desktops(ui: &Ui) -> Vec<usize> {
    ui.state
        .desktop_apps
        .iter()
        .enumerate()
        .filter(|(_, apps)| !apps.is_empty())
        .map(|(i, _)| i)
        .collect()
}

/// Side of one app tile in a workspace.
pub(super) fn app_cell(t: &crate::tokens::Tokens) -> f32 {
    (t.bar_inner * 0.72).round()
}

pub(super) fn apps_shown(ui: &Ui, index: usize, fit: Fit) -> usize {
    if !ui.config.bar.workspaces.show_windows {
        return 0;
    }
    ui.state
        .desktop_apps
        .get(index)
        .map_or(0, |apps| apps.len().min(fit.max_tiles))
}

pub(super) fn item_height(ui: &Ui, index: usize, fit: Fit) -> f32 {
    let apps = apps_shown(ui, index, fit) as f32;
    (apps * (app_cell(ui.t) + 2.0) - 2.0).max(0.0)
}

pub(super) fn workspaces_height(ui: &Ui, fit: Fit) -> f32 {
    let t = ui.t;
    let groups: Vec<f32> = visible_desktops(ui)
        .iter()
        .map(|&i| item_height(ui, i, fit))
        .filter(|&h| h > 0.0)
        .collect();
    // The app folders and the + after the apps.
    let folders = folders_length(ui);
    if groups.is_empty() {
        return folders + t.padding.small * 2.0;
    }
    groups.iter().sum::<f32>()
        + group_gap(t) * groups.len() as f32
        + folders
        + t.padding.small * 2.0
}

/// The length the app folders and the + take along the bar.
pub(super) fn folders_length(ui: &Ui) -> f32 {
    let n = ui.config.bar.folders.len() + 1;
    n as f32 * (app_cell(ui.t) + 2.0) - 2.0
}

/// Space between two workspaces' apps, with a divider in it.
pub(super) fn group_gap(t: &crate::tokens::Tokens) -> f32 {
    t.spacing.medium
}

pub(super) fn workspaces(ui: &mut Ui, rect: Rect, state: &mut BarState, fit: Fit, along: Along) {
    let t = *ui.t;
    let pal = *ui.pal;
    let (a, b) = accents(ui);
    let scale = ui.config.appearance.anim();
    // Squarer than a pill, so the tiles inside read as tiles.
    ui.p.rect(rect, group_radius(&t, rect), ui.layer);
    if ui.config.bar.scroll_actions.workspaces {
        ui.scroll(rect, Action::StepDesktop(0));
    }
    let current = ui.state.desktops.current;
    let front = ui.state.active.as_ref().map(|w| w.hwnd);
    let side = app_cell(&t);
    let (cx, cy) = rect.center();
    let start = along.span(rect).0;

    // Lay out each workspace's apps, a divider between workspaces.
    let mut tiles: Vec<(usize, Rect, crate::state::DesktopApp)> = Vec::new();
    let mut pos = start + t.padding.small;
    let mut first = true;
    for i in visible_desktops(ui) {
        let shown = apps_shown(ui, i, fit);
        if shown == 0 {
            continue;
        }
        if !first {
            let gap = group_gap(&t);
            let divider = match along {
                Along::Vertical => {
                    Rect::new(cx - side * 0.3, pos + gap / 2.0 - 0.75, side * 0.6, 1.5)
                }
                Along::Horizontal => {
                    Rect::new(pos + gap / 2.0 - 0.75, cy - side * 0.3, 1.5, side * 0.6)
                }
            };
            ui.p.rect(divider, 0.75, pal.outline_variant);
            pos += gap;
        }
        first = false;
        let apps = ui.state.desktop_apps.get(i).cloned().unwrap_or_default();
        for app in apps.into_iter().take(shown) {
            let tile = match along {
                Along::Vertical => Rect::new(cx - side / 2.0, pos, side, side),
                Along::Horizontal => Rect::new(pos, cy - side / 2.0, side, side),
            };
            tiles.push((i, tile, app));
            pos += side + 2.0;
        }
        pos -= 2.0;
    }
    // The app folders and the +, after a divider.
    let mut folder_tiles: Vec<(usize, Rect)> = Vec::new();
    {
        if !first {
            let gap = group_gap(&t);
            let divider = match along {
                Along::Vertical => {
                    Rect::new(cx - side * 0.3, pos + gap / 2.0 - 0.75, side * 0.6, 1.5)
                }
                Along::Horizontal => {
                    Rect::new(pos + gap / 2.0 - 0.75, cy - side * 0.3, 1.5, side * 0.6)
                }
            };
            ui.p.rect(divider, 0.75, pal.outline_variant);
            pos += gap;
        }
        for k in 0..=ui.config.bar.folders.len() {
            let tile = match along {
                Along::Vertical => Rect::new(cx - side / 2.0, pos, side, side),
                Along::Horizontal => Rect::new(pos, cy - side / 2.0, side, side),
            };
            folder_tiles.push((k, tile));
            pos += side + 2.0;
        }
    }

    // The selector slides to the app in front: a soft tinted square with a
    // short accent bar on the island's edge.
    let target = tiles
        .iter()
        .find(|(_, _, app)| front.is_some_and(|hwnd| app.windows.contains(&hwnd)))
        .map(|(_, tile, _)| match along {
            Along::Vertical => tile.y - rect.y,
            Along::Horizontal => tile.x - rect.x,
        });
    match target {
        Some(at) if !state.selector_shown => {
            state.selector.snap(at);
            state.selector_shown = true;
        }
        Some(at) => state
            .selector
            .set(at, Curve::ExpressiveFastSpatial, scale, ui.now),
        None => state.selector_shown = false,
    }
    if state.selector_shown {
        let at = start + state.selector.value(ui.now);
        let square = match along {
            Along::Vertical => Rect::new(cx - side / 2.0, at, side, side),
            Along::Horizontal => Rect::new(at, cy - side / 2.0, side, side),
        };
        ui.p.rect(square, side * 0.24, a.with_alpha(0.22));
        let accent = match along {
            Along::Vertical => Rect::new(rect.x + 1.5, at + side * 0.25, 3.0, side * 0.5),
            Along::Horizontal => Rect::new(at + side * 0.25, rect.y + 1.5, side * 0.5, 3.0),
        };
        ui.p.rect_gradient(accent, 1.5, a, b);
    }

    let mut number = 0;
    for (i, tile, app) in tiles {
        let here = i == current;
        let is_front = front.is_some_and(|hwnd| app.windows.contains(&hwnd));
        if here {
            state.app_tiles.push((tile, app.clone()));
        }
        // A pinned app with no window opens it.
        let action = if app.windows.is_empty() {
            Action::Launch(app.app_id.clone())
        } else {
            Action::ActivateApp {
                desktop: i,
                windows: app.windows.clone(),
            }
        };
        let open = !app.windows.is_empty();
        // An open app stands on a tile of its own; a pinned one does not.
        if open && !is_front && here {
            ui.p.rect(tile, side * 0.24, pal.on_surface.with_alpha(0.07));
        }
        let hovered = ui.button(tile, side * 0.24, pal.on_surface, action);
        let icon = tile.inset(side * if hovered { 0.06 } else { 0.1 });
        // Pinned apps that are not open are dimmed a little, and those on
        // other workspaces more.
        let opacity = match (open, here) {
            _ if hovered => 1.0,
            (true, true) => 1.0,
            (false, _) => 0.65,
            (true, false) => 0.5,
        };
        if let Some(image) = ui.state.icons.get(&app.app_id) {
            ui.p.faded(opacity, |p| {
                p.image_fit(image_key(&app.app_id), &image, icon);
            });
        } else {
            let (tx, ty) = tile.center();
            ui.p.circle(tx, ty, side / 6.0, pal.outline);
        }
        // Open, not in front: a dot where the one in front has its line.
        if open && !is_front {
            let dot = match along {
                Along::Vertical => Rect::new(rect.x + 1.5, tile.center().1 - 2.5, 3.0, 5.0),
                Along::Horizontal => Rect::new(tile.center().0 - 2.5, rect.y + 1.5, 5.0, 3.0),
            };
            ui.p.rect(dot, 1.5, pal.on_surface_variant.with_alpha(opacity * 0.8));
        }
        // How many windows it has, unless the numbers of the keys show.
        if app.windows.len() > 1 && !ui.state.app_numbers {
            let text = count_label(app.windows.len());
            ui.p.faded(if here { 1.0 } else { 0.6 }, |p| {
                corner_badge(
                    p,
                    tile,
                    Corner::Bottom,
                    &text,
                    (pal.primary, pal.on_primary),
                );
            });
        }
        // The Windows key is held: the number that opens it.
        if here {
            number += 1;
            if ui.state.app_numbers && number <= 9 {
                let ink = (pal.inverse_surface, pal.inverse_on_surface);
                corner_badge(ui.p, tile, Corner::Top, &number.to_string(), ink);
            }
        }
    }
    folders(ui, state, &folder_tiles, side, a);
}

/// What the badge of an app with `windows` windows says.
pub(super) fn count_label(windows: usize) -> String {
    if windows > 9 {
        "9+".into()
    } else {
        windows.to_string()
    }
}

/// Which of a tile's right corners a badge sits on.
#[derive(Clone, Copy)]
enum Corner {
    Top,
    Bottom,
}

/// A small pill with a number on a corner of `tile`.
fn corner_badge(
    p: &mut crate::render::Painter,
    tile: Rect,
    corner: Corner,
    text: &str,
    (fill, ink): (Color, Color),
) {
    let h = (tile.h * 0.42).max(11.0);
    let style = TextStyle::new(h * 0.76).weight(700.0).center();
    let w = (p.measure(text, style).0 + h * 0.5).max(h);
    let y = match corner {
        Corner::Top => tile.y - 1.0,
        Corner::Bottom => tile.bottom() - h + 1.0,
    };
    let badge = Rect::new(tile.right() - w + 2.0, y, w, h);
    // A thin shade all around sets it off whatever icon is under it.
    p.rect(
        badge.inset(-1.25),
        h / 2.0 + 1.25,
        crate::modules::clocks::black(0.3),
    );
    p.rect(badge, h / 2.0, fill);
    p.text(text, badge, style, ink);
}

/// The app folders' tiles (up to four of their apps' icons in a square)
/// and the + that makes one.
fn folders(ui: &mut Ui, state: &mut BarState, tiles: &[(usize, Rect)], side: f32, a: Color) {
    let pal = *ui.pal;
    let count = ui.config.bar.folders.len();
    for &(k, tile) in tiles {
        if k == count {
            state.add_folder = Some(tile);
            ui.button(tile, side * 0.24, pal.on_surface, Action::NewFolder);
            let (x, y) = tile.center();
            ui.p.outline(
                tile.inset(side * 0.14),
                side * 0.2,
                1.2,
                pal.outline.with_alpha(0.6),
            );
            ui.p.icon(
                crate::icons::ADD,
                x,
                y,
                side * 0.5,
                0.0,
                pal.on_surface_variant,
            );
            continue;
        }
        state.folder_tiles.push((tile, k));
        let open = state.folder_open == Some(k) && ui.hovered(tile);
        ui.button(tile, side * 0.24, pal.on_surface, Action::OpenFolder(k));
        let square = tile.inset(side * 0.1);
        ui.p.rect(
            square,
            side * 0.22,
            if open {
                a.with_alpha(0.24)
            } else {
                pal.surface_container_highest.fade(0.85)
            },
        );
        let apps: Vec<String> = ui.config.bar.folders[k]
            .apps
            .iter()
            .take(4)
            .cloned()
            .collect();
        // A little gallery: four places in a square, filled with the first
        // apps' icons.
        let inner = square.inset(side * 0.1);
        let mini = inner.w / 2.0 - 1.0;
        for n in 0..4 {
            let (col, row) = ((n % 2) as f32, (n / 2) as f32);
            let at = Rect::new(
                inner.x + col * (mini + 2.0),
                inner.y + row * (mini + 2.0),
                mini,
                mini,
            );
            let Some(id) = apps.get(n) else {
                // Still empty. A group with no apps at all shows its four
                // places in the accent colour, so it reads as a gallery.
                let (colour, alpha) = if apps.is_empty() {
                    (a, 0.75)
                } else {
                    (pal.on_surface, 0.1)
                };
                ui.p.rect(at.inset(1.0), mini * 0.28, colour.with_alpha(alpha));
                continue;
            };
            if let Some(image) = ui.state.icons.get(id) {
                ui.p.image_fit(image_key(id), &image, at);
            } else {
                let (x, y) = at.center();
                ui.p.circle(x, y, mini / 3.0, pal.outline);
            }
        }
    }
}

/// The active app's name ("Antigravity IDE"), not its window title. Until
/// the name is known, the part of the title after the last " - ", which is
/// where most apps put their own name.
fn app_label(ui: &Ui, active: &crate::state::ActiveWindow) -> String {
    ui.state.icons.name(&active.app_id).unwrap_or_else(|| {
        active
            .title
            .rsplit(" - ")
            .next()
            .unwrap_or(&active.title)
            .trim()
            .to_string()
    })
}

/// What the active-window entry reads: the active app's name, or the
/// project's name on the bare desktop, so the bar is never left empty there.
fn active_label(ui: &Ui) -> String {
    ui.state
        .active
        .as_ref()
        .map_or_else(|| DESKTOP_LABEL.to_string(), |active| app_label(ui, active))
}

const DESKTOP_LABEL: &str = "KromaShell";

pub(super) fn active_window(ui: &mut Ui, rect: Rect, along: Along) {
    let active = ui.state.active.clone();
    let t = *ui.t;
    let (a, b) = accents(ui);
    // Just the app's name, reading along the bar in the accent gradient.
    let label = active_label(ui);
    let style = TextStyle::new(t.font.normal).weight(600.0);
    let (text_w, _) = ui.p.measure(&label, style);
    let shown = (text_w + 6.0).min(along.span(rect).1);
    if shown < 20.0 {
        return;
    }
    let line = t.font.normal * 1.5;
    match along {
        Along::Vertical => {
            let (cx, _) = rect.center();
            if let Some(active) = active {
                ui.click(
                    Rect::new(rect.x, rect.center().1 - shown / 2.0, rect.w, shown),
                    Action::FocusWindow(active.hwnd),
                );
            }
            // In the middle of its room (which is the name's own length,
            // or a whole gap at an end of the bar).
            let cy = rect.center().1;
            let text_rect = Rect::new(cx - shown / 2.0, cy - line / 2.0, shown, line);
            ui.p.rotated(90.0, cx, cy, |p| {
                p.text_gradient(&label, text_rect, style, a, b);
            });
        }
        Along::Horizontal => {
            let (_, cy) = rect.center();
            if let Some(active) = active {
                ui.click(
                    Rect::new(rect.center().0 - shown / 2.0, rect.y, shown, rect.h),
                    Action::FocusWindow(active.hwnd),
                );
            }
            let cx = rect.center().0;
            let text_rect = Rect::new(cx - shown / 2.0, cy - line / 2.0, shown, line);
            ui.p.text_gradient(&label, text_rect, style, a, b);
        }
    }
}
