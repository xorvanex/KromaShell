use std::{collections::BTreeMap, env, fs, fs::File, io::Write, path::PathBuf};

use kromashell_config::{BarFolder, Config, DesktopTheme, Widget};
use kromashell_shell::wallpaper::{self, Media};
use zip::ZipWriter;

use super::{
    archive::{
        EXTENSION, MANIFEST, NEWER, Reader, SCREEN_FORMAT, SetupDraft, THEME_FORMAT, What, Writer,
        is_kind, is_safe_entry, template_path, templates_in, write,
    },
    depth::is_key,
    look_at,
    portable::{
        LOOKS, dress_screen, keep_others, local, look_of, one_screen, portable, settle, text, wear,
    },
};

fn folder(name: &str) -> PathBuf {
    let folder = env::temp_dir().join(format!("kromashell-setup-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    let _ = fs::create_dir_all(&folder);
    folder
}

fn computer(user: &str) -> Vec<(&'static str, String)> {
    vec![
        (
            "<ks:desktop>",
            format!("C:\\Users\\{user}\\OneDrive\\Desktop"),
        ),
        ("<ks:user>", format!("C:\\Users\\{user}")),
    ]
}

fn lived_in() -> Config {
    let mut config = Config::default();
    config.theme.source_color = "#123456".into();
    config.bar.pins = Some(vec!["C:\\secret\\app.exe".into()]);
    config.bar.folders = vec![BarFolder {
        name: "secret".into(),
        apps: vec!["secret".into()],
    }];
    config.launcher.shortcuts = BTreeMap::from([("secret".into(), "ctrl+k".into())]);
    config.services.weather_location = "secret".into();
    config.paths.wallpaper_dir = "C:\\secret".into();
    let desktop = &mut config.desktop;
    desktop.icon_cells.insert("c:\\secret.lnk".into(), [1, 1]);
    desktop
        .icon_categories
        .insert("c:\\secret.lnk".into(), "secret".into());
    desktop.themes = vec![DesktopTheme {
        name: "secret".into(),
        ..DesktopTheme::default()
    }];
    desktop.widgets[0].kind = "notes".into();
    desktop.widgets[0].text = "secret".into();
    desktop.widgets[0].note = 987_654;
    desktop.widgets[0].x = 0.5;
    desktop.layout_key = "1920x1080".into();
    let widgets = desktop.widgets.clone();
    desktop.layouts.insert("1920x1080".into(), widgets);
    config
}

#[test]
fn a_template_of_a_screen_dresses_only_that_one() -> Result<(), String> {
    let folder = folder("screen");
    let own = folder.join("second.png");
    fs::write(&own, b"\x89PNG second").map_err(text)?;
    let widget = |kind: &str, screen: u32| Widget {
        kind: kind.into(),
        screen,
        width: 300.0,
        text: "secret".into(),
        note: 7,
        ..Widget::default()
    };
    let mut config = lived_in();
    config.desktop.layout_key = "1920x1080+960x540".into();
    config.desktop.widgets = vec![widget("clock", 0), widget("notes", 1)];
    let only = one_screen(&config, 1);
    let file = folder.join(format!("one.{EXTENSION}"));
    write(
        &file,
        SetupDraft {
            what: What::Screen,
            config: only,
            picture: Some(&own),
            fit: None,
            fonts: &[],
            depth: BTreeMap::new(),
            places: &[],
        },
    )?;
    let info = look_at(&file.to_string_lossy())?;
    assert!(info.one_screen && info.wallpaper && info.widgets == 1);
    assert_eq!(info.screens, ["960x540"]);
    let (_, manifest) = Reader::open(&file)?;
    assert_eq!(manifest.format, SCREEN_FORMAT);
    assert!(!manifest.config.to_string().contains("secret"));
    assert!(manifest.config.get("theme").is_none());

    let template = wear(&manifest.config, &Config::default())?;
    dress_screen(&mut config, &template, 0);
    let seen: Vec<_> = config
        .desktop
        .widgets
        .iter()
        .map(|w| (w.kind.as_str(), w.screen, w.width))
        .collect();
    assert_eq!(seen, [("notes", 1, 300.0), ("notes", 0, 600.0)]);
    keep_others(&mut config, "C:\\old.jpg");
    assert_eq!(config.desktop.own_wallpaper(1), "C:\\old.jpg");
    assert_eq!(config.desktop.screens.len(), 1);
    fs::remove_dir_all(folder).map_err(text)
}

#[test]
fn the_repositorys_templates_come_with_their_picture() {
    let list = serde_json::json!([
        {"type": "file", "name": "README.md", "size": 9},
        {"type": "file", "name": "blue-night.kromashell", "size": 5},
        {"type": "file", "name": "blue-night.png", "size": 3},
        {"type": "file", "name": "plain.kromashell", "size": 4},
        {"type": "dir", "name": "old.kromashell", "size": 0},
    ]);
    let found = templates_in(&list);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].name, "blue night");
    assert_eq!(found[0].preview.as_deref(), Some("blue-night.png"));
    assert_eq!(found[1].preview, None);
    assert!(templates_in(&serde_json::json!({"message": "no"})).is_empty());
    assert_eq!(
        template_path("año 1.kromashell").as_deref(),
        Some("/xorvanex/KromaShell/main/templates/a%C3%B1o%201.kromashell")
    );
    for bad in ["", "../x", "a/b", "a\\b", ".git"] {
        assert_eq!(template_path(bad), None, "{bad}");
    }
}

#[test]
fn the_users_folders_are_those_of_each_computer() -> Result<(), String> {
    let mut config = Config::default();
    config.paths.wallpaper_dir = "C:\\Users\\Ana\\Pictures".into();
    config.bar.pins = Some(vec![
        "shell:AppsFolder\\c:\\users\\ana\\App\\app.exe".into(),
        "C:\\Users\\Anabel\\app.exe".into(),
    ]);
    let icon = "c:\\users\\ana\\onedrive\\desktop\\game.url";
    config.desktop.icon_cells.insert(icon.into(), [2, 3]);
    let file = portable(&config, &computer("Ana"))?;
    assert!(!file.to_string().to_lowercase().contains("\\ana\\"));
    let there = local(file, &computer("Luis"))?;
    assert_eq!(there.paths.wallpaper_dir, "C:\\Users\\Luis\\Pictures");
    assert_eq!(
        there.bar.pins,
        Some(vec![
            "shell:AppsFolder\\C:\\Users\\Luis\\App\\app.exe".into(),
            "C:\\Users\\Anabel\\app.exe".into(),
        ])
    );
    let icon = "c:\\users\\luis\\onedrive\\desktop\\game.url";
    assert_eq!(there.desktop.icon_cells.get(icon), Some(&[2, 3]));
    Ok(())
}

#[test]
fn a_setup_comes_out_of_its_file_as_it_went_in() -> Result<(), String> {
    let folder = folder("whole");
    let file = |name: &str, bytes: &[u8]| {
        let path = folder.join(name);
        fs::write(&path, bytes).map_err(text).map(|()| path)
    };
    let picture = file("TranscodedWallpaper", b"\x89PNG picture")?;
    let video = file("loop.MP4", &[7; 5000])?;
    let font = file("Some Font.ttf", b"font")?;
    let mut config = Config::default();
    config.desktop.live_wallpaper = video.to_string_lossy().into_owned();
    config.bar.logo = folder.join("gone.png").to_string_lossy().into_owned();
    config.desktop.layout_key = "1920x1080".into();
    let widgets = config.desktop.widgets.clone();
    config.desktop.layouts.insert("1280x720".into(), widgets);
    let key = "ab".repeat(32);
    let depth = BTreeMap::from([(key.clone(), serde_json::json!({"custom": true}))]);
    let setup = folder.join(format!("mine.{EXTENSION}"));
    let places = computer("Ana");
    write(
        &setup,
        SetupDraft {
            what: What::Everything,
            config: config.clone(),
            picture: Some(&picture),
            fit: Some(4),
            fonts: &[("Some Font Bold (TrueType)".into(), font)],
            depth: depth.clone(),
            places: &places,
        },
    )?;

    let info = look_at(&setup.to_string_lossy())?;
    assert!(info.wallpaper && info.moves && !info.theme);
    assert_eq!(info.screens, ["1280x720", "1920x1080"]);

    let (mut reader, manifest) = Reader::open(&setup)?;
    assert_eq!((manifest.fit, &manifest.depth), (Some(4), &depth));
    assert_eq!(manifest.wallpaper.as_deref(), Some("files/wallpaper.png"));
    assert_eq!(manifest.logo, None);
    assert_eq!(reader.font(&manifest.fonts[0].file)?, b"font");
    let out = folder.join("out");
    let live = manifest.live.unwrap_or_default();
    let taken = reader.take(&live, &out, "animated")?;
    assert_eq!(fs::read(&taken).map_err(text)?, [7; 5000]);
    assert_eq!(wallpaper::media(&taken), Some(Media::Video));
    assert_eq!(reader.take(&live, &out, "animated")?, taken);
    assert_eq!(fs::read_dir(&out).map_err(text)?.count(), 1);
    let mut there = local(manifest.config, &computer("Luis"))?;
    assert_eq!(there.desktop.live_wallpaper, "");
    there.desktop.live_wallpaper = config.desktop.live_wallpaper.clone();
    there.bar.logo = config.bar.logo.clone();
    assert_eq!(there, config.sanitized());
    fs::remove_dir_all(folder).map_err(text)
}

#[test]
fn a_theme_has_the_look_and_nothing_of_the_user() -> Result<(), String> {
    let folder = folder("theme");
    let path = folder.join(format!("look.{EXTENSION}"));
    write(
        &path,
        SetupDraft {
            what: What::Theme,
            config: lived_in(),
            picture: None,
            fit: None,
            fonts: &[],
            depth: BTreeMap::new(),
            places: &[],
        },
    )?;
    let info = look_at(&path.to_string_lossy())?;
    assert!(info.theme);
    assert_eq!((info.widgets, info.screens), (2, vec!["1920x1080".into()]));
    let (reader, manifest) = Reader::open(&path)?;
    assert_eq!(manifest.format, THEME_FORMAT);
    let written = manifest.config.to_string();
    assert!(!written.contains("secret") && !written.contains("987654"));
    assert!(written.contains("#123456"));
    let whole = serde_json::to_value(Config::default()).map_err(text)?;
    for (section, keys) in LOOKS {
        for key in *keys {
            assert!(whole[section].get(key).is_some(), "{section}.{key}");
        }
    }
    drop(reader);
    fs::remove_dir_all(folder).map_err(text)
}

#[test]
fn a_text_goes_with_the_look_and_a_note_does_not() -> Result<(), String> {
    let written = |kind: &str| Widget {
        kind: kind.into(),
        text: format!("in {kind}"),
        ..Widget::default()
    };
    let mut config = Config::default();
    config.desktop.widgets = vec![written("text"), written("notes")];
    let texts = |config: &Config| -> Vec<String> {
        config
            .desktop
            .widgets
            .iter()
            .map(|w| w.text.clone())
            .collect()
    };
    let look = look_of(&serde_json::to_value(&config).map_err(text)?);
    assert_eq!(texts(&wear(&look, &Config::default())?), ["in text", ""]);
    let only = one_screen(&config, 0);
    assert_eq!(texts(&only), ["in text", ""]);
    let mut dressed = Config::default();
    dressed.desktop.widgets.clear();
    dress_screen(&mut dressed, &only, 0);
    assert_eq!(texts(&dressed), ["in text", ""]);
    Ok(())
}

#[test]
fn a_theme_leaves_what_is_the_users() -> Result<(), String> {
    let own = lived_in();
    let mut theme = Config::default();
    theme.theme.source_color = "#abcdef".into();
    theme.bar.pins = Some(vec!["theirs".into()]);
    theme.general.auto_update = !own.general.auto_update;
    theme.desktop.widgets[1].kind = "notes".into();
    theme.desktop.widgets[1].text = "theirs".into();
    let file = serde_json::to_value(&theme).map_err(text)?;
    let worn = wear(&file, &own)?;
    assert_eq!(worn.theme.source_color, "#abcdef");
    assert_eq!(worn.bar.pins, own.bar.pins);
    assert_eq!(worn.bar.folders, own.bar.folders);
    assert_eq!(worn.launcher, own.launcher);
    assert_eq!((&worn.general, &worn.paths), (&own.general, &own.paths));
    assert_eq!(worn.desktop.icon_cells, own.desktop.icon_cells);
    assert_eq!(worn.desktop.themes, own.desktop.themes);
    let note = &worn.desktop.widgets[1];
    assert_eq!((note.text.as_str(), note.note), ("secret", 987_654));
    Ok(())
}

#[test]
fn other_files_are_refused() -> Result<(), String> {
    let folder = folder("refused");
    let path = folder.join(format!("x.{EXTENSION}"));
    fs::write(&path, "not a zip").map_err(text)?;
    assert!(Reader::open(&path).is_err());
    let mut out = Writer(ZipWriter::new(File::create(&path).map_err(text)?));
    out.start(MANIFEST)?;
    out.0.write_all(br#"{"format": 4}"#).map_err(text)?;
    out.0.finish().map_err(text)?;
    assert_eq!(Reader::open(&path).err().as_deref(), Some(NEWER));
    assert!(!is_kind("files/wallpaper.exe", |_| true));
    assert!(!is_kind("files/loop.mp4", |m| m == Media::Image));
    assert!(!is_safe_entry("../secret.png"));
    assert!(!is_safe_entry("files\\wallpaper.png"));
    assert!(!is_safe_entry("/etc/passwd"));
    assert!(!is_safe_entry("C:/Windows/win.ini"));
    assert!(is_safe_entry("files/wallpaper.png"));
    assert!(!is_key("..\\..\\shell"));
    let name = "a".repeat(64);
    assert!(is_key(&name) && is_key(&format!("1/{name}")));
    for bad in ["..", "0", "01", "16", "C:", "1/2", ""] {
        assert!(!is_key(&format!("{bad}/{name}")), "{bad}");
    }
    fs::remove_dir_all(folder).map_err(text)
}

#[test]
fn a_setup_fits_the_computer_it_arrives_at() {
    let here = env::temp_dir().to_string_lossy().to_lowercase();
    let mut current = Config::default();
    current.general.auto_update = false;
    current.paths.wallpaper_dir = "D:\\Mine".into();
    let named = |name: &str| DesktopTheme {
        name: name.into(),
        ..DesktopTheme::default()
    };
    current.desktop.themes = vec![named("home")];
    current.bar.pins = Some(vec!["mine".into()]);
    current.bar.folders = vec![BarFolder {
        name: "Games".into(),
        apps: vec!["mine".into()],
    }];
    let cells = &mut current.desktop.icon_cells;
    cells.insert("own".into(), [0, 1]);
    cells.insert("covered".into(), [0, 0]);

    let mut config = Config::default();
    config.general.auto_update = true;
    config.paths.wallpaper_dir = "\\\\elsewhere\\share".into();
    config.desktop.themes = vec![named("work")];
    config.bar.pins = Some(vec!["theirs".into()]);
    config.bar.folders = vec![BarFolder {
        name: "Theirs".into(),
        apps: vec!["theirs".into()],
    }];
    config.bar.scale = 1.3;
    config.bar.entries.reverse();
    let bar = config.bar.clone();
    let cells = &mut config.desktop.icon_cells;
    cells.insert(here.clone(), [0, 0]);
    cells.insert("c:\\not\\here.lnk".into(), [5, 5]);
    config.desktop.widgets[0].note = 7;
    config.desktop.widgets[0].text = "old".into();
    config.desktop.widgets[1].note = 8;
    config.desktop.widgets[1].text = "same".into();

    let notes = BTreeMap::from([(7, "new".to_string()), (8, "same".to_string())]);
    settle(&mut config, &current, &notes);
    assert!(!config.general.auto_update);
    assert_eq!(config.paths.wallpaper_dir, "D:\\Mine");
    assert_eq!(config.bar.pins, current.bar.pins);
    assert_eq!(config.bar.folders, current.bar.folders);
    assert_eq!(config.bar.scale, 1.3);
    assert_eq!(config.bar.entries, bar.entries);
    let names: Vec<_> = config.desktop.themes.iter().map(|t| &t.name).collect();
    assert_eq!(names, ["work", "home"]);
    assert_eq!(
        config.desktop.icon_cells,
        BTreeMap::from([(here, [0, 0]), ("own".into(), [0, 1])])
    );
    assert_eq!(config.desktop.widgets[0].note, 0);
    assert_eq!(config.desktop.widgets[1].note, 8);
}
