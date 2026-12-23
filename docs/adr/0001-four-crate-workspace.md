# ADR-0001: Keep a Four-Crate Workspace

## Status
Accepted

## Date
2026-12-23

## Context
KromaShell spans ~78k LOC across pure domain logic, Material You theming, configuration persistence, Windows/network integrations, a Direct3D/Direct2D shell binary, and a Tauri Settings app. During refactoring, we evaluated splitting `kromashell-shell` and `apps/shell` into many small crates versus organizing them into domain folders inside the existing crates.

## Decision
Keep the four library crates (`kromashell-core`, `kromashell-theme`, `kromashell-config`, `kromashell-shell`) plus the two apps (`apps/shell`, `apps/settings/src-tauri`). Enforce modularity with domain folders (`windowing/`, `programs/`, `hardware/`, `media/`, `os/`, `desktop/`, `integrations/`) and keep `core`/`theme`/`config` free of `windows` dependencies.

## Alternatives Considered
- **10+ micro-crates:** rejected because it multiplies `Cargo.toml` feature duplication, increases full rebuild friction across `windows` crate features, and adds ceremony for a single-maintainer project.
- **Single flat crate:** rejected because it removes compile-time isolation between portable logic (`core`/`config`/`theme`) and Win32 code.

## Consequences
- `core`, `theme`, and `config` remain testable without Windows APIs.
- Fast navigation through domain folders while keeping workspace compilation straightforward.
- `kromashell-shell` may depend downward on `kromashell-core` (as introduced for `media/lyrics.rs`), but never on `kromashell-config`.
