use super::*;

impl App {
    /// Items grouped in a glass box per category, the boxes flowing down
    /// and across the screen around the widgets.
    pub(super) fn fence_layout(
        &self,
        desk: &DesktopLayer,
        selected: &dyn Fn(&str) -> bool,
    ) -> (Vec<DeskIcon>, Vec<Fence>) {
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
            .filter(|w| w.screen == 0)
            .map(|w| widgets::rect_of(w, bounds, safe))
            .collect();
        // Each group's members and box size.
        struct Group<'a> {
            group: DeskGroup,
            members: Vec<&'a desktop_items::DesktopItem>,
            cols: u32,
            size: (f32, f32),
            setting: FenceSetting,
            /// Drawn as its title only this frame.
            rolled: bool,
        }
        let groups: Vec<Group> = DESK_GROUPS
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
                let setting = self
                    .config
                    .desktop
                    .fences
                    .get(group.key())
                    .cloned()
                    .unwrap_or_default();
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
        // The others flow down and across the screen around everything.
        let (mut x, mut y, mut column_w) = (work.x + fence_pad, work.y + fence_pad, 0.0_f32);
        for (n, g) in groups.iter().enumerate() {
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
                if x + w > work.right() {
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
            let rect = spot.unwrap_or_else(|| Rect::new(x.min(work.right() - w), y, w, h));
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
        (icons, fences)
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
        let bounds = self.desk.desks[i].bounds();
        let snap = |v: f32| (v / widgets::GRID).round() * widgets::GRID;
        let x = snap(drag.start.x + dx).clamp(0.0, (bounds.w - drag.start.w).max(0.0));
        let y = snap(drag.start.y + dy).clamp(0.0, (bounds.h - drag.start.h).max(0.0));
        let setting = self.config.desktop.fences.entry(drag.key).or_default();
        setting.x = x / bounds.w;
        setting.y = y / bounds.h;
        self.desk.desks[i].dirty = true;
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

    fn save_fences(&mut self) {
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
        let Some(drag) = self
            .desk
            .icon_drag
            .as_ref()
            .filter(|d| d.moved && d.layer == i)
        else {
            return (Vec::new(), Vec::new(), None, 0.0);
        };
        let fade = drag.since.map_or(1.0, |since| {
            (since.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0)
        });
        let Some(pointer) = self.desk.desks[i].pointer else {
            return (Vec::new(), Vec::new(), None, fade);
        };
        // Over a folder they go into it: it lights up, nothing else.
        if let Some((r, _)) = self.folder_under(i, &drag.ids, pointer) {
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
        let work = self.icon_area(&self.desk.desks[i]);
        let cell = widgets::icon_cell(self.config.desktop.icon_size_px());
        let cols = (work.w / cell.0).floor().max(1.0) as u32;
        let rows = (work.h / cell.1).floor().max(1.0) as u32;
        let mut free: Vec<bool> = self
            .widget_cells(&self.desk.desks[i], work, cols, rows)
            .iter()
            .map(|b| !b)
            .collect();
        let icons = &self.desk.desks[i].icons;
        for (id, r) in icons {
            let (c, row) = cell_of_rect(work, cell, r);
            if !drag.ids.contains(id) && c < i64::from(cols) && row < i64::from(rows) {
                free[(c as u32 * rows + row as u32) as usize] = false;
            }
        }
        let slots = (0..cols * rows)
            .filter(|&n| free[n as usize])
            .map(|n| cell_rect(work, cell, n / rows, n % rows))
            .collect();
        let anchor = icons
            .iter()
            .find(|(id, _)| *id == drag.anchor)
            .map(|(_, r)| cell_of_rect(work, cell, r));
        let mut targets = Vec::new();
        if let Some(anchor) = anchor {
            let at = cell_at_point(work, cell, pointer, cols, rows);
            let delta = (at.0 - anchor.0, at.1 - anchor.1);
            for (id, r) in icons {
                if drag.ids.contains(id) {
                    let (c, row) = cell_of_rect(work, cell, r);
                    let c = (c + delta.0).clamp(0, i64::from(cols) - 1) as u32;
                    let row = (row + delta.1).clamp(0, i64::from(rows) - 1) as u32;
                    targets.push(cell_rect(work, cell, c, row));
                }
            }
        }
        (slots, targets, None, fade)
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
            n => {
                self.organize(n);
            }
        }
    }
}
