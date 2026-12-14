# dev: guide for the builder

You build `watane-dev`, the maker tools of watane. Its commands and their
JSON results are the product: a coding agent reads them and acts alone.

## Read in this order

1. `VISION.md` (short), then `FUNCTIONAL.md` and `TECHNICAL.md`: the index. They map each
   capability (`make`, `home`, `share`, `release`, `fakes`) to its folder, its code and its
   section numbers, and hold what spans the capabilities.
2. The capability folders a task touches: `VISION.md` (its charter), `FUNCTIONAL.md`
   (requirements, scenarios), `TECHNICAL.md` (how it works today). A `TECHNICAL n.m` number
   lives in exactly one of them. `NOTES.md` is a record of how dev was built.
3. `../spec/` for the whole; `../pkg/`, `../host/`, `../app/` for the
   items of `TECHNICAL.md` section 14.

## Commands

```bash
scripts/vendor.sh [<out>]               # once: allowlist crates, optional output folder (registry cache or network)
cargo build
cargo test                              # the default suite
cargo build -p watane-host && WATANE_BIN=$PWD/../target/debug/watane cargo test --test it -- --ignored <file>::<name>  # a task's slow tests: only the ones it touched
cargo build -p watane-host && WATANE_BIN=$PWD/../target/debug/watane cargo test -- --ignored  # the whole slow set: once per slice, by the foreman
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check                       # the toolchain needs: rustup target add wasm32-wasip2
```

## Rules that matter most here

- One stdout JSON object per command with `--json`; exit status by class (TECHNICAL 2.2). Every error has a code, a file and line where known, and a fix.
- No mod code runs natively: no `build.rs` or proc macro in a mod, builds in the cache copy, unit tests in Wasmtime. Keep `env_clear()` on every cargo run.
- dev opens no connection except HTTP to `localhost`. It holds no key and signs nothing. `publish --push` runs the maker's own `git` and `gh`. `release` uses the caller's GitHub authorization through `gh`, and `deps` delegates verified public reads to `watane-fetch` (TECHNICAL 10.3.1, 10.4). Dev holds no token.
- A test never calls the code under test to get its expectation (TECHNICAL 15).
- Do not redefine a sibling type (`Mod`, `Grant`, `Package`, `Harness`, `Ready`): use it.
- Keep it lean: no abstraction with one user, no seam "for later".
- git and gh keep the maker's environment; cargo never does (TECHNICAL 10.4).

## Reading the specs

The specs were drafted from earlier experiments and are not validated.
Their detail exists to surface integration problems early, not to be obeyed
word for word. Follow their intent, and do not ask whether to.

- Priority: `../spec/` vision, functional, technical; then this folder's
  vision, functional, technical. The whole wins over this subsystem.
- When a spec is wrong, unclear or in the way, change it yourself: edit the
  document that owns the fact (any folder's spec, never another folder's
  code), fix each document that cites it, and keep it true to the documents
  above it.
- Ask only to go against a vision document or to weaken a security check.

## When a sibling is missing

- Fake the sibling until it exists. Mark each test that needs the sibling `#[ignore = "needs <crate or program>"]`.
- If a sibling gives an item under another name or shape, use the sibling's and update TECHNICAL 14.
- If you need something no sibling offers, do not build it in dev. Add it to the owner's spec, record it under TECHNICAL 14 and the story in `NOTES.md`, fake it, and go on.

Find the pins of a requirement by translating `DEV-F-22` to `dev_f_22` and listing both test
targets with every feature: `cargo test --all-features --test it -- --list | rg 'dev_f_22(_|:|$)'`
(integration pins in `tests/it/`) and `cargo test --all-features --lib -- --list | rg 'dev_f_22(_|:|$)'`
(unit pins in `src/`). `--all-features` keeps the modules behind `fake-host` (`share`, `publish`)
and `fake-claude` (`scripted_preview`, which also needs a debug build on Unix) in the list. A
`// DEV-F-<n> (part): checks ...; not ...` line above a test says what it leaves to the other pins
of that id. Run one pin by the name the list printed, without its trailing `: test`: `cargo test --all-features --test it --
--include-ignored --exact <name>` (or `--lib`); a slow pin (`#[ignore = "slow: ..."]`) that needs
the real host runs as `cargo build -p watane-host && WATANE_BIN=$PWD/../target/debug/watane cargo
test --all-features --test it -- --include-ignored --exact <name>`, and without
`--include-ignored` it does not run at all.
