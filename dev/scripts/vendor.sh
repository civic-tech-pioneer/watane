#!/bin/sh
set -eu
# Resolve the script, but keep relative output paths relative to the caller.
dev=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
out=${1:-"$dev/allowlist/vendor"}
if [ "$#" -gt 1 ]; then
    echo "usage: $0 [<out>]" >&2
    exit 2
fi
# Cargo's workspace and lock writes stay outside the watane checkout.
staged=
root=$(mktemp -d)
work="$root/allowlist"
mkdir -p "$work"
trap 'rm -rf "$root" "$staged"' EXIT
trap 'exit 1' HUP INT TERM
mkdir -p "$(dirname "$out")"
staged=$(mktemp -d "$(dirname "$out")/.vendor-XXXXXX")
cp "$dev/allowlist/Cargo.toml" "$dev/allowlist/Cargo.lock" "$dev/allowlist/lib.rs" "$work/"
mkdir -p "$work/../durable/src"
sed -e '/^workspace-hack = /d' -e '/^\[lints\]/,$d' "$dev/durable/Cargo.toml" > "$work/../durable/Cargo.toml"
cp "$dev/durable/src/lib.rs" "$work/../durable/src/lib.rs"
patch="patch.crates-io.watane-durable.path=\"$work/../durable\""
status=0
cargo vendor -q --offline --locked --versioned-dirs --manifest-path "$work/Cargo.toml" --config "$patch" "$staged" >/dev/null || status=$?
if [ "$status" -ne 0 ]; then
    # A signal (status above 128) is an interrupt, not an offline miss: never fall back online.
    [ "$status" -gt 128 ] && exit 1
    cargo vendor -q --locked --versioned-dirs --manifest-path "$work/Cargo.toml" --config "$patch" "$staged" >/dev/null
fi
chmod 755 "$staged"
rm -rf "$out"
mv "$staged" "$out"
echo "Vendor tree ready at $out"
