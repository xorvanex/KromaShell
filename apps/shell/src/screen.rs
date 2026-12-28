//! One monitor's shell: a click-through, always-on-top window covering the
//! monitor, the frame and bar drawn around its edge and the drawers that
//! grow out of it.
//!
//! Input reaches the window only where the surface is: everywhere else the
//! window is made transparent to the mouse (`WS_EX_TRANSPARENT`), so
//! clicks go straight to the applications underneath.

use std::time::Instant;

use anyhow::Result;
use kromashell_config::{Config, Side};
use kromashell_core::{
    anim::{Anim, Curve},
    geom::Rect,
    sdf::{Blob, Scene},
};
use kromashell_theme::{Color, Palette};
use windows::{
    Win32::{
        Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{
                GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT,
                TrackMouseEvent, VK_CONTROL, VK_LWIN, VK_RWIN, VK_SHIFT,
            },
            WindowsAndMessaging::{
                CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
                GWL_EXSTYLE, GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST, IDC_ARROW, LWA_ALPHA,
                LoadCursorW, MA_NOACTIVATE, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetLayeredWindowAttributes,
                SetPropW, SetWindowLongPtrW, SetWindowPos, ShowWindow, WA_INACTIVE, WM_ACTIVATE,
                WM_CHAR, WM_CLOSE, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
                WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP,
                WM_SYSKEYDOWN, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
                WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
                WS_POPUP,
            },
        },
    },
    core::w,
};

use crate::{
    events::{self, Event},
    modules::{
        Drawer, Edge, Placement,
        bar::{self, BarState},
        battery, bluetooth,
        dashboard::{self, DashState},
        launcher::{self, LauncherState},
        lyrics, mixer,
        osd::{self, OsdState},
        place,
        session::{self, SessionState},
        tray, update, wifi, window_list,
    },
    render::{BlobScene, Gpu, Liquid, Picture, Surface},
    state::SystemState,
    tokens::Tokens,
    ui::{Ctx, Hit, HitKind, Ui},
};

pub(crate) const CLASS: windows::core::PCWSTR = w!("KromaShellSurface");
/// Not in `WindowsAndMessaging` (it lives with the common controls).
const WM_MOUSELEAVE: u32 = 0x02A3;

/// Tells Windows that a window covering its whole monitor is not a
/// full-screen app. Otherwise it reports one (SHQueryUserNotificationState)
/// for as long as the shell runs, and wallpaper programs such as Wallpaper
/// Engine pause themselves for that. Set it before the window is shown.
fn not_a_full_screen_app(hwnd: HWND) {
    // SAFETY: Sets a property on our own window; Windows drops it with the
    // window.
    if let Err(e) = unsafe { SetPropW(hwnd, w!("NonRudeHWND"), Some(HANDLE(1 as _))) } {
        eprintln!("kromashell: the shell may count as a full-screen app: {e}");
    }
}

/// `depth` (logical) of the frame or the bar in whole pixels of a screen at
/// `scale`. What is drawn and what is reserved for the windows both use it.
pub(crate) fn edge_px(depth: f32, scale: f32) -> i32 {
    (depth * scale).round() as i32
}

/// The hole for the windows in a `w`×`h` screen, with a bar `bar` deep on
/// `side` and a frame of `border` on the other edges.
fn hole(w: f32, h: f32, side: Side, bar: f32, border: f32) -> Rect {
    let on = |edge: Side| if side == edge { bar } else { border };
    let (left, top) = (on(Side::Left), on(Side::Top));
    Rect::new(
        left,
        top,
        (w - left - on(Side::Right)).max(0.0),
        (h - top - on(Side::Bottom)).max(0.0),
    )
}

/// How far past the screen the hole of a frame that does not show ends.
const FAR: f32 = 4000.0;

/// Between a panel and the screen's edge where there is no frame.
const PANEL_GAP: f32 = 8.0;

/// The middle of something `size` long as near to `along` as it can be
/// without leaving [`start`, `end`].
fn keep_within(start: f32, end: f32, along: f32, size: f32) -> f32 {
    let (low, high) = (start + size / 2.0, end - size / 2.0);
    if low > high {
        (start + end) / 2.0
    } else {
        along.clamp(low, high)
    }
}

/// A panel's shape without what is under the bar, which would show between
/// the pieces of a bar with no frame. `None` while none of it is out.
fn clear_of_bar(mut blob: Blob, bar: Side, inner: Rect) -> Option<Blob> {
    let r = &mut blob.rect;
    let (right, bottom) = (r.right(), r.bottom());
    match bar {
        Side::Left => {
            r.x = r.x.max(inner.x);
            r.w = right - r.x;
        }
        Side::Top => {
            r.y = r.y.max(inner.y);
            r.h = bottom - r.y;
        }
        Side::Right => r.w = right.min(inner.right()) - r.x,
        Side::Bottom => r.h = bottom.min(inner.bottom()) - r.y,
    }
    (r.w >= 1.0 && r.h >= 1.0).then_some(blob)
}

/// Whether Windows has `hwnd` somewhere other than `rect`: it moves and
/// resizes windows by itself as displays come, go, sleep or change scale.
pub(crate) fn out_of_place(hwnd: HWND, rect: RECT) -> bool {
    let mut now = RECT::default();
    // SAFETY: Reads our own window's rectangle into a local.
    unsafe { GetWindowRect(hwnd, &raw mut now) }.is_ok() && now != rect
}

fn lo(lparam: LPARAM) -> i32 {
    i32::from((lparam.0 & 0xffff) as u16 as i16)
}

fn hi(lparam: LPARAM) -> i32 {
    i32::from(((lparam.0 >> 16) & 0xffff) as u16 as i16)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let id = hwnd.0 as isize;
    // Windows' own context menus (Open with, Send to) fill their submenus
    // from messages to their owner.
    if let Some(result) = crate::menu::forward(msg, wparam, lparam) {
        return result;
    }
    match msg {
        // The size comes from the monitor, not from what Windows suggests.
        WM_DPICHANGED => {
            events::push(Event::DisplayChange);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: Asks for WM_MOUSELEAVE on this window.
            unsafe {
                let _ = TrackMouseEvent(&mut track);
            }
            events::push(Event::MouseMove {
                hwnd: id,
                x: lo(lparam),
                y: hi(lparam),
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            // SAFETY: Keeps receiving the drag outside the window.
            unsafe { SetCapture(hwnd) };
            events::push(Event::MouseDown {
                hwnd: id,
                x: lo(lparam),
                y: hi(lparam),
                right: msg == WM_RBUTTONDOWN,
            });
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            // SAFETY: Ends the capture begun on button down.
            unsafe {
                let _ = ReleaseCapture();
            }
            events::push(Event::MouseUp {
                hwnd: id,
                x: lo(lparam),
                y: hi(lparam),
                right: msg == WM_RBUTTONUP,
            });
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            events::push(Event::Wheel {
                hwnd: id,
                x: lo(lparam),
                y: hi(lparam),
                delta: i32::from(((wparam.0 >> 16) & 0xffff) as u16 as i16),
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            events::push(Event::MouseLeave { hwnd: id });
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            // SAFETY: Reads modifier state for this key message.
            let (ctrl, shift, win) = unsafe {
                (
                    GetKeyState(i32::from(VK_CONTROL.0)) < 0,
                    GetKeyState(i32::from(VK_SHIFT.0)) < 0,
                    GetKeyState(i32::from(VK_LWIN.0)) < 0 || GetKeyState(i32::from(VK_RWIN.0)) < 0,
                )
            };
            events::push(Event::Key {
                vk: wparam.0 as u16,
                ctrl,
                shift,
                win,
            });
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(wparam.0 as u32)
                && !c.is_control()
            {
                events::push(Event::Char(c));
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xffff) as u32 == WA_INACTIVE {
                events::push(Event::Deactivated { hwnd: id });
            }
            LRESULT(0)
        }
        // Alt+F4 on a focused drawer must not close the shell.
        WM_CLOSE => LRESULT(0),
        // SAFETY: Default handling for everything else.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub fn register_class() -> Result<()> {
    // SAFETY: Registers a window class with a static name and procedure.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&class);
    }
    Ok(())
}

/// A drag in progress on a slider.
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    pub rect: Rect,
    pub slider: crate::ui::Slider,
    /// The value follows the pointer's x instead of its y.
    pub horizontal: bool,
}

/// Where something dragged over the bar lands when let go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarDrop {
    /// Beside the pinned apps.
    Pins,
    /// In the app folder at this place.
    Folder(usize),
}

/// The screen edge the volume and brightness sliders use: the right one, or
/// the left one when the bar is on the right, so they never share a side.
#[must_use]
pub fn indicator_edge(bar: Side) -> Edge {
    if bar == Side::Right {
        Edge::Left
    } else {
        Edge::Right
    }
}

/// An app being dragged from the launcher, to be dropped on the bar.
#[derive(Clone, Debug)]
pub struct LaunchDrag {
    pub app_id: String,
    /// Where the press started, and where the pointer is now.
    pub from: (f32, f32),
    pub at: (f32, f32),
    /// Past the threshold: a drag, not a click.
    pub moving: bool,
}

/// A file pressed on the dashboard's shelf: moved a little, it is dragged
/// out of KromaShell.
#[derive(Clone, Debug)]
pub struct ShelfDrag {
    pub path: std::path::PathBuf,
    pub from: (f32, f32),
}

/// A pinned app being dragged along the bar to a new place.
#[derive(Clone, Copy, Debug)]
pub struct PinDrag {
    /// Its place among the bar's pins, as it moves.
    pub index: usize,
    /// Where the press started.
    pub from: (f32, f32),
    /// Past the threshold: a drag, not a click.
    pub moving: bool,
}

pub struct Screen {
    pub hwnd: HWND,
    pub monitor: isize,
    /// The monitor in physical virtual-screen pixels.
    pub rect: RECT,
    /// Physical pixels per logical pixel.
    pub scale: f32,
    surface: Surface,
    /// What was behind the window when a panel opened, for liquid glass.
    behind: Option<Picture>,
    /// A panel is open and what is behind it was looked at; and whether it
    /// shows live through the panel (under this veil) instead of as a
    /// picture.
    looked: bool,
    see_live: Option<f32>,
    pub dashboard: Drawer,
    pub launcher: Drawer,
    pub session: Drawer,
    pub osd: Drawer,
    /// The volume mixer, out of the OSD's side.
    pub mixer: Drawer,
    /// The small lyrics island at the top.
    pub lyrics: Drawer,
    /// The background apps bubble beside the tray button.
    pub tray: Drawer,
    /// The bubble about a newer version, at the bar's lower end.
    pub update: Drawer,
    /// The Wi-Fi panel beside the bar's network icon.
    pub wifi: Drawer,
    /// The Bluetooth panel beside the bar's Bluetooth icon.
    pub bluetooth: Drawer,
    /// The battery panel beside the bar's battery icon.
    pub battery: Drawer,
    /// The notification centre beside the bar's bell.
    pub inbox: Drawer,
    /// The keyboard languages beside the bar's indicator.
    pub keyboard: Drawer,
    /// Until when that bubble stays with the pointer elsewhere.
    pub keyboard_until: Option<Instant>,
    /// The panel listing an app's windows, beside its tile.
    pub windows: Drawer,
    /// Which app that panel lists, and the height it opens at.
    pub window_app: Option<(Rect, crate::state::DesktopApp)>,
    /// The bubble of an app folder, beside its tile.
    pub folder: Drawer,
    /// The dashboard was opened by a shortcut or click, not hover: it stays
    /// until the pointer has been over it and left.
    pub dashboard_pinned: bool,
    /// The session bubble was opened by a click or a shortcut: it stays
    /// when the pointer leaves it.
    pub session_pinned: bool,
    /// The control centre was just closed by a click on its button: the
    /// pointer still over it does not open it again until it has left.
    pub session_dismissed: bool,
    /// A maximized window is on this screen.
    pub filled: bool,
    /// The screen's colour beside each corner of the windows' hole.
    pub corners: [[f32; 4]; 4],
    /// The intro or the Game Over covers the screen last frame.
    pub covered: bool,
    pub bar_state: BarState,
    pub dash_state: DashState,
    pub osd_state: OsdState,
    /// Another monitor continues past this edge: the pointer crosses it on
    /// its way there, so only resting on it opens something.
    pub right_shared: bool,
    pub left_shared: bool,
    /// Since when the pointer rests on the shared edge the sliders use.
    pub osd_dwell: Option<Instant>,
    /// The app the pointer rests on, and since when, before its windows' card.
    pub preview_dwell: Option<(String, Instant)>,
    pub top_shared: bool,
    /// Whether another monitor continues below.
    pub bottom_shared: bool,
    /// The bar's width while it slides in and out (non-persistent bar).
    bar_width: Anim,
    pub bar_hovered: bool,
    /// When the pointer left a bar that hides, until it goes.
    pub bar_left: Option<Instant>,
    /// Stable id of the monitor (device interface path), for `bar.monitors`.
    pub monitor_id: String,
    /// Whether Windows reports this as its main monitor.
    pub primary: bool,
    /// Whether this screen shows the bar (`bar.monitors`): without it, the
    /// frame fills the bar's edge and nothing of the bar is drawn or takes
    /// drops.
    pub show_bar: bool,
    /// 1 while a full-screen app is in front: the frame folds away.
    fullscreen: Anim,
    pub is_fullscreen: bool,
    pub hits: Vec<Hit>,
    /// The strips reserved along this monitor's edges.
    pub exclusive: crate::exclusive::Exclusive,
    /// Last frame's surface, in logical pixels, for hit testing.
    pub scene: Scene,
    pub placements: Placements,
    pub pointer: Option<(f32, f32)>,
    pub pressed: Option<crate::actions::Action>,
    pub drag: Option<Drag>,
    pub pin_drag: Option<PinDrag>,
    pub launch_drag: Option<LaunchDrag>,
    /// A file pressed on the shelf.
    pub shelf_drag: Option<ShelfDrag>,
    /// Something is held over the bar or a folder, which lights up.
    pub bar_drop: Option<BarDrop>,
    /// The desktop item held over the bar, and the pointer: it is drawn
    /// here, as the desktop itself is behind the bar.
    pub desk_ghost: Option<(String, (f32, f32))>,
    pub dirty: bool,
    /// Only what follows the music (the neon frame, the bar) has to be
    /// drawn again.
    pub tick: bool,
    transparent: bool,
    activatable: bool,
    hidden: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Placements {
    pub dashboard: Placement,
    pub launcher: Placement,
    pub session: Placement,
    pub osd: Placement,
    pub mixer: Placement,
    pub lyrics: Placement,
    pub tray: Placement,
    pub update: Placement,
    pub wifi: Placement,
    pub bluetooth: Placement,
    pub battery: Placement,
    pub inbox: Placement,
    pub keyboard: Placement,
    pub windows: Placement,
    pub folder: Placement,
    /// Where each drawer would be fully open (for hover triggers).
    pub dashboard_open: Rect,
    pub osd_open: Rect,
    pub mixer_open: Rect,
    /// The same for the lyrics island, and for the second bar (the apps that
    /// do not fit) while it is the one to open.
    pub lyrics_open: Rect,
    pub strip_open: Option<Rect>,
    pub bar_width: f32,
    /// The screen without the bar and the frame: where the windows are.
    pub inner: Rect,
    pub border: f32,
    pub size: (f32, f32),
}

impl Screen {
    /// Whether a point (logical) is over the bar's edge strip, where a
    /// dragged app is pinned. A bar that slides away still takes drops on
    /// its edge.
    pub fn over_bar(&self, x: f32, y: f32, side: kromashell_config::Side) -> bool {
        if !self.show_bar {
            return false;
        }
        let (w, h) = self.placements.size;
        let depth = self.placements.bar_width.max(32.0);
        match side {
            kromashell_config::Side::Left => x < depth,
            kromashell_config::Side::Right => x > w - depth,
            kromashell_config::Side::Top => y < depth,
            kromashell_config::Side::Bottom => y > h - depth,
        }
    }

    /// Whether the second bar, fully out, would be over `other`.
    pub fn strip_over(&self, other: Rect) -> bool {
        let gap = self.scene.smoothing;
        self.placements
            .strip_open
            .is_some_and(|strip| strip.intersects(other.inset(-gap)))
    }

    /// Whether a panel that is out leaves no place for the second bar.
    pub fn strip_blocked(&self) -> bool {
        let p = &self.placements;
        [
            (&self.dashboard, p.dashboard_open),
            (&self.osd, p.osd_open),
            (&self.mixer, p.mixer_open),
        ]
        .iter()
        .any(|(drawer, at)| drawer.wanted && self.strip_over(*at))
    }

    /// Where something let go at a logical point lands: a folder when over
    /// its tile or its open gallery, else the bar's pins. Nothing lands on
    /// a screen whose bar is hidden.
    pub fn drop_at(&self, x: f32, y: f32, side: Side) -> Option<BarDrop> {
        if !self.show_bar {
            return None;
        }
        let tile = self
            .bar_state
            .folder_tiles
            .iter()
            .find(|(r, k)| *k != bar::MORE && r.inset(-4.0).contains(x, y))
            .map(|(_, k)| *k);
        let gallery = self.bar_state.folder_open.filter(|&k| {
            k != bar::MORE && self.folder.wanted && self.placements.folder.clip.contains(x, y)
        });
        tile.or(gallery)
            .map(BarDrop::Folder)
            .or_else(|| self.over_bar(x, y, side).then_some(BarDrop::Pins))
    }

    pub fn new(gpu: &Gpu, monitor: isize, rect: RECT, scale: f32) -> Result<Self> {
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        // SAFETY: Creates a top-level popup of our registered class; the
        // handle is destroyed in Drop.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT,
                CLASS,
                w!("KromaShell"),
                WS_POPUP,
                rect.left,
                rect.top,
                width,
                height,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            // Layered (needed for click-through) at full opacity: what
            // shows is the composition swap chain's own alpha.
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
            not_a_full_screen_app(hwnd);
            hwnd
        };
        let surface = gpu.surface(hwnd, width as u32, height as u32)?;
        crate::dragdrop::register(hwnd);
        // SAFETY: Shows the window without taking the focus.
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(Self {
            hwnd,
            monitor,
            rect,
            scale,
            surface,
            behind: None,
            looked: false,
            see_live: None,
            dashboard: Drawer::default(),
            launcher: Drawer::default(),
            session: Drawer::default(),
            osd: Drawer::default(),
            mixer: Drawer::default(),
            wifi: Drawer::default(),
            bluetooth: Drawer::default(),
            battery: Drawer::default(),
            inbox: Drawer::default(),
            keyboard: Drawer::default(),
            keyboard_until: None,
            lyrics: Drawer::default(),
            tray: Drawer::default(),
            update: Drawer::default(),
            windows: Drawer::default(),
            folder: Drawer::default(),
            window_app: None,
            dashboard_pinned: false,
            session_pinned: false,
            session_dismissed: false,
            filled: false,
            corners: [[0.0; 4]; 4],
            covered: false,
            bar_state: BarState::default(),
            dash_state: DashState::default(),
            osd_state: OsdState::default(),
            right_shared: false,
            left_shared: false,
            osd_dwell: None,
            preview_dwell: None,
            top_shared: false,
            bottom_shared: false,
            bar_width: Anim::new(-1.0),
            bar_hovered: false,
            bar_left: None,
            monitor_id: String::new(),
            primary: false,
            show_bar: true,
            fullscreen: Anim::new(0.0),
            is_fullscreen: false,
            hits: Vec::new(),
            exclusive: crate::exclusive::Exclusive::default(),
            scene: Scene::default(),
            placements: Placements::default(),
            pointer: None,
            pressed: None,
            drag: None,
            pin_drag: None,
            launch_drag: None,
            shelf_drag: None,
            bar_drop: None,
            desk_ghost: None,
            dirty: true,
            tick: false,
            transparent: true,
            activatable: false,
            hidden: false,
        })
    }

    pub fn id(&self) -> isize {
        self.hwnd.0 as isize
    }

    /// Moves to a new monitor rectangle and scale.
    pub fn relocate(&mut self, gpu: &Gpu, rect: RECT, scale: f32) -> Result<()> {
        self.rect = rect;
        self.scale = scale;
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        // SAFETY: Moves our own window.
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                rect.left,
                rect.top,
                w,
                h,
                SWP_NOACTIVATE,
            )?;
        }
        self.surface.resize(gpu, w as u32, h as u32)?;
        self.dirty = true;
        Ok(())
    }

    pub fn logical_size(&self) -> (f32, f32) {
        (
            (self.rect.right - self.rect.left) as f32 / self.scale,
            (self.rect.bottom - self.rect.top) as f32 / self.scale,
        )
    }

    /// Converts a point in this window's client pixels to logical pixels.
    pub fn to_logical(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }

    pub fn set_fullscreen(&mut self, fullscreen: bool, anim_scale: f32, now: Instant) {
        if self.is_fullscreen == fullscreen {
            return;
        }
        self.is_fullscreen = fullscreen;
        self.fullscreen.set(
            if fullscreen { 1.0 } else { 0.0 },
            Curve::Emphasized,
            anim_scale,
            now,
        );
        if fullscreen {
            // The pointer is the game's from now on, not once the frame has
            // folded away: over a window of ours it would keep our arrow,
            // which a game that hides the pointer never takes off again.
            self.pressed = None;
            self.drag = None;
            self.update_transparency(None);
            self.set_activatable(false);
            self.dashboard.set(false, anim_scale, now);
            self.launcher.set(false, anim_scale, now);
            self.session.set(false, anim_scale, now);
            self.osd.set(false, anim_scale, now);
            self.mixer.set(false, anim_scale, now);
            self.lyrics.set(false, anim_scale, now);
            self.tray.set(false, anim_scale, now);
            self.update.set(false, anim_scale, now);
            self.wifi.set(false, anim_scale, now);
            self.bluetooth.set(false, anim_scale, now);
            self.battery.set(false, anim_scale, now);
            self.inbox.set(false, anim_scale, now);
            self.keyboard.set(false, anim_scale, now);
            self.keyboard_until = None;
            self.windows.set(false, anim_scale, now);
            self.folder.set(false, anim_scale, now);
        } else if self.hidden {
            // SAFETY: Shows our own window again without focusing it.
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.hidden = false;
        }
        self.dirty = true;
    }

    /// Whether a panel is open. The lyrics and the update's bubble do not
    /// count: they may stay for hours.
    pub fn panel_wanted(&self) -> bool {
        [
            &self.dashboard,
            &self.launcher,
            &self.session,
            &self.osd,
            &self.mixer,
            &self.tray,
            &self.wifi,
            &self.bluetooth,
            &self.battery,
            &self.inbox,
            &self.keyboard,
            &self.windows,
            &self.folder,
        ]
        .iter()
        .any(|drawer| drawer.wanted)
    }

    /// Whether the window is still up over a full-screen app with nothing left
    /// to show: one more draw hides it, and the app is presented directly.
    pub fn lingers(&self, state: &SystemState, now: Instant) -> bool {
        self.is_fullscreen
            && !self.hidden
            && !self.osd.wanted
            && state.confirm_power.is_none()
            && !self.animating(now)
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.dashboard.animating(now)
            || self.launcher.animating(now)
            || self.session.animating(now)
            || self.osd.animating(now)
            || self.mixer.animating(now)
            || self.lyrics.animating(now)
            || self.tray.animating(now)
            || self.update.animating(now)
            || self.wifi.animating(now)
            || self.bluetooth.animating(now)
            || self.battery.animating(now)
            || self.inbox.animating(now)
            || self.keyboard.animating(now)
            || self.windows.animating(now)
            || self.folder.animating(now)
            || self.dash_state.animating(now)
            || self.bar_width.animating(now)
            || self.fullscreen.animating(now)
            || self.bar_state.animating(now)
    }

    /// Whether logical `(x, y)` is on the bare frame (see
    /// [`kromashell_core::sdf::Scene::on_bare_frame`]).
    pub fn scene_bare_frame(&self, x: f32, y: f32) -> bool {
        !self.covered
            && self.scene.on_bare_frame(x, y)
            && !self.hits.iter().any(|h| h.rect.contains(x, y))
    }

    /// The point just inside the frame's hole nearest to logical `(x, y)`.
    pub fn scene_into_hole(&self, x: f32, y: f32) -> (f32, f32) {
        self.scene.into_hole(x, y, 3.0)
    }

    /// Whether the pointer at logical `(x, y)` belongs to the shell.
    pub fn owns(&self, x: f32, y: f32) -> bool {
        // The intro or the Game Over covers the whole screen. Under a
        // full-screen app nothing is the shell's.
        self.covered
            || !self.is_fullscreen
                && (self.scene.contains(x, y) || self.hits.iter().any(|h| h.rect.contains(x, y)))
    }

    /// Lets the mouse through everywhere except where the shell is.
    pub fn update_transparency(&mut self, cursor: Option<(f32, f32)>) {
        let owned = self.drag.is_some()
            || self.pressed.is_some()
            || cursor.is_some_and(|(x, y)| self.owns(x, y));
        let transparent = !owned;
        if transparent == self.transparent {
            return;
        }
        self.transparent = transparent;
        self.apply_styles();
    }

    /// Lets the window take the keyboard while the launcher or session
    /// menu is open.
    pub fn set_activatable(&mut self, activatable: bool) {
        if self.activatable == activatable {
            return;
        }
        self.activatable = activatable;
        self.apply_styles();
    }

    fn apply_styles(&self) {
        let mut style =
            WS_EX_NOREDIRECTIONBITMAP.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0 | WS_EX_LAYERED.0;
        if self.transparent {
            style |= WS_EX_TRANSPARENT.0;
        }
        if !self.activatable {
            style |= WS_EX_NOACTIVATE.0;
        }
        // SAFETY: Changes our own window's extended style.
        unsafe {
            if GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32 != style {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, style as isize);
            }
        }
    }

    /// Computes where everything goes this frame (logical pixels).
    fn open_panels(&self) -> impl Iterator<Item = &Placement> {
        let p = &self.placements;
        [
            &p.dashboard,
            &p.launcher,
            &p.session,
            &p.osd,
            &p.mixer,
            &p.tray,
            &p.wifi,
            &p.bluetooth,
            &p.battery,
            &p.inbox,
            &p.windows,
            &p.folder,
            &p.keyboard,
        ]
        .into_iter()
        .filter(|p| p.blob.is_some())
    }

    /// How far out the panel that is most open is, 0 to 1.
    fn openness(&self) -> f32 {
        self.open_panels()
            .filter(|p| p.content.w > 1.0 && p.content.h > 1.0)
            .map(|p| (p.clip.w * p.clip.h) / (p.content.w * p.content.h))
            .fold(0.0, f32::max)
            .clamp(0.0, 1.0)
    }

    /// Where the open panels show live what is behind them, in logical
    /// pixels: the desktop keeps its icons and widgets out of there, so
    /// their words do not mix with the panel's.
    pub fn see_through(&self) -> Vec<Rect> {
        if self.see_live.is_none() {
            return Vec::new();
        }
        let inner = self.placements.inner;
        self.open_panels()
            .filter_map(|p| p.blob)
            .filter_map(|blob| {
                let r = blob.rect;
                let (x, y) = (r.x.max(inner.x), r.y.max(inner.y));
                let (w, h) = (
                    r.right().min(inner.right()) - x,
                    r.bottom().min(inner.bottom()) - y,
                );
                (w > 1.0 && h > 1.0).then(|| Rect::new(x, y, w, h))
            })
            .collect()
    }

    /// Where a panel that is still coming out of the frame ends up, in screen
    /// pixels.
    fn settled(&self, panel: Rect) -> RECT {
        let inner = self.placements.inner;
        let (w, h) = (panel.w.min(inner.w), panel.h.min(inner.h));
        let x = panel.x.clamp(inner.x, (inner.right() - w).max(inner.x));
        let y = panel.y.clamp(inner.y, (inner.bottom() - h).max(inner.y));
        let at = Rect::new(x, y, w, h).scale(self.scale);
        RECT {
            left: self.rect.left + at.x as i32,
            top: self.rect.top + at.y as i32,
            right: self.rect.left + at.right() as i32,
            bottom: self.rect.top + at.bottom() as i32,
        }
    }

    /// The topmost hit region under the pointer.
    pub fn hit_at(&self, x: f32, y: f32, want: impl Fn(&HitKind) -> bool) -> Option<&Hit> {
        self.hits
            .iter()
            .rev()
            .find(|h| h.rect.contains(x, y) && want(&h.kind))
    }
}

/// Whether the theme is dark (its surface is), however the mode was chosen.
fn is_dark(palette: &Palette) -> bool {
    let s = palette.surface;
    0.2126 * s.r + 0.7152 * s.g + 0.0722 * s.b < 0.5
}

/// The colour of the cards inside drawers: opaque under liquid glass, faded
/// by the card opacity setting while transparency is on, and a little
/// see-through over the blurred wallpaper otherwise.
fn card_layer(config: &Config, palette: &Palette, backdrop: bool, glass: bool) -> Color {
    let transparency = &config.appearance.transparency;
    if glass {
        palette.surface_container_high
    } else if transparency.enabled {
        let card = if backdrop {
            palette.surface_container_highest
        } else {
            palette.surface_container
        };
        card.fade(transparency.layers)
    } else if backdrop {
        palette.surface_container_highest.fade(0.45)
    } else {
        palette.surface_container
    }
}

/// `along` kept inside [`start`, `end`] with room for `size`, melting into an
/// edge near its ends.
fn hug_range(start: f32, end: f32, along: f32, size: f32, radius: f32) -> f32 {
    let low = start + size / 2.0;
    let high = end - size / 2.0;
    if low > high {
        return start + (end - start) / 2.0;
    }
    let along = along.clamp(low, high);
    if along > high - radius * 1.5 {
        high
    } else if along < low + radius * 1.5 {
        low
    } else {
        along
    }
}

/// A side bubble that reaches the frame's top or bottom continues into it,
/// so the surface joins them with a smooth curve instead of a cut.
fn melt_into_frame(mut placement: Placement, inner: Rect) -> Placement {
    const REACH: f32 = 200.0;
    if let Some(blob) = &mut placement.blob {
        if blob.rect.bottom() >= inner.bottom() - 0.5 {
            blob.rect.h += REACH;
        }
        if blob.rect.y <= inner.y + 0.5 {
            blob.rect.y -= REACH;
            blob.rect.h += REACH;
        }
    }
    placement
}

fn drawer(ui: &mut Ui, placement: &Placement, f: impl FnOnce(&mut Ui, Rect)) {
    if placement.blob.is_none() || placement.clip.w < 1.0 || placement.clip.h < 1.0 {
        return;
    }
    ui.p.clip(placement.clip);
    let hits_before = ui.hits.len();
    f(ui, placement.content);
    // Only what shows can be clicked.
    let clip = placement.clip;
    for hit in &mut ui.hits[hits_before..] {
        let r = hit.rect;
        let x = r.x.max(clip.x);
        let y = r.y.max(clip.y);
        let right = r.right().min(clip.right());
        let bottom = r.bottom().min(clip.bottom());
        hit.rect = Rect::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0));
    }
    ui.p.unclip();
}

impl Drop for Screen {
    fn drop(&mut self) {
        crate::dragdrop::unregister(self.hwnd);
        // SAFETY: Destroys our own window.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

mod draw;
mod layout;

#[cfg(test)]
mod perf;

#[cfg(test)]
mod preview;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bubble_hugs_the_edges_of_its_axis() {
        // In the middle it stays; near an end it melts into the edge.
        assert_eq!(hug_range(0.0, 100.0, 50.0, 20.0, 10.0), 50.0);
        assert_eq!(hug_range(0.0, 100.0, 2.0, 20.0, 10.0), 10.0);
        assert_eq!(hug_range(0.0, 100.0, 98.0, 20.0, 10.0), 90.0);
        // A bubble bigger than the axis is centred.
        assert_eq!(hug_range(0.0, 100.0, 50.0, 200.0, 10.0), 50.0);
    }
}
