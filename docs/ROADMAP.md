# Roadmap

Post-architecture milestones and shipped engineering baselines. See [AUDIT_SUMMARY.md](AUDIT_SUMMARY.md) for the consolidated audit progression (`34e11e5` → `v1.1.1` → `v1.2.0` → `v1.3.0`).

## Completed — `v1.1.1`, `v1.2.0`, and `v1.3.0`
- **Phase 4B (`v1.1.1`)**: hardened `release.yml` (least-privilege `publish`, SHA-pinned actions, mandatory signatures, `SHA256SUMS.txt`), fixed `unsafe` bounds/null checks, hardened `plugins.rs`/`ipc.rs`/`log.rs`/`fonts.rs`, atomic `reset_config`, save-queue rollback/flush, `.webp` logo preview, `ErrorBoundary`, and dynamic `apps/shell/build.rs`.
- **Phase 4C Foundation (`v1.2.0`)**: shared WinHTTP (`http.rs`), `ComApartment` RAII, unified `write_atomic`, relocated `platform/desktop_layer.rs` & `modules/overlays/start_play.rs`, removed WebGL2 lens for solid crisp Settings, live wallpaper sleep (`MFShutdown` RAII), ESLint 9 + strict TS (`noUncheckedIndexedAccess`), CSS RTL logical properties, 100% `// SAFETY:` coverage, and `scripts/check.ps1`.
- **Upstream sync & product base (`v1.3.0`)**: full integration of upstream `v0.2.9` → `v0.2.40` (modular `setups/`, `history.rs`, multi-screen wallpapers, depth layer, musical wallpaper/visualizer, HSV `ColourEditor`, Claude quota, `BarMonitors`, `Win+number` mode), refreshed `AboutSection` without upstream link, 8 synced Settings locales (444 keys each), and compatibility shim cleanup.

## Next — KromaShell Own Features & Maintenance
- Run live Windows smoke test pass on newly ported `v1.3.0` features (depth layer, musical wallpaper, `.kromashell` export/import, multi-monitor wallpapers) and fix any discovered bugs.
- Add live dependency scanning (`cargo audit` / `cargo deny` / `pnpm audit --prod`) and update GitHub Actions ahead of Node.js 20 deprecation.
- Translate EN-fallback Wave 5 strings in `ar`/`bn`/`hi`/`zh` and expand Shell UI locales beyond `en`/`es`/`fr`/`pt` if needed.
- Expand unit tests for `app/handlers/*` and `apps/settings`, and optionally split remaining >1,000-line `.rs` files (`screen/preview.rs`, `screen/perf.rs`, `media/lyrics.rs`, `programs/launcher.rs`, `overlays/start_play.rs`, `handlers/{render,events}.rs`, `media/mod.rs`, `live_wallpaper.rs`).
- Begin KromaShell-specific UX, theme, notification center, and lock screen features on top of the clean architecture.
