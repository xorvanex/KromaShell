//! The Claude Code plan quota, captured from the status-line input.
//!
//! Claude Code passes `rate_limits` to its `statusLine` command on stdin. The
//! capture keeps the two windows in `claude-quota.json` so the shell can show
//! them offline.

use std::{
    env,
    ffi::OsString,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

const INPUT_LIMIT: u64 = 1024 * 1024;
const FILE_LIMIT: u64 = 64 * 1024;

/// One rate-limit window: the percent used and when it resets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    /// Percent used, rounded and clamped to 0-100.
    pub used: u8,
    /// Unix time in seconds at which the window resets.
    pub resets_at: i64,
}

impl Window {
    /// The percent used, such as `27%`, and the time from `now` to the
    /// reset, such as `5d 7h`.
    #[must_use]
    pub fn texts(&self, now: i64) -> (String, String) {
        (
            format!("{}%", self.used),
            short_duration(self.resets_at.saturating_sub(now)),
        )
    }
}

/// The last quota snapshot; a window the plan does not have is absent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Quota {
    /// Unix time in seconds at which the snapshot was taken.
    pub saved_at: i64,
    /// The five-hour window.
    pub five_hour: Option<Window>,
    /// The weekly window.
    pub seven_day: Option<Window>,
}

#[derive(Deserialize)]
struct StatusLine {
    rate_limits: Option<Value>,
}

#[derive(Deserialize)]
struct RawWindow {
    used_percentage: f64,
    resets_at: f64,
}

impl RawWindow {
    fn window(limits: &Value, key: &str) -> Option<Window> {
        let raw = Self::deserialize(limits.get(key)?).ok()?;
        Some(Window {
            used: raw.used_percentage.round().clamp(0.0, 100.0) as u8,
            resets_at: raw.resets_at as i64,
        })
    }

    fn unexpected(limits: &Value) -> bool {
        limits.as_object().is_none_or(|limits| {
            ["five_hour", "seven_day"].into_iter().any(|key| {
                limits
                    .get(key)
                    .is_some_and(|raw| !raw.is_null() && Self::deserialize(raw).is_err())
            })
        })
    }
}

fn rate_limits(input: &[u8]) -> Option<Value> {
    serde_json::from_slice::<StatusLine>(input)
        .ok()?
        .rate_limits
}

fn from_limits(limits: &Value, now: i64) -> Option<Quota> {
    let five_hour = RawWindow::window(limits, "five_hour");
    let seven_day = RawWindow::window(limits, "seven_day");
    (five_hour.is_some() || seven_day.is_some()).then_some(Quota {
        saved_at: now,
        five_hour,
        seven_day,
    })
}

/// Reads `rate_limits` from a status-line JSON, or `None` when it has no
/// readable window.
#[must_use]
pub fn from_status_line(input: &[u8], now: i64) -> Option<Quota> {
    from_limits(&rate_limits(input)?, now)
}

impl Quota {
    /// Whether the snapshot was taken more than an hour before `now`.
    #[must_use]
    pub fn is_stale(&self, now: i64) -> bool {
        now.saturating_sub(self.saved_at) > 3600
    }

    /// The windows that have not reset yet, keyed `last_5h` and `week`.
    #[must_use]
    pub fn windows(&self, now: i64) -> Vec<(&'static str, Window)> {
        [("last_5h", self.five_hour), ("week", self.seven_day)]
            .into_iter()
            .filter_map(|(key, window)| Some((key, window.filter(|w| w.resets_at > now)?)))
            .collect()
    }

    /// The windows the Claude widget gives a row: the live ones, none once
    /// the snapshot is stale.
    #[must_use]
    pub fn rows(&self, now: i64) -> Vec<(&'static str, Window)> {
        if self.is_stale(now) {
            Vec::new()
        } else {
            self.windows(now)
        }
    }

    /// An ASCII line such as `5h 42% | 7d 18%`, empty when no window is live.
    #[must_use]
    pub fn summary(&self, now: i64) -> String {
        self.windows(now)
            .iter()
            .map(|(key, window)| format!("{} {}%", short_name(key), window.used))
            .collect::<Vec<_>>()
            .join(" | ")
    }

    /// What the bar's item shows for each row: the window's short name
    /// (`5h`, `7d`), the percent used and the used fraction.
    #[must_use]
    pub fn bar_rows(&self, now: i64) -> Vec<(&'static str, String, f32)> {
        self.rows(now)
            .into_iter()
            .map(|(key, window)| {
                let window = Window {
                    used: window.used.min(100),
                    ..window
                };
                (
                    short_name(key),
                    window.texts(now).0,
                    f32::from(window.used) / 100.0,
                )
            })
            .collect()
    }
}

fn short_name(key: &str) -> &'static str {
    match key {
        "last_5h" => "5h",
        "week" => "7d",
        _ => "?",
    }
}

/// A short span such as `<1m`, `2h 14m` or `3d 4h`.
#[must_use]
pub fn short_duration(secs: i64) -> String {
    let (days, hours, minutes) = (secs / 86_400, secs / 3600 % 24, secs / 60 % 60);
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m")
    } else {
        "<1m".into()
    }
}

/// Where the snapshot lives, `claude-quota.json` in the data folder.
#[must_use]
pub fn default_path() -> PathBuf {
    path_in(env::var_os("LOCALAPPDATA"))
}

fn path_in(data: Option<OsString>) -> PathBuf {
    data.map_or_else(env::temp_dir, PathBuf::from)
        .join("KromaShell")
        .join("claude-quota.json")
}

/// Loads a snapshot, clamping the percents; `Ok(None)` when there is no file.
pub fn load(path: &Path) -> io::Result<Option<Quota>> {
    let file = match fs::File::open(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        file => file?,
    };
    let mut bytes = Vec::new();
    file.take(FILE_LIMIT).read_to_end(&mut bytes)?;
    let mut quota: Quota = serde_json::from_slice(&bytes)?;
    for window in [&mut quota.five_hour, &mut quota.seven_day]
        .into_iter()
        .flatten()
    {
        window.used = window.used.min(100);
    }
    Ok(Some(quota))
}

/// Saves a snapshot atomically using the shared config store writer.
pub fn save(path: &Path, quota: &Quota) -> io::Result<()> {
    let json = serde_json::to_vec(quota)?;
    crate::store::write_atomic(path, &json)
}

/// Reads the status-line input, prints the summary or the input itself with
/// `tee`, then saves the snapshot when `rate_limits` has a readable window.
/// `rate_limits` without windows keeps the old snapshot; one that is not an
/// object or has a window that cannot be read is an `InvalidData` error.
pub fn capture(
    mut input: impl Read,
    output: &mut impl Write,
    tee: bool,
    path: &Path,
    now: i64,
) -> io::Result<()> {
    let mut bytes = Vec::new();
    if let Err(error) = input.by_ref().take(INPUT_LIMIT).read_to_end(&mut bytes) {
        if tee {
            let _ = output.write_all(&bytes).and_then(|()| output.flush());
        }
        return Err(error);
    }
    let limits = rate_limits(&bytes);
    let quota = limits.as_ref().and_then(|limits| from_limits(limits, now));
    let printed = if tee {
        output
            .write_all(&bytes)
            .and_then(|()| io::copy(&mut input, output).map(drop))
    } else {
        match quota.as_ref().map(|quota| quota.summary(now)) {
            Some(line) if !line.is_empty() => writeln!(output, "{line}"),
            _ => Ok(()),
        }
    }
    .and_then(|()| output.flush());
    if let Some(quota) = quota {
        save(path, &quota)?;
    }
    if limits.as_ref().is_some_and(RawWindow::unexpected) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "rate_limits is not an object or has a window that cannot be read",
        ));
    }
    printed
}

/// The `statusLine` command for an executable, with forward slashes, in
/// single quotes when the shell would expand the path.
#[must_use]
pub fn status_command(exe: &Path) -> String {
    let exe = exe.to_string_lossy().replace('\\', "/");
    if exe
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "/:._-".contains(c))
    {
        format!("{exe} --claude-status")
    } else if exe.contains(['$', '`', '"']) {
        format!("'{}' --claude-status", exe.replace('\'', r"'\''"))
    } else {
        format!("\"{exe}\" --claude-status")
    }
}

#[cfg(test)]
mod tests;
