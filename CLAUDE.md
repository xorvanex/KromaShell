# KromaShell — Agent & Developer Guide

Windows 10/11 desktop shell written in Rust (Direct3D 11, Direct2D, DirectWrite, DirectComposition) with a Tauri 2 + React 19 + TypeScript Settings app.

## Tech Stack
- **Shell:** Rust (Edition 2024, `windows` 0.62), Direct3D 11 / Direct2D / HLSL (`blob.hlsl`, `gel.hlsl`)
- **Settings:** Tauri 2, React 19, TypeScript 5, Vite 7, pnpm 11
- **Config / Theme:** `serde` + `serde_json`, `material-colors`
- **Installer / Updates:** NSIS + Tauri updater (minisign)

## Project Structure
- `crates/kromashell-core/` — Pure math, SDF, animations, fuzzy search, lyrics parser (no Windows)
- `crates/kromashell-theme/` — Material You palette generator (no Windows)
- `crates/kromashell-config/` — `shell.json` schema, defaults, migrations, atomic locked store (no Windows)
- `crates/kromashell-shell/` — Windows/network services (`windowing/`, `programs/`, `hardware/`, `media/`, `os/`, `desktop/`, `integrations/`)
- `apps/shell/` — `kromashell.exe` (`app/`, `screen.rs` + `screen/`, `runtime/`, `platform/`, `services/live_wallpaper.rs`, `data/`, `render/`, `ui/`, `modules/`)
- `apps/settings/` — `kromashell-settings.exe` (`src/{sections,components,lib,styles,i18n}/`, `src-tauri/`)
- `docs/` — `ARCHITECTURE.md`, `CONVENTIONS.md`, `REQUIREMENTS.md`, `ROADMAP.md`, `adr/`

## Commands
- Format check: `cargo fmt --all --check`
- Lint: `cargo clippy --workspace --all-targets -- -D warnings`
- Rust tests: `cargo test --workspace`
- Settings tests & build: `cd apps/settings && pnpm test && pnpm build`
- Safe shell run: `$env:KROMASHELL_CONFIG = "$env:TEMP\shell.json"; cargo run -p kromashell`
- Recovery: `kromashell --restore` | `kromashell --recover`
- Manual CI (GitHub Actions): `gh workflow run ci.yml --ref <branch>`

## Key Conventions
- **Never** add `windows` deps to `kromashell-core`, `kromashell-theme`, or `kromashell-config`.
- Workspace lints: `clippy::perf = "deny"`, `unwrap_used = "warn"`, `expect_used = "warn"`. Do not add `#[allow(...)]`.
- Every `unsafe` block needs a `// SAFETY:` comment. `panic = "abort"` is enabled in release (watchdog restores taskbar).
- Commits follow Conventional Commits (`feat:`, `fix:`, `refactor:`, `docs:`, `chore:`).
- Releases follow SemVer (`1.1.x` patch, `1.x.0` minor, `x.0.0` major); update `Cargo.toml`, `apps/settings/package.json`, `apps/shell/build.rs`, and `CHANGELOG.md` (EN/ES).
- Never modify `LICENSE` or commit `~/.tauri/*.key`.

## Key Docs
- Architecture & IPC: `docs/ARCHITECTURE.md`
- Rules & SemVer: `docs/CONVENTIONS.md`
- Requirements (RF/RNF): `docs/REQUIREMENTS.md`
- Decisions (ADRs): `docs/adr/`
