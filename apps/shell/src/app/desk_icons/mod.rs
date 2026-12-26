//! The desktop's icons: where they go (as placed, or grouped in a box per
//! category), selecting several (a rectangle, Ctrl+click), moving them
//! together, sorting them and their menu.

mod actions;
mod fences;

use std::{path::PathBuf, time::Instant};

use kromashell_config::FenceSetting;
use kromashell_core::geom::Rect;
use kromashell_shell::desktop_items;
use windows::Win32::{
    System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
    UI::Input::KeyboardAndMouse::{GetDoubleClickTime, GetKeyState, VK_CONTROL},
};

use super::App;
use crate::{
    desktop::DesktopLayer,
    menu::Entry,
    modules::{
        categories::{DESK_GROUPS, DeskGroup, desk_group},
        widgets::{self, DeskIcon, Fence},
    },
    strings::word,
};

/// Desktop items held by the pointer.
#[derive(Clone, Debug)]
pub struct IconDrag {
    /// The item grabbed, and every item that moves with it.
    pub anchor: String,
    pub ids: Vec<String>,
    /// The layer they were picked on, and where.
    pub layer: usize,
    pub from: (f32, f32),
    /// It has moved far enough to be a drag rather than a click.
    pub moved: bool,
    /// When it became a drag (the drop places fade in from then).
    pub since: Option<Instant>,
}

/// A category box held by the pointer.
#[derive(Clone, Debug)]
pub struct FenceDrag {
    pub key: String,
    pub layer: usize,
    pub from: (f32, f32),
    pub start: Rect,
    pub moved: bool,
    /// Sizing it from the corner instead of moving it.
    pub resize: bool,
}

/// A selection rectangle: its layer, its corners, and what was selected
/// before it began.
pub type Band = (usize, (f32, f32), (f32, f32), Vec<String>);

/// Space at the top of a category box for its title.
const FENCE_HEAD: f32 = 34.0;
const FENCE_PAD: f32 = 8.0;
const FENCE_GAP: f32 = 12.0;

fn ctrl_held() -> bool {
    // SAFETY: Reads the keyboard state of this thread.
    unsafe { GetKeyState(i32::from(VK_CONTROL.0)) < 0 }
}

impl App {
    fn grouped(&self) -> bool {
        self.config.desktop.arrange == "categories"
    }

    /// Where each item goes on the main screen, and the category boxes when
    /// they are grouped.
    pub(super) fn icon_layout(&self, desk: &DesktopLayer) -> (Vec<DeskIcon>, Vec<Fence>) {
        if !self.config.desktop.icons {
            return (Vec::new(), Vec::new());
        }
        let selected = |id: &str| self.desk.selected.iter().any(|s| s == id);
        if self.grouped() {
            return self.fence_layout(desk, &selected);
        }
        let work = self.icon_area(desk);
        let cell_size = widgets::icon_cell(self.config.desktop.icon_size_px());
        let cols = (work.w / cell_size.0).floor().max(1.0) as u32;
        let rows = (work.h / cell_size.1).floor().max(1.0) as u32;
        let blocked = self.widget_cells(desk, work, cols, rows);
        let saved: Vec<Option<(u32, u32)>> = self
            .desk
            .items
            .iter()
            .map(|item| {
                self.config
                    .desktop
                    .icon_cells
                    .get(&item.id.to_lowercase())
                    .map(|[c, r]| (*c, *r))
            })
            .collect();
        let cells = widgets::place_icons(cols, rows, &blocked, &saved);
        let icons = self
            .desk
            .items
            .iter()
            .zip(cells)
            .filter_map(|(item, cell)| {
                let (c, r) = cell?;
                Some(DeskIcon {
                    id: item.id.clone(),
                    name: item.name.clone(),
                    rect: cell_rect(work, cell_size, c, r),
                    selected: selected(&item.id),
                    folder: item.kind == desktop_items::Kind::Folder,
                })
            })
            .collect();
        (icons, Vec::new())
    }
}

fn cell_rect(work: Rect, cell: (f32, f32), c: u32, r: u32) -> Rect {
    Rect::new(
        work.x + c as f32 * cell.0,
        work.y + r as f32 * cell.1,
        cell.0,
        cell.1,
    )
}

fn cell_of_rect(work: Rect, cell: (f32, f32), rect: &Rect) -> (i64, i64) {
    (
        ((rect.x - work.x) / cell.0).round().max(0.0) as i64,
        ((rect.y - work.y) / cell.1).round().max(0.0) as i64,
    )
}

fn cell_at_point(
    work: Rect,
    cell: (f32, f32),
    point: (f32, f32),
    cols: u32,
    rows: u32,
) -> (i64, i64) {
    (
        (((point.0 - work.x) / cell.0).floor() as i64).clamp(0, i64::from(cols) - 1),
        (((point.1 - work.y) / cell.1).floor() as i64).clamp(0, i64::from(rows) - 1),
    )
}

fn band_rect(a: (f32, f32), b: (f32, f32)) -> Rect {
    Rect::new(
        a.0.min(b.0),
        a.1.min(b.1),
        (a.0 - b.0).abs(),
        (a.1 - b.1).abs(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_target_uses_the_selected_icon_cell_size() {
        let work = Rect::new(100.0, 50.0, 1200.0, 800.0);
        for size in [16, 32, 46, 64] {
            let cell = widgets::icon_cell(size);
            let point = (work.x + cell.0 * 1.5, work.y + cell.1 * 2.5);

            assert_eq!(cell_at_point(work, cell, point, 4, 4), (1, 2));
        }
    }

    #[test]
    fn drag_target_clamps_to_the_grid_edges() {
        let work = Rect::new(100.0, 50.0, 500.0, 400.0);
        let cell = widgets::icon_cell(32);

        assert_eq!(cell_at_point(work, cell, (0.0, 0.0), 4, 4), (0, 0));
        assert_eq!(cell_at_point(work, cell, (900.0, 900.0), 4, 4), (3, 3));
    }
}
