# Astra – Tasks

## Phase 1
- [x] Cargo workspace (`edition = "2021"`, `crates/astra-core`, `apps/astra-cli`, release profile `lto = "thin"`, `codegen-units = 1`, `strip = true`, `opt-level = 3`)
- [x] `astra-core::config` (loads `config/astra.toml` if present, else defaults; no panics on missing file)
- [x] `astra-core::logging` (`tracing` stderr-only init from config or `ASTRA_LOG`)
- [x] `astra-core::capabilities` (`Capabilities` struct + pure injected env/PATH detection for OS, CPU, RAM, session env vars, and `hyprctl`, `wtype`, `ydotool`, `grim`, `slurp`, `wpctl`)
- [x] `apps/astra-cli` (`astra doctor` and `astra doctor --json`, exits 0 when tools are missing)
- [x] Unit tests for capability detection and config defaults
- [x] `scripts/measure.sh`

## Phase 2
- [x] `crates/astra-permissions` (`RiskLevel`, `Action::hash`, `ApprovalProvider`, `Policy`, `EmergencyStop`/`CancelToken`, `AuditLog` with redaction & truncation)
- [x] `crates/astra-tools` (`ToolSpec`, `Tool`, `Trust`/`Untrusted<T>`, `Registry`, `Executor`, built-in `system.info`)
- [x] `apps/astra-cli` (`astra tools list`, `astra run <tool> --args '<json>'`, stdin approval provider, Ctrl-C e-stop)
- [x] All 9 required executor/permission/audit unit tests
- [x] `cargo test`, `cargo clippy -- -D warnings`, `cargo fmt --check`, and `astra doctor` Windows release measurement

## Phase 3 (Next)
- [ ] Linux/Hyprland adapter in `crates/astra-platform` implementing `Platform` (must be built and tested on the Arch machine)

## Phase 4
- [x] `crates/astra-platform` (`Platform` trait, `WindowInfo`, `PlatformError`, `UnsupportedPlatform`, `FakePlatform`, `detect()`)
- [x] Platform-backed tools in `astra-tools` (`app.open`, `app.close`, `window.list`, `workspace.switch`, `volume.set`, `screenshot.take`)
- [x] `crates/astra-core/src/router.rs` + `config/rules.toml` + `config/aliases.toml`
- [x] `astra ask "<text>" [--dry-run]` and hidden `astra bench-route` in `apps/astra-cli`
- [x] 9 new tests (`a..i`), `cargo test`, `cargo clippy -- -D warnings`, `cargo fmt --check`, `bench-route`, and `astra doctor` footprint measurement
