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
├── docs/
│   ├── ARCHITECTURE.md        # This document
│   └── CONVENTIONS.md         # Engineering rules & workflow
├── crates/
│   ├── kromashell-core/       # Pure logic (no Windows): anim, spring, geom, sdf, fuzzy, calc, calendar, lyrics
│   ├── kromashell-theme/      # Material You colour schemes (material-colors)
│   ├── kromashell-config/     # shell.json: schema/, defaults.rs, migrate.rs, store.rs
│   └── kromashell-shell/      # Windows services grouped by domain (re-exported at root)
│       ├── windowing/         # appbar, desktops, pins, taskbar, tracker, tray_apps, workarea
│       ├── programs/          # apps, launcher, names, shell_link, userassist
│       ├── hardware/          # audio_devices, bluetooth, brightness, keyboard, mixer, power, spectrum, wifi
│       ├── os/                # autostart, log, session, sound, status, sysinfo, system, updates, user, watch
│       ├── desktop/           # desktop_items, icon_cache, icons, imagery, wallpaper, subject/
│       └── integrations/      # claude_usage, google_fonts, plugins, user_fonts
├── apps/
│   ├── shell/                 # kromashell.exe (shell runtime, renderer, UI)
│   │   └── src/
│   │       ├── main.rs        # CLI and message loop
│   │       ├── app.rs + app/  # Central controller (desk, desk_icons, wallpaper)
│   │       ├── screen.rs + screen/ # Per-monitor layered window, perf, previews
│   │       ├── runtime/       # actions, events, guard, hotkeys, pace, state
│   │       ├── platform/      # backdrop, dragdrop, exclusive, flyouts, menu, picker, popup, previews, tray_host
│   │       ├── services/      # bluetooth, live_wallpaper, lyrics, media, weather
│   │       ├── data/          # desktop, notes, shelf
│   │       ├── render/        # blob.rs/hlsl, gel.rs/hlsl, paint.rs, fonts.rs, outline.rs
│   │       ├── ui/            # mod.rs, icons, layout, tokens, strings/{mod,en,es,fr,pt}.rs
│   │       └── modules/       # bar/, drawers/, popouts/, desktop/, media/, editor/
│   └── settings/              # kromashell-settings.exe (Tauri 2 + React 19 + TypeScript)
│       ├── src/               # App.tsx, sections/, controls, plugins, wallpapers, i18n/
│       └── src-tauri/         # Tauri commands (main, fonts, plugins, wallpapers) + NSIS installer
├── assets/                    # brand/, fonts/, models/u2netp.onnx, screenshots/, media-fallback.png
└── scripts/                   # Installer build, Defender verification, measurement & asset tools
```

## Dependency graph

```mermaid
flowchart TD
    shell["apps/shell (kromashell.exe)"]
    settings_tauri["apps/settings/src-tauri (kromashell-settings.exe)"]
    settings_ui["apps/settings/src (React/TS)"]
    ks_shell["crates/kromashell-shell"]
    ks_config["crates/kromashell-config"]
    ks_theme["crates/kromashell-theme"]
    ks_core["crates/kromashell-core"]

    shell --> ks_core
    shell --> ks_theme
    shell --> ks_config
    shell --> ks_shell
    settings_tauri --> ks_config
    settings_tauri --> ks_theme
    settings_tauri --> ks_shell
    settings_ui -->|"Tauri IPC"| settings_tauri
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
- **Custom desktop (`data/desktop.rs`, `modules/desktop/`)** — GPU-rendered
  desktop layer with synced icons, category boxes, drag-and-drop into folders,
  widgets (clock, music/drip, lyrics, calendar, notes, meters, Claude Code
  usage), and an interactive inspector.
- **Live glass (`render/blob.hlsl`, `render/gel.hlsl`)** — Direct3D 11 +
  DirectComposition swap chain per screen with live background refraction and
  rounded clipping for maximized windows.

## Configuration

`%APPDATA%\KromaShell\shell.json`; every field is optional. Override with the
`KROMASHELL_CONFIG` environment variable to test safely without modifying your
main configuration.

```json
{
  "border": { "thickness": 10, "rounding": 25, "smoothing": 20 },
  "theme": { "source": "wallpaper", "mode": "dark", "variant": "tonalSpot" },
  "bar": { "persistent": true, "clock": { "showDate": true } },
  "launcher": { "hotkey": "super", "shortcuts": { "wallpaper": "ctrl+shift+w", "next": "ctrl+alt+n" } },
  "general": { "replaceTaskbar": true, "reserveSpace": true }
}
```

Local runtime state and logs live in `%LOCALAPPDATA%\KromaShell`
(`kromashell.log`). Autostart and update state use `HKCU\Software\KromaShell`.

## IPC

```powershell
kromashell shell drawers toggle launcher   # or dashboard, session
kromashell shell drawers close
kromashell shell scheme variant vibrant
kromashell shell scheme mode light
kromashell shell wallpaper set C:\path\to\image.jpg
kromashell shell mpris playPause           # next, previous
kromashell shell workspace 3
kromashell shell reload
kromashell --quit
```

## Updates & releases

Tagging a commit with `v*` matching `Cargo.toml` triggers
`.github/workflows/release.yml`, which runs CI, builds and signs the NSIS
installer with Tauri minisign (`TAURI_SIGNING_PRIVATE_KEY`), scans the binaries
with Microsoft Defender, and publishes `KromaShell_<ver>_x64-setup.exe`,
`KromaShell-Setup.exe`, `.sig`, and `latest.json` to GitHub Releases. Installed
copies poll `https://github.com/xorvanex/KromaShell/releases/latest/download/latest.json`
and verify signatures against the embedded public key in
`apps/settings/src-tauri/tauri.conf.json`.
