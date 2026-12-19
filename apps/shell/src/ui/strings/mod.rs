//! User-facing text. Follows the Windows display language unless
//! `general.language` picks one. Languages without a table fall back to
//! English; dates and weekday names always come from Windows' locale data.

use std::sync::atomic::{AtomicU8, Ordering};

use kromashell_config::Language;

mod en;
mod es;
mod fr;
mod pt;

pub struct Strings {
    pub launcher_placeholder: &'static str,
    pub no_results: &'static str,
    pub everything: &'static str,
    pub view_list: &'static str,
    pub apps_count: &'static str,
    pub cat_social: &'static str,
    pub cat_productivity: &'static str,
    pub cat_creativity: &'static str,
    pub cat_entertainment: &'static str,
    pub cat_games: &'static str,
    pub cat_development: &'static str,
    pub cat_utilities: &'static str,
    pub cat_other: &'static str,
    pub search_web: &'static str,
    pub pinned: &'static str,
    pub all_apps: &'static str,
    pub calculator: &'static str,
    pub copy_result: &'static str,
    pub action_calc: &'static str,
    pub action_wallpaper: &'static str,
    pub action_variant: &'static str,
    pub action_dark: &'static str,
    pub action_light: &'static str,
    pub action_lock: &'static str,
    pub action_logout: &'static str,
    pub action_sleep: &'static str,
    pub action_shutdown: &'static str,
    pub action_reboot: &'static str,
    pub action_settings: &'static str,
    pub action_quit: &'static str,
    pub action_calc_desc: &'static str,
    pub action_variant_desc: &'static str,
    pub action_dark_desc: &'static str,
    pub action_light_desc: &'static str,
    pub action_lock_desc: &'static str,
    pub action_logout_desc: &'static str,
    pub action_sleep_desc: &'static str,
    pub action_shutdown_desc: &'static str,
    pub action_reboot_desc: &'static str,
    pub action_settings_desc: &'static str,
    pub action_quit_desc: &'static str,
    pub nothing_playing: &'static str,
    pub os_build: &'static str,
    /// The background apps bubble.
    pub tray_close: &'static str,
    /// The bubble about a newer version.
    pub update_title: &'static str,
    /// The right-click menu of an app in the bar or the launcher.
    pub pin_to_bar: &'static str,
    pub unpin_from_bar: &'static str,
    pub new_window: &'static str,
    pub close_window: &'static str,
    pub close_windows: &'static str,
    /// The bar's right-click menu on empty space.
    pub task_manager: &'static str,
    /// The launcher's menu entry that opens an app as administrator.
    pub run_as_admin: &'static str,
    /// The desktop's widgets.
    pub notes_hint: &'static str,
    pub w_clock: &'static str,
    pub w_music: &'static str,
    pub w_calendar: &'static str,
    pub w_notes: &'static str,
    pub w_system: &'static str,
    pub desk_done: &'static str,
    pub desk_edit: &'static str,
    pub desk_remove: &'static str,
    pub action_desktop: &'static str,
    pub action_desktop_desc: &'static str,
    pub unknown_artist: &'static str,
    pub up_for: &'static str,
    pub cpu: &'static str,
    pub memory: &'static str,
    pub storage: &'static str,
    pub day: &'static str,
    pub days: &'static str,
    pub hour: &'static str,
    pub hours: &'static str,
    pub minute: &'static str,
    pub minutes: &'static str,
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set_language(language: Language) {
    use kromashell_shell::system::{UiLanguage, ui_language};
    let resolved = match language {
        Language::System => match ui_language() {
            UiLanguage::Spanish => 1,
            UiLanguage::French => 2,
            UiLanguage::Portuguese => 3,
            _ => 0,
        },
        Language::Es => 1,
        Language::Fr => 2,
        Language::Pt => 3,
        _ => 0,
    };
    CURRENT.store(resolved, Ordering::Relaxed);
}

pub fn text() -> &'static Strings {
    match CURRENT.load(Ordering::Relaxed) {
        1 => &es::STRINGS,
        2 => &fr::STRINGS,
        3 => &pt::STRINGS,
        _ => &en::STRINGS,
    }
}

/// The language the shell speaks: 0 English, 1 Spanish, 2 French, 3
/// Portuguese.
pub fn language() -> u8 {
    CURRENT.load(Ordering::Relaxed)
}

/// Words for the desktop's menus: widget styles, parts, colours,
/// backgrounds and the rest, by key, in the current language. Unknown keys
/// come back as given.
pub fn word(key: &str) -> &str {
    let found = match CURRENT.load(Ordering::Relaxed) {
        1 => es::word(key),
        2 => fr::word(key),
        3 => pt::word(key),
        _ => en::word(key),
    };
    found.unwrap_or(key)
}
