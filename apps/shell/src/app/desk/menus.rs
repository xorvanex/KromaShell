use std::path::Path;

use kromashell_config::{Visual, WIDGET_STYLES, widget_parts};
use kromashell_shell::{
    desktop_items,
    wallpaper::{Media, media},
};

use crate::{
    actions::{Action, Desk},
    app::App,
    menu::Entry,
    modules::{
        music_wall::{Choose, Panel},
        visualizer, widgets,
    },
    strings::{self, word},
};

use super::actions::wear_style;
use super::open_item;

/// The first id of a widget's choices about the sound in its menu.
const VISUAL_MENU: u32 = 20;

const COLORS: [&str; 3] = ["primary", "secondary", "tertiary"];
const BACKGROUNDS: [&str; 4] = ["glass", "liquid", "solid", "none"];
/// Icons of the widget kinds, in `widgets::KINDS` order.
const WIDGET_GLYPHS: [char; widgets::KINDS.len()] = [
    crate::icons::SCHEDULE,
    crate::icons::MUSIC_NOTE,
    crate::icons::CHAT,
    crate::icons::APPS,
    crate::icons::CONTENT_PASTE,
    crate::icons::MEMORY,
    crate::icons::TERMINAL,
    crate::icons::GRAPHIC_EQ,
    crate::icons::APPS,
    crate::icons::EDIT,
];

/// Vertical tilt presets of the widget menu: degrees and their words.
const PITCHES: [(f32, &str); 5] = [
    (0.0, "tilt_none"),
    (12.0, "tilt_top"),
    (22.0, "tilt_top_strong"),
    (-12.0, "tilt_bottom"),
    (-22.0, "tilt_bottom_strong"),
];

/// Tilt presets of the widget menu: degrees and their words.
const TILTS: [(f32, &str); 5] = [
    (0.0, "tilt_none"),
    (14.0, "tilt_left"),
    (26.0, "tilt_left_strong"),
    (-14.0, "tilt_right"),
    (-26.0, "tilt_right_strong"),
];

impl App {
    /// A right-click on the desktop: the menu of the widget or item under
    /// the pointer, or the desktop's own.
    pub(super) fn desk_menu(&mut self, i: usize, lx: f32, ly: f32, x: i32, y: i32) {
        let at = (
            self.desk.desks[i].rect.left + x,
            self.desk.desks[i].rect.top + y,
        );
        let widget = self.desk.desks[i]
            .placed
            .iter()
            .rev()
            .find(|(_, r)| r.contains(lx, ly))
            .map(|(w, _)| *w);
        if let Some(widget) = widget {
            return self.widget_menu(i, widget, at);
        }
        let icon = self.desk.desks[i]
            .icons
            .iter()
            .find(|(_, r)| r.contains(lx, ly))
            .map(|(id, _)| id.clone());
        if let Some(id) = icon {
            if !self.desk.selected.contains(&id) {
                self.desk.selected = vec![id];
                self.mark_desks_dirty();
            }
            return self.icon_menu(i, at);
        }
        let fence = self.desk.desks[i]
            .fences
            .iter()
            .find(|(_, r)| r.contains(lx, ly))
            .map(|(key, _)| key.clone());
        if let Some(key) = fence {
            return self.fence_menu(i, &key, at);
        }
        self.desktop_menu(i, at);
    }

    fn show_menu(&self, i: usize, at: (i32, i32), entries: &[Entry]) -> Option<u32> {
        crate::menu::show_entries(
            self.menu_ctx(),
            self.desk.desks[i].hwnd,
            at.0,
            at.1,
            entries,
        )
    }

    /// A widget's menu: its style, the pieces it shows, its colour,
    /// background and tilt; editing the desktop; removing it.
    fn widget_menu(&mut self, i: usize, index: usize, at: (i32, i32)) {
        let Some(widget) = self.config.desktop.widgets.get(index).cloned() else {
            return;
        };
        let s = strings::text();
        let styles: &[&str] = WIDGET_STYLES
            .iter()
            .find(|(k, _)| *k == widget.kind)
            .map_or(&[], |(_, styles)| styles);
        let parts = widget_parts(&widget.kind, &widget.style);
        let visuals = Visual::of(&widget.kind, &widget.style);
        let mut entries = Vec::new();
        if widget.kind == "text" {
            entries.push(Entry::Icon(
                11,
                word("text_write").into(),
                crate::icons::EDIT,
            ));
        }
        if styles.len() > 1 {
            entries.push(Entry::SubIcon(
                word("menu_style").into(),
                crate::icons::BRUSH,
                styles
                    .iter()
                    .enumerate()
                    .map(|(n, style)| {
                        Entry::Check(100 + n as u32, word(style).into(), widget.style == *style)
                    })
                    .collect(),
            ));
        }
        // Ids 20…69: ten for each.
        for (n, &visual) in visuals.iter().enumerate() {
            entries.push(Entry::SubIcon(
                visualizer::name(visual).into(),
                visualizer::glyph(visual),
                visual
                    .choices()
                    .iter()
                    .enumerate()
                    .map(|(k, choice)| {
                        Entry::Check(
                            VISUAL_MENU + 10 * n as u32 + k as u32,
                            visualizer::choice_name(visual, choice).into(),
                            visual.chosen(&widget, choice),
                        )
                    })
                    .collect(),
            ));
        }
        entries.push(Entry::Check(5, word("depth").into(), widget.depth));
        let still = self.on_screen(widget.screen, |app| {
            crate::ui::still_wallpaper(&app.config, &app.state)
        });
        if widget.in_depth() && still {
            entries.push(Entry::Icon(
                9,
                word("depth_choose").into(),
                crate::icons::BRUSH,
            ));
        }
        if widget.kind == "clock" {
            entries.push(Entry::Check(10, word("clock_split").into(), widget.split));
        }
        if !parts.is_empty() {
            entries.push(Entry::SubIcon(
                word("menu_show").into(),
                crate::icons::APPS,
                parts
                    .iter()
                    .enumerate()
                    .map(|(n, (part, _))| {
                        Entry::Check(200 + n as u32, word(part).into(), widget.shows(part))
                    })
                    .collect(),
            ));
        }
        entries.push(Entry::SubIcon(
            word("menu_color").into(),
            crate::icons::PALETTE,
            COLORS
                .iter()
                .enumerate()
                .map(|(n, c)| Entry::Check(300 + n as u32, word(c).into(), widget.color == *c))
                .collect(),
        ));
        entries.push(Entry::SubIcon(
            word("menu_background").into(),
            crate::icons::WALLPAPER,
            BACKGROUNDS
                .iter()
                .enumerate()
                .map(|(n, b)| Entry::Check(400 + n as u32, word(b).into(), widget.background == *b))
                .collect(),
        ));
        if matches!(widget.kind.as_str(), "clock" | "lyrics" | "date" | "text") {
            let mut fonts = vec![Entry::Check(
                600,
                word("font_theme").into(),
                widget.font.is_empty(),
            )];
            // Windows' picks and the fonts the user installed (ids 601…699).
            fonts.extend(
                crate::render::paint::faces()
                    .into_iter()
                    .take(99)
                    .enumerate()
                    .map(|(n, f)| {
                        let chosen = widget.font == f;
                        Entry::Check(601 + n as u32, f, chosen)
                    }),
            );
            entries.push(Entry::SubIcon(
                word("menu_font").into(),
                crate::icons::SORT_BY_ALPHA,
                fonts,
            ));
        }
        // Where the playing song's lyrics come from.
        let playing = self.state.media.as_ref().and_then(crate::app::song_of);
        if (widget.kind == "lyrics" || (widget.kind == "music" && widget.shows("lyrics")))
            && let Some(song) = &playing
            && let Some(sources) = self.lyrics_entries(song)
        {
            entries.push(Entry::SubIcon(
                word("lyrics_source").into(),
                crate::icons::CHAT,
                sources,
            ));
        }
        let drip = widget.kind == "music" && widget.style == "drip";
        if drip {
            entries.push(Entry::SubIcon(
                word("drip_rate").into(),
                crate::icons::WATER_DROP,
                crate::modules::drip::RATES
                    .iter()
                    .enumerate()
                    .map(|(n, rate)| {
                        Entry::Check(
                            700 + n as u32,
                            word(&format!("drip_{rate}")).into(),
                            widget.drip == *rate,
                        )
                    })
                    .collect(),
            ));
        }
        entries.push(Entry::SubIcon(
            word("menu_tilt").into(),
            crate::icons::DEPLOYED_CODE,
            TILTS
                .iter()
                .enumerate()
                .map(|(n, (deg, key))| {
                    Entry::Check(
                        500 + n as u32,
                        word(key).into(),
                        (widget.tilt - deg).abs() < 0.5,
                    )
                })
                .collect(),
        ));
        entries.push(Entry::SubIcon(
            word("menu_tilt_y").into(),
            crate::icons::DEPLOYED_CODE,
            PITCHES
                .iter()
                .enumerate()
                .map(|(n, (deg, key))| {
                    Entry::Check(
                        800 + n as u32,
                        word(key).into(),
                        (widget.tilt_y - deg).abs() < 0.5,
                    )
                })
                .collect(),
        ));
        // Over or under the widgets it touches, where they may overlap.
        let number = self.desk_number(i);
        let (bounds, safe) = self.widget_space(&self.desk.desks[i]);
        let mine = widgets::rect_of(&widget, bounds, safe);
        let touching: Vec<i32> = self
            .config
            .desktop
            .widgets
            .iter()
            .enumerate()
            .filter(|(n, w)| *n != index && w.screen == number)
            .filter(|(_, w)| widgets::overlaps(mine, &[widgets::rect_of(w, bounds, safe)]))
            .map(|(_, w)| w.layer)
            .collect();
        if !touching.is_empty() {
            entries.push(Entry::Separator);
            entries.push(Entry::Icon(
                7,
                word("widget_front").into(),
                crate::icons::EXPAND_LESS,
            ));
            entries.push(Entry::Item(8, word("widget_back").into()));
        }
        entries.push(Entry::Separator);
        entries.push(Entry::Icon(
            1,
            (if self.desk.editing {
                s.desk_done
            } else {
                s.desk_edit
            })
            .into(),
            crate::icons::BRUSH,
        ));
        if widget.kind == "notes" {
            entries.push(Entry::Icon(
                4,
                word("notes_folder").into(),
                crate::icons::FOLDER,
            ));
        }
        entries.push(Entry::Icon(2, s.desk_remove.into(), crate::icons::CLOSE));
        let Some(chosen) = self.show_menu(i, at, &entries) else {
            return;
        };
        match chosen {
            1 => self.perform(Action::Desk(Desk::Edit(!self.desk.editing))),
            2 => self.perform(Action::Desk(Desk::Remove(index))),
            4 => self.perform(Action::Desk(Desk::NotesFolder)),
            5 => self.perform(Action::Desk(Desk::ToggleDepth(index))),
            10 => self.perform(Action::Desk(Desk::ToggleSplit(index))),
            11 => self.perform(Action::Desk(Desk::WriteNote(index))),
            9 => self.perform(Action::Desk(Desk::DepthByHand(true, self.desk_number(i)))),
            7 | 8 => {
                // Just over (or under) every widget it touches.
                let layer = if chosen == 7 {
                    touching.iter().max().map_or(0, |l| l + 1)
                } else {
                    touching.iter().min().map_or(0, |l| l - 1)
                };
                if let Some(w) = self.config.desktop.widgets.get_mut(index) {
                    w.layer = layer;
                }
                self.save_desktop();
                self.mark_desks_dirty();
            }
            n if (VISUAL_MENU..100).contains(&n) => {
                let n = (n - VISUAL_MENU) as usize;
                if let Some(&visual) = visuals.get(n / 10)
                    && let Some(choice) = visual.choices().get(n % 10)
                {
                    self.perform(Action::Desk(Desk::SetVisual(index, visual, choice)));
                }
            }
            n if n >= crate::app::LYRICS_MENU => {
                if let Some(song) = playing {
                    self.lyrics_chosen(&song, n);
                }
            }
            n => {
                let Some(w) = self.config.desktop.widgets.get_mut(index) else {
                    return;
                };
                let k = (n % 100) as usize;
                match n / 100 {
                    1 => {
                        if let Some(style) = styles.get(k) {
                            wear_style(w, style);
                        }
                    }
                    2 => {
                        if let Some((part, _)) = parts.get(k) {
                            let on = w.shows(part);
                            w.set_part(part, !on);
                        }
                    }
                    3 => {
                        if let Some(c) = COLORS.get(k) {
                            w.color = (*c).to_string();
                        }
                    }
                    4 => {
                        if let Some(b) = BACKGROUNDS.get(k) {
                            w.background = (*b).to_string();
                        }
                    }
                    5 => {
                        if let Some((deg, _)) = TILTS.get(k) {
                            w.tilt = *deg;
                        }
                    }
                    8 => {
                        if let Some((deg, _)) = PITCHES.get(k) {
                            w.tilt_y = *deg;
                        }
                    }
                    7 => {
                        if let Some(rate) = crate::modules::drip::RATES.get(k) {
                            w.drip = (*rate).to_string();
                        }
                    }
                    6 => {
                        w.font = match k {
                            0 => String::new(),
                            k => crate::render::paint::faces()
                                .get(k - 1)
                                .cloned()
                                .unwrap_or_default(),
                        };
                    }
                    _ => return,
                }
                // A widget that grew may now sit on another: it moves aside.
                self.settle_after_resize(i, index);
                self.save_desktop();
                // Lyrics may have just been asked for.
                self.sync_lyrics();
                self.mark_desks_dirty();
            }
        }
    }

    /// The desktop's own menu: widgets, icons, the wallpaper and settings
    /// first, then Windows' (New, Paste, Display settings, Personalize…).
    fn desktop_menu(&mut self, i: usize, at: (i32, i32)) {
        let s = strings::text();
        // What is about the wallpaper is only for the screen clicked on, and
        // says which one that is.
        let number = self.desk_number(i);
        let several = self.desk.desks.len() > 1;
        let here = |label: &str| {
            if several {
                format!("{label} · {}", crate::app::wallpaper::screen_name(number))
            } else {
                label.to_string()
            }
        };
        let own = self.config.desktop.own_wallpaper(number).to_string();
        let playing = if own.is_empty() {
            &self.config.desktop.live_wallpaper
        } else {
            &own
        };
        let plays = media(Path::new(playing)).is_some_and(Media::moves);
        let names: [&str; widgets::KINDS.len()] = [
            s.w_clock,
            s.w_music,
            word("lyrics"),
            s.w_calendar,
            s.w_notes,
            s.w_system,
            "Claude",
            word("visualizer"),
            word("w_date"),
            word("w_text"),
        ];
        let entries = vec![
            Entry::SubIcon(
                word("add_widget").into(),
                crate::icons::APPS,
                names
                    .iter()
                    .zip(WIDGET_GLYPHS)
                    .enumerate()
                    .map(|(n, (name, glyph))| Entry::Icon(600 + n as u32, (*name).into(), glyph))
                    .collect(),
            ),
            Entry::Icon(
                1,
                (if self.desk.editing {
                    s.desk_done
                } else {
                    s.desk_edit
                })
                .into(),
                crate::icons::BRUSH,
            ),
            Entry::Check(5, word("show_icons").into(), self.config.desktop.icons),
            Entry::Check(
                15,
                word("widgets_overlap").into(),
                self.config.desktop.overlap,
            ),
            Entry::Check(
                11,
                word("neon_frame").into(),
                self.config.appearance.neon_frame,
            ),
            Entry::Check(
                14,
                word("liquid_glass").into(),
                self.config.theme.liquid_glass,
            ),
            self.organize_entry(),
            Entry::Separator,
            Entry::Icon(3, word("refresh").into(), crate::icons::CACHED),
            Entry::Icon(4, word("open_desktop_folder").into(), crate::icons::FOLDER),
            Entry::Icon(6, here(word("wallpapers")), crate::icons::WALLPAPER),
            Entry::Icon(12, here(word("live_wallpaper")), crate::icons::WALLPAPER),
            self.music_wall_entry(number, here(word("music_wall"))),
            Entry::Icon(
                8,
                word("kromashell_settings").into(),
                crate::icons::SETTINGS,
            ),
        ];
        // With more than one arrangement of screens saved: copy this one.
        let mut entries = entries;
        // What goes in front, for the widgets in depth: also without going
        // through one of them.
        if self.can_paint_front(number)
            && let Some(at) = entries.iter().position(|e| matches!(e, Entry::Icon(6, ..)))
        {
            entries.insert(
                at + 1,
                Entry::Icon(16, here(word("depth_edit")), crate::icons::BRUSH),
            );
        }
        if plays
            && let Some(at) = entries
                .iter()
                .position(|e| matches!(e, Entry::Icon(12, ..)))
        {
            entries.insert(
                at + 1,
                Entry::Icon(13, word("live_wallpaper_off").into(), crate::icons::CLOSE),
            );
        }
        // With several screens, each but the main one can have its own.
        if number > 0
            && let Some(at) = entries.iter().position(|e| matches!(e, Entry::Icon(6, ..)))
        {
            let screens = &self.config.desktop.screens;
            let own = screens.contains_key(&number.to_string());
            entries.insert(
                at + 1,
                Entry::Icon(21, word("screen_wall").into(), crate::icons::WALLPAPER),
            );
            if own {
                entries.insert(
                    at + 2,
                    Entry::Icon(22, word("screen_wall_off").into(), crate::icons::CLOSE),
                );
            }
        }
        if self
            .config
            .desktop
            .layouts
            .keys()
            .any(|k| *k != self.config.desktop.layout_key)
        {
            entries.insert(
                entries.len() - 1,
                Entry::Icon(9, word("sync_layouts").into(), crate::icons::CACHED),
            );
        }
        let choice = crate::menu::show_shell(
            self.menu_ctx(),
            self.desk.desks[i].hwnd,
            at.0,
            at.1,
            &crate::menu::ShellTarget::Background,
            &entries,
            true,
        );
        let crate::menu::ShellChoice::Ours(chosen) = choice else {
            // A new file or a paste shows in the folder within a moment.
            self.request_desk_items();
            return;
        };
        if self.organize(chosen) {
            return;
        }
        match chosen {
            n if (600..600 + widgets::KINDS.len() as u32).contains(&n) => {
                let kind = widgets::KINDS[(n - 600) as usize].to_string();
                self.perform(Action::Desk(Desk::Add(kind, self.desk_number(i))));
            }
            1 => self.perform(Action::Desk(Desk::Edit(!self.desk.editing))),
            3 => {
                self.request_desk_items();
                self.wallpaper_changed(true);
            }
            4 => {
                if let Some(folder) = desktop_items::folders().into_iter().next() {
                    open_item(folder.to_string_lossy().to_string());
                }
            }
            5 => {
                self.perform(Action::ToggleDesktopIcons);
            }
            6 => {
                self.open_gallery_for(number);
            }
            8 => self.perform(Action::OpenSettings),
            9 => self.sync_layouts(),
            11 => self.perform(Action::ToggleNeon),
            14 => self.perform(Action::ToggleLiquidGlass),
            15 => {
                let on = !self.config.desktop.overlap;
                self.config.desktop.overlap = on;
                self.save_config(|c| c.desktop.overlap = on);
            }
            // An animated wallpaper: a GIF or a video, behind everything.
            12 => {
                self.pick_live_wallpaper(self.desk.desks[i].hwnd, Some(number));
            }
            13 => self.stop_live_on(Some(number)),
            21 => self.pick_screen_wall(number, self.desk.desks[i].hwnd),
            22 => self.follow_main(number),
            17 => self.set_music_wall(Some(number), !self.musical(number)),
            18 => self.colour_music_wall(number, "song"),
            19 => self.colour_music_wall(number, "theme"),
            20 => {
                // Chosen over the wallpaper itself.
                self.set_music_wall(Some(number), true);
                if self.musical(number) {
                    self.take_desk_keys();
                    self.state.beats = Default::default();
                    self.state.wall_panel = Some(Panel::on(number));
                    self.mark_desks_dirty();
                }
            }
            16 => self.perform(Action::Desk(Desk::DepthByHand(true, number))),
            _ => {}
        }
    }

    /// The musical wallpaper's part of the desktop's menu: its switch and
    /// where its colour comes from.
    fn music_wall_entry(&self, number: u32, label: String) -> Entry {
        let chosen = self.config.desktop.music_look(number);
        let colour = chosen.color;
        let own = crate::modules::music_wall::own(chosen);
        let shown = self.has_own_wall(number);
        Entry::SubIcon(
            label,
            crate::icons::MUSIC_NOTE,
            vec![
                Entry::Check(
                    17,
                    word("music_wall_switch").into(),
                    self.config.desktop.music_on(number, shown),
                ),
                Entry::Separator,
                Entry::Check(
                    18,
                    word("music_wall_song").into(),
                    !own && colour != "theme",
                ),
                Entry::Check(19, word("music_wall_theme").into(), colour == "theme"),
                Entry::Check(20, word("music_wall_own").into(), own),
            ],
        )
    }

    /// What was chosen in the panel of the musical wallpaper's colours.
    pub(in crate::app) fn choose_wall(&mut self, choose: Choose) {
        let number = self.state.wall_panel.as_ref().map_or(0, |p| p.screen);
        match choose {
            Choose::Hold => {}
            Choose::Side(right) => {
                if let Some(panel) = &mut self.state.wall_panel {
                    panel.right = right;
                }
            }
            Choose::Song => self.colour_music_wall(number, "song"),
            Choose::Theme => self.colour_music_wall(number, "theme"),
            Choose::Own => {
                self.own_wall_colours(number);
                self.colour_music_wall(number, "own");
            }
            Choose::Done => self.state.wall_panel = None,
        }
        self.mark_desks_dirty();
    }

    /// The user's own colours, from the ones there are until they change.
    pub(super) fn own_wall_colours(&mut self, number: u32) {
        let chosen = self.config.desktop.music_look(number);
        if crate::modules::music_wall::own(chosen) {
            return;
        }
        let kept = |hex: &str| kromashell_config::parse_hex(hex).is_some();
        // Picked before: those come back.
        let (left, right) = if kept(chosen.left) && kept(chosen.right) {
            (chosen.left.to_string(), chosen.right.to_string())
        } else {
            let (left, right) =
                crate::modules::music_wall::pair(chosen, &self.state, &self.theme.palette);
            (format!("#{}", left.hex()), format!("#{}", right.hex()))
        };
        let desktop = &mut self.config.desktop;
        desktop.set_music_look(number, "own", &left, &right);
    }

    /// Where the colours of screen `number`'s musical wallpaper come from.
    fn colour_music_wall(&mut self, number: u32, colour: &str) {
        self.part_screens(number);
        let chosen = self.config.desktop.music_look(number);
        let (left, right) = (chosen.left.to_string(), chosen.right.to_string());
        self.change_desktop(|d| d.set_music_look(number, colour, &left, &right));
        self.mark_desks_dirty();
    }
}
