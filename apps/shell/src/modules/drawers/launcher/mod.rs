//! The launcher at the bottom of the screen. Typing searches the Start
//! menu's apps; a leading `>` lists commands (calculator, wallpaper,
//! colour variant, light/dark, session actions); arithmetic shows its
//! result live.

mod commands;
mod info;
mod view;

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use kromashell_config::Config;
use kromashell_core::{calc, fuzzy};
use kromashell_shell::{apps::App, desktop_items};

use crate::modules::{
    categories::{self, Category},
    gallery::{self, Gallery},
};
use crate::{
    actions::Action,
    icons,
    strings::{text, word},
};

pub use commands::by_id;
use commands::{calc_item, commands, split_command};
pub use view::{backdrop, draw, scroll_mark, size};

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    App(String),
    Calc(String),
    /// Puts this text in the search field (e.g. `>wallpaper `).
    Complete(String),
    Run(Action),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub kind: Kind,
    pub title: String,
    pub subtitle: String,
    pub glyph: char,
    /// A command's id, shown as what to type (`>neon`); empty otherwise.
    pub tag: &'static str,
    /// A command's group ([`commands::WALLPAPERS`] … [`commands::ENDING`]), for the dividers
    /// and colours; 0 otherwise.
    pub group: u8,
}

#[derive(Default)]
pub struct LauncherState {
    pub query: String,
    pub selected: usize,
    pub first: usize,
    pub items: Vec<Item>,
    /// Nothing typed: the home view (greeting, shortcuts, frequent apps
    /// as a grid) instead of a result list.
    pub home: bool,
    /// What the home view shows below the pinned apps.
    pub view: View,
    /// The apps by category, the categories in display order, empty ones
    /// left out.
    pub categories: Vec<(Category, Vec<Item>)>,
    /// The home view's grid: the most launched apps, then alphabetical.
    pub pinned: Vec<Item>,
    /// The home view's app list: every app under its letter.
    pub list: Vec<Row>,
    /// The first row of `list` shown.
    pub list_first: usize,
    /// Index in `list` of the app currently shown in the info panel.
    pub list_focus: Cell<usize>,
    /// Ids of the apps pinned to Windows' taskbar: the grid starts with
    /// them.
    pub taskbar: Vec<String>,
    /// How much Windows has seen each app used (runs and minutes in
    /// focus), by app id.
    pub windows_usage: std::collections::HashMap<String, u32>,
    /// How many times each app was opened from the launcher.
    usage: std::collections::HashMap<String, u32>,
    usage_loaded: bool,
    /// The wallpaper command's gallery, while it shows.
    pub gallery: Option<Gallery>,
    /// The rows of results that fit, as last drawn.
    pub fit: Cell<usize>,
    /// The keyboard languages installed (handle, name) and the one in use,
    /// for `>keyboard `.
    pub layouts: Vec<(isize, String)>,
    pub layout: isize,
    /// The desktop item being renamed (its id and the name shown), for
    /// `>rename `.
    pub renaming: Option<(String, String)>,
    /// What the last command is doing or did, and since when.
    pub status: Option<(Status, Instant)>,
}

/// What a command is doing or did, shown over the bottom of the launcher.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Working(String),
    Done(String),
    Failed(String),
}

/// How long a finished command's status stays.
pub const STATUS_SHOWN: Duration = Duration::from_millis(2600);

/// The home view: pinned apps over the categories, one category's apps,
/// or every app A–Z.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Categories,
    Category(usize),
    List,
}

/// A row of the home view's app list.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Header(String),
    App(Item),
}

/// Columns and rows of the home view's app grid.
pub const GRID_COLUMNS: usize = 6;
pub const GRID_ROWS: usize = 2;
/// Columns of a category's app grid.
pub const CATEGORY_COLUMNS: usize = 6;
/// Help files, manuals, uninstallers and websites Start lists beside the
/// apps they belong to.
fn is_helper(name: &str) -> bool {
    let name = kromashell_core::fuzzy::fold(name);
    [
        "help",
        "ayuda",
        "aide",
        "ajuda",
        "uninstall",
        "desinstal",
        "readme",
        "leame",
        "lisezmoi",
        "manual",
        "documentation",
        "documentacion",
        "website",
        "sitio web",
        "release notes",
        "notas de la version",
        "license",
        "licencia",
        "faq",
        "what's new",
        "novedades",
    ]
    .iter()
    .any(|word| name.contains(word))
}

/// Apps most people open often, to fill the grid before any record of use.
fn is_well_known(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    [
        "microsoft.windows.explorer",
        "immersivecontrolpanel",
        "microsoft.windowsstore",
        "windowscalculator",
        "microsoft.windows.photos",
        "windowsnotepad",
        "windowsterminal",
        "msedge",
        "chrome",
        "firefox",
        "spotify",
        "discord",
        "steam",
        "whatsapp",
        "telegram",
        "vscode",
        "visualstudiocode",
        "winword",
        "excel",
        "powerpnt",
        "outlook",
        "msteams",
        "paint",
        "screensketch",
        "windowscamera",
    ]
    .iter()
    .any(|token| id.contains(token))
}

/// Rows in the "Most used" part of the app list.
const MOST_USED: usize = 5;

fn usage_path() -> std::path::PathBuf {
    kromashell_config::data_dir().join("launches.json")
}

fn command(name: &str, desc: &str, glyph: char, kind: Kind) -> Item {
    Item {
        kind,
        title: name.to_string(),
        subtitle: desc.to_string(),
        glyph,
        tag: "",
        group: 0,
    }
}

impl LauncherState {
    /// The app a click on the launcher would open: in the search results or
    /// anywhere in the home view.
    pub fn app_of(&self, action: &Action) -> Option<String> {
        match action {
            Action::LauncherApp(id) => Some(id.clone()),
            Action::LauncherRun(index) => match &self.items.get(*index)?.kind {
                Kind::App(id) => Some(id.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn set_status(&mut self, status: Status) {
        self.status = Some((status, Instant::now()));
    }

    /// Whether something in it moves on its own now (frames are needed): a
    /// wallpaper's card growing, or a command's status.
    pub fn animating(&self, now: Instant) -> bool {
        let growing = self.gallery.as_ref().is_some_and(|g| g.moving(now));
        let status = self.status.as_ref().is_some_and(|(status, since)| {
            matches!(status, Status::Working(_))
                || now.saturating_duration_since(*since) < STATUS_SHOWN + Duration::from_millis(300)
        });
        growing || status
    }

    pub fn clear(&mut self) {
        self.renaming = None;
        self.view = View::Categories;
        self.list_first = 0;
        self.query.clear();
        self.selected = 0;
        self.first = 0;
    }

    pub fn type_text(&mut self, text: &str) {
        self.query.push_str(text);
        self.selected = 0;
        self.first = 0;
    }

    pub fn backspace(&mut self, word: bool) {
        if word {
            let trimmed = self.query.trim_end().len();
            self.query.truncate(trimmed);
            let cut = self
                .query
                .rfind(|c: char| c.is_whitespace() || c == '>')
                .map_or(0, |i| i + 1);
            self.query.truncate(cut);
        } else {
            self.query.pop();
        }
        self.selected = 0;
        self.first = 0;
    }

    /// Rows of results that fit at once.
    fn shown(&self) -> usize {
        match self.fit.get() {
            0 => 8,
            fit => fit,
        }
    }

    /// Moves the selection, and the rows shown after it.
    pub fn move_selection(&mut self, delta: i32) {
        if self.items.is_empty() {
            return;
        }
        let last = self.items.len() as i32 - 1;
        self.selected = (self.selected as i32 + delta).clamp(0, last) as usize;
        self.follow_selection();
    }

    /// A page up (−1) or down (1).
    pub fn page(&mut self, delta: i32) {
        let page = if self.in_gallery() {
            gallery::COLUMNS * gallery::ROWS
        } else {
            self.shown()
        };
        self.move_selection(delta * page as i32);
    }

    /// Scrolls just enough for the selection to show: by whole rows of
    /// cards in the gallery, by rows of results elsewhere.
    fn follow_selection(&mut self) {
        let (columns, rows) = if self.in_gallery() {
            (gallery::COLUMNS, gallery::ROWS)
        } else {
            (1, self.shown())
        };
        let row = self.selected / columns;
        let first = self.first / columns;
        let first = first.clamp((row + 1).saturating_sub(rows), row);
        self.first = first * columns;
        if let Some(gallery) = &mut self.gallery {
            gallery.touched();
        }
    }

    /// Whether the wallpaper cards show instead of rows.
    pub fn in_gallery(&self) -> bool {
        self.gallery.as_ref().is_some_and(|g| !g.is_empty())
    }

    /// The wheel: the rows move, and the selection stays among them.
    pub fn scroll(&mut self, delta: i32) {
        if self.in_gallery() {
            // A row of cards at a time, the selection going with it.
            self.move_selection(delta * gallery::COLUMNS as i32);
            return;
        }
        let shown = self.shown();
        let max_first = self.items.len().saturating_sub(shown) as i32;
        self.first = (self.first as i32 + delta).clamp(0, max_first) as usize;
        self.selected = self
            .selected
            .clamp(self.first, self.first + shown.saturating_sub(1))
            .min(self.items.len().saturating_sub(1));
    }

    /// Counts a launch of `id`, so it rises among the frequent apps.
    pub fn record(&mut self, id: &str) {
        self.load_usage();
        *self.usage.entry(id.to_string()).or_insert(0) += 1;
        if let Ok(text) = serde_json::to_string(&self.usage) {
            let path = usage_path();
            if let Some(folder) = path.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = std::fs::write(path, text);
        }
    }

    fn load_usage(&mut self) {
        if self.usage_loaded {
            return;
        }
        self.usage_loaded = true;
        if let Ok(text) = std::fs::read_to_string(usage_path()) {
            self.usage = serde_json::from_str(&text).unwrap_or_default();
        }
    }

    /// Builds the home view: the grid, "Most used" and the A–Z list.
    fn build_home(&mut self, apps: &[App]) {
        self.load_usage();
        let item = |app: &App| Item {
            kind: Kind::App(app.id.clone()),
            title: app.name.clone(),
            subtitle: String::new(),
            glyph: icons::APPS,
            tag: "",
            group: 0,
        };
        let mut alphabetical: Vec<&App> = apps.iter().collect();
        alphabetical.sort_by_key(|app| app.name.to_lowercase());
        // Launches from here weigh more than Windows' record of runs and
        // minutes in focus.
        let score = |app: &&App| {
            self.usage.get(&app.id).copied().unwrap_or(0) * 5
                + self.windows_usage.get(&app.id).copied().unwrap_or(0)
        };
        let pins: Vec<&App> = self
            .taskbar
            .iter()
            .filter_map(|id| apps.iter().find(|app| &app.id == id))
            .collect();
        let is_pin = |app: &&App| pins.iter().any(|p| p.id == app.id);
        let mut used: Vec<&App> = alphabetical
            .iter()
            .copied()
            .filter(|a| score(a) > 0 && !is_helper(&a.name))
            .collect();
        used.sort_by_key(|app| std::cmp::Reverse(score(app)));
        // "Most used" leaves out the pins, which lead the grid anyway.
        let most: Vec<&App> = used
            .iter()
            .copied()
            .filter(|a| !is_pin(a))
            .take(MOST_USED)
            .collect();
        // The grid: the taskbar's pins, then what is used most, then well
        // known apps, then the rest; never help files or uninstallers.
        let mut pinned: Vec<&App> = pins.clone();
        let well_known = alphabetical
            .iter()
            .copied()
            .filter(|a| is_well_known(&a.id));
        let rest = alphabetical.iter().copied().filter(|a| !is_helper(&a.name));
        for app in used
            .iter()
            .copied()
            .filter(|a| !most.iter().any(|m| m.id == a.id))
            .chain(well_known)
            .chain(rest)
        {
            if pinned.len() >= GRID_COLUMNS * GRID_ROWS {
                break;
            }
            if !pinned.iter().any(|p| p.id == app.id) {
                pinned.push(app);
            }
        }
        self.pinned = pinned.into_iter().map(item).collect();
        let mut list = Vec::new();
        let mut letter = String::new();
        // Help files and uninstallers stay reachable by searching.
        for app in alphabetical.into_iter().filter(|a| !is_helper(&a.name)) {
            let first = app
                .name
                .chars()
                .next()
                .filter(|c| c.is_alphabetic())
                .map_or("#".to_string(), |c| c.to_uppercase().collect());
            if first != letter {
                letter = first.clone();
                list.push(Row::Header(first));
            }
            list.push(Row::App(item(app)));
        }
        self.list = list;
        self.list_first = self.list_first.min(self.list.len().saturating_sub(1));
        if self.list_focus.get() >= self.list.len() {
            self.list_focus.set(0);
        }
        // Categories: most used first inside each.
        let mut ranked: Vec<&App> = apps.iter().filter(|a| !is_helper(&a.name)).collect();
        ranked.sort_by_key(|app| (std::cmp::Reverse(score(app)), app.name.to_lowercase()));
        self.categories = categories::ALL
            .iter()
            .map(|&category| {
                let items: Vec<Item> = ranked
                    .iter()
                    .copied()
                    .filter(|app| categories::classify(&app.name, &app.id) == category)
                    .map(item)
                    .collect();
                (category, items)
            })
            .filter(|(_, items)| !items.is_empty())
            .collect();
    }

    /// Scrolls the A–Z list, or a category's grid, by `delta` rows.
    pub fn scroll_list(&mut self, delta: i32) {
        let rows = match self.view {
            View::Categories => 0,
            View::List => self.list.len(),
            View::Category(i) => self
                .categories
                .get(i)
                .map_or(0, |(_, items)| items.len().div_ceil(CATEGORY_COLUMNS)),
        };
        let last = rows.saturating_sub(1) as i32;
        self.list_first = (self.list_first as i32 + delta).clamp(0, last) as usize;
    }

    /// Shows `view` in the home view, from its top.
    pub fn show(&mut self, view: View) {
        self.view = view;
        self.list_first = 0;
        self.list_focus.set(0);
    }

    /// Moves the selection on the home grid.
    pub fn move_grid(&mut self, dx: i32, dy: i32) {
        if self.items.is_empty() {
            return;
        }
        let last = self.items.len() as i32 - 1;
        let next = self.selected as i32 + dx + dy * GRID_COLUMNS as i32;
        self.selected = next.clamp(0, last) as usize;
    }

    /// Rebuilds the rows for the current query.
    pub fn refresh(&mut self, apps: &[App], config: &Config) {
        let prefix = config.launcher.action_prefix.as_str();
        let query = self.query.clone();
        self.home = query.trim().is_empty();
        if self.home {
            self.gallery = None;
            self.build_home(apps);
            self.items = self.pinned.clone();
            self.selected = self.selected.min(self.items.len().saturating_sub(1));
            self.first = 0;
            return;
        }
        self.items =
            if let Some(rest) = query.strip_prefix(prefix) {
                let (name, argument) = split_command(rest);
                if argument.is_none() || name != "wallpaper" {
                    self.gallery = None;
                }
                if let ("wallpaper", Some(filter)) = (name.as_str(), argument) {
                    return self.show_gallery(filter, config);
                }
                match (name.as_str(), argument) {
                    ("keyboard", Some(filter)) => self.languages(filter),
                    ("rename", Some(name)) if self.renaming.is_some() => {
                        let old = self.renaming.as_ref().map_or("", |(_, shown)| shown);
                        vec![rename_row(old, name)]
                    }
                    _ => commands(rest, config),
                }
            } else {
                self.gallery = None;
                let mut items = Vec::new();
                if config.launcher.enable_calculator && calc::looks_like_math(&query) {
                    items.push(calc_item(&query));
                }
                let web = Item {
                    kind: Kind::Run(Action::WebSearch(query.trim().to_string())),
                    title: text().search_web.replace("{}", query.trim()),
                    subtitle: String::new(),
                    glyph: icons::TRAVEL_EXPLORE,
                    tag: "",
                    group: 0,
                };
                items.extend(fuzzy::rank(&query, apps, |a| &a.search).into_iter().map(
                    |(app, _)| Item {
                        kind: Kind::App(app.id.clone()),
                        title: app.name.clone(),
                        subtitle: String::new(),
                        glyph: icons::APPS,
                        tag: "",
                        group: 0,
                    },
                ));
                items.push(web);
                items
            };
        self.selected = self.selected.min(self.items.len().saturating_sub(1));
        self.first = self.first.min(self.items.len().saturating_sub(1));
        self.follow_selection();
    }

    /// `>wallpaper `: the folder is listed as the gallery opens, starting on
    /// the wallpaper set now; what is typed then filters it.
    fn show_gallery(&mut self, filter: &str, config: &Config) {
        let opened = !self.gallery.as_ref().is_some_and(|g| g.is_of(config));
        let gallery = if opened {
            self.gallery.insert(Gallery::open(config))
        } else {
            self.gallery.get_or_insert_with(|| Gallery::open(config))
        };
        self.items = gallery.items(filter);
        if opened && let Some(index) = gallery.current_index(&self.items) {
            self.selected = index;
        }
        self.selected = self.selected.min(self.items.len().saturating_sub(1));
        self.follow_selection();
    }

    /// `>keyboard `: the languages installed in Windows.
    fn languages(&self, filter: &str) -> Vec<Item> {
        let query = fuzzy::fold(filter.trim());
        let mut items: Vec<Item> = self
            .layouts
            .iter()
            .filter(|(_, name)| fuzzy::score(&query, &fuzzy::fold(name)).is_some())
            .map(|(handle, name)| {
                let on = *handle == self.layout;
                command(
                    name,
                    if on { word("wall_current") } else { "" },
                    if on {
                        icons::CHECK
                    } else {
                        icons::TRAVEL_EXPLORE
                    },
                    Kind::Run(Action::SetKeyboard(*handle)),
                )
            })
            .collect();
        items.push(command(
            word("keyboard_settings"),
            "",
            icons::SETTINGS,
            Kind::Run(Action::OpenKeyboardSettings),
        ));
        items
    }

    /// What running row `index` does: an action for the app, or `None`
    /// when it only changed the query (the caller refreshes).
    pub fn run(&mut self, index: usize, config: &Config) -> Option<Action> {
        let item = self.items.get(index)?.clone();
        match item.kind {
            Kind::App(id) => Some(Action::Launch(id)),
            Kind::Calc(result) => Some(Action::CopyText(result)),
            Kind::Complete(text) => {
                self.query = format!("{}{text}", config.launcher.action_prefix);
                self.selected = 0;
                self.first = 0;
                None
            }
            Kind::Run(action) => Some(action),
        }
    }
}

/// The row that renames a desktop item to what is typed, or says why not.
fn rename_row(old: &str, typed: &str) -> Item {
    let typed = typed.trim();
    let from = word("rename_from").replace("{}", old);
    if desktop_items::valid_name(typed) {
        let run = Kind::Run(Action::RenameItem(typed.to_string()));
        return command(typed, &from, icons::EDIT, run);
    }
    let problem = word(if typed.is_empty() {
        "rename_type_name"
    } else {
        "rename_invalid"
    });
    let again = Kind::Complete(format!("rename {typed}"));
    command(problem, &from, icons::EDIT, again)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_desktop_item_is_renamed_from_its_own_row_only() {
        let config = Config::default();
        let mut launcher = LauncherState {
            query: format!("{}rename Notas 2", config.launcher.action_prefix),
            ..Default::default()
        };
        let rename = Kind::Run(Action::RenameItem("Notas 2".into()));
        launcher.refresh(&[], &config);
        assert!(launcher.items.iter().all(|item| item.kind != rename));

        launcher.renaming = Some(("c:\\notas.txt".into(), "Notas".into()));
        launcher.refresh(&[], &config);
        assert_eq!(launcher.items.len(), 1);
        assert_eq!(launcher.items[0].kind, rename);

        launcher.query = format!("{}rename a/b", config.launcher.action_prefix);
        launcher.refresh(&[], &config);
        assert!(matches!(launcher.items[0].kind, Kind::Complete(_)));

        launcher.clear();
        assert_eq!(launcher.renaming, None);
    }

    #[test]
    fn apps_can_be_dragged_with_or_without_a_search() {
        let launcher = LauncherState {
            items: vec![
                command("a", "", 'a', Kind::App("one".into())),
                command("b", "", 'b', Kind::Run(Action::OpenSettings)),
            ],
            ..Default::default()
        };
        let app = |action: Action| launcher.app_of(&action);
        assert_eq!(
            app(Action::LauncherApp("two".into())).as_deref(),
            Some("two")
        );
        assert_eq!(app(Action::LauncherRun(0)).as_deref(), Some("one"));
        assert_eq!(app(Action::LauncherRun(1)), None);
        assert_eq!(app(Action::LauncherRun(9)), None);
    }

    fn rows(count: usize) -> LauncherState {
        let item = || command("row", "", icons::APPS, Kind::Complete(String::new()));
        LauncherState {
            items: (0..count).map(|_| item()).collect(),
            fit: Cell::new(5),
            ..Default::default()
        }
    }

    #[test]
    fn the_selection_reaches_the_last_row_and_stays_in_view() {
        let mut launcher = rows(12);
        for _ in 0..20 {
            launcher.move_selection(1);
            let shown = launcher.first..launcher.first + 5;
            assert!(shown.contains(&launcher.selected));
        }
        assert_eq!((launcher.selected, launcher.first), (11, 7));
        launcher.page(-1);
        assert_eq!((launcher.selected, launcher.first), (6, 6));
        launcher.page(-9);
        assert_eq!((launcher.selected, launcher.first), (0, 0));
    }

    #[test]
    fn the_wheel_never_leaves_the_selection_out_of_the_list() {
        let mut launcher = rows(3);
        launcher.scroll(1);
        assert!(launcher.selected < 3 && launcher.first == 0);
        let mut launcher = rows(0);
        launcher.scroll(1);
        assert_eq!(launcher.selected, 0);
    }

    #[test]
    fn the_gallery_scrolls_past_its_first_rows() -> std::io::Result<()> {
        let dir = std::env::temp_dir().join(format!("kromashell-gallery-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        for n in 0..23 {
            std::fs::write(dir.join(format!("wall-{n:02}.png")), b"x")?;
        }
        let mut config = Config::default();
        config.paths.wallpaper_dir = dir.to_string_lossy().into_owned();
        let mut launcher = LauncherState {
            query: ">Wallpaper ".into(),
            ..Default::default()
        };
        launcher.refresh(&[], &config);
        assert!(launcher.in_gallery());
        assert_eq!(launcher.items.len(), 23);
        // Wheel: a row of cards at a time, down to the last one.
        for _ in 0..10 {
            launcher.scroll(1);
        }
        assert_eq!(launcher.selected, 22);
        // Six rows of four; the last three show.
        assert_eq!(launcher.first, 12);
        // Typing filters what was listed.
        launcher.type_text("07");
        launcher.refresh(&[], &config);
        assert_eq!(launcher.items.len(), 1);
        std::fs::remove_dir_all(&dir)?;
        launcher.clear();
        launcher.refresh(&[], &config);
        assert!(launcher.home && launcher.gallery.is_none());
        Ok(())
    }

    #[test]
    fn commands_are_unique_and_found_by_id_in_any_case() {
        let config = Config::default();
        let all = commands::catalogue(&config);
        let mut ids: Vec<_> = all.iter().map(|item| item.tag).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), all.len());
        for item in &all {
            let found = commands(&item.tag.to_uppercase(), &config);
            assert_eq!(found.first().map(|i| i.tag), Some(item.tag));
            // No word was left without its text.
            assert!(!item.title.contains('_'), "{}", item.title);
            assert!(!item.subtitle.contains('_'), "{}", item.subtitle);
        }
        // A shortcut may not end the session.
        assert!(by_id("neon", &config).is_some());
        assert!(by_id("shutdown", &config).is_none());
    }
}
