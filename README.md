<div align="center">

<img src="assets/brand/kromashell-readme.png" alt="KromaShell logo" width="128">

### KromaShell — a Material You & liquid glass desktop shell for Windows

  A frame around the screen, a vertical bar and drawers that grow out of its
  edges, coloured with Material You from your wallpaper.

  [English](README.md) · [Español](README.es.md)

</div>

> **Project origin:** **KromaShell** is an independent adaptation and continuation
> based on **[Norbanner](https://github.com/NobodyNot543/Norbanner)** (which was
> originally built from **[Muelle](https://github.com/crafter-station/Muelle)**
> and follows the design of **[Caelestia](https://github.com/caelestia-dots/shell)**).
> All original credits and MIT license notices are preserved below.

<!-- TODO: Replace guide screenshots with KromaShell screenshots -->
![KromaShell on Windows: the bar on the left, and on its own desktop a clock, live lyrics and a music widget](assets/screenshots/kromashell-desktop.jpg)

KromaShell brings the look and feel of [Caelestia](https://github.com/caelestia-dots/shell),
the Quickshell shell for Hyprland, to Windows 10 and 11. Written in Rust over
Direct3D, Direct2D and DirectComposition, it shares Caelestia's design rather
than its code.

---

## Features

### Shell & Interface

- **One continuous surface.** A thin frame surrounds every monitor, with the
  bar on the left. Drawers are part of the same shape: they melt out of the
  frame with Material 3 expressive motion instead of popping up as windows.
  Maximized windows stay inside the frame.
- **Bar.** Logo (opens the launcher), virtual desktops as workspaces with an
  animated indicator and the apps on each one, the active window, hidden tray
  icons, a vertical clock, network/Bluetooth/battery/Caps Lock status and a
  power button. Battery opens a popout with charge, charging and Energy Saver
  state. Scroll on the bar to switch desktops, change the volume (top half)
  or brightness (bottom half).
- **Dashboard** (hover the top edge): everything in one view — you and your
  uptime, the weather now (its summary opens the full forecast with a click),
  a large clock, the month, CPU/memory/disk meters, what is playing with
  controls and a progress arc around the cover. The full weather view has
  animated conditions, temperature, feels-like, humidity, wind, chance of
  rain, sunrise and sunset, the next hours and a seven-day forecast. The bar
  can also show the temperature (Settings → Bar → Items → Weather); a click
  on it opens that view.
- **Launcher** (tap the Windows key, or click the logo): fuzzy search over the
  Start menu's apps with their icons; type `>` for commands — calculator,
  wallpaper switcher, colour scheme variant, light/dark, lock, sign out,
  sleep, restart, shut down. Arithmetic shows its result as you type.
- **Pinned apps.** Right-click an app on the bar to pin it; pinned and
  running apps share one strip.
- **Background apps bubble.** The tray's hidden icons in a small bubble,
  icons only, with a right-click menu to open an app, show it in its folder
  or close it.
- **Control centre** (your picture in the bar, by hovering or clicking):
  Wi-Fi, what plays, brightness and volume, screen capture, mute, Bluetooth,
  settings, a timer, and lock, sleep, restart, shut down and sign out, with
  keyboard navigation. The bar itself only keeps the battery.
- **Volume and brightness sliders** on the right edge when the level changes
  or when you hover there. Brightness works on external monitors over DDC/CI.
- **Material You.** The whole shell is coloured from the wallpaper (or
  Windows' accent colour, or a colour you pick), in nine scheme variants,
  dark or light, and recolours when the wallpaper changes.
- **Settings app** styled after Caelestia's Nexus, in eight languages, with a
  live preview of the colours. Changes apply immediately; `shell.json` can
  also be edited by hand.
- **Scriptable CLI:** `norbanner shell drawers toggle launcher`, `norbanner shell scheme
  variant vibrant`, `norbanner shell wallpaper set <file>`… (see
  [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#ipc)).
- **Watchdog.** Restores the Windows taskbar and work area if the shell exits
  unexpectedly.

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for how the architecture works
and which Caelestia modules are done and planned.

### Custom Desktop

KromaShell can replace Windows' desktop with its own, drawn on the GPU just in
front of the wallpaper. Turn it on in Settings → *Desktop*.

- **Your icons, synced.** The Desktop folder's files and shortcuts with their
  real icons, starting from the layout Windows already had. Select several
  with a drag or Ctrl and move them together; the cells under the pointer
  glow as you drag.
- **Modern menus.** A custom right-click menu that still carries Windows' own
  commands (Open with, Send to, Git, Properties…), for one item or many.
- **Categories.** Optional boxes that sort the icons by kind (apps, folders,
  documents, images…) and can be moved and resized from their corner; or keep
  a free layout and sort by name or kind. Big boxes stop at the screen and
  scroll their rows with the wheel; each box's menu can lock it in place,
  make it roll up to its title until hovered, or pick its surface (glass,
  liquid, frosted, dark, solid, none).
- **Glass and colours from the screen.** With *Sample the screen for colours*
  on (Settings → Panels → Desktop), the glass lens and theme colours follow
  what is actually on screen—including Wallpaper Engine—and sampling pauses
  while a full-screen app is in front.
- **Widgets.** Clock (digital, analog, stacked), music (crystal, wave,
  vinyl, poster, pill, with shuffle, repeat and the cover's colours),
  lyrics, calendar, notes, system meters and your Claude Code usage (read
  locally from `~/.claude`, nothing is sent).
- **Synced lyrics.** Word-by-word lyrics that glide like Apple Music: each word
  fills with light as it is sung, the lines around blur, three dots breathe
  through pauses. Also in the island and six more styles (karaoke, pop, wave,
  neon, typewriter, lines).
- **Desktop editor.** Click *Edit desktop* and each widget gets an inspector:
  style, colour (the theme's or your own), background (glass, liquid glass,
  solid or none), 3D tilt shown live, font (picked from every installed
  family, with a live preview in Settings), parts to show, original size,
  remove.
- **Readable everywhere.** Widgets over the bare wallpaper pick light or dark
  text from what is behind them.
- **Desktop themes.** Seven presets in Settings (Minimal, Neon, Editorial,
  Zen, Retro, Cyber, Studio) that lay out and style the widgets in one click.
  Folders can take the theme's colours.
- **Settings.** A modern window with quick actions and a `Ctrl+K` search that
  jumps straight to any option, neon-frame controls (rhythm, width, height,
  beat expansion, brightness) and a dedicated Performance page.

---

## Screenshots

> *Note: The images below are currently kept as visual reference from the
> original Norbanner project and will be replaced with KromaShell captures.*

<table>
<tr>
<td width="50%" valign="top"><img src="assets/screenshots/launcher.jpg" alt="Launcher: pinned apps and categories"><br><sub>Launcher: pinned apps and categories</sub></td>
<td width="50%" valign="top"><img src="assets/screenshots/dashboard.jpg" alt="Dashboard: clock, calendar, resources and the song"><br><sub>Dashboard: clock, calendar, resources and the song</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="assets/screenshots/desktop-editor.jpg" alt="Desktop editor with the widget inspector"><br><sub>Desktop editor with the widget inspector</sub></td>
<td width="50%" valign="top"><img src="assets/screenshots/desktop-menu.jpg" alt="Desktop menu with Windows' own commands"><br><sub>Desktop menu with Windows' own commands</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="assets/screenshots/settings-style.png" alt="Settings: wallpaper and colours"><br><sub>Settings: wallpaper and colours</sub></td>
<td width="50%" valign="top"><img src="assets/screenshots/settings-desktop.png" alt="Settings: the desktop"><br><sub>Settings: the desktop</sub></td>
</tr>
</table>

---

## Build and Run

> **Requirements:** Windows 10 (version 1903 or later) or Windows 11 (64-bit),
> Rust with the MSVC toolchain, Visual Studio C++ Build Tools, Node.js, and pnpm.
>
> *Internal Cargo package and binary names currently retain `norbanner` from the
> upstream codebase.*

### Shell

```powershell
cargo run -p kromashell                 # run the shell
cargo run -p kromashell -- --restore    # restore the taskbar and work area manually
```

To test without hiding your Windows taskbar, point it at a temporary configuration:

```powershell
'{ "general": { "replaceTaskbar": false, "reserveSpace": false } }' > $env:TEMP\shell.json
$env:NORBANNER_CONFIG = "$env:TEMP\shell.json"; cargo run -p kromashell
```

### Settings App

```powershell
cd apps\settings
pnpm install
pnpm tauri dev
```

### Tests & Checks

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd apps\settings; pnpm test; pnpm build
```

---

## Project Layout

| Path | Purpose |
|---|---|
| `apps/shell` | The shell (`kromashell.exe`) |
| `apps/settings` | Tauri settings app (`kromashell-settings.exe`) |
| `crates/kromashell-core` | Platform-independent motion, geometry, distance field, search |
| `crates/kromashell-theme` | Material You colour schemes |
| `crates/kromashell-config` | `shell.json` schema and persistence |
| `crates/kromashell-shell` | Windows services |
| `assets/fonts` | Rubik, a Material Symbols Rounded subset (`scripts/subset-icons.py`) and Faith Collapsing |
| `assets/models` | U²-Net's light version, which finds the wallpaper's subject for the depth clock |

---

## Privacy

KromaShell collects no data and has no telemetry. It makes three optional
network request paths:

- **Update check:** Settings asks GitHub Releases for a newer version when it
  opens (turn it off in Settings → General → *Check for updates*).
- **Synced lyrics:** With the lyrics island on (off by default; the note button
  in the dashboard's media card), the playing song's title, artist, album and
  length are sent to [lrclib.net](https://lrclib.net) and to Better Lyrics'
  [Unison](https://betterlyrics.org) and
  [Better Lyrics API](https://github.com/better-lyrics/api) to find its
  synced lyrics, word by word when one of them has them.
- **Weather:** The weather panel makes an IP-based location request to `ipapi.co`
  and asks Open-Meteo for the current conditions and forecast. It runs while
  the dashboard (which shows the weather summary) or the bar's weather item
  (off by default) is open.

---

## Credits & Attribution

**KromaShell** is maintained as an independent project built upon the work of
earlier open-source projects:

- **[Norbanner](https://github.com/NobodyNot543/Norbanner)** (MIT): the
  Windows Rust shell codebase that KromaShell is based on.
- **[Muelle](https://github.com/crafter-station/Muelle)** by Crafter Station
  and contributors (MIT): the original Windows codebase Norbanner started from.
- **[Caelestia](https://github.com/caelestia-dots/shell)** by soramane and
  contributors: the design and UX inspiration.

Third-party assets and libraries:

- **Fonts:** [Rubik](https://fonts.google.com/specimen/Rubik) (OFL),
  [Material Symbols](https://fonts.google.com/icons) (Apache 2.0) and
  Faith Collapsing by nihilschiz (free, not for sale; its terms are in
  `assets/fonts/FaithCollapsing-READ-ME.txt`).
- **Colour science:** [material-colors](https://crates.io/crates/material-colors)
  (MIT/Apache 2.0).
- **Depth clock:** [U²-Net](https://github.com/xuebinqin/U-2-Net) (Apache 2.0),
  run locally on the computer.

---

## License

This project is licensed under the **[MIT License](LICENSE)**, preserving the
original copyright notices and license terms from Norbanner and Muelle.
