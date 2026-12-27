use super::*;

impl App {
    /// The boxes and items of screen `number`: its own, and those that do
    /// not fit on the ones before it.
    pub(super) fn fence_layout(
        &self,
        number: u32,
        selected: &dyn Fn(&str) -> bool,
    ) -> (Vec<DeskIcon>, Vec<Fence>) {
        let mut carried: Vec<&str> = Vec::new();
        for screen in 0..=number {
            let Some(desk) = self.desk_of(screen).map(|n| &self.desk.desks[n]) else {
                continue;
            };
            let groups: Vec<DeskGroup> = DESK_GROUPS
                .into_iter()
                .filter(|group| {
                    let saved = self.config.desktop.fences.get(group.key());
                    let home = self.here(saved.map_or(0, |f| f.screen));
                    home == screen || carried.contains(&group.key())
                })
                .collect();
            let another = (screen as usize) + 1 < self.desk.desks.len();
            let layout = self.fences_on(desk, screen, groups, &carried, another, selected);
            if screen == number {
                return (layout.0, layout.1);
            }
            carried = layout.2;
        }
        (Vec::new(), Vec::new())
    }

    /// Items grouped in a glass box per category, the boxes flowing down
    /// and across the screen around the widgets. With `another` screen after
    /// this one, also the boxes that go on to it. The `carried` ones come
    /// from the screen before: the place they had is not of this one.
    fn fences_on(
        &self,
        desk: &DesktopLayer,
        number: u32,
        shown: Vec<DeskGroup>,
        carried: &[&str],
        another: bool,
        selected: &dyn Fn(&str) -> bool,
    ) -> (Vec<DeskIcon>, Vec<Fence>, Vec<&'static str>) {
        let work = self.icon_area(desk);
        let size = self.config.desktop.icon_size_px();
        let scale = widgets::icon_scale(size);
        let category_scale = widgets::category_scale(size);
        let cell = widgets::icon_cell(size);
        let fence_head = FENCE_HEAD * category_scale;
        let fence_pad = FENCE_PAD * category_scale;
        let fence_gap = FENCE_GAP * category_scale;
        let (bounds, safe) = self.widget_space(desk);
        let mut taken: Vec<Rect> = self
            .config
            .desktop
            .widgets
            .iter()
            .filter(|w| w.screen == number)
            .map(|w| widgets::rect_of(w, bounds, safe))
            .collect();
        // Each group's members and box size.
        struct Group<'a> {
            group: DeskGroup,
            members: Vec<&'a desktop_items::DesktopItem>,
            cols: u32,
            /// How many rows show.
            rows: u32,
            size: (f32, f32),
            setting: FenceSetting,
            /// Drawn as its title only this frame.
            rolled: bool,
        }
        let mut groups: Vec<Group> = shown
            .into_iter()
            .filter_map(|group| {
                let members: Vec<_> = self
                    .desk
                    .items
                    .iter()
                    .filter(|item| desk_group(item, &self.config.desktop.icon_categories) == group)
                    .collect();
                if members.is_empty() {
                    return None;
                }
                let mut setting = self
                    .config
                    .desktop
                    .fences
                    .get(group.key())
                    .cloned()
                    .unwrap_or_default();
                if carried.contains(&group.key()) {
                    (setting.x, setting.y) = (-1.0, -1.0);
                }
                let n = members.len();
                let cols = if setting.columns > 0 {
                    setting.columns.max(1)
                } else {
                    (match n {
                        1..=2 => n,
                        3..=6 => 2,
                        _ => 3,
                    }) as u32
                };
                let rows = n.div_ceil(cols as usize) as u32;
                let w = (cols as f32 * cell.0 + fence_pad * 2.0)
                    .max(150.0 * scale)
                    .max(120.0);
                // A box that auto-hides rolls up unless the pointer is over
                // it (its place in the last frame decides that).
                let hovered = desk.pointer.is_some_and(|(px, py)| {
                    desk.fences
                        .iter()
                        .any(|(key, r)| key == group.key() && r.contains(px, py))
                });
                let rolled = setting.collapsed || (setting.auto_hide && !hovered);
                // A full box stops at the screen and scrolls: the wheel over
                // it moves its rows.
                let max_h = (work.h - fence_pad * 2.0).max(fence_head + cell.1);
                // The user can stop a box at any number of rows (even with
                // room to spare): 0 fits the content.
                let shown_rows = if setting.rows > 0 { setting.rows } else { rows };
                let h = if rolled {
                    fence_head
                } else {
                    (fence_head + shown_rows as f32 * cell.1 + fence_pad).min(max_h)
                };
                Some(Group {
                    group,
                    members,
                    cols,
                    rows: if rolled { 0 } else { shown_rows },
                    size: (w, h),
                    setting,
                    rolled,
                })
            })
            .collect();
        let mut rects: Vec<Option<Rect>> = vec![None; groups.len()];
        // Boxes the user placed keep their place (moved aside only if a
        // widget now sits there).
        for (n, g) in groups.iter().enumerate() {
            if g.setting.x < 0.0 || g.setting.y < 0.0 {
                continue;
            }
            let want = Rect::new(
                g.setting.x * bounds.w,
                g.setting.y * bounds.h,
                g.size.0,
                g.size.1,
            );
            let rect = widgets::free_spot(want, work, &taken).unwrap_or(want);
            taken.push(rect);
            rects[n] = Some(rect);
        }
        // The others flow down and across the screen around everything: up to
        // its middle when the next one is to take some of them.
        let right = if another && self.config.desktop.spread {
            work.x + work.w / 2.0
        } else {
            work.right()
        };
        let mut left_over = Vec::new();
        let (mut x, mut y, mut column_w) = (work.x + fence_pad, work.y + fence_pad, 0.0_f32);
        for (n, g) in groups.iter_mut().enumerate() {
            if rects[n].is_some() {
                continue;
            }
            let (w, h) = g.size;
            let mut spot = None;
            for _ in 0..400 {
                if y + h > work.bottom() - fence_pad && y > work.y + fence_pad {
                    x += column_w.max(w) + fence_gap;
                    y = work.y + fence_pad;
                    column_w = 0.0;
                }
                if x + w > right {
                    break;
                }
                let candidate = Rect::new(x, y, w, h);
                if widgets::overlaps(candidate, &taken) {
                    y += widgets::GRID * 2.0 * scale;
                    continue;
                }
                spot = Some(candidate);
                break;
            }
            if spot.is_none() && another {
                left_over.push(g.group.key());
                continue;
            }
            // The last screen is full that way: any gap will do, with fewer
            // rows if it has to be (the box scrolls), and never on another.
            let rect = spot
                .or_else(|| {
                    let corner = (work.x + fence_pad, work.y + fence_pad);
                    std::iter::once(h)
                        .chain(
                            (1..g.rows)
                                .rev()
                                .map(|rows| fence_head + rows as f32 * cell.1 + fence_pad)
                                .filter(|less| *less < h),
                        )
                        .find_map(|h| {
                            let want = Rect::new(corner.0, corner.1, w, h);
                            widgets::free_spot(want, work, &taken)
                        })
                })
                .unwrap_or_else(|| Rect::new(x.min(work.right() - w), y, w, h));
            g.size.1 = rect.h;
            y = rect.bottom() + fence_gap;
            column_w = column_w.max(w);
            taken.push(rect);
            rects[n] = Some(rect);
        }
        let mut icons = Vec::new();
        let mut fences = Vec::new();
        for (g, rect) in groups.iter().zip(rects) {
            let Some(rect) = rect else { continue };
            if !g.rolled {
                let view = Rect::new(
                    rect.x,
                    rect.y + fence_head,
                    rect.w,
                    (rect.h - fence_head - fence_pad).max(0.0),
                );
                let content = g.members.len().div_ceil(g.cols as usize) as f32 * cell.1;
                let offset = self
                    .desk
                    .fence_scroll
                    .get(g.group.key())
                    .copied()
                    .unwrap_or(0.0)
                    .min((content - view.h).max(0.0));
                for (k, item) in g.members.iter().enumerate() {
                    let (c, r) = (k as u32 % g.cols, k as u32 / g.cols);
                    let icon = Rect::new(
                        rect.x + fence_pad + c as f32 * cell.0,
                        rect.y + fence_head + r as f32 * cell.1 - offset,
                        cell.0,
                        cell.1,
                    );
                    // Only rows fully inside the box are drawn (and
                    // clickable): a half row would stick out of it.
                    if icon.y < view.y || icon.bottom() > view.bottom() {
                        continue;
                    }
                    icons.push(DeskIcon {
                        id: item.id.clone(),
                        name: item.name.clone(),
                        rect: icon,
                        selected: selected(&item.id),
                        folder: item.kind == desktop_items::Kind::Folder,
                    });
                }
            }
            fences.push(Fence {
                rect,
                title: g.group.label().to_string(),
                glyph: g.group.glyph(),
                key: g.group.key(),
                count: g.members.len(),
                // The arrow follows what is drawn: a box auto-hidden and
                // rolled up shows the "expand" chevron too.
                collapsed: g.rolled,
                background: g.setting.background.clone(),
                locked: g.setting.locked,
                auto_hide: g.setting.auto_hide,
            });
        }
        (icons, fences, left_over)
    }

    /// A press on a box's title: gets ready to move it (or, on its arrow,
    /// folds it).
    pub(in crate::app) fn press_fence(&mut self, i: usize, at: (f32, f32)) -> bool {
        let size = self.config.desktop.icon_size_px();
        let scale = widgets::category_scale(size);
        let hit_scale = widgets::category_hit_scale(size);
        let fence_head = FENCE_HEAD * scale;
        let Some((key, rect)) = self.desk.desks[i]
            .fences
            .iter()
            .find(|(_, r)| {
                r.contains(at.0, at.1)
                    && (at.1 < r.y + fence_head
                        || (at.0 > r.right() - 22.0 * hit_scale
                            && at.1 > r.bottom() - 22.0 * hit_scale))
            })
            .cloned()
        else {
            return false;
        };
        // The corner sizes it; the arrow of the title folds it.
        let resize =
            at.0 > rect.right() - 22.0 * hit_scale && at.1 > rect.bottom() - 22.0 * hit_scale;
        if !resize && at.1 < rect.y + fence_head && at.0 > rect.right() - 30.0 * hit_scale {
            self.edit_fence(&key, |f| f.collapsed = !f.collapsed);
            return true;
        }
        // Locked: the press is taken but no move starts (the title's menu
        // still opens on a right click).
        if self
            .config
            .desktop
            .fences
            .get(&key)
            .is_some_and(|f| f.locked)
        {
            return true;
        }
        // The bottom-right corner sizes it.
        let resize =
            at.0 > rect.right() - 22.0 * hit_scale && at.1 > rect.bottom() - 22.0 * hit_scale;
        self.desk.fence_drag = Some(FenceDrag {
            key,
            layer: i,
            from: at,
            start: rect,
            moved: false,
            resize,
        });
        true
    }

    /// Moves a box being dragged.
    pub(in crate::app) fn drag_fence(&mut self, i: usize, at: (f32, f32)) -> bool {
        let scale = widgets::icon_scale(self.config.desktop.icon_size_px());
        let cell = widgets::icon_cell(self.config.desktop.icon_size_px());
        let fence_head = FENCE_HEAD * scale;
        let fence_pad = FENCE_PAD * scale;
        let Some(drag) = self.desk.fence_drag.as_mut().filter(|d| d.layer == i) else {
            return false;
        };
        let (dx, dy) = (at.0 - drag.from.0, at.1 - drag.from.1);
        if !drag.moved && dx * dx + dy * dy < 25.0 {
            return true;
        }
        drag.moved = true;
        let drag = drag.clone();
        if drag.resize {
            // Columns and rows from where the corner is dragged.
            let cols = (((at.0 - drag.start.x) - fence_pad * 2.0) / cell.0)
                .round()
                .clamp(1.0, 16.0) as u32;
            let rows = ((at.1 - drag.start.y - fence_head - fence_pad) / cell.1)
                .round()
                .max(1.0) as u32;
            let setting = self.config.desktop.fences.entry(drag.key).or_default();
            setting.columns = cols;
            setting.rows = rows;
            self.desk.desks[i].dirty = true;
            return true;
        }
        // On the screen the pointer is over, held by the same point.
        let (over, (px, py)) = self.over_layer(i, at);
        let number = self.desk_number(over);
        let bounds = self.desk.desks[over].bounds();
        let snap = |v: f32| (v / widgets::GRID).round() * widgets::GRID;
        let x =
            snap(px - (drag.from.0 - drag.start.x)).clamp(0.0, (bounds.w - drag.start.w).max(0.0));
        let y =
            snap(py - (drag.from.1 - drag.start.y)).clamp(0.0, (bounds.h - drag.start.h).max(0.0));
        let setting = self.config.desktop.fences.entry(drag.key).or_default();
        setting.x = x / bounds.w;
        setting.y = y / bounds.h;
        if setting.screen != number {
            setting.screen = number;
            self.mark_desks_dirty();
        }
        self.desk.desks[over].dirty = true;
        true
    }

    /// Lets go of a box: it stays where it was dropped.
    pub(in crate::app) fn drop_fence(&mut self) -> bool {
        let Some(drag) = self.desk.fence_drag.take() else {
            return false;
        };
        if drag.moved {
            self.save_fences();
        }
        self.mark_desks_dirty();
        true
    }

    fn edit_fence(&mut self, key: &str, change: impl FnOnce(&mut FenceSetting)) {
        change(
            self.config
                .desktop
                .fences
                .entry(key.to_string())
                .or_default(),
        );
        self.save_fences();
        self.mark_desks_dirty();
    }

    pub(super) fn save_fences(&mut self) {
        let fences = self.config.desktop.fences.clone();
        self.save_config(|c| c.desktop.fences = fences);
    }

    /// Where dragged items could land on layer `i` (free cells, as boxes)
    /// and where they will (the cells under them), or the category box
    /// under the pointer when grouped.
    pub(in crate::app) fn drop_places(
        &self,
        i: usize,
    ) -> (Vec<Rect>, Vec<Rect>, Option<String>, f32) {
        if let Some((_, at)) = self.desk.desk_visitor.filter(|(over, _)| *over == i) {
            return self.visitor_place(i, at);
        }
        let Some(drag) = self
            .desk
            .icon_drag
            .as_ref()
            .filter(|d| d.moved && d.over == i)
        else {
            return (Vec::new(), Vec::new(), None, 0.0);
        };
        let fade = drag.since.map_or(1.0, |since| {
            (since.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0)
        });
        let Some(pointer) = self.desk.desks[i].pointer else {
            return (Vec::new(), Vec::new(), None, fade);
        };
        // Over a folder or the bin they go into it: it lights up, nothing
        // else.
        if let Some((r, _)) = self.under(i, &drag.ids, pointer) {
            return (Vec::new(), vec![r], None, fade);
        }
        if self.grouped() {
            let fence = self.desk.desks[i]
                .fences
                .iter()
                .find(|(_, r)| r.contains(pointer.0, pointer.1))
                .map(|(key, _)| key.clone());
            return (Vec::new(), Vec::new(), fence, fade);
        }
        let grid = self.grid(&self.desk.desks[i], self.desk_number(i));
        let free = self.free_cells(i, &grid, &drag.ids);
        let slots = (0..grid.cols * grid.rows)
            .filter(|&n| free[n as usize])
            .map(|n| cell_rect(grid.work, grid.cell, n / grid.rows, n % grid.rows))
            .collect();
        let targets = self
            .wanted_cells(drag, &grid, pointer)
            .into_iter()
            .map(|(_, (c, r))| cell_rect(grid.work, grid.cell, c as u32, r as u32))
            .collect();
        (slots, targets, None, fade)
    }

    /// Where something dragged from another program will land on layer `i`:
    /// in the folder under it, or on the free cell nearest.
    fn visitor_place(
        &self,
        i: usize,
        at: (f32, f32),
    ) -> (Vec<Rect>, Vec<Rect>, Option<String>, f32) {
        let into = self.desk.desks[i].icons.iter().find(|(id, r)| {
            r.contains(at.0, at.1) && self.desk.items.iter().any(|x| x.id == *id && takes(x))
        });
        if let Some((_, r)) = into {
            return (Vec::new(), vec![*r], None, 1.0);
        }
        if self.grouped() {
            let fence = self.desk.desks[i]
                .fences
                .iter()
                .find(|(_, r)| r.contains(at.0, at.1));
            return (
                Vec::new(),
                Vec::new(),
                fence.map(|(key, _)| key.clone()),
                1.0,
            );
        }
        let grid = self.grid(&self.desk.desks[i], self.desk_number(i));
        let free = self.free_cells(i, &grid, &[]);
        let (c, r) = cell_at_point(grid.work, grid.cell, at, grid.cols, grid.rows);
        let target = widgets::nearest_free((c as u32, r as u32), grid.rows, &free)
            .map(|(c, r)| cell_rect(grid.work, grid.cell, c, r));
        (Vec::new(), target.into_iter().collect(), None, 1.0)
    }

    /// The cells of layer `i` nothing holds, but for the items `moving`.
    pub(super) fn free_cells(&self, i: usize, grid: &Grid, moving: &[String]) -> Vec<bool> {
        let mut free: Vec<bool> = grid.blocked.iter().map(|b| !b).collect();
        for (id, r) in &self.desk.desks[i].icons {
            let at = cell_of_rect(grid.work, grid.cell, r);
            if !moving.contains(id) && grid.has(at) {
                free[grid.index(at)] = false;
            }
        }
        free
    }

    /// The cell of `grid` each dragged item would take with the pointer at
    /// `at`: the one grabbed under it, the others around as they were.
    pub(super) fn wanted_cells(
        &self,
        drag: &IconDrag,
        grid: &Grid,
        at: (f32, f32),
    ) -> Vec<(String, (i64, i64))> {
        let Some(from) = self.desk.desks.get(drag.layer) else {
            return Vec::new();
        };
        let work = self.icon_area(from);
        let Some(anchor) = from
            .icons
            .iter()
            .find(|(id, _)| *id == drag.anchor)
            .map(|(_, r)| cell_of_rect(work, grid.cell, r))
        else {
            return Vec::new();
        };
        let to = cell_at_point(grid.work, grid.cell, at, grid.cols, grid.rows);
        let mut wanted: Vec<_> = from
            .icons
            .iter()
            .filter(|(id, _)| drag.ids.contains(id))
            .map(|(id, r)| {
                let (c, r) = cell_of_rect(work, grid.cell, r);
                let c = (c + to.0 - anchor.0).clamp(0, i64::from(grid.cols) - 1);
                let r = (r + to.1 - anchor.1).clamp(0, i64::from(grid.rows) - 1);
                (id.clone(), (c, r))
            })
            .collect();
        wanted.sort_by_key(|(_, cell)| *cell);
        wanted
    }

    /// A box's menu: its columns, folding it, letting the shell place it
    /// again, and how the desktop is organized.
    pub(in crate::app) fn fence_menu(&mut self, i: usize, key: &str, at: (i32, i32)) {
        let setting = self
            .config
            .desktop
            .fences
            .get(key)
            .cloned()
            .unwrap_or_default();
        let columns: Vec<Entry> = (0..=5)
            .map(|n| {
                let label = if n == 0 {
                    word("columns_auto").to_string()
                } else {
                    n.to_string()
                };
                Entry::Check(900 + n, label, setting.columns == n)
            })
            .collect();
        let entries = vec![
            Entry::SubIcon(word("columns").into(), crate::icons::APPS, columns),
            Entry::SubIcon(
                word("background").into(),
                crate::icons::APPS,
                ["glass", "liquid", "frosted", "dark", "solid", "none"]
                    .iter()
                    .enumerate()
                    .map(|(n, name)| {
                        Entry::Check(
                            920 + n as u32,
                            word(name).to_string(),
                            setting.background == *name,
                        )
                    })
                    .collect(),
            ),
            Entry::Icon(
                910,
                word(if setting.collapsed {
                    "expand"
                } else {
                    "collapse"
                })
                .into(),
                crate::icons::EXPAND_LESS,
            ),
            Entry::Icon(
                911,
                word("place_automatically").into(),
                crate::icons::CACHED,
            ),
            Entry::Icon(
                912,
                word(if setting.locked { "unlock" } else { "lock" }).into(),
                crate::icons::LOCK,
            ),
            Entry::Icon(
                913,
                word(if setting.auto_hide {
                    "auto_hide_off"
                } else {
                    "auto_hide"
                })
                .into(),
                crate::icons::EXPAND_LESS,
            ),
            Entry::Separator,
            self.organize_entry(),
        ];
        let mut entries = entries;
        if let Some(screens) = self.screens_entry(SCREENS, self.desk_number(i)) {
            entries.insert(entries.len() - 2, screens);
        }
        let Some(chosen) = crate::menu::show_entries(
            self.menu_ctx(),
            self.desk.desks[i].hwnd,
            at.0,
            at.1,
            &entries,
        ) else {
            return;
        };
        match chosen {
            n @ 900..=905 => self.edit_fence(key, |f| f.columns = n - 900),
            910 => self.edit_fence(key, |f| f.collapsed = !f.collapsed),
            911 => self.edit_fence(key, |f| {
                f.x = -1.0;
                f.y = -1.0;
            }),
            912 => self.edit_fence(key, |f| f.locked = !f.locked),
            913 => self.edit_fence(key, |f| f.auto_hide = !f.auto_hide),
            n @ 920..=925 => self.edit_fence(key, |f| {
                f.background = ["glass", "liquid", "frosted", "dark", "solid", "none"]
                    [(n - 920) as usize]
                    .to_string();
            }),
            n if (SCREENS..SCREENS + self.desk.desks.len() as u32).contains(&n) => {
                self.edit_fence(key, |f| {
                    (f.x, f.y, f.screen) = (-1.0, -1.0, n - SCREENS);
                });
            }
            n => {
                self.organize(n);
            }
        }
    }
}
