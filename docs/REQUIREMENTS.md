# Requirements — KromaShell

Functional (RF) and non-functional (RNF) requirements baseline as of `v1.3.0`. Each item carries an ID, priority (`Must` / `Should` / `Could`), and verification anchor.

---

## Functional Requirements (RF)

| ID | Priority | Requirement | Verification / Location |
| --- | --- | --- | --- |
| RF-01 | Must | Render a continuous frame and vertical/edge bar per monitor containing workspaces, app icons, tray bubble, clock, status icons, and power menu. | `apps/shell/src/modules/bar/`, `screen.rs` |
| RF-02 | Must | Provide edge drawers (`dashboard`, `launcher`, `session`, `weather`, `osd`) merged smoothly into the frame via SDF + HLSL shaders. | `crates/kromashell-core/src/geometry/sdf.rs`, `apps/shell/src/modules/drawers/` |
| RF-03 | Must | Reserve exclusive work area per monitor so maximized windows stay inside the frame and clip cleanly to rounded corners. | `platform/exclusive.rs`, `windowing/appbar.rs`, `workarea.rs` |
| RF-04 | Must | Detect Start Menu shortcuts, Store/MSIX apps, and `shell:AppsFolder` changes via OS events without periodic polling. | `crates/kromashell-shell/src/programs/apps.rs` |
| RF-05 | Must | Provide popouts for Wi-Fi, Bluetooth (status + pairing + audio reconnect), battery, keyboard layout, per-app audio mixer, and update notices. | `apps/shell/src/modules/popouts/`, `hardware/` |
| RF-06 | Must | Support Material You palettes derived from the wallpaper, Windows accent, or custom HSV/hex roles (`primary`/`secondary`/`tertiary`/`surface`/`text`) across 9 variants and dark/light modes. | `crates/kromashell-theme/`, `apps/settings/src/components/ColourEditor.tsx` |
| RF-07 | Should | Provide an optional GPU-rendered custom desktop with synced icons, category boxes, folders with drag-and-drop undo, depth layer behind wallpaper subjects, themes, widgets (incl. Claude quota), and editor inspector. | `platform/desktop_layer.rs`, `app/{desk,depth}/`, `modules/desktop/` |
| RF-08 | Should | Support media transport controls (SMTC), optional synced lyrics (LRCLIB, Unison, Better Lyrics), and beat-reactive musical wallpaper/visualizer. | `crates/kromashell-shell/src/media/`, `modules/desktop/{music_wall,visualizer}.rs` |
| RF-09 | Should | Provide optional weather summary and 7-day forecast (configured city or automatic IP lookup). | `crates/kromashell-shell/src/integrations/weather.rs` |
| RF-10 | Should | Provide a crisp solid Tauri 2 + React 19 Settings app (no WebGL2 lens) with `Ctrl+K` search, live colour preview, Google Fonts installer, plugin manager, monitor picker, custom KromaShell About page (no upstream link), and atomic `shell.json` updates. | `apps/settings/` |
| RF-11 | Must | Deliver signed Windows x64 updates via GitHub Releases (`latest.json` + minisign signature verification + `SHA256SUMS.txt`). | `tauri.conf.json`, `.github/workflows/release.yml` |
| RF-12 | Must | Expose CLI IPC (`kromashell shell <command>`) and recovery flags (`--quit`, `--restore`, `--recover`, `--autostart on\|off`). | `apps/shell/src/main.rs`, `app/ipc.rs` |
| RF-13 | Should | Export and import portable `.kromashell` setups, themes, and single-screen templates with `<ks:...>` path placeholders, path-traversal guards, GitHub templates browsing, and restore history (up to 20 snapshots). | `apps/settings/src-tauri/src/{setups/,history.rs}`, `sections/ShareSection.tsx` |
| RF-14 | Should | Support independent picture, GIF, or video wallpapers per connected monitor. | `apps/shell/src/app/screen_walls.rs`, `apps/settings/src/lib/monitors.ts` |

---

## Non-Functional Requirements (RNF)

| ID | Category | Priority | Requirement | Current Gap / Target |
| --- | --- | --- | --- | --- |
| RNF-01 | Performance | Must | Event-driven main loop (`WaitMessage` when idle); zero unnecessary polling; `clippy::perf = "deny"`; GPU player sleep on live wallpapers. | Met (`main.rs`, `Cargo.toml`, `services/live_wallpaper.rs`). |
| RNF-02 | Reliability | Must | `panic = "abort"` paired with watchdog process (`runtime/guard.rs`) restoring Windows taskbar, Start menu, and work area on crash/hang/GPU reset. | Met; runbook documented in `ARCHITECTURE.md`. |
| RNF-03 | Safety | Must | Zero `unwrap()`/`expect()`/`panic!()` in production Rust; every `unsafe` block carries a `// SAFETY:` comment and bounds checks. | Met (**0** production panics/unwraps/expects; **100%** `// SAFETY:` coverage across production `unsafe {}`). |
| RNF-04 | Security | Must | No committed secrets; signed releases only (`contents: write` isolated, SHA-pinned actions); streaming SHA-256 plugin downloads; sanitized IPC/paths/logs/ZIP entries. | Met in static audit; live `cargo audit`/`cargo deny` pending. |
| RNF-05 | Privacy | Must | Zero telemetry. All external network destinations documented in READMEs and limited to optional/user-triggered features. | Destinations: GitHub Releases/templates/plugins, LRCLIB/Unison/Better Lyrics, `ipapi.co`/`ipinfo.io`/Open-Meteo, Google Fonts. |
| RNF-06 | Compatibility | Must | Windows 10 (1903+) & Windows 11 (x64), multi-monitor layouts, and Per-Monitor DPI v2 scaling. | Met (`main.rs`, `lib/monitors.ts`). |
| RNF-07 | Maintainability | Should | Modular domain folders (<800 lines soft ceiling), SemVer (`CONVENTIONS.md`), zero silent breaking config changes (`migrate.rs`). | 23 `.rs` files remain >800 lines (top: `screen/preview.rs` 1,631L); tracked in `ROADMAP.md`. |
| RNF-08 | Accessibility | Should | Keyboard navigation, semantic ARIA labels, reduced-motion support, and WCAG 2.2 AA contrast in dark/light/liquid glass themes. | ESLint 9 (`jsx-a11y`) + RTL logical CSS enforced; ongoing polish tracked in `ROADMAP.md`. |
| RNF-09 | Localization | Should | Bilingual docs (`EN`/`ES`); default `Language::System`; Settings UI in 8 locales (444 keys each); Shell UI in 4 locales (`en`, `es`, `fr`, `pt`, fallback EN). | Met; some newer Wave 5 strings in `ar`/`bn`/`hi`/`zh` use EN fallback until native translation. |
| RNF-10 | Testability | Must | Core/config/theme crates stay Windows-free; workspace checks run via `ci.yml` (`fmt`, `clippy -D warnings`, `cargo test`, `pnpm lint/test/build`). | **478 Rust tests + 14 JS tests** passing in CI (`52145040538`). |
