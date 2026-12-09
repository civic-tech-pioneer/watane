# S436 disposable Wasmtime probe

This tree is a spike. The branch is never merged. Run commands from the repository root.

## Versions and targets

The host manifests pin `wasmtime`, `wasmtime-wasi`, and `wasmtime-wasi-http` to 48.0.11 and 51.0.1. The guest uses `wit-bindgen` 0.63.0. Rust was 1.100.0. Install the guest targets with `rustup target add wasm32-wasip2 wasm32-wasip3`.

`guest-http` is built exactly with the watane-dev builder's offline source replacement: first run `dev/scripts/vendor.sh dev/allowlist/vendor`, then:

```sh
for target in wasm32-wasip2 wasm32-wasip3; do
  cargo build --manifest-path probes/s436/guest-http/Cargo.toml --release --target "$target" --offline \
    --config 'source.crates-io.replace-with="watane-allowlist"' \
    --config "source.watane-allowlist.directory=\"$PWD/dev/allowlist/vendor\""
done
```

The general guest uses `wit-bindgen/async-spawn` to test a return followed by background work. That feature requires `futures`, which watane-dev's current allowlist does not contain. The source-replaced build fails with `error: no matching package named futures found`. The general guest was built with `cargo build --manifest-path probes/s436/guest/Cargo.toml --release --target wasm32-wasip3 --offline` (and the same for `wasm32-wasip2`) after Cargo had cached its extra dependencies. This difference is itself an A1 result.

## Host scenarios

```sh
# 125 second overlap per release; S436_WAIT_SECS=1 gives a short diagnostic run.
cargo run --manifest-path probes/s436/Cargo.toml --release --bin s436-probe -- target/wasm32-wasip3/release/s436_guest.wasm
cargo run --manifest-path probes/s436/host51/Cargo.toml --release --bin s436-host51 -- target/wasm32-wasip3/release/s436_guest.wasm

for bin in pipes resource cancel fairness; do
  cargo run --manifest-path probes/s436/Cargo.toml --release --bin "s436-${bin}48" -- "target/wasm32-wasip3/release/s436_guest.wasm"
  cargo run --manifest-path probes/s436/host51/Cargo.toml --release --bin "s436-${bin}51" -- "target/wasm32-wasip3/release/s436_guest.wasm"
done
cargo run --manifest-path probes/s436/Cargo.toml --release --bin s436-limit48
cargo run --manifest-path probes/s436/host51/Cargo.toml --release --bin s436-limit51
cargo run --manifest-path probes/s436/Cargo.toml --release --bin s436-http48 -- target/wasm32-wasip3/release/s436_guest_http.wasm
cargo run --manifest-path probes/s436/host51/Cargo.toml --release --bin s436-http51 -- target/wasm32-wasip3/release/s436_guest_http.wasm
```

The HTTP probe also ran with the `wasm32-wasip2` guest artifact. The HTTP WIT dependencies were copied from the `wasmtime-wasi-http` 48.0.11 crate to compile the exact `wasi:http@0.3.0` interface.

`pipe.rs` has both sequential and live bridges. The live bridge drives two stores at once with a host channel between them. The program inspects the WIT type at runtime and downcasts a type-erased `FutureAny` to a compile-time `Packet`. Arbitrary runtime-known payload types cannot be consumed through that typed reader API; the record explains the limitation.
