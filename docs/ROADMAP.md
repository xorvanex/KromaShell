# Roadmap

Post-architecture milestones after completing Phases 0–4A (modularization, OS/service boundaries, ADRs, and requirements baseline).

## Short-term — Phase 4B (`v1.1.1` patch)
- Harden `.github/workflows/release.yml` and `scripts/build-installer.ps1` (fail closed when unsigned, split least-privilege `publish` job, SHA-pin actions, `SHA256SUMS.txt`).
- Align `apps/shell/build.rs` Win32 manifest version and set `allowDowngrades: false`.
- Fix `unsafe` bounds/null checks (`clipboard_text`, `tray_host.rs`, `blob.rs`, `dragdrop.rs`) and protect `plugins/` in `hooks.nsh` during uninstall.
- Harden `plugins.rs` (streaming SHA-256 download, URL/filename sanitization), `ipc.rs` (reject UNC paths), `log.rs` (CR/LF sanitization), and `fonts.rs` (`Mutex` outside HTTPS).
- Fix `apps/settings` critical bugs (`reset_config`, save-queue rollback/flush, `lens.ts` WebGL cleanup, async IPC guards, `.webp` logo preview, `lang`/`dir`, Error Boundary, `kbLayout` key).
- Fix `Cargo.toml:31` mojibake and replace `NobodyNot543/WinRaptor` suggestion in `PluginsSection.tsx`.

## Mid-term — Product Customization (`v1.2.0` minor)
- Redesign **About** modal with richer KromaShell build, architecture, and updater details (no upstream source link).
- Evaluate Spanish default language option and polish Spanish UX copy across Shell and Settings.
- Expand Shell UI locales beyond `en`/`es`/`fr`/`pt` if needed to match Settings' 8 locales.
- Custom visual themes, widget refinements, and user-driven personalization.

## Completed — Phase 4C Foundation (`refactor/phase-4c-foundation`)
- Shared `crates/kromashell-shell/src/integrations/http.rs` (unified WinHTTP between `google_fonts.rs`, `plugins.rs`, `media/lyrics.rs`, and `weather.rs`).
- Relocated `data/desktop.rs` → `platform/desktop_layer.rs` and `modules/editor/overlay.rs` → `modules/overlays/start_play.rs`.
- Unified atomic writes via `kromashell_config::write_atomic` across `store.rs`, `notes.rs`, and `shelf.rs` (with BOM stripping in `shelf.rs`).
- Shared `kromashell_shell::os::com::ComApartment` RAII guard across Shell and Settings workers.
- Added `// SAFETY:` comments to all remaining production `unsafe {}` blocks (`Total missing: 0`).
- Added `scripts/check.ps1`, cleaned `UpdateBanner.tsx` (`Texts`) and dead `page::before` CSS rule, and added unit tests for `ipc.rs`, `is_release_page`, and `write_atomic`.

## Ongoing — Optional Backlog
- Add ESLint 9 (`react-hooks` + `jsx-a11y`), `noUncheckedIndexedAccess`, and expanded unit tests for `app/handlers/` and `apps/settings`.
- Bounded channels in `workers.rs`, `GetSystemDirectoryW` for system binaries, and WCAG/RTL CSS logical properties + locale updates (`ar`/`bn`/`hi`/`zh`/`fr`/`pt`).
- Optional splits for remaining >1,000-line files (`screen.rs`, `bar/mod.rs`, `lifecycle.rs`, `tracker.rs`, `desk_icons.rs`, `dashboard.rs`).
