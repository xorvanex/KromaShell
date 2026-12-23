# ADR-0004: Bundle `u2netp.onnx` Locally in `assets/models/`

## Status
Accepted

## Date
2026-12-23

## Context
The depth clock feature isolates the wallpaper's foreground subject locally on CPU using the lightweight U²-Net model (`u2netp.onnx`, ~4.46 MB). We needed either to bundle it in the repository or download it at runtime.

## Decision
Keep `assets/models/u2netp.onnx` embedded directly in the repository (single stable 4.46 MB file) and executed strictly offline in pure Rust (`crates/kromashell-shell/src/desktop/subject/net.rs`). Do not commit additional large ML models to Git.

## Alternatives Considered
- **Download on first use:** rejected because it introduces a runtime network dependency, offline failure modes, and extra supply-chain integrity management for a small static asset.
- **Git LFS:** rejected as unnecessary operational overhead for a single 4.46 MB binary that rarely changes.

## Consequences
- Depth clock works fully offline with zero telemetry or model downloads.
- Adds ~4.46 MB to repository size and binary size.
- Model input/dimension checks must be hardened against malformed values (tracked in Phase 4B).
