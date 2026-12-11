# Changelog

## Phase 4 (2026-12-09)
- Added `crates/astra-platform` with `Platform` trait, `PlatformError`, `WindowInfo`, `UnsupportedPlatform`, `FakePlatform` (`fake` feature / `cfg(test)`), and `detect()`.
- Added Platform-backed tools in `crates/astra-tools` (`app.open`, `app.close`, `window.list`, `workspace.switch`, `volume.set`, `screenshot.take`) registered via `Registry::with_platform` / `Registry::with_builtins()`.
- Added token-based `Router` in `crates/astra-core/src/router.rs` loading `config/rules.toml` and `config/aliases.toml` with built-in default fallbacks.
- Added `astra ask "<text>" [--dry-run]` and hidden `astra bench-route` to `apps/astra-cli`.
- Added the 9 router & platform-tool tests (`a..i`) and recorded `bench-route` (`2.196` µs/route) and `astra doctor` footprint in `docs/TESTING.md`.

## Phase 2 (2026-12-09)
- Added `crates/astra-permissions` (`RiskLevel`, canonical SHA-256 `Action::hash()`, `ApprovalProvider` with `ApproveTyped` for Critical, single-use fail-closed `Policy`, `EmergencyStop` + `CancelToken`, and append-only JSONL `AuditLog` with key redaction and 512-char truncation).
- Added `crates/astra-tools` (`ToolSpec`, `Tool` trait, `Trust` / `Untrusted<T>`, lazy `Registry`, fixed-pipeline `Executor` with worker-thread `recv_timeout`, and built-in `system.info` tool).
- Added `astra tools list` and `astra run <tool> --args '<json>'` with stdin `ApprovalProvider` and Ctrl-C emergency stop to `apps/astra-cli`.
- Added 9 executor/permission/audit unit tests and verified `cargo test`, `cargo clippy -- -D warnings`, `cargo fmt --check`, and `astra doctor` footprint.

## Phase 1 (2026-12-09)
- Initialized Cargo workspace (`crates/astra-core`, `apps/astra-cli`) with size- and speed-optimized release profile (`lto = "thin"`, `codegen-units = 1`, `strip = true`, `opt-level = 3`).
- Implemented `astra-core::config` (`config/astra.toml` loading with safe defaults and no panic on missing file).
- Implemented `astra-core::logging` (`tracing` stderr-only subscriber configured via `ASTRA_LOG` or config).
- Implemented `astra-core::capabilities` with serializable `Capabilities` and pure env/`PATH` injection for OS, CPU, RAM, Wayland/Hyprland session variables, and `hyprctl`, `wtype`, `ydotool`, `grim`, `slurp`, `wpctl`.
- Implemented `astra-cli` (`astra doctor` and `astra doctor --json`, exiting `0` when tools are missing).
- Added `scripts/measure.sh` for 20-run release wall-time and `/usr/bin/time -v` peak RSS benchmarking on Linux.
