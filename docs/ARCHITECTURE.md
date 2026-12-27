# Architecture

KromaShell is an independent desktop shell for Windows 10 and 11 written in
Rust over Direct3D 11, Direct2D, DirectWrite, and DirectComposition. Its visual
design draws inspiration from [Caelestia](https://github.com/caelestia-dots/shell)
(frame + edge drawers + Material You tokens + expressive motion), with its own
Windows-native implementation under the MIT license.

## The core idea

One continuous surface per monitor:

```text
┌──────────────────────────────────────────────────────┐
│█│               ╭── dashboard ──╮                    │  thin frame
│█│               ╰───────────────╯                    │
│█│                                                ╭─╮ │
│B│            application windows                 │s│ │  session / OSD
│A│            (inside the frame)                  ╰─╯ │  on the right edge
│R│                  ╭─── launcher ───╮                │
│█│                  ╰────────────────╯                │
└──────────────────────────────────────────────────────┘
```

The frame and every open drawer share a single signed distance field
(`kromashell_core::sdf`). Drawers are rounded rectangles merged with the frame
via a smooth union. The GPU renders the surface and liquid glass through HLSL
pixel shaders (`apps/shell/src/render/blob.hlsl`, `gel.hlsl`); the CPU evaluates
the same field at the cursor to decide whether input belongs to the shell or to
the window underneath.

## Workspace layout

```text
KromaShell/
├── Cargo.toml                 # Workspace manifest, shared deps & lints
├── CLAUDE.md                  # Concise onboarding & conventions for agents
├── docs/
│   ├── ARCHITECTURE.md        # This document
│   ├── CONVENTIONS.md         # Engineering rules, SemVer & workflow
│   ├── REQUIREMENTS.md        # Functional (RF) & non-functional (RNF) spec
│   ├── ROADMAP.md             # Post-architecture milestones
│   ├── AUDIT_SUMMARY.md       # Consolidated audit progression (v1.0 → v1.3.0)
│   └── adr/                   # Architecture Decision Records (MADR)
├── crates/
│   ├── kromashell-core/       # Pure logic (no Windows): motion/, geometry/, search/, content/
│   ├── kromashell-theme/      # Material You colour schemes (material-colors)
│   ├── kromashell-config/     # shell.json: schema/, defaults.rs, migrate.rs, store.rs
│   └── kromashell-shell/      # Windows & network services (re-exported at root)
│       ├── windowing/         # appbar, desktops, pins, taskbar, tracker, tray_apps, workarea
│       ├── programs/          # apps, launcher, names, shell_link, userassist
│       ├── hardware/          # audio_devices, bluetooth, bluetooth_watch, brightness, keyboard, mixer, power, spectrum, wifi
│       ├── media/             # mod.rs (SMTC worker), lyrics.rs (HTTP fetcher & cache)
│       ├── os/                # autostart, log, session, sound, status, sysinfo, system, updates, user, watch
│       ├── desktop/           # desktop_items, icon_cache, icons, imagery, wallpaper, subject/
│       └── integrations/      # claude_usage, google_fonts, plugins, user_fonts, weather
├── apps/
│   ├── shell/                 # kromashell.exe (runtime, D3D11/D2D renderer, UI)
│   │   └── src/
│   │       ├── main.rs        # CLI, singleton mutex & message loop
│   │       ├── app/           # mod.rs, lifecycle, ipc, workers, wallpaper, depth, screen_walls, desk_icons, desk/, handlers/
│   │       ├── screen.rs + screen/ # Per-monitor layered window, perf, previews
│   │       ├── runtime/       # actions, events, guard, hotkeys, pace, state
│   │       ├── platform/      # backdrop, desktop_layer, dragdrop, exclusive, flyouts, menu, picker, popup, previews, tray_host
│   │       ├── services/      # live_wallpaper.rs (GPU-coupled video/GIF renderer)
│   │       ├── data/          # notes.rs, shelf.rs
│   │       ├── render/        # mod.rs, blob.rs/hlsl, gel.rs/hlsl, fonts, outline, paint/
│   │       ├── ui/            # mod.rs, icons, layout, tokens, strings/{mod,en,es,fr,pt}.rs
│   │       └── modules/       # bar/, drawers/ (incl. launcher/), popouts/, desktop/ (depth, music_wall, text, visualizer, mouth/, widgets/), media/, editor/, overlays/
│   └── settings/              # kromashell-settings.exe (Tauri 2 + React 19 + TypeScript)
│       ├── src/               # App.tsx, sections/ (13 incl. ShareSection, AboutSection), components/ (incl. BarMonitors, ColourEditor), lib/ (incl. monitors.ts), styles/ (modular), i18n/ (8 locales, 444 keys)
│       └── src-tauri/         # main.rs, fonts.rs, history.rs, plugins.rs, wallpapers.rs, setups/ (mod, archive, depth, portable, tests), installer/ (NSIS)
├── assets/                    # brand/, fonts/, models/u2netp.onnx, screenshots/, media-fallback.png
└── scripts/                   # Installer build, Defender verification, measurement & asset tools
```

## Dependency graph

```mermaid
flowchart TD
    shell["apps/shell (kromashell.exe)"]
    settings_tauri["apps/settings/src-tauri (kromashell-settings.exe)"]
    settings_ui["apps/settings/src (React 19 + TS)"]
    ks_shell["crates/kromashell-shell"]
    ks_config["crates/kromashell-config"]
    ks_theme["crates/kromashell-theme"]
    ks_core["crates/kromashell-core"]

    shell --> ks_core
    shell --> ks_theme
    shell --> ks_config
    shell --> ks_shell
    ks_shell --> ks_core
    settings_tauri --> ks_config
    settings_tauri --> ks_theme
    settings_tauri --> ks_shell
    settings_ui -->|"Tauri IPC"| settings_tauri
```

`kromashell-core`, `kromashell-theme`, and `kromashell-config` remain
Windows-free so unit tests run independently of Win32. `kromashell-shell`
depends downward on `kromashell-core` (for `media/lyrics.rs` parsing and
scoring), while keeping zero dependency on `kromashell-config`.

## Runtime flows

### Event-driven loop and rendering

```mermaid
flowchart LR
    win32["Win32 wndproc / hooks / workers"] --> queue["Event queue (runtime/events.rs)"]
    queue --> loop["Main loop (main.rs)"]
    loop --> state["App handlers (app/handlers/*)"]
    state --> dirty{"Dirty or animating?"}
    dirty -->|"Yes"| render["D3D11 / D2D / HLSL (render/, screen.rs)"]
    dirty -->|"No"| sleep["WaitMessage"]
    render --> sleep
```

### Configuration & Settings IPC

```mermaid
flowchart LR
    ui["Settings UI (React 19)"] -->|"Tauri invoke"| tauri["src-tauri commands"]
    tauri -->|"atomic patch / save"| cfg["%APPDATA%/KromaShell/shell.json"]
    cfg -->|"file watcher / WM_COPYDATA"| shell["kromashell.exe"]
    shell -->|"live Material You roles"| ui
```

### Signed release & updater flow

```mermaid
flowchart LR
    tag["git tag vX.Y.Z"] --> ci["ci.yml (fmt, clippy, test, settings)"]
    ci --> build["build-installer.ps1 + minisign"]
    build --> defender["Assert-ReleaseAntivirus.ps1"]
    defender --> rel["GitHub Release + latest.json"]
    rel --> updater["Tauri updater (pubkey verified)"]
```

## Key mechanisms in `apps/shell`

- **Event-driven loop (`main.rs`, `runtime/events.rs`)** — Window procedures
  and hooks only enqueue events; the main loop drains Windows messages and the
  shell queue, renders only when dirty or animating, and otherwise sleeps in
  `WaitMessage`.
- **Watchdog (`runtime/guard.rs`)** — Restores the Windows taskbar and work area
  if the shell exits unexpectedly or hangs, and restarts on crashes or GPU
  driver resets.
- **Exclusive zones (`platform/exclusive.rs`)** — Hidden AppBars per monitor so
  maximized windows and Explorer fit inside the frame.
- **App detection (`kromashell_shell::programs::apps`)** — Event-driven detection
  for Start Menu shortcuts, Store/MSIX packages, and `shell:AppsFolder` changes
  without periodic polling.
- **Custom desktop (`platform/desktop_layer.rs`, `modules/desktop/`)** — GPU-rendered
  desktop layer with synced icons, category boxes, drag-and-drop into folders,
  widgets (`widgets/`), Star Play/Game Over overlays (`modules/overlays/start_play.rs`), and
  an interactive inspector.
- **Live glass (`render/blob.hlsl`, `render/gel.hlsl`)** — Direct3D 11 +
  DirectComposition swap chain per screen with live background refraction and
  rounded clipping for maximized windows.

## Caelestia module status

| Module | Status | Notes |
| --- | --- | --- |
| Frame & vertical bar | Done | Left/right/top/bottom edges, workspaces, pins, tray bubble, clock, weather item, status |
| Dashboard | Done | Clock, calendar, weather summary + full 7-day view, meters, media card |
| Launcher | Done | Fuzzy app search, icons, `>` commands, inline calculator |
| Session & OSD | Done | Power actions, Star Play/Game Over overlays, volume/brightness sliders (DDC/CI) |
| Control centre & popouts | Done | Wi-Fi, Bluetooth, battery, keyboard layout, per-app mixer, update notice |
| Material You & liquid glass | Done | Wallpaper/accent/custom seed, 9 variants, dark/light, live refraction shaders |
| Custom desktop & widgets | Done | Synced icons, categories, folders with undo, clock/music/drip/lyrics/notes/meters/Claude |
| Settings app | Done | Tauri 2 + React 19, `Ctrl+K` search, live colour preview, 8 locales, updater |
| Lock screen / notifications center | Planned | Tracked in [ROADMAP.md](ROADMAP.md) |

## IPC

Send commands to a running shell via `kromashell shell <command>` (validated in
`apps/shell/src/app/ipc.rs`):

| Command | Effect |
| --- | --- |
| `drawers close` | Close all open drawers |
| `drawers toggle\|open\|close <launcher\|session\|dashboard\|wifi\|bluetooth\|battery>` | Control a drawer or popout |
| `launcher\|session\|dashboard\|wifi\|bluetooth\|battery toggle\|open\|close` | Shorthand for the same |
| `workspace <id>` | Switch virtual desktop |
| `osd show\|mixer` | Show volume/brightness OSD or mixer |
| `mpris playPause\|next\|previous` | Control active media session |
| `lyrics toggle` | Toggle the synced lyrics island |
| `desktop edit on\|off` | Enter or exit desktop widget editor mode |
| `wallpaper set <path>` | Change the wallpaper |
| `scheme variant\|mode <value>` | Switch Material You variant or dark/light mode |
| `apps reload` / `reload` | Reload app catalogue or configuration |
| `quit` | Close the running shell cleanly |
| `update available\|progress <value>` / `update installing\|failed` | Update banner state (sent by Settings) |

## Configuration

`%APPDATA%\KromaShell\shell.json`; every field is optional. Override with the
`KROMASHELL_CONFIG` environment variable to test safely without modifying your
main configuration.

## Recovery & rollback

- **Taskbar or work area stuck after exit:** run `kromashell --restore` (reads saved originals from `%LOCALAPPDATA%\KromaShell`).
- **Frozen shell process:** run `kromashell --recover` to replace it cleanly.
- **Bad release update:** download the previous signed installer (`KromaShell_<ver>_x64-setup.exe`) from GitHub Releases and install over the current version; user settings in `%APPDATA%\KromaShell` are preserved.
- **Safe test run:** launch with `KROMASHELL_CONFIG=$env:TEMP\shell.json` and `replaceTaskbar: false, reserveSpace: false`.
