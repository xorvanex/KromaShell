use crate::actions::Action;
use crate::app::App;
use crate::app::LYRICS_AGAIN;
use crate::app::LYRICS_LEAD;
use crate::app::LYRICS_MENU;
use crate::app::LYRICS_SERVER;
use crate::app::TIMER_LYRICS;
use crate::app::handlers::windowing::belongs_to_an_app;
use crate::app::handlers::windowing::click_at;
use crate::media;
use crate::state::LyricsView;
use kromashell_config::Mode;
use kromashell_config::Side;
use kromashell_shell::desktops;
use kromashell_shell::launcher as shell_launcher;
use kromashell_shell::system;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Foundation::HWND;
use windows::Win32::Foundation::POINT;
use windows::Win32::System::DataExchange::CloseClipboard;
use windows::Win32::System::DataExchange::EmptyClipboard;
use windows::Win32::System::DataExchange::OpenClipboard;
use windows::Win32::System::DataExchange::SetClipboardData;
use windows::Win32::System::Memory::GMEM_MOVEABLE;
use windows::Win32::System::Memory::GlobalAlloc;
use windows::Win32::System::Memory::GlobalLock;
use windows::Win32::System::Memory::GlobalUnlock;
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::WindowsAndMessaging::KillTimer;
use windows::Win32::UI::WindowsAndMessaging::SetTimer;

/// What identifies a song for its lyrics; `None` until the player has
/// reported its length.
pub(in crate::app) fn song_of(track: &media::Track) -> Option<crate::lyrics::Song> {
    let length = track.timeline?.duration;
    Some(crate::lyrics::Song {
        title: track.title.clone(),
        artist: track.artist.clone(),
        album: track.album.clone(),
        seconds: length.as_secs(),
    })
}

/// Whether the bar's app `app_id` (a lowercase program path, or
/// `shell:AppsFolder\<id>`) is the player Windows names `source` ("Spotify.exe",
/// "Chrome", a Store app's id).
pub(crate) fn plays_from(app_id: &str, source: &str) -> bool {
    let id = app_id.to_lowercase();
    let source = source.to_lowercase();
    if id == format!("shell:appsfolder\\{source}") {
        return true;
    }
    // A Store app: the same package. Its window may be known by its program
    // path, where the version sits between the package's name and its
    // publisher (`…\windowsapps\spotifyab.spotifymusic_1.2.3_x64__zpdnek…\
    // spotify.exe`), or by the program's name alone.
    if let Some((family, app)) = source.split_once('!') {
        if id.contains(family) {
            return true;
        }
        if let Some((name, publisher)) = family.rsplit_once('_')
            && id.contains(&format!("{name}_"))
            && id.contains(&format!("__{publisher}"))
        {
            return true;
        }
        let leaf = id.rsplit(['\\', '/']).next().unwrap_or_default();
        return leaf.trim_end_matches(".exe") == app;
    }
    // A browser's web app when the player is the browser ("Brave" and
    // `shell:AppsFolder\Brave._crx_…`).
    if id.starts_with(&format!("shell:appsfolder\\{source}.")) {
        return true;
    }
    // A program: its file name, without ".exe"; a web app's id counts as
    // its browser's ("Brave._crx_…" plays in brave.exe).
    let leaf = id.rsplit(['\\', '/']).next().unwrap_or_default();
    let stem = |s: &str| s.split('.').next().unwrap_or_default().to_string();
    !leaf.is_empty() && stem(leaf) == stem(&source)
}

/// The text on the clipboard, if any.
pub(in crate::app) fn clipboard_text(owner: HWND) -> Option<String> {
    use windows::Win32::System::DataExchange::GetClipboardData;
    // SAFETY: The clipboard is opened and closed here; the block is only
    // read while locked.
    unsafe {
        OpenClipboard(Some(owner)).ok()?;
        let text = GetClipboardData(u32::from(CF_UNICODETEXT.0))
            .ok()
            .and_then(|data| {
                let block = windows::Win32::Foundation::HGLOBAL(data.0);
                let max_u16 = windows::Win32::System::Memory::GlobalSize(block) / 2;
                let source = GlobalLock(block).cast::<u16>();
                if source.is_null() {
                    return None;
                }
                let mut len = 0;
                while len < max_u16 && *source.add(len) != 0 {
                    len += 1;
                }
                let text = String::from_utf16_lossy(std::slice::from_raw_parts(source, len));
                let _ = GlobalUnlock(block);
                Some(text)
            });
        let _ = CloseClipboard();
        text
    }
}

pub(in crate::app) fn copy_to_clipboard(owner: HWND, text: &str) {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: The global block is sized for the text and handed to the
    // clipboard, which then owns it.
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(block) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
            let target = GlobalLock(block).cast::<u16>();
            if !target.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), target, wide.len());
                let _ = GlobalUnlock(block);
                if SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(block.0))).is_err() {
                    let _ = windows::Win32::Foundation::GlobalFree(Some(block));
                }
            } else {
                let _ = windows::Win32::Foundation::GlobalFree(Some(block));
            }
        }
        let _ = CloseClipboard();
    }
}

impl App {
    /// Whether the shell is in its dark mode.
    pub(in crate::app) fn is_dark(&self) -> bool {
        match self.config.theme.mode {
            Mode::Dark => true,
            Mode::Light => false,
            Mode::System => !system::uses_light_theme(),
        }
    }

    /// Whether lyrics are looked up for the island, the visible Media page,
    /// or a desktop widget that needs them.
    pub(in crate::app) fn lyrics_wanted(&self) -> bool {
        self.config.dashboard.lyrics || self.desk_wants_lyrics()
    }

    /// The menu of where `song`'s lyrics come from: the services that have
    /// them, and how finely each is timed. `None` until it is looked up.
    pub(in crate::app) fn lyrics_entries(
        &self,
        song: &crate::lyrics::Song,
    ) -> Option<Vec<crate::menu::Entry>> {
        use crate::menu::Entry;
        let word = crate::strings::word;
        let fetcher = self.playback.lyrics.as_ref()?;
        let Some((versions, auto)) = fetcher.versions(song) else {
            // Still looking: where to look can be changed already.
            return Some(vec![self.lyrics_servers()]);
        };
        // A chosen service that has nothing now leaves the automatic one.
        let chosen = fetcher
            .chosen(song)
            .filter(|&chosen| versions.iter().any(|v| v.source == chosen));
        let name = |source: usize| crate::lyrics::SOURCES[source].0;
        let mut entries = Vec::new();
        if let Some(auto) = versions.get(auto) {
            entries.push(Entry::Check(
                LYRICS_MENU,
                word("lyrics_auto").replace("{}", name(auto.source)),
                chosen.is_none(),
            ));
            entries.push(Entry::Separator);
        }
        entries.extend(versions.iter().map(|version| {
            let timing = word(if kromashell_core::lyrics::word_timed(&version.lines) {
                "lyrics_by_word"
            } else {
                "lyrics_by_line"
            });
            Entry::Check(
                LYRICS_MENU + 1 + version.source as u32,
                timing.replace("{}", name(version.source)),
                chosen == Some(version.source),
            )
        }));
        if !versions.is_empty() {
            entries.push(Entry::Separator);
        }
        entries.push(self.lyrics_servers());
        entries.push(Entry::Icon(
            LYRICS_AGAIN,
            word("lyrics_again").into(),
            crate::icons::RESTART_ALT,
        ));
        Some(entries)
    }

    /// The submenu of where lyrics are looked up: every service, or one.
    fn lyrics_servers(&self) -> crate::menu::Entry {
        use crate::menu::Entry;
        let word = crate::strings::word;
        let only = crate::lyrics::source_of(&self.config.dashboard.lyrics_source);
        let mut servers = vec![
            Entry::Check(LYRICS_SERVER, word("lyrics_all").into(), only.is_none()),
            Entry::Separator,
        ];
        servers.extend(
            crate::lyrics::SOURCES
                .iter()
                .enumerate()
                .map(|(i, (name, ..))| {
                    Entry::Check(
                        LYRICS_SERVER + 1 + i as u32,
                        (*name).to_string(),
                        only == Some(i),
                    )
                }),
        );
        Entry::SubIcon(
            word("lyrics_servers").into(),
            crate::icons::TRAVEL_EXPLORE,
            servers,
        )
    }

    /// Does what was picked in the menu of [`Self::lyrics_entries`].
    pub(in crate::app) fn lyrics_chosen(&mut self, song: &crate::lyrics::Song, id: u32) {
        if id >= LYRICS_SERVER {
            let key = (id - LYRICS_SERVER)
                .checked_sub(1)
                .and_then(|i| crate::lyrics::SOURCES.get(i as usize))
                .map_or("auto", |(_, key, _)| *key);
            self.config.dashboard.lyrics_source = key.into();
            self.save_config(|config| config.dashboard.lyrics_source = key.into());
            self.playback.lyrics_offsets.remove(song);
            self.sync_lyrics();
            self.mark_desks_dirty();
            return;
        }
        let Some(fetcher) = &mut self.playback.lyrics else {
            return;
        };
        if id == LYRICS_AGAIN {
            fetcher.again(song, Some(Duration::from_secs(song.seconds)));
        } else {
            let source = id.checked_sub(LYRICS_MENU + 1).map(|n| n as usize);
            if fetcher.chosen(song) != source {
                fetcher.choose(song, source);
                // It corrected the other version's timing.
                self.playback.lyrics_offsets.remove(song);
            }
        }
        self.sync_lyrics();
        self.mark_desks_dirty();
    }

    /// A click on the bare frame goes to the window beside it, as a click
    /// on the screen's edge does without a frame: the close button of a
    /// maximized window is in the corner, the browser's tabs at the top.
    /// `true` when it went on.
    pub(in crate::app) fn click_through_frame(&mut self, i: usize, lx: f32, ly: f32) -> bool {
        let screen = &mut self.screens[i];
        let (w, h) = screen.placements.size;
        let bar = screen.placements.bar_width;
        let on_bar = screen.show_bar
            && match self.config.bar.side {
                Side::Left => lx < bar,
                Side::Right => lx > w - bar,
                Side::Top => ly < bar,
                Side::Bottom => ly > h - bar,
            };
        if on_bar || screen.is_fullscreen || !screen.scene_bare_frame(lx, ly) {
            return false;
        }
        let (tx, ty) = screen.scene_into_hole(lx, ly);
        let s = screen.scale;
        let target = POINT {
            x: screen.rect.left + (tx * s).round() as i32,
            y: screen.rect.top + (ty * s).round() as i32,
        };
        // The shell lets the mouse through there first: until then the
        // point is the shell's own.
        screen.pointer = Some((tx, ty));
        screen.update_transparency(Some((tx, ty)));
        if !belongs_to_an_app(target) {
            screen.pointer = Some((lx, ly));
            screen.update_transparency(Some((lx, ly)));
            return false;
        }
        click_at(target);
        true
    }

    /// The right-click menu of the lyrics island.
    pub(in crate::app) fn lyrics_menu(&mut self, i: usize, x: i32, y: i32) {
        let Some(song) = self.state.media.as_ref().and_then(song_of) else {
            return;
        };
        let Some(entries) = self.lyrics_entries(&song) else {
            return;
        };
        let screen = &self.screens[i];
        let chosen = crate::menu::show_entries(
            self.menu_ctx(),
            screen.hwnd,
            screen.rect.left + x,
            screen.rect.top + y,
            &entries,
        );
        if let Some(id) = chosen {
            self.lyrics_chosen(&song, id);
        }
    }

    /// Brings the lyrics island up to date with the playing song: looks the
    /// song up if needed, picks the line and word being sung, and sets a
    /// one-shot timer for the next change. Nothing runs in between.
    pub(in crate::app) fn sync_lyrics(&mut self) {
        let now = Instant::now();
        let track = self.state.media.as_ref().filter(|_| self.lyrics_wanted());
        // Only once the player has said how long the song is: without it
        // another recording's timings could be taken (and kept).
        let song = track.and_then(song_of);
        // `None` while not known yet (looking, or the last look failed);
        // `Some(None)` when the song has no synced lyrics.
        if let Some(fetcher) = &mut self.playback.lyrics {
            fetcher.use_source(crate::lyrics::source_of(
                &self.config.dashboard.lyrics_source,
            ));
        }
        let looked = match (&mut self.playback.lyrics, track, &song) {
            (Some(fetcher), Some(track), Some(song)) => {
                fetcher.get(song, track.timeline.map(|timeline| timeline.duration))
            }
            _ => None,
        };
        let waiting = track.is_some() && self.playback.lyrics.is_some() && looked.is_none();
        let lines = looked.flatten();
        let timeline = track.and_then(|track| track.timeline);
        let (Some(lines), Some(song)) = (lines, song) else {
            // SAFETY: Re-arms or stops our own timer.
            unsafe {
                if waiting {
                    // Ask again in a moment: a busy worker, a failed look
                    // (no network yet, the service slow) or a length still
                    // to come all clear up on their own.
                    SetTimer(Some(self.control), TIMER_LYRICS, 5000, None);
                } else {
                    let _ = KillTimer(Some(self.control), TIMER_LYRICS);
                }
            }
            if self.state.lyrics.take().is_some() {
                self.mark_all_dirty();
            }
            return;
        };
        let offset_ms = self
            .playback
            .lyrics_offsets
            .get(&song)
            .copied()
            .unwrap_or(0);
        let position = timeline.map(|timeline| {
            let at = timeline.position_at(now) + LYRICS_LEAD;
            if offset_ms >= 0 {
                at + Duration::from_millis(offset_ms.unsigned_abs().into())
            } else {
                at.saturating_sub(Duration::from_millis(offset_ms.unsigned_abs().into()))
            }
        });
        let current =
            position.and_then(|position| kromashell_core::lyrics::index_at(&lines, position));
        // Whole-line animations need no word steps (and no wake-ups for them).
        let island_by_word =
            crate::modules::lyrics::Mode::from(&self.config.dashboard.lyrics_animation).by_word();
        // The musical wallpaper goes word by word, where it is seen.
        let by_word = island_by_word
            || (self.music_wall() && self.desk.desks.iter().any(|d| !d.covered || d.raised()));
        let words = current
            .zip(position)
            .filter(|_| by_word)
            .map_or(0, |(i, position)| {
                kromashell_core::lyrics::words_at(&lines[i], position)
            });
        let mut dirty = false;
        let mut word_only = false;
        match &mut self.state.lyrics {
            Some(view) if Arc::ptr_eq(&view.lines, &lines) => {
                if view.current != current {
                    view.previous = view.current;
                    view.current = current;
                    view.changed = now;
                    view.previous_words = 0;
                    view.words = words;
                    view.word_changed = now;
                    dirty = true;
                } else if view.words != words {
                    view.previous_words = view.words;
                    view.words = words;
                    view.word_changed = now;
                    word_only = true;
                }
                if view.offset_ms != offset_ms {
                    view.offset_ms = offset_ms;
                    view.offset_changed = Some(now);
                    dirty = true;
                }
            }
            _ => {
                self.state.lyrics = Some(LyricsView {
                    lines: lines.clone(),
                    current,
                    previous: None,
                    changed: now,
                    words,
                    previous_words: 0,
                    word_changed: now,
                    offset_ms,
                    offset_changed: None,
                });
                dirty = true;
            }
        }
        if dirty || (word_only && island_by_word) {
            self.mark_all_dirty();
        } else if word_only {
            self.mark_desks_dirty();
        }
        let next = timeline
            .filter(|timeline| timeline.advancing(now))
            .zip(position)
            .and_then(|(_, position)| {
                let next = if by_word {
                    kromashell_core::lyrics::next_change(&lines, position)
                } else {
                    lines
                        .get(lines.partition_point(|line| line.at <= position))
                        .map(|line| line.at)
                };
                next.map(|next| next.saturating_sub(position))
            });
        // SAFETY: (Re)arms or stops a timer on our own window.
        unsafe {
            match next {
                Some(wait) => {
                    let ms = wait.as_millis().clamp(16, 60_000) as u32;
                    SetTimer(Some(self.control), TIMER_LYRICS, ms, None);
                }
                None => {
                    let _ = KillTimer(Some(self.control), TIMER_LYRICS);
                }
            }
        }
    }

    /// Brings the app that is playing to the front, on whatever desktop it
    /// is; opens it when it has no window.
    pub(in crate::app) fn open_player(&mut self) {
        let Some(source) = self.state.media.as_ref().map(|t| t.app.clone()) else {
            return;
        };
        if source.is_empty() {
            return;
        }
        let found = self
            .state
            .desktop_apps
            .iter()
            .enumerate()
            .find_map(|(desktop, apps)| {
                apps.iter()
                    .find(|app| plays_from(&app.app_id, &source))
                    .map(|app| (desktop, app.windows.clone()))
            });
        self.close_keyboard_drawers();
        match found {
            Some((desktop, windows)) if !windows.is_empty() => {
                if desktop == self.state.desktops.current {
                    shell_launcher::activate(&windows);
                } else {
                    self.input.pending_activation = Some((desktop, windows));
                    desktops::go_to(desktop);
                }
            }
            _ => {
                // No window: open it (Store and web apps by their id).
                let id = if source.to_lowercase().ends_with(".exe") {
                    source
                } else {
                    format!("shell:AppsFolder\\{source}")
                };
                self.perform(Action::Launch(id));
            }
        }
    }

    /// Whether the bar shows the music item: only along the top or the
    /// bottom, as a side bar has no room for it.
    pub(in crate::app) fn bar_music(&self) -> bool {
        matches!(self.config.bar.side, Side::Top | Side::Bottom)
            && self
                .config
                .bar
                .entries
                .iter()
                .any(|e| e.enabled && e.id == "music")
    }

    /// Whether the neon light is on and has an edge to be on: without a
    /// frame only the panels that are out have one.
    pub(in crate::app) fn neon_shows(&self) -> bool {
        self.config.appearance.neon()
            && (!self.config.bar.frameless()
                || self.screens.iter().any(|s| !s.scene.blobs.is_empty()))
    }
}
