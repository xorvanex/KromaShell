//! A whole setup in one file: the configuration, the wallpaper, the logo,
//! the fonts and what was chosen as each picture's front, to keep it or to
//! take it to another computer.
//!
//! A `.kromashell` file is a zip: `kromashell.json` says what is in it. The
//! user's folders are written as names (`<ks:desktop>`), so that a path means
//! the same on another computer. A file may come from anyone: nothing in it
//! is ever run, and only pictures, videos and fonts are taken out of it.
//!
//! A theme is the same file with only the look in it (see `portable::LOOKS`),
//! to give to others: no notes, icons, apps, shortcuts or folders. A template
//! of one screen has less still: that screen's wallpaper and widgets, to put
//! on any screen without touching the others.

mod archive;
mod depth;
mod portable;

#[cfg(test)]
mod tests;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use kromashell_config::{Config, ScreenLook};
use kromashell_shell::{
    google_fonts, shell_link, user_fonts,
    wallpaper::{self, Media},
};
use serde::Serialize;

use crate::{
    history::{self, Moment, Point, Why},
    wallpapers::{self, Shown},
};

pub use archive::Template;
use archive::{
    EXTENSION, MAX_PREVIEW, MAX_TEMPLATE, RAW, Reader, SetupDraft, TEMPLATES_API, What,
    install_fonts, is_kind, template_path, templates_in, write,
};
use depth::{depth_folder, depth_of, read_depth, write_depth};
use portable::{
    MOST_SCREENS, dress_screen, families, keep_notes, keep_others, local, notes, one_screen,
    places, settle, text, wear,
};

/// What a file has, for the user to decide.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupInfo {
    path: String,
    theme: bool,
    /// A template of one screen.
    one_screen: bool,
    wallpaper: bool,
    moves: bool,
    widgets: usize,
    /// The arrangements of screens it was used on (`1920x1080+1280x720`).
    screens: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    path: String,
    /// Wallpaper Engine draws the wallpaper: that one is not in the file.
    engine: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Loaded {
    config: Config,
    /// Fonts it uses that neither it nor this computer has.
    missing_fonts: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Returned {
    config: Config,
    /// The wallpaper it had is no longer on this computer: the present one
    /// stays.
    picture_gone: bool,
}

/// Where the pictures of loaded setups live: they are in use from there.
fn loaded_folder() -> PathBuf {
    kromashell_config::data_dir().join("setups")
}

fn history_folder() -> PathBuf {
    loaded_folder().join("history")
}

/// Where the template brought last is.
fn template_file() -> PathBuf {
    loaded_folder().join(format!("template.{EXTENSION}"))
}

/// The moments there are to go back to, the last one first.
fn points() -> Vec<Point> {
    let folder = history_folder();
    history::adopt(&folder, &loaded_folder().join("before.json"));
    history::read(&folder)
}

/// Keeps how everything is, before `why`; `coming` are the fronts that it
/// brings.
fn remember(
    why: Why,
    name: &str,
    config: &Config,
    shown: Shown,
    coming: impl Iterator<Item = String>,
) -> Result<(), String> {
    let mut depth: BTreeMap<_, _> = coming.map(|key| (key, None)).collect();
    let here = read_depth(&depth_folder()).into_iter();
    depth.extend(here.map(|(key, choice)| (key, Some(choice))));
    // The one an older version left goes before it.
    points();
    let point = Point {
        when: 0,
        why,
        name: name.into(),
        config: config.clone(),
        shown,
        depth,
    };
    history::keep(&history_folder(), point).map_err(text)
}

/// Saves everything to `path`, or only the look, or only screen `screen`'s.
fn save_to(path: &Path, what: What, screen: u32) -> Result<Saved, String> {
    let mut config = crate::get_config()?;
    // The apps are this computer's: loading it would not bring them.
    config.bar.pins = None;
    config.bar.folders.clear();
    let mut picture = wallpaper::current();
    let mut shared = true;
    if what == What::Screen {
        let mut only = one_screen(&config, screen);
        let own = PathBuf::from(config.desktop.own_wallpaper(screen));
        shared = !own.is_file();
        if shared {
            only.desktop.live_wallpaper = config.desktop.live_wallpaper;
        } else if wallpaper::media(&own).is_some_and(Media::moves) {
            only.desktop.live_wallpaper = own.to_string_lossy().into_owned();
            picture = None;
        } else {
            picture = Some(own);
        }
        config = only;
    }
    let theme = what != What::Everything;
    let depth = if theme {
        depth_of(picture.as_deref(), if shared { 0 } else { screen })
    } else {
        read_depth(&depth_folder())
    };
    let wanted = if theme {
        families(&wear(
            &serde_json::to_value(&config).map_err(text)?,
            &Config::default(),
        )?)
    } else {
        families(&config)
    };
    let fonts: Vec<_> = user_fonts::files()
        .into_iter()
        .filter(|font| wanted.iter().any(|w| w.eq_ignore_ascii_case(&font.family)))
        .filter(|font| font.path.is_file())
        .map(|font| (font.name, font.path))
        .collect();
    let part = path.with_extension("kromashell-part");
    let places = places();
    let written = write(
        &part,
        SetupDraft {
            what,
            config,
            picture: picture.as_deref(),
            fit: wallpapers::fit(),
            fonts: &fonts,
            depth,
            places: &places,
        },
    )
    .and_then(|()| fs::rename(&part, path).map_err(text));
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written?;
    Ok(Saved {
        path: path.to_string_lossy().into_owned(),
        engine: shared && wallpaper::engine_showing().is_some(),
    })
}

fn look_at(path: &str) -> Result<SetupInfo, String> {
    let (_, manifest) = Reader::open(Path::new(path))?;
    let config = if manifest.theme {
        wear(&manifest.config, &Config::default())?
    } else {
        local(manifest.config, &[])?
    };
    let mut screens: BTreeSet<_> = config.desktop.layouts.into_keys().collect();
    screens.insert(config.desktop.layout_key);
    screens.remove("");
    Ok(SetupInfo {
        path: path.into(),
        theme: manifest.theme,
        one_screen: manifest.screen,
        wallpaper: manifest.wallpaper.is_some() || manifest.live.is_some(),
        moves: manifest.live.is_some(),
        widgets: config.desktop.widgets.len(),
        screens: screens.into_iter().collect(),
    })
}

/// Puts the setup at `path` in place, or, for one `screen`, only its main
/// screen's wallpaper and widgets on that one; `show` sets the wallpaper.
fn load_from(
    path: &str,
    screen: Option<u32>,
    show: impl Fn(&Shown) -> Result<(), String>,
) -> Result<Loaded, String> {
    let (mut reader, manifest) = Reader::open(Path::new(path))?;
    let current = crate::get_config()?;
    let folder = loaded_folder();
    let screen = screen.or(manifest.screen.then_some(0));
    if screen.is_some_and(|n| n >= MOST_SCREENS) {
        return Err("no such screen".into());
    }
    // First everything that can go wrong, with nothing changed yet.
    let mut config = if let Some(number) = screen {
        let template = if manifest.theme {
            wear(&manifest.config, &Config::default())?
        } else {
            local(manifest.config, &places())?
        };
        let mut config = current.clone();
        dress_screen(&mut config, &template, number);
        config
    } else if manifest.theme {
        wear(&manifest.config, &current)?
    } else {
        local(manifest.config, &places())?
    };
    let mut take = |name: &Option<String>, start: &str, fits: fn(Media) -> bool| {
        name.as_ref()
            .filter(|name| is_kind(name, fits))
            .map(|name| reader.take(name, &folder, start))
            .transpose()
    };
    let picture = take(&manifest.wallpaper, "wallpaper", |m| m == Media::Image)?;
    let live = take(&manifest.live, "animated", Media::moves)?;
    let logo = take(&manifest.logo, "logo", |m| m != Media::Video)?;
    // What else those screens had comes in the settings, unless only the look
    // is here.
    let mut screens = if screen.is_none() && !manifest.theme {
        std::mem::take(&mut config.desktop.screens)
    } else {
        BTreeMap::new()
    };
    if screen.is_none() {
        for (number, name) in &manifest.screens {
            let fits = number.parse::<u32>().is_ok_and(|n| n < MOST_SCREENS);
            if fits && let Some(path) = take(&Some(name.clone()), "wallpaper", |_| true)? {
                let look: &mut ScreenLook = screens.entry(number.clone()).or_default();
                look.wallpaper = path.to_string_lossy().into_owned();
            }
        }
    }
    let as_text = |path: Option<PathBuf>| {
        path.map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let before_shown = wallpapers::shown(&folder)?;
    // What Windows is to show; nothing changes there for another screen.
    let mut to_show = Some(as_text(picture.clone()));
    match screen {
        Some(0) => {
            if live.is_some() || picture.is_some() {
                let shared = if current.desktop.live_wallpaper.is_empty() {
                    &before_shown.all
                } else {
                    &current.desktop.live_wallpaper
                };
                keep_others(&mut config, shared);
                config.desktop.music_wallpaper = false;
                config.desktop.live_wallpaper = as_text(live);
            }
            if picture.is_none() {
                to_show = None;
            }
        }
        Some(number) => {
            to_show = None;
            if let Some(own) = live.or(picture.clone()) {
                let look = config
                    .desktop
                    .screens
                    .entry(number.to_string())
                    .or_default();
                look.wallpaper = as_text(Some(own));
                look.music.clear();
            }
        }
        None => {
            config.desktop.live_wallpaper = as_text(live);
            config.bar.logo = as_text(logo);
            config.desktop.screens = screens;
        }
    }
    if manifest.theme || screen.is_some() {
        keep_notes(&mut config, &notes());
    } else {
        settle(&mut config, &current, &notes());
    }

    // On another screen, what was painted there; the main one's stays.
    let depth: BTreeMap<String, serde_json::Value> = match screen {
        Some(number) if number > 0 => (manifest.depth.into_iter())
            .map(|(key, choice)| (format!("{number}/{key}"), choice))
            .collect(),
        _ => manifest.depth,
    };
    let (why, name) = if Path::new(path) == template_file() {
        (Why::Template, String::new())
    } else {
        let name = Path::new(path).file_stem().unwrap_or_default();
        (Why::Import, name.to_string_lossy().into_owned())
    };
    remember(why, &name, &current, before_shown, depth.keys().cloned())?;

    install_fonts(&mut reader, &manifest.fonts);
    let depth = depth.into_iter().map(|(k, v)| (k, Some(v)));
    write_depth(&depth_folder(), &depth.collect())?;
    let shown = Shown {
        all: to_show.clone().unwrap_or_default(),
        screens: Vec::new(),
        fit: manifest.fit,
    };
    if to_show.is_some() {
        show(&shown)?;
    }
    kromashell_config::save(&kromashell_config::default_path(), &config).map_err(text)?;
    shell_link::notify_config_changed();
    forget_unused(&folder, &config, &shown, &points());

    let fonts = user_fonts::all_installed();
    let missing_fonts = families(&config)
        .into_iter()
        // The shell brings its own icons.
        .filter(|name| *name != config.appearance.font.family.material)
        .filter(|name| !fonts.iter().any(|f| f.eq_ignore_ascii_case(name)))
        .filter(|name| !kromashell_config::WIDGET_FONTS.contains(&name.as_str()))
        .collect();
    Ok(Loaded {
        config,
        missing_fonts,
    })
}

/// Deletes the pictures of setups loaded before that nothing shows now and
/// no moment to go back to needs.
fn forget_unused(folder: &Path, config: &Config, shown: &Shown, points: &[Point]) {
    let showns = || std::iter::once(shown).chain(points.iter().map(|p| &p.shown));
    let used: BTreeSet<_> = std::iter::once(config)
        .chain(points.iter().map(|p| &p.config))
        .flat_map(|c| {
            let screens = c.desktop.screens.values().map(|look| &look.wallpaper);
            [&c.desktop.live_wallpaper, &c.bar.logo]
                .into_iter()
                .chain(screens)
        })
        .chain(showns().map(|s| &s.all))
        .chain(showns().flat_map(|s| s.screens.iter().map(|(_, path)| path)))
        .map(|path| path.to_lowercase())
        .collect();
    let ours = ["wallpaper-", "animated-", "logo-", "before-"];
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path().to_string_lossy().to_lowercase();
        if ours.iter().any(|start| name.starts_with(start)) && !used.contains(&path) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Puts everything as it was at `when`, keeping how it is now first.
fn go_back(when: u64, show: impl Fn(&Shown) -> Result<(), String>) -> Result<Returned, String> {
    let folder = loaded_folder();
    let points = points();
    let at = points.iter().position(|p| p.when == when);
    let fronts = history::fronts_at(&points, when);
    let mut point = at
        .and_then(|at| points.into_iter().nth(at))
        .ok_or("no such moment")?;
    let current = crate::get_config()?;
    let now = wallpapers::shown(&folder)?;
    remember(Why::Back, "", &current, now, fronts.keys().cloned())?;

    keep_notes(&mut point.config, &notes());
    let picture_gone = !point.shown.all.is_empty() && !Path::new(&point.shown.all).is_file();
    if !picture_gone {
        show(&point.shown)?;
    }
    write_depth(&depth_folder(), &fronts)?;
    kromashell_config::save(&kromashell_config::default_path(), &point.config).map_err(text)?;
    shell_link::notify_config_changed();
    forget_unused(&folder, &point.config, &point.shown, &self::points());
    Ok(Returned {
        config: point.config,
        picture_gone,
    })
}

/// Runs `work` off the window's thread, with COM and with no other change of
/// wallpaper at the same time.
async fn alone<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let guard = wallpapers::ApplyGuard::acquire()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        let _apartment = wallpapers::Apartment::new()?;
        work()
    })
    .await
    .map_err(text)?
}

/// Asks where, and saves everything there, or only the look for a `theme`,
/// or only one `screen`'s; `None` when cancelled.
#[tauri::command]
pub async fn save_setup(
    window: tauri::WebviewWindow,
    filter: String,
    name: String,
    theme: bool,
    screen: Option<u32>,
) -> Result<Option<Saved>, String> {
    let what = match (screen, theme) {
        (Some(_), _) => What::Screen,
        (None, true) => What::Theme,
        (None, false) => What::Everything,
    };
    match crate::pick_new(window, filter, EXTENSION, name).await {
        Some(path) => alone(move || save_to(Path::new(&path), what, screen.unwrap_or(0)))
            .await
            .map(Some),
        None => Ok(None),
    }
}

/// Asks for a file and says what is in it, changing nothing.
#[tauri::command]
pub async fn pick_setup(
    window: tauri::WebviewWindow,
    filter: String,
) -> Result<Option<SetupInfo>, String> {
    let pattern = format!("*.{EXTENSION}");
    match crate::pick(window, Some((filter, pattern))).await {
        Some(path) => alone(move || look_at(&path)).await.map(Some),
        None => Ok(None),
    }
}

/// Loads it, or only what its main screen has, on one `screen`.
#[tauri::command]
pub async fn load_setup(path: String, screen: Option<u32>) -> Result<Loaded, String> {
    alone(move || load_from(&path, screen, wallpapers::show)).await
}

/// What the repository's `templates` folder has. Only when the user asks.
#[tauri::command]
pub async fn list_templates() -> Result<Vec<Template>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let list = google_fonts::get("api.github.com", TEMPLATES_API, MAX_PREVIEW)?;
        Ok(templates_in(&serde_json::from_slice(&list).map_err(text)?))
    })
    .await
    .map_err(text)?
}

/// A template's picture, as a data URI.
#[tauri::command]
pub async fn template_preview(file: String) -> Result<String, String> {
    use base64::Engine;
    let kind = match file.rsplit('.').next() {
        Some("png") => "png",
        Some("webp") => "webp",
        Some("jpg" | "jpeg") => "jpeg",
        _ => return Err("not a picture".into()),
    };
    let path = template_path(&file).ok_or("not a file's name")?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = google_fonts::get(RAW, &path, MAX_PREVIEW)?;
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        Ok(format!("data:image/{kind};base64,{data}"))
    })
    .await
    .map_err(text)?
}

/// Brings a template and says what is in it, changing nothing else.
#[tauri::command]
pub async fn fetch_template(file: String) -> Result<SetupInfo, String> {
    let suffix = format!(".{EXTENSION}");
    let path = template_path(&file)
        .filter(|path| path.ends_with(&suffix))
        .ok_or("not a template")?;
    alone(move || {
        let bytes = google_fonts::get(RAW, &path, MAX_TEMPLATE)?;
        fs::create_dir_all(loaded_folder()).map_err(text)?;
        let here = template_file();
        fs::write(&here, bytes).map_err(text)?;
        let info = look_at(&here.to_string_lossy())?;
        // A whole setup starts apps and has shortcuts: not from strangers.
        if info.theme {
            Ok(info)
        } else {
            Err("not a template".into())
        }
    })
    .await
}

#[tauri::command]
pub async fn list_history() -> Result<Vec<Moment>, String> {
    tauri::async_runtime::spawn_blocking(|| points().iter().map(Moment::from).collect())
        .await
        .map_err(text)
}

/// Keeps how everything is now: because the user asked, or before the
/// desktop's theme `name` is put on.
#[tauri::command]
pub async fn keep_moment(theme: Option<String>) -> Result<(), String> {
    alone(move || {
        let shown = wallpapers::shown(&loaded_folder())?;
        let why = theme.as_ref().map_or(Why::Manual, |_| Why::Theme);
        let name = theme.unwrap_or_default();
        remember(why, &name, &crate::get_config()?, shown, std::iter::empty())
    })
    .await
}

#[tauri::command]
pub async fn return_to(when: u64) -> Result<Returned, String> {
    alone(move || go_back(when, wallpapers::show)).await
}
