#!/usr/bin/env sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
cd "$ROOT"

: "${SUNBIRD_ROOT:?Set SUNBIRD_ROOT to a Sunbird source checkout}"
export WASM_OPT="${WASM_OPT:-wasm-opt}"
# Omit absolute Cargo and toolchain paths from the distributed component.
export CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS="-Zlocation-detail=none"

cargo test --locked --workspace
cargo run --locked --release --manifest-path "$SUNBIRD_ROOT/Cargo.toml" -p plugin-pack -- \
   "$ROOT/no-member-accessories-lite" \
   --out "$ROOT/no-member-accessories-lite/dist"

sha256sum "$ROOT/no-member-accessories-lite/dist/no-member-accessories-lite.wasm" \
   | cut -d' ' -f1 > "$ROOT/no-member-accessories-lite/dist/no-member-accessories-lite.sha256"
wc -c "$ROOT/no-member-accessories-lite/dist/no-member-accessories-lite.wasm"
cat "$ROOT/no-member-accessories-lite/dist/no-member-accessories-lite.sha256"
