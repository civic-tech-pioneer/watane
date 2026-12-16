# dev make: technical specification

How the make capability of `dev` works today: the template of a new mod, the check, the builder, unit tests and contract tests. It realises the requirements of
[FUNCTIONAL.md](FUNCTIONAL.md). Its sections keep their numbers in `dev` (4, 5, 6, 7, 8), so a `TECHNICAL n.m`
citation anywhere in `dev` resolves without naming this file; [the index](../TECHNICAL.md) maps each
number to its capability.

## 4. The template

Realises: DEV-F-6, DEV-F-7, DEV-F-8

`new <slug>` checks the slug with `watane_pkg::Slug::from_str` and writes
these files. The sources are in `template/` and enter the binary with
`include_str!`. dev replaces the placeholders:

| Placeholder | Value |
|---|---|
| `{{slug}}` | the slug, e.g. `reading-list` |
| `{{crate}}` | the slug with `-` replaced by `_` |
| `{{title}}` | the slug with `-` replaced by a space, first letter upper case |
| `{{crates}}` | one line `- <name> <version>` for each direct crate of `allowlist/Cargo.toml`; a crate whose entry there says `default-features = false` gets ` (write default-features = false)` after its version |

After the replacement no `{{` may remain; a unit test checks this.

| File | Source |
|---|---|
| `AGENTS.md` | `template/AGENTS.md` |
| `CLAUDE.md` | one line: `@AGENTS.md` |
| `.gitignore` | `logic.wasm`, `logic/target/` and `/.watane-dev.json` (the managed-project record never travels in a clone) |
| `mod.toml` | `template/mod.toml` |
| `wit/world.wit` | `template/wit/world.wit` |
| `wit/deps/watane-host/host.wit` | `watane_host::HOST_WIT`; dev's file, rewritten by every stage run when it differs (5.1 step 2); the template's AGENTS.md tells the maker to commit it in a project without `watane.lock` (in a release-managed project it is generated and git-ignored, 10.3.1) |
| `logic/Cargo.toml` | `template/logic/Cargo.toml.tmpl` (`.tmpl` keeps cargo away from it) |
| `logic/src/lib.rs` | `template/logic/src/lib.rs` |
| `ui/index.html` | `template/ui/index.html` |
| `ui/app.js` | `template/ui/app.js` |
| `ui/drift.css` | `template/ui/drift.css`: the house style, 4.2 |
| `ui/fonts/*` | `template/ui/fonts/`: Geist and Space Mono and their licences, 4.2 |
| `tests/counter.json` | `template/tests/counter.json` |

`new` writes no `deps.json` (absent means no provider) and no
`logic/Cargo.lock` (the first build writes it, 6.4). If a write fails,
dev removes the new folder.

For 0.2.0 the file `wit/deps/watane-host/host.wit` holds `watane:host@0.2.0`
(`spec/design/S434.md` 1.3; host 6.4 and 19 own the signatures), and the world and
the logic part of the template use it, with async exports (4.1, "The 0.2.0
template").

`watane_host::ASYNC_HOST_WIT` holds the 0.2.0 WIT; the template below uses it.

### 4.1 Contents

`template/mod.toml` (pkg: the slug and the version are the package line
of the world):
```toml
name = "{{title}}"
summary = "A counter. Replace this with one sentence on what the mod does."
```

`template/wit/world.wit`:
```wit
package mods:{{slug}}@0.1.0;

/// The calls of this mod. Its page, agents and other mods call them.
interface api {
  /// Adds one to the count and returns the new count.
  add: func() -> u32;
  /// Returns the count.
  get: func() -> u32;
}

/// The events of this mod. Another mod receives them when it exports
/// this interface and the participant grants it.
interface changes {
  /// The count changed.
  counted: func(count: u32);
}

world {{slug}} {
  import watane:host/state@0.1.0;
  import changes;
  export api;
}
```

`template/logic/Cargo.toml.tmpl`:
```toml
[package]
name = "{{slug}}"
version = "0.1.0"
edition = "2024"
publish = false

[lib]
crate-type = ["cdylib"]

[dependencies]
wit-bindgen = "0.63"
serde_json = "1"

[workspace]
```

`template/logic/src/lib.rs`:
```rust
//! A counter, stored as JSON in the private state of the mod.
wit_bindgen::generate!({ path: "../wit", world: "{{slug}}", generate_all });

use exports::mods::{{crate}}::api::Guest;
use mods::{{crate}}::changes;
use watane::host::state;

struct Mod;

impl Guest for Mod {
    fn add() -> u32 {
        let count = next(decode(state::get("count").as_deref()));
        state::put("count", &encode(count));
        changes::counted(count);
        count
    }

    fn get() -> u32 {
        decode(state::get("count").as_deref())
    }
}

export!(Mod);

/// Reads a stored count. A missing or broken value counts as 0.
fn decode(bytes: Option<&[u8]>) -> u32 {
    bytes.and_then(|b| serde_json::from_slice(b).ok()).unwrap_or(0)
}

fn encode(count: u32) -> Vec<u8> {
    serde_json::to_vec(&count).expect("a u32 always encodes")
}

/// The next count. It stays at the maximum instead of overflowing.
fn next(count: u32) -> u32 {
    count.saturating_add(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_missing_and_broken_values_as_zero() {
        assert_eq!(decode(None), 0);
        assert_eq!(decode(Some(b"41")), 41);
        assert_eq!(decode(Some(b"bad")), 0);
        assert_eq!(decode(Some(b"-1")), 0);
    }

    #[test]
    fn counts_up_and_stays_at_the_maximum() {
        assert_eq!(next(0), 1);
        assert_eq!(next(u32::MAX), u32::MAX);
        assert_eq!(encode(42), b"42");
    }
}
```

`template/tests/counter.json`:
```json
{
  "steps": [
    {"call": "api.get", "returns": 0},
    {"call": "api.add", "returns": 1,
     "emits": [{"event": "changes.counted", "args": {"count": 1}}]},
    {"call": "api.add", "returns": 2},
    {"call": "api.get", "returns": 2}
  ]
}
```

**The 0.2.0 template**. The files and the order of 4.1 stay. These
parts change; nothing else does.

`wit/world.wit` imports `watane:host/state@0.2.0` and exports `api` with two
async functions. The package line, `get` and the unit tests stay. The old
`changes` remains omitted from the template. An async maker may add an own
outlet using the error-bearing form (pkg 4.7), and contract fakes for
its collects still provide the joined list (8.1).

Host version selection scans `import` and `use` lines in `wit/world.wit`;
nested block comments are not parsed.
```wit
interface api {
  /// Adds one to the count and returns the new count. It is async to
  /// show the form: an answer that may come later is an `async func` (4.2).
  add: async func() -> u32;
  /// Returns the count.
  get: async func() -> u32;
}

world {{slug}} {
  import watane:host/state@0.2.0;
  export api;
}
```
`logic/Cargo.toml.tmpl` has `wit-bindgen = { version = "0.63", features =
["async-spawn"] }` (6.2) and `serde_json = "1"`. In `logic/src/lib.rs` the
`Guest` trait has `async fn add() -> u32`, which reads, increments and writes
as the sync body does today, and `async fn get() -> u32`. A call's writes commit when it returns; work after the
return commits only with `state.commit` (`spec/design/S434.md` 1.3, 2.3).
`tests/counter.json` has the same calls and return assertions, without the
old event assertion: a `call` of an async export needs nothing more in the
file (8.1). The template's own unit tests stay the pure
functions `decode` and `next`, which run on `wasm32-wasip2` (6.1).

`template/tests/counter.json`:
```json
{
  "steps": [
    {"call": "api.get", "returns": 0},
    {"call": "api.add", "returns": 1},
    {"call": "api.add", "returns": 2},
    {"call": "api.get", "returns": 2}
  ]
}
```

The template's `AGENTS.md` gains, within its 150 lines: in section 3, that
an answer that comes later is an `async func`, a `future<T>` or a
`stream<T>`; in section 4, the Rust forms (`async fn` in `Guest`, and
`spawn_local` (feature `async-spawn`) for work after the return, as in
`spec/design/A1.md`) and that a handle is the component model's own, so
a mod never numbers or guesses one; in section 5, the allowlist of 6.2 with
its features; in section 9, the contract steps of 8.1 for async functions,
futures and streams.

`watane-dev new` writes this async 0.2.0 template.

`template/ui/index.html`: about 15 lines; `<meta charset>`, a viewport
meta, a title `{{title}}`, a count, an "Add" button, an element with
`role="alert"`, then `<script src="/watane.js"></script>` and
`<script src="app.js"></script>`. No inline script: the content policy of
the host refuses it.

`template/ui/app.js`:
```js
const count = document.getElementById('count');
const alert = document.getElementById('error');
const show = (value) => { count.textContent = String(value); alert.textContent = ''; };
const fail = (error) => { alert.textContent = error.message; };
const read = () => watane.call('api.get').then(show, fail);
document.getElementById('add').addEventListener('click', () => watane.call('api.add').then(show, fail));
watane.on((message) => {
  if (message.type === 'event' && message.function === 'counted') show(message.args.count);
  else if (message.type === 'changed') read();
});
```

`counted` events carry the count directly; `changed` triggers a read.
The stream also dispatches `changed` when it opens, so no separate first
read is needed (host 8.4–8.5).

`template/AGENTS.md`: the guide for the coding agent, at most 150 lines,
with these sections in this order (section 10 joins with its slice):
1. **This folder**: a table of the files above and who edits each.
   `wit/deps/`, `deps.json` and `.watane-dev.json` are written by
   `watane-dev`; do not edit them. A paragraph below it: a release-managed
   project commits `watane.lock` and runs `watane-dev deps sync` (online
   once, then `--offline`); the generated view of 10.3.1 is git-ignored and
   never committed or edited; the lock is written by hand until `deps init`.
2. **Order of work**: first `watane-dev doctor --json`; run each error's
   `fix` before going on; for `env.allowlist`, run it as given: dev finds
   the filled folder without an exported variable, including in a sandbox
   without write access to the watane checkout. Edit `wit/world.wit`, then `logic/src/lib.rs`, then
   `ui/`; run `watane-dev test --json` until `ok` is true, then
   `watane-dev serve --json` and give the page URL to the person.
3. **The world**: keep `package mods:{{slug}}@<version>;`; the version of
   the package line is the version of the mod. Rename the world
   (`world {{slug}}-mod`) when an interface of the mod is named like the
   slug. Each import is a grant that the participant approves, so import
   only what the mod calls. An import of an interface of the own package
   sends events. The `export` lines of `add` (`result.subscriptions`) are
   how the mod answers a provider's events and collects. WIT names are kebab-case; a keyword as a name takes `%`.
4. **The logic part**: how WIT names map to Rust
   (`exports::mods::{{crate}}::<iface>::Guest`, kebab to snake case, the
   types in the module of their interface). The host interfaces are in
   `wit/deps/watane-host/host.wit`; read its comments. A panic fails the
   call and undoes its writes. There are no files, no environment variables
   and no sockets.
5. **Crates**: only these, with these versions: `{{crates}}`. No build
   script, no procedural macro, no `.cargo/`, no `rust-toolchain` file.
6. **The page**: scripts only from files in `ui/` (no inline script, no
   CDN, no other site); `watane.call("<iface>.<fn>", args)` returns the
   value or throws an error with `code` and `message`;
   `watane.on(handler)` opens the event stream and gets `{"type":"changed"}`
   on stream open and after a call that changed data, plus the mod's own
   events as `{"type":"event", ...}`; show the one-line `ui/app.js` pattern
   that re-reads on `changed`. The JSON form of WIT values (the table of
   host TECHNICAL 6.9: records as objects, `option` as null or the value,
   variants as `"case"` or `{"case": payload}`, `result` as `{"ok": v}` or
   `{"err": e}`). The same line says to style with `ui/drift.css` and its
   rules (4.2).
7. **Try the page without a browser**: use `result.pages[i].url` from
   `serve --json` for `POST /call` with its exact `Origin`, JSON content
   type and `fn`/`args`; responses are `value` or `error`. A headless
   browser may hang on open `/events`; curl checks calls, the person checks looks.
8. **MCP tools for your agent**: `result.mcp.url` and `result.mcp.token`,
   the bearer header and config updates after a new preview starts;
   Claude Code HTTP setup and headless allowed tools; Codex's server table
   with `url`, `http_headers` and person-set `default_tools_approval_mode = "approve"`;
   other harnesses use Streamable HTTP and the person allows tools.
9. **Tests**: unit tests run as WebAssembly with no files, no environment
   and no host imports: test pure functions there. A panic ends the whole
   unit test run, so the tests after it do not run. Contract tests: the
   form of 8.1 in short, with an `emits` example, failure matching and
   reports, fake linking and `deliver` examples. A mod that imports
   `watane:host/manage` manages mods: fake its reads under the key
   `watane:host/manage`, and check its reductions and requests with
   `manages`. Each import of it is a grant that the participant approves;
   a request only asks the person, and its answer comes later through
   `request(id)` and the page message `{"type":"catalog"}`. Anyone who may
   call the mod (its page, an agent, another mod) uses that grant, so
   read `watane:host/caller` where it matters.
10. **Building on another mod**: `watane-dev add <mod folder> --json`, then
   copy the needed lines of `result.imports` or `result.subscriptions`
   into the world.
11. **Results**: the envelope fields, the exit statuses, and the advice
   "read `errors[].fix`; for `build.compile` read `file` and `line`".
12. **Rules**: do not ask questions; finish with a passing
    `watane-dev test --json`, then `watane-dev serve --json`.

### 4.2 The house style

Realises: F-LOOK-1, F-LOOK-2, F-LOOK-3, F-LOOK-4 (for a new mod), F-MAKE-1.

`template/ui/drift.css` is Drift, the house style, and `ui/index.html` links
it. It holds, in this order: the tokens on `:root` with their light values
and again inside `@media (prefers-color-scheme: dark)` with their dark
values; the base (ground, aurora, headings, focus ring); the parts (`card`,
buttons with `pri`, `quiet`, `danger`, `sm`, `field`, `role="switch"`,
`chip`, `badge`, `track`, `kbd`, `.trails`). The token names and values are
the ones of `drift.css`; nowhere else repeats them. The page CSP (host
`TECHNICAL.md` 8) allows styles and fonts only from the mod's own origin,
so the sheet names no `@import` and no other site: its `@font-face` rules
load `ui/fonts/Geist.woff2` (variable, 100 to 900), `SpaceMono-Regular.woff2`
and `SpaceMono-Bold.woff2`, the Latin subsets as Google Fonts serves them,
with their licences `Geist-OFL.txt` and `SpaceMono-OFL.txt` (SIL OFL 1.1).
dev writes the fonts byte for byte (`include_bytes!`); other scripts fall
back to the system faces.

The sheet holds no consent treatment (F-LOOK-4). The new mod owns its copy:
dev never rewrites `ui/drift.css` after `new`, so a maker may change the
look (F-LOOK-1).

The comment at the top of `drift.css` holds the rules the agent keeps, and
the first line of the template's `AGENTS.md` section The page points to it, within its
150 lines (4.1): build with the tokens and classes, change the sheet only
when the person asks for another look, one primary button per view, undo
over a confirmation, the person's words, never colour alone (F-LOOK-2),
32 px targets, numbers in the mono face, no consent look (F-LOOK-4).

The same house has a style for the logic part (TC-8, `spec/TECHNICAL.md` 1):
use the component model's own forms. Where an answer comes later, the
function is an `async func`, or it returns a `future<T>`; a sequence is a
`stream<T>`. The mod invents no poll function, no id for an operation in
flight and no cancel call where a handle already does that job: the holder of
a handle is the only one who can use it, an unread stream holds its producer
(backpressure), and dropping a handle ends it. The one limit is the payload
rule of `spec/TECHNICAL.md` 4 (`spec/design/S434.md`, the model, item 1;
`spec/design/A1.md`, the pipe row): a future or stream that crosses a link or reaches a page is
a stream of `u8` or `list<u8>`, a future of `list<u8>`, or a type, named or anonymous, in a signature of watane's own packages (`watane:host@0.2.0`, `watane:workflow@0.1.0`). pkg refuses any
other payload type in a linked interface or a page-callable function at
`Mod::read`, as `invalid_mod` (pkg 4.7); inside one mod's store any payload
is fine. A resource that the mod defines never crosses a link. The
template's `AGENTS.md` says all this in two or three lines (4.1).

The async template and its guide follow the pkg 4.7 payload rule.

`tests/it/drift.rs` parses both token blocks and checks each text pair at
4.5:1 and each control edge at 3:1, and the secondary text on a glass card
over each aurora colour (F-LOOK-2), and that each `url()` of the sheet
names a template font that starts with the `wOF2` signature.

## 5. Check

Realises: F-MAKE-2, DEV-F-9, DEV-F-10, DEV-F-11

### 5.1 Order

`check` (and the first part of `test`, `serve`, `install`, `publish`) runs
these stages. It collects all errors of a stage and stops after the first
stage with an error.

1. `<dir>/mod.toml` exists, else `usage.not_a_mod`.
2. dev writes `wit/deps/watane-host/host.wit` when its bytes differ from
   `watane_host::HOST_WIT`. This is on purpose: a mod must build against the
   WIT of the host that runs it, so the file is dev's, not the maker's. A
   rewrite means the mod's copy came from another watane-dev, and the maker
   commits the new copy. This step touches only this file, never another file
   under `wit/deps/` (those are `add`'s, 9.5 and 10.3).
3. **Files**: no symbolic link anywhere in the mod folder (`logic/target/`
   and `.git/` are skipped): `mod.symlink`. The files of `logic/`: 5.3.
   If a hidden name vanishes while the scan opens it, skip it. On Windows,
   a hidden name whose stat or open returns `PermissionDenied` is retried
   with the same call, up to 20 times 1 ms apart, while it stays denied:
   `Ok` goes on with its result, `NotFound` skips the name, anything else or
   a lasting denial is `internal`. If a visible
   name vanishes, report `mod.invalid` at that name with `[path] changed while
   the mod was read; read it again`. A hidden link that still exists remains
   a `mod.symlink` refusal (except the hidden WIT case in step 4).
4. **pkg**: `watane_pkg::Mod::read(dir)`. Each `Violation` of
   `ModError::Invalid` is one `mod.invalid` with its file; `ModError::Io`
   is `internal`. For a link inside a hidden WIT folder, keep pkg's finding
   on the folder (the WIT directory rule) instead of replacing it with a
   generic `mod.symlink` at the link.
5. **Cargo manifest**: 5.2, when `logic/` exists.
6. **Contract tests**: when the mod has a logic part, at least one
   regular `tests/*.json` file (not in subfolders), else `mod.no_contract_tests`.
7. **Warnings**: `ui.external`, `ui.inline_script`.

### 5.2 `logic/Cargo.toml`

dev parses it with `toml` into a `toml::Table` and allows only these keys.
Any other key, at any level, is `mod.cargo_key` with its dotted path.
`mod.cargo_key` and `mod.dependency` include the offending key's line,
using the TOML parser's key spans; a missing required key has no line.

| Key | Allowed value |
|---|---|
| `package.name` | any string |
| `package.version` | any string |
| `package.edition` | `"2021"` or `"2024"` |
| `package.publish`, `package.description`, `package.license`, `package.authors` | any |
| `lib.crate-type` | exactly `["cdylib"]` (required) |
| `dependencies.<name>`, `dev-dependencies.<name>` | a version string, or a table with only `version` (required), `features`, `default-features` |
| `workspace` | an empty table (required) |

Thus `build`, `links`, `[build-dependencies]`, `[lib] proc-macro`,
`[patch]`, `[replace]`, `[profile]`, `[features]`, `[target]`,
`cargo-features`, and the dependency keys `path`, `git`, `registry`,
`package` and `optional` are refused.

Each `<name>` must be a crate of the allowlist, and its `version`
requirement must match the allowlisted version (`semver::VersionReq`).
Else `mod.dependency`.

### 5.3 Files of `logic/`

Allowed: `logic/Cargo.toml`, `logic/Cargo.lock`, files under
`logic/src/` that end in `.rs`, and anything under `logic/target/` (never
read). Every other file is `mod.logic_file`, with a reason for these:

| File | Reason in the message |
|---|---|
| `logic/build.rs` | the builder runs no build script |
| `logic/.cargo/*` | the builder uses no cargo configuration of the mod |
| `logic/rust-toolchain`, `logic/rust-toolchain.toml` | the builder chooses the toolchain |
| any other | only Cargo.toml, Cargo.lock and src/**/*.rs are built |

## 6. The builder

Realises: DEV-F-12, DEV-F-14, DEV-F-15, DEV-F-16, DEV-F-17, DEV-F-57, DEV-F-58, DEV-F-59

The shared pipeline order and prebuilt exception are in 7.1.

### 6.1 Toolchain

1. If `WATANE_DEV_TOOLCHAIN` is set, `cargo` and `rustc` are
   `<it>/bin/cargo` and `<it>/bin/rustc`. On Windows their names are
   `cargo.exe` and `rustc.exe`.
2. Else dev finds `rustup` on `PATH`, then in `$CARGO_HOME/bin`, then in
   `~/.cargo/bin` (`rustup.exe` on Windows), and runs `rustup which cargo` and `rustup which rustc`
   with the cache folder as working folder (so no toolchain file of a mod
   applies). This avoids a packaged `rustc` that shadows rustup on `PATH`
   (colos `explore/dev-onboarding`, finding 2).
3. Else `env.toolchain`.
4. `<rustc> --print sysroot` gives the sysroot. If
   `<sysroot>/lib/rustlib/wasm32-wasip2/lib` is not a folder:
   `env.no_wasm_target`, and dev runs no cargo.
5. `<rustc> --version` gives the version for `doctor`, including when
   step 4 found no Wasm target. Build and test still stop before cargo.

`check` writes `watane:host@0.2.0` and the build uses `wasm32-wasip3` when `wit/world.wit`, outside comments, imports or uses `watane:host/*@0.2.0` or imports, uses, or exports `watane:workflow/*`; otherwise `check` writes host 0.1.0 and the build uses `wasm32-wasip2`.

The guest target of a mod for `watane:host@0.2.0` is `wasm32-wasip3`
(`spec/design/S434.md` 6; `spec/design/A1.md`: with Rust 1.100,
`rustup target add wasm32-wasip3` succeeded, and the offline build of an
async guest succeeded for it). It is the direct target of `wasi:http@0.3`,
which the 0.2.0 host links through wasmtime-wasi's `p3` (`spec/TECHNICAL.md`
2). For such a mod, step 4 also checks `<sysroot>/lib/rustlib/wasm32-wasip3/lib`,
and `env.no_wasm_target` names `wasm32-wasip3` and the fix `rustup target add
wasm32-wasip3`; the release build (6.4 step 5) uses `--target wasm32-wasip3`,
with the rustflags of 6.4 under `target.wasm32-wasip3` too.

What stays on `wasm32-wasip2`: the build of a mod whose world imports
`watane:host@0.1.0`; and the unit tests of every mod (7.1, a
`wasi:cli/command` run with `wasmtime_wasi::p2`; they call pure functions
and no host import, and an async guest builds and runs on `wasm32-wasip2`).
So `doctor` keeps its `wasm32_wasip2` field (2.4) and gains `wasm32_wasip3`.

The release build of a 0.2.0 host guest uses `wasm32-wasip3`; unit tests
still use `wasm32-wasip2`.

### 6.2 Allowlist

The allowlist is the closed set of crates that a logic part may use.

- `allowlist/Cargo.toml` names the direct crates with exact versions:
  `wit-bindgen = "=0.63.0"`, `serde = { version = "=1.0.229", features =
  ["derive"] }`, `serde_json = "=1.0.157"`, `ed25519-compact = { version =
  "=2.6.1", default-features = false }` (a mod verifies signatures with it;
  its default features pull `getrandom` and `ct-codecs`, which are not on the
  allowlist, so a mod writes `default-features = false` too). It has `[workspace]` and
  `[lib] path = "lib.rs"`.
- 0.2.0: the list changes in three ways, each with the part that adds it:
  - `wit-bindgen = "=0.63.0"` takes the features `async-spawn` and
    `inter-task-wakeup`, plus the default `async`. `async-spawn` gives `spawn_local`, which an async export
    needs to return early and keep working, as `timer-sink.fired` and a
    durable run do (`spec/design/S434.md` 1.3, 4.2; `spec/design/A1.md`,
    row "Async export and async `timer-sink.fired` return early").
    `inter-task-wakeup` lets a timer runner wake a returned future's
    background writer through the durable crate's Rust oneshot channel.
  - `futures`, the dependency of `wit-bindgen`'s `async-spawn`. Without
    it in the allowlist the offline build fails: `error: no matching package
    named futures found; location searched: directory source
    .../dev/allowlist/vendor; required by package wit-bindgen v0.63.0`
    (`spec/design/A1.md`, row "Wit-bindgen async guest, offline build"). A
    mod may name `futures` for `join`, `select` and stream helpers; the
    lock records the version, and the review of 6.2's last bullet covers it.
  - `watane-durable = "=0.1.0"` (A6, C7 of `spec/design/S434.md` 7), the crate of
    F-RUN-16 (`spec/design/S434.md` 4.1): plain Rust, no procedural macro and
    no build script of its own. Its source is embedded in watane-dev and staged
    under each mod's isolated build copy as a trusted local Cargo patch. Its only
    dependencies are already pinned in this allowlist; staging removes the
    workspace-only lint inheritance and Hakari `workspace-hack` row. The builder accepts
    this one local lock row only. A maker cannot supply a patch or path.
  The mod's own `Cargo.toml` names the same features (5.2 allows `features`);
  a feature that needs a crate outside the lock fails as `build.resolve`.
  `wit-bindgen` with `async-spawn` and `inter-task-wakeup`, and `futures`, are in the allowlist.
  The maker opts into `watane-durable` in `logic/Cargo.toml` when it needs a
  journaled workflow; the default template does not name it.
  Its export adapter holds memory-only waiters, check timers, active runs and
  sleepers in an instance-global `OnceLock<Shared>` with short Mutex guards.
  WASI guest `thread_local!` storage is task scoped here, so separate start
  and timer exports cannot share those tables through a thread local.
  On first capture, the library accepts its own resolved origin only for the
  host-supplied immediate caller `page` (`spec/design/S434.md` 4.2). It records the executing
  mod's identity as the origin. Every other immediate owner, including a mod,
  `host` or `agent:*`, still gets `failed("origin ambiguous")` before a step;
  the terminal failure spends that run id. The same input replays the failure;
  changed input gets `IdReused` until `forget_after` removes the journal.
  Later firing, rejoin and cancel compare the resolved origin with the journaled
  one. A matching cancel after a normally finished run answers `Ok(())` and
  preserves its journaled result and `Done` status. A maker calling the public `Durable::start` method passes
  `caller::identity()` as its owner, as `export_workflows!` does; an owner
  built from call arguments would share another caller's run namespace.
  After a quit, a verified rejoin's check makes a pending recovery timer due
  at once; with no rejoin, the run waits for that timer. A verified owner can
  use up recovery attempts at the rejoin rate when the run is not live in this
  instance, such as after a trap. The library sets its active marker on the
  first poll of `Durable::run`; a check between `Fire::Run` and that poll can
  make the timer due again. The real guest polls the spawned run in the same
  callback, so that gap is limited to direct library use.
- `allowlist/Cargo.lock` is made once with `cargo generate-lockfile` and
  kept in git. It is the full closure, with checksums.
- Both files enter the binary with `include_str!` (`allowlist::MANIFEST`,
  `allowlist::LOCK`).
- `scripts/vendor.sh [<out>]` writes the vendor directory to `<out>`, relative
  to the caller's folder when relative, or to `dev/allowlist/vendor` with
  no argument. It copies the allowlist manifest, lock and empty library to
  a temporary workspace, stages a fresh vendor tree beside `<out>`, and
  replaces `<out>` after a successful vendor run. A killed run may leave an
  ignored `.vendor-*` staging folder. It tries `cargo vendor --offline
  --locked --versioned-dirs` first, falling back to normal registry access
  only if needed. The packager installs it
  as `<prefix>/share/watane-dev/vendor`.
- dev selects `WATANE_DEV_VENDOR` when set (even if absent); otherwise the
  first existing folder of `<folder of executable>/../share/watane-dev/vendor`,
  `<CARGO_MANIFEST_DIR at compile time>/allowlist/vendor`, `<cache>/vendor`.
  With none present, the error names `<cache>/vendor`.
- The fix is always `'<abs dev>/scripts/vendor.sh' '<path>'`. For a missing
  override it targets that override; without an override it targets the
  absolute cache vendor path. No export is needed: the override is already
  set, or dev discovers the cache vendor automatically. `doctor`, `test`
  and `serve` share this fix through `allowlist::vendor_dir`.
- **Verification**, in doctor and before each build: the vendor folder holds exactly one
  folder `<name>-<version>` for each registry package of the lock, and no
  other folder. The `package` field of its `.cargo-checksum.json` equals
  the `checksum` of the lock. Else `env.allowlist`.
- A change of the allowlist is a change of dev, with a review of each new
  crate, its build script and its procedural macros.

### 6.3 The copy

The build never runs in the mod folder. A project with `watane.lock` builds in its stage (10.3.1), and this copy is taken from the stage. Under the lock
`<cache>/build/<slug>.lock` (`File::lock`), dev deletes
`<cache>/build/<slug>/` and copies into it only `wit/**`,
`logic/Cargo.toml` and `logic/src/**/*.rs`. The mod's `Cargo.lock` is not
copied: dev makes a new one (6.4). dev removes `<mod>/logic.wasm` before
the build, so a failed build leaves none.

### 6.4 Cargo

Before release compilation, dev writes one progress line to stderr:
`building <slug>`. Unit compilation adds no line, so the release-plus-unit
pipeline prints once per mod. The rule is identical for cold and warm
builds and makes no first-build timing claim. Both builds use
`builder::compile`; `ac1_release_and_unit_build_progress_stays_on_stderr`
proves the single line and unchanged stdout without compiling a mod.

All cargo runs use one command builder, `builder::cargo(...)`:

- Program: the `cargo` of 6.1. Working folder: `<cache>/build/<slug>/logic`.
- Environment: `env_clear()`, then only:
  `PATH=<folder of cargo>:/usr/bin:/bin`, `RUSTC=<rustc>`,
  `CARGO_HOME=<cache>/cargo-home`, `TMPDIR=<cache>/tmp`,
  `CARGO_TERM_COLOR=never`, `CARGO_INCREMENTAL=0`, and `SDKROOT` and
  `DEVELOPER_DIR` when the parent has them (macOS needs them to link the
  build scripts of allowlisted crates). Thus `RUSTFLAGS`, `RUSTC_WRAPPER`,
  proxies and every secret of the maker stay out (DEV-F-15). If cargo needs
  `HOME`, set `HOME=<cache>/cargo-home`.
  On Windows, `PATH` contains the Rust toolchain directory and the
  discovered MSVC linker's directory. The tool discovery supplies `LIB`
  and `LIBPATH` when available. `SystemRoot` is forwarded for system
  libraries. `USERPROFILE` points at the disposable Cargo home, and `TEMP`
  and `TMP` point at the cache temporary directory.

- Arguments common to every run (`<x>` is a canonical absolute path; each
  `--config` value is TOML, quoted with `toml::Value::String(..).to_string()`):

```text
--manifest-path <cache>/build/<slug>/logic/Cargo.toml
--offline
--config build.target-dir="<cache>/target"
--config source.crates-io.replace-with="watane-allowlist"
--config source.watane-allowlist.directory="<vendor>"
--config patch.crates-io.watane-durable.path="<cache>/build/<slug>/watane-durable"
--config target.wasm32-wasip2.rustflags=["--remap-path-prefix=<cache>=/watane-dev","--remap-path-prefix=<vendor>=/vendor","--remap-path-prefix=<sysroot>=/toolchain"]
--config profile.release.debug=false
--config profile.release.codegen-units=1
```

`build.target-dir` is a config value shared by both runs;
`generate-lockfile` does not accept a `--target-dir` argument.
The `watane-durable` patch is passed only when the maker's `logic/Cargo.toml`
names it in `dependencies` or `dev-dependencies`, so an ordinary mod's lockfile
has no unused patch entry.

The rustflags are under `[target.wasm32-wasip2]`, because target
rustflags elsewhere would hide `build.rustflags` (colos commit 33d5fb6).
rustc applies the last matching remap, so the more specific prefix comes
later. The flags are the same for every mod, so the target folder stays
warm.

The runs, in order:

1. `cargo generate-lockfile <common>`. Failure: `build.resolve`.
2. Every registry package of the new `Cargo.lock` must be in
   `allowlist::LOCK` with the same version and checksum. The mod itself and
   the one embedded `watane-durable 0.1.0` local package are the only
   source-less rows accepted. Else
   `env.allowlist`.
3. If the new lock differs from `<mod>/logic/Cargo.lock`, dev writes it
   there; `lock_updated` is true.
4. Before compilation, dev deletes the mod crate's rustc dep-info files:
   `<crate>-*.d` and `<crate>.d` (`<crate>`: the package name with `-`
   replaced by `_`) in `<cache>/target/wasm32-wasip2/release/deps/` (Cargo
   up to 1.99) and in each `.../release/build/<package>/<hash>/out/` (Cargo
   1.100's build-dir layout, which has no `deps/`). Cargo's own
   `release/<crate>.d` is not one of them. Dev refreshes
   the copied `logic/src/lib.rs` modification time so Cargo recompiles the
   mod even when its binary dependency cache still considers it fresh.
5. `cargo build <common> --locked --release --target wasm32-wasip2 --message-format json`.
   dev reads standard output line by line as JSON:
   - `reason: "compiler-message"` with `message.level` `error`: one
     `build.compile`. `message` is `message.message`; the location is the
     primary span; its `file_name` is mapped from the copy to the mod
     folder.
   - `reason: "compiler-artifact"` whose `target.kind` holds `cdylib`: the
     `.wasm` file in `filenames`.
   - On a failure with no `compiler-message` error: `build.resolve` with
     the last 40 lines of standard error.
6. **Reads** (DEV-S-10): dev reads every new dep-info file of step 4, in both places (make syntax:
   `target: dep dep ...`, with `\ ` for a space in a path). Every path in
   them must lie under the copy folder, the vendor folder, the sysroot or
   `<cache>/target`. Else one `build.reads_outside` for all outside paths ending in `.wit` (for n > 1: `the build read <n> .wit files under <folder>, outside the mod`, `<folder>` their deepest common ancestor) and one for each other path, and dev
   writes no `logic.wasm` (DEV-F-14). rustc lists the files of
   `include_bytes!`, `include_str!`, `include!` and `#[path]` there.
   Relative dependencies resolve from the copy's `logic/` working folder;
   canonicalization resolves `..` and symlinks before checking roots. A
   successful compilation without a mod dependency file is an internal error.
   A path that leaves the copy and lands in another mod's copy in
   `<cache>/build/` (a relative `wit_bindgen::generate!` path such as
   `../../<other>/wit`) stops macro expansion before rustc lists it, so the
   dep-info does not show it: when the rustc errors' `rendered` text names a
   path that is a strict descendant of `<cache>/build/` (normalized; a path starts at the text's start or after whitespace, a quote, a bracket or `:`, and ends, after the cache prefix, at the first character that is not printable ASCII, or at a quote or bracket) but not under this copy, those errors are the
   stale sibling's, and dev gives only `build.reads_outside` for that folder
   (a file whose folder is named too counts once, as the folder), not the
   `build.compile` errors. The diagnostic's file points to the maker's
   `logic/src` directory. Its message names the actual outside path.
   Known limit: a cache sibling has no recorded source provenance, so dev reports its cache path and points `file` to the maker's `logic/src` without guessing a sibling folder.
   A stale sibling with another world gives rustc text that names no path, so when the build fails and that text names none, dev also reads the `path:` string literals of `wit_bindgen::generate!` in the copy's `logic/src/**/*.rs`, resolves each against the copy's `logic/` (the copy's canonical path), normalizes it as text (a literal is never touched on disk; an absolute one may name the copy by either path), and gives the same `build.reads_outside` for each one that leaves the copy.
7. dev copies the `.wasm` to `<mod>/logic.wasm`, then runs
   `watane_pkg::Mod::read(dir)?.check_component()`. Each violation is
   `build.imports`, and dev deletes `<mod>/logic.wasm` again.

### 6.5 Reproducible output (DEV-S-12)

The output holds no path of the device: the copy, the target folder and the
cargo home are under `<cache>` (remapped to `/watane-dev`), the crates under
`<vendor>` (`/vendor`), std under `<sysroot>` (`/toolchain`). The copy path
is `/watane-dev/build/<slug>/` on every device. One codegen unit and no
debug info remove the remaining variation. A `~/.cargo/config.toml` of the
maker is still read by cargo, because it is in a parent folder of the
cache; it is the maker's own choice and can change the output.

## 7. Unit tests

Realises: DEV-F-18, DEV-F-19

### 7.1 Build and run

The shared pipeline checks the mod, builds it (6), runs unit tests (7),
then runs contract tests (8). A mod with `logic.wasm` and no
`logic/Cargo.toml` is prebuilt: dev skips 6 and 7 and never removes its
`logic.wasm`. It still runs contract tests against that component.

1. Under the same per-slug build lock, dev prepares a fresh checked cache
   copy and verified lock as in 6.3–6.4, then runs `cargo test <common> --locked --no-run --target wasm32-wasip2 --message-format json`
   (after 6.4 step 1). Compiler errors: as 6.4 step 5. The test binaries
   are the `executable` fields of `compiler-artifact` messages with
   `profile.test` true. Before compilation dev deletes the old
   dep-info files of 6.4 step 4 under `debug/` instead of `release/`; after compilation the
   reads check of 6.4 step 6 scans the new files before any binary executes.
   An outside read also removes `<mod>/logic.wasm`.
2. dev runs each binary as a `wasi:cli/command` component in Wasmtime:
   - `Config`: `epoch_interruption(true)`. A thread calls
     `engine.increment_epoch()` every 100 ms; the store deadline is
     `WATANE_DEV_UNIT_SECONDS × 10` ticks, with `epoch_deadline_trap()`.
   - `Store` limiter: `StoreLimitsBuilder::new().memory_size(512 << 20)`
     with `trap_on_grow_failure(true)`; shared Wasm memories are disabled.
   - `Linker`: `wasmtime_wasi::p2::add_to_linker_async`, then register
     trapping functions for non-WASI imports, so a call to `watane:host`
     or to a provider traps instead of failing to link. In 48.0.11,
     `define_unknown_imports_as_traps(&component)` also stubs resource
     aliases inside already linked WASI interfaces (for example
     monotonic-clock's `pollable`), causing mismatched resource identities.
     Dev therefore leaves typed WASI instances intact; this grants no
     capability. Unsupported WASI imports fail to link.
   - `WasiCtx::builder()`: args `["test", "--test-threads=1", "--nocapture"]`, stdout and
     stderr each a `MemoryOutputPipe::new(1 << 20)`, no environment, no
     preopened folder, no network (the default denies every address),
     empty stdin. TCP, UDP and IP name lookup are explicitly disabled.
   - `p2::bindings::Command::instantiate_async` then
     `wasi_cli_run().call_run(&mut store).await`.

### 7.2 Reading the output

`--nocapture` sends panic diagnostics to the pipe before an abort; default
libtest capture would lose them. The parser follows the current test across
any intervening stdout from that test until its status or an abort.

libtest prints `running <n> tests`, then `test <name> ... ok|FAILED|ignored`.
On `wasm32-wasip2` a panic aborts the whole binary (panic strategy
`abort`): the output then ends after `test <name> ... `, and stderr holds
`thread '<..>' panicked at /watane-dev/build/<slug>/<file>:<line>:<col>:`
and the message. dev reports:
- each `FAILED` line, and the aborted test, as `test.unit`, with the panic
  message and the location mapped to the mod folder;
- `not_run` = n − passed − failed − ignored;
- the epoch trap as `test.unit_limit` naming the last started test; a
  memory failure as `test.unit_limit`. Reports retain the counts and failed
  test even on a limit. Failure classification is private to `UnitFailure`
  and is not serialized.

Unit failure fixes name the actual failed test, including a limit:
`Fix the unit test <test name>, then run: watane-dev test --json`.
The test/serve pipeline uses this action for its own consumer's `next`,
with the command being run and its `--dir` and `--home` as given (2.4); local
providers retain 9.2's --dir rerun.

## 8. Contract tests

Realises: F-MAKE-3, DEV-F-20, DEV-F-21, DEV-F-22, DEV-F-23, DEV-F-24, DEV-F-48, DEV-F-49, DEV-F-60, DEV-F-61

### 8.1 The file

Every file `tests/*.json` (not in subfolders), in byte order of the name.
Each is one JSON object. Unknown fields are errors.

```json
{
  "fakes": {
    "mods:reading-list/books": {
      "all": ["Dune", "Emma"],
      "add": {"ok": null}
    }
  },
  "steps": [
    {"call": "suggest.next", "returns": "Dune"},
    {"deliver": "events.added", "args": {"title": "Emma"}},
    {"call": "api.add", "returns": 1,
     "emits": [{"event": "changes.counted", "args": {"count": 1}}]},
    {"call": "api.clear", "fails": "trap"}
  ]
}
```

| Field | Meaning |
|---|---|
| `fakes` | Optional. Key: an interface of another package without version (`mods:<slug>/<iface>`); a key with `@` is `test.contract_file`. Value: function name → the JSON value that the fake returns, always. This is `watane_host::Fakes` as it is. Step 9: the key may also be an outlet of the mod's own package, for its collects; the value is the whole joined list, as the host would return it. In an async-model world that fake is still a bare list: the guest gets `ok(list)` or `ok([])` with no fake. A refusal cannot be faked; `{"ok":[...]}` or `{"err":...}` fails as `$.ok: expected list`. the key may also be `watane:host/manage`, the management interface of the host (host 6.10); with no fake its reads return `[]` and `pending`, and its reductions, `open-page` and requests succeed (a request with the ids `r1`, `r2`, ... in call order). The key may also be `watane:host/followed-keys`: fake `list` as `{"ok":[{key,location,compromised},...]}` or `{"err":"no-app"}` / `{"err":"unavailable"}`, with `{"ok":[]}` when absent (host Harness 2.6). The key may also be `watane:host/picked-folder`: fake `list`, `read`, `write`, `remove` or `rename`; without a fake the preview uses a disposable root. The key may also be `watane:host/followed-read`: fake `get` as `{"ok":{"status":200,"body":[...]}}` or a 6.14 error, with `not-eligible` when absent. The key may also be `watane:host/env`: fake `get` and `names` as fixed JSON answers; `get` returns the same fake value for every requested name, while absent fakes see an empty environment. The key may also be `watane:host/timers`; without a fake, `firing-origin` returns `none` (host 19.6). The key may also be `watane:host/agent-access`; fake `ask` to answer a profile question in a contract test (host 19.7), while an unfaked `ask` fails with `no fake` (the trap of host 19.1). The `wasi:http/client` fake waits for the A4 host import. The values of any other fake may hold `{"future": ...}` and `{"stream": [...]}` (below). A fake of a function that an imported interface does not have is `test.contract_file`, naming the function, the interface and its functions (read from the built component's imports). |
| `steps` | Required, at least one. Run in order, on one host, so state carries from step to step. |
| `call` | An export function as `watane.js` names it (`<iface>.<fn>`). Runs as the page. |
| `caller`, `scope` | Optional on a `call` step. `caller` is a mod slug. With it, Harness invokes the export as that named caller for this test call. Optional `scope` is the approved request scope; omitted means no scope. A `scope` without `caller` is invalid. |
| `deliver` | Instead of `call`: a subscription export (`<iface>.<fn>`, the short name of the provider's interface), called as the host calls it for an event. Use the function names in the provider's WIT. In 0.2.0 the subscription may be async and await a fake nested provider call. A missing function reports `no_function` and lists the subscription functions exported by `logic.wasm`. Step 9: for a collect, its `returns` checks the mod's own answer. |
| `args` | Optional, default `{}`: an object by parameter name or an array in order. |
| `returns` | The call must succeed with this value. |
| `fails` | `true`: the call must fail. A string: the call must fail, and `"<code>: <message>"` of the error must contain it (`"not_granted"`, `"trap"`, a word of a panic). |
| neither | The call must succeed; any value. |
| `emits` | Optional. The call must send exactly these events, in this order. `event` is `<iface>.<fn>` for an interface of the own package, or `mods:<slug>/<iface>.<fn>`. `args` is an object by parameter name. A failed call sends none. |
| `manages` | Optional. The call must make exactly these reductions, `open-page` calls and requests of `watane:host/manage`, in this order: `[{"fn": "disable", "args": {"local": "weather"}}]`, with `fn` the WIT function name and `args` by parameter name; reads are not listed. A failed call makes none. It is `watane_host::Outcome.manages` (host 2.6), each `ManageRecord { function, args }` written `{"fn": function, "args": args}`, compared with `json_eq`. |

For a workflow contract run through the Harness, a maker must set
`fakes["watane:host/timers"]["firing-origin"]` to
`{"ok":"local/<own slug>"}`. This opts the Harness into firing the mod's
timers and gives the workflow's first capture the same identity as a call
from its own page. The fake is local to the test; the real host supplies the
resolved identity from the timer row (host 19.6). Without this fake, a
workflow timer request fails promptly and names the missing fake; ordinary
Harness timer requests remain recorded without firing. The fake answers in
ordinary and nested calls too, unlike the real host's top-level firing-only
read, and accepts any WIT-shaped value, even `{"ok":"local/other"}`. A
page-owned `start` may first return `{"future":null}` while the run is
pending; the live page receives a future handle id instead. To assert a
finished result in a JSON contract, expose a mod function that awaits the
`start` future and call that function in a later step. A Rust Harness test
may poll `status` until it is `done` and then rejoin. JSON contracts have no
wait step.

For `watane:host/reader-stream`, `fakes` may give `write` a WIT
result such as `{"err":"timed-out"}` and `reader-ended` a result such as
`{"ok":"reader-gone"}`. The key omits `@0.2.0` as every fake key does.
An actual page detach or drop maps to `reader-gone` in `reader-ended` and
`write`; `detached` is not a WIT case and is refused in a fake result.
Only `write` and `reader-ended` are fakeable; naming `open`, `attach`, `close`
or another function in that key is `test.contract_file` and lists the two
fakeable names. With that key, even an empty object, the host Harness gives
`attach` a synthetic reader number 1 and a finite empty body, written in a
contract `returns` as `{"reader":1,"body":{"stream":[]}}`. Once the step
has read that body, an unfaked `reader-ended` returns `reader-gone`, and an
unfaked `write` returns `reader-gone`. Without the key there is no synthetic
page: `attach` returns `not-page`. An absent fake for a write before `open`
returns `unknown`. A malformed result fails the contract and lists the
possible WIT variant cases. A malformed `write` fake is refused as a one-line
`bad_request` in `test.contract_file`, before the guest runs. Contract fakes
have no effect on a normal preview.

Exactly one of `call` and `deliver`; at most one of `returns` and `fails`.
Values use the JSON encoding of host TECHNICAL 6.9.

**Async functions, futures and streams (0.2.0).** The file format gets no new
step field. It gets three forms of value, which `returns` and the values of
`fakes` may hold at any depth (a record, tuple, `variant`, `result`, `option`
or list), as the page adapter finds them (`spec/design/S434.md` 1.4):
- `call` of an `async func` is a step like any other. The step ends when the
  export returns, and `returns` is its value. A task that the mod spawned
  goes on after that; a later step sees what it did, as a later page call
  would.
- A `future<T>` in a result is written `{"future": <value>}`. The runner
  awaits the future, and the step passes when its resolved value equals
  `<value>`. Cross-boundary future payloads are `list<u8>`.
- A `stream<T>` in a result is written `{"stream": [<item>, ...]}`. The runner
  reads it to its end, and the step passes when the items, in order, equal the
  array. A stream of `u8` is read as chunks: an item is a string, or
  `{"hex": "<bytes>"}` for bytes that are not UTF-8, and each read is one
  item, so a producer that writes in parts is asserted in parts. A future
  returned beside a stream for its end (host 19) is its own `{"future": ...}`
  in the same result.

A step that holds a future or stream in a result is not complete until
every one of them has resolved or ended; a failure of one is the failure of
the step, with the step's `fails` form. A fake that returns a future or
stream is written the same way and is finite, so every handle of a test
ends. The `wasi:http/client` fake is a response record such as
`{"status":200,"headers":{"content-type":"text/plain"},"body":["ab","cd"]}`.
`"read-error":true` makes the read after those body parts fail. With no fake,
the Harness refuses before sending a request.
A contract step sees only the payloads that pkg 4.7 allows in a page-callable
function. The `{"future": v}` and `{"stream": [...]}` forms here are the
contract-test file's own, not the page wire (host TECHNICAL 6.9, which
writes `{"future": <id>}`). These forms are what dev needs from the Harness
(14); host TECHNICAL 2.6 owns the Harness and its fakes, host TECHNICAL 6.9 the JSON
encoding, and their text wins.
For `future<list<u8>>`, `v` is an array of byte numbers; stream chunks accept text or `{"hex":"..."}`.

For a 0.2.0 mod, the host Harness (host TECHNICAL 2.6) runs async exports and
finite future and stream fakes. The `wasi:http/client` fake uses the
response form above.

Known limits: Harness reads a mod's own future or stream without a bound if
the mod never resolves or closes it; dev's runner deadline covers a test run.
The Harness itself has no time limit.

Two values are equal when `json_eq` holds: the same type and members, object members in
any order, numbers by value (`1` equals `1.0`).

### 8.2 The run

After each contract step, dev drains `Harness::take_state_await_warnings()`.
Each observation is paired with the step's `call` or `deliver` handler name
and becomes a warning-class `test.state_await_write` problem. Its message names
the handler, state key and imported package call; its fix says to write the key
and commit before that call or commit, then read the key again afterward. An
overlay of that key permits only the first repair. Host runtime 2.6 and section 7 define
observation and the unchanged conflict baseline. The warning is a report, so
the contract step result and command status do not change.

Not protected:
- R1.1: a warning drained after restart may be labelled `restart`, and observations before `stop_all` are dropped.
- R2.1: observation memory is outside the write budget; Harness reports each key once per segment, and ordinary hosts do not enable observation.
- R2.2: a background task may be attributed to a later step, and marking reads costs O(read keys) per awaited package call in the Harness.

For each file: `watane_host::Harness::open(dir, fakes)` (a new temporary
home with only this mod, fresh state), then each step through
`Harness::call` or `Harness::deliver`, compared by 8.1. An event matches
an `EventRecord` when the function names are equal, the interface names
are equal without their versions (a short `event` name is prefixed with
`mods:<own slug>/`), and the args are `json_eq`. A host error at `open` is
one `test.contract` for the file. `contract::run_steps` takes the call
function as a closure parameter, so its unit tests use a closure instead
of the host. `test.uncovered` warns for each function of each interface
instance that the built `logic.wasm` exports (own interfaces and
subscription interfaces, as `<short iface>.<name>`; dev reads them from the
component as `subscription_names` does) that no `call` or `deliver` of any
file names. `contract_tests` returns these as `Class::Warning` problems in
its problem list, and `test`, `serve`, `install` and `publish` route them
into `warnings` (a local provider's prefixed with `<slug>: `): `ok`, the exit
status and `next` do not change. There is no warning when a file failed to
parse or to open its harness (the step set is then unknown) or when
`logic.wasm` cannot be read.

For an async step, `contract::run_steps` still takes the call function as a
closure; the closure returns the value with each future and stream already
read to its end, in the forms of 8.1, so the unit tests of the comparison need
no host and no runtime.

Call imports are answered by the file's fakes; a missing fake fails the
step with `trap` and `no fake`. Delivery invokes only subscription exports;
a different export or missing function fails with `no_function`. `emits`
compares the events of either kind of step.

Fake function names are checked against the interfaces imported by the built
`logic.wasm`, including functions that the component imports but never calls.
An interface named in `wit/world.wit` but omitted from the compiled imports
cannot be checked this way; reading that WIT for diagnostics needs a parser
change and is left to a later slice. A misspelled `deliver` name includes
the actual subscription functions from the component in its failure.

An open failure is one file-level
`test.contract` Problem; no step failure is recorded since no step ran.
A malformed file reports `test.contract_file` with its file
and, for invalid JSON syntax, its line and column. File errors do not
prevent the remaining files from running.

Contract step failure fixes are `Fix <file> step <n> (<call>), then run:
watane-dev test --json`. A consumer's serve failure uses the same action
with `watane-dev serve --json` for `next`; 9.2's local provider rerun
takes precedence. Those reruns end ` --dir <mod>` and ` --home <home>` as
given (2.4).

## Not designed yet

None: every requirement of FUNCTIONAL has a design above.
