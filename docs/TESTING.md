# Astra – Testing & Benchmarks

Real test, lint, and benchmark results are recorded here. Never estimate or fabricate numbers.

## Machine & Environment
- **Date**: 2026-12-09
- **Host OS**: Windows 11 (26300) (`x86_64`)
- **CPU**: 12th Gen Intel(R) Core(TM) i3-1215U (6 physical / 8 logical cores)
- **RAM**: 7916 MiB total
- **Toolchain**: `rustc 1.85.1 (4eb161250 2025-03-15)`, `cargo 1.85.1 (d73d2caf9 2024-12-31)`

## Phase 1 Verification (2026-12-09)

### 1. Unit Tests (`cargo test --workspace --offline`)
- `astra-core`: **8 passed, 0 failed, 0 ignored**
  - `config::tests::defaults_are_local_first_with_ai_off`
  - `config::tests::load_or_default_does_not_panic_when_missing`
  - `config::tests::load_from_file_parses_valid_toml`
  - `config::tests::invalid_toml_returns_parse_error`
  - `logging::tests::valid_filter_parses`
  - `logging::tests::init_logging_is_idempotent`
  - `capabilities::tests::detect_capabilities_reads_injected_env_and_path`
  - `capabilities::tests::detect_capabilities_handles_missing_env_and_empty_path`
- `astra-cli`: **2 passed, 0 failed, 0 ignored**
  - `tests::cli_definition_is_valid`
  - `tests::doctor_text_formats_all_sections`

### 2. Lints & Formatting
- `cargo clippy --workspace --all-targets --offline -- -D warnings`: **passed** (exit code `0`)
- `cargo fmt --check`: **passed** (exit code `0`)

### 3. CLI Smoke Check (`.\target\release\astra.exe doctor` and `--json`)
- Both commands exited with code `0` even with all 6 Linux/Hyprland tools (`hyprctl`, `wtype`, `ydotool`, `grim`, `slurp`, `wpctl`) missing on Windows 11.

### 4. Release Footprint Measurements
- **Linux (`scripts/measure.sh` using `/usr/bin/time -v`)**: **Not run on this host** — this session ran on Windows 11 where WSL (`Wsl/E_ACCESSDENIED`) and Git Bash (`0xC0000022`) are unavailable. Run `./scripts/measure.sh` on Arch + Hyprland to record Linux Peak RSS and wall time.
- **Windows 11 Release Binary (`target\release\astra.exe`, `lto = "thin"`, `codegen-units = 1`, `strip = true`, `opt-level = 3`)**:
  - Binary size: `1,898,496` bytes (`1.81 MiB`)
  - 20 runs of `astra.exe doctor`: average wall time `128.28 ms`
  - Peak Working Set: `8,032,256` bytes (`7.66 MiB`)
  - Peak Private Memory: `1,806,336` bytes (`1.72 MiB`)

## Phase 2 Verification (2026-12-09)

### 1. Unit Tests (`cargo test --workspace --offline`)
- `astra-core`: **8 passed, 0 failed, 0 ignored**
- `astra-permissions`: **0 tests**
- `astra-tools`: **9 passed, 0 failed, 0 ignored**
  - `executor::tests::level3_deny_never_executes_and_audits_denied`
  - `executor::tests::approval_for_args_a_does_not_authorize_args_b`
  - `executor::tests::approval_is_single_use`
  - `executor::tests::critical_requires_approve_typed`
  - `executor::tests::estop_refuses_level1_tool`
  - `executor::tests::invalid_args_rejected_before_provider`
  - `executor::tests::timeout_returns_timed_out_and_sets_cancel_token`
  - `executor::tests::panicking_provider_fails_closed_as_denied`
  - `executor::tests::audit_redacts_password_key`
- `astra-cli`: **2 passed, 0 failed, 0 ignored**

### 2. Lints & Formatting
- `cargo clippy --workspace --all-targets --offline -- -D warnings`: **passed** (exit code `0`)
- `cargo fmt --check`: **passed** (exit code `0`)

### 3. Release Footprint (`astra.exe doctor`, 20 runs, Windows 11)
- Binary size: `2,201,088` bytes (`2.10 MiB`)
- 20 runs of `astra.exe doctor`: average wall time `183.53 ms`
- Peak Working Set: `8,069,120` bytes (`7.70 MiB`)
- Peak Private Memory: `1,802,240` bytes (`1.72 MiB`)

## Phase 4 Verification (2026-12-09)

### 1. Unit Tests (`cargo test --workspace --offline`)
- `astra-core`: **15 passed, 0 failed, 0 ignored** (8 existing + 7 router tests: `open_phrases_and_synonyms_route_to_app_open`, `alias_maps_browser_to_firefox`, `int_slot_matches_number_and_rejects_non_number`, `workspace_switch_routes_integer`, `gibberish_returns_no_match`, `two_conflicting_rules_return_ambiguous`, `missing_rules_toml_loads_defaults`)
- `astra-platform`: **0 tests**
- `astra-permissions`: **0 tests**
- `astra-tools`: **11 passed, 0 failed, 0 ignored** (9 executor tests + 2 platform-tool tests: `fake_platform_app_open_and_volume_set_verify`, `volume_set_out_of_range_rejected_before_approval`)
- `astra-cli`: **2 passed, 0 failed, 0 ignored**

### 2. Lints & Formatting
- `cargo clippy --workspace --all-targets --offline -- -D warnings`: **passed** (exit code `0`)
- `cargo fmt --check`: **passed** (exit code `0`)

### 3. Routing Benchmark (`.\target\release\astra.exe bench-route`, 1 run, 10,000 mixed phrases)
- `iterations=10000`, `matched=8000`, `total_ms=21.96`, **`avg_us=2.196` µs/route**

### 4. Release Footprint (`astra.exe doctor`, 20 runs, Windows 11)
- Binary size: `2,450,944` bytes (`2.34 MiB`)
- 20 runs of `astra.exe doctor`: average wall time `123.69 ms`
- Peak Working Set: `8,126,464` bytes (`7.75 MiB`)
- Peak Private Memory: `1,835,008` bytes (`1.75 MiB`)
