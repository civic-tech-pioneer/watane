# Recommendations contract fixture

`recommendations/` is a built-only mod, with its committed `logic.wasm`.
It calls `mods:reading-list/books`, retains delivered titles, and emits a
`changes.received` event from its subscription export. Tests copy it into
a temporary folder, then call `watane_dev::contract::contract_tests` on it.
`src/recommendations/` contains the pinned source crate. The slow S11
journey writes that same logic into a newly created mod and builds it
through watane-dev's sandboxed builder.

To rebuild the committed component from the dev folder (requires the
Rust wasm32-wasip2 target and the crates in the registry cache):

```sh
env -i PATH="$PATH" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" \
  CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" \
  cargo build --offline --locked --release --target wasm32-wasip2 \
  --target-dir /tmp/watane-s11-fixture-target \
  --manifest-path tests/fixtures/src/recommendations/Cargo.toml
cp /tmp/watane-s11-fixture-target/wasm32-wasip2/release/recommendations.wasm \
  tests/fixtures/recommendations/logic.wasm
```

# Released ratings fixture

`ratings/` is the unmodified counter template named `ratings`, built through
`watane-dev test --json`. It keeps only the package files without source. To
rebuild, run `watane-dev new ratings --dir /tmp/ratings`, then
`watane-dev test --dir /tmp/ratings --json` and copy `mod.toml`, `wit/`, `ui/`
and `logic.wasm` into `ratings/`. It exports `api.get`, `api.add` and
`changes.counted`; all expectations are the literal template contract.

# Collect fixtures (S65-3)

`menu/` (own outlet `menu` with `ask: func() -> list<string>`, world `shell`) and `item/`
(exports `mods:menu/menu`, `ask` returns `["a"]`) are copies of the host's `menu` and `item-a`
fixtures with their committed `logic.wasm` (`item` renamed from `item-a` in `mod.toml` and
`wit/world.wit`; the component names no own package); rebuild them from `../../../host/tests/fixtures/build.sh`.

`probe/` (`world.wit`, `lib.rs`) is the logic of the slow S99 test
`fake_claude::ac9_...`: a mod that starts Claude Code, says what the page
tells it, and keeps what its stream delivers. The test writes it into a new mod
named `hello` (the word `probe` becomes the slug).

# Async offers fixture (S452)

The host fixture `../../../host/tests/fixtures/mods/s452-kernel/` is a built-only
`mods:agent@0.2.0` mod. Its `offers.profiles`
collect uses the S452 error-bearing outlet ABI. The contract test supplies
the joined list through a Harness fake at `mods:agent/offers`; the absent
fake answers an empty list. Rebuild it with
`../../../host/tests/fixtures/build.sh`.

# Reproducible builds (S181)

The builder maps the cache, vendor and toolchain paths (`--remap-path-prefix`), sets
`codegen-units=1` and no debug info, so one source gives the same `logic.wasm` in any folder.
The slow test `builder::ac5_same_mod_at_different_paths_and_caches_has_identical_path_free_wasm_dev_f_16`
builds the template in two folders with two caches and compares the bytes. A committed fixture
`logic.wasm` is rebuilt only when its source changes.

# Manager fixture (S205-3)

`manager/` is a copy of the host's `manager` fixture (`../../../host/tests/fixtures/mods/manager`, rebuild
with `../../../host/tests/fixtures/build.sh`), with its committed `logic.wasm`. The slow test
`serve::ac1_s205_a_...` installs it into a running preview and calls `api.disable` from its page origin.

# Signer fixture (S390-4)

`signer-holder/` is a copy of the host's `signer-holder` fixture (`../../../host/tests/fixtures/mods/signer-holder`, rebuild
with `../../../host/tests/fixtures/build.sh`), with its committed `logic.wasm`. It imports `watane:host/identity-sign` and
exports `api.key` and `api.sign`. `p17::p17_preview_no_real_identity` runs it in the contract host.
