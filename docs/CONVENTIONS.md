# Engineering Conventions

Rules that keep KromaShell readable, modular, and safe to change as it grows.

## 1. Where code belongs

| Kind of code | Location | Windows APIs? |
| --- | --- | --- |
| Pure math, layout, animation, search, parsing | `crates/kromashell-core` | No |
| Material You palette & theme generation | `crates/kromashell-theme` | No |
| `shell.json` schema, defaults, migration, locked atomic I/O | `crates/kromashell-config` | No |
| OS services, windowing, hardware, desktop items, integrations | `crates/kromashell-shell` | Yes |
| Shell event loop, Direct3D/D2D renderer, immediate-mode UI | `apps/shell` | Yes |
| Settings UI (React/TS) & Tauri commands | `apps/settings` | Backend only |

- Do not add `windows` dependencies to `kromashell-core`, `kromashell-theme`, or `kromashell-config`.
- New OS/network services belong in `crates/kromashell-shell`, not in `apps/shell` (exception: `apps/shell/src/services/live_wallpaper.rs`, which renders video/GIF frames directly onto the D3D11/D2D `Gpu` and `Painter`).

## 2. Module & file discipline

- Keep files focused on one responsibility. Aim for **< 800 lines** per module; split when a file mixes unrelated domains or becomes hard to navigate.
- Prefer **domain folders with `mod.rs`** and explicit `pub use` re-exports when refactoring existing modules so call sites migrate incrementally without churn.
- Avoid reusing identical module names across crates unless their role is unambiguous; use `crate::modules::...` instead of fragile cross-folder `super::` imports.
- Never hardcode a module path in tests (for example `--exact foo::tests::bar`); derive it from `module_path!()` so moving files never breaks tests.

## 3. Quality bar & lints

Workspace lints in `Cargo.toml` are mandatory:
- `clippy::perf = "deny"`
- `unwrap_used = "warn"`
- `expect_used = "warn"`

Rules:
- Fix warnings at the root cause. Do not add `#[allow(...)]` or disable checks to turn CI green.
- Every `unsafe` block carries a concise `// SAFETY:` comment stating the invariant being upheld.
- Pure refactors (moving/splitting files) change **structure only**, never behavior.

## 4. Git workflow & releases

- Use short-lived branches (`refactor/...`, `feat/...`, `fix/...`) for multi-file changes or parallel work.
- Atomic commits with Conventional Commits (`feat:`, `fix:`, `refactor:`, `docs:`, `chore:`, `style:`).
- `.github/workflows/ci.yml` is **manual only** (`workflow_dispatch`, plus `workflow_call` for `release.yml`). Run `cargo fmt --all --check` locally before committing, and trigger `gh workflow run ci.yml --ref <branch>` at the end of a refactor phase or before merging big changes.
- `.github/workflows/release.yml` runs on version tags (`v*`) matching `Cargo.toml` (and supports manual `workflow_dispatch` test builds without publishing). Update `apps/settings/package.json`, `apps/shell/build.rs`, and add a bilingual `## [x.y.z]` section in `CHANGELOG.md` before tagging.
- Follow **SemVer (`MAJOR.MINOR.PATCH`)** based on change size:
  - **Patch (`1.1.x`):** small fixes, minor tweaks, stability/internal improvements, or published refactors with no new user-facing features.
  - **Minor (`1.x.0`):** new features or medium improvements compatible with existing config/plugins.
  - **Major (`x.0.0`):** large architectural shifts or breaking changes to config/plugins/compatibility.
  - Pure structural refactors do not require a release on their own; bump when delivering user-visible fixes or features.
- Do not modify `LICENSE` (required MIT notice) and never commit signing keys (`~/.tauri/*.key`).

## 5. Branding & paths

- User data: `%APPDATA%\KromaShell` (override with `KROMASHELL_CONFIG`).
- Local cache/state/logs: `%LOCALAPPDATA%\KromaShell` (`kromashell.log`).
- Registry: `HKCU\Software\KromaShell`.
- Autostart task: `KromaShell (<SID>)`.
- Updater endpoint: `https://github.com/xorvanex/KromaShell/releases/latest/download/latest.json`.
