# Astra – Handoff

## Current Status
- **Phase**: 4 — **Complete** (all 28 tests, `cargo clippy -- -D warnings`, `cargo fmt --check`, `bench-route`, and `astra doctor` Windows release measurement pass).
- **Last updated**: 2026-12-09

## Key Files
- `Cargo.toml` — Workspace (`crates/astra-core`, `crates/astra-platform`, `crates/astra-permissions`, `crates/astra-tools`, `apps/astra-cli`).
- `crates/astra-platform/src/lib.rs` — `Platform` trait (`Send + Sync`), `WindowInfo`, `PlatformError`, `UnsupportedPlatform`, `FakePlatform` (`fake` feature / `cfg(test)`), `detect()`.
- `crates/astra-tools/src/platform_tools.rs` — `app.open`, `app.close`, `window.list`, `workspace.switch`, `volume.set`, `screenshot.take` backed by `Arc<dyn Platform>`.
- `crates/astra-core/src/router.rs` — Token-based `Router` (`RouteResult::{Matched, Ambiguous, NoMatch}`) with normalization, filler/synonym handling, and alias resolution.
- `config/rules.toml` & `config/aliases.toml` — Externalized routing rules and app aliases.
- `apps/astra-cli/src/main.rs` — `astra ask "<text>" [--dry-run]` and hidden `astra bench-route`.
- `docs/DECISIONS.md` & `docs/TESTING.md` — Decisions D001–D011 and real test/benchmark results.

## Decisions Made
- **Router proposes only**: `Router` never executes tools or touches permissions; input must be user text only.
- **Rules in TOML**: Rules (`config/rules.toml`) and aliases (`config/aliases.toml`) use token templates (no regex crate) and fall back to built-in defaults on missing/invalid files.
- **Ambiguity never guessed**: Conflicting tool matches return `RouteResult::Ambiguous`.
- **Platform trait ownership**: `crates/astra-platform` owns `Platform` and `detect()`, keeping `astra-tools` OS-agnostic.

## Exact Next Task
- **Phase 3: the Linux/Hyprland adapter on the Arch machine, implementing the `Platform` trait in `crates/astra-platform`** (and running `./scripts/measure.sh` on Arch + Hyprland).
