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
                over: i,
                moved: false,
                since: None,
            });
        }
    }

    /// Gives the keyboard to the desktop, for the keys that act on what is
    /// selected on it.
    pub(in crate::app) fn take_desk_keys(&mut self) {
        if self.desk.desk_keys.is_none() {
            match DeskKeys::new() {
                Ok(keys) => self.desk.desk_keys = Some(keys),
                Err(error) => {
                    kromashell_shell::log::line(&format!("desktop keys: {error}"));
                    return;
                }
            }
        }
        if let Some(keys) = self.desk.desk_keys.as_ref().filter(|keys| !keys.in_front()) {
            crate::app::take_focus(keys.0);
        }
    }

    /// A key while the desktop has the keyboard: Delete sends the selected
    /// items to the Recycle Bin, or removes the widget being edited. `true`
    /// if it was for the desktop. While the wallpaper's front is painted,
    /// Escape ends it and Ctrl+Z undoes a stroke.
    pub(in crate::app) fn desk_key(&mut self, vk: u16, ctrl: bool) -> bool {
        if !self.desk.desk_keys.as_ref().is_some_and(DeskKeys::in_front) {
            return false;
        }
        if self.state.wall_panel.is_some() && vk == VK_ESCAPE.0 {
            self.choose_wall(crate::modules::music_wall::Choose::Done);
            return true;
        }
        if self.state.brush.is_some() {
            let pick = match vk {
                _ if vk == VK_ESCAPE.0 => Pick::Done,
                _ if vk == VK_Z.0 && ctrl => Pick::Undo,
                _ => return false,
            };
            self.perform(Action::Desk(Desk::Pick(pick)));
            return true;
        }
        if vk != VK_DELETE.0 {
            return false;
        }
        if self.desk.editing {
            if let Some(widget) = self.desk.focus {
                self.perform(Action::Desk(Desk::Remove(widget)));
            }
        } else {
            let ids = self.desk.selected.clone();
            if !self.files_of(&ids).is_empty() {
                self.put_into(&ids, DropInto::Bin);
            }
        }
        true
    }

    /// Dragged items over an application's window: from here on Windows
    /// drags their files, so that program can take them.
    pub(in crate::app) fn carry_out(&mut self, i: usize, x: i32, y: i32) {
        let rect = self.desk.desks[i].rect;
        let point = POINT {
            x: rect.left + x,
            y: rect.top + y,
        };
        let Some(ids) = self
            .desk
            .icon_drag
            .as_ref()
            .filter(|drag| drag.moved)
            .map(|drag| drag.ids.clone())
        else {
            return;
        };
        if !crate::app::belongs_to_an_app(point) {
            return;
        }
        let files = self.files_of(&ids);
        if files.is_empty() {
            return;
        }
        // Windows keeps the button's release for itself.
        self.desk.desks[i].pressed = None;
        self.desk.carried_out = self.desk.icon_drag.take();
        self.drag_out = Some(files);
        crate::dragdrop::set_own_items(true);
        self.mark_desks_dirty();
    }

    /// Items carried over a program but let go back on the desktop or the
    /// bar: dropped there as if they had never left.
    pub(in crate::app) fn bring_back(&mut self, drag: &IconDrag) {
        let mut point = POINT::default();
        // SAFETY: Out-pointer is a valid local.
        if unsafe { GetCursorPos(&raw mut point) }.is_err() || crate::app::belongs_to_an_app(point)
        {
            return;
        }
        let under = self.layer_at((point.x, point.y));
        if let Some(i) = under {
            let r = self.desk.desks[i].rect;
            self.let_go(i, drag, (point.x - r.left, point.y - r.top));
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
    pub(super) fn under(
        &self,
        i: usize,
        ids: &[String],
        at: (f32, f32),
    ) -> Option<(Rect, DropInto)> {
        let (id, r) = self.desk.desks[i]
            .icons
            .iter()
            .find(|(id, r)| r.contains(at.0, at.1) && !ids.contains(id))?;
        let item = self.desk.items.iter().find(|item| item.id == *id)?;
        if self.files_of(ids).is_empty() {
            return None;
        }
        if item.id == desktop_items::RECYCLE_BIN {
            return Some((*r, DropInto::Bin));
        }
        if item.kind != desktop_items::Kind::Folder {
            return None;
        }
        // A shortcut to a folder leads to it.
        let folder = if item.target.is_empty() {
            item.path.clone()?
        } else {
            PathBuf::from(&item.target)
        };
        Some((*r, DropInto::Folder(folder)))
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

    /// Moves the dragged items into a folder or the bin, off the UI thread:
    /// Windows may ask something, or take its time.
    fn put_into(&mut self, ids: &[String], place: DropInto) {
        let files = self.files_of(ids);
        self.desk.selected.clear();
        self.mark_desks_dirty();
        let _ = std::thread::Builder::new()
            .name("move-files".into())
            .spawn(move || {
                // SAFETY: COM for this worker thread only.
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                match place {
                    DropInto::Folder(folder) => desktop_items::move_into(&files, &folder),
                    DropInto::Bin => desktop_items::recycle(&files),
                };
            });
    }

    /// Opens the launcher's field with the item's name in it, to change it.
    fn ask_icon_name(&mut self, id: &str) {
        let item = self.desk.items.iter().find(|item| item.id == id);
        // The Recycle Bin is no file, and without the launcher there is
        // nowhere to type.
        let Some(name) = item
            .filter(|item| item.path.is_some() && self.config.launcher.enabled)
            .map(|item| item.name.clone())
        else {
            return desktop_items::properties(id);
        };
        self.open_launcher_at(&format!("rename {name}"));
        self.launcher.renaming = Some((id.to_string(), name));
        self.refresh_launcher();
    }

    /// Renames the item asked for; `false` if the name is taken. Its place
    /// and its category go with it.
    pub(in crate::app) fn rename_icon(&mut self, typed: &str) -> bool {
        let Some((id, shown)) = self.launcher.renaming.clone() else {
            return true;
        };
        let to = desktop_items::renamed(Path::new(&id), &shown, typed);
        let new = to.to_string_lossy().to_string();
        if new == id {
            return true;
        }
        let (old_key, new_key) = (id.to_lowercase(), new.to_lowercase());
        if old_key != new_key && to.exists() {
            self.tell(
                crate::modules::notice::Kind::Failed,
                word("rename_taken"),
                typed,
            );
            return false;
        }
        let desktop = &mut self.config.desktop;
        if let Some(cell) = desktop.icon_cells.get(&old_key).copied() {
            desktop.icon_cells.insert(new_key.clone(), cell);
            if let Some(screen) = desktop.icon_screens.remove(&old_key) {
                desktop.icon_screens.insert(new_key.clone(), screen);
            }
            self.save_icon_cells();
        }
        if let Some(category) = self.config.desktop.icon_categories.get(&old_key).cloned() {
            self.save_config(|c| {
                c.desktop.icon_categories.insert(new_key, category);
            });
        }
        self.desk.selected.clear();
        let _ = std::thread::Builder::new()
            .name("rename-file".into())
            .spawn(move || {
                // SAFETY: COM for this worker thread only.
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                desktop_items::rename(Path::new(&id), &to);
            });
        true
    }

    /// Drops the dragged items: in a folder or the bin, they go into it; in a category box, they take its category;
    /// placed freely, they keep their arrangement around the item grabbed.
    pub(in crate::app) fn drop_icons(&mut self, i: usize, drag: &IconDrag, at: (f32, f32)) {
        if let Some((_, place)) = self.under(i, &drag.ids, at) {
            return self.put_into(&drag.ids, place);
        }
        if self.grouped() {
            if let Some(key) = self.fence_at(i, at) {
                self.set_category(&drag.ids, Some(&key));
            }
            return;
        }
        let grid = self.grid(&self.desk.desks[i], self.desk_number(i));
        let wanted = self.wanted_cells(drag, &grid, at);
        self.put_icons(i, &grid, wanted);
    }

    fn fence_at(&self, i: usize, at: (f32, f32)) -> Option<String> {
        self.desk.desks[i]
            .fences
            .iter()
            .find(|(_, r)| r.contains(at.0, at.1))
            .map(|(key, _)| key.clone())
    }

    /// Puts items on layer `i`, each at the cell wanted or the free one
    /// nearest. The ones already there keep theirs.
    fn put_icons(&mut self, i: usize, grid: &Grid, wanted: Vec<(String, (i64, i64))>) {
        let number = self.desk_number(i);
        let moving: Vec<String> = wanted.iter().map(|(id, _)| id.clone()).collect();
        let mut free = self.free_cells(i, grid, &moving);
        for (id, r) in self.desk.desks[i].icons.clone() {
            // One whose own screen is away is only a guest here.
            let key = id.to_lowercase();
            let home = self.config.desktop.icon_screens.get(&key).copied();
            let guest =
                self.config.desktop.icon_cells.contains_key(&key) && home.unwrap_or(0) != number;
            if !guest && !moving.contains(&id) {
                self.keep_cell(&id, number, cell_of_rect(grid.work, grid.cell, &r));
            }
        }
        for (id, cell) in wanted {
            let spot = widgets::nearest_free((cell.0 as u32, cell.1 as u32), grid.rows, &free);
            if let Some((c, r)) = spot {
                let cell = (i64::from(c), i64::from(r));
                free[grid.index(cell)] = false;
                self.keep_cell(&id, number, cell);
            }
        }
        self.save_icon_cells();
        self.mark_desks_dirty();
    }

    /// Notes the place of an item, to be saved.
    pub(in crate::app) fn keep_cell(&mut self, id: &str, screen: u32, (c, r): (i64, i64)) {
        let key = id.to_lowercase();
        let desktop = &mut self.config.desktop;
        if screen == 0 {
            desktop.icon_screens.remove(&key);
        } else {
            desktop.icon_screens.insert(key.clone(), screen);
        }
        desktop.icon_cells.insert(key, [c as u32, r as u32]);
    }

    /// Takes items to screen `number`, to its first free cells (or, grouped,
    /// their box).
    fn send_icons(&mut self, ids: &[String], number: u32) {
        let Some(i) = self.desk_of(number) else {
            return;
        };
        let grid = self.grid(&self.desk.desks[i], number);
        self.put_icons(
            i,
            &grid,
            ids.iter().map(|id| (id.clone(), (0, 0))).collect(),
        );
    }

    /// Something of another program over a desktop window, or gone from it.
    pub(in crate::app) fn desk_dragged(&mut self, hwnd: isize, at: Option<(i32, i32)>) {
        let visitor = at.and_then(|(x, y)| {
            let i = self.desk_index(hwnd)?;
            Some((i, self.desk.desks[i].to_logical(x, y)))
        });
        let last = std::mem::replace(&mut self.desk.desk_visitor, visitor);
        for i in [last, visitor].into_iter().flatten().map(|(i, _)| i) {
            if last != visitor
                && let Some(desk) = self.desk.desks.get_mut(i)
            {
                desk.dirty = true;
            }
        }
    }

    /// Files let go on a desktop: Windows is taking them to its folder, and
    /// they show where they were dropped. One that was there already only
    /// changes place.
    pub(in crate::app) fn desk_dropped(&mut self, hwnd: isize, at: (i32, i32), files: &[PathBuf]) {
        let Some(i) = self.desk_index(hwnd) else {
            return;
        };
        let at = self.desk.desks[i].to_logical(at.0, at.1);
        self.expect_items(i, at);
        let here: Vec<String> = self
            .desk
            .items
            .iter()
            .filter(|item| files.iter().any(|f| item.path.as_ref() == Some(f)))
            .map(|item| item.id.clone())
            .collect();
        if !here.is_empty() {
            self.place_new(i, at, here);
        }
    }

    /// What comes to the desktop from now on goes to `at` of layer `i`.
    fn expect_items(&mut self, i: usize, at: (f32, f32)) {
        self.desk.desk_landing = Some(Landing {
            screen: self.desk_number(i),
            at,
            known: self
                .desk
                .items
                .iter()
                .map(|item| item.id.to_lowercase())
                .collect(),
            until: Instant::now() + LANDING,
        });
    }

    fn place_new(&mut self, i: usize, at: (f32, f32), ids: Vec<String>) {
        if self.grouped() {
            if let Some(key) = self.fence_at(i, at) {
                self.set_category(&ids, Some(&key));
            }
            return;
        }
        let grid = self.grid(&self.desk.desks[i], self.desk_number(i));
        let cell = cell_at_point(grid.work, grid.cell, at, grid.cols, grid.rows);
        self.put_icons(i, &grid, ids.into_iter().map(|id| (id, cell)).collect());
    }

    /// The desktop's items were listed again: the new ones that were being
    /// waited for go where they were dropped.
    pub(in crate::app) fn land_items(&mut self) {
        let Some(landing) = self.desk.desk_landing.as_mut() else {
            return;
        };
        let new: Vec<String> = self
            .desk
            .items
            .iter()
            .filter(|item| landing.known.insert(item.id.to_lowercase()))
            .map(|item| item.id.clone())
            .collect();
        let (screen, at) = (landing.screen, landing.at);
        if Instant::now() > landing.until {
            self.desk.desk_landing = None;
            return;
        }
        if !new.is_empty()
            && let Some(i) = self.desk_of(screen)
        {
            self.place_new(i, at, new);
        }
    }

    /// An app from the launcher let go over the desktop, at (`x`, `y`) of
    /// screen window `i`: a shortcut to it is left there.
    pub(in crate::app) fn app_to_desktop(&mut self, i: usize, app_id: &str, (x, y): (i32, i32)) {
        let screen = &self.screens[i];
        let (lx, ly) = screen.to_logical(x, y);
        let point = (screen.rect.left + x, screen.rect.top + y);
        let inside = lx >= 0.0 && ly >= 0.0 && point.0 < screen.rect.right;
        if (inside && screen.owns(lx, ly))
            || crate::app::belongs_to_an_app(POINT {
                x: point.0,
                y: point.1,
            })
        {
            return;
        }
        let Some(over) = self.layer_at(point) else {
            return;
        };
        let r = self.desk.desks[over].rect;
        let at = self.desk.desks[over].to_logical(point.0 - r.left, point.1 - r.top);
        self.expect_items(over, at);
        let name = self.state.apps.iter().find(|app| app.id == app_id);
        let name = name.map_or_else(|| "App".to_string(), |app| app.name.clone());
        let id = app_id.to_string();
        let _ = std::thread::Builder::new()
            .name("desktop-shortcut".into())
            .spawn(move || {
                // SAFETY: COM for this worker thread only.
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                if desktop_items::add_shortcut(&id, &name).is_none() {
                    kromashell_shell::log::line("could not leave a shortcut on the desktop");
                }
            });
    }

    /// Shares what there is among the screens, so that no one has it all:
    /// icons in proportion to each one's room, boxes by what they hold.
    fn spread_out(&mut self) {
        let screens = self.desk.desks.len() as u32;
        if screens < 2 {
            return;
        }
        if self.grouped() {
            let chosen = &self.config.desktop.icon_categories;
            let count = |group: &DeskGroup| {
                let of = |item: &&desktop_items::DesktopItem| desk_group(item, chosen) == *group;
                self.desk.items.iter().filter(of).count()
            };
            let boxes: Vec<(DeskGroup, usize)> = DESK_GROUPS
                .into_iter()
                .map(|group| (group, count(&group)))
                .filter(|(_, count)| *count > 0)
                .collect();
            let each = boxes
                .iter()
                .map(|(_, count)| *count)
                .sum::<usize>()
                .div_ceil(screens as usize)
                .max(1);
            let mut before = 0;
            for (group, count) in boxes {
                let screen = ((before / each) as u32).min(screens - 1);
                before += count;
                let fences = &mut self.config.desktop.fences;
                let setting = fences.entry(group.key().to_string()).or_default();
                if !setting.locked {
                    (setting.x, setting.y, setting.screen) = (-1.0, -1.0, screen);
                }
            }
            self.save_fences();
        } else {
            // In the order they are seen: screen by screen, down the columns.
            let place = |id: &str| {
                let key = id.to_lowercase();
                let cell = self.config.desktop.icon_cells.get(&key);
                (self.icon_screen(id), cell.copied().unwrap_or([u32::MAX; 2]))
            };
            let mut ids: Vec<String> = self.desk.items.iter().map(|x| x.id.clone()).collect();
            ids.sort_by_cached_key(|id| place(id));
            let grids: Vec<Grid> = (0..screens)
                .filter_map(|n| Some(self.grid(&self.desk.desks[self.desk_of(n)?], n)))
                .collect();
            let free: Vec<usize> = grids.iter().map(Grid::free).collect();
            let mut ids = ids.into_iter();
            for (n, (grid, some)) in grids.iter().zip(share(ids.len(), &free)).enumerate() {
                let here: Vec<String> = ids.by_ref().take(some).collect();
                self.fill(grid, n as u32, &here);
            }
            self.save_icon_cells();
        }
        self.mark_desks_dirty();
    }

    /// Puts `ids` in order down the columns of screen `number`.
    fn fill(&mut self, grid: &Grid, number: u32, ids: &[String]) {
        let none = vec![None; ids.len()];
        let cells = widgets::place_icons(grid.cols, grid.rows, &grid.blocked, &none);
        for (id, cell) in ids.iter().zip(cells) {
            match cell {
                Some((c, r)) => self.keep_cell(id, number, (i64::from(c), i64::from(r))),
                None => {
                    self.config.desktop.icon_cells.remove(&id.to_lowercase());
                }
            }
        }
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
        // Each screen keeps its own.
        self.config.desktop.icon_cells.clear();
        for i in 0..self.desk.desks.len() {
            let number = self.desk_number(i);
            let grid = self.grid(&self.desk.desks[i], number);
            let ids: Vec<String> = order
                .iter()
                .map(|&n| self.desk.items[n].id.clone())
                .filter(|id| self.icon_screen(id) == number)
                .collect();
            self.fill(&grid, number, &ids);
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
        let mut entries = vec![
            Entry::Check(700, word("arrange_free").into(), !self.grouped()),
            Entry::Check(701, word("arrange_categories").into(), self.grouped()),
            Entry::Separator,
            Entry::Icon(702, word("sort_name").into(), crate::icons::SORT_BY_ALPHA),
            Entry::Icon(703, word("sort_type").into(), crate::icons::APPS),
        ];
        if self.desk.desks.len() > 1 {
            entries.extend([
                Entry::Separator,
                Entry::Icon(704, word("spread_out").into(), crate::icons::APPS),
                Entry::Check(705, word("spread_auto").into(), self.config.desktop.spread),
            ]);
        }
        Entry::SubIcon(
            word("organize").into(),
            crate::icons::SORT_BY_ALPHA,
            entries,
        )
    }

    /// "Move to screen": the other screens, from id `first` on.
    pub(super) fn screens_entry(&self, first: u32, now: u32) -> Option<Entry> {
        let screens: Vec<Entry> = (0..self.desk.desks.len() as u32)
            .filter(|n| *n != now)
            .map(|n| {
                let name = word("screen_n").replace("{}", &(n + 1).to_string());
                Entry::Icon(first + n, name, crate::icons::WALLPAPER)
            })
            .collect();
        (!screens.is_empty()).then(|| {
            Entry::SubIcon(
                word("move_to_screen").into(),
                crate::icons::WALLPAPER,
                screens,
            )
        })
    }

    /// Runs a choice of the "Organize" submenu; `false` if it was not one.
    pub(in crate::app) fn organize(&mut self, chosen: u32) -> bool {
        match chosen {
            700 => self.set_arrange("free"),
            701 => self.set_arrange("categories"),
            702 => self.sort_icons(false),
            703 => self.sort_icons(true),
            704 => self.spread_out(),
            705 => {
                let on = !self.config.desktop.spread;
                self.config.desktop.spread = on;
                self.save_config(|c| c.desktop.spread = on);
                self.mark_desks_dirty();
            }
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
        if !self.grouped()
            && let Some(screens) = self.screens_entry(SCREENS, self.desk_number(i))
        {
            ours.push(screens);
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
            crate::menu::ShellChoice::Rename => self.ask_icon_name(&ids[0]),
            crate::menu::ShellChoice::Ours(899) => self.set_category(&ids, None),
            crate::menu::ShellChoice::Ours(PIN) => self.pin_path(&ids[0]),
            crate::menu::ShellChoice::Ours(n)
                if (SCREENS..SCREENS + self.desk.desks.len() as u32).contains(&n) =>
            {
                self.send_icons(&ids, n - SCREENS);
            }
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
