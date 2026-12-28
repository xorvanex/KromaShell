//! Folder-placeholder portability, theme filtering, and per-screen merging.

use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
};

use kromashell_config::{Config, Widget};
use kromashell_shell::desktop_items;
use serde::Deserialize;
use serde_json::Value;

/// The most screens a template can be for.
pub(super) const MOST_SCREENS: u32 = 16;

/// What a theme has of the configuration, by section. Only what is named
/// here goes into its file, or is taken from one.
pub(super) const LOOKS: &[(&str, &[&str])] = &[
    (
        "theme",
        &[
            "source",
            "sourceColor",
            "customSecondary",
            "customTertiary",
            "customSurface",
            "customText",
            "mode",
            "variant",
            "liquidGlass",
            "glassTint",
            "glassFrame",
            "frameTransparency",
        ],
    ),
    (
        "appearance",
        &[
            "rounding",
            "spacing",
            "padding",
            "font",
            "neonFrame",
            "neonColor",
            "neonSpeed",
            "neonWidth",
            "neonHeight",
            "neonExpand",
            "neonIntensity",
            "transparency",
        ],
    ),
    ("border", &["thickness", "rounding", "smoothing"]),
    (
        "bar",
        &[
            "side",
            "style",
            "centered",
            "scale",
            "iconSize",
            "customIconSize",
            "logoFit",
            "logoRounding",
        ],
    ),
    (
        "dashboard",
        &["lyricsAnimation", "mediaStyle", "performanceStyle"],
    ),
    ("launcher", &["galleryStyle"]),
    (
        "desktop",
        &[
            "iconSize",
            "customIconSize",
            "hoverEffect",
            "themedFolders",
            "glassFolders",
            "musicWallpaper",
            "musicColor",
            "musicLeft",
            "musicRight",
            "overlap",
            "layouts",
            "layoutKey",
            "widgets",
        ],
    ),
];

pub(super) fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// This computer's folders, by the name they have in a file. The first that
/// matches is used, so the ones inside another go before it.
pub(super) fn places() -> Vec<(&'static str, String)> {
    let mut desktops = desktop_items::folders().into_iter();
    let var = |name: &str| env::var_os(name).map(PathBuf::from);
    [
        ("<ks:desktop>", desktops.next()),
        ("<ks:public-desktop>", desktops.next()),
        ("<ks:roaming>", var("APPDATA")),
        ("<ks:local>", var("LOCALAPPDATA")),
        ("<ks:user>", var("USERPROFILE")),
    ]
    .into_iter()
    .filter_map(|(name, path)| Some((name, path?.to_str()?.trim_end_matches('\\').to_string())))
    .filter(|(_, path)| path.len() > 3)
    .collect()
}

/// `value` with each `from` that is a whole folder (whatever its case)
/// turned into its `to`.
fn swap(value: &str, from: &str, to: &str) -> String {
    let (lower, wanted) = (value.to_lowercase(), from.to_lowercase());
    // Byte offsets must match between original and lowercased strings.
    if lower.len() != value.len() {
        return value.into();
    }
    let mut out = String::with_capacity(value.len());
    let mut at = 0;
    while let Some(found) = lower[at..].find(&wanted) {
        let (start, end) = (at + found, at + found + wanted.len());
        let whole = lower[end..].chars().next().is_none_or(|c| c == '\\');
        out.push_str(&value[at..start]);
        out.push_str(if whole { to } else { &value[start..end] });
        at = end;
    }
    out.push_str(&value[at..]);
    out
}

/// Every string of `value`, the keys included, through `change`.
fn each_text(value: Value, change: &impl Fn(&str) -> String) -> Value {
    match value {
        Value::String(s) => Value::String(change(&s)),
        Value::Array(list) => list.into_iter().map(|v| each_text(v, change)).collect(),
        Value::Object(map) => map
            .into_iter()
            .map(|(key, v)| (change(&key), each_text(v, change)))
            .collect::<serde_json::Map<_, _>>()
            .into(),
        other => other,
    }
}

pub(super) fn portable(config: &Config, places: &[(&str, String)]) -> Result<Value, String> {
    Ok(each_text(
        serde_json::to_value(config).map_err(text)?,
        &|t| {
            places
                .iter()
                .fold(t.to_string(), |acc, (name, path)| swap(&acc, path, name))
        },
    ))
}

pub(super) fn local(config: Value, places: &[(&str, String)]) -> Result<Config, String> {
    let config = each_text(config, &|t| {
        places
            .iter()
            .fold(t.to_string(), |acc, (name, path)| acc.replace(name, path))
    });
    let mut config: Config = serde_json::from_value(config).map_err(text)?;
    // The desktop knows its items in lowercase.
    let desktop = &mut config.desktop;
    desktop.icon_cells = std::mem::take(&mut desktop.icon_cells)
        .into_iter()
        .map(|(id, cell)| (id.to_lowercase(), cell))
        .collect();
    desktop.icon_screens = std::mem::take(&mut desktop.icon_screens)
        .into_iter()
        .map(|(id, screen)| (id.to_lowercase(), screen))
        .collect();
    desktop.icon_categories = std::mem::take(&mut desktop.icon_categories)
        .into_iter()
        .map(|(id, category)| (id.to_lowercase(), category))
        .collect();
    Ok(config.sanitized())
}

/// A path on one of this computer's drives. One on the network is not even
/// looked at: asking for it would tell its owner who the user is.
fn on_a_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == b":\\"
}

fn is_here(path: &str) -> bool {
    on_a_drive(path) && Path::new(path).exists()
}

fn every_widget(config: &mut Config) -> impl Iterator<Item = &mut Widget> {
    let desktop = &mut config.desktop;
    desktop
        .widgets
        .iter_mut()
        .chain(desktop.layouts.values_mut().flatten())
        .chain(desktop.themes.iter_mut().flat_map(|t| &mut t.widgets))
}

/// Makes `config`, brought from a file, right for this computer, whose own
/// is `current`.
pub(super) fn settle(config: &mut Config, current: &Config, notes: &BTreeMap<u64, String>) {
    // How this computer updates is not part of how it looks.
    config.general.check_updates = current.general.check_updates;
    config.general.auto_update = current.general.auto_update;
    config.launcher.settings_seen |= current.launcher.settings_seen;
    let folder = &mut config.paths.wallpaper_dir;
    if !is_here(folder) {
        folder.clone_from(&current.paths.wallpaper_dir);
    }
    // The bar comes with its looks and its order, not with someone's apps:
    // the pinned ones and the folders are those of here.
    config.bar.pins.clone_from(&current.bar.pins);
    config.bar.folders.clone_from(&current.bar.folders);
    // The items this desktop has: those of the file first, then its own
    // where they do not fall on them.
    let desktop = &mut config.desktop;
    let known = |id: &String| id.starts_with("::") || is_here(id);
    desktop.icon_cells.retain(|id, _| known(id));
    desktop.icon_categories.retain(|id, _| known(id));
    desktop.icon_screens.retain(|id, _| known(id));
    let screen_of = |desktop: &kromashell_config::Desktop, id: &String| {
        desktop.icon_screens.get(id).copied().unwrap_or(0)
    };
    let taken: BTreeSet<_> = desktop
        .icon_cells
        .iter()
        .map(|(id, cell)| (screen_of(desktop, id), *cell))
        .collect();
    for (id, cell) in &current.desktop.icon_cells {
        let screen = screen_of(&current.desktop, id);
        if !taken.contains(&(screen, *cell)) && !desktop.icon_cells.contains_key(id) {
            desktop.icon_cells.insert(id.clone(), *cell);
            if screen > 0 {
                desktop.icon_screens.insert(id.clone(), screen);
            }
        }
    }
    for (id, category) in &current.desktop.icon_categories {
        let own = desktop.icon_categories.entry(id.clone());
        own.or_insert_with(|| category.clone());
    }
    for theme in &current.desktop.themes {
        if !desktop.themes.iter().any(|t| t.name == theme.name) {
            desktop.themes.push(theme.clone());
        }
    }
    keep_notes(config, notes);
}

/// A note that says something else here now becomes a new one: the shell
/// would write the old text over it.
pub(super) fn keep_notes(config: &mut Config, notes: &BTreeMap<u64, String>) {
    for widget in every_widget(config) {
        if notes.get(&widget.note).is_some_and(|t| *t != widget.text) {
            widget.note = 0;
        }
    }
}

/// This computer's notes, by their number.
pub(super) fn notes() -> BTreeMap<u64, String> {
    #[derive(Deserialize)]
    struct Note {
        id: u64,
        text: String,
    }
    fs::read_to_string(kromashell_config::data_dir().join("notes/notes.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Vec<Note>>(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|note| (note.id, note.text))
        .collect()
}

/// Only the look of `config`, with nothing written in its notes.
pub(super) fn look_of(config: &Value) -> Value {
    let mut look = serde_json::Map::new();
    for (section, keys) in LOOKS {
        let Some(from) = config.get(section) else {
            continue;
        };
        let kept: serde_json::Map<_, _> = keys
            .iter()
            .filter_map(|key| Some(((*key).to_string(), from.get(key)?.clone())))
            .collect();
        look.insert((*section).to_string(), kept.into());
    }
    if let Some(desktop) = look.get_mut("desktop") {
        without_notes(desktop);
    }
    look.into()
}

/// What a text widget says is part of the look, and stays.
fn without_notes(value: &mut Value) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(without_notes),
        Value::Object(map) => {
            if map.get("kind").and_then(Value::as_str) != Some("text") {
                map.remove("text");
            }
            map.remove("note");
            map.values_mut().for_each(without_notes);
        }
        _ => {}
    }
}

/// `current` with the look of `theme`; everything else stays, and the notes
/// it shows go to the theme's own.
pub(super) fn wear(theme: &Value, current: &Config) -> Result<Config, String> {
    let mut config = serde_json::to_value(current).map_err(text)?;
    if let Value::Object(sections) = look_of(theme) {
        for (section, keys) in sections {
            if let (Some(Value::Object(to)), Value::Object(keys)) = (config.get_mut(&section), keys)
            {
                to.extend(keys);
            }
        }
    }
    let config: Config = serde_json::from_value(config).map_err(text)?;
    let mut config = config.sanitized();
    let notes: Vec<_> = current
        .desktop
        .widgets
        .iter()
        .filter(|w| w.kind == "notes")
        .map(|w| (w.note, w.text.clone()))
        .collect();
    let desktop = &mut config.desktop;
    for widgets in std::iter::once(&mut desktop.widgets).chain(desktop.layouts.values_mut()) {
        let empty = widgets.iter_mut().filter(|w| w.kind == "notes");
        for (widget, (note, body)) in empty.zip(&notes) {
            widget.note = *note;
            widget.text.clone_from(body);
        }
    }
    Ok(config)
}

/// The logical size of each screen of an arrangement (`1536x864+1920x1080`).
fn screen_sizes(key: &str) -> Vec<(f32, f32)> {
    key.split('+')
        .filter_map(|size| {
            let (w, h) = size.split_once('x')?;
            let (w, h): (f32, f32) = (w.parse().ok()?, h.parse().ok()?);
            (w >= 1.0 && h >= 1.0).then_some((w, h))
        })
        .collect()
}

/// Only screen `number` of `config`, as if it were the only one.
pub(super) fn one_screen(config: &Config, number: u32) -> Config {
    let mut only = Config::default();
    let from = &config.desktop;
    only.appearance.clone_from(&config.appearance);
    let desktop = &mut only.desktop;
    desktop.widgets = from
        .widgets
        .iter()
        .filter(|w| w.screen == number)
        .map(|w| Widget {
            screen: 0,
            note: 0,
            text: if w.kind == "text" {
                w.text.clone()
            } else {
                String::new()
            },
            ..w.clone()
        })
        .collect();
    desktop.layout_key = screen_sizes(&from.layout_key)
        .get(number as usize)
        .map(|(w, h)| format!("{w}x{h}"))
        .unwrap_or_default();
    only
}

/// Puts the main screen's widgets of `template` on screen `number` of
/// `config`, sized for it, in place of the ones it has.
pub(super) fn dress_screen(config: &mut Config, template: &Config, number: u32) {
    let size = |config: &Config, n: u32| {
        screen_sizes(&config.desktop.layout_key)
            .get(n as usize)
            .copied()
    };
    let scale = match (size(template, 0), size(config, number)) {
        (Some(from), Some(to)) => (to.0 / from.0).min(to.1 / from.1).clamp(0.5, 2.0),
        _ => 1.0,
    };
    let (gone, mut widgets): (Vec<_>, Vec<_>) = std::mem::take(&mut config.desktop.widgets)
        .into_iter()
        .partition(|w| w.screen == number);
    // The notes shown there go on, in the template's own.
    let mut notes = gone
        .into_iter()
        .filter(|w| w.kind == "notes")
        .map(|w| (w.note, w.text));
    for w in template.desktop.widgets.iter().filter(|w| w.screen == 0) {
        let (note, body) = match w.kind.as_str() {
            "notes" => notes.next().unwrap_or_default(),
            "text" => (0, w.text.clone()),
            _ => Default::default(),
        };
        widgets.push(Widget {
            screen: number,
            note,
            text: body,
            width: w.width * scale,
            height: w.height * scale,
            minutes_w: w.minutes_w * scale,
            minutes_h: w.minutes_h * scale,
            ..w.clone()
        });
    }
    config.desktop.widgets = widgets;
}

/// The other screens go on showing `shared`, the wallpaper there was, when
/// only the main one changes.
pub(super) fn keep_others(config: &mut Config, shared: &str) {
    if shared.is_empty() {
        return;
    }
    let screens = screen_sizes(&config.desktop.layout_key).len() as u32;
    for number in 1..screens.min(MOST_SCREENS) {
        config.desktop.keep_screen(number, shared);
    }
}

/// The font families a configuration uses.
pub(super) fn families(config: &Config) -> BTreeSet<String> {
    let mut config = config.clone();
    let family = &config.appearance.font.family;
    let mut names: BTreeSet<_> = [&family.sans, &family.mono, &family.material]
        .into_iter()
        .cloned()
        .collect();
    names.extend(every_widget(&mut config).map(|w| w.font.clone()));
    names.retain(|name| !name.is_empty());
    names
}
