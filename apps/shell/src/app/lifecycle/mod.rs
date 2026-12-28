mod runtime;

use crate::app::App;
use crate::app::CONFIG_CHANGED;
use crate::app::DeskState;
use crate::app::HEALTH_CHECK;
use crate::app::InputState;
use crate::app::PlaybackState;
use crate::app::REST_AFTER;
use crate::app::TASKBAR_CREATED;
use crate::app::TIMER_SECOND;
use crate::app::WM_APPS;
use crate::app::WM_APPS_SHELL;
use crate::app::WM_AUDIO;
use crate::app::WM_BLUETOOTH;
use crate::app::WM_BRIGHTNESS;
use crate::app::WM_CONFIG;
use crate::app::WM_DESKTOPS;
use crate::app::WM_LANGUAGE;
use crate::app::WM_LYRICS;
use crate::app::WM_MEDIA;
use crate::app::WM_NETWORK;
use crate::app::WM_SYSTEM_OSD;
use crate::app::WM_WALLPAPER;
use crate::app::WM_WORKER;
use crate::app::WallpaperState;
use crate::app::WindowingState;
use crate::app::WorkerState;
use crate::app::handlers::events::NO_RAW_MOUSE;
use crate::app::handlers::events::POINTER_PENDING;
use crate::app::handlers::render::HiddenLayers;
use crate::app::handlers::windowing::full_screen_app;
use crate::app::ipc::UpdateCheck;
use crate::app::ipc::is_known_command;
use crate::app::ipc::update_check_path;
use crate::app::workers::Work;
use crate::app::workers::wake;
use crate::bluetooth;
use crate::events;
use crate::events::Event;
use crate::hotkeys;
use crate::hotkeys::Hooks;
use crate::media;
use crate::modules::bar;
use crate::modules::launcher::LauncherState;
use crate::modules::session::SessionState;
use crate::render::Gpu;
use crate::render::paint;
use crate::screen;
use crate::screen::Screen;
use crate::state::Logo;
use crate::state::SystemState;
use crate::strings;
use crate::tokens::Tokens;
use anyhow::{Context, Result};
use kromashell_config::Config;
use kromashell_config::SchemeSource;
use kromashell_config::Side;
use kromashell_shell::desktops;
use kromashell_shell::desktops::WindowDesktops;
use kromashell_shell::icons::IconImage;
use kromashell_shell::monitors as displays;
use kromashell_shell::shell_link;
use kromashell_shell::start_menu;
use kromashell_shell::status::AudioWatch;
use kromashell_shell::status::NetworkWatch;
use kromashell_shell::sysinfo::Sampler;
use kromashell_shell::system;
use kromashell_shell::taskbar;
use kromashell_shell::tracker::WindowTracker;
use kromashell_shell::watch::RegistryWatch;
use kromashell_shell::workarea;
use kromashell_shell::workarea::Reserve;
use kromashell_theme::Theme;
use kromashell_theme::Variant;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;
use std::time::Instant;
use windows::Win32::Foundation::HWND;
use windows::Win32::Foundation::LPARAM;
use windows::Win32::Foundation::LRESULT;
use windows::Win32::Foundation::RECT;
use windows::Win32::Foundation::WPARAM;
use windows::Win32::Graphics::Gdi::GetMonitorInfoW;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::Graphics::Gdi::MONITORINFO;
use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;
use windows::Win32::System::Com::CoInitializeEx;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::HWINEVENTHOOK;
use windows::Win32::UI::Accessibility::SetWinEventHook;
use windows::Win32::UI::Accessibility::UnhookWinEvent;
use windows::Win32::UI::WindowsAndMessaging::CreateWindowExW;
use windows::Win32::UI::WindowsAndMessaging::DefWindowProcW;
use windows::Win32::UI::WindowsAndMessaging::EVENT_OBJECT_CREATE;
use windows::Win32::UI::WindowsAndMessaging::EVENT_OBJECT_DESTROY;
use windows::Win32::UI::WindowsAndMessaging::EVENT_OBJECT_HIDE;
use windows::Win32::UI::WindowsAndMessaging::EVENT_OBJECT_LOCATIONCHANGE;
use windows::Win32::UI::WindowsAndMessaging::EVENT_OBJECT_NAMECHANGE;
use windows::Win32::UI::WindowsAndMessaging::EVENT_OBJECT_REORDER;
use windows::Win32::UI::WindowsAndMessaging::EVENT_OBJECT_SHOW;
use windows::Win32::UI::WindowsAndMessaging::EVENT_SYSTEM_FOREGROUND;
use windows::Win32::UI::WindowsAndMessaging::EVENT_SYSTEM_MINIMIZEEND;
use windows::Win32::UI::WindowsAndMessaging::EVENT_SYSTEM_MINIMIZESTART;
use windows::Win32::UI::WindowsAndMessaging::EVENT_SYSTEM_MOVESIZEEND;
use windows::Win32::UI::WindowsAndMessaging::GetDesktopWindow;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::Win32::UI::WindowsAndMessaging::OBJID_WINDOW;
use windows::Win32::UI::WindowsAndMessaging::PostQuitMessage;
use windows::Win32::UI::WindowsAndMessaging::RegisterClassW;
use windows::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW;
use windows::Win32::UI::WindowsAndMessaging::SetTimer;
use windows::Win32::UI::WindowsAndMessaging::WINEVENT_OUTOFCONTEXT;
use windows::Win32::UI::WindowsAndMessaging::WINEVENT_SKIPOWNPROCESS;
use windows::Win32::UI::WindowsAndMessaging::WM_APP;
use windows::Win32::UI::WindowsAndMessaging::WM_CLOSE;
use windows::Win32::UI::WindowsAndMessaging::WM_COPYDATA;
use windows::Win32::UI::WindowsAndMessaging::WM_DISPLAYCHANGE;
use windows::Win32::UI::WindowsAndMessaging::WM_ENDSESSION;
use windows::Win32::UI::WindowsAndMessaging::WM_HOTKEY;
use windows::Win32::UI::WindowsAndMessaging::WM_QUERYENDSESSION;
use windows::Win32::UI::WindowsAndMessaging::WM_SETTINGCHANGE;
use windows::Win32::UI::WindowsAndMessaging::WM_TIMER;
use windows::Win32::UI::WindowsAndMessaging::WNDCLASSW;
use windows::Win32::UI::WindowsAndMessaging::WS_EX_TOOLWINDOW;
use windows::Win32::UI::WindowsAndMessaging::WS_POPUP;
use windows::core::HSTRING;
use windows::core::PCWSTR;
use windows::core::w;

pub(in crate::app) unsafe extern "system" fn control_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COPYDATA => {
            // SAFETY: This is a WM_COPYDATA being handled.
            let Some(command) = (unsafe { shell_link::read_command(lparam) }) else {
                return LRESULT(0);
            };
            let known = is_known_command(&command);
            if known {
                events::push(Event::Command(command));
            }
            LRESULT(isize::from(known))
        }
        HEALTH_CHECK => {
            // Every few seconds, so a still screen notices it too.
            events::push(Event::CheckGpu);
            LRESULT(1)
        }
        // The mouse moved, anywhere (raw input, see `listen_to_mouse`).
        windows::Win32::UI::WindowsAndMessaging::WM_INPUT => {
            if !POINTER_PENDING.swap(true, Ordering::AcqRel) {
                events::push(Event::PointerMoved);
            }
            // SAFETY: Default handling frees the raw input.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_TIMER => {
            events::push(Event::Timer(wparam.0));
            LRESULT(0)
        }
        WM_HOTKEY => {
            events::push(Event::Hotkey(wparam.0 as i32));
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            let area = if lparam.0 == 0 {
                String::new()
            } else {
                // SAFETY: For WM_SETTINGCHANGE, a non-null lparam is a string.
                unsafe {
                    PCWSTR(lparam.0 as *const u16)
                        .to_string()
                        .unwrap_or_default()
                }
            };
            events::push(Event::SettingChange {
                action: wparam.0 as u32,
                area,
            });
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            events::push(Event::DisplayChange);
            LRESULT(0)
        }
        WM_QUERYENDSESSION => LRESULT(1),
        WM_ENDSESSION | WM_CLOSE => {
            events::push(Event::Quit);
            LRESULT(0)
        }
        WM_APPS_SHELL => {
            kromashell_shell::apps::release_shell_notification(wparam.0, lparam.0);
            events::push(Event::Service(WM_APPS));
            LRESULT(0)
        }
        m if (WM_APP + 10..WM_APP + 60).contains(&m) => {
            events::push(Event::Service(m));
            LRESULT(0)
        }
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            events::push(Event::TaskbarCreated);
            LRESULT(0)
        }
        m if m != 0 && m == CONFIG_CHANGED.load(Ordering::Relaxed) => {
            events::push(Event::Service(WM_CONFIG));
            LRESULT(0)
        }
        // SAFETY: Default handling for everything else.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub(in crate::app) unsafe extern "system" fn win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    // The order of the windows changed (told of the desktop window that
    // holds them all): Win+D may have put Windows' desktop over ours, with no
    // other window opening, closing or coming to the front.
    if event == EVENT_OBJECT_REORDER {
        // SAFETY: Plain query.
        if hwnd == unsafe { GetDesktopWindow() } {
            events::push(Event::Reordered);
        }
        return;
    }
    if object != OBJID_WINDOW.0 || child != 0 || hwnd.is_invalid() {
        return;
    }
    if matches!(event, EVENT_OBJECT_SHOW | EVENT_OBJECT_LOCATIONCHANGE) {
        kromashell_shell::taskbar::repair_if_shown(hwnd);
    }
    if event == EVENT_OBJECT_LOCATIONCHANGE {
        return;
    }
    // An administrator prompt left in the taskbar KromaShell hides.
    if matches!(event, EVENT_OBJECT_SHOW | EVENT_SYSTEM_MINIMIZESTART) {
        kromashell_shell::elevation::raise_if_prompt(hwnd);
    }
    match event {
        // Windows' volume or brightness indicator: hidden at once, and
        // KromaShell's sliders show the level instead.
        EVENT_OBJECT_SHOW if crate::flyouts::hide_if_indicator(hwnd) => {
            events::push(Event::Service(WM_SYSTEM_OSD));
        }
        EVENT_OBJECT_SHOW if crate::flyouts::hide_if_language_switcher(hwnd) => {
            events::push(Event::Service(WM_LANGUAGE));
        }
        EVENT_SYSTEM_FOREGROUND => events::push(Event::Foreground),
        EVENT_OBJECT_NAMECHANGE => {
            // SAFETY: Read-only query.
            if unsafe { GetForegroundWindow() } == hwnd {
                events::push(Event::Foreground);
            }
        }
        _ => events::push(Event::WindowsChanged),
    }
}

/// The monitors with their numbers, 1 on, in the order Windows names them
/// (`\\.\DISPLAY1`…).
pub(in crate::app) fn numbered(monitors: impl Iterator<Item = isize>) -> Vec<(isize, u32)> {
    let mut list: Vec<(isize, u32)> = monitors
        .map(|monitor| {
            let mut info = windows::Win32::Graphics::Gdi::MONITORINFOEXW::default();
            info.monitorInfo.cbSize =
                size_of::<windows::Win32::Graphics::Gdi::MONITORINFOEXW>() as u32;
            // SAFETY: The structure says its full size and outlives the call.
            let found = unsafe {
                GetMonitorInfoW(
                    HMONITOR(monitor as *mut _),
                    (&raw mut info).cast::<MONITORINFO>(),
                )
            };
            let name = String::from_utf16_lossy(&info.szDevice);
            let digits: String = name.chars().filter(char::is_ascii_digit).collect();
            let number = digits.parse().unwrap_or(u32::MAX);
            (monitor, if found.as_bool() { number } else { u32::MAX })
        })
        .collect();
    list.sort_by_key(|(_, number)| *number);
    for (place, (_, number)) in list.iter_mut().enumerate() {
        *number = place as u32 + 1;
    }
    list
}

/// Notes a screen's size and scale, to tell from the log what someone has.
pub(in crate::app) fn log_screen(rect: RECT, scale: f32) {
    kromashell_shell::log::line(&format!(
        "screen: {}x{} at {},{}, scale {:.0} %",
        rect.right - rect.left,
        rect.bottom - rect.top,
        rect.left,
        rect.top,
        scale * 100.0
    ));
}

pub(in crate::app) fn monitors() -> Vec<displays::Monitor> {
    displays::list()
}

/// The wallpaper file and when it was written, to notice a new wallpaper
/// even when Windows reuses the same path.
pub(in crate::app) fn wallpaper_stamp() -> Option<(PathBuf, Option<std::time::SystemTime>)> {
    let path = kromashell_shell::wallpaper::current()?;
    let written = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    Some((path, written))
}

pub(in crate::app) fn wallpaper_result_is_current(current: u64, received: u64) -> bool {
    current == received
}

/// The bar's logo: the image at `path` (any format Windows decodes, PNG
/// with transparency included) as a square, filled with `cover` or else whole;
/// KromaShell's own when empty or unreadable. Requires COM on the calling thread.
pub(in crate::app) fn load_logo(path: &str, cover: bool) -> Option<Logo> {
    static BUNDLED: &[u8] = include_bytes!("../../../../../assets/brand/kromashell-1024.png");
    let path = Path::new(path.trim());
    let (frames, delays): (Vec<IconImage>, Vec<u32>) = if path.as_os_str().is_empty() {
        (Vec::new(), Vec::new())
    } else if let Some(frames) = crate::live_wallpaper::logo_frames(path, 128) {
        frames
            .into_iter()
            .map(|(image, delay)| (image, delay.as_millis() as u32))
            .unzip()
    } else {
        if kromashell_shell::wallpaper::media(path) == Some(kromashell_shell::wallpaper::Media::Gif)
        {
            kromashell_shell::log::line(&format!(
                "logo: {} will not animate (unreadable, a single frame, or too large or long)",
                path.file_name().unwrap_or_default().display()
            ));
        }
        let still = kromashell_shell::wallpaper::thumbnail(path, 512);
        (still.into_iter().collect(), Vec::new())
    };
    let own = frames.is_empty();
    let frames = if own {
        vec![kromashell_shell::imagery::decode(BUNDLED, 128, 4_000_000)?]
    } else {
        kromashell_shell::imagery::squared(frames, cover)
    };
    Some(Logo {
        own,
        frames,
        delays,
        start: Instant::now(),
    })
}

pub(in crate::app) fn shows_logo(screen: &Screen, border: f32) -> bool {
    !screen.is_fullscreen
        && screen.bar_state.logo.is_some()
        && screen.placements.bar_width > border + 1.0
}

impl Drop for App {
    fn drop(&mut self) {
        for hook in self
            .win
            .win_hooks
            .drain(..)
            .chain(self.win.taskbar_hook.take())
        {
            // SAFETY: Removes hooks installed in `install_win_events`.
            unsafe {
                let _ = UnhookWinEvent(hook);
            }
        }
        self.screens.clear();
        // Windows' volume and brightness indicator, visible again.
        crate::flyouts::restore();
        // Windows' desktop icons, if KromaShell's desktop hid them.
        crate::desktop::hide_windows_icons(false);
        start_menu::give_back();
        // Work area first: giving the taskbar back then lets Explorer
        // reserve the taskbar's strip itself.
        workarea::restore_all();
        if self.return_to_windows {
            // Windows' own taskbar back whatever the settings, then File
            // Explorer restarted so it is the desktop again, fresh.
            taskbar::give_back();
            restart_explorer();
        } else if self.config.general.replace_taskbar {
            taskbar::give_back_on_exit();
        }
        // SAFETY: Ends the message loop if it is still running.
        unsafe { PostQuitMessage(0) };
    }
}

/// Asks a yes/no question in Windows' own dialog. "No" is the answer of a
/// stray Enter.
pub(in crate::app) fn confirm(title: &str, body: &str) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        IDYES, MB_DEFBUTTON2, MB_ICONQUESTION, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MessageBoxW,
    };
    let (title, body) = (HSTRING::from(title), HSTRING::from(body));
    // SAFETY: The strings outlive the modal dialog.
    unsafe {
        MessageBoxW(
            None,
            &body,
            &title,
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION | MB_TOPMOST | MB_SETFOREGROUND,
        ) == IDYES
    }
}

/// Ends File Explorer and starts it again: with no other shell running,
/// the new one becomes the desktop and taskbar.
pub(in crate::app) fn restart_explorer() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = std::process::Command::new(kromashell_shell::system::system_executable("taskkill.exe"))
        .args(["/f", "/im", "explorer.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    if let Err(error) =
        std::process::Command::new(kromashell_shell::system::windows_executable("explorer.exe"))
            .spawn()
    {
        kromashell_shell::log::line(&format!("could not start File Explorer again: {error}"));
    }
}

/// Wakes the main loop from a worker that sent its work.
/// Asks Windows to tell the control window of every mouse movement, even
/// while another app has the focus (raw input, no hook: nothing slows the
/// mouse down). The pointer is looked at only when it moves.
pub(in crate::app) fn listen_to_mouse(control: HWND) {
    use windows::Win32::UI::Input::{RAWINPUTDEVICE, RIDEV_INPUTSINK, RegisterRawInputDevices};
    let device = RAWINPUTDEVICE {
        usUsagePage: 0x01, // Generic desktop
        usUsage: 0x02,     // Mouse
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: control,
    };
    // SAFETY: One valid device description for the call.
    let registered =
        unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) };
    if let Err(error) = registered {
        // Without it the pointer poll would never run: keep it always on.
        kromashell_shell::log::line(&format!("raw mouse input: {error}"));
        NO_RAW_MOUSE.store(true, Ordering::Relaxed);
    }
}

impl App {
    /// `recovered`: the guard brings it back after a failure, so it returns
    /// quietly, without the intro over what the user was doing.
    pub fn new(recovered: bool) -> Result<Self> {
        let config_path = kromashell_config::default_path();
        let (config, error) = kromashell_config::load_or_default(&config_path);
        if let Some(error) = error {
            kromashell_shell::log::line(&format!("{error}; using defaults"));
        }
        strings::set_language(config.general.language);
        paint::with_cache(|cache| {
            cache.sans = config.appearance.font.family.sans.clone();
            cache.mono = config.appearance.font.family.mono.clone();
        });
        let gpu = Gpu::new()?;
        screen::register_class()?;
        // SAFETY: Registers the control class and creates its hidden
        // window; registered message ids are process-wide constants.
        let control = unsafe {
            let instance = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(control_proc),
                hInstance: instance.into(),
                lpszClassName: shell_link::WINDOW_CLASS,
                ..Default::default()
            });
            TASKBAR_CREATED.store(
                RegisterWindowMessageW(w!("TaskbarCreated")),
                Ordering::Relaxed,
            );
            CONFIG_CHANGED.store(
                RegisterWindowMessageW(shell_link::CONFIG_CHANGED),
                Ordering::Relaxed,
            );
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                shell_link::WINDOW_CLASS,
                w!("KromaShell"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .context("could not create the control window")?
        };
        let (work_tx, work_rx) = mpsc::channel();
        let tokens = Tokens::new(&config);
        let update_check = UpdateCheck::load(&update_check_path(&config_path));
        let mut app = Self {
            gpu,
            control,
            screens: Vec::new(),
            config,
            config_stamp: std::fs::metadata(&config_path)
                .and_then(|m| m.modified())
                .ok(),
            config_path,
            tokens,
            theme: Theme::default(),
            theme_other: Theme::default(),
            state: SystemState {
                shelf: crate::shelf::Shelf::load(),
                inbox: crate::data::inbox::Inbox::load(crate::data::inbox::path()),
                ..Default::default()
            },
            launcher: LauncherState::default(),
            session: SessionState::default(),
            drag_out: None,
            quit: false,
            gpu_lost: false,
            return_to_windows: false,
            liquid: false,
            desk: DeskState {
                desks: Vec::new(),
                editing: false,
                fence_scroll: std::collections::BTreeMap::new(),
                note: None,
                focus: None,
                panel_scroll: 0.0,
                list: None,
                list_scroll: 0.0,
                items: Vec::new(),
                items_stamp: Vec::new(),
                selected: Vec::new(),
                band: None,
                click: None,
                icon_drag: None,
                fence_drag: None,
                hover: None,
                hover_left: None,
                anim: false,
                anim_ms: 0,
                drip_last: None,
                claude: Arc::default(),
                claude_busy: Arc::default(),
                carried_out: None,
                desk_keys: None,
                desk_landing: None,
                desk_visitor: None,
                eye_target: (0.0, 0.0),
                eye_look: (0.0, 0.0),
                wall_moved: false,
            },
            wall: WallpaperState {
                source: None,
                generation: 0,
                logo_generation: 0,
                target: None,
                forced: false,
                stamp: wallpaper_stamp(),
                watch: RegistryWatch::new(
                    w!(r"Control Panel\Desktop"),
                    false,
                    control.0 as isize,
                    WM_WALLPAPER,
                ),
                engine_watch: None,
                engine_wallpaper: None,
                engine_checked: Instant::now(),
                live: None,
                screen_walls: crate::app::screen_walls::ScreenWalls::new(),
                screen_wall_count: 0,
                setting: None,
                reading: None,
            },
            playback: PlaybackState {
                audio: AudioWatch::new(control.0 as isize, WM_AUDIO),
                _network: NetworkWatch::new(control.0 as isize, WM_NETWORK),
                _brightness: kromashell_shell::power::BrightnessWatch::new(
                    control.0 as isize,
                    WM_BRIGHTNESS,
                ),
                brightness_key: None,
                bluetooth: bluetooth::Monitor::new(control.0 as isize, WM_BLUETOOTH).ok(),
                media: media::Watch::start(control, WM_MEDIA),
                lyrics: crate::lyrics::Fetcher::start(
                    control,
                    WM_LYRICS,
                    kromashell_config::data_dir().join("lyrics.json"),
                ),
                lyrics_offsets: std::collections::HashMap::new(),
                wave_running: false,
                spectrum: None,
                progress: false,
                mixer_asked: None,
                mixer_pending: false,
                mixer_tx: None,
                mic_test: None,
                wifi_scanned: None,
                weather_error_logged: None,
                claude_quota_error_logged: None,
                bluetooth_looked: None,
                music_tick: Instant::now(),
            },
            input: InputState {
                keyboard: None,
                previous_front: 0,
                start_checks: 0,
                last_app: 0,
                start_replaced: None,
                language_asked: None,
                pointer_seen: Instant::now(),
                pointer_polled: None,
                pointer_timer: false,
                poll_running: false,
                logo_running: false,
                dashboard_tick: Instant::now(),
                rest_at: Some(Instant::now() + REST_AFTER),
                shortcuts: Vec::new(),
                shortcuts_taken: Vec::new(),
                app_key_launch: None,
                pending_activation: None,
                renaming_folder: None,
                after_overlay: None,
            },
            win: WindowingState {
                desktops_watch: RegistryWatch::new(
                    desktops::WATCH_KEY,
                    true,
                    control.0 as isize,
                    WM_DESKTOPS,
                ),
                apps_watch: kromashell_shell::apps::AppsWatch::new(
                    control.0 as isize,
                    WM_APPS,
                    WM_APPS_SHELL,
                ),
                window_desktops: WindowDesktops::new(),
                tracker: WindowTracker::default(),
                sampler: Sampler::default(),
                hooks: Hooks::new(control),
                win_hooks: Vec::new(),
                taskbar_hook: None,
                tray_host: None,
                pins: Vec::new(),
                first_seen: std::collections::HashMap::new(),
                window_seen: std::collections::HashMap::new(),
                seen_counter: 0,
                preview_counter: 0,
                captured_at: Instant::now(),
                reservation_repaired: None,
                screens_repaired: None,
                reservation_repairs: Vec::new(),
                reservation_paused: None,
            },
            workers: WorkerState {
                work_tx,
                work_rx,
                brightness_tx: None,
                update_check,
                update_done: None,
            },
        };
        app.state.started = Some(Instant::now());
        app.state.user_name = kromashell_shell::user::display_name();
        app.state.icons.start(control);
        app.install_win_events();
        app.configure_hotkeys();
        crate::flyouts::set_enabled(app.config.osd.enabled);
        hotkeys::set_volume_keys(app.config.osd.enabled && app.playback.audio.is_some());
        hotkeys::set_number_desktops(app.config.launcher.win_numbers == "desktops");
        app.update_language_key();
        taskbar::set_off(app.config.general.taskbar_off);
        if app.config.general.replace_taskbar {
            taskbar::take_over();
            app.win.tray_host = crate::tray_host::TrayHost::start();
        }
        app.sync_screens()?;
        app.sync_desks();
        app.refresh_all();
        app.start_workers();
        app.recompute_theme();
        // SAFETY: Timers on our own window. The quick ones (the poll, the
        // avatar's beat) run only while needed: see `keep_polling`.
        unsafe {
            SetTimer(Some(control), TIMER_SECOND, 1000, None);
        }
        listen_to_mouse(control);
        app.reserve_space();
        // Notes live apart from their widgets; widgets' text joins them.
        app.state.notes = crate::notes::Notes::load();
        app.adopt_notes();
        app.request_shelf_thumbs();
        app.resume_update();
        // Wallpaper Engine, if it already runs, has the desktop's wallpaper.
        let engine = kromashell_shell::wallpaper::engine_showing();
        if engine.is_some() {
            app.engine_changed(engine);
        }
        // The intro covers the screens while everything else settles.
        if app.config.appearance.startup_animation && !recovered {
            app.state.overlay = Some(crate::modules::overlay::Overlay::star_play());
            crate::hotkeys::set_star_play(true);
        }
        Ok(app)
    }
}
