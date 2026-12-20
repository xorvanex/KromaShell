use std::time::Instant;

use kromashell_config::widget_min_size;
use kromashell_core::geom::Rect;

use crate::{
    actions::{Action, Desk},
    app::App,
    desktop::{Drag, Grab},
    modules::widgets::{self, GRID},
    screen::BarDrop,
    ui::HitKind,
};

impl App {
    fn desk_action_at(&self, i: usize, x: f32, y: f32) -> Option<Action> {
        self.desk.desks[i]
            .hits
            .iter()
            .rev()
            .find(|h| h.rect.contains(x, y))
            .and_then(|h| match &h.kind {
                HitKind::Click(action) => Some(action.clone()),
                _ => None,
            })
    }

    pub(in crate::app) fn desk_mouse_move(&mut self, i: usize, x: i32, y: i32) {
        let (lx, ly) = self.desk.desks[i].to_logical(x, y);
        let fence_before = self.desk.desks[i].pointer.and_then(|(px, py)| {
            self.desk.desks[i]
                .fences
                .iter()
                .find(|(_, r)| r.contains(px, py))
                .map(|(key, _)| key.clone())
        });
        let fence_after = self.desk.desks[i]
            .fences
            .iter()
            .find(|(_, r)| r.contains(lx, ly))
            .map(|(key, _)| key.clone());
        if fence_before != fence_after {
            self.desk.desks[i].dirty = true;
        }
        self.desk.desks[i].pointer = Some((lx, ly));
        if self.drag_band(i, (lx, ly)) || self.drag_fence(i, (lx, ly)) {
            return;
        }
        if let Some(drag) = &mut self.desk.icon_drag
            && drag.layer == i
        {
            let (dx, dy) = (lx - drag.from.0, ly - drag.from.1);
            if drag.moved || dx * dx + dy * dy > 36.0 {
                if !drag.moved {
                    drag.since = Some(Instant::now());
                }
                drag.moved = true;
                self.desk.desks[i].dirty = true;
            }
            let held = drag.moved.then(|| (drag.ids.clone(), drag.anchor.clone()));
            // Over the bar or a folder (another window): it lights up where
            // they land, and the item is drawn there.
            let over = held.and_then(|(ids, anchor)| {
                let (n, drop, at) = self.bar_under(i, x, y)?;
                ids.iter()
                    .any(|id| crate::app::lands(drop, id))
                    .then_some((n, drop, (anchor, at)))
            });
            for (n, screen) in self.screens.iter_mut().enumerate() {
                let (drop, ghost) = match &over {
                    Some((s, drop, ghost)) if *s == n => (Some(*drop), Some(ghost.clone())),
                    _ => (None, None),
                };
                if screen.bar_drop != drop || screen.desk_ghost != ghost {
                    screen.bar_drop = drop;
                    screen.desk_ghost = ghost;
                    screen.dirty = true;
                }
            }
            return;
        }
        let Some(mut drag) = self.desk.desks[i].drag else {
            return;
        };
        if matches!(drag.grab, Grab::Wheel(_) | Grab::Shade(..)) {
            return self.pick_colour(i, drag, (lx, ly));
        }
        if !drag.moved {
            let (dx, dy) = (lx - drag.from.0, ly - drag.from.1);
            if dx * dx + dy * dy < 25.0 {
                return;
            }
            drag.moved = true;
            self.desk.desks[i].drag = Some(drag);
            // Pressed on one of the widget's buttons but dragged: it moves
            // the widget, and the button does nothing on release.
            if self.desk.desks[i].pressed.take().is_some() {
                self.desk.desks[i].dirty = true;
            }
        }
        let (bounds, safe) = self.widget_space(&self.desk.desks[i]);
        let Some(widget) = self.config.desktop.widgets.get_mut(drag.widget) else {
            return;
        };
        let (dx, dy) = (lx - drag.from.0, ly - drag.from.1);
        let snap = |v: f32| (v / GRID).round() * GRID;
        match drag.grab {
            Grab::Move => {
                // Never under the bar or the frame, on any edge.
                let x = snap(drag.start.x + dx)
                    .clamp(safe.x, (safe.right() - drag.start.w).max(safe.x));
                let y = snap(drag.start.y + dy)
                    .clamp(safe.y, (safe.bottom() - drag.start.h).max(safe.y));
                widget.x = x / bounds.w;
                widget.y = y / bounds.h;
            }
            Grab::Resize => {
                let (min_w, min_h) = widget_min_size(&widget.kind, &widget.style);
                widget.width =
                    snap(drag.start.w + dx).clamp(min_w, (safe.right() - drag.start.x).max(min_w));
                widget.height =
                    snap(drag.start.h + dy).clamp(min_h, (safe.bottom() - drag.start.y).max(min_h));
            }
            Grab::Date => {
                let x = snap(drag.start.x + dx)
                    .clamp(safe.x, (safe.right() - drag.start.w).max(safe.x));
                let y = snap(drag.start.y + dy)
                    .clamp(safe.y, (safe.bottom() - drag.start.h).max(safe.y));
                widget.date_x = x / bounds.w;
                widget.date_y = y / bounds.h;
            }
            Grab::DateSize => {
                // Its corner stays where it is.
                widget.date_x = drag.start.x / bounds.w;
                widget.date_y = drag.start.y / bounds.h;
                widget.date_size = ((drag.start.h + dy) / 1.5).clamp(10.0, 160.0);
            }
            Grab::Wheel(_) | Grab::Shade(..) => {}
        }
        self.desk.desks[i].dirty = true;
    }

    /// What a press at `at` takes hold of on a widget, or on its date when
    /// `r`, the place pressed, is the date's own.
    fn grab_at(&self, i: usize, widget: usize, r: Rect, at: (f32, f32)) -> Grab {
        let whole = self.desk.desks[i].placed.iter().find(|(n, _)| *n == widget);
        let date = whole.is_some_and(|(_, first)| *first != r);
        let grip = self.desk.editing && widgets::grip(r).contains(at.0, at.1);
        match (date, grip) {
            (false, false) => Grab::Move,
            (false, true) => Grab::Resize,
            (true, false) => Grab::Date,
            (true, true) => Grab::DateSize,
        }
    }

    pub(in crate::app) fn desk_mouse_down(&mut self, i: usize, x: i32, y: i32, right: bool) {
        let (lx, ly) = self.desk.desks[i].to_logical(x, y);
        self.desk.desks[i].pointer = Some((lx, ly));
        if right {
            return;
        }
        // On the inspector's colours: picked from the press on.
        let colour = self.desk.desks[i]
            .hits
            .iter()
            .rev()
            .find(|h| h.rect.contains(lx, ly) && !matches!(h.kind, HitKind::Scroll(_)))
            .and_then(|h| match h.kind {
                HitKind::ColorWheel(widget, value) => Some((widget, Grab::Wheel(value), h.rect)),
                HitKind::ColorShade(widget, hue, sat) => {
                    Some((widget, Grab::Shade(hue, sat), h.rect))
                }
                _ => None,
            });
        if let Some((widget, grab, start)) = colour {
            let drag = Drag {
                widget,
                grab,
                from: (lx, ly),
                start,
                moved: true,
            };
            self.desk.list = None;
            self.desk.desks[i].drag = Some(drag);
            return self.pick_colour(i, drag, (lx, ly));
        }
        if let Some(action) = self.desk_action_at(i, lx, ly) {
            self.desk.desks[i].pressed = Some(action);
            self.desk.desks[i].dirty = true;
            // On a widget, the press may still become a drag that moves it
            // (a click opens the player; dragging the player moves it).
            if !self.desk.editing
                && let Some((widget, r)) = self.desk.desks[i]
                    .placed
                    .iter()
                    .rev()
                    .find(|(_, r)| r.contains(lx, ly))
                    .copied()
            {
                let grab = self.grab_at(i, widget, r, (lx, ly));
                self.desk.desks[i].drag = Some(Drag {
                    widget,
                    grab,
                    from: (lx, ly),
                    start: r,
                    moved: false,
                });
            }
            return;
        }
        if !self.desk.editing {
            // A widget moves by dragging it, without editing the desktop.
            if let Some((widget, r)) = self.desk.desks[i]
                .placed
                .iter()
                .rev()
                .find(|(_, r)| r.contains(lx, ly))
                .copied()
            {
                let grab = self.grab_at(i, widget, r, (lx, ly));
                self.desk.desks[i].drag = Some(Drag {
                    widget,
                    grab,
                    from: (lx, ly),
                    start: r,
                    moved: false,
                });
                return;
            }
            // A box's title or corner comes first, even over an icon.
            if self.press_fence(i, (lx, ly)) {
                return;
            }
            let icon = self.desk.desks[i]
                .icons
                .iter()
                .find(|(_, r)| r.contains(lx, ly))
                .map(|(id, _)| id.clone());
            match icon {
                Some(id) => self.press_icon(i, id, (lx, ly)),
                None => self.press_empty(i, (lx, ly)),
            }
            return;
        }
        let under = self.desk.desks[i]
            .placed
            .iter()
            .rev()
            .find(|(_, r)| r.contains(lx, ly))
            .copied();
        // A press on bare desktop while editing closes the inspector.
        if under.is_none() {
            self.focus_widget(None);
            self.desk.desks[i].dirty = true;
        }
        if let Some((widget, r)) = under {
            self.focus_widget(Some(widget));
            let grab = self.grab_at(i, widget, r, (lx, ly));
            self.desk.desks[i].drag = Some(Drag {
                widget,
                grab,
                from: (lx, ly),
                start: r,
                moved: false,
            });
        }
    }

    /// The screen whose bar (or open folder) is under the point (`x`, `y`)
    /// of desktop layer `i` (its window's pixels), where a drop there lands,
    /// and the point in that screen's logical pixels.
    fn bar_under(&self, i: usize, x: i32, y: i32) -> Option<(usize, BarDrop, (f32, f32))> {
        let rect = self.desk.desks[i].rect;
        let (px, py) = (rect.left + x, rect.top + y);
        let side = self.config.bar.side;
        self.screens.iter().enumerate().find_map(|(n, s)| {
            let inside =
                px >= s.rect.left && px < s.rect.right && py >= s.rect.top && py < s.rect.bottom;
            if !inside {
                return None;
            }
            let (lx, ly) = s.to_logical(px - s.rect.left, py - s.rect.top);
            s.drop_at(lx, ly, side).map(|drop| (n, drop, (lx, ly)))
        })
    }

    pub(in crate::app) fn desk_mouse_up(&mut self, i: usize, x: i32, y: i32, right: bool) {
        let (lx, ly) = self.desk.desks[i].to_logical(x, y);
        let pressed = self.desk.desks[i].pressed.take();
        self.desk.desks[i].dirty = true;
        if let Some(drag) = self.desk.desks[i].drag.take() {
            if drag.moved {
                // (A colour moves nothing, and a date can go anywhere.)
                if matches!(drag.grab, Grab::Move | Grab::Resize) {
                    self.settle_widget(i, drag);
                }
                self.save_desktop();
                return;
            }
            if pressed.is_none() {
                if self.desk.note.is_some() {
                    self.finish_note();
                }
                return;
            }
            // Not moved, on a button: a plain click, handled below.
        }
        if self.desk.band.take().is_some() {
            self.mark_desks_dirty();
            return;
        }
        if self.drop_fence() {
            return;
        }
        if let Some(drag) = self.desk.icon_drag.take() {
            for screen in &mut self.screens {
                if screen.bar_drop.take().is_some() | screen.desk_ghost.take().is_some() {
                    screen.dirty = true;
                }
            }
            // Let go over the bar: pinned (or put in the folder under the
            // pointer), not moved on the desktop.
            if drag.moved
                && let Some((_, drop, _)) = self.bar_under(i, x, y)
            {
                self.drop_on_bar(drop, &drag.ids);
                self.mark_desks_dirty();
                return;
            }
            if drag.moved {
                self.drop_icons(i, &drag, (lx, ly));
            } else {
                self.click_icon(&drag.anchor);
            }
            return;
        }
        if right {
            self.desk_menu(i, lx, ly, x, y);
            return;
        }
        let released = self.desk_action_at(i, lx, ly);
        if let (Some(pressed), Some(released)) = (pressed, released)
            && pressed == released
        {
            self.perform(pressed);
        } else if self.desk.note.is_some() {
            // A click elsewhere ends writing.
            self.finish_note();
        }
    }

    /// Scrolls the box under the pointer on desktop `i` (the wheel's
    /// coordinates are the screen's, not the window's).
    pub(in crate::app) fn desk_scroll(&mut self, i: usize, x: i32, y: i32, delta: i32) {
        let rect = self.desk.desks[i].rect;
        let (lx, ly) = self.desk.desks[i].to_logical(x - rect.left, y - rect.top);
        let Some((key, _)) = self.desk.desks[i]
            .fences
            .iter()
            .find(|(_, r)| r.contains(lx, ly))
            .cloned()
        else {
            return;
        };
        // A notch of the wheel moves a row; the layout clamps the rest.
        let step = -delta as f32 / 120.0 * widgets::icon_cell(self.config.desktop.icon_size_px()).1;
        let offset = self.desk.fence_scroll.entry(key).or_insert(0.0);
        *offset = (*offset + step).max(0.0);
        self.desk.desks[i].dirty = true;
    }

    /// After a widget changed size from the inspector: on the screen it
    /// shows on, moved aside if it now touches another.
    pub(super) fn settle_on_screen(&mut self, index: usize) {
        let Some(screen) = self.config.desktop.widgets.get(index).map(|w| w.screen) else {
            return;
        };
        if let Some(i) = (0..self.desk.desks.len()).find(|&i| self.desk_number(i) == screen) {
            self.settle_after_resize(i, index);
        }
    }

    /// A widget that grew (a new style needs more room) and now touches
    /// another moves to the nearest free place.
    pub(super) fn settle_after_resize(&mut self, i: usize, index: usize) {
        let Some(r) = self.config.desktop.widgets.get(index).map(|w| {
            let (bounds, safe) = self.widget_space(&self.desk.desks[i]);
            widgets::rect_of(w, bounds, safe)
        }) else {
            return;
        };
        self.settle_widget(
            i,
            Drag {
                widget: index,
                grab: Grab::Move,
                from: (0.0, 0.0),
                start: r,
                moved: true,
            },
        );
    }

    /// After a move or resize: a widget that ended up on another moves to
    /// the nearest free place (or, resized, goes back to its size).
    fn settle_widget(&mut self, i: usize, drag: Drag) {
        let (bounds, safe) = self.widget_space(&self.desk.desks[i]);
        let number = self.desk_number(i);
        let others: Vec<Rect> = self
            .config
            .desktop
            .widgets
            .iter()
            .enumerate()
            .filter(|(n, w)| *n != drag.widget && w.screen == number)
            .map(|(_, w)| widgets::rect_of(w, bounds, safe))
            .collect();
        let Some(widget) = self.config.desktop.widgets.get_mut(drag.widget) else {
            return;
        };
        let r = widgets::rect_of(widget, bounds, safe);
        if !widgets::overlaps(r, &others) {
            return;
        }
        match drag.grab {
            Grab::Move => {
                let spot = widgets::free_spot(r, safe, &others).unwrap_or(drag.start);
                widget.x = spot.x / bounds.w;
                widget.y = spot.y / bounds.h;
            }
            Grab::Resize => {
                widget.width = drag.start.w;
                widget.height = drag.start.h;
            }
            _ => {}
        }
        self.desk.desks[i].dirty = true;
    }

    /// The colour under the pointer on the inspector's wheel or slider, on
    /// the widget at once (saved when let go).
    fn pick_colour(&mut self, i: usize, drag: Drag, (x, y): (f32, f32)) {
        use crate::modules::inspector::{shade_colour, wheel_colour};
        let colour = match drag.grab {
            Grab::Wheel(value) => wheel_colour(drag.start, x, y, value),
            Grab::Shade(hue, sat) => shade_colour(drag.start, x, hue, sat),
            _ => return,
        };
        if let Some(w) = self.config.desktop.widgets.get_mut(drag.widget)
            && w.color != colour
        {
            w.color = colour;
            self.desk.desks[i].dirty = true;
        }
    }

    /// Picks the widget the inspector shows, from its top.
    pub(super) fn focus_widget(&mut self, index: Option<usize>) {
        if self.desk.focus != index {
            self.desk.panel_scroll = 0.0;
        }
        self.desk.focus = index;
        self.desk.list = None;
    }

    /// The wheel over the desktop: scrolls a notes widget's strip.
    pub(in crate::app) fn desk_wheel(&mut self, i: usize, x: i32, y: i32, delta: i32) {
        let desk = &self.desk.desks[i];
        // Wheel coordinates are screen coordinates.
        let (lx, ly) = desk.to_logical(x - desk.rect.left, y - desk.rect.top);
        let target = desk
            .hits
            .iter()
            .rev()
            .find(|h| h.rect.contains(lx, ly) && matches!(h.kind, HitKind::Scroll(_)))
            .and_then(|h| match &h.kind {
                HitKind::Scroll(Action::Desk(target)) => Some(target.clone()),
                _ => None,
            });
        // Clamped from where it shows: what can be scrolled may have shrunk.
        let moved = |at: f32, most: i32| {
            let most = most as f32;
            (at.min(most) - delta as f32 / 120.0 * 56.0).clamp(0.0, most)
        };
        match target {
            Some(Desk::ScrollNotes(index, _)) => {
                let step = if delta > 0 { -1 } else { 1 };
                self.perform(Action::Desk(Desk::ScrollNotes(index, step)));
            }
            Some(Desk::ScrollPanel(most)) => {
                // An open list would be left behind.
                self.desk.list = None;
                self.desk.panel_scroll = moved(self.desk.panel_scroll, most);
                self.desk.desks[i].dirty = true;
            }
            Some(Desk::ScrollList(most)) => {
                self.desk.list_scroll = moved(self.desk.list_scroll, most);
                self.desk.desks[i].dirty = true;
            }
            _ => {}
        }
    }
}
