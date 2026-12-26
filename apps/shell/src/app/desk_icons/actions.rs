use super::*;

impl App {
    /// A press on an item: picks it (Ctrl adds or removes it) and gets
    /// ready to move the selection.
    pub(in crate::app) fn press_icon(&mut self, i: usize, id: String, at: (f32, f32)) {
        if ctrl_held() {
            if let Some(n) = self.desk.selected.iter().position(|s| *s == id) {
                self.desk.selected.remove(n);
            } else {
                self.desk.selected.push(id.clone());
            }
        } else if !self.desk.selected.contains(&id) {
            self.desk.selected = vec![id.clone()];
        }
        self.mark_desks_dirty();
        if self.desk.selected.contains(&id) {
            self.desk.icon_drag = Some(IconDrag {
                anchor: id,
                ids: self.desk.selected.clone(),
                layer: i,
                from: at,
                moved: false,
                since: None,
            });
        }
    }

    /// A press on bare desktop: clears the selection (unless Ctrl) and
    /// starts a selection rectangle.
    pub(in crate::app) fn press_empty(&mut self, i: usize, at: (f32, f32)) {
        if !ctrl_held() && !self.desk.selected.is_empty() {
            self.desk.selected.clear();
            self.mark_desks_dirty();
        }
        self.desk.band = Some((i, at, at, self.desk.selected.clone()));
    }

    /// The pointer moved while a rectangle is drawn: everything it touches
    /// is selected (with what was selected before, when Ctrl started it).
    pub(in crate::app) fn drag_band(&mut self, i: usize, at: (f32, f32)) -> bool {
        let Some((layer, from, _, before)) = self.desk.band.clone() else {
            return false;
        };
        if layer != i {
            return false;
        }
        self.desk.band = Some((layer, from, at, before.clone()));
        let band = band_rect(from, at);
        let mut chosen = before;
        for (id, r) in &self.desk.desks[i].icons {
            let touches = r.x < band.right()
                && r.right() > band.x
                && r.y < band.bottom()
                && r.bottom() > band.y;
            if touches && !chosen.contains(id) {
                chosen.push(id.clone());
            }
        }
        self.desk.selected = chosen;
        self.desk.desks[i].dirty = true;
        true
    }

    /// The selection rectangle being drawn, if any, on layer `i`.
    pub(in crate::app) fn band_on(&self, i: usize) -> Option<Rect> {
        self.desk
            .band
            .as_ref()
            .filter(|(layer, from, to, _)| {
                *layer == i && (from.0 - to.0).abs() + (from.1 - to.1).abs() > 4.0
            })
            .map(|(_, from, to, _)| band_rect(*from, *to))
    }

    /// A click on an item (no drag): a second one soon after opens it; a
    /// plain click keeps only it selected.
    pub(in crate::app) fn click_icon(&mut self, id: &str) {
        if !ctrl_held() {
            self.desk.selected = vec![id.to_string()];
            self.mark_desks_dirty();
        }
        let now = Instant::now();
        // SAFETY: Reads a system setting.
        let window = std::time::Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }));
        let double = self
            .desk
            .click
            .as_ref()
            .is_some_and(|(at, last)| last == id && now.duration_since(*at) <= window);
        if double {
            self.desk.click = None;
            super::super::desk::open_item(id.to_string());
        } else {
            self.desk.click = Some((now, id.to_string()));
        }
    }

    /// The folder at `at` on layer `i` that the dragged items `ids` can go
    /// into: where it is drawn and its path. Never one of them.
    pub(super) fn folder_under(
        &self,
        i: usize,
        ids: &[String],
        at: (f32, f32),
    ) -> Option<(Rect, PathBuf)> {
        let (id, r) = self.desk.desks[i]
            .icons
            .iter()
            .find(|(id, r)| r.contains(at.0, at.1) && !ids.contains(id))?;
        let item = self.desk.items.iter().find(|item| item.id == *id)?;
        if item.kind != desktop_items::Kind::Folder || self.files_of(ids).is_empty() {
            return None;
        }
        // A shortcut to a folder leads to it.
        let folder = if item.target.is_empty() {
            item.path.clone()?
        } else {
            PathBuf::from(&item.target)
        };
        Some((*r, folder))
    }

    /// The files and folders among these items (the Recycle Bin is none).
    fn files_of(&self, ids: &[String]) -> Vec<PathBuf> {
        self.desk
            .items
            .iter()
            .filter(|item| ids.contains(&item.id))
            .filter_map(|item| item.path.clone())
            .collect()
    }

    /// Moves the dragged items into `folder`, off the UI thread: Windows may
    /// ask something, or take its time.
    fn put_in_folder(&mut self, ids: &[String], folder: PathBuf) {
        let files = self.files_of(ids);
        self.desk.selected.clear();
        self.mark_desks_dirty();
        let _ = std::thread::Builder::new()
            .name("move-files".into())
            .spawn(move || {
                // SAFETY: COM for this worker thread only.
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                desktop_items::move_into(&files, &folder);
            });
    }

    /// Drops the dragged items: in a folder, they go into it; in a category box, they take its category;
    /// placed freely, they keep their arrangement around the item grabbed.
    pub(in crate::app) fn drop_icons(&mut self, i: usize, drag: &IconDrag, at: (f32, f32)) {
        if let Some((_, folder)) = self.folder_under(i, &drag.ids, at) {
            return self.put_in_folder(&drag.ids, folder);
        }
        if self.grouped() {
            let fence = self.desk.desks[i]
                .fences
                .iter()
                .find(|(_, r)| r.contains(at.0, at.1))
                .map(|(key, _)| key.clone());
            if let Some(key) = fence {
                self.set_category(&drag.ids, Some(&key));
            }
            return;
        }
        let work = self.icon_area(&self.desk.desks[i]);
        let cell = widgets::icon_cell(self.config.desktop.icon_size_px());
        let cols = (work.w / cell.0).floor().max(1.0) as u32;
        let rows = (work.h / cell.1).floor().max(1.0) as u32;
        let current: Vec<(String, Rect)> = self.desk.desks[i].icons.clone();
        let Some(anchor) = current
            .iter()
            .find(|(id, _)| *id == drag.anchor)
            .map(|(_, r)| cell_of_rect(work, cell, r))
        else {
            return;
        };
        let target = cell_at_point(work, cell, at, cols, rows);
        let delta = (target.0 - anchor.0, target.1 - anchor.1);
        // What stays put holds its cell; widgets hold theirs.
        let mut free: Vec<bool> = self
            .widget_cells(&self.desk.desks[i], work, cols, rows)
            .iter()
            .map(|b| !b)
            .collect();
        let index = |c: i64, r: i64| (c as u32 * rows + r as u32) as usize;
        for (id, r) in &current {
            if !drag.ids.contains(id) {
                let (c, r) = cell_of_rect(work, cell, r);
                if c < i64::from(cols) && r < i64::from(rows) {
                    free[index(c, r)] = false;
                }
            }
        }
        let mut moving: Vec<(String, (i64, i64))> = current
            .iter()
            .filter(|(id, _)| drag.ids.contains(id))
            .map(|(id, r)| (id.clone(), cell_of_rect(work, cell, r)))
            .collect();
        moving.sort_by_key(|(_, (c, r))| (*c, *r));
        for (id, r) in &current {
            let (c, row) = cell_of_rect(work, cell, r);
            self.config
                .desktop
                .icon_cells
                .insert(id.to_lowercase(), [c as u32, row as u32]);
        }
        for (id, (c, r)) in moving {
            let want = (
                (c + delta.0).clamp(0, i64::from(cols) - 1),
                (r + delta.1).clamp(0, i64::from(rows) - 1),
            );
            let spot = if free[index(want.0, want.1)] {
                Some((want.0 as u32, want.1 as u32))
            } else {
                widgets::nearest_free((want.0 as u32, want.1 as u32), rows, &free)
            };
            if let Some((c, r)) = spot {
                free[(c * rows + r) as usize] = false;
                self.config
                    .desktop
                    .icon_cells
                    .insert(id.to_lowercase(), [c, r]);
            }
        }
        self.save_icon_cells();
        self.mark_desks_dirty();
    }

    /// Gives items a category (`None`: back to the guessed one).
    fn set_category(&mut self, ids: &[String], key: Option<&str>) {
        for id in ids {
            let lower = id.to_lowercase();
            let guessed = self
                .desk
                .items
                .iter()
                .find(|item| item.id == *id)
                .map(|item| desk_group(item, &std::collections::BTreeMap::new()).key());
            match key {
                Some(key) if Some(key) != guessed => {
                    self.config
                        .desktop
                        .icon_categories
                        .insert(lower, key.to_string());
                }
                _ => {
                    self.config.desktop.icon_categories.remove(&lower);
                }
            }
        }
        let chosen = self.config.desktop.icon_categories.clone();
        self.save_config(|c| c.desktop.icon_categories = chosen);
        self.mark_desks_dirty();
    }

    /// Lays every item out again, column by column: by name, or by type
    /// (category, then name).
    fn sort_icons(&mut self, by_type: bool) {
        let mut order: Vec<usize> = (0..self.desk.items.len()).collect();
        if by_type {
            let chosen = self.config.desktop.icon_categories.clone();
            order.sort_by_key(|&n| {
                let item = &self.desk.items[n];
                let group = desk_group(item, &chosen);
                (
                    DESK_GROUPS
                        .iter()
                        .position(|g| *g == group)
                        .unwrap_or(usize::MAX),
                    item.name.to_lowercase(),
                )
            });
        }
        let Some(main) = (0..self.desk.desks.len()).find(|&i| self.desk_number(i) == 0) else {
            return;
        };
        let work = self.icon_area(&self.desk.desks[main]);
        let cell = widgets::icon_cell(self.config.desktop.icon_size_px());
        let cols = (work.w / cell.0).floor().max(1.0) as u32;
        let rows = (work.h / cell.1).floor().max(1.0) as u32;
        let blocked = self.widget_cells(&self.desk.desks[main], work, cols, rows);
        let cells = widgets::place_icons(cols, rows, &blocked, &vec![None; order.len()]);
        self.config.desktop.icon_cells.clear();
        for (slot, &n) in order.iter().enumerate() {
            if let Some((c, r)) = cells[slot] {
                self.config
                    .desktop
                    .icon_cells
                    .insert(self.desk.items[n].id.to_lowercase(), [c, r]);
            }
        }
        self.set_arrange("free");
        self.save_icon_cells();
    }

    fn set_arrange(&mut self, arrange: &str) {
        let arrange = arrange.to_string();
        self.config.desktop.arrange.clone_from(&arrange);
        self.save_config(|c| c.desktop.arrange = arrange);
        self.mark_desks_dirty();
    }

    /// The "Organize" submenu of the desktop's menu (ids 700…).
    pub(in crate::app) fn organize_entry(&self) -> Entry {
        Entry::SubIcon(
            word("organize").into(),
            crate::icons::SORT_BY_ALPHA,
            vec![
                Entry::Check(700, word("arrange_free").into(), !self.grouped()),
                Entry::Check(701, word("arrange_categories").into(), self.grouped()),
                Entry::Separator,
                Entry::Icon(702, word("sort_name").into(), crate::icons::SORT_BY_ALPHA),
                Entry::Icon(703, word("sort_type").into(), crate::icons::APPS),
            ],
        )
    }

    /// Runs a choice of the "Organize" submenu; `false` if it was not one.
    pub(in crate::app) fn organize(&mut self, chosen: u32) -> bool {
        match chosen {
            700 => self.set_arrange("free"),
            701 => self.set_arrange("categories"),
            702 => self.sort_icons(false),
            703 => self.sort_icons(true),
            _ => return false,
        }
        true
    }

    /// The menu of the selected items: Windows' own (Open with, Send to,
    /// Copy, Delete…), with "Move to category" when they are grouped.
    pub(in crate::app) fn icon_menu(&mut self, i: usize, at: (i32, i32)) {
        let ids = self.desk.selected.clone();
        if ids.is_empty() {
            return;
        }
        let mut ours = Vec::new();
        if self.grouped() {
            let mut groups: Vec<Entry> = DESK_GROUPS
                .iter()
                .enumerate()
                .map(|(n, g)| Entry::Icon(800 + n as u32, g.label().into(), g.glyph()))
                .collect();
            groups.push(Entry::Separator);
            groups.push(Entry::Icon(
                899,
                word("guess_category").into(),
                crate::icons::CACHED,
            ));
            ours.push(Entry::SubIcon(
                word("move_to_category").into(),
                crate::icons::FOLDER,
                groups,
            ));
        }
        // A program or shortcut (a game's launcher) can join the bar.
        const PIN: u32 = 700;
        let pinnable = ids.len() == 1 && {
            let lower = ids[0].to_lowercase();
            [".exe", ".lnk", ".url", ".bat", ".cmd"]
                .iter()
                .any(|ext| lower.ends_with(ext))
        };
        if pinnable {
            ours.push(Entry::Icon(
                PIN,
                crate::strings::text().pin_to_bar.into(),
                crate::icons::ADD,
            ));
        }
        let target = if ids.len() == 1 {
            crate::menu::ShellTarget::Item(&ids[0])
        } else {
            crate::menu::ShellTarget::Items(&ids)
        };
        let choice = crate::menu::show_shell(
            self.menu_ctx(),
            self.desk.desks[i].hwnd,
            at.0,
            at.1,
            &target,
            &ours,
            true,
        );
        match choice {
            crate::menu::ShellChoice::Rename => desktop_items::properties(&ids[0]),
            crate::menu::ShellChoice::Ours(899) => self.set_category(&ids, None),
            crate::menu::ShellChoice::Ours(PIN) => self.pin_path(&ids[0]),
            crate::menu::ShellChoice::Ours(n)
                if (800..800 + DESK_GROUPS.len() as u32).contains(&n) =>
            {
                let key = DESK_GROUPS[(n - 800) as usize].key();
                self.set_category(&ids, Some(key));
            }
            _ => {}
        }
        // A copy, delete or rename shows in the folder within a moment.
        self.request_desk_items();
    }
}
