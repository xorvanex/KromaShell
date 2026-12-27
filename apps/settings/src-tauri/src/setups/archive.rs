//! Zip reading/writing with path-traversal guards, fonts, and template URLs.

use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use kromashell_config::Config;
use kromashell_shell::{
    google_fonts, user_fonts,
    wallpaper::{self, Media},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use super::portable::{MOST_SCREENS, look_of, portable, text};

pub(super) const FORMAT: u32 = 1;
/// A theme's format version so older setup readers reject it cleanly.
pub(super) const THEME_FORMAT: u32 = 2;
/// A template of one screen: older versions would dress every screen.
pub(super) const SCREEN_FORMAT: u32 = 3;
pub(super) const MANIFEST: &str = "kromashell.json";
/// What the window shows as "made with a newer version".
pub(super) const NEWER: &str = "newer";
/// The file extension for KromaShell setups, themes, and screen templates.
pub(super) const EXTENSION: &str = "kromashell";
/// The most each kind of file may take.
const MAX_TEXT: u64 = 32 * 1024 * 1024;
const MAX_FONT: u64 = 64 * 1024 * 1024;
const MAX_MEDIA: u64 = 8 * 1024 * 1024 * 1024;

pub(super) const RAW: &str = "raw.githubusercontent.com";
pub(super) const TEMPLATES_API: &str = "/repos/xorvanex/KromaShell/contents/templates";
const TEMPLATES: &str = "/xorvanex/KromaShell/main/templates";
/// GitHub takes no larger file.
pub(super) const MAX_TEMPLATE: usize = 100 * 1024 * 1024;
pub(super) const MAX_PREVIEW: usize = 4 * 1024 * 1024;
const PREVIEWS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Manifest {
    pub format: u32,
    /// Only the look, and not the whole setup.
    #[serde(default)]
    pub theme: bool,
    /// Only one screen's wallpaper and widgets, as if it were the main one.
    #[serde(default)]
    pub screen: bool,
    /// The version of KromaShell that wrote it.
    pub app: String,
    pub config: Value,
    /// Windows' wallpaper, a file here; none for a plain colour.
    #[serde(default)]
    pub wallpaper: Option<String>,
    /// How Windows fits it to the screen (`DESKTOP_WALLPAPER_POSITION`).
    #[serde(default)]
    pub fit: Option<i32>,
    /// The video or GIF the shell plays.
    #[serde(default)]
    pub live: Option<String>,
    /// The wallpapers some screens have of their own, by their number.
    #[serde(default)]
    pub screens: BTreeMap<String, String>,
    #[serde(default)]
    pub logo: Option<String>,
    #[serde(default)]
    pub fonts: Vec<Font>,
    /// What the user chose as the front of each picture, by its key.
    #[serde(default)]
    pub depth: BTreeMap<String, Value>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Font {
    /// Its name in Windows' list: `Rubik Bold (TrueType)`.
    pub name: String,
    pub file: String,
}

/// A template in the repository's `templates` folder.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Template {
    pub(super) file: String,
    pub(super) name: String,
    pub(super) size: u64,
    /// The picture beside it, with the same name.
    pub(super) preview: Option<String>,
}

/// How much of a setup a file has.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum What {
    Everything,
    Theme,
    /// One screen's wallpaper and widgets.
    Screen,
}

/// Inputs bundled into a `.kromashell` archive.
pub(super) struct SetupDraft<'a> {
    pub what: What,
    pub config: Config,
    pub picture: Option<&'a Path>,
    pub fit: Option<i32>,
    pub fonts: &'a [(String, PathBuf)],
    pub depth: BTreeMap<String, Value>,
    pub places: &'a [(&'static str, String)],
}

/// Rejects absolute paths, drive prefixes, backslashes, and `..` segments.
pub(super) fn is_safe_entry(name: &str) -> bool {
    if name.is_empty() || name.starts_with(['/', '\\']) || name.contains('\\') || name.contains(':')
    {
        return false;
    }
    name.split('/')
        .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

/// The extension that says what a picture is: Windows' own copy of the
/// wallpaper has none.
pub(super) fn extension(path: &Path) -> String {
    if let Some(extension) = path.extension() {
        return extension.to_string_lossy().to_ascii_lowercase();
    }
    let mut head = [0; 4];
    let _ = File::open(path).and_then(|mut file| file.read_exact(&mut head));
    match head {
        [0x89, b'P', b'N', b'G'] => "png",
        [b'B', b'M', ..] => "bmp",
        [b'R', b'I', b'F', b'F'] => "webp",
        _ => "jpg",
    }
    .into()
}

pub(super) struct Writer(pub(super) ZipWriter<File>);

impl Writer {
    pub(super) fn start(&mut self, name: &str) -> Result<(), String> {
        // Pictures, videos and fonts are packed already.
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .large_file(true);
        self.0.start_file(name, options).map_err(text)
    }

    /// Puts the file at `path` in as `name`, and gives back its name there.
    fn add(&mut self, path: &Path, name: &str) -> Result<String, String> {
        let failed = |error: io::Error| format!("{}: {error}", path.display());
        let mut file = File::open(path).map_err(failed)?;
        self.start(name)?;
        io::copy(&mut file, &mut self.0).map_err(failed)?;
        Ok(name.into())
    }
}

/// Writes `draft` to `path`.
pub(super) fn write(path: &Path, mut draft: SetupDraft<'_>) -> Result<(), String> {
    let mut out = Writer(ZipWriter::new(File::create(path).map_err(text)?));
    let mut media = |p: &Path, name: &str| {
        p.is_file()
            .then(|| out.add(p, &format!("files/{name}.{}", extension(p))))
            .transpose()
    };
    let wallpaper = draft
        .picture
        .map(|p| media(p, "wallpaper"))
        .transpose()?
        .flatten();
    let live = media(
        Path::new(&std::mem::take(&mut draft.config.desktop.live_wallpaper)),
        "animated",
    )?;
    let logo = media(
        Path::new(&std::mem::take(&mut draft.config.bar.logo)),
        "logo",
    )?;
    let mut screens = BTreeMap::new();
    for (number, look) in &mut draft.config.desktop.screens {
        let own = std::mem::take(&mut look.wallpaper);
        if number.parse::<u32>().is_ok_and(|n| n < MOST_SCREENS)
            && let Some(file) = media(Path::new(&own), &format!("screen-{number}"))?
        {
            screens.insert(number.clone(), file);
        }
    }
    let mut packed = Vec::new();
    for (n, (name, font_path)) in draft.fonts.iter().enumerate() {
        let file = font_path.file_name().unwrap_or_default().to_string_lossy();
        packed.push(Font {
            name: name.clone(),
            file: out.add(font_path, &format!("fonts/{n}/{file}"))?,
        });
    }
    let config = portable(&draft.config, draft.places)?;
    let manifest = Manifest {
        format: match draft.what {
            What::Everything => FORMAT,
            What::Theme => THEME_FORMAT,
            What::Screen => SCREEN_FORMAT,
        },
        theme: draft.what != What::Everything,
        screen: draft.what == What::Screen,
        app: env!("CARGO_PKG_VERSION").into(),
        config: match draft.what {
            What::Everything => config,
            What::Theme => look_of(&config),
            // Not what the rest looks like: nothing but the screen.
            What::Screen => {
                let look = look_of(&config);
                serde_json::json!({ "desktop": {
                    "widgets": look["desktop"]["widgets"],
                    "layoutKey": look["desktop"]["layoutKey"],
                } })
            }
        },
        wallpaper,
        fit: draft.fit,
        live,
        screens,
        logo,
        fonts: packed,
        depth: draft.depth,
    };
    out.start(MANIFEST)?;
    out.0
        .write_all(&serde_json::to_vec_pretty(&manifest).map_err(text)?)
        .map_err(text)?;
    out.0.finish().map_err(text)?.sync_all().map_err(text)
}

pub(super) struct Reader(pub(super) ZipArchive<File>);

impl Reader {
    pub(super) fn open(path: &Path) -> Result<(Self, Manifest), String> {
        let mut archive = ZipArchive::new(File::open(path).map_err(text)?).map_err(text)?;
        let mut json = Vec::new();
        archive
            .by_name(MANIFEST)
            .map_err(text)?
            .take(MAX_TEXT)
            .read_to_end(&mut json)
            .map_err(text)?;
        let json: Value = serde_json::from_slice(&json).map_err(text)?;
        // Before anything else: a newer one may be laid out otherwise.
        if json.get("format").and_then(Value::as_u64) > Some(u64::from(SCREEN_FORMAT)) {
            return Err(NEWER.into());
        }
        Ok((Self(archive), serde_json::from_value(json).map_err(text)?))
    }

    /// Takes `name` out into `folder`, called `start` and after its content,
    /// so that loading it again does not make another.
    pub(super) fn take(
        &mut self,
        name: &str,
        folder: &Path,
        start: &str,
    ) -> Result<PathBuf, String> {
        if !is_safe_entry(name) {
            return Err(format!("{name}: invalid archive path"));
        }
        let mut file = self.0.by_name(name).map_err(text)?;
        let size = file.size();
        if size > MAX_MEDIA {
            return Err(format!("{name}: too large"));
        }
        let extension = extension(Path::new(name));
        let path = folder.join(format!("{start}-{:08x}-{size}.{extension}", file.crc32()));
        if fs::metadata(&path).is_ok_and(|m| m.len() == size) {
            return Ok(path);
        }
        fs::create_dir_all(folder).map_err(text)?;
        let part = path.with_extension("part");
        let copied = File::create(&part)
            .and_then(|mut out| io::copy(&mut (&mut file).take(size), &mut out))
            .and_then(|_| fs::rename(&part, &path));
        if let Err(error) = copied {
            let _ = fs::remove_file(&part);
            return Err(format!("{name}: {error}"));
        }
        Ok(path)
    }

    pub(super) fn font(&mut self, name: &str) -> Result<Vec<u8>, String> {
        if !is_safe_entry(name) {
            return Err(format!("{name}: invalid archive path"));
        }
        let mut bytes = Vec::new();
        self.0
            .by_name(name)
            .map_err(text)?
            .take(MAX_FONT)
            .read_to_end(&mut bytes)
            .map_err(text)?;
        Ok(bytes)
    }
}

/// Whether `name` is a safe file of the kind it is used as.
pub(super) fn is_kind(name: &str, fits: impl Fn(Media) -> bool) -> bool {
    is_safe_entry(name) && wallpaper::media(Path::new(name)).is_some_and(fits)
}

/// Installs the fonts of the file that this computer does not have.
pub(super) fn install_fonts(reader: &mut Reader, fonts: &[Font]) {
    let here = user_fonts::all_installed();
    for font in fonts {
        let family = user_fonts::family(&font.name);
        if family.is_empty() || here.iter().any(|h| h.eq_ignore_ascii_case(&family)) {
            continue;
        }
        let file = Path::new(&font.file).file_name().unwrap_or_default();
        let installed = reader
            .font(&font.file)
            .and_then(|bytes| google_fonts::install_file(&font.name, file, &bytes));
        if let Err(error) = installed {
            kromashell_shell::log::line(&format!("setup: {}: {error}", font.name));
        }
    }
    google_fonts::tell_fonts_changed();
}

/// The templates in GitHub's list of the folder's files.
pub(super) fn templates_in(list: &Value) -> Vec<Template> {
    let suffix = format!(".{EXTENSION}");
    let files: Vec<(&str, u64)> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|file| file["type"] == "file")
        .filter_map(|file| Some((file["name"].as_str()?, file["size"].as_u64().unwrap_or(0))))
        .collect();
    files
        .iter()
        .filter_map(|(file, size)| {
            let stem = file.strip_suffix(&suffix)?;
            let preview = PREVIEWS
                .iter()
                .map(|ext| format!("{stem}.{ext}"))
                .find(|picture| files.iter().any(|(name, _)| name == picture));
            Some(Template {
                file: (*file).into(),
                name: stem.replace(['-', '_'], " "),
                size: *size,
                preview,
            })
        })
        .collect()
}

/// Where a file of the folder is, if its name is only a name.
pub(super) fn template_path(file: &str) -> Option<String> {
    if file.is_empty() || file.contains(['/', '\\']) || file.starts_with('.') {
        return None;
    }
    let mut path = format!("{TEMPLATES}/");
    for byte in file.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            path.push(byte as char);
        } else {
            path.push_str(&format!("%{byte:02X}"));
        }
    }
    Some(path)
}
