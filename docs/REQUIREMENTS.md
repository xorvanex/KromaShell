# Requirements — KromaShell

Functional (RF) and non-functional (RNF) requirements baseline as of `v1.1.0` (`main` @ `6ad65c5`). Each item carries an ID, priority (`Must` / `Should` / `Could`), and verification anchor.

---

## Functional Requirements (RF)

| ID | Priority | Requirement | Verification / Location |
| --- | --- | --- | --- |
| RF-01 | Must | Render a continuous frame and vertical/edge bar per monitor containing workspaces, app icons, tray bubble, clock, status icons, and power menu. | `apps/shell/src/modules/bar/`, `screen.rs` |
| RF-02 | Must | Provide edge drawers (`dashboard`, `launcher`, `session`, `weather`, `osd`) merged smoothly into the frame via SDF + HLSL shaders. | `crates/kromashell-core/src/geometry/sdf.rs`, `apps/shell/src/modules/drawers/` |
| RF-03 | Must | Reserve exclusive work area per monitor so maximized windows stay inside the frame and clip cleanly to rounded corners. | `platform/exclusive.rs`, `windowing/appbar.rs`, `workarea.rs` |
| RF-04 | Must | Detect Start Menu shortcuts, Store/MSIX apps, and `shell:AppsFolder` changes via OS events without periodic polling. | `crates/kromashell-shell/src/programs/apps.rs` |
| RF-05 | Must | Provide popouts for Wi-Fi, Bluetooth (status + pairing + audio reconnect), battery, keyboard layout, per-app audio mixer, and update notices. | `apps/shell/src/modules/popouts/`, `hardware/` |
| RF-06 | Must | Support Material You palettes derived from the wallpaper, Windows accent, or custom seed across 9 variants and dark/light modes. | `crates/kromashell-theme/`, `apps/shell/src/app/wallpaper.rs` |
| RF-07 | Should | Provide an optional GPU-rendered custom desktop with synced icons, category boxes, folders with drag-and-drop undo, themes, widgets, and editor inspector. | `platform/desktop_layer.rs`, `app/desk/`, `modules/desktop/` |
| RF-08 | Should | Support media transport controls (SMTC) and optional synced lyrics (LRCLIB, Unison, Better Lyrics) with local choice persistence. | `crates/kromashell-shell/src/media/` |
| RF-09 | Should | Provide optional weather summary and 7-day forecast (configured city or automatic IP lookup). | `crates/kromashell-shell/src/integrations/weather.rs` |
| RF-10 | Should | Provide a Tauri 2 + React 19 Settings app with `Ctrl+K` search, live colour preview, Google Fonts installer, plugin manager, and atomic `shell.json` updates. | `apps/settings/` |
| RF-11 | Must | Deliver signed Windows x64 updates via GitHub Releases (`latest.json` + minisign signature verification). | `tauri.conf.json`, `.github/workflows/release.yml` |
| RF-12 | Must | Expose CLI IPC (`kromashell shell <command>`) and recovery flags (`--quit`, `--restore`, `--recover`, `--autostart on\|off`). | `apps/shell/src/main.rs`, `app/ipc.rs` |

---

## Non-Functional Requirements (RNF)

| ID | Category | Priority | Requirement | Current Gap / Target |
| --- | --- | --- | --- | --- |
| RNF-01 | Performance | Must | Event-driven main loop (`WaitMessage` when idle); zero unnecessary polling; `clippy::perf = "deny"`. | Met (`main.rs`, `Cargo.toml`). |
| RNF-02 | Reliability | Must | `panic = "abort"` paired with watchdog process (`runtime/guard.rs`) restoring Windows taskbar and work area on crash/hang/GPU reset. | Met; runbook added in `ARCHITECTURE.md`. |
| RNF-03 | Safety | Must | Zero `unwrap()`/`expect()`/`panic!()` in production Rust; every `unsafe` block carries a `// SAFETY:` comment and bounds checks. | Zero panics met; 57 `unsafe {}` blocks + 4 bounds/null bugs tracked in Phase 4B/4C. |
| RNF-04 | Security | Must | No committed secrets; signed releases only; mandatory integrity checks for downloaded plugins; sanitized IPC/paths/logs. | Tracked in Phase 4B (`release.yml`, `plugins.rs`, `tray_host.rs`, `ipc.rs`, `log.rs`). |
| RNF-05 | Privacy | Must | Zero telemetry. All external network destinations documented in READMEs and limited to optional/user-triggered features. | Destinations: GitHub Releases (updates), LRCLIB / Unison / Better Lyrics (lyrics), `ipapi.co` / `ipinfo.io` / Open-Meteo (weather), Google Fonts, GitHub (plugins). |
| RNF-06 | Compatibility | Must | Windows 10 (1903+) & Windows 11 (x64), multi-monitor layouts, and Per-Monitor DPI v2 scaling. | Met (`main.rs`). |
| RNF-07 | Maintainability | Should | Modular domain folders (<800 lines soft ceiling), SemVer (`CONVENTIONS.md`), zero silent breaking config changes (`migrate.rs`). | 18 `.rs` files remain >800 lines (tracked in Phase 4C). |
| RNF-08 | Accessibility | Should | Keyboard navigation, semantic ARIA labels, reduced-motion support, and WCAG 2.2 AA contrast in dark/light/liquid glass themes. | Gaps tracked in Phase 4B/4C (`apps/settings`). |
| RNF-09 | Localization | Should | Bilingual docs (`EN`/`ES`); Settings UI in 8 locales (`ar`, `bn`, `en`, `es`, `fr`, `hi`, `pt`, `zh`); Shell UI in 4 locales (`en`, `es`, `fr`, `pt`, fallback EN). | RTL (`ar`) & stale locale strings tracked in Phase 4B/4C. |
| RNF-10 | Testability | Must | Core/config/theme crates stay Windows-free; workspace checks run via `ci.yml` (`fmt`, `clippy -D warnings`, `cargo test`, `pnpm test/build`). | Add tests for `ipc.rs`, `handlers/`, `settings` flows (Phase 4B/4C). |
