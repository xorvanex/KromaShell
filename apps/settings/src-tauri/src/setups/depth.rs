//! Reading, validating, and writing saved wallpaper subject choices.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use kromashell_shell::{subject, wallpaper};
use serde_json::Value;

use super::portable::{MOST_SCREENS, text};

pub(super) fn depth_folder() -> PathBuf {
    kromashell_config::data_dir().join("depth")
}

/// Whether it names a front: another screen's is in a folder with that
/// screen's number, `1/name`.
pub(super) fn is_key(name: &str) -> bool {
    let name = match name.split_once('/') {
        Some((screen, name)) if is_screen(screen) => name,
        Some(_) => return false,
        None => name,
    };
    name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether it is the number of a screen that is not the main one.
fn is_screen(number: &str) -> bool {
    number
        .parse::<u32>()
        .is_ok_and(|n| (1..MOST_SCREENS).contains(&n) && n.to_string() == number)
}

pub(super) fn read_depth(folder: &Path) -> BTreeMap<String, Value> {
    let mut depth = read_fronts(folder);
    for screen in (1..MOST_SCREENS).map(|n| n.to_string()) {
        let own = read_fronts(&folder.join(&screen)).into_iter();
        depth.extend(own.map(|(key, choice)| (format!("{screen}/{key}"), choice)));
    }
    depth
}

fn read_fronts(folder: &Path) -> BTreeMap<String, Value> {
    let Ok(entries) = fs::read_dir(folder) else {
        return BTreeMap::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|x| x == "json"))
        .filter_map(|path| {
            let key = path.file_stem()?.to_str()?.to_string();
            let choice = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
            is_key(&key).then_some((key, choice))
        })
        .collect()
}

pub(super) fn write_depth(
    folder: &Path,
    depth: &BTreeMap<String, Option<Value>>,
) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(text)?;
    for (key, choice) in depth.iter().filter(|(key, _)| is_key(key)) {
        let path = folder.join(format!("{key}.json"));
        match choice {
            Some(choice) => {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent).map_err(text)?;
                }
                fs::write(path, choice.to_string()).map_err(text)?;
            }
            None => {
                let _ = fs::remove_file(path);
            }
        }
    }
    Ok(())
}

/// What was chosen as the front of `picture`, and of no other.
pub(super) fn depth_of(picture: Option<&Path>, screen: u32) -> BTreeMap<String, Value> {
    let mut depth = read_depth(&depth_folder());
    let name = picture
        .and_then(|path| wallpaper::full(path, 1920))
        .and_then(|image| subject::choice_name(&image, screen));
    depth.retain(|key, _| Some(key) == name.as_ref());
    // It goes with the picture, whichever screen it was on.
    let plain = |key: String| key.rsplit('/').next().unwrap_or_default().to_string();
    depth
        .into_iter()
        .map(|(key, choice)| (plain(key), choice))
        .collect()
}
