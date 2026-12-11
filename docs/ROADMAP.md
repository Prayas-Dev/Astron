# Astra – Roadmap

## Phase 1: Foundation & Diagnostics (Current)
- Cargo workspace (`astra-core` library, `astra-cli` binary).
- Configuration loading/defaults (`toml` + OS-appropriate config paths: XDG on Linux, AppData on Windows).
- Structured logging via `tracing` / `tracing-subscriber`.
- Hardware & capability detection: OS, CPU, RAM, desktop environment / session type, and presence of Linux/Hyprland tools (`hyprctl`, `wtype`, `grim`, `wpctl`) and Windows equivalents where applicable.
- `astra doctor` CLI command (human-readable and `--json` output).
- Startup time and idle/RSS RAM measurement script targeting lightweight footprint (target hardware: i3-1215U, 8GB RAM).

## Phase 2: Tool Registry, Risk & Approval Gate
- Typed tool schema, risk levels 1–4, timeouts, and verification hooks.
- Approval binding to `hash(tool, args)` with interactive CLI confirmation.
- SQLite state/audit log (no secrets in SQLite/logs; OS keyring integration for secrets).

## Phase 3: Local-First Operations & Python Workers
- Deterministic local-first command/op router (no LLM for known ops).
- On-demand Python worker protocol (JSON lines over stdio).
- Window/desktop control adapters (Hyprland on Arch, Win32/UIAutomation on Windows 11).

## Phase 4: Optional AI / Voice / Vision & Desktop UI
- Opt-in LLM, voice, and vision backends.
- Tauri + React/TS desktop UI embedding `astra-core`.
