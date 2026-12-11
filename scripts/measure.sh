#!/usr/bin/env bash
set -euo pipefail

RUNS=20
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

echo "Building astra-cli (release)..."
cargo build --release -p astra-cli --manifest-path "$ROOT_DIR/Cargo.toml"

BIN="$ROOT_DIR/target/release/astra"
if [[ ! -x "$BIN" ]]; then
  echo "error: release binary not found at $BIN" >&2
  exit 1
fi

TOTAL_NS=0
MAX_RSS_KB=0

for ((i = 1; i <= RUNS; i++)); do
  START_NS="$(date +%s%N)"
  TIME_OUT="$(/usr/bin/time -v "$BIN" doctor >/dev/null 2>&1 || true)"
  END_NS="$(date +%s%N)"

  ELAPSED_NS=$((END_NS - START_NS))
  TOTAL_NS=$((TOTAL_NS + ELAPSED_NS))

  RSS_KB="$(printf '%s\n' "$TIME_OUT" | awk -F': *' '/Maximum resident set size/ { print $2; exit }')"
  if [[ -n "$RSS_KB" && "$RSS_KB" -gt "$MAX_RSS_KB" ]]; then
    MAX_RSS_KB="$RSS_KB"
  fi
done

AVG_MS="$(awk -v total="$TOTAL_NS" -v runs="$RUNS" 'BEGIN { printf "%.2f", (total / runs) / 1000000 }')"

echo "Runs:             $RUNS"
echo "Average wall:     ${AVG_MS} ms"
echo "Peak RSS:         ${MAX_RSS_KB} KiB"
