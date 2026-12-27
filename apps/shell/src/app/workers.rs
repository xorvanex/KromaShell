use crate::app::App;
use crate::app::WM_WORKER;
use crate::app::depth;
use crate::app::lifecycle::load_logo;
use crate::app::lifecycle::wallpaper_result_is_current;
use crate::render::paint;
use crate::state::Logo;
use anyhow::Result;
use kromashell_shell::icons::IconImage;
use kromashell_shell::os::com::ComApartment;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;
use std::time::Instant;
use windows::Win32::Foundation::HWND;
use windows::Win32::Foundation::LPARAM;
use windows::Win32::Foundation::WPARAM;

/// Results from background workers.
pub(in crate::app) enum Work {
    Theme(u64, u32),
    /// Every app, the ids of those pinned to Windows' taskbar, and how
    /// much Windows has seen each used.
    Apps(
        Vec<kromashell_shell::apps::App>,
        Vec<kromashell_shell::pins::Pin>,
        std::collections::HashMap<String, u32>,
    ),
    Avatar(IconImage),
    Logo(u64, Logo),
    Backdrop(u64, IconImage),
    /// A screen's own wallpaper: the screen, its file, sharp and blurred.
    ScreenWall(u32, PathBuf, IconImage, IconImage),
    /// The colours beside the corners of the windows' hole, per monitor.
    Corners(Vec<(isize, [[f32; 4]; 4])>),
    /// Pictures of windows for the windows panel.
    Previews(Vec<(isize, Option<IconImage>)>),
    /// The apps running in the background, for the tray bubble.
    Tray(Vec<kromashell_shell::tray_apps::TrayApp>),
    /// The apps with sound, for the volume mixer.
    Mixer(Vec<kromashell_shell::mixer::AppVolume>),
    /// The speakers and the microphones, for the volume mixer.
    AudioDevices(
        Vec<kromashell_shell::audio_devices::Device>,
        Vec<kromashell_shell::audio_devices::Device>,
    ),
    /// A Wi-Fi scan.
    Wifi(kromashell_shell::wifi::Report),
    /// How joining a network went.
    WifiJoined(String, kromashell_shell::wifi::Outcome),
    /// A Bluetooth look; `true` when it included a search nearby.
    Bluetooth(kromashell_shell::bluetooth::Report, bool),
    /// How a change to a device went: its id, whether it worked, and the
    /// words' key for when it did not.
    BluetoothDone(String, bool, &'static str),
    Brightness(isize, f32),
    Weather(Result<crate::weather::Report, String>),
    /// The bar's pins, rebuilt after `bar.pins` changed.
    Pins(Vec<kromashell_shell::pins::Pin>),
    /// An app to add to the bar's pins (asked for from its menu).
    Pinned(kromashell_shell::pins::Pin),
    /// Shortcuts in the bar and what takes their place (see
    /// `keep_shortcuts`).
    Kept(Vec<(String, String)>),
    /// The wallpaper at the screens' size, for the desktop.
    Wallpaper(u64, kromashell_shell::icons::IconImage),
    /// What stands out in a wallpaper.
    Subject(Box<depth::Found>),
    /// Claude Code's tokens and plan quota, for the Claude widget; a quota
    /// that could not be read keeps the last one.
    Claude(
        kromashell_shell::claude_usage::Usage,
        std::io::Result<Option<kromashell_config::quota::Quota>>,
    ),
    /// A picture of a file on the dashboard's shelf.
    ShelfThumb(PathBuf, Option<IconImage>),
    /// A picture for the shelf was fetched from its link.
    ShelfKept(Vec<PathBuf>),
    /// A wallpaper's picture for the launcher's gallery.
    WallThumb(PathBuf, Option<IconImage>),
    /// A wallpaper was set (or not).
    WallpaperSet(PathBuf, bool),
    /// What the Desktop folder holds, and (the first time) where Windows'
    /// desktop showed it.
    DeskItems(
        Vec<kromashell_shell::desktop_items::DesktopItem>,
        Vec<(String, i32, i32)>,
    ),
}

/// What the volume mixer's worker does, off the UI thread.
pub(in crate::app) enum MixerJob {
    /// Look again at the apps playing and the sound devices.
    Refresh,
    /// Set an app's level (above zero also unmutes it).
    SetLevel(String, f32),
    /// Mute or unmute an app.
    SetMute(String, bool),
}

pub(in crate::app) fn wake(control: isize) {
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

impl App {
    pub(in crate::app) fn start_workers(&mut self) {
        crate::pace::watch();
        let control = self.control.0 as isize;
        let notify = move || {
            // SAFETY: Posting to a possibly destroyed window is harmless.
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                    Some(HWND(control as *mut _)),
                    WM_WORKER,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        };
        self.load_backdrop(self.wall.generation);
        // Apps, the account picture and the logo, once.
        let tx = self.workers.work_tx.clone();
        let logo_path = self.config.bar.logo.clone();
        let logo_covers = self.config.bar.logo_covers();
        let logo_generation = self.wall.logo_generation;
        let own_pins = self.config.bar.pins.clone();
        let _ = thread::Builder::new()
            .name("catalogue".into())
            .spawn(move || {
                crate::pace::in_background();
                let _com = ComApartment::sta();
                if let Some(logo) = load_logo(&logo_path, logo_covers) {
                    let _ = tx.send(Work::Logo(logo_generation, logo));
                }
                if let Some(avatar) = kromashell_shell::user::picture()
                    .and_then(|p| kromashell_shell::wallpaper::thumbnail(&p, 160))
                {
                    let _ = tx.send(Work::Avatar(avatar));
                }
                notify();
                let apps = kromashell_shell::apps::list();
                // The bar's own pins once it has them, else the taskbar's.
                let pins = match &own_pins {
                    Some(ids) => kromashell_shell::pins::configured(ids),
                    None => kromashell_shell::pins::taskbar(&apps),
                };
                let used = kromashell_shell::userassist::scores(&apps);
                let _ = tx.send(Work::Apps(apps, pins, used));
                notify();
            });
        // Brightness over DDC/CI is slow: one bounded worker owns it.
        const WORKER_QUEUE_CAP: usize = 64;
        let (btx, brx) = mpsc::sync_channel::<(isize, Option<f32>)>(WORKER_QUEUE_CAP);
        let tx = self.workers.work_tx.clone();
        let monitors: Vec<isize> = self.screens.iter().map(|s| s.monitor).collect();
        let spawned = thread::Builder::new()
            .name("brightness".into())
            .spawn(move || {
                for monitor in monitors {
                    if let Some(value) = kromashell_shell::brightness::get(monitor) {
                        let _ = tx.send(Work::Brightness(monitor, value));
                        notify();
                    }
                }
                while let Ok(first) = brx.recv() {
                    // Only the latest request of each kind per screen in a
                    // burst matters: a drag's last value, one read per
                    // screen (all of them are asked at once).
                    let mut burst = vec![first];
                    while let Ok(next) = brx.try_recv() {
                        burst.retain(|&(monitor, request): &(isize, Option<f32>)| {
                            monitor != next.0 || request.is_some() != next.1.is_some()
                        });
                        burst.push(next);
                    }
                    for (monitor, request) in burst {
                        match request {
                            Some(value) => {
                                kromashell_shell::brightness::set(monitor, value);
                            }
                            None => {
                                if let Some(value) = kromashell_shell::brightness::get(monitor) {
                                    let _ = tx.send(Work::Brightness(monitor, value));
                                    notify();
                                }
                            }
                        }
                    }
                }
            });
        if spawned.is_ok() {
            self.workers.brightness_tx = Some(btx);
        }
        // The volume mixer: one bounded worker owns its audio sessions, so a
        // drag never waits on COM in the UI thread nor starts a thread per look.
        let (mtx, mrx) = mpsc::sync_channel::<MixerJob>(WORKER_QUEUE_CAP);
        let tx = self.workers.work_tx.clone();
        let control = self.control.0 as isize;
        let spawned = thread::Builder::new().name("mixer".into()).spawn(move || {
            let _com = ComApartment::mta();
            let mut mixer = kromashell_shell::mixer::MixerControl::new();
            while let Ok(first) = mrx.recv() {
                // Everything already waiting goes in the same batch. A drag
                // can send many levels; only the last one matters.
                let mut batch = vec![first];
                while let Ok(next) = mrx.try_recv() {
                    batch.push(next);
                }
                let mut levels: HashMap<String, f32> = HashMap::new();
                let mut mutes: HashMap<String, bool> = HashMap::new();
                let mut refresh = false;
                for job in batch {
                    match job {
                        MixerJob::Refresh => refresh = true,
                        MixerJob::SetLevel(path, level) => {
                            levels.insert(path, level);
                        }
                        MixerJob::SetMute(path, muted) => {
                            mutes.insert(path, muted);
                        }
                    }
                }
                // Levels first: setting one above zero unmutes it, then the
                // newest explicit mute (if any) has the last word.
                for (path, level) in &levels {
                    mixer.set_level(path, *level);
                }
                for (path, muted) in &mutes {
                    mixer.set_mute(path, *muted);
                }
                if refresh {
                    use kromashell_shell::audio_devices::{Flow, list};
                    let _ = tx.send(Work::Mixer(mixer.apps()));
                    let _ = tx.send(Work::AudioDevices(list(Flow::Output), list(Flow::Input)));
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
            }
        });
        if spawned.is_ok() {
            self.playback.mixer_tx = Some(mtx);
        }
    }

    /// Finds the apps running in the background, off the UI thread.
    pub(in crate::app) fn request_tray(&self) {
        let tx = self.workers.work_tx.clone();
        let control = self.control.0 as isize;
        let _ = thread::Builder::new().name("tray".into()).spawn(move || {
            let _com = ComApartment::sta();
            let _ = tx.send(Work::Tray(crate::tray_host::background_apps()));
            // SAFETY: As in `start_workers`.
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                    Some(HWND(control as *mut _)),
                    WM_WORKER,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        });
    }

    /// Asks for the mixer's apps off the UI thread: every second while the
    /// mixer is open, every two and a half while its slider shows, and every
    /// six seconds otherwise (so the list is ready when it opens).
    pub(in crate::app) fn mixer_tick(&mut self) {
        if !self.config.osd.enabled || !self.config.osd.enable_mixer || self.playback.mixer_pending
        {
            return;
        }
        let now = Instant::now();
        let open = self.screens.iter().any(|s| s.mixer.wanted);
        let shown = self.screens.iter().any(|s| s.osd.wanted);
        let every = Duration::from_millis(if open {
            1000
        } else if shown {
            2500
        } else {
            6000
        });
        if self
            .playback
            .mixer_asked
            .is_some_and(|asked| now.duration_since(asked) < every)
        {
            return;
        }
        self.request_mixer_refresh(now);
    }

    /// Sends one refresh of the mixer's apps and sound devices. The worker
    /// coalesces it with whatever else is already waiting.
    pub(in crate::app) fn request_mixer_refresh(&mut self, now: Instant) {
        if !self.config.osd.enabled || !self.config.osd.enable_mixer {
            return;
        }
        let Some(tx) = &self.playback.mixer_tx else {
            return;
        };
        self.playback.mixer_asked = Some(now);
        self.playback.mixer_pending = true;
        let _ = tx.try_send(MixerJob::Refresh);
    }

    /// Sends an app's level or mute change to the mixer's worker, without
    /// waiting for COM in the UI thread.
    pub(in crate::app) fn mixer_job(&self, job: MixerJob) {
        if let Some(tx) = &self.playback.mixer_tx {
            let _ = tx.try_send(job);
        }
    }

    /// Marks the screens that show the mixer (or its volume slider) for
    /// redrawing. A change in the apps' list does not touch the other screens.
    pub(in crate::app) fn mark_mixer_dirty(&mut self) {
        for screen in &mut self.screens {
            if screen.mixer.wanted || screen.osd.wanted {
                screen.dirty = true;
            }
        }
    }

    /// Takes pictures of `windows` for the windows panel, off the UI thread.
    pub(in crate::app) fn request_previews(&self, windows: Vec<isize>) {
        let tx = self.workers.work_tx.clone();
        let control = self.control.0 as isize;
        let _ = thread::Builder::new()
            .name("previews".into())
            .spawn(move || {
                let pictures = windows
                    .into_iter()
                    .map(|hwnd| (hwnd, crate::previews::capture(hwnd)))
                    .collect();
                let _ = tx.send(Work::Previews(pictures));
                // SAFETY: As in `start_workers`.
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                        Some(HWND(control as *mut _)),
                        WM_WORKER,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            });
    }

    /// Lists the apps again (a plugin was installed or removed).
    pub(in crate::app) fn reload_apps(&self) {
        let tx = self.workers.work_tx.clone();
        let control = self.control.0 as isize;
        let own_pins = self.config.bar.pins.clone();
        let _ = thread::Builder::new().name("apps".into()).spawn(move || {
            let _com = ComApartment::sta();
            let apps = kromashell_shell::apps::list();
            let pins = match &own_pins {
                Some(ids) => kromashell_shell::pins::configured(ids),
                None => kromashell_shell::pins::taskbar(&apps),
            };
            let used = kromashell_shell::userassist::scores(&apps);
            let _ = tx.send(Work::Apps(apps, pins, used));
            wake(control);
        });
    }

    /// Reads the shelf's pictures that are not there yet, on a worker.
    pub(in crate::app) fn request_shelf_thumbs(&mut self) {
        let shelf = &self.state.shelf;
        let wanted: Vec<PathBuf> = shelf
            .items
            .iter()
            .filter(|p| crate::shelf::is_picture(p) && !shelf.thumbs.contains_key(*p))
            .cloned()
            .collect();
        if wanted.is_empty() {
            return;
        }
        let tx = self.workers.work_tx.clone();
        let control = self.control.0 as isize;
        let _ = thread::Builder::new()
            .name("shelf-thumbs".into())
            .spawn(move || {
                crate::pace::in_background();
                let _com = ComApartment::sta();
                for path in wanted {
                    let image = kromashell_shell::wallpaper::thumbnail(&path, 128);
                    let _ = tx.send(Work::ShelfThumb(path, image));
                    wake(control);
                }
            });
    }

    pub(in crate::app) fn request_visible_icons(&self) {
        // As many as the home grid or the results ever show.
        let shown = (self.launcher.fit.get() + 2)
            .max(crate::modules::launcher::GRID_COLUMNS * crate::modules::launcher::GRID_ROWS);
        for item in self
            .launcher
            .items
            .iter()
            .skip(self.launcher.first)
            .take(shown)
        {
            if let crate::modules::launcher::Kind::App(id) = &item.kind {
                let _ = self.state.icons.get(id);
            }
        }
    }

    pub(in crate::app) fn receive_work(&mut self) {
        let now = Instant::now();
        while let Ok(work) = self.workers.work_rx.try_recv() {
            match work {
                Work::Theme(generation, source) => {
                    if !wallpaper_result_is_current(self.wall.generation, generation) {
                        continue;
                    }
                    self.wall.source = Some(source);
                    self.recompute_theme();
                }
                Work::Apps(apps, pins, used) => {
                    self.state.apps = Arc::new(apps);
                    self.launcher.windows_usage = used;
                    self.set_pins(pins);
                    self.keep_shortcuts();
                    if self.screens.iter().any(|s| s.launcher.wanted) {
                        self.request_visible_icons();
                    }
                }
                Work::Pins(pins) => {
                    self.set_pins(pins);
                    self.keep_shortcuts();
                }
                Work::Kept(kept) => self.use_kept(&kept),
                Work::Wallpaper(generation, image) => {
                    if !wallpaper_result_is_current(self.wall.generation, generation) {
                        continue;
                    }
                    let next = self.state.wallpaper.as_ref().map_or(0, |(n, _)| n + 1);
                    self.drop_old_wallpaper();
                    // The new one fades in over the old one.
                    let fades = self.config.appearance.anim() > 0.0 && !self.state.live;
                    self.state.wallpaper_before =
                        self.state.wallpaper.take().map(|(n, old)| (n, old, now));
                    if !fades {
                        self.drop_old_wallpaper();
                    }
                    self.state.wallpaper = Some((next, Arc::new(image)));
                    self.rest_soon();
                    // The animated one it replaces can go now.
                    self.wall.reading = None;
                    self.sync_live();
                    self.mark_desks_dirty();
                    if self.config.theme.liquid_glass {
                        self.mark_all_dirty();
                    }
                }
                Work::Subject(found) => self.subject_found(*found),
                Work::DeskItems(items, layout) => self.desk_items_arrived(items, &layout),
                Work::ShelfKept(files) => self.keep_on_shelf(crate::draft::Taken {
                    files,
                    picture: None,
                }),
                Work::ShelfThumb(path, image) => {
                    if let Some(image) = image
                        && self.state.shelf.items.contains(&path)
                    {
                        self.state.shelf.thumbs.insert(path, Arc::new(image));
                        self.mark_all_dirty();
                    }
                }
                Work::WallThumb(path, image) => {
                    if let Some(gallery) = &mut self.launcher.gallery {
                        gallery.arrived(&path, image);
                    }
                    for screen in &mut self.screens {
                        screen.dirty |= screen.launcher.wanted;
                    }
                }
                Work::WallpaperSet(path, ok) => self.wallpaper_set(&path, ok),
                Work::Claude(usage, quota) => {
                    let quota = match quota {
                        Ok(quota) => {
                            self.playback.claude_quota_error_logged = None;
                            quota
                        }
                        Err(error) => {
                            let error = error.to_string();
                            if self.playback.claude_quota_error_logged.as_deref()
                                != Some(error.as_str())
                            {
                                kromashell_shell::log::line(&format!("claude quota: {error}"));
                                self.playback.claude_quota_error_logged = Some(error);
                            }
                            self.state.claude_quota.clone()
                        }
                    };
                    if self.state.claude.as_ref() != Some(&usage)
                        || self.state.claude_quota != quota
                    {
                        self.state.claude = Some(usage);
                        self.state.claude_quota = quota;
                        if self.bar_shows_claude() {
                            self.mark_all_dirty();
                        } else {
                            self.mark_desks_dirty();
                        }
                    }
                }
                Work::Pinned(pin) => {
                    if !self
                        .win
                        .pins
                        .iter()
                        .any(|p| p.id.eq_ignore_ascii_case(&pin.id))
                    {
                        let mut pins = self.win.pins.clone();
                        pins.push(pin);
                        self.store_pins(&pins);
                        self.set_pins(pins);
                        self.keep_shortcuts();
                    }
                }
                Work::Avatar(image) => self.state.avatar = Some(Arc::new(image)),
                Work::Logo(generation, logo) => {
                    if !wallpaper_result_is_current(self.wall.logo_generation, generation) {
                        continue;
                    }
                    let next = self.state.logo.as_ref().map_or(0, |(n, _)| n + 1);
                    if let Some((old, before)) = &self.state.logo {
                        for i in 0..before.frames.len() {
                            paint::forget_image(crate::state::image_key(
                                &kromashell_core::anim::logo_key(*old, i),
                            ));
                        }
                    }
                    self.state.logo = Some((next, Arc::new(logo)));
                }
                Work::Corners(read) => {
                    for (monitor, colours) in read {
                        for screen in &mut self.screens {
                            let far = screen
                                .corners
                                .iter()
                                .flatten()
                                .zip(colours.iter().flatten())
                                .any(|(old, new)| (old - new).abs() > 0.025);
                            if screen.monitor == monitor && far {
                                screen.corners = colours;
                                screen.dirty = true;
                            }
                        }
                    }
                }
                Work::Backdrop(generation, image) => {
                    if !wallpaper_result_is_current(self.wall.generation, generation) {
                        continue;
                    }
                    let next = self.state.backdrop.as_ref().map_or(0, |(n, _)| n + 1);
                    if let Some((old, _)) = &self.state.backdrop {
                        paint::forget_image(crate::state::image_key(&format!("desk-glass:{old}")));
                    }
                    self.state.backdrop = Some((next, Arc::new(image)));
                    self.mark_all_dirty();
                }
                Work::ScreenWall(number, path, sharp, glass) => {
                    self.screen_wall_read(number, &path, sharp, glass);
                }
                Work::Previews(pictures) => {
                    for (hwnd, picture) in pictures {
                        let Some(picture) = picture else { continue };
                        self.win.preview_counter += 1;
                        let key = crate::state::image_key(&format!(
                            "preview:{hwnd}:{}",
                            self.win.preview_counter
                        ));
                        if let Some((old, _)) =
                            self.state.previews.insert(hwnd, (key, Arc::new(picture)))
                        {
                            paint::forget_image(old);
                        }
                    }
                    self.mark_all_dirty();
                }
                Work::Wifi(mut report) => {
                    let view = &mut self.state.wifi;
                    view.scanning = false;
                    // Rows keep their places between scans (signals wander):
                    // the connected one first, then as they were, new ones
                    // after.
                    if let Some(old) = &view.report {
                        let rank = |ssid: &str| {
                            old.networks
                                .iter()
                                .position(|n| n.ssid == ssid)
                                .unwrap_or(usize::MAX)
                        };
                        report
                            .networks
                            .sort_by_key(|n| (!n.connected, rank(&n.ssid)));
                    }
                    // The open row stays open while its network is listed.
                    if let Some(selected) = &view.selected
                        && view.joining.is_none()
                        && !report.networks.iter().any(|n| &n.ssid == selected)
                    {
                        view.selected = None;
                    }
                    view.report = Some(report);
                    self.mark_all_dirty();
                }
                Work::Bluetooth(mut report, searched) => {
                    let view = &mut self.state.bt_panel;
                    if searched {
                        view.searching = false;
                    } else if let Some(old) = &view.report {
                        // A quick look keeps what the last search found.
                        let known: Vec<String> =
                            report.devices.iter().map(|d| d.id.clone()).collect();
                        report.devices.extend(
                            old.devices
                                .iter()
                                .filter(|d| !d.paired && !known.contains(&d.id))
                                .cloned(),
                        );
                    }
                    if let Some(selected) = &view.selected
                        && view.busy.is_none()
                        && !report.devices.iter().any(|d| &d.id == selected)
                    {
                        view.selected = None;
                    }
                    view.report = Some(report);
                    self.mark_all_dirty();
                }
                Work::BluetoothDone(id, ok, problem) => {
                    let view = &mut self.state.bt_panel;
                    view.busy = None;
                    view.problem = (!ok).then_some((id, problem));
                    self.mark_all_dirty();
                }
                Work::WifiJoined(ssid, outcome) => {
                    use kromashell_shell::wifi::Outcome;
                    let view = &mut self.state.wifi;
                    view.joining = None;
                    match outcome {
                        Outcome::Connected => {
                            if view.selected.as_deref() == Some(ssid.as_str()) {
                                view.selected = None;
                            }
                            view.problem = None;
                        }
                        Outcome::NeedsPassword => {
                            view.selected = Some(ssid);
                            view.asks_password = true;
                            view.problem = None;
                        }
                        other => {
                            view.selected = Some(ssid);
                            if other == Outcome::WrongPassword {
                                view.asks_password = true;
                            }
                            view.problem = Some(other);
                        }
                    }
                    self.mark_all_dirty();
                }
                Work::Mixer(apps) => {
                    self.playback.mixer_pending = false;
                    let entries: Vec<crate::state::MixerEntry> = apps
                        .into_iter()
                        .map(|app| crate::state::MixerEntry {
                            id: crate::state::image_key(&format!(
                                "mixer:{}",
                                app.path.to_lowercase()
                            )),
                            key: crate::state::image_key(&format!("mixer-icon:{}", app.path)),
                            path: app.path,
                            name: app.name,
                            level: app.level,
                            muted: app.muted,
                            active: app.active,
                            icon: app.icon.map(Arc::new),
                        })
                        .collect();
                    let changed = entries.len() != self.state.mixer.len()
                        || entries.iter().zip(&self.state.mixer).any(|(a, b)| {
                            a.id != b.id
                                || a.name != b.name
                                || (a.level - b.level).abs() > 0.004
                                || a.muted != b.muted
                                || a.active != b.active
                                || a.icon.is_some() != b.icon.is_some()
                        });
                    self.state.mixer = entries;
                    if changed {
                        self.mark_mixer_dirty();
                    }
                }
                Work::AudioDevices(outputs, inputs) => {
                    if outputs != self.state.outputs || inputs != self.state.inputs {
                        self.state.outputs = outputs;
                        self.state.inputs = inputs;
                        self.mark_mixer_dirty();
                    }
                }
                Work::Tray(apps) => {
                    self.state.tray = apps
                        .into_iter()
                        .map(|app| crate::state::TrayEntry {
                            key: crate::state::image_key(&format!(
                                "tray:{}:{}",
                                app.path,
                                app.icon.as_ref().map_or(0, |i| i.bgra.len())
                            )),
                            path: app.path,
                            icon: app.icon.map(Arc::new),
                        })
                        .collect();
                    self.mark_all_dirty();
                }
                Work::Brightness(monitor, value) => {
                    let before = self.state.brightness.insert(monitor, value);
                    if before != Some(value) {
                        for screen in &mut self.screens {
                            screen.dirty |= screen.osd.wanted || screen.session.wanted;
                        }
                    }
                    // The keys change the built-in panel, which may not be
                    // the screen with the pointer.
                    if before.is_some_and(|before| (before - value).abs() > 0.02)
                        && self
                            .playback
                            .brightness_key
                            .is_some_and(|at| at.elapsed() < Duration::from_secs(2))
                        && let Some(i) = self.screens.iter().position(|s| s.monitor == monitor)
                    {
                        self.show_osd_on(i);
                    }
                }
                Work::Weather(result) => {
                    self.state.weather.loading = false;
                    self.state.weather.fetched = Some(Instant::now());
                    match result {
                        Ok(report) => {
                            self.playback.weather_error_logged = None;
                            self.state.weather.report = Some(report);
                            self.state.weather.error = None;
                        }
                        Err(error) => {
                            if self.playback.weather_error_logged.as_deref() != Some(error.as_str())
                            {
                                kromashell_shell::log::line(&format!(
                                    "weather lookup failed: {error}"
                                ));
                                self.playback.weather_error_logged = Some(error.clone());
                            }
                            self.state.weather.error = Some(error);
                        }
                    }
                    self.mark_all_dirty();
                }
            }
        }
    }

    /// Starts the sound's analysis while a song plays and an audio
    /// visualizer, the neon frame, or a visible Dashboard music panel needs
    /// it; stops it otherwise.
    pub(in crate::app) fn keep_spectrum(&mut self) {
        let playing = self.state.media.as_ref().is_some_and(|t| t.playing);
        let dashboard_music = self.screens.iter().any(|screen| {
            screen.dashboard.wanted
                && matches!(
                    screen.dash_state.page,
                    crate::modules::dashboard::Page::Dashboard
                )
        });
        let shown = self.config.appearance.neon()
            || (self.bar_music() && self.config.appearance.glass())
            || dashboard_music
            || self.screens.iter().any(|s| s.session.wanted)
            // Not under windows that cover the desktop.
            || (self.desk.desks.iter().any(|d| !d.covered || d.raised())
                && (self.music_wall()
                    || self.config.desktop.widgets.iter().any(|w| {
                        w.kind == "visualizer" || (w.kind == "music" && w.style == "spectrum")
                    })));
        let wanted = playing && shown;
        if wanted == self.playback.spectrum.is_some() {
            return;
        }
        self.playback.spectrum = wanted.then(kromashell_shell::spectrum::Spectrum::start);
        if !wanted {
            self.state.spectrum = kromashell_shell::spectrum::Frame::default();
            for screen in &mut self.screens {
                screen.dirty = true;
            }
            self.mark_desks_dirty();
        }
    }
}
