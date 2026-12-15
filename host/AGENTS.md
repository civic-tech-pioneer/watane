# host: rules for the building agent

## Read in this order
1. `../spec/VISION.md`, `../spec/FUNCTIONAL.md`, `../spec/TECHNICAL.md`: the whole.
2. `VISION.md`, then the indexes `FUNCTIONAL.md` and `TECHNICAL.md` here: they name the
   capabilities (`catalog`, `runtime`, `edge`, `agent`, `claude`) and what they share. Then the
   `VISION.md` (its charter: what belongs there), `FUNCTIONAL.md` and `TECHNICAL.md` of each
   capability your work touches, in its folder. A
   `TECHNICAL n.m` citation resolves in the one document that holds section n.m (index, section 20).
3. `../pkg/` and `../log/` specs: the types that the host uses (TECHNICAL.md section 17).
4. Reference only, never copied: `../colos/skeleton/crates/colos-runtime`,
   `colos-store`, `colos-catalog`, `colos-mcp`, `../colos/skeleton/src/lib.rs`.

## Commands
```bash
tests/fixtures/build.sh                        # rebuild fixture components (wasm32-wasip2)
cargo build
cargo test                                     # offline; network tests are #[ignore]
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Rules that matter most here
- Each scenario of a capability's FUNCTIONAL.md is at least one test. A test compares with a literal
  or an artefact on disk, never with a value that the code under test computed.
- `host` is the security core. Never weaken a check of TECHNICAL.md section 14 to make
  a test pass. If a check blocks you, stop and report it.
- The caller of a call comes from the entry point, never from a request field.
- No new mechanism (a host interface, a route, a grant kind, a file in the home)
  without a change to the owning capability's TECHNICAL.md first. Edit the spec in place.
  It says how `host` works today: the story of a change goes to the PR, `LOG.md` or
  `NOTES.md`, never into the contract. A new section takes the next unused top-level
  number of `host`; never renumber one.
- Do not redefine a type of `pkg` or `log`. Do not parse `mod.toml` or WIT for
  anything that `pkg` gives.
- Do not sign, fetch, or compile a mod in `src/`. The fixture build script is the
  only compile step, and it is for tests.
- Write prose in plain English: short sentences, active voice.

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
- `pkg` missing: build stages 1 to 4 on the crate-private `RawMod`. Wait for `pkg`
  for stage 5; do not write a stand-in reader.
- `pkg` or `log` has another signature than section 17 cites (from their
  TECHNICAL.md): adapt the call site, and record the difference in section 17.
- A spec gap: propose an answer, use it, write the rule into the section that owns it,
  and its story into `LOG.md`.

Find a pinned requirement by translating `HOST-F-3` to `host_f_3`: `cargo test -p watane-host -- --list | rg 'host_f_3(_|:|$)'` (lists the unit tests of `host/src` and the `it` binary); run an `it` one with `cargo test -p watane-host --test it <full-name> -- --include-ignored --exact`, a lib one with `cargo test -p watane-host --lib <full-name> -- --include-ignored --exact`. The line above a pinned test is `// HOST-F-<n>` when the test checks every clause of the id, or `// HOST-F-<n> (part): <what is checked; what is not>.` when it checks less; one id per line.
