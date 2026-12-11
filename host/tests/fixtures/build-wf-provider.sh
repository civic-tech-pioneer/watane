#!/bin/sh
set -eu

# The durable crate's workspace-hack dependency exists for the workspace's
# native dependency graph. A maker's standalone wasm crate uses the same
# offline staging rule as watane-dev: copy the source without that row and the
# workspace-only lint inheritance.
target=$1
stage=$(mktemp -d "src/.wf-provider-stage.XXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/src" "$stage/durable/src"
cp src/wf-provider/src/lib.rs "$stage/src/lib.rs"
cp src/wf-provider/Cargo.lock "$stage/Cargo.lock"
sed 's|path = "../../../../../dev/durable"|path = "durable"|' \
  src/wf-provider/Cargo.toml > "$stage/Cargo.toml"
cp ../../../dev/durable/src/lib.rs "$stage/durable/src/lib.rs"
sed -e '/^workspace-hack = /d' -e '/^\[lints\]/,$d' \
  ../../../dev/durable/Cargo.toml > "$stage/durable/Cargo.toml"
cargo build --offline --locked --release --target wasm32-wasip3 \
  --manifest-path "$stage/Cargo.toml" --target-dir "$target"
cp "$target/wasm32-wasip3/release/wf_provider.wasm" mods/wf-provider/logic.wasm
