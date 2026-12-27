use kromashell_config::Config;
use kromashell_core::{calc, fuzzy};
use kromashell_shell::{session, wallpaper::Folder};

use crate::{
    actions::Action,
    icons,
    strings::{text, word},
};

use super::{Item, Kind, command};

pub(super) fn calc_item(expression: &str) -> Item {
    let result = calc::eval(expression).map(calc::format).unwrap_or_default();
    Item {
        kind: Kind::Calc(result.clone()),
        title: format!("{} = {result}", expression.trim()),
        subtitle: text().copy_result.to_string(),
        glyph: icons::CALCULATE,
        tag: "",
        group: 0,
    }
}

/// `wallpaper sea` → `wallpaper` and `sea`; without a space there is no
/// argument yet. Commands are written in any case.
pub(super) fn split_command(rest: &str) -> (String, Option<&str>) {
    let rest = rest.trim_start();
    match rest.split_once(' ') {
        Some((name, argument)) => (fuzzy::fold(name), Some(argument)),
        None => (fuzzy::fold(rest), None),
    }
}

/// The command with this id (`neon`), for shortcuts; none that ends the
/// session, which one key pressed by mistake must not do.
pub fn by_id(id: &str, config: &Config) -> Option<Item> {
    catalogue(config)
        .into_iter()
        .find(|item| item.tag == id && item.group != ENDING)
}

/// The groups commands show in, with a line between them. Those that end
/// the session take the error colour.
pub(super) const WALLPAPERS: u8 = 1;
pub(super) const LOOK: u8 = 2;
pub(super) const DESKTOP: u8 = 3;
pub(super) const TOOLS: u8 = 4;
pub(super) const SESSION: u8 = 5;
pub(super) const ENDING: u8 = 6;

/// Every command. Ids are in English and work in every language ("wall",
/// "shut"), beside the names.
pub(super) fn catalogue(config: &Config) -> Vec<Item> {
    use crate::actions::Desk;
    let s = text();
    let folder = kromashell_shell::wallpaper::folder(&config.paths.wallpaper_dir);
    // Says whether the wallpapers folder has been chosen.
    let wallpapers = match &folder {
        Folder::Chosen(path) => word("wall_folder_is").replace("{}", &path.to_string_lossy()),
        Folder::Missing(path) => word("wall_folder_missing").replace("{}", &path.to_string_lossy()),
        Folder::Pictures(_) | Folder::None => word("wall_folder_unset").into(),
    };
    let complete = |text: &str| Kind::Complete(text.into());
    let session = |action| Kind::Run(Action::Session(action));
    let mut all = Vec::new();
    let mut add = |group: u8, tag: &'static str, title: &str, about: &str, glyph, kind| {
        all.push(Item {
            tag,
            group,
            ..command(title, about, glyph, kind)
        });
    };
    add(
        WALLPAPERS,
        "wallpaper",
        s.action_wallpaper,
        &wallpapers,
        icons::WALLPAPER,
        complete("wallpaper "),
    );
    add(
        WALLPAPERS,
        "next",
        word("cmd_next_wallpaper"),
        word("cmd_next_wallpaper_desc"),
        icons::SKIP_NEXT,
        Kind::Run(Action::NextWallpaper),
    );
    add(
        WALLPAPERS,
        "live",
        word("cmd_live"),
        word("cmd_live_desc"),
        icons::MOVIE,
        Kind::Run(Action::PickLiveWallpaper),
    );
    add(
        WALLPAPERS,
        "music",
        word(if config.desktop.music_wallpaper {
            "music_wall_take_off"
        } else {
            "music_wall"
        }),
        word("music_wall_desc"),
        icons::MUSIC_NOTE,
        Kind::Run(Action::ToggleMusicWall),
    );
    if !config.desktop.live_wallpaper.is_empty() {
        add(
            WALLPAPERS,
            "still",
            word("live_wallpaper_off"),
            word("cmd_still_desc"),
            icons::CLOSE,
            Kind::Run(Action::StopLiveWallpaper),
        );
    }
    add(
        WALLPAPERS,
        "walls",
        word("wall_choose_folder"),
        word("cmd_walls_desc"),
        icons::FOLDER,
        Kind::Run(Action::ChooseWallpaperFolder),
    );
    add(
        LOOK,
        "dark",
        s.action_dark,
        s.action_dark_desc,
        icons::DARK_MODE,
        Kind::Run(Action::SetMode(true)),
    );
    add(
        LOOK,
        "light",
        s.action_light,
        s.action_light_desc,
        icons::LIGHT_MODE,
        Kind::Run(Action::SetMode(false)),
    );
    add(
        LOOK,
        "variant",
        s.action_variant,
        s.action_variant_desc,
        icons::PALETTE,
        complete("variant "),
    );
    add(
        LOOK,
        "neon",
        word("neon_frame"),
        word(if config.appearance.neon_frame {
            "neon_turn_off"
        } else {
            "neon_turn_on"
        }),
        icons::BRIGHTNESS_HIGH,
        Kind::Run(Action::ToggleNeon),
    );
    add(
        LOOK,
        "glass",
        word("liquid_glass"),
        word("liquid_glass_desc"),
        icons::WATER_DROP,
        Kind::Run(Action::ToggleLiquidGlass),
    );
    add(
        DESKTOP,
        "widgets",
        s.action_desktop,
        s.action_desktop_desc,
        icons::SCHEDULE,
        Kind::Run(Action::Desk(Desk::Edit(true))),
    );
    add(
        DESKTOP,
        "icons",
        word("cmd_icons"),
        word(if config.desktop.icons {
            "cmd_icons_hide"
        } else {
            "cmd_icons_show"
        }),
        icons::IMAGE,
        Kind::Run(Action::ToggleDesktopIcons),
    );
    add(
        DESKTOP,
        "folder",
        word("new_folder"),
        word("new_folder_desc"),
        icons::APPS,
        complete("folder "),
    );
    add(
        TOOLS,
        "calc",
        s.action_calc,
        s.action_calc_desc,
        icons::CALCULATE,
        complete("calc "),
    );
    add(
        TOOLS,
        "keyboard",
        word("keyboard_title"),
        word("cmd_keyboard_desc"),
        icons::TRAVEL_EXPLORE,
        complete("keyboard "),
    );
    add(
        TOOLS,
        "screenshot",
        word("cmd_screenshot"),
        word("cmd_screenshot_desc"),
        icons::SCREENSHOT_REGION,
        Kind::Run(Action::Screenshot),
    );
    add(
        TOOLS,
        "dashboard",
        word("cmd_dashboard"),
        word("cmd_dashboard_desc"),
        icons::GRAPHIC_EQ,
        Kind::Run(Action::ToggleDashboard),
    );
    add(
        TOOLS,
        "tasks",
        s.task_manager,
        word("cmd_tasks_desc"),
        icons::MEMORY,
        Kind::Run(Action::TaskManager),
    );
    add(
        TOOLS,
        "settings",
        s.action_settings,
        s.action_settings_desc,
        icons::SETTINGS,
        Kind::Run(Action::OpenSettings),
    );
    add(
        SESSION,
        "lock",
        s.action_lock,
        s.action_lock_desc,
        icons::LOCK,
        session(session::Action::Lock),
    );
    add(
        SESSION,
        "sleep",
        s.action_sleep,
        s.action_sleep_desc,
        icons::BEDTIME,
        session(session::Action::Sleep),
    );
    add(
        ENDING,
        "logout",
        s.action_logout,
        s.action_logout_desc,
        icons::LOGOUT,
        session(session::Action::Logout),
    );
    add(
        ENDING,
        "reboot",
        s.action_reboot,
        s.action_reboot_desc,
        icons::RESTART_ALT,
        session(session::Action::Reboot),
    );
    add(
        ENDING,
        "shutdown",
        s.action_shutdown,
        s.action_shutdown_desc,
        icons::POWER_SETTINGS_NEW,
        session(session::Action::Shutdown),
    );
    add(
        ENDING,
        "windows",
        word("return_windows"),
        word("return_windows_desc"),
        icons::LOGOUT,
        Kind::Run(Action::ReturnToWindows),
    );
    add(
        ENDING,
        "quit",
        s.action_quit,
        s.action_quit_desc,
        icons::CLOSE,
        Kind::Run(Action::Quit),
    );
    all
}

pub(super) fn commands(rest: &str, config: &Config) -> Vec<Item> {
    let s = text();
    match split_command(rest) {
        (name, Some(argument)) if name == "calc" => {
            return if argument.trim().is_empty() {
                vec![command(
                    s.calculator,
                    s.action_calc_desc,
                    icons::CALCULATE,
                    Kind::Complete("calc ".into()),
                )]
            } else {
                vec![calc_item(argument)]
            };
        }
        // `>folder Games`: a new app folder in the bar.
        (name, Some(argument)) if name == "folder" => {
            let name = argument.trim();
            return vec![if name.is_empty() {
                command(
                    word("folder_type_name"),
                    word("new_folder_desc"),
                    icons::APPS,
                    Kind::Complete("folder ".into()),
                )
            } else {
                command(
                    name,
                    word("folder_create"),
                    icons::APPS,
                    Kind::Run(Action::CreateFolder(name.to_string())),
                )
            }];
        }
        (name, Some(argument)) if name == "variant" => {
            return kromashell_theme::Variant::ALL
                .iter()
                .filter(|v| {
                    fuzzy::score(&fuzzy::fold(argument.trim()), &fuzzy::fold(v.id())).is_some()
                })
                .map(|v| {
                    let on = config.theme.variant == v.id();
                    command(
                        v.id(),
                        if on { word("wall_current") } else { "" },
                        if on { icons::CHECK } else { icons::PALETTE },
                        Kind::Run(Action::SetVariant(v.id().to_string())),
                    )
                })
                .collect();
        }
        _ => {}
    }
    let query = fuzzy::fold(rest.trim());
    let mut ranked: Vec<(i32, Item)> = catalogue(config)
        .into_iter()
        .filter_map(|item| {
            let by_name = fuzzy::score(&query, &fuzzy::fold(&item.title));
            let by_id = fuzzy::score(&query, item.tag);
            by_name.max(by_id).map(|score| (score, item))
        })
        .collect();
    if !query.is_empty() {
        ranked.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    }
    ranked.into_iter().map(|(_, item)| item).collect()
}

// ---- The start menu -------------------------------------------------------
//
// Frosted glass, one column, compact:
//
// ┌──────────────────────────────────────────────────────┐
// │ [ 🔍 Search apps and commands                      ] │
// │ Pinned                                               │
// │  ▣    ▣    ▣    ▣    ▣    ▣                          │
// │  ▣    ▣    ▣    ▣    ▣    ▣                          │
// │ All                          [ Categories | A–Z ]    │
// │ ┌──────┐ ┌──────┐ ┌──────┐ ┌──────┐                  │
// │ │ ▣ ▣  │ │ ▣ ▣  │ │ ▣ ▣  │ │ ▣ ▣  │  a category: its │
// │ │ ▣ +5 │ │ ▣ ▣  │ │ ▣    │ │ ▣ ▣  │  first apps and  │
// │ └Games─┘ └──────┘ └──────┘ └──────┘  how many more   │
// │ ┌──────┐ ┌──────┐ ┌──────┐ ┌──────┐                  │
// │ └──────┘ └──────┘ └──────┘ └──────┘                  │
// ├──────────────────────────────────────────────────────┤
// │ (●) Name                    ✂  📋  ☺ │ 📁  ⚙  ⏻      │
// └──────────────────────────────────────────────────────┘
//
// A category opens in place as a grid; "A–Z" lists every app; typing
// shows the matches instead.
