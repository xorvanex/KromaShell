use kromashell_config::{WIDGET_STYLES, Widget, widget_size};
use kromashell_core::geom::Rect;
use windows::Win32::UI::{
    Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_BACK, VK_ESCAPE, VK_RETURN, VK_V},
    WindowsAndMessaging::SetForegroundWindow,
};

use crate::{
    actions::{Action, Desk},
    app::App,
    modules::widgets,
};

impl App {
    pub(in crate::app) fn desk_perform(&mut self, action: Desk) {
        // Any choice closes the open list; scrolling it does not.
        if !matches!(action, Desk::ScrollList(_)) {
            self.desk.list = None;
        }
        match action {
            Desk::OpenList(list, scroll) => {
                self.desk.list = Some(list);
                self.desk.list_scroll = scroll.max(0) as f32;
            }
            // Regions, not orders: see `desk_wheel`.
            Desk::CloseList | Desk::ScrollPanel(_) | Desk::ScrollList(_) => {}
            Desk::ToggleSplit(index) => {
                if let Some(w) = self.config.desktop.widgets.get_mut(index) {
                    w.split = !w.split;
                    self.save_desktop();
                }
            }
            Desk::ToggleDepth(index) => {
                if let Some(w) = self.config.desktop.widgets.get_mut(index) {
                    w.depth = !w.depth;
                    self.save_desktop();
                    // Looked for now, not on the next second.
                    self.keep_subject();
                }
            }
            Desk::DepthByHand(custom, number) => self.depth_by_hand(custom, number),
            Desk::Pick(pick) => self.pick_depth(pick),
            Desk::Wall(choose) => self.choose_wall(choose),
            Desk::Edit(on) => {
                if !self.config.desktop.enabled {
                    return;
                }
                self.finish_note();
                self.desk.editing = on;
                self.desk.focus = None;
                self.state.brush = None;
                let ids = self.desk_ids();
                for desk in &mut self.desk.desks {
                    desk.set_raised(on, &ids);
                    if !on {
                        // The edit frame must be painted away even when
                        // something "covers" the desktop and the usual draw
                        // would skip it: otherwise the toolbar stays on
                        // screen, still answering clicks.
                        desk.covered = false;
                        desk.dirty = true;
                    }
                }
                if on {
                    self.close_keyboard_drawers();
                } else {
                    self.save_desktop();
                }
            }
            Desk::Add(kind, screen) => {
                self.finish_note();
                let writes = kind == "text";
                let style = WIDGET_STYLES
                    .iter()
                    .find(|(k, _)| *k == kind)
                    .and_then(|(_, styles)| styles.first())
                    .copied()
                    .unwrap_or_default();
                let (width, height) = widget_size(&kind, style);
                // New widgets cascade from the middle, so they never stack.
                let n = self
                    .config
                    .desktop
                    .widgets
                    .iter()
                    .filter(|w| w.screen == screen)
                    .count() as f32;
                let offset = (n % 6.0) * 0.03;
                let mut widget = Widget {
                    kind,
                    style: style.to_string(),
                    screen,
                    x: 0.35 + offset,
                    y: 0.25 + offset,
                    width,
                    height,
                    ..Widget::default()
                };
                if writes {
                    // Only its letters, on the wallpaper.
                    widget.background = "none".into();
                }
                // Never on top of another widget.
                if let Some(i) = (0..self.desk.desks.len()).find(|&i| self.desk_number(i) == screen)
                {
                    let (bounds, safe) = self.widget_space(&self.desk.desks[i]);
                    let others: Vec<Rect> = self
                        .config
                        .desktop
                        .widgets
                        .iter()
                        .filter(|w| w.screen == screen)
                        .map(|w| widgets::rect_of(w, bounds, safe))
                        .collect();
                    if let Some(spot) =
                        widgets::free_spot(widgets::rect_of(&widget, bounds, safe), safe, &others)
                    {
                        widget.x = spot.x / bounds.w;
                        widget.y = spot.y / bounds.h;
                    }
                }
                self.config.desktop.widgets.push(widget);
                self.save_desktop();
                if writes {
                    // Nothing in it yet: it is written straight away.
                    let index = self.config.desktop.widgets.len() - 1;
                    if self.desk.editing {
                        self.focus_widget(Some(index));
                    }
                    self.perform(Action::Desk(Desk::WriteNote(index)));
                }
            }
            Desk::Remove(index) => {
                self.finish_note();
                if index < self.config.desktop.widgets.len() {
                    // Its note stays kept: any notes widget can open it.
                    self.keep_note(index);
                    self.state.notes.scroll.clear();
                    self.config.desktop.widgets.remove(index);
                    self.desk.focus = None;
                    self.desk.note = None;
                    self.save_desktop();
                }
            }
            Desk::Select(index) => {
                let len = self.config.desktop.widgets.len();
                self.focus_widget(index.filter(|&i| i < len));
            }
            Desk::SetStyle(index, style) => {
                if let Some(w) = self.config.desktop.widgets.get_mut(index) {
                    wear_style(w, &style);
                    self.settle_on_screen(index);
                    self.save_desktop();
                    self.sync_lyrics();
                }
            }
            Desk::SetColor(index, color) => {
                if let Some(now) = colour_of(&mut self.config.desktop.widgets, index) {
                    *now = color;
                    self.save_desktop();
                }
            }
            Desk::SetBackground(index, background) => {
                if let Some(w) = self.config.desktop.widgets.get_mut(index) {
                    w.background = background;
                    self.save_desktop();
                }
            }
            Desk::SetTilt(index, degrees) => {
                if let Some(w) = self.config.desktop.widgets.get_mut(index) {
                    w.tilt = degrees as f32;
                    self.save_desktop();
                }
            }
            Desk::SetTiltY(index, degrees) => {
                if let Some(w) = self.config.desktop.widgets.get_mut(index) {
                    w.tilt_y = degrees as f32;
                    self.save_desktop();
                }
            }
            Desk::SetFont(index, font) => {
                if let Some(w) = self.config.desktop.widgets.get_mut(index) {
                    w.font = font;
                    self.save_desktop();
                }
            }
            Desk::TogglePart(index, part) => {
                if let Some(w) = self.config.desktop.widgets.get_mut(index) {
                    let on = w.shows(&part);
                    w.set_part(&part, !on);
                    self.save_desktop();
                }
            }
            Desk::SetVisual(index, visual, choice) => {
                if let Some(w) = self.config.desktop.widgets.get_mut(index) {
                    visual.choose(w, choice);
                    self.save_desktop();
                    self.mark_desks_dirty();
                }
            }
            Desk::ResetSize(index) => {
                if let Some(w) = self.config.desktop.widgets.get_mut(index) {
                    let (width, height) = widget_size(&w.kind, &w.style);
                    w.width = width;
                    w.height = height;
                    self.settle_on_screen(index);
                    self.save_desktop();
                }
            }
            Desk::OpenNote(index, id) => {
                self.finish_note();
                self.keep_note(index);
                let Some(text) = self.state.notes.get(id).map(|n| n.text.clone()) else {
                    return;
                };
                if let Some(w) = self.config.desktop.widgets.get_mut(index) {
                    w.note = id;
                    w.text = text;
                }
                self.state.notes.scroll.remove(&index);
                self.save_desktop();
                self.perform(Action::Desk(Desk::WriteNote(index)));
            }
            Desk::NewNote(index) => {
                self.finish_note();
                self.keep_note(index);
                if let Some(w) = self.config.desktop.widgets.get_mut(index) {
                    w.note = 0;
                    w.text.clear();
                }
                self.save_desktop();
                self.perform(Action::Desk(Desk::WriteNote(index)));
            }
            Desk::DeleteNote(id) => {
                self.state.notes.remove(id);
                let mut shown = false;
                for w in &mut self.config.desktop.widgets {
                    if w.kind == "notes" && w.note == id {
                        w.note = 0;
                        w.text.clear();
                        shown = true;
                    }
                }
                if shown {
                    self.save_desktop();
                }
            }
            Desk::ScrollNotes(index, step) => {
                let Some(w) = self.config.desktop.widgets.get(index) else {
                    return;
                };
                let others = self
                    .state
                    .notes
                    .list
                    .iter()
                    .filter(|n| n.id != w.note)
                    .count();
                let reach = (others as f32 * (widgets::NOTE_CHIP + widgets::NOTE_GAP)
                    - (w.width - 80.0))
                    .max(0.0);
                let at = self.state.notes.scroll.entry(index).or_insert(0.0);
                *at = (*at + step as f32 * (widgets::NOTE_CHIP + widgets::NOTE_GAP))
                    .clamp(0.0, reach);
            }
            Desk::NotesFolder => {
                let folder = crate::notes::Notes::folder();
                let _ = std::fs::create_dir_all(&folder);
                let _ = std::process::Command::new(kromashell_shell::system::windows_executable(
                    "explorer.exe",
                ))
                .arg(folder)
                .spawn();
            }
            Desk::WriteNote(index) => {
                if self.desk.note == Some(index) {
                    return;
                }
                self.finish_note();
                let Some(widget) = self.config.desktop.widgets.get(index) else {
                    return;
                };
                let screen = widget.screen;
                let Some(i) = (0..self.desk.desks.len()).find(|&i| self.desk_number(i) == screen)
                else {
                    return;
                };
                self.desk.note = Some(index);
                let desk = &mut self.desk.desks[i];
                desk.set_activatable(true);
                // SAFETY: Takes the keyboard for our own window.
                unsafe {
                    let _ = SetForegroundWindow(desk.hwnd);
                }
            }
        }
        self.mark_desks_dirty();
    }

    /// Ends writing a note and keeps what was written.
    pub(in crate::app) fn finish_note(&mut self) {
        let Some(index) = self.desk.note.take() else {
            return;
        };
        self.keep_note(index);
        for desk in &mut self.desk.desks {
            desk.set_activatable(false);
        }
        self.save_desktop();
        self.mark_desks_dirty();
    }

    /// A key while a note is being written; `true` if the note took it.
    pub(in crate::app) fn note_key(&mut self, vk: u16, ctrl: bool) -> bool {
        let Some(index) = self.desk.note else {
            return false;
        };
        let vk = VIRTUAL_KEY(vk);
        let Some(widget) = self.config.desktop.widgets.get_mut(index) else {
            self.desk.note = None;
            return false;
        };
        // How many more fit: a note takes whatever is pasted.
        let room = if widget.kind == "text" {
            crate::modules::text::MOST.saturating_sub(widget.text.chars().count())
        } else {
            usize::MAX
        };
        match vk {
            VK_ESCAPE => {
                self.finish_note();
                return true;
            }
            VK_BACK => {
                if ctrl {
                    // A whole word, as text boxes do.
                    let trimmed = widget.text.trim_end().len();
                    let cut = widget.text[..trimmed]
                        .rfind(char::is_whitespace)
                        .map_or(0, |at| at + 1);
                    widget.text.truncate(cut);
                } else {
                    widget.text.pop();
                }
            }
            VK_RETURN if room > 0 => widget.text.push('\n'),
            VK_V if ctrl => {
                if let Some(pasted) = crate::app::clipboard_text(self.control) {
                    let pasted = pasted.replace("\r\n", "\n");
                    widget.text.extend(pasted.chars().take(room));
                }
            }
            _ => return true,
        }
        self.keep_note(index);
        self.mark_desks_dirty();
        true
    }

    /// A typed character while a note is being written.
    pub(in crate::app) fn note_char(&mut self, c: char) -> bool {
        let Some(index) = self.desk.note else {
            return false;
        };
        if c.is_control() {
            return true;
        }
        if let Some(widget) = self.config.desktop.widgets.get_mut(index)
            && widget.text.chars().count() < most_letters(widget)
        {
            widget.text.push(c);
        }
        self.keep_note(index);
        self.mark_desks_dirty();
        true
    }

    /// Keeps notes widget `index`'s text in the notes store (saved at once,
    /// so nothing written is lost), giving a new note its identity.
    pub(in crate::app) fn keep_note(&mut self, index: usize) {
        if let Some(w) = self.config.desktop.widgets.get_mut(index)
            && w.kind == "notes"
        {
            w.note = self.state.notes.keep(w.note, &w.text);
        }
    }

    /// Puts every notes widget's text in the notes store (at start: older
    /// widgets had their note only in themselves).
    pub(in crate::app) fn adopt_notes(&mut self) {
        let mut changed = false;
        for w in &mut self.config.desktop.widgets {
            if w.kind == "notes" {
                let id = self.state.notes.keep(w.note, &w.text);
                changed |= id != w.note;
                w.note = id;
            }
        }
        if changed {
            self.save_desktop();
        }
    }
}

/// The most letters that can be written in `widget`.
fn most_letters(widget: &Widget) -> usize {
    if widget.kind == "text" {
        crate::modules::text::MOST
    } else {
        4000
    }
}

/// Gives `widget` this style, at the size it is designed at; a text, whose
/// styles are all the same letters, stays as large as the user made it.
pub(super) fn wear_style(widget: &mut Widget, style: &str) {
    if widget.kind != "text" {
        (widget.width, widget.height) = widget_size(&widget.kind, style);
    }
    widget.style = style.to_string();
}

/// The colour the inspector's controls numbered `index` choose: a widget's,
/// or its second one.
pub(super) fn colour_of(widgets: &mut [Widget], index: usize) -> Option<&mut String> {
    use crate::modules::inspector::SECOND;
    if index >= SECOND {
        widgets.get_mut(index - SECOND).map(|w| &mut w.color2)
    } else {
        widgets.get_mut(index).map(|w| &mut w.color)
    }
}
