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
work=$(mktemp -d)
mkdir -p "$(dirname "$out")"
staged=$(mktemp -d "$(dirname "$out")/.vendor-XXXXXX")
trap 'rm -rf "$work" "$staged"' EXIT HUP INT TERM
cp "$dev/allowlist/Cargo.toml" "$dev/allowlist/Cargo.lock" "$dev/allowlist/lib.rs" "$work/"
cargo vendor --offline --locked --versioned-dirs --manifest-path "$work/Cargo.toml" "$staged" >/dev/null ||
    cargo vendor --locked --versioned-dirs --manifest-path "$work/Cargo.toml" "$staged" >/dev/null
chmod 755 "$staged"
rm -rf "$out"
mv "$staged" "$out"
echo "Vendor tree ready at $out"
