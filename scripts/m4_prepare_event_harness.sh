#!/usr/bin/env bash
# PLAN-291 pre-test build stage: compile the headless runtime stand-in that
# the generated component is linked against by
# `m4_aace_component_event_arguments`. Tests never build it themselves.
#
#   scripts/m4_prepare_event_harness.sh <output-dir>
#
# Writes <output-dir>/libauto_ui_runtime.rlib. Point M4_EVENTS_HARNESS at the
# directory when running the test.
set -euo pipefail
OUT="${1:?usage: m4_prepare_event_harness.sh <output-dir>}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="$ROOT/crates/auto-ui-tools/tests/m4_aace_component_event_arguments/harness/lib.rs"
mkdir -p "$OUT"
rm -f "$OUT/libauto_ui_runtime.rlib"
RUSTC_WRAPPER="" rustc --edition 2021 --crate-name auto_ui_runtime --crate-type rlib \
  "$SRC" -o "$OUT/libauto_ui_runtime.rlib"
echo "harness: $OUT/libauto_ui_runtime.rlib ($(stat -c %s "$OUT/libauto_ui_runtime.rlib") bytes)"
