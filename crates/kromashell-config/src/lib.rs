//! The shell's configuration, `%APPDATA%\KromaShell\shell.json`.
//!
//! Every field has a default and missing fields take it, so a file only has
//! to name what it changes:
//!
//! ```json
//! { "border": { "thickness": 14 }, "bar": { "clock": { "showDate": true } } }
//! ```
//!
//! The running shell watches the file and applies changes live; Settings
//! writes it through [`update`].

mod defaults;
mod migrate;
mod schema;
mod store;

pub use defaults::{WIDGET_FONTS, WIDGET_PARTS, WIDGET_STYLES, widget_min_size, widget_size};
pub use schema::{
    Appearance, Bar, BarClock, BarFolder, BarPopouts, Border, CURRENT_VERSION, Config, Dashboard,
    Desktop, DesktopTheme, Entry, FenceSetting, FontConfig, FontFamily, GalleryStyle, General,
    Language, Launcher, Mode, Osd, Paths, Performance, Scale, SchemeSource, ScrollActions,
    Services, Session, Side, ThemeConfig, Transparency, Widget, Workspaces, swap_apps_and_name,
};
pub use store::{
    ConfigError, data_dir, default_path, load, load_or_default, parse_hex, patch, save, update,
    write_atomic,
};

#[cfg(test)]
mod tests {
    use std::{env, fs};

    use super::*;

    #[test]
    fn shortcuts_are_tidied_and_empty_ones_dropped() {
        let mut config = Config::default();
        for (id, keys) in [(" Wallpaper", "Ctrl+Shift+W "), ("next", ""), ("", "f8")] {
            config.launcher.shortcuts.insert(id.into(), keys.into());
        }
        let shortcuts = config.sanitized().launcher.shortcuts;
        assert_eq!(shortcuts.len(), 1);
        assert_eq!(shortcuts["wallpaper"], "ctrl+shift+w");
    }

    #[test]
    fn apps_and_name_swap_both_ways() {
        let mut entries = super::Bar::default().entries;
        let ids = |e: &[super::Entry]| e.iter().map(|e| e.id.clone()).collect::<Vec<_>>();
        let before = ids(&entries);
        assert!(super::swap_apps_and_name(&mut entries));
        let after = ids(&entries);
        let at = |v: &[String], id: &str| v.iter().position(|x| x == id);
        assert_eq!(at(&after, "activeWindow"), at(&before, "workspaces"));
        assert_eq!(at(&after, "workspaces"), at(&before, "activeWindow"));
        assert!(super::swap_apps_and_name(&mut entries));
        assert_eq!(ids(&entries), before);
        let mut none: Vec<super::Entry> = Vec::new();
        assert!(!super::swap_apps_and_name(&mut none));
    }

    #[test]
    fn the_depth_style_becomes_the_switch() -> Result<(), serde_json::Error> {
        let config: Config = serde_json::from_str(
            r#"{"desktop":{"widgets":[{"kind":"clock","style":"depth","width":500}],
                "layouts":{"1x1":[{"kind":"clock","style":"depth"}]}}}"#,
        )?;
        let config = config.sanitized();
        for w in [
            &config.desktop.widgets[0],
            &config.desktop.layouts["1x1"][0],
        ] {
            assert!(w.in_depth());
            assert_eq!((w.style.as_str(), w.background.as_str()), ("huge", "none"));
        }
        assert_eq!(config.desktop.widgets[0].width, 500.0);
        Ok(())
    }

    #[test]
    fn every_style_is_designed_at_least_at_its_minimum() {
        for (kind, styles) in WIDGET_STYLES {
            for style in *styles {
                let (w, h) = widget_size(kind, style);
                let (min_w, min_h) = widget_min_size(kind, style);
                assert!(w >= min_w && h >= min_h, "{kind}/{style}");
            }
        }
    }

    #[test]
    fn partial_files_take_defaults() -> Result<(), serde_json::Error> {
        let config: Config = serde_json::from_str(
            r#"{"border":{"thickness":14},"bar":{"clock":{"showDate":true}}}"#,
        )?;
        assert_eq!(config.border.thickness, 14.0);
        assert_eq!(config.border.rounding, 25.0);
        assert!(config.bar.clock.show_date);
        assert!(config.bar.clock.show_icon);
        assert_eq!(config.desktop.icon_size, "medium");
        assert_eq!(config.desktop.icon_size_px(), 46);
        assert_eq!(config.bar.entries.len(), 11);
        assert_eq!(config.dashboard.sections.len(), 5);
        assert!(!config.dashboard.sections.iter().any(|id| id == "terminal"));
        Ok(())
    }

    #[test]
    fn custom_desktop_icon_size_is_clamped_to_supported_range() {
        let mut config = Config::default();
        config.desktop.icon_size = "custom".into();
        config.desktop.custom_icon_size = 100;

        let config = config.sanitized();

        assert_eq!(config.desktop.icon_size_px(), 64);
    }

    #[test]
    fn desktop_icon_presets_resolve_to_their_sizes() {
        let small = Desktop {
            icon_size: "small".into(),
            ..Desktop::default()
        };
        assert_eq!(small.icon_size_px(), 32);
        let large = Desktop {
            icon_size: "large".into(),
            ..Desktop::default()
        };
        assert_eq!(large.icon_size_px(), 64);
    }

    #[test]
    fn unknown_desktop_icon_size_uses_the_legacy_medium_size() {
        let mut config = Config::default();
        config.desktop.icon_size = "unknown".into();
        config.desktop.custom_icon_size = 4;

        let config = config.sanitized();

        assert_eq!(config.desktop.icon_size, "medium");
        assert_eq!(config.desktop.icon_size_px(), 46);
        assert_eq!(config.desktop.custom_icon_size, 16);
    }

    #[test]
    fn old_bar_lists_gain_the_weather_item() -> Result<(), serde_json::Error> {
        let config: Config = serde_json::from_str(
            r#"{"bar":{"entries":[{"id":"logo"},{"id":"clock"},{"id":"power","enabled":false}]}}"#,
        )?;
        let mut config = config.sanitized();
        let ids: Vec<&str> = config.bar.entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["logo", "music", "weather", "clock", "power"]);
        assert!(config.bar.entries[1].enabled);
        assert!(!config.bar.entries[2].enabled);
        // Once there, it stays where the user put it.
        config.bar.entries.swap(2, 0);
        let config = config.sanitized();
        assert_eq!(config.bar.entries.len(), 5);
        assert_eq!(config.bar.entries[0].id, "weather");
        Ok(())
    }

    #[test]
    fn round_trips() -> Result<(), serde_json::Error> {
        let config = Config::default();
        let back: Config = serde_json::from_str(&serde_json::to_string(&config)?)?;
        assert_eq!(back, config);
        Ok(())
    }

    #[test]
    fn custom_desktop_icon_size_round_trips_through_shell_json() -> Result<(), serde_json::Error> {
        let mut config = Config::default();
        config.desktop.icon_size = "custom".into();
        config.desktop.custom_icon_size = 37;

        let saved = serde_json::to_value(&config)?;
        assert_eq!(saved["desktop"]["iconSize"], "custom");
        assert_eq!(saved["desktop"]["customIconSize"], 37);
        let loaded: Config = serde_json::from_value(saved)?;
        assert_eq!(loaded.desktop, config.desktop);
        Ok(())
    }

    #[test]
    fn sanitizes_out_of_range_values() {
        let mut config = Config::default();
        config.border.thickness = 500.0;
        config.appearance.anim_scale = -1.0;
        config.dashboard.scale = 9.0;
        config.dashboard.lyrics_animation = "spin".into();
        config.appearance.neon_speed = 99.0;
        config.appearance.neon_width = 0.0;
        config.appearance.neon_height = 99.0;
        config.appearance.neon_expand = -2.0;
        config.appearance.neon_intensity = 99.0;
        let config = config.sanitized();
        assert_eq!(config.border.thickness, 60.0);
        assert_eq!(config.appearance.anim_scale, 0.0);
        assert_eq!(config.dashboard.scale, 1.5);
        assert_eq!(config.dashboard.lyrics_animation, "sweep");
        assert_eq!(config.appearance.neon_speed, 4.0);
        assert_eq!(config.appearance.neon_width, 0.25);
        assert_eq!(config.appearance.neon_height, 4.0);
        assert_eq!(config.appearance.neon_expand, 0.0);
        assert_eq!(config.appearance.neon_intensity, 2.0);
    }

    #[test]
    fn the_keyboard_switcher_turns_on_once() {
        let off = |version| {
            let mut config = Config {
                version,
                ..Config::default()
            };
            for entry in &mut config.bar.status_icons {
                entry.enabled = false;
            }
            config.sanitized()
        };
        // Saved by an older version: on, and saved as this one.
        let config = off(2);
        assert!(config.keyboard_switcher());
        assert_eq!(config.version, CURRENT_VERSION);
        // Turned off by the user since: it stays off.
        assert!(!off(CURRENT_VERSION).keyboard_switcher());
    }

    #[test]
    fn the_control_centre_takes_the_status_icons_once() {
        let saved = |version, session: bool| {
            let mut config = Config {
                version,
                ..Config::default()
            };
            config.session.enabled = session;
            for entry in &mut config.bar.status_icons {
                entry.enabled = true;
            }
            for entry in &mut config.bar.entries {
                entry.enabled = entry.id != "power";
            }
            config.sanitized()
        };
        let on = |config: &Config| {
            let icons = config.bar.status_icons.iter().filter(|e| e.enabled);
            icons.map(|e| e.id.clone()).collect::<Vec<_>>()
        };
        let power = |config: &Config| {
            let mut entries = config.bar.entries.iter();
            entries.any(|e| e.id == "power" && e.enabled)
        };
        let config = saved(3, true);
        assert_eq!(on(&config), ["kbLayout", "battery"]);
        assert!(power(&config));
        // Brought back by the user since: they stay. And without the control
        // centre they are the only way to the Wi-Fi.
        assert_eq!(on(&saved(CURRENT_VERSION, true)).len(), 7);
        let without = saved(3, false);
        assert_eq!(on(&without).len(), 7);
        assert!(!power(&without));
    }

    #[test]
    fn patch_merges_nested_objects() -> Result<(), ConfigError> {
        let dir = env::temp_dir().join(format!("kromashell-config-test-{}", std::process::id()));
        let path = dir.join("shell.json");
        let _ = fs::remove_file(&path);
        save(&path, &Config::default())?;
        let config = patch(
            &path,
            serde_json::json!({"bar": {"clock": {"showSeconds": true}}}),
        )?;
        assert!(config.bar.clock.show_seconds);
        assert!(config.bar.clock.show_icon);
        assert!(config.bar.persistent);
        let _ = fs::remove_dir_all(dir);
        Ok(())
    }

    #[test]
    fn patch_changes_the_bar_side_without_losing_the_rest() -> Result<(), ConfigError> {
        let dir = env::temp_dir().join(format!(
            "kromashell-config-side-test-{}",
            std::process::id()
        ));
        let path = dir.join("shell.json");
        let _ = fs::remove_file(&path);
        save(&path, &Config::default())?;
        let config = patch(&path, serde_json::json!({"bar": {"side": "bottom"}}))?;
        assert_eq!(config.bar.side, Side::Bottom);
        assert!(config.bar.persistent);
        let _ = fs::remove_dir_all(dir);
        Ok(())
    }

    #[test]
    fn parses_hex() {
        assert_eq!(parse_hex("#9ccbfb"), Some(0x9ccbfb));
        assert_eq!(parse_hex("zz"), None);
    }

    #[test]
    fn write_atomic_creates_and_replaces_without_leaving_temp_files() -> Result<(), std::io::Error>
    {
        let dir = env::temp_dir().join(format!(
            "kromashell-config-atomic-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("nested").join("data.json");
        write_atomic(&path, b"first")?;
        assert_eq!(fs::read(&path)?, b"first");
        write_atomic(&path, b"second")?;
        assert_eq!(fs::read(&path)?, b"second");
        let entries: Vec<_> = fs::read_dir(path.parent().unwrap_or(&dir))?.collect();
        assert_eq!(entries.len(), 1);
        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }
}
