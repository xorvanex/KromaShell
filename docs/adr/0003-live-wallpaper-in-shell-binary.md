# ADR-0003: Keep `live_wallpaper.rs` in `apps/shell`

## Status
Accepted

## Date
2026-12-23

## Context
Phase 3 moved `bluetooth_watch.rs`, `media/mod.rs`, `media/lyrics.rs`, and `weather.rs` from `apps/shell/src/services/` into `crates/kromashell-shell/`. One file remained: `apps/shell/src/services/live_wallpaper.rs` (739 lines), which decodes animated GIF/video wallpapers via WIC and MediaFoundation.

## Decision
Keep `live_wallpaper.rs` inside `apps/shell` rather than moving it to `crates/kromashell-shell`.

## Alternatives Considered
- **Move `live_wallpaper.rs` into `kromashell-shell`:** rejected because it draws frames directly onto `crate::render::{Gpu, paint::Painter}` (Direct3D 11 / Direct2D). Moving it would pull GPU rendering types and dependencies into the OS service crate, inverting the layering.

## Consequences
- `crates/kromashell-shell` stays strictly free of Direct3D/Direct2D/DirectComposition.
- Documented as an explicit exception in `docs/CONVENTIONS.md`.
- Future improvement: optionally split pure decoding from GPU upload if headless reuse is ever needed.
