# ADR-0002: Use `panic = "abort"` Paired with a Watchdog Process

## Status
Accepted

## Date
2026-12-23

## Context
KromaShell hides the native Windows taskbar and reserves exclusive work area on every monitor. If the shell hangs or crashes, leaving the user without a taskbar is unacceptable. At the same time, enabling stack unwinding increases release binary size and complexity.

## Decision
Compile release binaries with `panic = "abort"` (`Cargo.toml`) and rely on an external watchdog process (`kromashell --guard <pid>`, `apps/shell/src/runtime/guard.rs`) that restores the saved taskbar visibility and work area if the shell exits unexpectedly or freezes, and restarts the shell on crashes or GPU driver resets. Enforce zero `unwrap()`/`expect()`/`panic!()` in production Rust via workspace lints.

## Alternatives Considered
- **`panic = "unwind"` with catch-unwind around every frame:** rejected because Win32 `wndproc` boundaries are already `extern "system"` (cannot safely unwind across FFI) and partial UI state after a panic is unsafe to keep running.

## Consequences
- Release binaries stay small and fail fast cleanly; users always recover their taskbar via the watchdog or `kromashell --restore`.
- Every unchecked bounds/OOM bug terminates immediately without running `Drop` handlers, making bounds checks in `unsafe` code and streaming downloads (Phase 4B) essential.
