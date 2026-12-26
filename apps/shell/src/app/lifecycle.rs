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
use kromashell_shell::shell_link;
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
use windows::Win32::Graphics::Gdi::EnumDisplayMonitors;
use windows::Win32::Graphics::Gdi::GetMonitorInfoW;
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::Graphics::Gdi::MONITORINFO;
use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;
use windows::Win32::System::Com::CoInitializeEx;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::HWINEVENTHOOK;
use windows::Win32::UI::Accessibility::SetWinEventHook;
use windows::Win32::UI::Accessibility::UnhookWinEvent;
use windows::Win32::UI::HiDpi::GetDpiForMonitor;
use windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI;
use windows::Win32::UI::WindowsAndMessaging::CreateWindowExW;
use windows::Win32::UI::WindowsAndMessaging::DefWindowProcW;
use windows::Win32::UI::WindowsAndMessaging::EVENT_OBJECT_CREATE;
use windows::Win32::UI::WindowsAndMessaging::EVENT_OBJECT_DESTROY;
use windows::Win32::UI::WindowsAndMessaging::EVENT_OBJECT_HIDE;
use windows::Win32::UI::WindowsAndMessaging::EVENT_OBJECT_NAMECHANGE;
use windows::Win32::UI::WindowsAndMessaging::EVENT_OBJECT_SHOW;
use windows::Win32::UI::WindowsAndMessaging::EVENT_SYSTEM_FOREGROUND;
use windows::Win32::UI::WindowsAndMessaging::EVENT_SYSTEM_MINIMIZEEND;
use windows::Win32::UI::WindowsAndMessaging::EVENT_SYSTEM_MINIMIZESTART;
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
    if object != OBJID_WINDOW.0 || child != 0 || hwnd.is_invalid() {
        return;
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

pub(in crate::app) fn monitors() -> Vec<(isize, RECT, f32)> {
    unsafe extern "system" fn each(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        data: LPARAM,
    ) -> windows::core::BOOL {
        // SAFETY: `data` is the Vec passed below, alive for the enumeration.
        let list = unsafe { &mut *(data.0 as *mut Vec<(isize, RECT, f32)>) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: Read-only queries with valid out-pointers.
        unsafe {
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let (mut x, mut y) = (96u32, 96u32);
                let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
                list.push((
                    screen::monitor_key(monitor),
                    info.rcMonitor,
                    x as f32 / 96.0,
                ));
            }
        }
        true.into()
    }
    let mut list: Vec<(isize, RECT, f32)> = Vec::new();
    // SAFETY: The callback only writes into `list`.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(each),
            LPARAM(std::ptr::from_mut(&mut list) as isize),
        );
    }
    list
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
/// with transparency included), or KromaShell's own when empty or unreadable.
/// Requires COM on the calling thread.
pub(in crate::app) fn load_logo(path: &str) -> Option<IconImage> {
    static BUNDLED: &[u8] = include_bytes!("../../../../assets/brand/kromashell-1024.png");
    let path = path.trim();
    if !path.is_empty()
        && let Some(image) = kromashell_shell::wallpaper::thumbnail(std::path::Path::new(path), 256)
    {
        return Some(trim_transparent(image));
    }
    kromashell_shell::imagery::decode(BUNDLED, 128, 4_000_000)
}

/// Crops transparent margins (logos often come with a wide empty border),
/// keeping the result square so it centres in its slot.
pub(in crate::app) fn trim_transparent(image: IconImage) -> IconImage {
    let (w, h) = (image.width as usize, image.height as usize);
    let alpha = |x: usize, y: usize| image.bgra[(y * w + x) * 4 + 3];
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if alpha(x, y) > 24 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    if x0 > x1 || y0 > y1 {
        return image;
    }
    // Square around the content's centre.
    let side = (x1 - x0 + 1).max(y1 - y0 + 1);
    let cx = (x0 + x1) / 2;
    let cy = (y0 + y1) / 2;
    let left = cx.saturating_sub(side / 2);
    let top = cy.saturating_sub(side / 2);
    let mut bgra = vec![0u8; side * side * 4];
    for y in 0..side {
        for x in 0..side {
            let (sx, sy) = (left + x, top + y);
            if sx < w && sy < h {
                let from = (sy * w + sx) * 4;
                let to = (y * side + x) * 4;
                bgra[to..to + 4].copy_from_slice(&image.bgra[from..from + 4]);
            }
        }
    }
    IconImage {
        width: side as u32,
        height: side as u32,
        bgra,
    }
}

impl Drop for App {
    fn drop(&mut self) {
        for hook in self.win.win_hooks.drain(..) {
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
                drip_saved: Instant::now(),
                claude: Arc::default(),
                claude_busy: Arc::default(),
            },
            wall: WallpaperState {
                source: None,
                generation: 0,
                subject_wanted: None,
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
                setting: None,
                reading: None,
            },
            playback: PlaybackState {
                audio: AudioWatch::new(control.0 as isize, WM_AUDIO),
                _network: NetworkWatch::new(control.0 as isize, WM_NETWORK),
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
                avatar_running: false,
                avatar_rests: false,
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
                tray_host: None,
                pins: Vec::new(),
                first_seen: std::collections::HashMap::new(),
                window_seen: std::collections::HashMap::new(),
                seen_counter: 0,
                preview_counter: 0,
                captured_at: Instant::now(),
                reservation_repaired: None,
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
        app.update_language_key();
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
        // The liquid the drip widget left last time is still there.
        app.state.drip.levels = crate::modules::drip::load();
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

    pub(in crate::app) fn install_win_events(&mut self) {
        let ranges = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
        ];
        let _ = (EVENT_OBJECT_DESTROY, EVENT_OBJECT_SHOW);
        for (min, max) in ranges {
            // SAFETY: Out-of-context hooks call back on this thread's
            // message loop; removed in Drop.
            let hook = unsafe {
                SetWinEventHook(
                    min,
                    max,
                    None,
                    Some(win_event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
            if !hook.is_invalid() {
                self.win.win_hooks.push(hook);
            }
        }
    }

    /// Follows a new wallpaper: the colours (when they come from it) and the
    /// launcher's glass are made again from it. Unless `force`, does nothing
    /// when the wallpaper file is the same as last time.
    pub(in crate::app) fn wallpaper_changed(&mut self, force: bool) {
        // The picture being set is already on its way.
        if self.wall.setting.is_some() {
            return;
        }
        let stamp = wallpaper_stamp();
        // Wallpaper Engine's choice too: it rewrites its settings file for
        // many reasons, and only a new wallpaper there counts.
        let engine = if self.state.engine {
            kromashell_shell::wallpaper::engine()
        } else {
            None
        };
        let engine_same = engine == self.wall.engine_wallpaper;
        if stamp == self.wall.stamp && engine_same && !force {
            return;
        }
        self.wall.engine_wallpaper = engine;
        self.wall.stamp = stamp;
        self.read_wallpaper();
    }

    /// Reads the wallpaper again. The picture and the colours shown stay
    /// until the new ones are ready.
    pub(in crate::app) fn read_wallpaper(&mut self) {
        self.wall.generation = self.wall.generation.wrapping_add(1);
        self.wall.reading = Some(Instant::now());
        self.load_backdrop(self.wall.generation);
    }

    /// Reads the wallpaper once, off the UI thread, for all that needs it:
    /// the desktop and the lens (sharp), the frosted glass (blurred) and the
    /// theme (its colours).
    pub(in crate::app) fn load_backdrop(&self, generation: u64) {
        let tx = self.workers.work_tx.clone();
        let control = self.control.0 as isize;
        // The desktop shows the wallpaper itself, at the largest screen's
        // size - and the liquid glass lens needs it sharp even when a
        // wallpaper program draws its own.
        let needed = self.config.desktop.enabled || self.config.theme.liquid_glass;
        let full_side = needed.then(|| {
            self.screens
                .iter()
                .map(|s| (s.rect.right - s.rect.left).max(s.rect.bottom - s.rect.top))
                .max()
                .unwrap_or(1920)
                .max(640) as u32
        });
        // The screen itself is the source when the desktop does not paint
        // the wallpaper: a wallpaper program draws its own picture, and a
        // preview can look nothing like it.
        let from_screen = self.samples_screen();
        let rect = self
            .screens
            .iter()
            .find(|s| s.rect.left == 0 && s.rect.top == 0)
            .or(self.screens.first())
            .map_or(windows::Win32::Foundation::RECT::default(), |s| s.rect);
        // Our own layers, out of the way while the screen is captured.
        let files = self.wallpaper_files();
        let layers: Vec<isize> = if from_screen {
            self.desk
                .desks
                .iter()
                .map(|desk| desk.hwnd.0 as isize)
                .collect()
        } else {
            Vec::new()
        };
        let _ = thread::Builder::new()
            .name("backdrop".into())
            .spawn(move || {
                // SAFETY: COM for this worker thread only.
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                use kromashell_shell::wallpaper;
                let sharp = if from_screen {
                    // A game in front is not what is behind the card: keep
                    // the last picture instead of photographing it.
                    if full_screen_app() {
                        return;
                    }
                    let layers = HiddenLayers::hide(layers);
                    std::thread::sleep(Duration::from_millis(120));
                    // The capture is of this rect: scale it to its own
                    // size, not the largest monitor's.
                    let side = (rect.right - rect.left)
                        .max(rect.bottom - rect.top)
                        .max(640) as u32;
                    let captured = wallpaper::capture(rect, side);
                    drop(layers);
                    captured
                } else {
                    // A file that cannot be read (a scene of Wallpaper
                    // Engine's, a damaged one) leaves its place to the next.
                    files().iter().find_map(|path| match full_side {
                        Some(side) => wallpaper::full(path, side),
                        None => wallpaper::thumbnail(path, 360),
                    })
                };
                let glass = sharp.map(|sharp| {
                    let small = crate::backdrop::shrink(&sharp, 360);
                    let colours = crate::backdrop::shrink(&small, 128);
                    let pixels = wallpaper::pixels_of(&colours);
                    if let Some(source) = kromashell_theme::source_from_pixels(&pixels) {
                        let _ = tx.send(Work::Theme(generation, source));
                    }
                    if from_screen || full_side.is_some() {
                        let _ = tx.send(Work::Wallpaper(generation, sharp));
                    }
                    wake(control);
                    small
                });
                let Some(mut image) = glass else {
                    return;
                };
                let radius = (image.width.max(image.height) / 30).max(2) as usize;
                crate::backdrop::blur(&mut image, radius);
                let _ = tx.send(Work::Backdrop(generation, image));
                wake(control);
            });
    }

    /// Rebuilds the colour scheme from the configured source.
    pub(in crate::app) fn recompute_theme(&mut self) {
        let dark = self.is_dark();
        let variant = Variant::ALL
            .into_iter()
            .find(|v| v.id() == self.config.theme.variant)
            .unwrap_or_default();
        let source = match self.config.theme.source {
            // Read with the wallpaper's picture, whatever the source is.
            SchemeSource::Wallpaper => self.wall.source,
            SchemeSource::Accent => system::accent_color()
                .map(|[r, g, b]| (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)),
            SchemeSource::Custom => kromashell_config::parse_hex(&self.config.theme.source_color),
        }
        .unwrap_or(kromashell_theme::DEFAULT_SOURCE);
        self.theme = Theme::from_source(source, dark, variant);
        self.theme_other = Theme::from_source(source, !dark, variant);
        if self.config.theme.liquid_glass {
            self.theme.palette = self.theme.palette.liquid(dark);
            self.theme_other.palette = self.theme_other.palette.liquid(!dark);
        }
        // The glass bends the sharp wallpaper, which is otherwise loaded
        // only for KromaShell's own desktop.
        if self.config.theme.liquid_glass != self.liquid {
            self.liquid = self.config.theme.liquid_glass;
            if self.liquid && self.state.wallpaper.is_none() {
                self.load_backdrop(self.wall.generation);
            }
        }
        self.mark_all_dirty();
    }

    pub(in crate::app) fn mark_all_dirty(&mut self) {
        for screen in &mut self.screens {
            screen.dirty = true;
        }
        self.mark_desks_dirty();
    }

    /// Creates, moves or removes screens to match the monitors.
    pub(in crate::app) fn sync_screens(&mut self) -> Result<()> {
        let monitors = monitors();
        let rects: Vec<RECT> = monitors.iter().map(|(_, rect, _)| *rect).collect();
        self.screens
            .retain(|s| monitors.iter().any(|(m, _, _)| *m == s.monitor));
        for (monitor, rect, scale) in monitors {
            if let Some(screen) = self.screens.iter_mut().find(|s| s.monitor == monitor) {
                if screen.rect != rect || (screen.scale - scale).abs() > f32::EPSILON {
                    screen.relocate(&self.gpu, rect, scale)?;
                }
            } else {
                self.screens
                    .push(Screen::new(&self.gpu, monitor, rect, scale)?);
            }
        }
        // Which edges another monitor continues past.
        for screen in &mut self.screens {
            let r = screen.rect;
            let overlaps_v = |o: &RECT| o.top < r.bottom && o.bottom > r.top;
            let overlaps_h = |o: &RECT| o.left < r.right && o.right > r.left;
            screen.right_shared = rects.iter().any(|o| o.left == r.right && overlaps_v(o));
            screen.left_shared = rects.iter().any(|o| o.right == r.left && overlaps_v(o));
            screen.top_shared = rects.iter().any(|o| o.bottom == r.top && overlaps_h(o));
        }
        Ok(())
    }

    /// Keeps maximized windows inside the frame.
    pub(in crate::app) fn reserve_space(&mut self) {
        self.reserve_space_with(false);
    }

    /// Reserves the bar and frame along every monitor's edges (its work area), or
    /// releases them when `general.reserveSpace` is off.
    pub(in crate::app) fn reserve_space_with(&mut self, force: bool) {
        let enabled = self.config.general.reserve_space;
        let border = self.config.border.thickness;
        for screen in &mut self.screens {
            let t = Tokens::for_scale(&self.config, screen.scale);
            let bar = if self.config.bar.persistent {
                bar::width(t.bar_inner, border, t.padding.small)
            } else {
                border
            };
            let s = screen.scale;
            let px = |v: f32| (v * s).round() as i32;
            let reserve = enabled.then(|| Reserve {
                left: px(match self.config.bar.side {
                    Side::Left => bar,
                    _ => border,
                }),
                top: px(match self.config.bar.side {
                    Side::Top => bar,
                    _ => border,
                }),
                right: px(match self.config.bar.side {
                    Side::Right => bar,
                    _ => border,
                }),
                bottom: px(match self.config.bar.side {
                    Side::Bottom => bar,
                    _ => border,
                }),
            });
            screen.exclusive.set(screen.rect, reserve, force);
        }
    }

    /// Puts the bar's and frame's reservation back on screens where Windows
    /// dropped it, and lays the desktop out again inside it.
    pub(in crate::app) fn repair_reservation(&mut self) {
        // Setting the work area is cheap, so it goes back almost at once;
        // but a program that keeps resetting it gets its way for a minute
        // rather than a fight.
        let now = Instant::now();
        if !self.config.general.reserve_space
            || self
                .win
                .reservation_repaired
                .is_some_and(|at| at.elapsed() < Duration::from_secs(1))
            || self.win.reservation_paused.is_some_and(|until| now < until)
        {
            return;
        }
        let lost: Vec<usize> = (0..self.screens.len())
            .filter(|&i| !self.screens[i].exclusive.holds())
            .collect();
        if lost.is_empty() {
            return;
        }
        kromashell_shell::log::line(&format!(
            "Windows dropped the space reserved for the bar on {} screen(s); reserving it again",
            lost.len()
        ));
        self.win.reservation_repaired = Some(now);
        self.win
            .reservation_repairs
            .retain(|at| now.duration_since(*at) < Duration::from_secs(30));
        self.win.reservation_repairs.push(now);
        if self.win.reservation_repairs.len() > 6 {
            kromashell_shell::log::line(
                "another program keeps resetting the work area; leaving it for a minute",
            );
            self.win.reservation_repairs.clear();
            self.win.reservation_paused = Some(now + Duration::from_secs(60));
            return;
        }
        self.reserve_space_with(true);
        for desk in &mut self.desk.desks {
            desk.dirty = true;
        }
    }

    pub(in crate::app) fn reload_config(&mut self) {
        let (config, error) = kromashell_config::load_or_default(&self.config_path);
        if let Some(error) = error {
            kromashell_shell::log::line(&format!("{error}; keeping the previous configuration"));
            return;
        }
        let theme_changed = config.theme != self.config.theme;
        if config.bar.logo != self.config.bar.logo {
            let tx = self.workers.work_tx.clone();
            let control = self.control.0 as isize;
            let path = config.bar.logo.clone();
            let _ = thread::Builder::new().name("logo".into()).spawn(move || {
                // SAFETY: COM for this worker thread only.
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                if let Some(logo) = load_logo(&path) {
                    let _ = tx.send(Work::Logo(logo));
                    // SAFETY: Posting to a possibly destroyed window is harmless.
                    unsafe {
                        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                            Some(HWND(control as *mut _)),
                            WM_WORKER,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
            });
        }
        if config.bar.pins != self.config.bar.pins {
            self.rebuild_pins(config.bar.pins.clone());
        }
        let desktop_changed = config.desktop != self.config.desktop;
        // What is on the desktop, and how the shell reads it.
        let wallpaper = |c: &Config| {
            let d = &c.desktop;
            (
                d.enabled,
                d.wallpaper,
                d.sample_screen,
                d.live_wallpaper.clone(),
            )
        };
        let wallpaper_changed = wallpaper(&config) != wallpaper(&self.config);
        self.config = config;
        if desktop_changed {
            self.desk.note = None;
            self.sync_desks();
        }
        if wallpaper_changed {
            self.read_wallpaper();
            self.sync_live();
        }
        self.config_stamp = std::fs::metadata(&self.config_path)
            .and_then(|m| m.modified())
            .ok();
        self.tokens = Tokens::new(&self.config);
        strings::set_language(self.config.general.language);
        paint::with_cache(|cache| {
            cache.sans = self.config.appearance.font.family.sans.clone();
            cache.mono = self.config.appearance.font.family.mono.clone();
            cache.clear_fonts();
        });
        self.configure_hotkeys();
        crate::flyouts::set_enabled(self.config.osd.enabled);
        hotkeys::set_volume_keys(self.config.osd.enabled && self.playback.audio.is_some());
        self.update_language_key();
        if self.config.general.replace_taskbar {
            taskbar::take_over();
            if self.win.tray_host.is_none() {
                self.win.tray_host = crate::tray_host::TrayHost::start();
            }
        } else {
            self.win.tray_host = None;
            taskbar::give_back();
        }
        if theme_changed {
            self.recompute_theme();
        }
        self.launcher.refresh(&self.state.apps, &self.config);
        self.reserve_space();
        self.mark_all_dirty();
    }

    /// Registers the shortcuts of the settings, and says which could not be.
    pub(in crate::app) fn configure_hotkeys(&mut self) {
        let launcher = &self.config.launcher;
        // Only those of commands there are: the place among them is the id.
        self.input.shortcuts = launcher
            .shortcuts
            .iter()
            .filter(|(id, _)| crate::modules::launcher::by_id(id, &self.config).is_some())
            .map(|(id, keys)| (id.clone(), keys.clone()))
            .collect();
        let keys: Vec<&str> = self
            .input
            .shortcuts
            .iter()
            .map(|(_, k)| k.as_str())
            .collect();
        let taken = self
            .win
            .hooks
            .configure(&launcher.hotkey, &self.config.session.hotkey, &keys);
        // Once for each: saving other settings must not repeat it.
        if !taken.is_empty() && taken != self.input.shortcuts_taken {
            self.tell(
                crate::modules::notice::Kind::Failed,
                strings::word("shortcut_taken"),
                &strings::word("shortcut_taken_body").replace("{}", &taken.join(", ")),
            );
        }
        self.input.shortcuts_taken = taken;
    }

    pub(in crate::app) fn save_config(&mut self, edit: impl FnOnce(&mut Config)) {
        let mut config = self.config.clone();
        edit(&mut config);
        match kromashell_config::update(&self.config_path, |mut saved| {
            saved.theme = config.theme.clone();
            saved.dashboard.lyrics = config.dashboard.lyrics;
            saved.bar.pins.clone_from(&config.bar.pins);
            saved.bar.folders.clone_from(&config.bar.folders);
            // The bar's menu swaps the app icons and the app's name.
            saved.bar.entries.clone_from(&config.bar.entries);
            saved.launcher.settings_seen = config.launcher.settings_seen;
            // The wallpapers folder, chosen from the gallery.
            saved
                .paths
                .wallpaper_dir
                .clone_from(&config.paths.wallpaper_dir);
            // The neon frame's switch (the desktop's menu, `>neon`).
            saved.appearance.neon_frame = config.appearance.neon_frame;
            // The desktop is the shell's to keep (widgets, icon places).
            saved.desktop.widgets.clone_from(&config.desktop.widgets);
            saved.desktop.icons = config.desktop.icons;
            saved.desktop.arrange.clone_from(&config.desktop.arrange);
            saved.desktop.fences.clone_from(&config.desktop.fences);
            saved
                .desktop
                .live_wallpaper
                .clone_from(&config.desktop.live_wallpaper);
            // Each arrangement of screens keeps its widgets; this one's are
            // always the current ones.
            saved.desktop.layouts.clone_from(&config.desktop.layouts);
            saved
                .desktop
                .layout_key
                .clone_from(&config.desktop.layout_key);
            if !config.desktop.layout_key.is_empty() {
                saved.desktop.layouts.insert(
                    config.desktop.layout_key.clone(),
                    config.desktop.widgets.clone(),
                );
            }
            saved
                .desktop
                .icon_categories
                .clone_from(&config.desktop.icon_categories);
            saved
                .desktop
                .icon_cells
                .clone_from(&config.desktop.icon_cells);
            saved
        }) {
            Ok(saved) => {
                self.config.desktop.widgets = saved.desktop.widgets;
                self.config.desktop.icons = saved.desktop.icons;
                self.config.desktop.arrange = saved.desktop.arrange;
                self.config.desktop.fences = saved.desktop.fences;
                self.config.desktop.live_wallpaper = saved.desktop.live_wallpaper;
                self.config.desktop.layouts = saved.desktop.layouts;
                self.config.desktop.layout_key = saved.desktop.layout_key;
                self.config.desktop.icon_categories = saved.desktop.icon_categories;
                self.config.desktop.icon_cells = saved.desktop.icon_cells;
                self.config.theme = saved.theme;
                self.config.dashboard.lyrics = saved.dashboard.lyrics;
                self.config.bar.pins = saved.bar.pins;
                self.config.bar.folders = saved.bar.folders;
                self.config.bar.entries = saved.bar.entries;
                self.config.launcher.settings_seen = saved.launcher.settings_seen;
                self.config.paths.wallpaper_dir = saved.paths.wallpaper_dir;
                self.config.appearance.neon_frame = saved.appearance.neon_frame;
            }
            Err(error) => {
                kromashell_shell::log::line(&format!("could not save the configuration: {error}"));
                self.config.theme = config.theme;
                self.config.dashboard.lyrics = config.dashboard.lyrics;
                self.config.bar.pins = config.bar.pins;
                self.config.bar.folders = config.bar.folders;
                self.config.bar.entries = config.bar.entries;
                self.config.launcher.settings_seen = config.launcher.settings_seen;
                self.config.paths.wallpaper_dir = config.paths.wallpaper_dir;
                self.config.appearance.neon_frame = config.appearance.neon_frame;
                self.config.desktop.widgets = config.desktop.widgets;
                self.config.desktop.icons = config.desktop.icons;
                self.config.desktop.live_wallpaper = config.desktop.live_wallpaper;
                self.config.desktop.icon_cells = config.desktop.icon_cells;
                self.config.desktop.layouts = config.desktop.layouts;
                self.config.desktop.layout_key = config.desktop.layout_key;
            }
        }
        self.config_stamp = std::fs::metadata(&self.config_path)
            .and_then(|m| m.modified())
            .ok();
    }

    /// Lets go of the wallpaper that was shown before the one there is now.
    pub(in crate::app) fn drop_old_wallpaper(&mut self) {
        if let Some((old, ..)) = self.state.wallpaper_before.take() {
            paint::forget_image(crate::state::image_key(&format!("desk-wallpaper:{old}")));
            self.mark_desks_dirty();
        }
    }

    /// A while after the last panel closed, the memory they took goes back
    /// to Windows: the pictures Direct2D and the graphics driver keep in
    /// case they are drawn again, and the holes in the heap.
    pub(in crate::app) fn rest(&mut self) {
        let now = Instant::now();
        let open = self.state.overlay.is_some()
            || self.screens.iter().any(|s| {
                s.launcher.wanted || s.dashboard.wanted || s.session.wanted || s.animating(now)
            });
        if open {
            self.input.rest_at = Some(now + REST_AFTER);
        } else if self.input.rest_at.is_some_and(|at| now >= at) {
            self.input.rest_at = None;
            // A video needs what it has.
            if self.wall.live.is_none() {
                self.gpu.rest();
            }
            kromashell_shell::power::release_heap();
        }
    }

    /// Draws every screen that changed. Returns whether another frame is
    /// needed right away (something is animating).
    /// The graphics driver restarted (an update, a heavy app, a card that
    /// stopped answering): nothing can be drawn with the old device, so the
    /// guard is asked for a fresh shell.
    pub(in crate::app) fn check_gpu(&mut self) {
        if self.gpu_lost || self.quit || !self.gpu.is_lost() {
            return;
        }
        kromashell_shell::log::line("the graphics card was lost; starting again");
        match crate::guard::request_restart(std::process::id()) {
            Ok(()) => self.gpu_lost = true,
            Err(error) => kromashell_shell::log::line(&format!("no restart: {error:#}")),
        }
        self.quit = true;
    }
}
