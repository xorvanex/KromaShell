use kromashell_core::{anim::Curve, geom::Rect};
use kromashell_theme::Color;

use crate::{
    actions::Action,
    render::paint::TextStyle,
    state::{DesktopApp, image_key},
    ui::Ui,
};

use super::{Along, Apps, BarState, Fit, MORE, accents, group_radius};

fn visible_desktops(apps: &Apps) -> Vec<usize> {
    apps.iter()
        .enumerate()
        .filter(|(_, apps)| !apps.is_empty())
        .map(|(i, _)| i)
        .collect()
}

pub(super) fn apps_shown(ui: &Ui, apps: &Apps, index: usize, fit: Fit) -> usize {
    if !ui.config.bar.workspaces.show_windows {
        return 0;
    }
    apps.get(index)
        .map_or(0, |apps| apps.len().min(fit.max_tiles))
}

/// The apps that do not fit, each with its desktop.
fn apps_hidden(ui: &Ui, apps: &Apps, fit: Fit) -> Vec<(usize, DesktopApp)> {
    if !ui.config.bar.workspaces.show_windows {
        return Vec::new();
    }
    let rest = |(i, list): (usize, &Vec<DesktopApp>)| {
        let rest = list.iter().skip(fit.max_tiles);
        rest.map(|app| (i, app.clone())).collect::<Vec<_>>()
    };
    apps.iter().enumerate().flat_map(rest).collect()
}

pub(super) fn item_height(ui: &Ui, apps: &Apps, index: usize, fit: Fit) -> f32 {
    let shown = apps_shown(ui, apps, index, fit) as f32;
    let cells = super::cells(ui);
    (shown * (cells.side + cells.gap) - cells.gap).max(0.0)
}

pub(super) fn workspaces_height(ui: &Ui, apps: &Apps, fit: Fit) -> f32 {
    let t = ui.t;
    let pad = super::cells(ui).pad;
    let groups: Vec<f32> = visible_desktops(apps)
        .iter()
        .map(|&i| item_height(ui, apps, i, fit))
        .filter(|&h| h > 0.0)
        .collect();
    // The app folders and the + after the apps, and the button for those
    // that do not fit.
    let more =
        apps.iter().any(|list| list.len() > fit.max_tiles) && ui.config.bar.workspaces.show_windows;
    let folders = folders_length(ui, more);
    if groups.is_empty() {
        return folders + pad * 2.0;
    }
    groups.iter().sum::<f32>() + group_gap(t) * groups.len() as f32 + folders + pad * 2.0
}

/// The length the app folders, the + and (with `more`) the button of the
/// hidden apps take along the bar.
pub(super) fn folders_length(ui: &Ui, more: bool) -> f32 {
    let n = ui.config.bar.folders.len() + 1 + usize::from(more);
    let cells = super::cells(ui);
    n as f32 * (cells.side + cells.gap) - cells.gap
}

/// Space between two workspaces' apps, with a divider in it.
pub(super) fn group_gap(t: &crate::tokens::Tokens) -> f32 {
    t.spacing.medium
}

pub(super) fn workspaces(
    ui: &mut Ui,
    rect: Rect,
    state: &mut BarState,
    apps: &Apps,
    fit: Fit,
    along: Along,
    monitor: isize,
) {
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
    let style = super::Pieces::of(ui.config);
    let super::Cells { side, gap, pad } = super::cells(ui);
    // On an island of its own every cell is a pane, and the icon in it as
    // large as anywhere else.
    let islands = style == Some(super::Pieces::Islands);
    let round = if islands {
        t.rounding.medium.min(side / 2.0)
    } else {
        side * 0.24
    };
    let (cx, cy) = rect.center();
    let start = along.span(rect).0;

    // Lay out each workspace's apps, a divider between workspaces.
    let mut tiles: Vec<(usize, Rect, DesktopApp)> = Vec::new();
    let mut pos = start + pad;
    let mut first = true;
    for i in visible_desktops(apps) {
        let shown = apps_shown(ui, apps, i, fit);
        if shown == 0 {
            continue;
        }
        if !first {
            let apart = group_gap(&t);
            let divider = match along {
                Along::Vertical => {
                    Rect::new(cx - side * 0.3, pos + apart / 2.0 - 0.75, side * 0.6, 1.5)
                }
                Along::Horizontal => {
                    Rect::new(pos + apart / 2.0 - 0.75, cy - side * 0.3, 1.5, side * 0.6)
                }
            };
            if !islands {
                ui.p.rect(divider, 0.75, pal.outline_variant);
            }
            pos += apart;
        }
        first = false;
        for app in apps[i].iter().take(shown).cloned() {
            let tile = match along {
                Along::Vertical => Rect::new(cx - side / 2.0, pos, side, side),
                Along::Horizontal => Rect::new(pos, cy - side / 2.0, side, side),
            };
            tiles.push((i, tile, app));
            pos += side + gap;
        }
        pos -= gap;
    }
    state.hidden = apps_hidden(ui, apps, fit);
    let more = (!state.hidden.is_empty()).then_some(MORE);
    // The app folders and the +, after a divider, then the hidden apps'.
    let mut folder_tiles: Vec<(usize, Rect)> = Vec::new();
    {
        if !first {
            let apart = group_gap(&t);
            let divider = match along {
                Along::Vertical => {
                    Rect::new(cx - side * 0.3, pos + apart / 2.0 - 0.75, side * 0.6, 1.5)
                }
                Along::Horizontal => {
                    Rect::new(pos + apart / 2.0 - 0.75, cy - side * 0.3, 1.5, side * 0.6)
                }
            };
            if !islands {
                ui.p.rect(divider, 0.75, pal.outline_variant);
            }
            pos += apart;
        }
        for k in (0..=ui.config.bar.folders.len()).chain(more) {
            let tile = match along {
                Along::Vertical => Rect::new(cx - side / 2.0, pos, side, side),
                Along::Horizontal => Rect::new(pos, cy - side / 2.0, side, side),
            };
            folder_tiles.push((k, tile));
            pos += side + gap;
        }
    }

    match style {
        Some(style @ super::Pieces::Islands) => {
            for tile in tiles
                .iter()
                .map(|(_, tile, _)| tile)
                .chain(folder_tiles.iter().map(|(_, tile)| tile))
            {
                super::pane(ui, *tile, round, style);
            }
        }
        // Every app stands on a light tile.
        Some(super::Pieces::Glass) => {
            for (_, tile, _) in &tiles {
                ui.p.rect(*tile, round, pal.on_surface.with_alpha(0.12));
            }
        }
        _ => {}
    }

    // The selector slides to the app in front: a soft tinted square with a
    // short accent bar on the island's edge.
    let target = tiles
        .iter()
        .find(|(_, _, app)| front.is_some_and(|hwnd| app.windows.contains(&hwnd)))
        .map(|(_, tile, _)| *tile)
        .or_else(|| {
            // It is one of those with no room: their button.
            let hidden = |hwnd| state.hidden.iter().any(|(_, a)| a.windows.contains(&hwnd));
            let more = folder_tiles.last().filter(|(k, _)| *k == MORE)?;
            front.is_some_and(hidden).then_some(more.1)
        })
        .map(|tile| match along {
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
        ui.p.rect(square, round, a.with_alpha(0.22));
        let long = if islands { side * 0.36 } else { side * 0.5 };
        let accent = super::mark(ui.config, rect, along, at + side / 2.0, long);
        ui.p.rect_gradient(accent, 1.5, a, b);
    }

    // The numbers show on the bar whose apps the keys open.
    let numbers = ui.state.app_numbers && ui.state.numbers_on.is_none_or(|shown| shown == monitor);
    let mut number = 0;
    for (i, tile, app) in tiles {
        let here = i == current;
        let is_front = front.is_some_and(|hwnd| app.windows.contains(&hwnd));
        if here {
            state.app_tiles.push((tile, app.clone()));
        }
        // A pinned app with no window opens it.
        let action = app.action(i);
        let open = !app.windows.is_empty();
        // An open app stands on a tile of its own; a pinned one does not.
        if open && !is_front && here && style.is_none() {
            ui.p.rect(tile, round, pal.on_surface.with_alpha(0.07));
        }
        let hovered = ui.button(tile, round, pal.on_surface, action);
        let icon = tile
            .centered(t.bar_tile, t.bar_tile)
            .inset(t.bar_tile * if hovered { 0.06 } else { 0.1 });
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
            let (x, y) = tile.center();
            let middle = match along {
                Along::Vertical => y,
                Along::Horizontal => x,
            };
            let dot = super::mark(ui.config, rect, along, middle, 5.0);
            ui.p.rect(dot, 1.5, pal.on_surface_variant.with_alpha(opacity * 0.8));
        }
        // How many windows it has, unless the numbers of the keys show.
        if app.windows.len() > 1 && !numbers {
            let before = ui.p.opacity;
            ui.p.opacity = before * if here { 1.0 } else { 0.6 };
            windows_badge(ui, tile, app.windows.len());
            ui.p.opacity = before;
        }
        // The Windows key is held: the number that opens it.
        if here {
            number += 1;
            if numbers && number <= 9 {
                let ink = (pal.inverse_surface, pal.inverse_on_surface);
                corner_badge(ui.p, tile, Corner::Top, &number.to_string(), ink);
            }
        }
    }
    // The folders' own drawing is as large as an app's tile.
    for (_, tile) in &mut folder_tiles {
        *tile = tile.centered(t.bar_tile, t.bar_tile);
    }
    folders(ui, state, &folder_tiles, t.bar_tile, a, along);
}

/// What the badge of an app with `windows` windows says.
pub(super) fn count_label(windows: usize) -> String {
    if windows > 9 {
        "9+".into()
    } else {
        windows.to_string()
    }
}

/// How many windows an app has, on its tile's lower corner.
pub fn windows_badge(ui: &mut Ui, tile: Rect, windows: usize) {
    let ink = (ui.pal.primary, ui.pal.on_primary);
    corner_badge(ui.p, tile, Corner::Bottom, &count_label(windows), ink);
}

/// Which of a tile's right corners a badge sits on.
#[derive(Clone, Copy)]
pub(super) enum Corner {
    Top,
    Bottom,
}

/// A small pill with a number on a corner of `tile`.
pub(super) fn corner_badge(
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

/// The button of the apps there is no room for: an arrow to where their
/// bubble comes out, and how many they are.
fn more_button(ui: &mut Ui, tile: Rect, side: f32, hidden: usize, along: Along) {
    let pal = *ui.pal;
    ui.button(tile, side * 0.24, pal.on_surface, Action::OpenFolder(MORE));
    ui.p.rect(
        tile.inset(side * 0.1),
        side * 0.22,
        pal.surface_container_highest.fade(0.85),
    );
    // Down is the arrow up turned: the font has only that one.
    let (glyph, turn) = match (along, ui.config.bar.side) {
        (Along::Vertical, kromashell_config::Side::Right) => (crate::icons::CHEVRON_LEFT, false),
        (Along::Vertical, _) => (crate::icons::CHEVRON_RIGHT, false),
        (Along::Horizontal, side) => (
            crate::icons::EXPAND_LESS,
            matches!(side, kromashell_config::Side::Top),
        ),
    };
    let (x, y) = tile.center();
    let size = side * 0.62;
    ui.p.rotated(if turn { 180.0 } else { 0.0 }, x, y, |p| {
        p.icon(glyph, x, y, size, 0.0, pal.on_surface);
    });
    windows_badge(ui, tile, hidden);
}

/// The app folders' tiles (up to four of their apps' icons in a square)
/// and the + that makes one.
fn folders(
    ui: &mut Ui,
    state: &mut BarState,
    tiles: &[(usize, Rect)],
    side: f32,
    a: Color,
    along: Along,
) {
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
        if k == MORE {
            more_button(ui, tile, side, state.hidden.len(), along);
            continue;
        }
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
/// configured desktop title on the bare desktop, so the bar is never left
/// empty there.
pub(super) fn active_label(ui: &Ui) -> String {
    ui.state.active.as_ref().map_or_else(
        || desktop_label(&ui.config.bar.default_title),
        |active| app_label(ui, active),
    )
}

/// The desktop title, trimmed; blank falls back to KromaShell's own name.
fn desktop_label(configured: &str) -> String {
    let title = configured.trim();
    if title.is_empty() {
        kromashell_config::DEFAULT_BAR_TITLE.to_string()
    } else {
        title.to_string()
    }
}

pub(super) fn active_window(ui: &mut Ui, rect: Rect, along: Along) {
    let active = ui.state.active.clone();
    let t = *ui.t;
    let (a, _b) = accents(ui);
    // Just the app's name, reading along the bar in the main accent colour.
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
                p.text(&label, text_rect, style, a);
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
            ui.p.text(&label, text_rect, style, a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_label_uses_the_configured_title() {
        assert_eq!(desktop_label("My PC"), "My PC");
        assert_eq!(desktop_label("  Mi escritorio  "), "Mi escritorio");
        assert_eq!(desktop_label(""), kromashell_config::DEFAULT_BAR_TITLE);
        assert_eq!(desktop_label("   "), kromashell_config::DEFAULT_BAR_TITLE);
    }
}
