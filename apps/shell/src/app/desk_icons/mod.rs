//! The desktop's icons: where they go (as placed, or grouped in a box per
//! category), selecting several (a rectangle, Ctrl+click), moving them
//! together, sorting them and their menu.

mod actions;
mod fences;

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use kromashell_config::FenceSetting;
use kromashell_core::geom::Rect;
use kromashell_shell::desktop_items;
use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
        UI::{
            Input::KeyboardAndMouse::{
                GetDoubleClickTime, GetKeyState, VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_Z,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, GetCursorPos, GetForegroundWindow, WS_EX_LAYERED,
                WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
            },
        },
    },
    core::w,
};

use super::App;
use crate::{
    actions::{Action, Desk, Pick},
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
    /// The layer the pointer is over now.
    pub over: usize,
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

/// What dragged items go into.
enum DropInto {
    Folder(PathBuf),
    Bin,
}

/// Where files let go on a desktop show once they are in its folder.
pub struct Landing {
    /// The screen's number, and the point in its logical pixels.
    screen: u32,
    at: (f32, f32),
    /// The items there were before (lowercase): the others are the new ones.
    known: BTreeSet<String>,
    until: Instant,
}

/// How long what is dropped may take to begin to arrive.
const LANDING: Duration = Duration::from_secs(20);

/// The icon grid of a screen.
struct Grid {
    work: Rect,
    cell: (f32, f32),
    cols: u32,
    rows: u32,
    /// The cells widgets cover.
    blocked: Vec<bool>,
}

impl Grid {
    fn free(&self) -> usize {
        self.blocked.iter().filter(|b| !**b).count()
    }

    fn has(&self, (c, r): (i64, i64)) -> bool {
        (0..i64::from(self.cols)).contains(&c) && (0..i64::from(self.rows)).contains(&r)
    }

    fn index(&self, (c, r): (i64, i64)) -> usize {
        (c as u32 * self.rows + r as u32) as usize
    }
}

/// How many items without a place of their own a screen takes: half of its
/// `free` cells while there is `another` screen after it and they are to be
/// `spread`; all of them if not. `placed` ones are there already.
fn room_for_new(free: usize, placed: usize, spread: bool, another: bool) -> usize {
    let most = if spread && another { free / 2 } else { free };
    most.saturating_sub(placed)
}

/// Shares `total` things among screens with `free` places each, in
/// proportion and in order; the last one takes what is left.
fn share(total: usize, free: &[usize]) -> Vec<usize> {
    let all: usize = free.iter().sum::<usize>().max(1);
    let mut left = total;
    let last = free.len().saturating_sub(1);
    free.iter()
        .enumerate()
        .map(|(n, places)| {
            let some = if n == last {
                left
            } else {
                (total * places).div_ceil(all).min(left)
            };
            left -= some;
            some
        })
        .collect()
}

/// An unseen window that takes the keyboard when something on the desktop is
/// clicked, as Windows' desktop does. The desktop's own window cannot: it
/// would come in front of the applications.
pub struct DeskKeys(HWND);

impl DeskKeys {
    fn new() -> windows::core::Result<Self> {
        // SAFETY: A one-pixel layered popup of our class, never given any
        // content; destroyed in Drop.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                crate::screen::CLASS,
                w!("KromaShell desktop keys"),
                WS_POPUP | WS_VISIBLE,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )?
        };
        Ok(Self(hwnd))
    }

    fn in_front(&self) -> bool {
        // SAFETY: Read-only query.
        unsafe { GetForegroundWindow() == self.0 }
    }
}

impl Drop for DeskKeys {
    fn drop(&mut self) {
        // SAFETY: Destroys our own window.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

/// Space at the top of a category box for its title.
const FENCE_HEAD: f32 = 34.0;
const FENCE_PAD: f32 = 8.0;
const FENCE_GAP: f32 = 12.0;

/// Menu ids from here on take something to a screen, by its number.
const SCREENS: u32 = 960;

/// Whether files let go on an item go into it.
pub(in crate::app) fn takes(item: &desktop_items::DesktopItem) -> bool {
    item.kind == desktop_items::Kind::Folder || item.id == desktop_items::RECYCLE_BIN
}

fn ctrl_held() -> bool {
    // SAFETY: Reads the keyboard state of this thread.
    unsafe { GetKeyState(i32::from(VK_CONTROL.0)) < 0 }
}

impl App {
    fn grouped(&self) -> bool {
        self.config.desktop.arrange == "categories"
    }

    /// The icon grid of a desktop layer.
    fn grid(&self, desk: &DesktopLayer, number: u32) -> Grid {
        let work = self.icon_area(desk);
        let cell = widgets::icon_cell(self.config.desktop.icon_size_px());
        let cols = (work.w / cell.0).floor().max(1.0) as u32;
        let rows = (work.h / cell.1).floor().max(1.0) as u32;
        Grid {
            work,
            cell,
            cols,
            rows,
            blocked: self.widget_cells(desk, number, work, cols, rows),
        }
    }

    /// The layer of screen `number`.
    pub(in crate::app) fn desk_of(&self, number: u32) -> Option<usize> {
        (0..self.desk.desks.len()).find(|&i| self.desk_number(i) == number)
    }

    /// The layer under a point of the screen.
    pub(in crate::app) fn layer_at(&self, point: (i32, i32)) -> Option<usize> {
        self.desk.desks.iter().position(|desk| {
            let r = desk.rect;
            (r.left..r.right).contains(&point.0) && (r.top..r.bottom).contains(&point.1)
        })
    }

    /// The layer under the pointer when a drag that began on layer `i` has it
    /// at `at` of that one, and the point in its own logical pixels.
    pub(in crate::app) fn over_layer(&self, i: usize, at: (f32, f32)) -> (usize, (f32, f32)) {
        let desk = &self.desk.desks[i];
        let point = (
            desk.rect.left + (at.0 * desk.scale) as i32,
            desk.rect.top + (at.1 * desk.scale) as i32,
        );
        match self.layer_at(point).filter(|&j| j != i) {
            Some(j) => {
                let r = self.desk.desks[j].rect;
                let there = self.desk.desks[j].to_logical(point.0 - r.left, point.1 - r.top);
                (j, there)
            }
            None => (i, at),
        }
    }

    /// The screen saved for something, or the main one while it is away.
    fn here(&self, screen: u32) -> u32 {
        if (screen as usize) < self.desk.desks.len() {
            screen
        } else {
            0
        }
    }

    fn icon_screen(&self, id: &str) -> u32 {
        let saved = self.config.desktop.icon_screens.get(&id.to_lowercase());
        self.here(saved.copied().unwrap_or(0))
    }

    /// Where each item goes on layer `i`, and the category boxes when they
    /// are grouped.
    pub(in crate::app) fn icon_layout(&self, i: usize) -> (Vec<DeskIcon>, Vec<Fence>) {
        if !self.config.desktop.icons {
            return (Vec::new(), Vec::new());
        }
        let number = self.desk_number(i);
        let selected = |id: &str| self.desk.selected.iter().any(|s| s == id);
        if self.grouped() {
            return self.fence_layout(number, &selected);
        }
        // What does not fit on a screen goes on to the next one.
        let mut carried: Vec<&desktop_items::DesktopItem> = Vec::new();
        for screen in 0..=number {
            let Some(desk) = self.desk_of(screen).map(|n| &self.desk.desks[n]) else {
                continue;
            };
            let grid = self.grid(desk, screen);
            let another = (screen as usize) + 1 < self.desk.desks.len();
            let mut items: Vec<_> = self
                .desk
                .items
                .iter()
                .filter(|item| self.icon_screen(&item.id) == screen)
                .map(|item| {
                    let saved = self.config.desktop.icon_cells.get(&item.id.to_lowercase());
                    (item, saved.map(|[c, r]| (*c, *r)))
                })
                .chain(carried.drain(..).map(|item| (item, None)))
                .collect();
            let placed = items.iter().filter(|(_, saved)| saved.is_some()).count();
            let spread = self.config.desktop.spread;
            let mut room = room_for_new(grid.free(), placed, spread, another);
            if another {
                items.retain(|(item, saved)| {
                    let stays = saved.is_some() || room > 0;
                    if saved.is_none() && room > 0 {
                        room -= 1;
                    }
                    if !stays {
                        carried.push(item);
                    }
                    stays
                });
            }
            let saved: Vec<_> = items.iter().map(|(_, saved)| *saved).collect();
            let cells = widgets::place_icons(grid.cols, grid.rows, &grid.blocked, &saved);
            let mut icons = Vec::new();
            for ((item, _), cell) in items.into_iter().zip(cells) {
                let Some((c, r)) = cell else {
                    carried.push(item);
                    continue;
                };
                icons.push(DeskIcon {
                    id: item.id.clone(),
                    name: item.name.clone(),
                    rect: cell_rect(grid.work, grid.cell, c, r),
                    selected: selected(&item.id),
                    folder: item.kind == desktop_items::Kind::Folder,
                });
            }
            if screen == number {
                return (icons, Vec::new());
            }
        }
        (Vec::new(), Vec::new())
    }

    /// The items held by the pointer, as they show on layer `i` when they
    /// come from another one: around the pointer as they were around the one
    /// grabbed.
    pub(in crate::app) fn visiting_icons(&self, i: usize) -> Vec<DeskIcon> {
        let Some(drag) = self
            .desk
            .icon_drag
            .as_ref()
            .filter(|d| d.moved && d.over == i && d.layer != i)
        else {
            return Vec::new();
        };
        let (Some((px, py)), Some(from)) =
            (self.desk.desks[i].pointer, self.desk.desks.get(drag.layer))
        else {
            return Vec::new();
        };
        let anchor = from.icons.iter().find(|(id, _)| *id == drag.anchor);
        let Some((_, anchor)) = anchor else {
            return Vec::new();
        };
        from.icons
            .iter()
            .filter(|(id, _)| drag.ids.contains(id))
            .filter_map(|(id, r)| {
                let item = self.desk.items.iter().find(|item| item.id == *id)?;
                Some(DeskIcon {
                    id: id.clone(),
                    name: item.name.clone(),
                    rect: Rect::new(
                        px + r.x - anchor.x - r.w / 2.0,
                        py + r.y - anchor.y - r.h / 2.0,
                        r.w,
                        r.h,
                    ),
                    selected: true,
                    folder: item.kind == desktop_items::Kind::Folder,
                })
            })
            .collect()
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
    fn new_items_go_on_to_the_next_screen_when_one_is_half_full() {
        assert_eq!(room_for_new(40, 0, true, true), 20);
        assert_eq!(room_for_new(40, 15, true, true), 5);
        assert_eq!(room_for_new(40, 30, true, true), 0);
        // One screen, or not wanted: all of it.
        assert_eq!(room_for_new(40, 30, true, false), 10);
        assert_eq!(room_for_new(40, 30, false, true), 10);
    }

    #[test]
    fn what_is_shared_adds_up() {
        assert_eq!(share(10, &[50, 50]), [5, 5]);
        assert_eq!(share(9, &[60, 30]), [6, 3]);
        assert_eq!(share(3, &[50, 50, 50]), [1, 1, 1]);
        assert_eq!(share(5, &[0, 0]), [0, 5]);
        assert_eq!(share(1, &[10, 90]), [1, 0]);
        assert!(share(7, &[]).is_empty());
    }

    #[test]
    fn drag_target_clamps_to_the_grid_edges() {
        let work = Rect::new(100.0, 50.0, 500.0, 400.0);
        let cell = widgets::icon_cell(32);

        assert_eq!(cell_at_point(work, cell, (0.0, 0.0), 4, 4), (0, 0));
        assert_eq!(cell_at_point(work, cell, (900.0, 900.0), 4, 4), (3, 3));
    }
}
