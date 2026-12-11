# Astra – Architecture & Design Decisions

## D001: Workspace Layout
- **Decision**: Use a Cargo workspace with `crates/astra-core` (library) and `crates/astra-cli` (binary).
- **Rationale**: Keeps core logic decoupled from CLI/UI so a future Tauri frontend can embed `astra-core` directly without IPC overhead.

## D002: Minimal Dependencies for Low Footprint
- **Decision**: Keep `astra-core` dependencies minimal (`serde`, `toml`, `tracing`, `tracing-subscriber`, `sysinfo`, `thiserror`). Resolve config paths directly via standard environment variables (`XDG_CONFIG_HOME`/`HOME` on Unix, `APPDATA` on Windows) instead of adding an extra path-resolution crate.
- **Rationale**: Target hardware is i3-1215U with 8GB RAM; minimizing crate count reduces binary size, compile time, and memory overhead.

## D003: Capability Detection Without Assumptions
- **Decision**: `astra-core::system` probes `PATH` for external binaries (`hyprctl`, `wtype`, `grim`, `wpctl`) using `which`-style lookup in Rust (`std::env::var_os("PATH")`) rather than spawning shells.
- **Rationale**: Avoids shell invocation overhead, works cross-platform, and keeps `astra doctor` fast and deterministic.

## D004: Sync-Only Execution (No Async Runtime)
- **Decision**: No `tokio` or async runtime in `astra-core`, `astra-permissions`, `astra-tools`, or `astra-cli`. Tool execution uses `std::thread::spawn` + `std::sync::mpsc::channel` with `recv_timeout`.
- **Rationale**: Keeps binary size, compile time, and idle RAM minimal on i3-1215U / 8 GB hardware.

## D005: Single-Use Approvals Bound to Canonical Action Hash
- **Decision**: Approvals are never cached. Every Level 3/4 (or Level 2 if configured) action computes a canonical SHA-256 over `{"tool", "args"}` (using `serde_json` `BTreeMap` ordering without `preserve_order`) and requires a fresh `ApprovalProvider::request` call. Level 4 (`Critical`) requires `Decision::ApproveTyped` matching the exact tool name.
- **Rationale**: Prevents stale or cross-argument authorization reuse.

## D006: Fail-Closed Permission Policy
- **Decision**: Any provider error, panic (`catch_unwind`), or unrecognized/mismatched decision resolves to `PolicyDecision::Denied`.
- **Rationale**: A broken approval path must never grant permission.

## D007: Cooperative Timeout via CancelToken
- **Decision**: On `recv_timeout(spec.timeout)`, `Executor` sets the run's `CancelToken` (`Arc<AtomicBool>`) and returns `RunOutcome::TimedOut` rather than force-killing threads.
- **Rationale**: Safe in Rust without leaking OS handles or corrupting shared state; tools poll `CancelToken::is_cancelled()`.

## D008: Router Proposes Only
- **Decision**: `astra-core::router::Router` only normalizes user text and proposes `(tool, args, confidence, rule)` via `RouteResult`; it never executes tools or touches `astra-permissions`. Router input must be user text only (never file, web, or screen content).
- **Rationale**: Preserves separation between intent parsing and the permission/execution gate.

## D009: Rules & Aliases in TOML With Token Matching
- **Decision**: Routing rules live in `config/rules.toml` and app aliases in `config/aliases.toml`, matched via token-based templates (`{x}`, `{x:int}`) without a regex dependency, falling back to built-in defaults if missing/invalid.
- **Rationale**: User-editable without recompiling, zero regex crate overhead, and deterministic sub-3 µs routing.

## D010: Ambiguity Never Guessed
- **Decision**: If two or more rules for different tools match the same input, `Router::route` returns `RouteResult::Ambiguous(candidates)` rather than picking one.
- **Rationale**: Guessing a destructive or unintended tool is unsafe; ambiguous requests are surfaced to the caller/user.

## D011: Platform Trait Ownership
- **Decision**: `crates/astra-platform` owns the `Platform: Send + Sync` trait, `UnsupportedPlatform`, `FakePlatform`, and `detect()`. `astra-tools` consumes `Arc<dyn Platform>` without knowing OS-specific details.
- **Rationale**: Allows Phase 3's Linux/Hyprland adapter (and future Windows adapter) to plug in behind `astra_platform::detect()` without changing tools or the executor.
