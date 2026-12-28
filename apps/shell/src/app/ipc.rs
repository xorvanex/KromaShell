#[cfg(debug_assertions)]
use std::net::{SocketAddr, TcpStream};

use crate::actions::Action;
use crate::app::App;
use crate::app::UPDATE_EVERY;
use crate::app::UPDATE_IDLE;
use crate::media::Control;
use crate::modules::Edge;
use crate::strings;
use kromashell_shell::desktops;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;
use std::time::SystemTime;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::HSTRING;
use windows::core::w;

fn is_unc(path: &str) -> bool {
    path.starts_with("\\\\") || path.starts_with("//")
}

fn is_semver(version: &str) -> bool {
    let mut parts = version.split('.');
    let Some(a) = parts.next() else { return false };
    let Some(b) = parts.next() else { return false };
    let Some(c) = parts.next() else { return false };
    parts.next().is_none()
        && [a, b, c]
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Whether the shell understands `command` (checked in the window procedure
/// so the sender gets an immediate answer).
pub fn is_known_command(command: &str) -> bool {
    let words: Vec<&str> = command.split_whitespace().collect();
    match words.as_slice() {
        ["wallpaper", "set", rest @ ..] => !rest.is_empty() && !is_unc(&rest.join(" ")),
        ["update", "available", version] => is_semver(version),
        _ => matches!(
            words.as_slice(),
            ["drawers", "close"]
                | [
                    "drawers",
                    "toggle" | "open" | "close",
                    "launcher"
                        | "session"
                        | "dashboard"
                        | "wifi"
                        | "bluetooth"
                        | "battery"
                        | "notifications"
                ]
                | [
                    "launcher" | "session" | "dashboard",
                    "toggle" | "open" | "close"
                ]
                | ["quit"]
                | ["reload"]
                | ["apps", "reload"]
                | ["scheme", "variant" | "mode", _]
                | ["mpris", "playPause" | "next" | "previous"]
                | ["lyrics", "toggle"]
                | ["desktop", "edit", "on" | "off"]
                | ["workspace", _]
                | ["osd", "show" | "mixer"]
                | [
                    "wifi" | "bluetooth" | "battery" | "notifications",
                    "toggle" | "open" | "close"
                ]
                | ["update", "progress", _]
                | ["update", "installing" | "failed"]
        ),
    }
}

/// KromaShell's Settings app, installed beside the shell.
pub(in crate::app) fn settings_exe() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("kromashell-settings.exe")))
        .filter(|path| path.is_file())
}

/// In debug builds the Settings WebView needs the Vite server. When it is not
/// running, open the shell config directly instead of a dead localhost page.
pub(in crate::app) fn settings_dev_server_available() -> bool {
    #[cfg(debug_assertions)]
    {
        let address = SocketAddr::from(([127, 0, 0, 1], 1420));
        TcpStream::connect_timeout(&address, Duration::from_millis(200)).is_ok()
    }
    #[cfg(not(debug_assertions))]
    {
        true
    }
}

/// What the shell remembers about updates between runs: when Settings last
/// looked, and the version whose bubble the user closed. Kept beside
/// `shell.json` as two lines (Unix seconds, version).
#[derive(Debug, Default, PartialEq, Eq)]
pub(in crate::app) struct UpdateCheck {
    pub(in crate::app) last: Option<SystemTime>,
    pub(in crate::app) dismissed: Option<String>,
    /// A newer version known to be out and not installed yet.
    pub(in crate::app) pending: Option<String>,
    /// Until when the user put its bubble off ("Later").
    pub(in crate::app) snoozed: Option<SystemTime>,
}

impl UpdateCheck {
    pub(in crate::app) fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    pub(in crate::app) fn parse(text: &str) -> Self {
        let mut lines = text.lines().map(str::trim);
        let last = lines
            .next()
            .and_then(|secs| secs.parse::<u64>().ok())
            .map(|secs| SystemTime::UNIX_EPOCH + Duration::from_secs(secs));
        let version = |line: Option<&str>| {
            line.filter(|version| !version.is_empty())
                .map(str::to_string)
        };
        let dismissed = version(lines.next());
        let pending = version(lines.next());
        let snoozed = lines
            .next()
            .and_then(|secs| secs.parse::<u64>().ok())
            .filter(|&secs| secs > 0)
            .map(|secs| SystemTime::UNIX_EPOCH + Duration::from_secs(secs));
        Self {
            last,
            dismissed,
            pending,
            snoozed,
        }
    }

    pub(in crate::app) fn text(&self) -> String {
        let secs = |at: Option<SystemTime>| {
            at.and_then(|at| at.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map_or(0, |since| since.as_secs())
        };
        format!(
            "{}\n{}\n{}\n{}\n",
            secs(self.last),
            self.dismissed.as_deref().unwrap_or(""),
            self.pending.as_deref().unwrap_or(""),
            secs(self.snoozed),
        )
    }

    pub(in crate::app) fn save(&self, path: &Path) {
        if let Err(error) = std::fs::write(path, self.text()) {
            kromashell_shell::log::line(&format!("could not save the update check: {error}"));
        }
    }

    /// Whether it is time to look again. A clock set back counts as due.
    pub(in crate::app) fn due(&self, now: SystemTime) -> bool {
        self.last.is_none_or(|last| match now.duration_since(last) {
            Ok(since) => since >= UPDATE_EVERY,
            Err(_) => true,
        })
    }
}

/// Whether version `a` is newer than `b` (`major.minor.patch`).
pub(in crate::app) fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> {
        v.trim_start_matches('v')
            .split('.')
            .map(|n| n.parse().unwrap_or(0))
            .collect()
    };
    parts(a) > parts(b)
}

pub(in crate::app) fn update_check_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name("update-check.txt")
}

/// How long since the user last touched the keyboard or mouse.
pub(in crate::app) fn idle_for() -> Duration {
    let mut info = windows::Win32::UI::Input::KeyboardAndMouse::LASTINPUTINFO {
        cbSize: size_of::<windows::Win32::UI::Input::KeyboardAndMouse::LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: Out-pointer is a valid local of the size given.
    unsafe {
        if !windows::Win32::UI::Input::KeyboardAndMouse::GetLastInputInfo(&raw mut info).as_bool() {
            return Duration::ZERO;
        }
        let now = windows::Win32::System::SystemInformation::GetTickCount();
        Duration::from_millis(u64::from(now.wrapping_sub(info.dwTime)))
    }
}

pub(in crate::app) fn open_uri(uri: &str) {
    // SAFETY: The strings live for the call.
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(uri),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

/// Whether the pointer is on `bubble` (hanging off `edge`) or on the way
/// there from `button`, the bar icon it grows out of.
pub(in crate::app) fn bubble_reached(
    pointer: Option<(f32, f32)>,
    bubble: kromashell_core::geom::Rect,
    button: Option<kromashell_core::geom::Rect>,
    edge: Edge,
) -> bool {
    let Some((x, y)) = pointer else {
        return false;
    };
    match edge {
        // The near side (toward the bar) is left open for the crossing.
        Edge::Left => x <= bubble.right() && y >= bubble.y && y <= bubble.bottom(),
        Edge::Right => x >= bubble.x && y >= bubble.y && y <= bubble.bottom(),
        Edge::Top => {
            x >= bubble.x
                && x <= bubble.right()
                && y >= button.map_or(bubble.y, |r| r.y)
                && y <= bubble.bottom()
        }
        Edge::Bottom => {
            x >= bubble.x
                && x <= bubble.right()
                && y >= bubble.y
                && y <= button.map_or(bubble.bottom(), |r| r.bottom())
        }
    }
}

impl App {
    /// Settings found a newer version (and the user installs by hand): it
    /// is remembered as pending, and its bubble comes out unless the user
    /// put it off a moment ago.
    pub(in crate::app) fn update_available(&mut self, version: &str) {
        let version = version.trim_start_matches('v');
        if !self.config.general.check_updates || !newer(version, env!("CARGO_PKG_VERSION")) {
            return;
        }
        if self.workers.update_check.pending.as_deref() != Some(version) {
            self.workers.update_check.pending = Some(version.to_string());
            self.workers.update_check.snoozed = None;
            self.workers
                .update_check
                .save(&update_check_path(&self.config_path));
        }
        self.remind_update();
    }

    /// At start: a pending version that is now the running one was just
    /// installed, and the bubble says so; one still waiting comes back.
    pub(in crate::app) fn resume_update(&mut self) {
        let current = env!("CARGO_PKG_VERSION");
        if let Some(pending) = self.workers.update_check.pending.clone()
            && !newer(&pending, current)
        {
            self.workers.update_check.pending = None;
            self.workers.update_check.snoozed = None;
            self.workers
                .update_check
                .save(&update_check_path(&self.config_path));
            if pending == current {
                self.remember(
                    crate::data::inbox::Kind::Update,
                    &format!("KromaShell {pending}"),
                    strings::word("inbox_updated"),
                );
                self.state.update = Some(pending);
                self.state.update_status = crate::modules::update::UpdateStatus::Done;
                self.workers.update_done = Some(Instant::now());
            }
        }
        self.remind_update();
    }

    /// Brings the bubble of the pending update back once "Later" is over.
    pub(in crate::app) fn remind_update(&mut self) {
        if self.state.update.is_some() || !self.config.general.check_updates {
            return;
        }
        let Some(pending) = self.workers.update_check.pending.clone() else {
            return;
        };
        if self
            .workers
            .update_check
            .snoozed
            .is_some_and(|until| SystemTime::now() < until)
            || !newer(&pending, env!("CARGO_PKG_VERSION"))
        {
            return;
        }
        if self.state.update.as_ref() != Some(&pending) {
            self.remember(
                crate::data::inbox::Kind::Update,
                &format!("KromaShell {pending}"),
                strings::word("inbox_update"),
            );
        }
        self.state.update = Some(pending);
        self.state.update_status = crate::modules::update::UpdateStatus::Offered;
        self.mark_all_dirty();
    }

    /// Once a day, while the user is away, starts Settings in the
    /// background: it looks for a newer version, then installs it or tells
    /// the shell (Settings → automatic updates). The shell itself never
    /// touches the network.
    pub(in crate::app) fn maybe_check_for_update(&mut self) {
        if !self.config.general.check_updates
            || self.state.update.is_some()
            || !self.workers.update_check.due(SystemTime::now())
            || idle_for() < UPDATE_IDLE
        {
            return;
        }
        let Some(settings) = settings_exe() else {
            return;
        };
        // Recorded first: a failing start is not retried every minute.
        self.workers.update_check.last = Some(SystemTime::now());
        self.workers
            .update_check
            .save(&update_check_path(&self.config_path));
        if let Err(error) = std::process::Command::new(&settings)
            .arg("--update")
            .spawn()
        {
            kromashell_shell::log::line(&format!("could not look for updates: {error}"));
        }
    }

    pub(in crate::app) fn command(&mut self, command: &str) {
        let words: Vec<&str> = command.split_whitespace().collect();
        match words.as_slice() {
            ["drawers", "close"] => self.perform(Action::CloseDrawers),
            ["drawers", verb, name, ..] | [name, verb]
                if matches!(*verb, "toggle" | "open" | "close") =>
            {
                let name = name.trim();
                let open_now = match name {
                    "launcher" => self.screens.iter().any(|s| s.launcher.wanted),
                    "session" => self.screens.iter().any(|s| s.session.wanted),
                    "dashboard" => self.screens.iter().any(|s| s.dashboard.wanted),
                    "wifi" => self.screens.iter().any(|s| s.wifi.wanted),
                    "bluetooth" => self.screens.iter().any(|s| s.bluetooth.wanted),
                    "battery" => self.screens.iter().any(|s| s.battery.wanted),
                    "notifications" => self.screens.iter().any(|s| s.inbox.wanted),
                    _ => false,
                };
                let want = match *verb {
                    "open" => true,
                    "close" => false,
                    _ => !open_now,
                };
                if want != open_now {
                    match name {
                        "launcher" => self.toggle_launcher(),
                        "session" => self.toggle_session(),
                        "dashboard" => self.toggle_dashboard(),
                        "wifi" => self.toggle_wifi(),
                        "bluetooth" => self.toggle_bluetooth(),
                        "battery" => self.toggle_battery(),
                        "notifications" => self.toggle_inbox(),
                        _ => {}
                    }
                }
            }
            ["quit"] => self.quit = true,
            ["reload"] => self.reload_config(),
            ["apps", "reload"] => self.reload_apps(),
            ["osd", "show"] => self.show_osd(),
            ["osd", "mixer"] => {
                self.show_osd();
                if !self.screens.iter().any(|s| s.mixer.wanted) {
                    self.perform(Action::ToggleMixer);
                }
            }
            ["update", "available", version] if is_semver(version) => {
                self.update_available(version);
            }
            ["update", "progress", done] => {
                if let Ok(done) = done.parse::<f32>()
                    && self.state.update.is_some()
                {
                    self.state.update_status =
                        crate::modules::update::UpdateStatus::Downloading(done.clamp(0.0, 1.0));
                    self.mark_all_dirty();
                }
            }
            ["update", "installing"] if self.state.update.is_some() => {
                self.state.update_status = crate::modules::update::UpdateStatus::Installing;
                self.mark_all_dirty();
            }
            ["update", "failed"] if self.state.update.is_some() => {
                self.state.update_status = crate::modules::update::UpdateStatus::Failed;
                self.mark_all_dirty();
            }
            ["wallpaper", "set", rest @ ..] if !rest.is_empty() => {
                let target = rest.join(" ");
                if !is_unc(&target) {
                    self.perform(Action::SetWallpaper(PathBuf::from(target)));
                }
            }
            ["scheme", "variant", v] => self.perform(Action::SetVariant((*v).to_string())),
            ["scheme", "mode", m] => self.perform(Action::SetMode(*m != "light")),
            ["mpris", "playPause"] => self.perform(Action::Media(Control::PlayPause)),
            ["mpris", "next"] => self.perform(Action::Media(Control::Next)),
            ["mpris", "previous"] => self.perform(Action::Media(Control::Previous)),
            ["lyrics", "toggle"] => self.perform(Action::ToggleLyrics),
            ["desktop", "edit", on] => {
                self.perform(Action::Desk(crate::actions::Desk::Edit(*on != "off")))
            }
            ["workspace", n] => {
                if let Ok(n) = n.parse::<usize>() {
                    desktops::go_to(n.saturating_sub(1));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_rejects_unc_and_empty_wallpapers() {
        assert!(!is_known_command("wallpaper set"));
        assert!(!is_known_command("wallpaper set \\\\server\\share\\bg.png"));
        assert!(!is_known_command("wallpaper set //server/share/bg.png"));
        assert!(is_known_command("wallpaper set C:\\Walls\\sky.png"));
    }

    #[test]
    fn ipc_requires_strict_semver_for_update_available() {
        assert!(is_known_command("update available 1.2.3"));
        assert!(!is_known_command("update available v1.2.3"));
        assert!(!is_known_command("update available 1.2"));
        assert!(!is_known_command("update available 1.2.3-beta"));
        assert!(!is_known_command("update available 1.2.3.4"));
        assert!(!is_known_command("update available abc.def.ghi"));
    }
}
