//! The shell: one hidden control window that receives system notifications
//! and IPC commands, one [`Screen`] per monitor, the services they draw and
//! everything the user can do.

mod depth;
mod desk;
mod desk_icons;
mod handlers;
mod ipc;
mod lifecycle;
mod screen_walls;
mod wallpaper;
mod workers;

pub(in crate::app) use handlers::bar_pins::lands;
#[cfg(test)]
use handlers::bar_pins::replace_ids;
pub(crate) use handlers::media::plays_from;
pub(in crate::app) use handlers::media::{clipboard_text, song_of};
pub(in crate::app) use handlers::windowing::belongs_to_an_app;
pub(crate) use handlers::windowing::take_focus;
pub(in crate::app) use lifecycle::wallpaper_stamp;
pub(in crate::app) use workers::{Work, wake};

use crate::app::ipc::UpdateCheck;
use crate::app::workers::MixerJob;
use crate::bluetooth;
use crate::hotkeys::Hooks;
use crate::media;
use crate::modules::launcher::LauncherState;
use crate::modules::session::SessionState;
use crate::render::Gpu;
use crate::screen::Screen;
use crate::state::SystemState;
use crate::tokens::Tokens;
use kromashell_config::Config;
use kromashell_shell::desktops::WindowDesktops;
use kromashell_shell::session as shell_session;
use kromashell_shell::status::AudioWatch;
use kromashell_shell::status::NetworkWatch;
use kromashell_shell::sysinfo::Sampler;
use kromashell_shell::tracker::WindowTracker;
use kromashell_shell::watch::FileWatch;
use kromashell_shell::watch::RegistryWatch;
use kromashell_theme::Theme;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicU32;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::Sender;
use std::sync::mpsc::SyncSender;
use std::time::Duration;
use std::time::Instant;
use std::time::SystemTime;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::HWINEVENTHOOK;
use windows::Win32::UI::WindowsAndMessaging::WM_APP;

pub const HEALTH_CHECK: u32 = WM_APP + 1;

pub const WM_AUDIO: u32 = WM_APP + 10;

pub const WM_NETWORK: u32 = WM_APP + 11;

pub const WM_BLUETOOTH: u32 = WM_APP + 12;

pub const WM_MEDIA: u32 = WM_APP + 13;

pub const WM_DESKTOPS: u32 = WM_APP + 14;

pub const WM_WORKER: u32 = WM_APP + 15;

pub const WM_LOCK_KEYS: u32 = WM_APP + 17;

/// Enter or Space while Star Play waits: PLAY.
pub const WM_STAR_PLAY: u32 = WM_APP + 41;

/// An arrow key on Star Play: YES ↔ NO.
pub const WM_STAR_TOGGLE: u32 = WM_APP + 42;

pub const WM_CONFIG: u32 = WM_APP + 18;

/// The wallpaper's registry key changed.
pub const WM_WALLPAPER: u32 = WM_APP + 19;

/// Wallpaper Engine's own wallpaper changed.
pub(in crate::app) const WM_ENGINE_WALLPAPER: u32 = WM_APP + 22;

/// A lyrics lookup ended.
pub const WM_LYRICS: u32 = WM_APP + 20;

/// Windows was about to show its volume or brightness indicator (hidden).
pub(in crate::app) const WM_SYSTEM_OSD: u32 = WM_APP + 21;

/// Windows' language switcher came up and was hidden.
pub(in crate::app) const WM_LANGUAGE: u32 = WM_APP + 43;

/// The built-in panel's brightness jumped (a brightness key, not the light
/// sensor's small steps).
pub(in crate::app) const WM_BRIGHTNESS: u32 = WM_APP + 44;

/// Start Menu or AppModel packages changed: reload the launcher's apps.
pub(in crate::app) const WM_APPS: u32 = WM_APP + 23;

/// Shell notification on `shell:AppsFolder` (carries a `SHCNRF_NewDelivery` lock).
pub(in crate::app) const WM_APPS_SHELL: u32 = WM_APP + 61;

pub(in crate::app) const TIMER_POLL: usize = 1;

pub(in crate::app) const TIMER_SECOND: usize = 2;

pub(in crate::app) const TIMER_WINDOWS: usize = 3;

pub(in crate::app) const TIMER_OSD: usize = 4;

/// A moment after the wallpaper's key changes, so the new file is in place.
pub(in crate::app) const TIMER_WALLPAPER: usize = 5;

/// When the next line of the lyrics starts.
pub(in crate::app) const TIMER_LYRICS: usize = 6;

/// Moves the lyrics island's wave while a song plays.
pub(in crate::app) const TIMER_WAVE: usize = 7;

/// Moves what animates on the desktop (a turning record, waves, hover
/// effects, drop places), only while something does.
pub(crate) const TIMER_DESK_ANIM: usize = 8;

/// How long nothing must have been open before memory is given back.
pub(in crate::app) const REST_AFTER: Duration = Duration::from_secs(12);

/// At rest with more RAM than this, what is not in use goes too.
pub(in crate::app) const REST_RAM: usize = 64 * 1024 * 1024;

/// How often it is given back anyway while nothing is open: songs, notices
/// and menus take some too.
pub(in crate::app) const REST_EVERY: Duration = Duration::from_secs(5 * 60);

/// A look at the pointer, a moment after a burst of mouse movement.
pub(in crate::app) const TIMER_POINTER: usize = 10;

pub(in crate::app) const TIMER_LOGO: usize = 11;

pub(in crate::app) const LOGO_EVERY: u32 = 40;

/// The pointer may have rested long enough on an edge shared with another
/// monitor.
pub(in crate::app) const TIMER_DWELL: usize = 40;

/// The keyboard languages bubble may have to go.
pub(in crate::app) const TIMER_KEYBOARD: usize = 41;

/// A keyboard language was asked for: did the app in front take it?
pub(in crate::app) const TIMER_LANGUAGE: usize = 42;

/// Is the panel of Windows that came to the front its Start menu?
pub(in crate::app) const TIMER_START: usize = 43;

/// The Windows key held for a moment: the bar's apps show their numbers.
pub(in crate::app) const TIMER_NUMBERS: usize = 44;

/// A bar that hides may have to go: the pointer left it a moment ago.
pub(in crate::app) const TIMER_BAR: usize = 70;

/// How long a bar that hides waits for the pointer to come back.
pub(in crate::app) const BAR_LEFT: Duration = Duration::from_millis(350);

/// A moment after an app is installed or removed, so the shortcut or
/// package registration has settled before enumerating `shell:AppsFolder`.
pub(in crate::app) const TIMER_APPS: usize = 45;

/// The visualizer's eye is about to blink.
pub(crate) const TIMER_BLINK: usize = 46;

/// Start reaches the front a little before Windows says it is open.
pub(in crate::app) const START_CHECKS: u8 = 8;

/// How long the launcher holds on to the keyboard after taking Start's
/// place: closing, Start hands it to the app that had it.
pub(in crate::app) const START_GRACE: Duration = Duration::from_millis(600);

/// How long the languages stay after Win+Space, and after the pointer
/// leaves them.
pub(in crate::app) const KEYBOARD_SHOWN: Duration = Duration::from_millis(1600);

pub(in crate::app) const KEYBOARD_LEFT: Duration = Duration::from_millis(500);

/// How long that is: longer than crossing to the other monitor takes.
pub(in crate::app) const EDGE_DWELL: Duration = Duration::from_millis(280);

/// How long the pointer rests at the sliders' edge before they come out.
pub(in crate::app) const OSD_DWELL: Duration = Duration::from_millis(400);

/// How long the pointer rests on an app before its windows' card comes out.
pub(in crate::app) const PREVIEW_DWELL: Duration = Duration::from_millis(400);

/// How often the pointer is looked at, at most, while the mouse moves.
pub(in crate::app) const POINTER_EVERY: Duration = Duration::from_millis(8);

/// How long the poll keeps running after the mouse last moved (hover
/// delays and drawers settling).
pub(in crate::app) const POINTER_LINGER: Duration = Duration::from_millis(1500);

/// Lines show this much early, so their slide is under way as they are
/// sung (the word sweep itself follows the exact position).
pub(in crate::app) const LYRICS_LEAD: Duration = Duration::from_millis(80);

pub(in crate::app) static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

pub(in crate::app) static CONFIG_CHANGED: AtomicU32 = AtomicU32::new(0);

/// Ids of the lyrics source menu: automatic, each service after it, and
/// looking the song up again. Above those of the desktop widgets' menus.
pub(in crate::app) const LYRICS_MENU: u32 = 900;

pub(in crate::app) const LYRICS_AGAIN: u32 = 950;

/// "Every service", then each of [`crate::lyrics::SOURCES`].
pub(in crate::app) const LYRICS_SERVER: u32 = 960;

/// How long an app started with Win+number may take to show a window
/// before pressing again starts it once more.
pub(in crate::app) const APP_KEY_STARTING: Duration = Duration::from_secs(5);

/// Menu ids from here on put an app in an app folder (or take it out).
pub(in crate::app) const FOLDER_ITEMS: u32 = 100;

/// Those from here on take it to another monitor (by its number).
pub(in crate::app) const MONITOR_ITEMS: u32 = 50;

/// How long between background looks for a newer version.
pub(in crate::app) const UPDATE_EVERY: Duration = Duration::from_secs(20 * 60 * 60);

/// How long without input counts as the user being away (an install
/// restarts the shell).
pub(in crate::app) const UPDATE_IDLE: Duration = Duration::from_secs(5 * 60);

/// How often KromaShell looks whether Wallpaper Engine started or closed.
pub(in crate::app) const ENGINE_CHECK: Duration = Duration::from_secs(3);

/// How often the screen sample behind the glass is taken again.
pub(in crate::app) const CAPTURE_REFRESH: Duration = Duration::from_secs(10);

/// How long "Later" puts the update bubble off.
pub(in crate::app) const UPDATE_SNOOZE: Duration = Duration::from_secs(6 * 60 * 60);

/// How long the "updated" bubble stays.
pub(in crate::app) const UPDATE_DONE_SHOWN: Duration = Duration::from_secs(12);

pub(in crate::app) struct DeskState {
    /// KromaShell's desktop, one layer per screen (see `desk`).
    pub(in crate::app) desks: Vec<crate::desktop::DesktopLayer>,
    /// The desktop is being edited.
    pub(in crate::app) editing: bool,
    /// How far each box is scrolled, by category key (not saved).
    pub(in crate::app) fence_scroll: std::collections::BTreeMap<String, f32>,
    /// The notes widget being written in.
    pub(in crate::app) note: Option<usize>,
    /// The widget the editor's inspector shows.
    pub(in crate::app) focus: Option<usize>,
    /// The inspector: how far it is scrolled, its open list and how far
    /// that is.
    pub(in crate::app) panel_scroll: f32,
    pub(in crate::app) list: Option<crate::actions::DeskList>,
    pub(in crate::app) list_scroll: f32,
    /// What the Desktop folder holds, and when its folders last changed.
    pub(in crate::app) items: Vec<kromashell_shell::desktop_items::DesktopItem>,
    pub(in crate::app) items_stamp: Vec<Option<SystemTime>>,
    /// The selected desktop item, the last click on one (for double
    /// clicks) and an item being dragged.
    pub(in crate::app) selected: Vec<String>,
    /// A selection rectangle being drawn: its layer, corners, and what was
    /// selected before it.
    pub(in crate::app) band: Option<desk_icons::Band>,
    pub(in crate::app) click: Option<(Instant, String)>,
    pub(in crate::app) icon_drag: Option<desk_icons::IconDrag>,
    pub(in crate::app) fence_drag: Option<desk_icons::FenceDrag>,
    /// The item under the pointer and since when, and the one it left
    /// (for the hover effect to fade in and out).
    pub(in crate::app) hover: Option<(String, Instant)>,
    pub(in crate::app) hover_left: Option<(String, Instant)>,
    /// The desktop's animation timer runs, and how often.
    pub(in crate::app) anim: bool,
    pub(in crate::app) anim_ms: u32,
    /// When the drip liquid last moved on.
    pub(in crate::app) drip_last: Option<Instant>,
    /// Follows Claude Code's logs between refreshes, on a worker.
    pub(in crate::app) claude: Arc<std::sync::Mutex<kromashell_shell::claude_usage::Tracker>>,
    pub(in crate::app) claude_busy: Arc<std::sync::atomic::AtomicBool>,
    /// The desktop items carried out to an application window.
    pub(in crate::app) carried_out: Option<desk_icons::IconDrag>,
    /// The unseen window that has the keyboard after a click on the desktop.
    pub(in crate::app) desk_keys: Option<desk_icons::DeskKeys>,
    /// Where what is dropped on a desktop will show once it is there.
    pub(in crate::app) desk_landing: Option<desk_icons::Landing>,
    /// Something of another program is dragged over a desktop: its layer
    /// and the point, in logical pixels.
    pub(in crate::app) desk_visitor: Option<(usize, (f32, f32))>,
    /// The pointer, and where the visualizer's eye looks on its way to it, in
    /// pixels of the whole desktop.
    pub(in crate::app) eye_target: (f32, f32),
    pub(in crate::app) eye_look: (f32, f32),
    /// The musical wallpaper moved in the last frame.
    pub(in crate::app) wall_moved: bool,
}

pub(in crate::app) struct WallpaperState {
    pub(in crate::app) source: Option<u32>,
    /// Rejects wallpaper results from an older file change.
    pub(in crate::app) generation: u64,
    /// Rejects logo results from an older configuration change.
    pub(in crate::app) logo_generation: u64,
    /// The screen the wallpaper gallery was opened for, from its menu.
    pub(in crate::app) target: Option<u32>,
    /// The next wallpaper read must not be skipped as unchanged.
    pub(in crate::app) forced: bool,
    /// The wallpaper the colours and the glass were last made from: its
    /// path and when the file was written.
    pub(in crate::app) stamp: Option<(PathBuf, Option<std::time::SystemTime>)>,
    /// `Control Panel\Desktop`, where Windows records the wallpaper however
    /// it is changed (Settings, slideshow, Spotlight, another app).
    pub(in crate::app) watch: Option<RegistryWatch>,
    /// Wallpaper Engine's folder, while it runs: its wallpaper decides the
    /// colours, and it changes without Windows' wallpaper changing.
    pub(in crate::app) engine_watch: Option<FileWatch>,
    /// The wallpaper Wallpaper Engine showed when the colours were last
    /// made.
    pub(in crate::app) engine_wallpaper: Option<PathBuf>,
    /// When Wallpaper Engine's running was last looked at.
    pub(in crate::app) engine_checked: Instant,
    /// The animated wallpaper playing behind the desktop, if any.
    pub(in crate::app) live: Option<crate::live_wallpaper::Live>,
    /// The wallpapers some screens have of their own, by their number, and
    /// how many were read (their pictures' numbers).
    pub(in crate::app) screen_walls: screen_walls::ScreenWalls,
    pub(in crate::app) screen_wall_count: u32,
    /// The picture being set in Windows now: shown before it answers.
    pub(in crate::app) setting: Option<PathBuf>,
    /// Since when the wallpaper's picture is being read.
    pub(in crate::app) reading: Option<Instant>,
}

pub(in crate::app) struct PlaybackState {
    pub(in crate::app) audio: Option<AudioWatch>,
    pub(in crate::app) _network: Option<NetworkWatch>,
    pub(in crate::app) _brightness: Option<kromashell_shell::power::BrightnessWatch>,
    /// When a brightness key may have been pressed: the sliders come out on
    /// the screen whose brightness turns out to have changed.
    pub(in crate::app) brightness_key: Option<Instant>,
    pub(in crate::app) bluetooth: Option<bluetooth::Monitor>,
    pub(in crate::app) media: Option<media::Watch>,
    pub(in crate::app) lyrics: Option<crate::lyrics::Fetcher>,
    /// Timing corrections the user made per song this session, in ms.
    pub(in crate::app) lyrics_offsets: std::collections::HashMap<crate::lyrics::Song, i32>,
    /// Whether the wave timer runs (an island shows a playing song).
    pub(in crate::app) wave_running: bool,
    /// The sound's analysis, while a song plays and something shows it.
    pub(in crate::app) spectrum: Option<kromashell_shell::spectrum::Spectrum>,
    /// Whether media timeline updates are subscribed (only while a
    /// dashboard shows the progress arc).
    pub(in crate::app) progress: bool,
    /// When the mixer's apps were last asked for, and whether the answer
    /// is still on its way.
    pub(in crate::app) mixer_asked: Option<Instant>,
    pub(in crate::app) mixer_pending: bool,
    /// Asks the mixer's worker to look again, or to change an app's level.
    pub(in crate::app) mixer_tx: Option<SyncSender<MixerJob>>,
    /// The mixer's microphone test, while it runs.
    pub(in crate::app) mic_test: Option<kromashell_shell::audio_devices::MicTest>,
    /// When the Wi-Fi panel last asked for a scan.
    pub(in crate::app) wifi_scanned: Option<Instant>,
    /// The weather error most recently written to the shell log.
    pub(in crate::app) weather_error_logged: Option<String>,
    /// The Claude quota error most recently written to the shell log.
    pub(in crate::app) claude_quota_error_logged: Option<String>,
    /// When the Bluetooth panel last looked.
    pub(in crate::app) bluetooth_looked: Option<Instant>,
    /// When the music last redrew the frame and the bar.
    pub(in crate::app) music_tick: Instant,
}

pub(in crate::app) struct InputState {
    /// The screen whose window has the keyboard (launcher/session open).
    pub(in crate::app) keyboard: Option<isize>,
    /// The window in front before the launcher took the keyboard, for
    /// tools (clipboard history, emoji) that act on it.
    pub(in crate::app) previous_front: isize,
    /// Looks left at the panel of Windows in front (see `TIMER_START`).
    pub(in crate::app) start_checks: u8,
    /// The last app in front: opening, Start puts windows of its own there.
    pub(in crate::app) last_app: isize,
    /// When the launcher took the place of Start (see `START_GRACE`).
    pub(in crate::app) start_replaced: Option<Instant>,
    /// The keyboard language just asked for, and the window it was asked of.
    pub(in crate::app) language_asked: Option<(kromashell_shell::keyboard::Context, isize)>,
    /// When the mouse last moved, when the pointer was last looked at, and
    /// whether a look is due shortly.
    pub(in crate::app) pointer_seen: Instant,
    pub(in crate::app) pointer_polled: Option<Instant>,
    pub(in crate::app) pointer_timer: bool,
    /// Whether the pointer poll and the animated logo run now.
    pub(in crate::app) poll_running: bool,
    pub(in crate::app) logo_running: bool,
    /// When the open dashboard was last redrawn for what moves in it.
    pub(in crate::app) dashboard_tick: Instant,
    /// When to give back the memory that opening things took: a while after
    /// the last of them closed.
    pub(in crate::app) rest_at: Option<Instant>,
    /// The launcher commands with a shortcut (id, keys), in the order they
    /// were registered, and the shortcuts Windows refused.
    pub(in crate::app) shortcuts: Vec<(String, String)>,
    pub(in crate::app) shortcuts_taken: Vec<String>,
    /// The app Win+number last started and when: while it has no window
    /// yet, pressing again must not start it once more.
    pub(in crate::app) app_key_launch: Option<(String, Instant)>,
    /// Windows to bring forward once the switch to their desktop lands.
    pub(in crate::app) pending_activation: Option<(usize, Vec<isize>)>,
    /// The app folder the launcher's `>folder` renames, when asked from
    /// its menu; a new folder otherwise.
    pub(in crate::app) renaming_folder: Option<usize>,
    /// The session action waiting for the Game Over to end.
    pub(in crate::app) after_overlay: Option<shell_session::Action>,
}

pub(in crate::app) struct WindowingState {
    pub(in crate::app) desktops_watch: Option<RegistryWatch>,
    /// Start Menu folders, `AppModel\Repository\Packages`, and `shell:AppsFolder`
    /// notifications: reloads the launcher's apps when one is installed or removed.
    pub(in crate::app) apps_watch: Option<kromashell_shell::apps::AppsWatch>,
    pub(in crate::app) window_desktops: Option<WindowDesktops>,
    pub(in crate::app) tracker: WindowTracker,
    pub(in crate::app) sampler: Sampler,
    pub(in crate::app) hooks: Hooks,
    pub(in crate::app) win_hooks: Vec<HWINEVENTHOOK>,
    /// Where Explorer moves its windows (see `watch_taskbar`).
    pub(in crate::app) taskbar_hook: Option<HWINEVENTHOOK>,
    /// Receives the notification area's icons while the shell replaces the
    /// taskbar, so the background apps bubble can press them.
    pub(in crate::app) tray_host: Option<crate::tray_host::TrayHost>,
    /// Apps pinned to Windows' taskbar: always in the bar, first.
    pub(in crate::app) pins: Vec<kromashell_shell::pins::Pin>,
    /// When each app and window was first seen, so the bar keeps them in
    /// opening order instead of Windows' most-recently-used order.
    pub(in crate::app) first_seen: std::collections::HashMap<String, u64>,
    pub(in crate::app) window_seen: std::collections::HashMap<isize, u64>,
    pub(in crate::app) seen_counter: u64,
    /// Numbers the window pictures, for their image cache keys.
    pub(in crate::app) preview_counter: u64,
    pub(in crate::app) captured_at: Instant,
    /// When a lost work-area reservation was last put back (at most every
    /// few seconds, so Windows and the shell never fight over it).
    pub(in crate::app) reservation_repaired: Option<Instant>,
    /// When our windows were last fitted to the screens again.
    pub(in crate::app) screens_repaired: Option<Instant>,
    /// When the reservation was put back lately, and until when putting it
    /// back is paused after a fight.
    pub(in crate::app) reservation_repairs: Vec<Instant>,
    pub(in crate::app) reservation_paused: Option<Instant>,
}

pub(in crate::app) struct WorkerState {
    pub(in crate::app) work_tx: Sender<Work>,
    pub(in crate::app) work_rx: Receiver<Work>,
    pub(in crate::app) brightness_tx: Option<SyncSender<(isize, Option<f32>)>>,
    /// When Settings last looked for a newer version in the background,
    /// and the version whose bubble the user closed.
    pub(in crate::app) update_check: UpdateCheck,
    /// When the "updated" bubble came out.
    pub(in crate::app) update_done: Option<Instant>,
}

pub struct App {
    pub(in crate::app) gpu: Gpu,
    pub(in crate::app) control: HWND,
    pub(in crate::app) screens: Vec<Screen>,
    pub(in crate::app) config: Config,
    pub(in crate::app) config_path: PathBuf,
    pub(in crate::app) config_stamp: Option<SystemTime>,
    pub(in crate::app) tokens: Tokens,
    pub(in crate::app) theme: Theme,
    /// The other mode's palette (light when the theme is dark, and the
    /// reverse), for widgets whose text sits right on the wallpaper.
    pub(in crate::app) theme_other: Theme,
    pub(in crate::app) state: SystemState,
    pub(in crate::app) launcher: LauncherState,
    pub(in crate::app) session: SessionState,
    /// Files to drag out of the shelf, once this event is handled.
    pub drag_out: Option<Vec<PathBuf>>,
    pub quit: bool,
    /// Quitting because the graphics card went away: the guard brings the
    /// shell back.
    pub gpu_lost: bool,
    /// Quitting to go back to Windows: the taskbar is given back and File
    /// Explorer restarted on the way out.
    pub(in crate::app) return_to_windows: bool,
    /// Whether liquid glass was on when the colours were last worked out.
    pub(in crate::app) liquid: bool,
    pub(in crate::app) desk: DeskState,
    pub(in crate::app) wall: WallpaperState,
    pub(in crate::app) playback: PlaybackState,
    pub(in crate::app) input: InputState,
    pub(in crate::app) win: WindowingState,
    pub(in crate::app) workers: WorkerState,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::Action;
    use crate::app::{
        handlers::{
            audio_net::clicked_outside,
            events::is_windows_arrow,
            launcher::{can_run_as_admin, starting},
        },
        ipc::{UpdateCheck, is_known_command, newer},
        lifecycle::wallpaper_result_is_current,
    };

    #[test]
    fn an_app_on_its_way_is_not_started_twice() {
        let now = Instant::now();
        let last = ("brave".to_string(), now);
        assert!(starting(Some(&last), "brave", now + Duration::from_secs(1)));
        assert!(!starting(
            Some(&last),
            "store",
            now + Duration::from_secs(1)
        ));
        assert!(!starting(Some(&last), "brave", now + APP_KEY_STARTING));
        assert!(!starting(None, "brave", now));
    }

    #[test]
    fn a_kept_shortcut_takes_its_place_once() {
        let kept = [("desk/a.lnk".to_string(), "pins/a.lnk".to_string())];
        let mut ids = ["x", "desk/a.lnk", "y", "PINS/a.lnk"]
            .map(String::from)
            .to_vec();
        replace_ids(&mut ids, &kept);
        assert_eq!(ids, ["x", "pins/a.lnk", "y"]);
    }

    #[test]
    fn win_arrows_are_left_to_windows() {
        assert!(is_windows_arrow(0x25, true));
        assert!(is_windows_arrow(0x26, true));
        assert!(is_windows_arrow(0x27, true));
        assert!(is_windows_arrow(0x28, true));
        assert!(!is_windows_arrow(0x25, false));
        assert!(!is_windows_arrow(0x41, true));
    }

    #[test]
    fn only_path_backed_apps_can_run_as_admin() {
        assert!(can_run_as_admin(
            r"shell:AppsFolder\C:\Program Files\App\app.exe"
        ));
        assert!(!can_run_as_admin(
            r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
        ));
    }

    #[test]
    fn players_match_their_apps() {
        // Programs by their file name, with or without ".exe".
        assert!(plays_from(
            r"c:\users\a\appdata\roaming\spotify\spotify.exe",
            "Spotify.exe"
        ));
        assert!(plays_from(
            r"c:\program files\google\chrome\application\chrome.exe",
            "Chrome"
        ));
        assert!(!plays_from(r"c:\windows\explorer.exe", "Chrome"));
        // A Store app's window known by its program's path (the version
        // between its name and publisher).
        assert!(plays_from(
            r"c:\program files\windowsapps\spotifyab.spotifymusic_1.255.505.0_x64__zpdnekdrzrea0\spotify.exe",
            "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"
        ));
        // Browsers and their web apps, either way round.
        assert!(plays_from(r"shell:AppsFolder\Brave._crx_abc", "Brave"));
        assert!(plays_from(
            r"c:\program files\bravesoftware\brave-browser\application\brave.exe",
            "Brave._crx_abc"
        ));
        // Store apps by their package.
        assert!(plays_from(
            r"shell:AppsFolder\SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify",
            "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"
        ));
        assert!(!plays_from(
            r"shell:AppsFolder\Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
            "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"
        ));
    }

    #[test]
    fn knows_its_commands() {
        assert!(is_known_command("drawers toggle launcher"));
        assert!(is_known_command("launcher toggle"));
        assert!(is_known_command("scheme variant vibrant"));
        assert!(is_known_command("wallpaper set C:\\walls\\a b.jpg"));
        assert!(!is_known_command("rm -rf"));
        assert!(is_known_command("drawers close"));
        assert!(is_known_command("osd show"));
        assert!(is_known_command("update available 0.1.36"));
        assert!(!is_known_command("update available"));
        assert!(!is_known_command(""));
    }

    #[test]
    fn validates_drawer_commands() {
        assert!(is_known_command("drawers toggle launcher"));
        assert!(is_known_command("drawers open wifi"));
        assert!(is_known_command("drawers close bluetooth"));
        assert!(is_known_command("drawers toggle battery"));
        assert!(is_known_command("battery toggle"));
        assert!(is_known_command("launcher toggle"));
        assert!(!is_known_command("drawers toggle"));
        assert!(!is_known_command("drawers toggle unknown"));
        assert!(!is_known_command("drawers toggle launcher extra"));
        assert!(!is_known_command("drawers toggle unknown extra"));
    }

    #[test]
    fn battery_clicks_only_close_outside_the_popout() {
        let content = kromashell_core::geom::Rect::new(100.0, 100.0, 200.0, 200.0);
        let own = Action::ToggleBattery;
        assert!(!clicked_outside(content, (150.0, 150.0), None, &own));
        assert!(clicked_outside(content, (50.0, 50.0), None, &own));
        assert!(!clicked_outside(content, (50.0, 50.0), Some(&own), &own));
        let other = Some(&Action::ToggleInbox);
        assert!(clicked_outside(content, (50.0, 50.0), other, &own));
    }

    #[test]
    fn rejects_stale_wallpaper_results() {
        assert!(wallpaper_result_is_current(7, 7));
        assert!(!wallpaper_result_is_current(7, 6));
    }

    #[test]
    fn the_update_check_survives_a_restart() {
        let check = UpdateCheck {
            last: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)),
            dismissed: Some("0.1.36".into()),
            pending: Some("0.1.70".into()),
            snoozed: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_003_600)),
        };
        // A file written by an older version (two lines) still reads.
        assert_eq!(UpdateCheck::parse("1800000000\n0.1.36\n").pending, None);
        assert!(newer("0.1.65", "0.1.64"));
        assert!(newer("0.2.0", "0.1.99"));
        assert!(!newer("0.1.64", "0.1.64"));
        assert!(!newer("0.1.9", "0.1.10"));
        assert_eq!(UpdateCheck::parse(&check.text()), check);
        // Nothing saved yet, or a damaged file: look now, nothing closed.
        assert_eq!(UpdateCheck::parse(""), UpdateCheck::default());
        assert_eq!(UpdateCheck::parse("garbage"), UpdateCheck::default());
    }

    #[test]
    fn the_update_check_comes_once_a_day() {
        let last = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let check = UpdateCheck {
            last: Some(last),
            ..UpdateCheck::default()
        };
        assert!(UpdateCheck::default().due(last));
        assert!(!check.due(last + Duration::from_secs(60 * 60)));
        assert!(check.due(last + UPDATE_EVERY));
        // A clock set back does not hold the next look off.
        assert!(check.due(last - Duration::from_secs(60)));
    }
}
