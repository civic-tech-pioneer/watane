#!/bin/sh
# Run manually when fixture sources change; tests use committed components.
set -eu
cd "$(dirname "$0")"
target_dir="${CARGO_TARGET_DIR:-../../../target/app-fixtures}"
for name in reading-list recommendations ratings ratings-nofit stats report judge-provider judge-mod signer-holder; do
  cargo build --locked --release --target wasm32-wasip3 --target-dir "$target_dir" --manifest-path "src/$name/Cargo.toml"
  cp "$target_dir/wasm32-wasip3/release/$(printf '%s' "$name" | tr - _).wasm" "$name/logic.wasm"
done
