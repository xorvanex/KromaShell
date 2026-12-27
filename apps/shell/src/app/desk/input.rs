use std::time::Instant;

use kromashell_config::widget_min_size;
use kromashell_core::geom::Rect;

use crate::{
    actions::{Action, Desk, Pick},
    app::App,
    desktop::{Drag, Grab},
    modules::{
        music_wall::{Choose, WALL},
        widgets::{self, GRID},
    },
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
        if self.state.brush.is_some() {
            if !self.painting_on(i) {
                return;
            }
            if !self.move_tools(i, (lx, ly)) {
                self.follow_stroke(i, (lx, ly));
            }
            return;
        }
        if self.drag_band(i, (lx, ly)) || self.drag_fence(i, (lx, ly)) {
            return;
        }
        // Over another screen, that one draws what is held.
        let (over, there) = self.over_layer(i, (lx, ly));
        if over != i {
            self.desk.desks[i].pointer = None;
            self.desk.desks[over].pointer = Some(there);
        }
        if let Some(drag) = &mut self.desk.icon_drag
            && drag.layer == i
        {
            if std::mem::replace(&mut drag.over, over) != over {
                for desk in &mut self.desk.desks {
                    desk.dirty = true;
                }
            }
            let (dx, dy) = (lx - drag.from.0, ly - drag.from.1);
            if drag.moved || dx * dx + dy * dy > 36.0 {
                if !drag.moved {
                    drag.since = Some(Instant::now());
                }
                drag.moved = true;
                self.desk.desks[over].dirty = true;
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
            let out = over.is_none();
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
            if out {
                self.carry_out(i, x, y);
            }
            return;
        }
        if let Some(panel) = &mut self.state.wall_panel
            && let Some((dx, dy)) = panel.held
        {
            panel.at = Some((lx - dx, ly - dy));
            self.desk.desks[i].dirty = true;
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
        // A widget moves to the screen the pointer is over.
        let on = if drag.grab == Grab::Move { over } else { i };
        let number = self.desk_number(on);
        let (bounds, safe) = self.widget_space(&self.desk.desks[on]);
        let Some(widget) = self.config.desktop.widgets.get_mut(drag.widget) else {
            return;
        };
        let (dx, dy) = (lx - drag.from.0, ly - drag.from.1);
        let snap = |v: f32| (v / GRID).round() * GRID;
        match drag.grab {
            Grab::Move => {
                let (dx, dy) = (there.0 - drag.from.0, there.1 - drag.from.1);
                if widget.screen != number {
                    widget.screen = number;
                    for desk in &mut self.desk.desks {
                        desk.dirty = true;
                    }
                }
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
            Grab::Minutes => {
                let x = snap(drag.start.x + dx)
                    .clamp(safe.x, (safe.right() - drag.start.w).max(safe.x));
                let y = snap(drag.start.y + dy)
                    .clamp(safe.y, (safe.bottom() - drag.start.h).max(safe.y));
                widget.minutes_x = x / bounds.w;
                widget.minutes_y = y / bounds.h;
            }
            Grab::MinutesSize => {
                // Its corner stays where it is.
                widget.minutes_x = drag.start.x / bounds.w;
                widget.minutes_y = drag.start.y / bounds.h;
                widget.minutes_w =
                    snap(drag.start.w + dx).clamp(60.0, (safe.right() - drag.start.x).max(60.0));
                widget.minutes_h =
                    snap(drag.start.h + dy).clamp(40.0, (safe.bottom() - drag.start.y).max(40.0));
            }
            Grab::Wheel(_) | Grab::Shade(..) => {}
        }
        self.desk.desks[on].dirty = true;
    }

    /// What a press at `at` takes hold of on a widget, or on a clock's
    /// minutes when `r`, the place pressed, is theirs.
    fn grab_at(&self, i: usize, widget: usize, r: Rect, at: (f32, f32)) -> Grab {
        let whole = self.desk.desks[i].placed.iter().find(|(n, _)| *n == widget);
        let minutes = whole.is_some_and(|(_, first)| *first != r);
        let grip = self.desk.editing && widgets::grip(r).contains(at.0, at.1);
        match (minutes, grip) {
            (false, false) => Grab::Move,
            (false, true) => Grab::Resize,
            (true, false) => Grab::Minutes,
            (true, true) => Grab::MinutesSize,
        }
    }

    pub(in crate::app) fn desk_mouse_down(&mut self, i: usize, x: i32, y: i32, right: bool) {
        let (lx, ly) = self.desk.desks[i].to_logical(x, y);
        self.desk.desks[i].pointer = Some((lx, ly));
        if right {
            return;
        }
        if self.state.brush.is_some() {
            // Only over the picture it paints on.
            if !self.painting_on(i) {
                return;
            }
            self.desk.desks[i].dirty = true;
            match self.desk_action_at(i, lx, ly) {
                None => self.start_stroke(i, (lx, ly)),
                Some(Action::Desk(Desk::Pick(Pick::Hold))) => self.hold_tools(i, (lx, ly)),
                pressed => self.desk.desks[i].pressed = pressed,
            }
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
        // The panel of the musical wallpaper's colours: a press between its
        // buttons takes hold of it, and nothing under it is pressed.
        if let Some(action @ Action::Desk(Desk::Wall(_))) = self.desk_action_at(i, lx, ly) {
            if action == Action::Desk(Desk::Wall(Choose::Hold)) {
                let hold =
                    |h: &&crate::ui::Hit| matches!(&h.kind, HitKind::Click(a) if *a == action);
                let at = self.desk.desks[i].hits.iter().find(hold).map(|h| h.rect);
                if let (Some(panel), Some(r)) = (&mut self.state.wall_panel, at) {
                    panel.held = Some((lx - r.x, ly - r.y));
                }
            } else {
                self.desk.desks[i].pressed = Some(action);
            }
            self.desk.desks[i].dirty = true;
            return;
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
        if self.state.brush.is_some() && (self.drop_tools() || self.end_stroke() || right) {
            return;
        }
        if let Some(panel) = &mut self.state.wall_panel
            && panel.held.take().is_some()
        {
            return;
        }
        if let Some(drag) = self.desk.desks[i].drag.take() {
            if self.desk.editing && self.desk.focus.is_some() && self.desk.note.is_none() {
                self.take_desk_keys();
            }
            if drag.moved {
                // (A colour moves nothing, and minutes can go anywhere.)
                if matches!(drag.grab, Grab::Move | Grab::Resize) {
                    let screen = self.config.desktop.widgets.get(drag.widget);
                    let on = screen.and_then(|w| self.desk_of(w.screen)).unwrap_or(i);
                    self.settle_widget(on, drag);
                    self.desk.desks[on].dirty = true;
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
            if !self.desk.selected.is_empty() {
                self.take_desk_keys();
            }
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
            if drag.moved {
                self.let_go(i, &drag, (x, y));
            } else {
                self.click_icon(&drag.anchor);
                self.take_desk_keys();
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

    /// Drops dragged items at (`x`, `y`) of layer `i`'s window. Over the bar
    /// they are pinned (or put in the folder under the pointer), not moved on
    /// the desktop.
    pub(in crate::app) fn let_go(
        &mut self,
        i: usize,
        drag: &crate::app::desk_icons::IconDrag,
        (x, y): (i32, i32),
    ) {
        if let Some((_, drop, _)) = self.bar_under(i, x, y) {
            self.drop_on_bar(drop, &drag.ids);
            self.mark_desks_dirty();
        } else {
            let (on, at) = self.over_layer(i, self.desk.desks[i].to_logical(x, y));
            self.drop_icons(on, drag, at);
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
        if self.config.desktop.overlap || !widgets::overlaps(r, &others) {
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
        if drag.widget >= WALL {
            let number = self.desk_number(i);
            self.own_wall_colours(number);
            let chosen = self.config.desktop.music_look(number);
            let (left, right) = if drag.widget == WALL {
                (colour, chosen.right.to_string())
            } else {
                (chosen.left.to_string(), colour)
            };
            let desktop = &mut self.config.desktop;
            desktop.set_music_look(number, "own", &left, &right);
            return self.mark_desks_dirty();
        }
        if let Some(now) = super::actions::colour_of(&mut self.config.desktop.widgets, drag.widget)
            && *now != colour
        {
            *now = colour;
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
        if !self.painting_on(i) && self.state.brush.is_some() {
            return;
        }
        if let Some(brush) = &mut self.state.brush {
            brush.resize(if delta > 0 { 1 } else { -1 });
            self.desk.desks[i].dirty = true;
            return;
        }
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
