//! The app's side of the desktop: one layer per screen, drawn only when
//! something on it changed and windows do not cover it; editing (drag,
//! resize, restyle, add, remove) and writing notes.

mod actions;
mod input;
mod menus;
mod render;

use std::{sync::Arc, thread};

use kromashell_config::Widget;
use kromashell_core::geom::Rect;
use kromashell_shell::{
    desktop_items::{self, DesktopItem},
    os::com::ComApartment,
};

use crate::{
    app::{App, Work, wake},
    desktop::DesktopLayer,
    modules::widgets,
    tokens::Tokens,
};

impl App {
    /// Creates, moves or removes desktop layers to match the screens (none
    /// while the desktop is turned off).
    pub(in crate::app) fn sync_desks(&mut self) {
        if !self.config.desktop.enabled {
            crate::desktop::hide_windows_icons(false);
            self.desk.desks.clear();
            self.sync_screen_walls();
            self.desk.editing = false;
            self.desk.note = None;
            return;
        }
        let screens: Vec<(isize, windows::Win32::Foundation::RECT, f32)> = self
            .screens
            .iter()
            .map(|s| (s.monitor, s.rect, s.scale))
            .collect();
        self.desk
            .desks
            .retain(|d| screens.iter().any(|(m, _, _)| *m == d.monitor));
        for (monitor, rect, scale) in screens {
            if let Some(desk) = self.desk.desks.iter_mut().find(|d| d.monitor == monitor) {
                if (desk.rect != rect
                    || (desk.scale - scale).abs() > f32::EPSILON
                    || crate::screen::out_of_place(desk.hwnd, rect))
                    && let Err(error) = desk.relocate(&self.gpu, rect, scale)
                {
                    kromashell_shell::log::line(&format!("desktop: {error:#}"));
                }
            } else {
                match DesktopLayer::new(&self.gpu, monitor, rect, scale) {
                    Ok(desk) => self.desk.desks.push(desk),
                    Err(error) => {
                        kromashell_shell::log::line(&format!("desktop: {error:#}"));
                    }
                }
            }
        }
        self.keep_desks_low();
        self.follow_screen_layout();
        for desk in &mut self.desk.desks {
            desk.check_covered();
            desk.dirty = true;
        }
        if self.state.wallpaper.is_none() {
            self.load_backdrop(self.wall.generation);
        }
        self.sync_screen_walls();
        // KromaShell's icons in place of Windows' ones, never both.
        crate::desktop::hide_windows_icons(
            !self.desk.desks.is_empty() && self.config.desktop.icons,
        );
        self.request_desk_items();
    }

    /// The logical sizes of the desktop's screens, main first.
    pub(super) fn screen_sizes(&self) -> Vec<(f32, f32)> {
        let mut sizes: Vec<(u32, (f32, f32))> = (0..self.desk.desks.len())
            .map(|i| (self.desk_number(i), self.desk.desks[i].logical_size()))
            .collect();
        sizes.sort_by_key(|(number, _)| *number);
        sizes.into_iter().map(|(_, size)| size).collect()
    }

    /// Each arrangement of screens keeps its own widgets. When it changes
    /// (a monitor plugged in or out, another resolution), the current
    /// widgets stay with the old one and the new one's come back; the first
    /// time, the current ones fitted to the new screens.
    fn follow_screen_layout(&mut self) {
        let sizes = self.screen_sizes();
        if sizes.is_empty() {
            return;
        }
        let key = widgets::screens_key(&sizes);
        let old = self.config.desktop.layout_key.clone();
        if old == key {
            return;
        }
        let current = self.config.desktop.widgets.clone();
        let next = if old.is_empty() {
            // The first time: these widgets are this arrangement's; only
            // ones on a screen that is not here move.
            if current.iter().any(|w| w.screen as usize >= sizes.len()) {
                widgets::fit_layout(&current, &sizes, &sizes)
            } else {
                current.clone()
            }
        } else if let Some(saved) = self.config.desktop.layouts.get(&key) {
            saved.clone()
        } else {
            let from = widgets::key_sizes(&old);
            widgets::fit_layout(&current, &from, &sizes)
        };
        self.desk.focus = None;
        self.save_config(move |c| {
            if !old.is_empty() {
                c.desktop.layouts.insert(old, current);
            }
            c.desktop.widgets = next;
            c.desktop.layout_key = key;
        });
        self.mark_desks_dirty();
    }

    /// Copies this arrangement's widgets, fitted, to every other one saved.
    fn sync_layouts(&mut self) {
        let key = self.config.desktop.layout_key.clone();
        let from = widgets::key_sizes(&key);
        let current = self.config.desktop.widgets.clone();
        let others: Vec<String> = self
            .config
            .desktop
            .layouts
            .keys()
            .filter(|k| **k != key)
            .cloned()
            .collect();
        self.save_config(move |c| {
            for other in others {
                let to = widgets::key_sizes(&other);
                c.desktop
                    .layouts
                    .insert(other, widgets::fit_layout(&current, &from, &to));
            }
        });
    }

    /// Lists the Desktop folder off the UI thread (and, the first time,
    /// where Windows' desktop shows each item).
    pub(in crate::app) fn request_desk_items(&mut self) {
        if self.desk.desks.is_empty() || !self.config.desktop.icons {
            return;
        }
        self.desk.items_stamp = desktop_items::stamp();
        let tx = self.workers.work_tx.clone();
        let control = self.control.0 as isize;
        let first = self.config.desktop.icon_cells.is_empty();
        let _ = thread::Builder::new()
            .name("desktop-items".into())
            .spawn(move || {
                let _com = ComApartment::sta();
                let items = desktop_items::list();
                let layout = if first {
                    desktop_items::windows_layout()
                } else {
                    Vec::new()
                };
                let _ = tx.send(Work::DeskItems(items, layout));
                wake(control);
            });
    }

    /// The Desktop folder's items arrived: places new ones, the first time
    /// where Windows' desktop had them.
    pub(in crate::app) fn desk_items_arrived(
        &mut self,
        items: Vec<DesktopItem>,
        layout: &[(String, i32, i32)],
    ) {
        if !layout.is_empty()
            && self.config.desktop.icon_cells.is_empty()
            && let Some(main) = (0..self.desk.desks.len()).find(|&i| self.desk_number(i) == 0)
        {
            let cell = widgets::icon_cell(self.config.desktop.icon_size_px());
            for (id, x, y) in layout {
                // On the screen where Windows has it.
                let i = self.layer_at((*x, *y)).unwrap_or(main);
                let desk = &self.desk.desks[i];
                let work = desk.work_area();
                let (x, y) = desk.to_logical(x - desk.rect.left, y - desk.rect.top);
                let col = ((x - work.x) / cell.0).round().max(0.0) as i64;
                let row = ((y - work.y) / cell.1).round().max(0.0) as i64;
                self.keep_cell(id, self.desk_number(i), (col, row));
            }
            self.save_icon_cells();
        }
        for item in &items {
            let _ = self.state.icons.get(&item.id);
        }
        self.desk.items = items;
        self.land_items();
        self.mark_desks_dirty();
    }

    /// A screen's whole area, and the part of it widgets can use (without
    /// the bar and the frame).
    pub(in crate::app) fn widget_space(&self, desk: &DesktopLayer) -> (Rect, Rect) {
        let bounds = desk.bounds();
        let tokens = Tokens::for_scale(&self.config, desk.scale);
        let safe = widgets::safe_area_with_bar(
            &self.config,
            &tokens,
            bounds,
            self.screen_shows_bar(desk.monitor),
        );
        (bounds, safe)
    }

    /// Where desktop icons go: Windows' work area, but never under the bar
    /// or the frame even when Windows has just dropped the reservation.
    pub(in crate::app) fn icon_area(&self, desk: &DesktopLayer) -> Rect {
        let work = desk.work_area();
        let (_, safe) = self.widget_space(desk);
        let left = work.x.max(safe.x);
        let top = work.y.max(safe.y);
        let right = work.right().min(safe.right()).max(left + 1.0);
        let bottom = work.bottom().min(safe.bottom()).max(top + 1.0);
        Rect::new(left, top, right - left, bottom - top)
    }

    /// Which cells of screen `number`'s icon grid its widgets cover.
    pub(in crate::app) fn widget_cells(
        &self,
        desk: &DesktopLayer,
        number: u32,
        work: Rect,
        cols: u32,
        rows: u32,
    ) -> Vec<bool> {
        let (bounds, safe) = self.widget_space(desk);
        let rects: Vec<Rect> = self
            .config
            .desktop
            .widgets
            .iter()
            .filter(|w| w.screen == number)
            .map(|w| widgets::rect_of(w, bounds, safe))
            .collect();
        widgets::blocked_cells(
            (work.x, work.y),
            cols,
            rows,
            &rects,
            widgets::icon_cell(self.config.desktop.icon_size_px()),
        )
    }

    pub(in crate::app) fn save_icon_cells(&mut self) {
        let cells = self.config.desktop.icon_cells.clone();
        let screens = self.config.desktop.icon_screens.clone();
        self.save_config(|c| {
            c.desktop.icon_cells = cells;
            c.desktop.icon_screens = screens;
        });
    }

    /// Reads Claude Code's logs on a worker (only what is new since the
    /// last time) and sends the totals back, with the plan quota's snapshot.
    pub(in crate::app) fn request_claude(&self) {
        use std::sync::atomic::Ordering;
        if self.desk.claude_busy.swap(true, Ordering::AcqRel) {
            return;
        }
        let tracker = Arc::clone(&self.desk.claude);
        let busy = Arc::clone(&self.desk.claude_busy);
        let tx = self.workers.work_tx.clone();
        let control = self.control.0 as isize;
        let spawned = thread::Builder::new()
            .name("claude-usage".into())
            .spawn(move || {
                let usage = tracker.lock().ok().map(|mut tracker| {
                    tracker.refresh(
                        std::time::SystemTime::now(),
                        kromashell_shell::claude_usage::local_offset(),
                    )
                });
                let quota =
                    kromashell_config::quota::load(&kromashell_config::quota::default_path());
                busy.store(false, Ordering::Release);
                if let Some(usage) = usage {
                    let _ = tx.send(Work::Claude(usage, quota));
                    wake(control);
                }
            });
        if spawned.is_err() {
            self.desk.claude_busy.store(false, Ordering::Release);
        }
    }

    /// Keeps the wash of colour of the playing song's cover up to date.
    pub(in crate::app) fn update_ambient(&mut self) {
        let art = self.state.media.as_ref().and_then(|t| t.artwork.clone());
        let id = art.as_ref().map_or(0, |a| Arc::as_ptr(a) as usize);
        if self.state.ambient.as_ref().map(|(k, _)| *k) == Some(id)
            || (id == 0 && self.state.ambient.is_none())
        {
            return;
        }
        self.state.ambient = art.map(|art| (id, Arc::new(crate::backdrop::ambient(&art))));
        self.state.cover_color = self
            .state
            .ambient
            .as_ref()
            .and_then(|(_, wash)| crate::backdrop::cover_color(wash));
        self.mark_desks_dirty();
    }

    pub(in crate::app) fn desk_ids(&self) -> Vec<isize> {
        self.desk.desks.iter().map(DesktopLayer::id).collect()
    }

    /// Puts each layer back right in front of Windows' desktop.
    /// Whether any had to move.
    pub(in crate::app) fn keep_desks_low(&self) -> bool {
        let ids = self.desk_ids();
        let mut moved = false;
        for desk in &self.desk.desks {
            moved |= desk.keep_low(&ids);
        }
        moved
    }

    /// Which screen number (0 = main, then left to right) a layer shows,
    /// the number widgets are stored with.
    pub(in crate::app) fn desk_number(&self, index: usize) -> u32 {
        let main = |d: &DesktopLayer| {
            d.rect.left <= 0 && d.rect.top <= 0 && d.rect.right > 0 && d.rect.bottom > 0
        };
        let mut order: Vec<usize> = (0..self.desk.desks.len()).collect();
        order.sort_by_key(|&i| {
            (
                !main(&self.desk.desks[i]),
                self.desk.desks[i].rect.left,
                self.desk.desks[i].rect.top,
            )
        });
        order.iter().position(|&i| i == index).unwrap_or(0) as u32
    }

    pub(in crate::app) fn desk_index(&self, hwnd: isize) -> Option<usize> {
        self.desk.desks.iter().position(|d| d.id() == hwnd)
    }

    pub(in crate::app) fn mark_desks_dirty(&mut self) {
        for desk in &mut self.desk.desks {
            desk.dirty = true;
        }
    }

    /// Whether a layer has something to draw now.
    /// Tells each layer where panels of clear glass are over it.
    pub(in crate::app) fn follow_panels(&mut self) {
        for desk in &mut self.desk.desks {
            let under = self
                .screens
                .iter()
                .find(|screen| screen.monitor == desk.monitor)
                .map(crate::screen::Screen::see_through)
                .unwrap_or_default();
            if desk.under_glass != under {
                desk.under_glass = under;
                desk.dirty = true;
            }
        }
    }

    pub(in crate::app) fn desk_wants_frame(&self) -> bool {
        self.desk
            .desks
            .iter()
            .any(|d| (d.dirty || d.tick) && (!d.covered || d.raised()))
    }

    /// Learns which layers windows cover. Seen again, the musical wallpaper
    /// goes on with the word being sung now.
    pub(in crate::app) fn look_for_cover(&mut self) {
        let mut changed = false;
        for desk in &mut self.desk.desks {
            changed |= desk.check_covered();
        }
        if changed && self.music_wall() {
            self.sync_lyrics();
        }
    }

    /// Once a second: what changes with time redraws, the load is sampled
    /// for a system widget, and layers learn whether windows cover them.
    pub(in crate::app) fn desk_second(&mut self, clock_minute_changed: bool) {
        if self.desk.desks.is_empty() {
            return;
        }
        // Explorer, restarted, shows its icons again.
        crate::desktop::hide_windows_icons(self.config.desktop.icons);
        self.look_for_cover();
        // Covered, the fade had no frames to end in.
        if self
            .state
            .wallpaper_before
            .as_ref()
            .is_some_and(|(_, _, since)| since.elapsed() > widgets::WALLPAPER_FADE * 2)
        {
            self.drop_old_wallpaper();
        }
        self.sync_live();
        self.sync_screen_walls();
        self.keep_subject();
        if self.config.desktop.icons && desktop_items::stamp() != self.desk.items_stamp {
            self.request_desk_items();
        }
        // Claude Code's tokens: every half minute while a widget shows them.
        let claude_shown = self
            .config
            .desktop
            .widgets
            .iter()
            .any(|w| w.kind == "claude")
            && self.desk.desks.iter().any(|d| !d.covered || d.raised());
        if claude_shown
            && (self.state.claude.is_none() || self.state.clock.second.is_multiple_of(30))
        {
            self.request_claude();
        }
        let playing = self.state.media.as_ref().is_some_and(|t| t.playing);
        let numbers: Vec<u32> = (0..self.desk.desks.len())
            .map(|i| self.desk_number(i))
            .collect();
        let mut sample = false;
        for (i, desk) in self.desk.desks.iter_mut().enumerate() {
            if desk.covered && !desk.raised() {
                continue;
            }
            let shown = self
                .config
                .desktop
                .widgets
                .iter()
                .filter(|w| w.screen == numbers[i]);
            let mut needs = false;
            for widget in shown {
                needs |= match widget.kind.as_str() {
                    "clock" => widget.shows("seconds") || clock_minute_changed,
                    "music" => playing,
                    "calendar" | "date" => clock_minute_changed,
                    "claude" => clock_minute_changed && self.state.claude_quota.is_some(),
                    "system" => {
                        sample = true;
                        true
                    }
                    _ => false,
                };
            }
            desk.dirty |= needs;
        }
        if sample {
            self.state.usage = self.win.sampler.sample();
        }
    }

    /// Writes the widgets to `shell.json`.
    pub(in crate::app) fn save_desktop(&mut self) {
        let widgets = self.config.desktop.widgets.clone();
        self.save_config(|c| c.desktop.widgets = widgets);
    }
}

/// Opens a desktop item (or a folder, or a settings page) as Explorer
/// would, off the UI thread: some take a moment to start.
pub(in crate::app) fn open_item(id: String) {
    let _ = thread::Builder::new().name("open".into()).spawn(move || {
        let _com = ComApartment::sta();
        desktop_items::open(&id);
    });
}
