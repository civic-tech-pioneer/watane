# dev: technical specification

How `watane-dev` does what `FUNCTIONAL.md` says. This is the index of `dev`: section 19 maps each
section number to its capability. Sections 13 and 14 are the contract with the other subsystems,
section 15 the test plan. The sibling names used here follow the
`TECHNICAL.md` files of `pkg`, `host` and `app`; section 14 lists every
item.

## 19. Capabilities

Realises: – (the split of `dev` into capabilities; how a reader finds a section)

`dev` is split into capabilities, each with its own FUNCTIONAL and TECHNICAL in its folder. This
index keeps what every capability shares: the crate (1), the command line and its results (2), the
environment and cache (3), the security properties (11), the public Rust API (12), what dev
provides and needs (13, 14) and the test plan with the scenario map (15). A section number lives in
exactly one document of `dev`.

| Capability | Sections | Code | Depends on |
|---|---|---|---|
| [make](make/TECHNICAL.md) | 4, 5, 6, 7, 8 | `src/template.rs`, `src/check.rs`, `src/allowlist.rs`, `src/toolchain.rs`, `src/builder.rs`, `src/unit.rs`, `src/contract.rs`, `src/json_eq.rs`; `template/`, `allowlist/`, `durable/` | the index |
| [home](home/TECHNICAL.md) | 9, 10, 10.1, 10.2, 10.3 | `src/preview.rs`, `src/preview/unix.rs`, `src/api.rs`, `src/deps.rs`, `src/build_on.rs`, `src/bin/fake-watane.rs` | make (the test pipeline) |
| [share](share/TECHNICAL.md) | 10.4, 10.4.1, 10.4.2, 15.4 | `src/share.rs`, `src/bin/fake-gh.rs` | home (`publish`, the verified package of `new --from`) |
| [release](release/TECHNICAL.md) | 10.3.1, 10.4.3 | `src/pins.rs`, `src/release.rs` | make and home (the commands run on the stage) |
| [fakes](fakes/TECHNICAL.md) | 18, 15.5 | `src/scripted.rs`, `src/scripted_format.rs`, `src/preview/openai.rs`, `src/bin/fake-claude.rs`, `src/bin/scripted-responses.rs` | home (`serve` offers them to a preview) |

Rules: a capability uses another only through what the other's FUNCTIONAL offers; the command line
(2) and the outcome types are shared by all; no capability reaches into another's modules.

## 1. Crate and layout

Realises: – (the crate that holds dev)

One crate at the root of this folder: package `watane-dev`, lib
`watane_dev`, binary `watane-dev`. Rust edition 2024, Rust 1.100 or newer
(the 0.2.0 async guest target and Wasmtime 51).

```text
dev/
  Cargo.toml
  src/main.rs           call cli::main_with on the process's arguments and stdout, exit
  src/lib.rs            the modules below, all `pub`
  src/cli.rs            clap types; main_with (2.5); run(Cli) -> Outcome; one fn for each command
  src/outcome.rs        Outcome, Problem, Code, Class; JSON and text output
  src/doctor.rs         report every environment gap without stopping early
  src/env.rs            the cache folder and the limits
  src/template.rs       the embedded template; `new`
  src/check.rs          pkg rules plus the builder constraints
  src/allowlist.rs      the embedded allowlist; find and verify the vendor folder
  src/toolchain.rs      find cargo, rustc and the sysroot; check the target
  src/builder.rs        copy, lock, cargo build, dep-info check, logic.wasm
  src/unit.rs           build the unit tests; run them in Wasmtime
  src/contract.rs       the contract test file; run it on the host Harness
  src/json_eq.rs        equality of two JSON values for tests
  src/deps.rs           `add <mod folder>`; .watane-dev.json; local and released providers in order
  src/pins.rs           `watane.lock`, the keyless helper, the stage of a managed project, `deps sync` (10.3.1)
  src/build_on.rs       `new --from`, `add --release`, released providers in the cache (10.1)
  src/share.rs          git and gh child processes; `publish --push`; the fork of `new --from` (10.4)
  src/api.rs            the local API client; find a running host
  src/preview.rs        `serve`; find the program `watane`
  src/bin/fake-watane.rs  a fake host for tests (feature `fake-host`)
  src/bin/fake-gh.rs    a fake `gh` for tests (feature `fake-host`, 15.4)
  src/bin/fake-claude.rs  a fake `claude` (feature `fake-claude`, 18.2)
  src/bin/scripted-responses.rs  `ScriptedResponses` as a program (feature `fake-claude`, 18.3)
  src/scripted_format.rs  script file types used by serve and the scripted program (18.3)
  src/scripted.rs       `ScriptedResponses`, the Responses server and its judge origin (feature `fake-claude`, 18.3)
template/               the files of a new mod (section 4)
allowlist/Cargo.toml    the allowlist: direct crates, exact versions
allowlist/Cargo.lock    the allowlist: the full closure, with checksums
allowlist/lib.rs        empty; makes `allowlist/` a crate for `cargo vendor`
allowlist/vendor/       made by scripts/vendor.sh; not in git
scripts/vendor.sh       cargo vendor of the allowlist
tests/                  integration tests (section 15) and tests/fixtures/
```

`.gitignore`: `/target`, `/allowlist/vendor`.

### 1.1 Cargo.toml

```toml
[package]
name = "watane-dev"
version = "0.1.0"
edition = "2024"
license = "MIT OR Apache-2.0"
rust-version = "1.95"
publish = false

[features]
default = ["fake-host", "fake-claude"]
fake-host = ["dep:tiny_http"]
fake-claude = ["dep:rustls", "dep:rcgen", "dep:base64"]

[lib]
# No doc examples: skip the rustdoc pass of every `cargo test`.
doctest = false

[dependencies]
tiny_http = { version = "0.12", optional = true }
watane-pkg = { path = "../pkg" }
watane-host = { path = "../host" }
clap = { version = "4", features = ["derive"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
toml = "1"
semver = "1"
blake3 = "1.8"
ureq = { version = "3", default-features = false, features = ["json"] }
wasmtime = { version = "=51.0.1", default-features = false, features = ["component-model", "component-model-async", "cranelift", "runtime", "std", "threads", "wat"] }
wasmtime-wasi = { version = "=51.0.1", default-features = false, features = ["p2"] }
rustls = { version = "0.23", default-features = false, features = ["ring", "std", "tls12"], optional = true }
rcgen = { version = "0.14", default-features = false, features = ["ring", "pem"], optional = true }
base64 = { version = "0.22", optional = true }
workspace-hack = { version = "0.1", path = "../workspace-hack" }

[target.'cfg(windows)'.dependencies]
find-msvc-tools = "0.1.15"

[dev-dependencies]
tempfile = "3"
# the https client of the tests of 18.3; the system roots of DEV-S-61
reqwest = { version = "0.12", default-features = false, features = ["blocking", "rustls-tls-manual-roots"] }
rustls-native-certs = "0.8"
watane-host = { path = "../host" }   # scripted_host.rs: debug-only test routing to ScriptedResponses (host 19.9)
tokio = { version = "1", default-features = false, features = ["rt"] }   # a runtime for Host::install, which is async
# the oracle of fake-claude's tests: the kernel's own types read every line it writes (18.1)
claude-codes = { version = "=2.1.330", default-features = false, features = ["types"] }

[[bin]]
name = "fake-watane"
path = "src/bin/fake-watane.rs"
required-features = ["fake-host"]

[[bin]]
name = "fake-claude"
path = "src/bin/fake-claude.rs"
required-features = ["fake-claude"]

[[bin]]
name = "fake-gh"
path = "src/bin/fake-gh.rs"
required-features = ["fake-host"]

[[bin]]
name = "scripted-responses"
path = "src/bin/scripted-responses.rs"
required-features = ["fake-claude"]

[lints]
workspace = true
```

The feature `fake-claude` (18.1) is on by default. Unlike
`fake-host`, it stays in the distribution build: the programs
`fake-claude` and `scripted-responses` ship in the release (18.1).
`[dev-dependencies]` also gain a TLS client (`reqwest` with rustls, and
`rustls-native-certs` for the system roots) for the tests of 15.5 and 18.3.

Distribution builds use `cargo build --release --no-default-features
--features fake-claude` to omit the fake host and keep the agent layer
fakes (18.1). Default builds include it so integration tests need no feature flag.

Version notes:
- `toml` and `semver` read the mod's manifests; direct `wasmtime`
  dependencies run unit tests as Wasm.
- `wasmtime` and `wasmtime-wasi` are the versions of `watane-host` (51).
  The APIs used in section 7
  (`component::Linker::define_unknown_imports_as_traps`,
  `wasmtime_wasi::p2::add_to_linker_async`, `p2::pipe::MemoryOutputPipe`,
  `WasiCtx::builder`, `Store::epoch_deadline_trap`, `StoreLimitsBuilder`)
  exist in 51.0.1; the unit runner enables component-model async so it can
  load tests generated from a 0.2.0 async world.
- `ureq` without default features has no TLS. dev's own client speaks only
  to loopback over plain HTTP and needs none; the https tests of the fakes
  (15.5) use a TLS client in `[dev-dependencies]`, and `scripted-responses`
  has the TLS server (`rustls`) of feature `fake-claude`.
- `toml` 1.x has `toml::from_str` and `toml::Table`.

## 2. The command line

Realises: F-MAKE-5, DEV-F-1, DEV-F-2, DEV-F-3

```text
watane-dev [--json] [--dir <path>] <command>
  new <slug>                 --dir is the new folder; default ./<slug>
  check
  test [--home <path>]
  serve [--stop | --script <file>] [--home <path>] [--followed-keys-fixture <file>] [--followed-read-fixture <file>] [--env-fixture <file>] [--caller-scope-fixture <file>]
    [--profile-manager-answer allow|deny] [--profile-access-answer allow|deny]
    [--profile-change-answer allow|deny]
  doctor
  add <mod folder>
  install [--home <path>] [--wait <seconds>]
  publish [--no-source] [--home <path>] [--wait <seconds>]
  search [<text>...] [--publisher <key>] [--interface <name>] [--home <path>]
  new [<slug>] --from <link> [--home <path>]
  add --release <link or release> [--home <path>]
  deps sync [--offline]                                             
  deps update --watane <version> [--offline]
  publish --push [--owner <account>] [--no-source] [--home <path>] [--wait <seconds>]
  release [--resume <request-id>]                                  
```

- `--help` describes every command, positional argument and option. `serve --stop`
  stops the preview and deletes its data; its help states this before use.
- `--json` and `--dir` are global (`clap` `global = true`). `--dir` is the
  mod folder, default the current folder. dev canonicalizes it.
  `search` accepts `--dir`, ignores it (section 10) and hides it from its help.
- `test` and `serve` take `--home` (help `Home of the running watane app`) only to
  name the app in reruns: the `mod.release_provider_missing` fix carries it
  (7.2, 9.3). `serve --stop` accepts and ignores it. Nothing else changes.
- `--wait` defaults to 600 seconds: the time that the participant has to
  answer in the app.
- With `--json`, standard output holds exactly one JSON object and a
  newline. Standard error may hold progress lines, for people only. Before
  release compilation, write one `building <slug>` line to stderr.
  Unit compilation adds no line; cold and warm builds use the same text
  without a timing hint. stdout remains the single result object.
- Without `--json`, dev prints text for people (2.3). The text is not a
  contract.

### 2.1 The result envelope

Every command, also a failed one, prints this object:

```json
{
  "schema": 1,
  "command": "test",
  "ok": false,
  "dir": "/abs/path/of/the/mod",
  "result": {},
  "errors": [],
  "warnings": [],
  "next": "watane-dev serve --json"
}
```

| Field | Type | Meaning |
|---|---|---|
| `schema` | integer | 1. Raised on an incompatible change. |
| `command` | string | `new`, `check`, `test`, `serve`, `doctor`, `add`, `install`, `publish`, `search`. `new --from` is `new`; `add --release` is `add`. |
| `ok` | bool | `errors` is empty. |
| `dir` | string or null | The mod folder; null when the command has none (`doctor`, `search`). |
| `result` | object or null | 2.4. Present also on a failure, where a part ran. |
| `errors` | array of Problem | Empty when `ok`. |
| `warnings` | array of Problem | Never change `ok` or the exit status. |
| `next` | string or null | The command that a maker usually runs next. Every refusal has a `next`: when no more specific follow-up applies, it is the first error's fix, or `watane-dev test --json` when that error has no fix. An argument error (`usage.args`) is such a refusal. |

A Problem:

```json
{"code": "build.compile", "message": "cannot find value `x` in this scope",
 "file": "logic/src/lib.rs", "line": 12, "column": 5, "fix": null}
```

`dir` and absolute paths in `next` use the same canonical spelling for every
command (on macOS `/tmp/x` becomes `/private/tmp/x`). For a path that does
not exist yet, resolve its existing ancestor and retain the missing suffix.
This applies equally to explicit paths and defaults.

`file` is relative to the mod folder when it is inside it, else absolute.
`file`, `line`, `column` and `fix` are null when unknown.

### 2.2 Exit status and error codes

The exit status is the class of the first error; 0 when there is none.

| Class | Status | Meaning |
|---|---|---|
| Mod | 1 | The mod must change. The agent fixes its files. |
| Usage | 2 | The command was used wrongly. |
| Env | 3 | The device lacks something. A person or a command fixes it. |
| Refused | 4 | The host or the participant said no, failed, or did not answer. |
| Internal | 5 | A fault of dev, or an I/O error. |

| Code | Class | When | Message (template) | Fix |
|---|---|---|---|---|
| `usage.args` | 2 | clap rejects the arguments, or a template destination has no parent folder | clap's error text without its leading `error: ` and without its usage and help lines, on one line (`the following required arguments were not provided: <PROVIDER>`); with no command, `no command given: watane-dev needs one of new, check, test, serve, doctor, add, install, publish, search, deps, release` | `watane-dev --help` for clap failures; `next` is the same text. For the missing parent, see 2.4. |
| `usage.not_a_mod` | 2 | the folder has no `mod.toml` | `<dir> is not a mod folder: it has no mod.toml` | `Run the command in a mod folder, or pass --dir <folder>. Create a mod with: watane-dev new <slug>` |
| `usage.slug` | 2 | `watane_pkg::Slug::from_str` refuses it | `"<s>" is not a valid slug: <pkg reason>` | `Use lowercase words of letters and digits joined by "-", each starting with a letter, at most 40 bytes, not a WIT keyword. Example: reading-list` |
| `usage.exists` | 2 | `new` into an existing path | `<path> exists` | `Choose another slug, or pass --dir <new folder>` |
| `usage.provider` | 2 | `add`: the path is not a mod folder (missing, or no `mod.toml`). A provider that has a `mod.toml` but does not read as a mod is not this code: `add` reports `check::mod_problems` of its `ModError` (class 1) | `<path> is not a mod folder`, plus ` (<canonical path> has no mod.toml)` when the folder exists under another name | for a relative `<path>`: `A relative provider folder is read from the current folder, not from --dir. Run add in the provider's folder or pass its absolute path`; else — |
| `env.toolchain` | 3 | no rustup, no cargo, no rustc | `no Rust toolchain found: <detail>` | `Install rustup with your package manager, then run: rustup default stable` |
| `env.no_wasm_target` | 3 | the sysroot has no `wasm32-wasip2` | `the Rust toolchain at <sysroot> has no wasm32-wasip2 target` | `rustup target add wasm32-wasip2` |
| `env.allowlist` | 3 | the vendor folder is missing or differs from the allowlist | `the crate allowlist at <path> is missing` / `... differs from the allowlist of this watane-dev: <detail>` | `'<abs dev>/scripts/vendor.sh' '<path>'` (6.2; no export needed); a resolved logic crate outside the allowlist: `Reinstall watane-dev, or set WATANE_DEV_VENDOR` |
| `env.watane_missing` | 3 | the program `watane` is not found | `the program watane was not found (<where>)` | `Install watane, or set WATANE_BIN to the program` |
| `env.preview_start` | 3 | the preview host printed an error, exited, or gave no ready line in 30 s | `the preview did not start: <host error or last 20 log lines>` | `Read <log path>` |
| `env.preview_start` | 3 | `serve` or `serve --stop` on Windows | `preview is unavailable on Windows because it requires Unix process-group controls` | `Run watane-dev serve on Linux or macOS; on Windows, watane-dev test still builds and tests the mod` |
| `preview.followed_keys_fixture` | 2 | `serve --followed-keys-fixture` names a missing, invalid, empty-key or duplicate-key JSON file | `<absolute file>: <reason>` | `Correct <file>: a JSON array of {key, location?, compromised} with unique non-empty keys, then run: <rerun>` |
| `preview.env_fixture` | 2 | `serve --env-fixture` names a missing or invalid JSON object, including invalid or duplicate names | `<absolute file>: <reason>` | `Correct <file>: a JSON object of valid environment names to string values with no duplicate names, then run: <rerun>` |
| `preview.caller_scope_fixture` | 2 | `serve --caller-scope-fixture` names a missing or invalid JSON object, duplicate provider, invalid name or scope | `<absolute file>: <reason>` | `Correct the caller-scope fixture, then run: <rerun>` |
| `env.host_not_running` | 3 | no `run.json`, no answer, a preview in that home, or a home host with no app | `no watane app runs for the home <home>` (or the specific cause) | `Start the watane app, then run: <rerun>`; for a home with a missing ancestor, `Pass --home the folder that the watane app uses (<missing> does not exist), then run: <rerun with its --home value replaced by the literal <folder>>`. `<rerun>` is the command's own rerun (2.4), for publish too; `next` is `<rerun>` for every command that needs the app (install, publish, search, `add --release`, `new --from`), and for `test` and `serve` the command of the fix without its `Start the watane app, then run: ` |
| `mod.invalid` | 1 | each `pkg` `Violation`, a visible name that vanishes during dev's file scan (5.1), or a local link-plan mismatch | `[<rule>] <message>` for a violation, with its `file`; preserve wit-parser `--> <file>:<line>:<col>` locations when present, using the more specific WIT file relative to the mod. A link mismatch names the consumer and provider when known. | For a link mismatch: `Re-add the local provider with: watane-dev add <provider folder> --dir <consumer folder>; then update your code to the provider's interface; then run: <rerun>`. A provider that declares an outlet but never calls it gets `Call the outlet from the provider's code, then run: watane-dev test --json --dir <provider folder>`. A missing outlet function names both that code fix and re-add in case it was removed or renamed in the provider's WIT. Duplicate local slugs get a `Keep one local provider` fix naming both folders. |
| `mod.cargo_key` | 1 | a key of `logic/Cargo.toml` outside 5.2 | ``logic/Cargo.toml: `<key>` is not allowed`` | `Remove it. Allowed: <list>` |
| `mod.dependency` | 1 | a dependency outside the allowlist, or of a refused form | ``dependency `<name>` is not in the allowlist`` / `... must be a version requirement` / `... requires <req>, the allowlist has <version>` | `Use only: <direct crates with versions>` |
| `mod.logic_file` | 1 | a file of `logic/` outside 5.3 | `logic/build.rs is not allowed: the builder runs no build script` (one text for each kind) | `Remove <file>` |
| `mod.symlink` | 1 | a symbolic link in the mod folder | `<file> is a symbolic link` | `Replace it with a file` |
| `mod.no_contract_tests` | 1 | a logic part and no `tests/*.json` | `the mod has a logic part and no contract test` | `Add tests/<name>.json (see AGENTS.md)` |
| `mod.self_dependency` | 1 | `add` of the mod itself | `a mod cannot depend on itself` | `Pass the folder of another mod to add` (for `add --release`: `Pick the link or release of another mod, then run: watane-dev add --release <link> --dir <canonical mod folder>[ --home <resolved home>]`; `<link>` is literal, `--home` only when given) |
| `mod.dependency_cycle` | 1 | the local providers make a cycle | `<a> -> <b> -> <a> is a cycle` | From `add`: `Do not add <provider slug>: it already depends on this mod`. From traversal: `Remove mods:<slug> from deps.json and wit/deps/<slug>/ in <absolute folder>` (without ` and wit/deps/<slug>/` when that folder does not exist) for the edge that closes the cycle. |
| `mod.provider_missing` | 1 | a local provider has no folder in `.watane-dev.json`, or the folder is gone | `the local provider <slug> has no known folder` | `Run: watane-dev add <folder of <slug>> --dir <absolute folder of the mod whose deps.json names it>, then run: <rerun>` (`<rerun>` the command's own, 2.4) |
| `build.resolve` | 1 | cargo cannot resolve with the allowlist | cargo's text | `Use only the crates and features of the allowlist: <list>, then run: <rerun>` |
| `build.compile` | 1 | each rustc error | the rustc message, with its location | `Correct the Rust error at the reported location, then run: <rerun>` |
| `build.reads_outside` | 1 | the compiler read a file outside the folders of 6.4 step 6 | `the build read <path>, outside the mod`; for n > 1 outside `.wit` paths, one problem: `the build read <n> .wit files under <folder>, outside the mod` | `Remove the include_bytes!, include_str!, include! or #[path] that names it`; for a path ending in `.wit`: `Point wit_bindgen::generate! in logic/src at this mod's own wit/ folder (path: "../wit"), not at <path>` (`<folder>`, their deepest common ancestor, for n > 1); each ends `, then run: <rerun>` |
| `build.imports` | 1 | each `Violation` of `Mod::check_component` | `[component] <message>` | — |
| `test.unit` | 1 | each failed unit test | the panic message | — |
| `test.unit_limit` | 1 | a unit test binary passed the time or memory limit | `unit tests stopped at <test> after <n> s` / `... used more than 512 MiB` | — |
| `test.contract_file` | 1 | a test file does not parse or has a wrong field | serde's text, or the field | `See the contract test form in AGENTS.md` |
| `test.contract` | 1 | each failed contract step | `<file> step <n> (<call>): expected <x>, got <y>` | — |
| `test.state_await_write` | warning | contract handler writes a key read before an awaited package call | `<handler> reads state key \`<key>\` before awaiting \`<call>\` and writes it afterward` | `Write \`<key>\` and commit before awaiting \`<call>\`, or commit, then read \`<key>\` again after it`; for an overlaid key: `Write \`<key>\` and commit before awaiting \`<call>\`` |
| `publish.version_exists` | 1 | the app already published this slug and WIT package version, or POST races with another publish (409 `version_exists`) | `<slug> <version> is already published as <release>; its link is <link>`; if null: `...; it has no link yet: set your site's URL in the watane app`; for POST: the app's message unchanged | `This version is already published. To publish changes, raise the version in wit/world.wit, then run: <rerun>` (file `wit/world.wit`) |
| `publish.provider_version` | 1 | 9.7.1: a user of a local provider in the publish order names, in `wit/deps/<slug>/`, another version than the provider folder holds | `<user slug> depends on <slug> <deps version>, and the folder <absolute provider folder> holds <slug> <folder version>` | `Run: watane-dev add <provider folder> --dir <user folder>, then run: <rerun>` |
| `usage.no_source` | 2 | `new --from` of a release whose package holds no source | `the release <ReleaseRef> holds no source (no logic/Cargo.toml, logic/src/ or tests/)` | `Build on a release that includes its source, or make a new mod that depends on this one: watane-dev new <slug, or my-<release slug> when none given or it equals the release slug> --dir <canonical destination folder, quoted> && watane-dev add --release <link or ReleaseRef as the maker passed it, quoted> --dir <same folder>[ --home <resolved home>]` |
| `mod.release_provider_missing` | 1 | a provider named with a publisher in legacy `deps.json` (10.1) has no cached package, or a locked provider package or its evidence is absent from the cache (10.3.1) | `the provider <ReleaseRef> is not in the cache of watane-dev` | With `watane.lock`: `Run: watane-dev deps sync --dir <canonical mod folder>`. For the legacy flow in 10.1: `Start the watane app, then run: watane-dev add --release <ReleaseRef>`, plus ` --dir <canonical mod folder>` when `serve` was given `--dir` and ` --home <resolved home>` when given `--home` |
| `deps.lock_invalid` | 1 | bad lock, a locked graph that disagrees with the verified packages or with the maker's world, or an unresolved WIT import (10.3.1) | `cannot use <path>: <cause>`; the cause names the field or the pin | `Correct the named pin in watane.lock (or restore it from version control), then run the command again` |
| `env.deps_platform` | 3 | the running dev version or actual host WIT does not match the applicable pin, or the helper `watane-fetch` is missing (3) | `watane-dev <actual-version> supplies host WIT sha256 <actual-digest>, expected watane-dev <required-version> with host WIT sha256 <required-digest>` (omit both digest clauses if no digest has been pinned yet) | give the runnable setup and retry command of 10.3.1 for the platform and required version |
| `env.deps_cache_locked` | 3 | helper returns `Locked` (dist 5.7.1) | `the release-input cache at <path> is locked` | retry after its owner exits, or use a separate cache root |
| `deps.unavailable` | 3 | a requested online channel or package cannot be read and no verified cache can satisfy it; not produced yet: the helper does not tell unreachable from invalid, so its exit 3 is `deps.verification_refused` (10.3.1) | `cannot read provider <ReleaseRef>: <cause>` | restore the site or populate the verified cache and retry |
| `deps.verification_refused` | 4 | helper exits 3: it rejects signature, identity, release, withdrawal, fork or package evidence, or cannot read the channel; or the package bytes it returns do not have the locked package id | `cannot verify provider <ReleaseRef>: <cause>` (the helper's stderr) | verify the source or explicitly select a usable published release |
| `release.target` | 1 | invalid or missing local controller or source selection | `cannot release <mod>: invalid <field>: <cause>` | select the configured controller or a valid source revision |
| `release.denied` | 4 | controller refused dispatch or release | `release request <request-id> was refused: <cause>` (use `release request was refused: <cause>` without an id) | correct the reported cause before retrying |
| `release.incomplete` | 4 | run or public read-back stopped with a resumable request | `release request <request-id> stopped at <stage>: <cause>` | `Run: watane-dev release --resume <request-id> --dir <canonical mod folder>` |
| `env.git_missing` | 3 | `publish --push` finds no `git` on `PATH` (10.4) | `the program git was not found on PATH` | `Install git, then run: <rerun>` |
| `env.gh_missing` | 3 | `publish --push` or `release` finds no `gh` on `PATH` | `the GitHub CLI gh was not found on PATH`, followed for `publish --push` by `; publish --push creates repositories with it` | `Install the GitHub CLI (gh), ask the person to run: gh auth login, then run: <rerun>` |
| `env.gh_auth` | 3 | `gh` authentication for `publish --push` or `release` is absent or expired | `gh is not logged in: <gh's last stderr line>` | `Ask the person to run: gh auth login (dev never logs in for them), then run: <rerun>` |
| `env.git_identity` | 3 | `git var GIT_COMMITTER_IDENT` fails in the mod folder | `git has no name and email for commits: <git's last stderr line, without its guess (got 'user@host...')>` (no colon when stderr is empty) | `Ask the person to run: git config --global user.name "<name>" and git config --global user.email "<email>", then run: <rerun>` |
| `publish.origin_differs` | 1 | the mod folder's git remote `origin` is not the `repository` of `mod.toml`, or there is no `repository` | `the mod folder's git remote origin is <url>, and mod.toml names <repository, or no repository>` (file `mod.toml`) | `Set repository in mod.toml to the https URL of the origin repository, or change the origin with: git -C '<dir>' remote set-url origin <repository>; then run: <rerun>` |
| `publish.repository_exists` | 1 | `<owner>/<slug>` exists on GitHub, is not empty, and `mod.toml` names no repository | `https://github.com/<owner>/<slug> exists and holds commits that watane-dev did not push for this mod` (file `mod.toml`) | `Set repository in mod.toml to the https URL of an empty or new repository for this mod, then run: <rerun>` |
| `publish.push_failed` | 4 | a git or gh command of 10.4.1 failed | `<command> failed in <folder>: <git's or gh's last 5 non-empty stderr lines, a repeated leading "remote: " collapsed to one, trailing whitespace trimmed>` | `<the failed command and the rest of its list>`, shown without dev's transfer guard flags (`-c http.lowSpeed*`), which dev still passes to git |
| `host.declined` | 4 | the host answers with error code `refused` | install: `The person declined installing <slug> in their watane app`; publish: `The person declined publishing <slug> from their watane app` (or the mod folder) | `The person declined in the app. Ask them, then run: <rerun>` (install and publish; the rerun as given) |
| `host.refused` | 4 | 4xx or other non-5xx error answers of the host or app; fetch 502 `fetch_failed` is also a refusal | `[<code>] <message>` | — |
| `host.failed` | 4 | app 5xx, except 503 `unavailable` and fetch 502 `fetch_failed` | `[<code>] <message>` | `The watane app failed on this request; ask the person to read the watane app's log, then run: <rerun>` |
| `host.no_answer` | 4 | `--wait` passed | `no answer from the home host in <n> s` | `Run again with a longer --wait: <rerun with --wait doubled>`; the wait in force is `--wait`, or 600 when none was given, so without `--wait` the rerun carries `--wait 1200`. If the person approved meanwhile, publish reports the release and its link on retry |
| `internal` | 5 | anything else | the error chain | `Check the paths and permissions, then run: <rerun>` |

App 503 `unavailable` is `env.host_not_running` with message
`the watane app of <home> runs but could not open its data: <app message>`
and fix `Ask the person to restart the watane app, then run: <rerun>`.
Other app 5xx use `host.failed` as above; fetch 502 `fetch_failed` follows 10.1.
4xx keeps its existing refusal code and fix.

A fix that asks for a retry ends `then run: <rerun>` with a complete runnable
command (2.4), never in "run this command again": `env.host_not_running`, 503
`unavailable`, `host.failed`, a package that does not match the request, a
fetch with no answer (`Check that the watane app is running, then run: <rerun>`)
and fetch 502 `fetch_failed` (`Check the link and that its publisher's site is
reachable, then run: <rerun>`). cli.rs builds the rerun once per command and
hands it to `Client::for_app`. The reruns: install's of 9.6; search's (10); `add
--release`: `watane-dev add --release <link> --json --dir <dir>[ --home <h>]`;
`new --from`: `watane-dev new [<slug>] --from <link> --json [--dir <dir>][ --home <h>]`.
Publish's rerun is the canonical one of 9.7 (with `--push`, `--owner`,
`--no-source` and `--wait` as given). The fix of a request the app never
answers (`host.no_answer` outside `--wait`) is `Check the preview log, then run:
<rerun>`; the one of a `--wait` that ran out is the longer-wait rerun above;
the fix of any other `host.refused` the app gives is `The watane app could not
complete this command; ask the person to check the watane app, then run: <rerun>`.
A fix made where the command is not known (`build.compile`, `build.resolve`, `build.reads_outside`,
`internal`) is written without its ending, and cli.rs ends it `, then run:
<rerun>` with the command as given (`--dir` and `--home` only as given). A local
provider's failure is the exception: its fix and `next` are already one command,
the provider's own `watane-dev test --json --dir <provider>`, and stay so. A
`test`, `serve`, `install` or `publish` that fails before any build (a check
error with a prose fix) ends its fix and `next` the same way, with its own rerun. `check` and `new`
`next` keep the `--dir` they were given; the `next` of `search` keeps a filter
value that starts with `-` as `--publisher=-x` (the `=` form), so it parses back.

For `publish --push`, `<rerun>` is the canonical publish rerun of 9.7 with `--push`.
A `mod.invalid` from a pkg `mod-toml` violation whose message starts with
`` `repository` `` (pkg 4.2) gets the fix `Set repository in mod.toml to the
https URL of the mod's git repository (for example
https://github.com/<owner>/<slug>), or remove the line`; when the mod's own slug is
readable from `wit/world.wit`, `<slug>` is that slug.
A `mod.invalid` from a pkg `mod-toml` violation whose message starts with
`` `judge` `` (pkg 4.2) gets the fix `Set judge in mod.toml to true only
for the mod that keeps the judge key, with its host under [http] hosts; a mod
that uses a judge does not carry it: remove the line and import the judge
mod's interface (watane-dev add)` (D005 as narrowed). A valid `judge = true` is accepted by
`check`, `test`, `serve`, `install` and `publish` with no problem, and dev
keeps the line wherever it rewrites `mod.toml` (`share`, `new --from`).

Warning codes (`new.fork_unavailable`,
`new.fork_differs` and `publish.fork_unavailable` are those of 10.4.2): `new.prebuilt_renamed` (a renamed derivative
keeps prebuilt logic without `logic/Cargo.toml`; message and fix in 10.2),
`mod.provider_preview_only` (`add` placed a 0.1.0 provider beside a 0.2.0
mod for preview; message says its interfaces cannot be imported),
`publish.provider_unlisted` (the app's
publish answer has `listed: false` for a provider; message `<key>/<slug> is
not listed in your channel, so people who install <slug> need a channel or
an index that names where it is published`, fix `Ask the person to list
<key>/<slug> in their own index in the watane app`), `ui.external` (a file of `ui/` names an `http://` or
`https://` URL in `src`, `href`, `import` or `fetch(`; the content policy of
the host blocks it), `ui.inline_script` (`ui/*.html` holds a `<script>`
without `src`; the content policy blocks it), `test.uncovered` (the
built `logic.wasm` exports a function that no contract step names; message
`<short iface>.<function> is exported and no contract step calls it`, fix
`Add a step that calls <short iface>.<function> to a file in tests/`; one per function), `preview.fake_claude_missing` (step 11: `serve` or `doctor`
found no `fake-claude`; message `the program fake-claude was not found (<where>); a preview cannot start Claude Code`, fix `Install watane-dev with its agent layer fakes, or set WATANE_FAKE_CLAUDE to the program`),
`preview.scripted_openai_missing` (`serve` used the ordinary preview because
automatic scripted Responses setup was unavailable, 18.4),
`preview.judge_grant_missing` (a scripted judge is configured but no served mod
has the matching HTTP grant, 18.4), `preview.previous` (a
`serve` refused by the test pipeline while a preview for that folder still
answers; message `the preview at <page url> still serves the previous build`
(the API URL only when the served mod has no page),
fix `Fix the errors, then run: watane-dev serve --json`, plus the `--dir` and
`--home` of the command as in 2.4). Warnings never
change `ok` or the exit status.

For a violation in managed `deps.json`, `wit/deps/` or `.watane-dev.json`,
the fix names an author action rather than telling the agent to edit that
file. For an unused provider the message is `deps.json lists mods:<slug> but
wit/world.wit imports none of its interfaces`; for an own provider it is
`deps.json lists this mod itself as mods:<slug>`. For an unused provider:
import its interface in `wit/world.wit`, or
ask before deleting `wit/deps/<slug>/` and `mods:<slug>` from `deps.json`.
For an own provider the fix is `Ask before deleting wit/deps/<slug>/ and
mods:<slug> from deps.json: a mod cannot depend on itself`, or, when
`wit/deps/<slug>/` does not exist, `Ask before deleting mods:<slug> from
deps.json: a mod cannot depend on itself`. dev passes both
messages through from pkg. If pkg instead reports the own slug as unused
(including a deps.json-only entry with no copied WIT), dev compares it with
the mod's own WIT declaration and uses the self-dependency fix, never the
import advice. For `wit/deps/<folder> holds this mod's own package mods:<slug>`,
use `Ask before deleting wit/deps/<folder>/: a mod cannot depend on itself`:
the folder comes from the violation's file, even when it differs from the slug.
pkg flags only `wit/deps/<own slug>`; a copy under another folder reaches dev
as the `[wit]` error ``package `mods:<own slug>@<version>` is defined in two
different locations`` (file `wit/world.wit`). dev then finds the
`wit/deps/<folder>` whose WIT declares `package mods:<own slug>` and reports
it as the violation above: file `wit/deps/<folder>`, message `[provider]
wit/deps/<folder> holds this mod's own package mods:<own slug>`.
There is no dependency-removal command today. Other managed dependency
violations point to `watane-dev add <provider folder>` to refresh the files.

### 2.3 Text output

For each error: `error[<code>]: <message>`, then `  --> <file>:<line>:<column>`
and `  fix: <fix>` when known. The same for warnings with `warning[...]`.
Then one line `<command>: ok` or `<command>: failed`, the main fields of
`result` as `key: value` lines, and `next: <next>`.
Nested objects emit one line per field with dotted keys (for example
`allowlist.vendor: /abs/vendor`, `toolchain.wasm32_wasip2: true`). Lists
of objects emit indexed dotted keys, one field per line (for example,
`pages.0.slug: x`, `pages.0.url: http://x.localhost/`). Lists of plain values
join with `, `; an empty list prints `none` (for example,
`calls: none`). Strings are unquoted, null is `missing`, and
booleans and numbers use their plain text. No JSON containers or quotes
are added to these values. For `add --release`, show the release and omit its
null local `path`. JSON keeps the null field.
In text output, remove the unquoted `--json` command option from `fix` and `next`, so a
person following them sees text again. The JSON envelope keeps its exact
`fix` and `next` values.
Text mode escapes control characters in dynamic message, file, fix, result and next text using Rust `escape_default` (for example `\n`, `\t`, `\u{0}`), and escapes U+2028 and U+2029 as `\u{2028}` and `\u{2029}`. A mod-supplied name cannot add a text line; JSON preserves the original strings. An unmatched quote in prose before `then run: watane-dev ...` may leave `--json` in the text-mode rerun; the command still runs correctly.
Known limits: text mode does not escape Unicode format characters; a person may see a name displayed differently from its code points or wrapped to look like a separate line in a terminal. A text-mode rerun whose path or argument contains an escaped newline does not run as printed; JSON keeps the exact command.
Argument errors print `error[usage.args]: <message>` (clap's error text without its leading `error: ` and without its usage and help lines, on one line (`the following required arguments were not provided: <PROVIDER>`); with no command, the `no command given` text of 2.2) and
`  fix: watane-dev --help`, then the failure line and `next: watane-dev --help`. Unknown subcommands,
missing arguments and no arguments all follow this rule.
Argument errors use the first known subcommand name found in the arguments
for `<command>`, or `watane-dev` if none is found; JSON uses the same name.
They end with `<command>: failed`, never a blank command name.

### 2.4 The result of each command

**new**
```json
{"slug": "reading-list", "dir": "/abs/reading-list", "files": ["AGENTS.md", "CLAUDE.md", "..."]}
```
`files` are relative paths, sorted. If the template destination's parent
does not exist, `usage.args` names the destination and its parent. The fix and `next`
ask the maker to create the parent and give the original command with the destination. If resolving the destination
fails, the error names the requested path and the cause. `next`: `Edit wit/world.wit, logic/src/lib.rs and ui/, then run: watane-dev serve --json`. Without `--dir`, it ends ` --dir <the new folder, quoted>` so it runs from where `new` ran.

**check** (also the `check` field of `test`)
```json
{"slug": "reading-list", "version": "0.1.0", "name": "Reading list",
 "page": true, "logic": true, "judge": false,
 "grants": ["storage"],
 "exports": ["mods:reading-list/api@0.1.0"],
 "events": ["mods:reading-list/changes@0.1.0"],
 "collects": [],
 "calls": [], "subscriptions": [],
 "providers": [{"slug": "a", "publisher": null, "path": "../a"}]}
```
`judge` is `Mod::judge()` (pkg 4.2): the mod keeps a judge key.
`grants` are the `Display` texts of `watane_pkg::Grant`. The five lists
are the fields of `watane_pkg::World` (`collects` are the outlets whose
function returns a list). `path` is the value recorded for
the slug in `.watane-dev.json`, or null when none is recorded.
When the first error is mod-class (including `mod.invalid`), `next` is
`Fix the errors, then run: watane-dev check --json` with the original
`--dir` when given. Text-mode fixes also include the check rerun. Env-class
failures that point to `watane-dev doctor --json` retain an explicit `--dir`
so doctor can suggest serving the same mod.

**test**
```json
{"check": {"...": "as above"},
 "build": {"wasm": "logic.wasm", "bytes": 48213, "lock_updated": false, "seconds": 2.4},
 "unit": {"passed": 2, "failed": 0, "ignored": 0, "not_run": 0,
          "failures": [{"test": "tests::x", "message": "...", "file": "logic/src/lib.rs", "line": 40}]},
 "contract": {"files": 1, "passed": 4, "failed": 0,
              "failures": [{"file": "tests/counter.json", "step": 2, "call": "api.add",
                            "message": "...", "expected": 1, "got": 2}]}}
```
`test` runs unit tests and then contracts, retaining unit failures while running
contracts so both failures reach the agent.
Contract steps also produce warning-class `test.state_await_write` when a
handler writes a state key read before a faked awaited package call; the warning
names the handler, key and call and offers commit-before-call or commit-then-read fixes
(only write-and-commit before the call for a key already written before it).
When `.watane-dev.json` records local providers, `test` runs each source-backed
provider's full test (check, build, unit tests and contracts) once, uses existing
prebuilt components where there is no source, and uses the public host plan to check the current
subscriber against those providers before answering ok. A changed subscriber
outlet or imported interface that cannot link returns `mod.invalid` (exit 1)
with a `watane-dev add <provider folder> --dir <consumer folder>` fix, then asks
the maker to update subscriber code to the provider's interface. If the host
cannot name one provider, the fix lists each local provider. A provider whose
declared outlet is never called gets a provider code fix; a missing outlet
function names both the provider code and re-add repairs. Two local folders
with the same slug get a fix naming both folders. A compatible new provider outlet still links.
Contract fakes without local providers do not enter this check. The contract
report retains its passed and failed step counts when the later link check fails.
A part that did not run is null. For a prebuilt mod (7.1), `build` and
`unit` are null; `check` and `contract` run as usual. `build`, `unit` and
`contract` are null for a mod with no logic part. `not_run` counts the tests after a test that
aborted the run (7.2). In a failure, `expected` and `got` are JSON values
or null. `next` on success: `watane-dev serve --json`. On failure,
the first error determines `next`: `test.unit` or `test.unit_limit` uses
`Fix the unit test <test name>, then run: watane-dev test --json`;
`test.contract` step failures use `Fix <file> step <n> (<call>), then run:
watane-dev test --json`. Every `watane-dev test --json` or `watane-dev serve
--json` rerun of `test` and `serve` (`next` and fixes) ends ` --dir <canonical
mod folder>` (quoted) when the command was given `--dir`, and ` --home
<resolved home>` when it was given `--home`; without them the texts are as
written here. Otherwise use its fix when known, or
`watane-dev test --json`. Environment discovery failures retain
`watane-dev doctor --json`; doctor itself uses the fix instruction below.
For a mismatch in a provider chain, the fix's rerun goes to the consumer folder
that owns the stale interface, even when the original command had `--home`;
after that consumer passes, rerun the original mod. A mismatch in the original
mod uses that command's own `test` or `serve` rerun and keeps its given flags.
`check` currently performs no environment discovery.
Contract step failures report the 1-based line where the step object starts;
`step` remains its 1-based index. Host-open failures have no step location.
Pkg currently omits parser locations for malformed WIT worlds; those errors
retain null line and column. When its message includes a parser location,
dev preserves the line, column and the specific WIT file.

**serve**
```json
{"home": "/abs/cache/previews/reading-list-1a2b3c4d/home",
 "api": "http://localhost:52011/api/", "reused": false,
 "pages": [{"slug": "reading-list", "local": "reading-list",
            "url": "http://reading-list.localhost:52011/"}],
 "mcp": {"url": "http://localhost:52011/mcp/preview", "toolset": "preview", "token": "wt_..."},
 "log": "/abs/cache/previews/reading-list-1a2b3c4d/watane.log"}
```
P16: `serve` also returns `"followed_keys_fixture": "<absolute file>"` when supplied, or `null` when omitted; the same path is reused on preview restart. P22 adds `"env_fixture": "<absolute file>"` or `null` with the same restart rule.

`pages` lists the mod and its local providers, in install order (providers
first); `url` is null for a mod with no page. A preview with a scripted judge
also reports `judge_origin` (18.4). The token reaches the tools
as `Authorization: Bearer <token>`. On success, `next` is
`Give the person this page: <url>`, using the served mod's own (last)
`pages` entry, with no punctuation after the URL. With `reused: false`,
prepend: `The MCP url and token are new.
Set or update your agent's MCP config with result.mcp.url and result.mcp.token
(see AGENTS.md, "MCP tools for your agent").` In text mode the keys are
`mcp.url` and `mcp.token`; JSON mode keeps `result.mcp.*`. This MCP instruction
is also
returned when the mod has no page. With `reused: true`, the page instruction
is unchanged, or null when the mod has no page. On failure with an
`env.*` first error, `next` is `watane-dev doctor --json`. A consumer's
unit/limit or contract step failure uses the test recovery text above with
`watane-dev serve --json`, and the `fix` of each `test.unit`,
`test.unit_limit` and `test.contract` error is rewritten the same way (only
when the failing mod is the served one); otherwise its first fix, or the plain serve
rerun. A local provider failure retains `watane-dev test --json
--dir <absolute provider folder>` (single-quoted for the shell when it has
other characters than letters, digits, `/._-`). **serve --stop**:
`{"stopped": true, "home": "..."}`; `stopped` is false when none ran, and
that is not an error. When `stopped` is true, `next` is
`The preview and its data are gone. To start a new one, run: watane-dev serve --json`
(plus the ` --dir` and ` --home` of the command, as for the reruns of 2.4).

**doctor**
```json
{"toolchain": {"cargo": "/abs", "rustc": "/abs", "sysroot": "/abs", "version": "rustc 1.97.1 ...", "wasm32_wasip2": true, "wasm32_wasip3": true, "test_target": "wasm32-wasip3"},
 "allowlist": {"vendor": "/abs", "direct": ["ed25519-compact 2.6.1", "serde 1.0.229", "serde_json 1.0.157", "wit-bindgen 0.63.0"], "crates": 34},
 "watane": "/abs/watane",
 "fake_claude": "/abs/fake-claude",
 "home": {"path": "/abs/.watane", "running": false, "app": false}}
```
A missing part is null and adds its error; a missing `fake_claude` is null and adds the warning `preview.fake_claude_missing`, never an error. A discovered toolchain without
its Wasm target remains an object with the relevant target field false and adds
`env.no_wasm_target`; discovery still reads its version and never runs cargo.
`wasm32_wasip2` and `wasm32_wasip3` report both installed targets. `test_target`
names the guest target for this mod; outside a mod folder doctor assumes the
0.2.0 world made by `new`. A missing wasip3 is an error only when that world
needs it. Each missing required target gets its own `rustup target add` fix.
`doctor` reports every gap, not only the first. A home host that does not
run is no error. `running` requires a readable `run.json` and a status
answer with `watane: 1` within 2 seconds; `app` is that answer's boolean.
On success, `next` is `watane-dev serve --json` when the current folder
(or `--dir`) contains `mod.toml`, otherwise `watane-dev new <slug> --json`.
On a gap, it is `Run each error's fix, then run: watane-dev doctor --json`.
The doctor and serve commands in `next` carry `--dir` when it was given.

**new --from**
```json
{"slug": "ratings", "dir": "/abs/ratings", "files": ["AGENTS.md", "..."],
 "origin": "<Alice key>/reading-list@0.1.0", "from_slug": "reading-list",
 "providers": ["<key>/tags@0.2.0"],
 "mentions": [{"file": "logic/src/lib.rs", "line": 3}]}
```
`files` as for `new`. Step 6 adds `fork` (10.4.2). `providers` are the released providers fetched into
the cache (10.1). `mentions` lists each line (at most 200, in path and line
order) of `wit/*.wit`, `logic/` and `ui/` and `tests/` that still names the
old slug: `<from_slug>` or its `_` form as a whole word (bounded by no
`[a-z0-9_-]`). It is empty when the slug is unchanged. It gives only file
and line, never the text: the source is the publisher's, and the agent
reads it in the file as data (section 11). `next`: with
mentions, `Replace <from_slug> with <slug> (and <from_snake> with
<snake>) at each result.mentions entry` (the parenthesis is dropped when both
slugs have no `-`: `Replace counter with tally at each result.mentions entry`), then run: watane-dev test --json --dir <dir>`;
without, `Edit wit/world.wit, logic/src/lib.rs and ui/, then run:
watane-dev test --json --dir <dir>` (`<dir>` is the canonical new folder, quoted
as in 2.4). For a prebuilt package (`logic.wasm`, no `logic/Cargo.toml`): same
slug, `Edit wit/world.wit and ui/ (logic.wasm is prebuilt and keeps its
exports), then run: ...`; renamed, `<the mentions part, if any>, write the
logic source under logic/ (logic/Cargo.toml and logic/src) for <slug>, then
run: ...` (without mentions it starts `Write the logic source ...`).

**add --release**
```json
{"slug": "ratings", "version": "0.1.0", "path": null, "wit_dir": "wit/deps/ratings",
 "publisher": "<Carol key>", "release": "<Carol key>/ratings@0.1.0",
 "link": "watane:<Carol key>@https://carol.example.org/mods/#ratings",
 "providers": ["<Carol key>/ratings@0.1.0"],
 "imports": ["import mods:ratings/api@0.1.0;"], "subscriptions": []}
```
`link` is the given link, or null when a ReleaseRef was given. `providers`
are all released packages fetched into the cache, this one first. `next`:
the `add` text, plus ` Contract tests use a fake of it (see AGENTS.md).`

**add**
```json
{"slug": "a", "version": "0.1.0", "path": "../a", "wit_dir": "wit/deps/a",
 "imports": ["import mods:a/api@0.1.0;"],
 "subscriptions": ["export mods:a/changes@0.1.0;"]}
```
`next`: `Copy the lines that the mod needs from result.imports and result.subscriptions into the world in wit/world.wit (result.subscriptions holds `export` lines: they are how the mod answers the provider's events and collects; each line is a grant that the participant approves), then run: watane-dev test --json --dir <canonical mod folder>`; `add --release` adds `; contract tests use a fake of it, see AGENTS.md` inside the parentheses.
When a 0.1.0 provider is added beside a 0.2.0 mod, `wit_dir` is absent and
`imports` and `subscriptions` are empty. The result has a
`mod.provider_preview_only` warning: the provider runs beside the mod in
preview but its interfaces cannot be imported. `next` explains that limit.

**install**
```json
{"home": "/abs/.watane", "installed": [{"slug": "a", "local": "a", "version": "0.1.0",
  "package": "<64 hex>", "page": "http://a.localhost:47341/", "folder_grant_withheld": false}]}
```
From the host's `InstalledMod` list, in install order. `folder_grant_withheld` is true when the folder import was withheld, so an install report can tell the maker why the folder is unavailable.
`next`: `Give the person this page: <url>` for the last entry with a page,
else null. On `env.host_not_running`, `next` is
`watane-dev install --json --dir <canonical mod folder> [--home <resolved home>]`,
including `--dir` when it was omitted from the original command, `--home` only
when the command was given `--home` (not when the home came from `WATANE_HOME`
or the default), adding
` --wait <n>` only when `--wait` was explicitly passed. Quote each path for the
shell when it contains characters other than letters, digits or `/._-`.
Run it once the person has started the app. Other `env.*` errors use
`watane-dev doctor --json`.

A declined install returns `host.declined` with the consumer slug (or mod
folder), says the person declined installing it in their watane app, and
says to ask them and then run the install rerun (2.2). Its `next` is the first error's fix (the rule of 2.1).

**publish**
```json
{"home": "/abs/.watane",
 "release": "<publisher key>/reading-list@0.1.0",
 "package": "<64 hex>", "source": true, "site": "/abs/site folder", "link": "watane:...#reading-list",
 "providers": [{"provider": "<key>/tags", "listed": true}]}
```
`providers` is the app's answer as it is (app 8.1), `[]` when the
answer has none; each `listed: false` adds `publish.provider_unlisted`.
`home` is the resolved home; `package` is the posted package id and `source`
is `Package::has_source()` (false also when the mod has no source files).
`release`, `site` and `link` come from the app's answer; `link` is null
while no site URL is set. With `--push`, the result adds `push`
and its own `next` (10.4.1). With a link, `next` is
`Put the site folder <absolute site> on your static web host, then give the person this link: <link>`; without one, it is
`Ask the person to set your site's URL in the watane app, then run: <rerun>`.
That rerun checks existing releases and reports the release and current link. If the link exists, `next` tells the maker to put the site folder from the first publish result on the static host and give the person the link; with `--push`, the site is already pushed and `next` is `Give the person this link to share: <link>`. If the link is still null, `next` asks the person to set the site URL and rerun. The error fix still offers a version increase when publishing changed code.
It keeps `publish.version_exists` and exit 1, with `result` containing only
`home`, `release` and `link` from the listed release (home is resolved).
The lookup cannot recover the earlier publish's site folder from the release
list; its handover relies on the maker retaining that first result.
In publish text output only, a null `link` prints `link: none yet`; JSON
keeps null. The general null-to-`missing` rule of 2.3 is unchanged.

Every publish refusal has a `next`:

- `publish.version_exists`: with a link and `--push`, `Give the person this link to share: <link>`; with a link and no `--push`, `Put the site folder from the first publish result on your static web host, then give the person this link: <link>`; without a link, `Ask the person to set your site's URL in the watane app, then run: <rerun>`. The error fix offers a version increase for changed code.
- `host.no_answer`: `Run again with a longer --wait: <rerun with --wait doubled>` (2.2).
  The timeout next uses the complete canonical publish rerun of 9.7; error fixes stay as in 2.2.
- A provider with no release and no known folder: `mod.provider_missing` of 9.2, with
  its fix, before any request (DEV-F-54; `publish.local_dependency` is retired).
- `host.declined` and the other errors of one package in a publish order: 9.7.1.
- `env.host_not_running`: repeat publish with `--json`, canonical `--dir`,
  home and explicit wait, as in 9.7 step 2; other environment gaps use doctor.
- Pipeline failures retain their test `next`; other failures follow the rule of 2.1.

**search**
```json
{"home": "/abs/.watane", "indexes": 1,
 "results": [{"release": "<key>/reading-list@0.1.0", "name": "Reading list",
              "summary": "...", "publisher": {"key": "<key>", "name": "Alice", "fingerprint": "..."},
              "link": "watane:<key>@https://alice.example.org/mods/#reading-list",
              "status": "ok", "checked_at": 1762783600000, "unchecked_since": null,
              "via": [{"kind": "index", "index": "<Ivy key>", "through": null, "note": "good for books"}],
              "offers": ["mods:reading-list/books@0.1.0"], "events": [], "uses": []}]}
```
`home` is absolute. `indexes` and `results` are the app's answer as it is
(app 8.2), in its order; dev keeps results as untyped JSON, including unknown
fields. Text output flattens them as in 2.3. `next`:
with results, null; with none and `indexes` 0, `Ask the person to add an
index in the watane app, then run: <the search command>`; with none otherwise
and two or more words, `Try fewer words: <the search command with only the first word>`;
with one word or none, show a different, runnable example query that keeps the supplied filters and home.
The search command is the one built for `env.host_not_running` below.
When any word starts with `-`, the filters and `--home` come before the words and ` --` precedes the words, so the rerun does not read a word as a flag.

**deps init**, **deps sync**, **deps update**

`result` holds `lock` (canonical path), `watane` (the version and host-WIT
digest), `providers` (sorted records of `release`, `base`, `entry` and
`package`), and `channels` (sorted publisher records with `head` and
`freshness`, one of `current`, `behind`, `unavailable` or `offline`).
`changes` holds old and new pins, changed WIT paths and declarations, grant
changes and added, removed or changed transitive pins for a successful
init or update. Sync gives `changes: null`. Failure before a usable plan
gives a null `result`.

`deps update --watane <version>` gives `changes` as
`{"watane": {"changed": bool, "old": {"version", "host_wit_sha256", "wit"}, "new": {"version",
"host_wit_sha256", "declarations"}, "declarations": null | {"added": [name], "removed": [name],
"changed": [{"name", "old", "new"}]}}}`. `old.wit` is `present` when the verified old host WIT
is in the cache, else `absent`. `declarations` is the sorted line-level diff of the interface
and function declarations (`interface <i>`, `<i>.<function>`, `<i>.<kind> <name>`) when `wit` is
`present` and the pin moved. With `wit` `absent` it is null and `new.declarations` lists every
declaration name of the new host WIT, sorted; otherwise `new.declarations` is null.
`channels` is `[]` and `providers` the lock's. `changed` is false (no write) when the lock
already holds the running version and digest. After a success its `next` is `Run: watane-dev deps
sync --dir <dir> --json, then run: watane-dev test --json --dir <dir>`, since a fresh machine has
an empty provider cache.

**release**

`result` holds `request_id`, `run_url`, `release`, `package`, `link` and
`stage`. `stage` is one of `dispatched`, `reserved`, `signed`,
`site_pushed`, `public_verified`, `tagged` or `complete`. Fields whose
values are not yet known are null. A failure before admission gives a
null `result`. A partial release gives the last verified stage alongside
its error. `next` for a resumable result gives the complete resume command.

### 2.5 One run in-process (tests)

`main` is `cli::main_with` on the process's own arguments, environment,
folder and stdout:

```rust
pub fn main_with(args: &[OsString], vars: &[(&str, Option<&OsStr>)], cwd: Option<&Path>,
    out: &mut dyn Write) -> u8;   // exit status; args[0] is the program name
```

A test calls it in-process to check a command's JSON, codes and messages
without starting `watane-dev`. `vars` sets (`Some`) or unsets (`None`) the
variables of section 3 for this call: dev reads every variable of its own
through `env::var_os`, which looks at them first, on the calling thread
only. Child processes still inherit the process's environment, and
`WATANE_HOME` and `HOME` reach `watane_host::default_home()` unchanged,
so a test of those (or of `PATH` lookup, exit by signal, stderr, a
closed stdout, `TMPDIR`) starts the program. `cwd` None is the process's
folder. `cwd` places a missing or relative `--dir`; a relative `--home`
and `new --from` without `--dir` still resolve against the process's
folder, so a test of those starts the program.

## 3. Environment

Realises: DEV-F-13, DEV-F-30

| Variable | Use | Default |
|---|---|---|
| `WATANE_DEV_CACHE` | the cache folder | macOS: `~/Library/Caches/watane-dev`; else `$XDG_CACHE_HOME/watane-dev`, else `~/.cache/watane-dev` |
| `WATANE_DEV_VENDOR` | the vendor folder of the allowlist | 6.2 |
| `WATANE_DEV_TOOLCHAIN` | a toolchain folder with `bin/cargo` and `bin/rustc` | `rustup which` (6.1) |
| `WATANE_DEV_UNIT_SECONDS` | the time limit of one unit test binary | 60 |
| `WATANE_DEV_PUBLISH_TIMING` | test diagnostics: after an accepted publish POST, write phase durations here on a best-effort basis without changing the outcome. `preflight+test` includes the release-list GET; `fake-host` labels the phase even for a real host | unset: write nothing |
| `WATANE_BIN` | the program `watane` | 9.1 |
| `WATANE_FETCH` | the keyless helper `watane-fetch` for `watane.lock` projects (10.3.1); set and missing is `env.deps_platform` | `watane-fetch` beside the running `watane-dev`; no `PATH` search |
| `WATANE_HOME` | the home of the participant | read through `watane_host::default_home()` |
| `PATH` | where dev finds `git` and `gh` for `publish --push` and `gh` for `release` | the process `PATH`. Git and gh keep the whole environment (10.4). |

Home resolution uses `--home`, else `watane_host::default_home()` (which
reads `WATANE_HOME`, else `$HOME/.watane`). Resolve symlinks for both
explicit and default homes, including their existing ancestor when the
home does not exist. Do not create the home. A missing component before
`..` cannot be resolved: `--home x/../h` with absent `x` returns
`env.host_not_running`, exit 3, with
`no watane app runs for the home x/../h (x does not exist)`.
The message preserves the path as given; it is never an internal I/O error.

The cache folder (dev creates and canonicalizes it):

```text
<cache>/
  vendor/                optional allowlist bootstrap, discovered without an override
  cargo-home/            CARGO_HOME of every cargo run
  tmp/                   TMPDIR of every cargo run
  build/<slug>/          the copy of the mod sources for one build
  build/<slug>.lock      a file lock for the duration of a build of that slug
  target/                the shared cargo target folder of all mods
  packages/<id>          verified released packages; <id> = PackageId::of(bytes), computed by dev
  providers/<id>/        Package::unpack of packages/<id>, for previews
  release-inputs/        keyless helper store owned by dist 5.7.1
  stages/<h16>/          the stage of a managed project: h16 is the first 16 hex characters of BLAKE3(canonical mod path); `stages/<h16>.lock` is held while a command uses it; `stages/<h16>.providers/<id>/` are its unpacked providers, rebuilt on every preparation (10.3.1)
  host-wit/<sha256>.wit  optional verified old host WIT for a declaration diff
  previews/<slug>-<h8>/  h8: the first 8 hex characters of BLAKE3(canonical mod path)
    home/                the preview home
    ready.json           the ready line of the preview host (mode 0600)
    watane.log           standard error of the preview host
```

`.watane-dev.json` in a mod folder (written by `add`, read by `serve`,
`install` and `publish`) holds the folders of local providers. `pkg`'s
`pack` never includes it.

```json
{
  "local_providers": {
    "reading-list": "../reading-list"
  },
  "release_providers": {
    "tags": {"release": "<key>/tags@0.2.0", "package": "<64 hex>", "link": null}
  },
  "generated_view": {
    "deps.json": "<64 lowercase hex>",
    "wit/deps/watane-host/host.wit": "<64 lowercase hex>"
  }
}
```
`generated_view` is written by `deps sync` of a release-managed project (10.3.1): each file it
wrote into the project view and the SHA-256 of its bytes, sorted by path. Dev replaces or removes a
file there only when its bytes still hash to the record.

Keys are slugs; `local_providers` values are paths relative to the mod
folder, with `/`. `release_providers` (default `{}`) names the
released providers of this mod and of its providers, with the package id
of each in the cache (10.1), and the link that `add --release` was given
(null for a ReleaseRef or a provider of a provider); `add --release` and
`new --from` write it. An entry's optional `folder` is written only into a
managed stage (10.3.1): it must be `<cache>/stages/<name>.providers/<package>/`.
dev writes it with sorted keys, two-space indent and a final newline.

## 11. Security properties

Realises: DEV-F-4, DEV-F-5, DEV-F-15

| Property | How it is enforced |
|---|---|
| No code of the mod runs natively | No build script, procedural macro, cargo config or toolchain file in the mod (5.2, 5.3); the copy holds only sources (6.3); unit tests run in Wasmtime (7); contract tests run in the host sandbox (8). |
| Allowlisted crates are fixed | The lock is compiled in; the vendor folder is verified against it before each build (6.2); cargo resolves only from it (6.4). Their build scripts and procedural macros run natively: they are reviewed when the allowlist changes. |
| The build is offline | `--offline`; the only source is a local folder; no proxy and no network setting reach cargo (`env_clear`). |
| Release preparation delegates public reads | The verified distribution supplies the keyless dist helper. Build processes read verified inputs offline. Dev dispatches release requests without access to the release signing environment (10.3.1, 10.4.3). |
| No secret enters the output | `env_clear` (DEV-F-15); the dep-info check refuses any file read outside the mod, the allowlist, the sysroot and the target folder (6.4 step 6, 7.1). |
| No path of the device in the output | The remaps of 6.5. |
| Unit tests are sandboxed | No folder, environment or network; fixed args; time, memory and output limits (7.1). |
| dev has no authority | No key; requests go only to `localhost`, with no proxy; each install and publish in the home waits for the participant in the app (F-AGENT-4); the home host refuses without the app. |
| The preview has no participant data | Its own home under the cache, in preview mode (W5). |
| A derived mod's instructions are dev's | `new --from` writes the template's `AGENTS.md` and `CLAUDE.md`; a package cannot hold them (pkg 6.1). |
| Released packages are checked twice | the app's dist verifies signature and hash (dist 5.7); dev checks the format and the id again, and names cache paths only by the id it computed (10.1). |
| Source of another publisher runs only in the builder | a derived mod is built and tested like any mod (sections 5 to 8). |
| dev holds no GitHub token | git and gh run as the maker's own programs with the maker's login; dev reads only gh's login and exit status (10.4). |
| Only consented source is pushed | the mod commit holds exactly the package's paths, except a built `logic.wasm` (10.4.1 step 6); the person saw whether the package holds source (9.7). Nothing is force-pushed. |
| A repository never replaces verified source | `new --from` uses a clone only when it packs to the verified package's id, removes every file the package does not hold, and writes dev's guides over the publisher's (10.4.2). The URL passes pkg's rule (https only) and follows `--`. |
| The agent layer fakes hold no secret and reach no outside server | `fake-claude` is a program that reads a script and writes lines; it opens no socket. `scripted-responses` and `ScriptedResponses` bind `127.0.0.1` only, with a certificate from a test authority made for the run and never trusted by the operating system (18.3); their tokens and keys are literals of the test. Both programs ship in the release (18.1), because a maker's preview needs `fake-claude`; they hold no credential and the host runs `fake-claude` only in a preview or when a test names it (host 19.9). |

Not protected (as `spec/TECHNICAL.md` section 6): another program of the
same user, which can change the cache, the vendor folder or the mod folder,
or read the preview token in `ready.json`; the maker's own
`~/.cargo/config.toml`. The preview stop path accepts only a positive,
representable pid other than 1 or itself from `run.json`; a local same-user
writer remains outside the protected boundary. The preview pid can be reused
between its status check and the stop signal; this requires the host to die
without removing `run.json` and a local same-user program to take that pid
before the signal. Text in a derived mod's source (comments, strings,
`ui/`) is the publisher's and can be written to steer the coding agent;
the template's `AGENTS.md` says to treat it as data. The size of
a clone (git has no limit dev can set); the history before the tag, which
is the publisher's and unchecked (only the tree at the tag is checked),
and which a derived mod's first push carries into its maker's repository;
a mod repository created before a person declines stays empty and public.
Accepted risk: the WIT of a provider's own providers, which
`add` copies into `wit/deps/` and every later read of the mod parses, could
be crafted to make that parse slow or fail; this is availability only (the
parse is size- and depth-bounded and a failure refuses the mod), and is not
proven.

## 12. Public Rust API

Realises: – (the facade the program and the tests call)

All in crate `watane_dev`. Errors are `Problem` values; dev has no other
error type. `Vec<Problem>` carries all errors of a stage.

```rust
// outcome.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(into = "&'static str")]
pub enum Code { UsageArgs, UsageNotAMod, UsageSlug, UsageExists, UsageProvider,
    UsageNoSource, ModReleaseProviderMissing, PublishProviderUnlisted,
    EnvToolchain, EnvNoWasmTarget, EnvAllowlist, EnvWataneMissing, EnvPreviewStart,
    EnvHostNotRunning, ModInvalid, ModCargoKey, ModDependency, ModLogicFile, ModSymlink,
    ModNoContractTests, ModSelfDependency, ModDependencyCycle, ModProviderMissing,
    BuildResolve, BuildCompile, BuildReadsOutside, BuildImports, TestUnit, TestUnitLimit,
    TestContractFile, TestContract, HostDeclined, HostRefused, HostFailed,
    HostNoAnswer, Internal, UiExternal, UiInlineScript, TestUncovered, PreviewPrevious, PreviewFakeClaudeMissing,
    PreviewScriptedOpenaiMissing, PreviewJudgeGrantMissing,
    EnvGitMissing, EnvGhMissing, EnvGhAuth, EnvGitIdentity, PublishOriginDiffers,
    PublishRepositoryExists, PublishPushFailed,   // publish --push
    NewPrebuiltRenamed, // renamed prebuilt logic warning
    NewForkUnavailable, NewForkDiffers }   // publish --push and new --from warnings
impl Code { pub fn as_str(self) -> &'static str; pub fn class(self) -> Class; }
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class { Warning = 0, Mod = 1, Usage = 2, Env = 3, Refused = 4, Internal = 5 }
#[derive(Debug, Clone, Serialize)]
pub struct Problem { pub code: Code, pub message: String, pub file: Option<String>,
    pub line: Option<u32>, pub column: Option<u32>, pub fix: Option<String> }
impl Problem { pub fn new(code: Code, message: impl Into<String>) -> Problem;
    pub fn at(self, file: impl Into<String>, line: Option<u32>, column: Option<u32>) -> Problem;
    pub fn fix(self, fix: impl Into<String>) -> Problem; }
#[derive(Debug, Serialize)]
pub struct Outcome { pub schema: u32, pub command: &'static str, pub ok: bool,
    pub dir: Option<PathBuf>, pub result: Option<serde_json::Value>,
    pub errors: Vec<Problem>, pub warnings: Vec<Problem>, pub next: Option<String> }
impl Outcome { pub fn exit_code(&self) -> u8; pub fn to_json(&self) -> String; pub fn to_text(&self) -> String; }

// cli.rs (clap attributes left out)
pub struct Cli { pub json: bool, pub dir: Option<PathBuf>, pub command: Command }
pub enum Command { New { slug: Option<String>, from: Option<String>, home: Option<PathBuf> }, Check, Test, Serve { stop: bool }, Doctor,
    Add { provider: Option<PathBuf>, release: Option<String>, home: Option<PathBuf> },
    Install { home: Option<PathBuf>, wait: Option<u64> },
    Publish { no_source: bool, push: bool, owner: Option<String>, home: Option<PathBuf>, wait: Option<u64> },
    Search { text: Vec<String>, publisher: Option<String>, interface: Option<String>, home: Option<PathBuf> } }
pub fn run(cli: Cli) -> Outcome;

// env.rs
pub struct Env { pub cache: PathBuf, pub unit_seconds: u64 }
impl Env { pub fn from_process() -> Result<Env, Problem>; }

// template.rs
#[derive(Serialize)] pub struct NewReport { pub slug: String, pub dir: PathBuf, pub files: Vec<String> }
pub fn new_mod(dir: &Path, slug: &str) -> Result<NewReport, Problem>;
pub fn render(text: &str, slug: &watane_pkg::Slug) -> String;
pub fn write_guides(dir: &Path, slug: &watane_pkg::Slug) -> Result<(), Problem>;

// check embeds its allowlist; the check entry point is
// check(dir: &Path) -> Result<(watane_pkg::Mod, CheckReport), Vec<Problem>>.
// check.rs
pub struct Findings { pub errors: Vec<Problem>, pub warnings: Vec<Problem> }
#[derive(Serialize)] pub struct ProviderReport { pub slug: String, pub publisher: Option<String>, pub path: Option<String> }
#[derive(Serialize)] pub struct CheckReport { pub slug: String, pub version: String, pub name: String,
    pub page: bool, pub logic: bool, pub grants: Vec<String>, pub exports: Vec<String>,
    pub events: Vec<String>, pub calls: Vec<String>, pub subscriptions: Vec<String>,
    pub providers: Vec<ProviderReport> }
pub fn check(dir: &Path, allow: &Allowlist) -> (Option<(watane_pkg::Mod, CheckReport)>, Findings);
pub fn check_manifest(text: &str, allow: &Allowlist) -> Vec<Problem>;

// allowlist.rs
pub const MANIFEST: &str; pub const LOCK: &str;
pub struct Allowlist { /* (name, version) -> checksum; the direct crates */ }
impl Allowlist { pub fn embedded() -> Allowlist;
    pub fn direct(&self) -> Vec<(String, semver::Version)>;
    pub fn version_of(&self, name: &str) -> Option<&semver::Version>;
    pub fn contains(&self, name: &str, version: &str, checksum: &str) -> bool;
    pub fn crates(&self) -> String;       // `<name> <version>, ...`: the fixes of 2.2
    pub fn crate_lines(&self) -> String; } // `{{crates}}` of 4.1
pub fn vendor_dir() -> Result<PathBuf, Problem>;
pub fn verify_vendor(vendor: &Path, allow: &Allowlist) -> Result<(), Problem>;

// toolchain.rs
pub struct Toolchain { pub cargo: PathBuf, pub rustc: PathBuf, pub sysroot: PathBuf, pub version: String }
pub fn find(env: &Env) -> Result<Toolchain, Problem>;

// builder.rs
pub struct BuildCtx<'a> { pub env: &'a Env, pub toolchain: &'a Toolchain, pub vendor: &'a Path, pub allow: &'a Allowlist }
#[derive(Serialize)] pub struct Built { pub wasm: String, pub bytes: u64, pub lock_updated: bool, pub seconds: f64 }
pub fn build(dir: &Path, slug: &watane_pkg::Slug, ctx: &BuildCtx) -> Result<Built, Vec<Problem>>;
pub fn cargo(ctx: &BuildCtx, copy: &Path, args: &[&str]) -> std::process::Command;
pub fn outside_reads(dep_info: &str, allowed: &[&Path]) -> Vec<PathBuf>;

// unit.rs
#[derive(Serialize)] pub struct UnitReport { pub passed: u32, pub failed: u32, pub ignored: u32,
    pub not_run: u32, pub failures: Vec<UnitFailure> }
#[derive(Serialize)] pub struct UnitFailure { pub test: String, pub message: String,
    pub file: Option<String>, pub line: Option<u32> }
pub fn unit_tests(dir: &Path, slug: &watane_pkg::Slug, ctx: &BuildCtx) -> Result<UnitReport, Vec<Problem>>;
pub fn parse_libtest(stdout: &str, stderr: &str, slug: &str) -> UnitReport;

// contract.rs
pub struct ContractFile { pub fakes: watane_host::Fakes, pub steps: Vec<Step> }
pub struct Step { pub target: Target, pub args: serde_json::Value, pub expect: Expect,
    pub emits: Option<Vec<ExpectedEvent>> }
pub enum Target { Call(String), Deliver(String) }
pub enum Expect { Success, Returns(serde_json::Value), Fails(Option<String>) }
pub struct ExpectedEvent { pub event: String, pub args: serde_json::Value }
pub fn parse(text: &str) -> Result<ContractFile, String>;   // by hand from serde_json::Value, for exact messages
#[derive(Serialize)] pub struct ContractReport { pub files: u32, pub passed: u32, pub failed: u32, pub failures: Vec<ContractFailure> }
#[derive(Serialize)] pub struct ContractFailure { pub file: String, pub step: u32, pub call: String,
    pub message: String, pub expected: Option<serde_json::Value>, pub got: Option<serde_json::Value> }
pub fn contract_tests(dir: &Path, slug: &watane_pkg::Slug) -> Result<(ContractReport, Vec<Problem>), Vec<Problem>>;
pub fn run_steps(file: &str, steps: &[Step], slug: &str,
    call: &mut dyn FnMut(&Target, serde_json::Value) -> Result<watane_host::Outcome, watane_host::CallError>)
    -> (u32, Vec<ContractFailure>);   // (passed, failures)

// json_eq.rs
pub fn json_eq(a: &serde_json::Value, b: &serde_json::Value) -> bool;

// deps.rs
#[derive(Serialize)] pub struct AddReport { pub slug: String, pub version: String, pub path: String,
    pub wit_dir: String, pub imports: Vec<String>, pub subscriptions: Vec<String> }
pub fn add_local(dir: &Path, provider: &Path) -> Result<AddReport, Vec<Problem>>;
pub fn local_order(dir: &Path) -> Result<Vec<PathBuf>, Problem>;   // providers first, `dir` last
pub fn read_local(dir: &Path) -> Result<BTreeMap<String, String>, Problem>;   // .watane-dev.json

// build_on.rs
#[derive(Clone, Deserialize, Serialize)]
pub struct ReleaseProvider { pub release: watane_pkg::ReleaseRef, pub package: watane_pkg::PackageId, pub link: Option<String> }
pub fn provider_release(dir: &Path, slug: &watane_pkg::Slug, publisher: &watane_pkg::PublisherKey) -> Result<watane_pkg::ReleaseRef, Problem>;
pub fn store(package: &watane_pkg::Package, env: &Env) -> Result<PathBuf, Problem>;
pub fn fetch_providers(dir: &Path, client: &Client, env: &Env) -> Result<Vec<watane_pkg::ReleaseRef>, Vec<Problem>>;
pub fn new_from(destination: Option<&Path>, slug: Option<&str>, target: &str, client: &Client, env: &Env) -> Result<(serde_json::Value, Vec<Problem>), Vec<Problem>>; // result and warnings
pub fn add_release(dir: &Path, target: &str, client: &Client, env: &Env) -> Result<serde_json::Value, Vec<Problem>>;

// share.rs (10.4)
pub fn owner(dir: &Path, rerun: &str) -> Result<String, Problem>;   // git, identity, then gh api user
pub fn prepare_mod(dir: &Path, owner: &str, login: &str, rerun: &str) -> Result<(serde_json::Value, Vec<Problem>), Vec<Problem>>;   // 10.4.1 step 3: result and warnings
pub fn push(dir: &Path, site: &Path, package: &watane_pkg::Package, owner: &str, release: &str, prepared: Option<serde_json::Value>)
    -> (serde_json::Value, Vec<Problem>);   // 10.4.1 steps 5, 6: the `push` result and its errors
pub fn fork(folder: &Path, repository: &str, release: &watane_pkg::ReleaseRef, package: &watane_pkg::Package)
    -> Result<(), Problem>;   // 10.4.2 steps 2 to 4 (the tag is the ReleaseRef); Err is the warning, with folder removed

// api.rs
pub struct Client { /* base URL, ureq::Agent */ }
impl Client {
    pub fn for_home(home: &Path) -> Result<Option<Client>, Problem>;   // None: no run.json or no answer
    pub fn home_status(home: &Path) -> Option<serde_json::Value>;
    pub fn for_app(home: &Path, rerun: Option<&str>) -> Result<Client, Problem>;   // 2.2: rerun ends the retry fixes; None keeps publish's older text; 9.6: a home host with the app, else env.host_not_running
    pub fn install(&self, folders: &[PathBuf]) -> Result<Vec<InstalledMod>, Problem>;   // preview: 60 s
    pub fn install_wait(&self, folders: &[PathBuf], wait: u64) -> Result<Vec<InstalledMod>, Problem>;   // home: --wait seconds
    pub fn search(&self, text: &str, publisher: Option<&str>, interface: Option<&str>) -> Result<serde_json::Value, Problem>;   // POST /api/search, 30 s
    pub fn releases(&self) -> Result<serde_json::Value, Problem>;   // GET /api/releases, status timeout (2 s)
    pub fn publish_with_links(&self, package: &watane_pkg::Package, wait: Duration, links: &[String]) -> Result<serde_json::Value, Problem>;
    pub fn fetch(&self, target: &str) -> Result<(watane_pkg::ReleaseRef, watane_pkg::Package), Problem>;
}

// preview.rs
pub fn find_watane() -> Result<PathBuf, Problem>;
pub fn serve(dir: &Path, env: &Env) -> Result<serde_json::Value, Vec<Problem>>;
pub fn stop(dir: &Path, env: &Env) -> Result<serde_json::Value, Vec<Problem>>;
```

The module `scripted` (18.3) holds `ScriptedResponses`, `Reply`,
`SseEvent`, `Judge`, `Play` and `Recorded`, behind the feature `fake-claude`.
Their signatures are those of 18.3. Only dev's own tests and repositories
outside watane use this API (13).

## 13. Provides to other subsystems

Realises: – (what dev offers the other subsystems)

- The program `watane-dev`: the commands, the envelope and the results of
  section 2, and the exit statuses. The journey tests and coding agents use
  only this.
- `watane-dev test <folder>`: `app` and `host` may use it to build their
  fixture mods (app `TECHNICAL.md` section 15).
- The template and the contract test form (sections 4 and 8), for makers.
- The file `.watane-dev.json` belongs to dev; no other subsystem reads it.
- The agent layer fakes (18): two programs, `fake-claude` and `scripted-responses` (spawned by `host` tests, `app` tests, the preview and the repositories of the agent layer, as they spawn `watane-dev`), and the Rust API `ScriptedResponses` of the module `scripted` for dev's own tests and for repositories outside watane. No watane subsystem links the crate (spec §2). Both programs ship in the release (18.1).
- Otherwise no library API: no sibling may depend on the crate `watane-dev`, and the Rust API above is no exception for them.

## 14. Needs from other subsystems

Realises: – (what dev needs from the other subsystems)

If a sibling's final `TECHNICAL.md` gives an item under another name, use
it and change this list.

**pkg** (`watane_pkg`):
- `Slug: FromStr + Display`, with the grammar of pkg section 3.
- `Mod::read(dir) -> Result<Mod, ModError>`; `ModError::Invalid(Vec<Violation { rule, file, message }>)`, `ModError::Io`.
- On `Mod`: `slug()`, `version()`, `name()`, `world()` (`exports`,
  `events`, `calls`, `subscriptions` as `InterfaceName`), `page()`,
  `logic()`, `grants()`, `deps()`, `check_component()`.
- `impl Display for Grant`, `Deps::iter()` (slug, publisher or none).
- `add_provider(dir, &provider, None)`.
- `pack(dir, include_source) -> Result<Package, PackageError>`;
  `Package::{id, as_bytes, has_source, paths, from_bytes}`.
- The layout: `wit/deps/watane-host/` is the host package; `logic.wasm` at
  the folder root; `pack` reads only its listed paths.

**host** (`watane_host` and the program `watane`):
- `ASYNC_HOST_WIT: &str`.
- `default_home() -> Result<PathBuf, HostError>`;
  `RunInfo::read(home) -> Result<Option<RunInfo>, HostError>` with `pid`
  and `port`.
- `Ready` (Serialize, Deserialize): the ready line, with `api`, `mcp`,
  `token`.
- `Harness::open(built_mod, Fakes)`, `Harness::call(function, args)`;
  `Harness::call_as(function, args, caller, scope)` on a disposable preview home,
  `validate_caller_scope_fixture(bytes)` for preflight of the preview-only JSON map,
  and `watane --preview --caller-scope-fixture <file>` for a served preview;
  `Fakes`, `Outcome { value, events }`, `EventRecord { interface, function, args }`,
  `CallError { code, message }` whose `CallCode` is serialized to its wire
  text by `CallError` (used for `fails` matching).
  `Harness::deliver(function, args)` invokes a short subscription name;
  `Harness::functions()` and
  `FunctionInfo` serve the toolsets; dev's `test.uncovered` does not wait for them.
- The program: `watane --preview <dir>` prints the ready line on stdout
  and then writes only to stderr; SIGTERM stops it and removes `run.json`.
  In a preview, the toolset `preview` holds every function of every
  enabled mod, also of mods installed later.
- Local API: `GET /api/status` (`mode`, `home`, `app`);
  `POST /api/install {"folders": [...]}` → `{"installed": [InstalledMod]}`,
  waiting for the participant in a home; errors
  `{"error": {"code", "message"}}`, code `refused` for a no.
- A folder with the slug of an installed local mod updates it, and the state
  stays (identity `local/<slug>`).

**app**: `POST /api/publish` with the package bytes
(`application/octet-stream`) on the home host's port →
`{"release": "<publisher key>/<slug>@<version>", "site", "link"}`
after the participant confirms; code `refused` for a no. A duplicate version
returns 409 `version_exists` with message `release <ref> already exists at seq <n>`.
`GET /api/releases` returns 200
`{"releases":[{"slug":string,"version":string,"release":string,"seq":number,"link":string|null}]}`,
one object per own release in seq order (empty: `{"releases":[]}`), using the
current site URL; no site URL means `link: null`. Dist not open gives 503
`unavailable`. This supports discovery before building and after a publish
wait expires; dev maps an error answer to `host.refused`. The consent view
shows whether the package holds source.
`POST /api/search` takes `{"text":string,"publisher":string|null,"interface":string|null}`
and returns `{"indexes":number,"results":[...]}` (app 8.2); 400 is
`bad_request`, 503 is `unavailable`. `POST /api/fetch` with `{"link"}` or `{"release"}`
answers the package bytes with `Watane-Release` and `Watane-Package`
headers (app 8.3); `/api/publish` adds `providers` (app 8.1).

**pkg**: `Package::unpack`, `PackageId::of`, `MAX_PACKAGE_BYTES`,
`ReleaseRef: FromStr`, `add_provider(dir, &provider, Some(key))`, and
`Mod::origin`; `mod.toml` `[origin]` (pkg 4.2).

**host**: a preview links a provider by slug (W27, host 4.2).

**pkg**: `mod.toml` `repository` and `Mod::repository() -> Option<&str>` (pkg 4.2).

**Programs**: the maker's `git` (2.28 or newer, for `init -b`) and
`gh`, on `PATH` (10.4). They are not siblings; tests use real git and `fake-gh`.

**host** (host 19.9, 12.2):
- `watane --preview <dir> ... --fake-claude <path>`, which calls `Host::set_fake_claude(&self, program: &Path)` (a preview only): `serve` passes the `fake-claude` it linked (9.3, 18.4). Tests in a participant home give the path through their fake `AccountSource::claude_binary()` (host 19.4).
- The debug-only host hook `Host::set_test_net(&self, TestNet)` and `pub struct TestNet { pub routes: Vec<(String, SocketAddr)>, pub root_pem: String }`: a host test spawns `scripted-responses`, reads its addresses and `ca_pem` from its first line (18.3) and passes `routes` for `api.openai.com` and the judge host with that root. Both `watane_dev_profile` and `debug_assertions` must be set; the hook is absent in release.
- A preview refuses the two Claude Code grants and participant accounts
  (W5; F-MAKE-4). It offers fake Claude Code and, in development builds,
  scripted OpenAI (18.4; host 19.9).

**host** (0.2.0; host 6.6 and 2.6): `ASYNC_HOST_WIT` holds `watane:host@0.2.0`; the
Harness runs an async export to its return, reads each future and stream of
the result to its end into the forms of 8.1, and fakes finite byte-list
futures and byte or byte-list streams, and a `wasi:http/client` response whose body comes in parts.
**pkg** (0.2.0; pkg 4.7): `Mod::read` accepts `watane:host@0.2.0`,
and refuses a payload type that `spec/TECHNICAL.md` 4 does not allow in a linked interface or a
page-callable function as `invalid_mod`. dev only reports it.


**install**: the distribution of `watane-dev` must pack `fake-claude` and `scripted-responses` beside `watane-dev` (9.1 finds `fake-claude` there), built with `--features fake-claude` (1.1). This is a need of `install/`, which dev does not edit.

**pkg**: the grants `ClaudeCode` and `ClaudeCodeShell` (pkg 5.1), so that `check` shows a mod that imports the new interfaces.

**app**: nothing; the fakes need no app.

**Crates**: `claude-codes` with its types feature, as a dev-dependency only: the tests of `fake-claude` parse its lines with the kernel's types (agentic-harness TECHNICAL 13; 18.1); for `ScriptedResponses`, a TLS server library and a test certificate generator, both only under the feature `fake-claude`, named by the stage D brief.

**log**, **dist**: nothing directly; through the home host only.

## 15. Test plan

Realises: – (how each scenario is proved)

Each oracle is literal, read independently from fixture files, or computed by
an independent tool; never call the code under test for the expectation.
Default `cargo test -p watane-dev` has a 120 s wall budget with binaries compiled.
Cold builds, real preview life cycles and journeys are `slow:`; asserted
execution deadlines are `timing:`. The missing-vendor regression runs by default.
The vendor-script integration runs offline only when registry metadata confirms
that the local cache has the crates; otherwise its ignored
`ac3_vendor_script_with_registry_downloads` counterpart runs the bootstrap.

Cache experiment: original cold 33.41 s, same path warm 6.78 s, copied cache 13.68 s; the cache-path remap changes Cargo's rustflags fingerprint, so `tests/support/mod.rs` builds one template and every dev test binary shares that original cache folder, never a copy. The folder is `<target>/tmp/watane-dev-warm` (`CARGO_TARGET_TMPDIR`), built under a file lock and kept between runs, not a `TempDir`; a changed `watane-dev` binary rebuilds the template but keeps the cache's `target/`, so Cargo recompiles only what changed: a `static` is never dropped, so a `$TMPDIR` cache leaked GBs per run. `cargo clean` removes it.

Tests keep their mod folders independent. The builder's per-slug lock guards
source preparation and compilation; the unit fixture also serializes its
runs. Tests of two caches, stale dep-info, or missing vendor keep isolated
caches. Only the first two need cold builds and are slow. Commands which
stop before compilation need no warmed cache. No product code changes.

### 15.1 Unit tests (in the modules)

| Module | Tests and rules | Level / oracle |
|---|---|---|
| outcome | `ac3_exit_classes_and_problem_envelope_dev_f_3`, `ac3_previous_preview_is_only_a_warning` | unit: literal status 1–5, codes, JSON and warning text |
| template | existing render, page and guide tests | unit: literal strings and file contents |
| check | `ac3_twenty_literal_manifests`, `ac3_invalid_toml_names_file_and_line`, `ac3_dev_s5_and_s8_file_codes_locations_and_fixes_dev_f_11`, `ac3_dev_s6_and_s7_manifest_codes_locations_and_fixes_dev_f_2_dev_f_11`, `ac3_check_repairs_host_wit_and_skips_git_links`, `ac3_logic_needs_contract_but_page_only_does_not` | unit: every builder check code, file, line, message and fix; missing locations are literal null |
| allowlist | `ac3_source_vendor_fix_is_absolute_bootstrap_command`, `ac3_custom_vendor_fix_targets_that_path`, `ac3_vendor_lookup_order_and_fix_texts`, existing pins/checksum tests | unit: literal pins, error, lookup order and bootstrap output-path fix |
| toolchain | `ac3_doctor_toolchain_gap_texts_and_fixes` | unit: toolchain and missing-target error/fix |
| builder | `ac3_dep_info_parses_escaped_spaces_and_checks_all_allowed_roots_dev_f_14`, `ac6_cargo_config_quotes_paths_and_restricts_environment_dev_f_12`, `ac3_compiler_failure_code_location_and_fix` | unit: literal paths, flags and environment keys |
| unit | existing `ac1_parse_*`, `ac2_parse_*`; `ac3_panic_classification_counts_location_and_fix`, `ac3_wasm_exit_trap_and_limit_classifications`, `ac3_unit_host_imports_are_unknown_import_traps` | unit: literal libtest output; tiny literal WASI commands prove unsuccessful exit, interrupt, memory limit and trap classifications without Cargo |
| contract | existing parse/run_steps tests, `ac3_single_event_equality_and_failure_payloads` | unit: literal returns, failures, events, short/full names, order, numeric equality, delivery and fakes |
| preview | `followed_read_fixture` (`tests/it/scripted_preview.rs`): explicit-follow fixture and in-memory base64 files only; missing file is 404 empty; invalid/duplicate rows refused; no participant graph or socket | literal fixture bytes, no-socket assertion and errors |
| preview | `env_fixture_refuses_invalid_input_before_serve`: missing, malformed, invalid-name and duplicate-name fixture errors precede serving | unit: literal JSON and error code |
| preview | `scripted_preview::env_preview_fixture`, `scripted_preview::scope_preview_approved_only`: fixture bytes reach only the preview host; path and content control reuse; a provider sees the approved caller scope, then none when absent | slow integration: real preview host and two committed Wasm mods |
| preview | `followed_keys_fixture_refuses_invalid_input_before_serve`: missing and duplicate fixture keys fail before serving; preview reuse compares path and bytes | unit: literal JSON and error code |
| preview | `ac4_mcp_from_literal_ready`, `ac6_serve_posts_all_folders_once_in_provider_order_dev_f_25`, `ac7_previous_warning_requires_answering_preview_and_names_page` | unit: literal Ready/JSON, loopback server; no real host |
| cli | existing provider-failure and next-page tests; `ac4_install_next_uses_last_available_page`, `ac7_install_help_and_default_wait`, `ac8_template_explains_home_install` | unit: absolute next/fixes, first failing provider, consumer page, install follow-up/help/guide |
| api | `ac2_wrong_host_status`, `ac5_install_timeout_and_host_errors`, `ac5_install_timeout_in_response_body`, `ac7_missing_released_provider_names_app_install_fix`, `ac3_fetch_refuses_corrupt_headers_bytes_and_app_errors` | loopback unit: literal status and error answers, delayed headers and body |
| json_eq | `ac7_json_equality_literal_pairs` | unit: literal number, type, nesting, order and large-integer pairs |
| deps | `ac3_missing_provider_text_and_fix`, `ac3_local_order_and_missing_folders` | unit: literal order, missing-provider message/fix |
| build_on | `ac1_package_declaration_accepts_comments_and_whitespace`, `ac1_files_are_sorted_by_relative_path_text` | unit: WIT package declaration with comments and spacing; textual path order |
| share | `tests/it/share.rs` asserts whole command lists on the scripted runner (15.4); here: the command lists of 10.4.1 steps 5 and 6 for a new and an existing `.git`; the `push_failed` fix from the failed index (quoting as 2.4); URL equality (trailing `/`, `.git`); `raw` from stored origin URLs (`https://github.com/o/r`, `.../r.git`, `git@github.com:o/r`, another host); the gh stderr classes (404, 401, `gh auth login`, other); stage 11: first differing path of two packages (missing, extra, different, byte order), GitHub upstream parsing, and the watane branch list ending in repo edit | unit: literal argument vectors and texts; packages built by `watane_pkg::pack` from literal folders, no git run |

### 15.2 Scenario proofs (`tests/` unless qualified)

Release-managed project proofs (`pins::` in `src/pins.rs` and `tests/it/pins.rs`, 10.3.1): `pins::tests::ac1_the_lock_format_is_accepted_and_each_violation_names_its_cause`; `ac2_platform_pin_is_checked_before_any_helper_call`; `ac3_cold_cache_names_the_first_missing_provider`; `ac4_warm_cache_syncs_checks_and_tests_with_no_request` (the real `watane-fetch`, offline, against a cache filled with `watane_dist`'s `fetch_exact`); `ac5_a_newer_upstream_release_never_changes_the_staged_bytes`; `ac6_a_lock_that_disagrees_with_its_closure_is_refused_by_pin`; `ac7_helper_results_map_to_codes_and_the_helper_is_always_called` and `ac7_package_bytes_are_rechecked_against_the_locked_id` (fake helper scripts); `ac8_sync_writes_the_generated_view_and_a_stage_never_takes_it_from_the_project`; `ac9_problems_name_the_makers_files` and `ac9_install_and_publish_send_the_stage_and_keep_the_apps_consent` (`fake-watane`); `pins::tests::write_lock_is_sorted_indented_json_that_reads_back`; `ac10_a_project_without_a_lock_never_calls_the_helper`; `publish_push_is_refused_for_a_managed_project`; `serve_stop_of_a_managed_project_stops_the_preview_of_its_stage`; `fix5_ac3a_...` to `fix5_ac3d_...` (the recorded view, a kept unlocked folder, case-only slot names, a hard-linked `deps.json`), `fix5_a_record_path_outside_wit_deps_is_never_removed`, `fix5_sync_never_removes_a_maker_file_named_like_its_temp_file`, `fix5_sync_never_replaces_a_gitignore_it_cannot_read`; `regress_s427_sync_never_replaces_a_deps_json_it_did_not_write`, `regress_s427_a_lock_version_with_shell_text_never_reaches_a_fix`; `fix6_ac1_...` (unit, plain record keys), `fix6_ac2_...` (non-ASCII and case variants under `wit/`).

`deps update --watane` proofs: `update_ac1_moves_the_platform_pin_and_nothing_else`, `update_ac2_another_version_is_a_setup_block_and_no_write` and `pins::tests::update_ac2_the_setup_block_retry_keeps_a_hostile_folder_one_argument`, `pins::tests::update_ac3_declarations_cover_every_interface_of_the_host_wit`, `update_ac3_a_verified_old_host_wit_gives_a_declaration_diff`, `update_ac4_a_fresh_machine_still_updates_and_lists_the_new_declarations`, `update_ac5_same_version_other_digest_is_refused_and_same_digest_is_a_no_op`, `pins::tests::update_ac6_a_failed_write_leaves_the_old_lock`, `update_ac7_sync_offline_and_test_pass_after_the_update`, `update_ac2_next_syncs_the_providers_before_the_test`, `regress_s427_platform_retry_of_deps_sync_keeps_offline_and_json`.

Path and argument proofs: `publish::ac1_default_home_and_publish_retry_paths_are_canonical`
sets HOME through a symlink and clears WATANE_HOME, checking install, publish
and version-conflict paths. `publish::ac1_publish_raced_version_and_no_answer_keep_canonical_retry_paths`
covers POST races and timeouts; existing install/publish symlink tests cover
explicit and WATANE_HOME paths, including absent homes.
`install::ac2_missing_home_component_before_parent_is_environment_error`
checks the written path and exit class. `build_on::ac3_derive_discards_publisher_wasm_with_explicit_and_default_slug`
uses the prebuilt ratings component; `build_on::ac1_derive_source_guides_origin_mentions_and_default_slug_dev_f_38`
also pins the new title. `build_on::ac4_fake_fetch_bad_package_file_refuses_and_keeps_serving`
checks missing files and unreadable directories; `install::fake::ac2_fake_help_and_wrong_arguments`
pins both help flags. `envelope::ac5_argument_errors_name_every_command_in_text_and_json`
checks unknown subcommands, missing arguments and no arguments, the error,
fix and nonempty failure line. `envelope::ac6_s39_specs_cover_paths_derivation_fake_and_argument_errors`
pins these owning sections.

Names below identify current proofs, including the slow set. Command tests keep exit status, envelope and code wiring; detailed
rules belong to 15.1.

| Scenario | Test name(s) | Level |
|---|---|---|
| DEV-S-1 | `envelope::ac1_new_counter_template_envelope_dev_f_1_dev_f_6` | integration |
| DEV-S-2 | `envelope::ac2_existing_and_invalid_slug_change_nothing_dev_f_7` | integration |
| DEV-S-3 | `envelope::ac2_existing_and_invalid_slug_change_nothing_dev_f_7` | integration |
| DEV-S-4 | `unit_tests::ac1_ac2_template_unit_counts_and_warm_pipeline_dev_f_8_dev_f_18`, `contract::ac1_template_counts_and_component_export` | integration, shared warm cache; slow component-export pipeline |
| DEV-S-5 | `check::tests::ac3_dev_s5_and_s8_file_codes_locations_and_fixes_dev_f_11`; `builder::ac4_serve_rejects_before_cargo` | unit; integration wiring |
| DEV-S-6 | `check::tests::ac3_dev_s6_and_s7_manifest_codes_locations_and_fixes_dev_f_2_dev_f_11`; `builder::ac4_serve_rejects_before_cargo` | unit; integration wiring |
| DEV-S-7 | `check::tests::ac3_dev_s6_and_s7_manifest_codes_locations_and_fixes_dev_f_2_dev_f_11`; `builder::ac4_serve_rejects_before_cargo` | unit; integration wiring |
| DEV-S-8 | `check::tests::ac3_dev_s5_and_s8_file_codes_locations_and_fixes_dev_f_11`; `check::ac2_check_counter_mod_and_rejections_dev_f_9_dev_f_10` | unit; integration wiring |
| DEV-S-9 | `builder::ac5_missing_target_stops_before_cargo_dev_f_13_inst_f_13`, `doctor::ac5_missing_target_retains_toolchain_without_running_cargo_dev_f_30`; `toolchain::tests::ac3_doctor_toolchain_gap_texts_and_fixes` | integration; unit |
| DEV-S-10 | `builder::ac1_build_refuses_absolute_bytes_strings_and_relative_outside_reads_dev_f_14`, `unit_tests::ac2_unit_build_refuses_outside_reads_before_running_tests`, `unit_tests::ac3_fixed_mod_discards_stale_release_and_unit_dependencies` | slow |
| DEV-S-11 | `builder::ac7_build_sees_no_maker_secret_dev_f_15`, `builder::ac4_test_build_does_not_receive_shell_secret` | slow |
| DEV-S-12 | `builder::ac5_same_mod_at_different_paths_and_caches_has_identical_path_free_wasm_dev_f_16` | slow: two cold caches |
| DEV-S-13 | `builder::ac6_build_with_network_denied_dev_f_5_dev_f_12` → `ac6_build_counter_component` | slow; OS refusal permitted for nested sandbox |
| DEV-S-14 | `unit_tests::ac4_unit_tests_have_no_files_environment_or_network_dev_f_19`, `ac4_unit_host_imports_trap`; `unit::tests::ac3_unit_host_imports_are_unknown_import_traps` | integration, warm cache; slow Rust import wiring; unit trap |
| DEV-S-15 | `unit_tests::ac2_panic_names_assert_and_counts_remaining_tests`; `unit::tests::ac3_panic_classification_counts_location_and_fix` | integration; unit |
| DEV-S-16 | `unit_tests::ac11_endless_test_stops_with_exact_message_dev_f_19` (default suite, exact status/code/message, 60 s hang guard); `unit_tests::ac10_endless_test_stops_with_exact_message_within_deadline` (7 s over the second, build-cached run of the same endless source; first run untimed and checked for the same limit result); `unit::tests::ac3_wasm_exit_trap_and_limit_classifications` | integration; timing; unit classification |
| DEV-S-17 | `contract::ac3_each_contract_file_starts_from_fresh_state` (committed Wasm); `contract::ac3_literal_fresh_counter_failure_and_fresh_state_per_file_dev_f_20` (slow: full pipeline); `contract::tests::ac7_run_steps_uses_closure_arguments_and_continues_after_failures_dev_f_22` | integration; unit |
| DEV-S-18 | `contract::ac1_s11_fake_answers_provider_call_dev_f_21`, `ac1_s11_missing_fake_fails_dev_f_21` | integration: committed Wasm fixture |
| DEV-S-19 | `contract::ac2_s11_deliver_retains_state_and_emits`, `ac2_s11_deliver_compares_emitted_events_dev_f_22`, `ac2_s11_deliver_rejects_non_subscription`; `contract::tests::ac4_run_steps_events_exact_order_names_and_failed_calls`, `ac3_single_event_equality_and_failure_payloads` | integration: prebuilt; unit |
| DEV-S-20 | `unit_tests::ac5_logic_requires_contract_file_but_page_only_does_not_dev_f_23`, `contract::ac8_serve_does_not_start_preview_for_failed_or_absent_contracts_dev_f_25`; `check::tests::ac3_logic_needs_contract_but_page_only_does_not` | integration; slow serve pipeline; unit |
| DEV-S-21 | `serve::ac4_real_preview_serves_page_and_csp_dev_f_25`, `ac9_real_counter_page_calls_logic`, `ac1_preview_mcp_lists_and_calls_counter` | slow: needs WATANE_BIN |
| DEV-S-22 | `serve::ac5_serve_reuses_preview_and_updates_page_dev_f_27`, `ac2_edit_keeps_data_and_updates_logic_and_page_dev_f_27`, `ac2_reused_preview_keeps_mcp` | slow: needs WATANE_BIN |
| DEV-S-68 | `serve::ac1_s205_a_disabled_preview_mod_comes_back_on_serve` | slow: needs WATANE_BIN |
| DEV-S-23 | `serve::ac6_stop_closes_port_and_removes_preview_dev_f_28`, `ac6_stop_works_after_mod_files_are_broken`; stop regression tests in `serve.rs` | slow: needs WATANE_BIN; integration stop regressions |
| DEV-S-24 | `serve::ac7b_missing_host_has_environment_error_and_doctor_next_dev_f_29` | integration |
| DEV-S-25 | `add::ac1_dev_s25_add_copies_wit_and_reports_lines_dev_f_31`, `ac1_two_adds_write_sorted_local_paths_and_preserve_consumer_world` | integration |
| DEV-S-26 | `add::ac2_dev_s26_cycle_changes_nothing_dev_f_32`, `ac3_self_and_missing_provider_dev_f_32` | integration |
| DEV-S-27 | `install::ac1_no_host_precedes_pipeline_dev_f_34`; `api::tests::ac2_wrong_host_status`; `install::ac2_real_home_without_app` | integration without build; loopback unit; slow real host |
| DEV-S-28 | `install::fake::ac3_declined_dev_f_33` | integration: page-only, no Rust build |
| DEV-S-29 | `install::fake::ac4_page_only_result_and_failed_pipeline_dev_f_33`; `install::fake::ac4_provider_order_result_and_failed_pipeline_dev_f_33` | integration: page-only result, next and no request on failure; slow integration: order of two dependent Rust templates |
| DEV-S-30 | `publish::s402_unknown_provider_folder_sends_nothing_dev_f_54` | integration: no build or host request |
| DEV-S-69 | `publish::s402_local_providers_publish_first_in_one_request_dev_f_54` | integration against `fake-watane` |
| DEV-S-70 | `publish::s402_declined_provider_stops_the_order_dev_f_54` | integration against `fake-watane` |
| DEV-S-31 | `publish::ac3_ac6_page_package_and_answer_dev_f_35`, `publish::ac3_logic_source_selection` | page-only integration; slow Rust source selection |
| DEV-S-33 | `search::s33_results_pass_through_dev_f_37` | integration against `fake-watane` |
| DEV-S-34 | `search::s34_no_index_next` | integration against `fake-watane` |
| DEV-S-32 | `envelope::ac8_json_argument_errors_use_envelope_dev_f_1_dev_f_3`, `check::ac2_check_counter_mod_and_rejections_dev_f_9_dev_f_10`; `outcome::tests::ac3_exit_classes_and_problem_envelope_dev_f_3` | integration; unit all exit classes |
| DEV-S-35 | `build_on::ac1_derive_source_guides_origin_mentions_and_default_slug_dev_f_38`; `builder::regress_s47_test_keeps_packaged_logic_without_source`; `contract::ac5_s47_test_accepts_prebuilt_wasm_without_manifest` | integration: fake fetch, source package; prebuilt logic bytes preserved, check and contract run, build and unit skipped, exit 0, no preview created by test |
| DEV-S-36 | `build_on::ac2_no_source_writes_nothing_dev_f_40` | integration: no-source package |
| DEV-S-37 | `build_on::ac3_exists_precedes_fetch_and_absent_app_writes_nothing` | integration: no build |
| DEV-S-38 | `build_on::ac4_add_release_records_publisher_wit_link_and_rejects_bad_target_dev_f_39`, `build_on::ac4_transitive_releases_are_fetched_by_reference_and_bounded_dev_f_39`, `api::tests::ac4_released_provider_walk_stops_at_thirty_two_packages` | integration: prebuilt provider |
| DEV-S-39 | `build_on::ac5_offline_contract_and_fake_preview_provider_order_dev_f_39_dev_f_41`, `build_on::ac5_missing_released_cache_has_actionable_fix`, `build_on::ac5_real_preview_installs_released_provider_before_consumer` | integration: warm consumer pipeline; slow real preview |
| DEV-S-40 | `build_on::ac6_publish_unlisted_warning_provider_links_and_default_list_dev_f_42`, `build_on::ac6_publish_passes_recorded_provider_link`, `cli::tests::ac6_publish_timeout_allows_each_foreign_provider_listing` | integration: page; warm consumer pipeline |
| DEV-S-41 | `share::real::ac1_e2e_first_push_creates_both_repositories_and_names_the_mod_repository_dev_f_43_dev_f_44`; `share::ac1_first_push_runs_the_commands_of_10_4_1_dev_f_43_dev_f_44`, `ac1_nothing_staged_skips_the_commit`, `ac1_pushed_repository_is_fetched_and_reset_before_the_commit`, `ac2_owner_creates_and_pushes_both_repositories_dev_f_43`, `ac1_owner_preserved_in_recovery_commands` | end to end: fake-watane, fake-gh, real git, local bare remotes; page-only mod. In-process on the scripted runner (15.4): the exact command list |
| DEV-S-42 | `share::real::ac2_e2e_second_version_pushes_without_creating` | end to end, as DEV-S-41; the gitconfig's `insteadOf` is active, so `raw` proves the stored URL is read |
| DEV-S-43 | `share::ac3_missing_git_or_gh_stops_before_anything_dev_f_45` | in-process, scripted runner: git, then gh not found |
| DEV-S-44 | `share::ac3_gh_not_logged_in_or_no_git_identity_dev_f_45` | in-process, scripted runner: gh's not-logged-in answer; git's identity error; no network |
| DEV-S-45 | `share::ac4_refused_push_reports_release_and_finishing_commands_dev_f_46`, `ac4_failures_in_both_lists_join_their_finishing_commands` | in-process, scripted runner: a refused push; failures in both lists |
| DEV-S-46 | `share::ac5_no_source_pushes_only_the_site_dev_f_44`; `share::ac5_origin_differs_and_foreign_repository_stop_before_anything_dev_f_44`, `ac5_named_repository_is_used_on_any_host`, `ac6_prebuilt_mod_keeps_logic_wasm_in_commit`, `ac3_missing_app_retry_keeps_push_and_package_options` | in-process, scripted runner |
| DEV-S-47 | `share::ac6_new_from_clones_the_tag_and_keeps_only_package_files_dev_f_47`; `share::real::ac8_e2e_new_from_clones_then_first_push_forks_dev_f_44` | in-process: the scripted clone copies the tagged tree; end to end: a real clone of a tag pushed to a local remote |
| DEV-S-48 | `share::ac7_tampered_tag_falls_back_to_the_package_dev_f_47` | in-process: the scripted clone holds a changed file |
| DEV-S-49 | `share::ac7_unreachable_repository_falls_back_to_the_package_dev_f_47`, `share::ac3_package_without_repository_has_no_fork_warning` | in-process: clone fails, git not found; a package with no repository runs no git |
| DEV-S-50 | `share::ac8_derived_mod_forks_on_first_push_dev_f_43`, `share::ac8_rerun_after_decline_reuses_fork_and_sets_default_branch`, `ac8_late_or_unfinished_fork_is_used`, `ac3_owner_matching_login_case_insensitively_omits_organization`; `share::real::ac8_e2e_new_from_clones_then_first_push_forks_dev_f_44` | in-process, scripted gh as `carol`: the exact fork, rename and default-branch commands; end to end: fake-gh forks a real remote, its upstream URL ends in `.git` |
| DEV-S-51 | `share::ac8_existing_fork_falls_back_to_a_new_repository_dev_f_43`, `share::ac8_derived_without_upstream_warns`, `ac3_owner_forks_and_existing_fork_fallback` | in-process, scripted runner: gh answers with another fork; a derived mod without upstream |
| DEV-S-52 | `contract::ac_collect_fake_and_answer_dev_f_48` | integration: the `menu` and `item` folders of the scenario, on the real `Harness` |
| DEV-S-53 | `contract::ac_manage_fake_and_records_dev_f_49` (integration, on host's prebuilt `manager` fixture and the real `Harness`); `contract::tests::manages_mismatch_report` (unit, `run_steps` with a closure) | integration and unit: the literal steps of the scenario |
| DEV-S-54 | `fake_claude::ac2_default_script_over_pipes_dev_f_50`, `fake_claude::ac2_script_overrides_and_hooks`, `fake_claude::ac6_ask_check_cancel_and_answers_dev_f_50`, `fake_claude::ac4_log_holds_arguments_environment_and_stdin_in_order_dev_f_50` | child process |
| DEV-S-55 | `fake_claude::ac3_missing_and_forbidden_arguments_exit_64_dev_f_50` | child process |
| DEV-S-56 | `fake_claude::ac5_lines_no_step_awaits_exit_70`, `fake_claude::ac5_expect_user_contains_mismatch_exits_70` | child process |
| DEV-S-57 | `fake_claude::ac6_ask_check_cancel_and_answers_dev_f_50`, `fake_claude::ac6_sleep_exit_and_crash_dev_f_50`, `fake_claude::ac6_hang_ignores_stdin_until_killed` | child process |
| DEV-S-58 | `scripted::ac3_sse_events_each_one_write_dev_f_51`, `scripted::ac4_token_and_whole_requests_dev_f_51`; `scripted_host::ac1_case_3_a_scripted_turn_streams_into_the_mod_with_the_accounts_token` | https client |
| DEV-S-59 | `scripted::ac2_script_in_order_last_repeats`, `scripted::ac3_status_usage_limit_redirect_raw_dev_f_51`, `scripted::ac3_cut_has_no_completed`, `scripted::ac3_reset_and_stall`; `scripted_host::ac2_case_19_a_redirect_is_an_item_and_is_not_followed`, `ac2_case_19_a_usage_limit_and_a_server_error_arrive_as_items_and_the_stream_closes`, `ac2_case_19_stall_ends_idle_timeout_cut_ends_closed_and_reset_ends_failed` | https client |
| DEV-S-60 | `scripted::ac2_default_script_models_and_404_dev_f_51`; `scripted_host::ac2_case_19_models_with_the_account_streams_the_models_answer` | https client |
| DEV-S-61 | `scripted::ac1_two_origins_and_one_authority_dev_f_51` | https client |
| DEV-S-62 | `scripted::ac5_judge_plays_dev_f_51` | https client |
| DEV-S-63 | `scripted::ac5_judge_key_and_repeat` | https client |
| DEV-S-64 | `preview::unix::tests::ac7_link_writes_default_script_once_and_keeps_the_makers_dev_f_52`, `preview::unix::tests::ac7_link_is_replaced_and_copied_where_linking_fails`, `preview::unix::tests::ac7_find_fake_claude_reads_the_variable`, `preview::unix::tests::ac7_spawn_arguments_with_and_without_the_fake`, `doctor::tests::ac7_fake_claude_field_and_warning_dev_f_52`; `fake_claude::ac7_serve_passes_the_flag_to_the_host_dev_f_52` (slow) | unit: temp folder, literal script and argument vector; slow: the full `serve` against `fake-watane` |
| DEV-S-67 | `scripted_preview::*`, `preview::unix::tests::s114_restart_*` | CLI diagnostics, loopback scripted preview, and the home lock across shutdown |
| DEV-S-65 | `scripted::ac6_program_default_and_log_dev_f_51`, `scripted::ac6_program_script_file`, `scripted::ac6_program_refuses_unknown_script_fields`, `scripted::ac6_program_ends_on_sigterm` (Unix), `scripted_format::tests::ac3_unknown_fields_are_refused_at_every_level`, `preview::openai::tests::ac2_read_script_names_an_unknown_field_the_file_and_the_fix` (Unix) | child process and script validation |
| DEV-S-71 | `s460::dev_f_60_reader_drop_and_write_timeout_are_offline_contract_fakes`, `s460::dev_f_60_unfaked_reader_calls_are_deterministic`, `s460::dev_f_60_malformed_reader_fake_names_the_wit_error`, `s460::dev_f_60_synthetic_attach_has_finite_stream_and_later_reader_gone`, `s460::dev_f_60_no_fake_cannot_attach_without_a_page`, `s460::dev_f_60_reader_stream_rejects_non_fakeable_functions_at_file_read` | integration: committed 0.2.0 Wasm fixture and the real Harness; no network |
| DEV-S-72 | `contract::s564_dev_f_62_state_write_after_await_warns_only_for_stale_read` | integration: template mod with faked awaited package call; warning message, fix and line |
| J1 | `journey::ac1_j1_reading_list_on_real_programs` | journey: slow, needs WATANE_BIN |
| S11 | `journey_s11::ac4_s11_call_and_event_across_two_served_mods` | journey: slow, needs WATANE_BIN |

A row marked `planned` names a proof that does not exist yet; the map test checks
its scenario coverage but skips proof-function existence while the mark stands.

`ac3_literal_fresh_counter_failure_and_fresh_state_per_file_dev_f_20` is in
the slow set: it drives the full check/build/unit/contract pipeline;
`ac3_each_contract_file_starts_from_fresh_state` proves fresh state per file on
the committed recommendations component.
`ac6_bad_contract_file_names_file` uses the committed recommendations component,
so its parser/location proof needs no template build.

The successful unit pipeline also proves unchanged dependency timestamps, avoiding
a second command just to check cache reuse.

Removed command assertions and their named replacements:

| Removed test/assertions | Replacement proving the same rule |
|---|---|
| `check::ac3_check_rejects_builder_inputs`: build script, build-dependencies, proc macro, rand, named file and allowed-crates fix | `check::tests::ac3_dev_s5_and_s8_file_codes_locations_and_fixes_dev_f_11`, `ac3_dev_s6_and_s7_manifest_codes_locations_and_fixes_dev_f_2_dev_f_11`; command code/status wiring retained in `builder::ac4_serve_rejects_before_cargo` |
| `contract::ac4_events_match_short_and_full_names_and_exact_lists`: each literal event list, status, failure code, step, expected and got | `contract::tests::ac3_single_event_equality_and_failure_payloads`, `ac4_run_steps_events_exact_order_names_and_failed_calls`; contract error code/status remains in `ac3_literal_fresh_counter_failure_and_fresh_state_per_file_dev_f_20` |
| `contract::ac5_expected_call_failures`: boolean, matching substring, mismatching substring, unexpected success and status/code | `contract::tests::ac5_run_steps_fails_boolean_and_substring_and_unexpected_results_dev_f_22`; command error wiring remains in `ac3_literal_fresh_counter_failure_and_fresh_state_per_file_dev_f_20` |
| `add::ac4_local_order_and_missing_folders`: provider order, both missing-folder forms, error code/text/fix | moved verbatim to `deps::tests::ac3_local_order_and_missing_folders` with direct fixture construction; also `ac3_missing_provider_text_and_fix` |
| `envelope::ac8_public_outcome_types_match_section_12`: class, status, code serialization, cloned problem envelope | moved to `outcome::tests::ac3_exit_classes_and_problem_envelope_dev_f_3` |
| `contract::ac6_bad_contract_file_names_file`: command exit assertion | direct prebuilt-fixture integration still asserts `test.contract_file` and its file; `ac3_literal_fresh_counter_failure_and_fresh_state_per_file_dev_f_20` keeps mod exit-class wiring, `contract::tests::ac6_parse_rejects_literal_invalid_files` proves syntax refusal |
| `serve::ac7b_missing_host_has_environment_error_and_doctor_next_dev_f_29`: template logic fixture replaced by page-only fixture | same command error/fix/next assertions; logic pipeline reaching missing host remains in slow `builder::ac6_build_counter_component` |

The real-host slow set reads `WATANE_BIN`. Run it with
`cargo build -p watane-host` then
`WATANE_BIN=$PWD/../target/debug/watane cargo test -p watane-dev -- --include-ignored`.
DEV-S-13 may be refused by the outer OS sandbox; `timing:` tests require a
quiet machine. `envelope::ac4_ignored_tests_explain_their_cost_or_refusal`
checks the ignore reasons; `unit_tests::ac1_ac2_template_unit_counts_and_warm_pipeline_dev_f_8_dev_f_18`
checks cache identity and unchanged dependency artifact timestamps across reuse.
S12b adds page-only decline/text command pipelines and loopback unit stubs
to the default suite; no additional Rust fixture build or warm cache is needed.
The ordered successful install needs two logic mods (pkg forbids imports in
a page-only mod), so `install::fake::ac4_provider_order_result_and_failed_pipeline_dev_f_33`
is slow and uses one isolated cache for both templates.
`api::tests::ac5_install_timeout_and_host_errors` proves the wait/error mapping;
`install::fake::ac6_fake_preview_status_publish_and_ready` proves the fake transport
with a real page package. S21c adds `publish::ac2_no_app_precedes_pipeline_dev_f_34`,
`ac4_declined_names_publishing_and_asks_before_retry_dev_f_35`,
`ac5_failed_pipeline_sends_nothing_dev_f_35` and `ac7_text_output_and_help_walk`.
`api::tests::ac4_publish_request_and_answer` and
`ac4_publish_timeout_and_host_errors` prove the binary request and error mapping.
`api::tests::ac2_search_errors_preserve_app_messages_and_name_app` proves search
400/503/refused mapping; `ac5_search_timeout_is_thirty_seconds` is a timing
proof of the 30 s bound. `search::ac8_search_text_flattens_results` proves text output.
`publish::ac3_logic_source_selection` is slow because it builds and tests
Rust; the default publish proofs use page-only mods with a test source file,
adding no cold Rust fixture build to the 120-second budget.

Recovery proofs (default suite unless marked):

| Acceptance | Proof |
|---|---|
| AC1 | `build_on::tests::ac1_store_recovers_partial_temps_and_keeps_existing_provider`: partial current/killed temps, complete unpack, existing-folder preservation and no current temp |
| AC2 | `api::tests::ac2_fetch_errors_name_link_and_publisher_recovery`: exact 409/502 fix and message over loopback |
| AC3 | `api::tests::ac3_fetch_refuses_corrupt_headers_bytes_and_app_errors`: missing/malformed headers, mismatched release/id/body/WIT, invalid bytes, no store in fetch |
| AC4 | `api::tests::ac4_app_5xx_names_data_failure_or_app_log_for_every_request`, `outcome::tests::ac3_exit_classes_and_problem_envelope_dev_f_3`, `search::ac2_search_app_failure_names_app`: all five routes, exact home/message/fix, code/class/exit |
| AC5 | `api::tests::ac5_missing_released_provider_includes_stored_link`; `ac7_missing_released_provider_names_app_install_fix` retains no-link text |
| AC6 | `cli::tests::ac6_failed_test_and_serve_name_first_failure_and_fallback`, `unit::tests::ac3_panic_classification_counts_location_and_fix`, `ac3_wasm_exit_trap_and_limit_classifications`, `contract::ac6_contract_recovery_names_file_step_and_call`; existing cli provider tests retain --dir |
| AC7 | `check::tests::ac7_own_provider_diagnostics_use_identity_and_actual_folder`, `check::ac7_deps_only_own_slug_never_suggests_importing_itself`; `check::ac7_own_package_in_different_folder_names_actual_folder` (pkg's duplicate-package error mapped to the actual folder) |
| AC8 | `envelope::ac8_s39_recovery_contract_is_documented` checks 2.2, 9.6, 10.1 and this section; scenario behavior is unchanged, so FUNCTIONAL.md is unchanged |

### 15.3 The fake host (`src/bin/fake-watane.rs`, feature `fake-host`)

Arguments `--preview <dir>` (run a fake preview host) or `--home <dir>`
(run a fake home host with app consent); `--preview <dir>` may be followed by
`--fake-claude <program>`. It writes the arguments it was started with,
as a JSON array of strings, to `<dir>/args.json`. `--help` and `-h` print usage
with both arguments and their purposes, then exit 0. Wrong arguments
print usage and exit non-zero. `install::fake::ac2_fake_help_and_wrong_arguments`
proves both help flags and invalid invocations. It listens on
`127.0.0.1:0` with `tiny_http`, writes `<dir>/run.json`
(`{"watane":1,"pid","port","mode"}`), prints a ready line in the form of
`watane_host::Ready` (token `wt_fake` in a preview, `null` in a home), and
answers `GET /api/status` (`app: true` in a home), `GET /api/releases`, `POST /api/install` and
`POST /api/publish`, `POST /api/search` and `POST /api/fetch`. Search records its JSON body as
`<dir>/requests/<n>-search` and returns status 200 with `fake.json`'s `search`
value unchanged when set (any JSON body), otherwise `{"indexes":0,"results":[]}`.
Search ignores the consent `answer` setting. `POST /api/fetch` likewise ignores
consent and records its JSON body as `<dir>/requests/<n>-fetch`. `fake.json`
`"fetch"` is an object keyed by link text or ReleaseRef text. Each value is
`{"release":"<ReleaseRef>","package":"<path of a package file>"}`. A known key
answers 200 with those bytes, `Content-Type: application/octet-stream`,
`Watane-Release` from the entry and `Watane-Package` computed from the bytes.
An unknown key answers 409 `fetch_refused`. A missing or unreadable
`package` file also answers 409 `fetch_refused`, with a message naming the
file, and the fake keeps serving subsequent requests. `fake.json` `"providers"`
(default `[]`) is copied into the publish answer unchanged. For publish header
assertions, the fake records `Watane-Provider-Links` in `<n>-provider-links`.
It stores each request body as
`<dir>/requests/<n>-<path>`. `<dir>/fake.json` (`{"answer": "approve" |
"decline" | "never"}`, default approve) sets the answer; `never` holds each
`/api/install` and `/api/publish` request open and unanswered until the fake is
killed, and still answers every other request (status, releases, search, a
second install); decline answers 403
`{"error":{"code":"refused","message":"declined"}}`. An installed folder
gets local name = mod slug (including cached folders named by package id)
and a page URL if it has `ui/`. Publish approves
by decoding and unpacking the posted package: `release` is
`<fake key>/<slug>@<version>`, `site` is `<dir>/site`, and `link` is
`https://fake.invalid/#<slug>`. `GET /api/releases` returns `{"releases":[]}`
before any publish, then the releases published in this home (slug, version,
release, seq starting at 1, and link), retained in `releases.json` across
fake restarts. `fake.json` may preset `releases` (including an empty list to
simulate a stale app view), and `link` (including null); the link override
also applies to listed releases, modeling a site URL set after publication.
Invalid packages get 400 `invalid_package`;
it records raw package bytes and removes the temporary unpacked folder.
Status requests are not recorded; POST requests are numbered from 1, with names such as `1-install` and `2-publish`. Install uses pkg
metadata and package ids and returns the host `InstalledMod` type. It serves no
page and no MCP. SIGTERM ends it (the default action).

## Not designed yet

None: every requirement of FUNCTIONAL has a design above.
