# ADR-0005: Manual CI and Tag-Triggered Signed Releases

## Status
Accepted

## Date
2026-12-23

## Context
Running full Windows Rust + Tauri + pnpm CI on every `git push` adds multi-minute wait times on minor/documentation commits. Meanwhile, releases must be reproducible, signed with Tauri minisign, Defender-scanned, and automatically delivered through `latest.json`.

## Decision
Configure `.github/workflows/ci.yml` as **manual only** (`workflow_dispatch`, plus `workflow_call` so `release.yml` always gates releases). Trigger `.github/workflows/release.yml` exclusively on version tags (`v*`) matching the workspace version (plus manual `workflow_dispatch` test builds without publishing). Follow SemVer (`1.1.x` patch, `1.x.0` minor, `x.0.0` major).

## Alternatives Considered
- **Run CI on every push to `main`:** rejected due to high turnaround friction during incremental refactors; developers run `cargo fmt --all --check` locally and invoke `gh workflow run ci.yml --ref <branch>` at phase boundaries.

## Consequences
- Zero wait time for small docs/commits while keeping full CI verification mandatory before every release tag.
- Follow-up hardening (Phase 4B): split `publish` into a separate least-privilege job, pin GitHub Actions to commit SHAs, fail closed when the signing key is missing, and publish `SHA256SUMS.txt`.
