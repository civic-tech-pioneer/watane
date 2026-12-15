# dev: technical specification

How `watane-dev` does what `FUNCTIONAL.md` says. Sections 13 and 14 are
the contract with the other subsystems, section 15 the test plan, section
16 the build plan, section 17 the questions for `spec/`, section 18 the
fakes of the agent layer (step 11). The sibling names
used here follow the draft `TECHNICAL.md` files of `pkg`, `host` and `app`
of 2026-11-10; section 14 lists every item.

## 1. Crate and layout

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
  src/build_on.rs       step 5: `new --from`, `add --release`, released providers in the cache (10.1)
  src/share.rs          step 6: git and gh child processes; `publish --push`; the fork of `new --from` (10.4)
  src/api.rs            the local API client; find a running host
  src/preview.rs        `serve`; find the program `watane`
  src/bin/fake-watane.rs  a fake host for tests (feature `fake-host`)
  src/bin/fake-gh.rs    step 6: a fake `gh` for tests (feature `fake-host`, 15.4)
  src/bin/fake-claude.rs  step 11: a fake `claude` (feature `fake-claude`, 18.2)
  src/bin/scripted-responses.rs  step 11: `ScriptedResponses` as a program (feature `fake-claude`, 18.3)
  src/scripted_format.rs  step 11: script file types used by serve and the scripted program (18.3)
  src/scripted.rs       step 11: `ScriptedResponses`, the Responses server and its judge origin (feature `fake-claude`, 18.3)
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

Step 11 adds the feature `fake-claude` (18.1), on by default. Unlike
`fake-host`, it stays in the distribution build: the programs
`fake-claude` and `scripted-responses` ship in the release (18.1).
`[dev-dependencies]` also gain a TLS client (`reqwest` with rustls, and
`rustls-native-certs` for the system roots) for the tests of 15.5 and 18.3.

Distribution builds use `cargo build --release --no-default-features
--features fake-claude` to omit the fake host and keep the agent layer
fakes (18.1). Default builds include it so integration tests need no feature flag.

Version notes:
- S2 adds `toml` and `semver` to the S1 manifest. S4-2 adds direct `wasmtime`
  dependencies to run unit tests as Wasm.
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

```text
watane-dev [--json] [--dir <path>] <command>
  new <slug>                 --dir is the new folder; default ./<slug>
  check
  test [--home <path>]
  serve [--stop | --script <file>] [--home <path>] [--followed-keys-fixture <file>] [--followed-read-fixture <file>] [--env-fixture <file>] [--caller-scope-fixture <file>]
    [--profile-manager-answer allow|deny] [--profile-access-answer allow|deny]
    [--profile-change-answer allow|deny]
  doctor
  add <mod folder>                                          (step 2)
  install [--home <path>] [--wait <seconds>]                (step 2)
  publish [--no-source] [--home <path>] [--wait <seconds>]  (step 3)
  search [<text>...] [--publisher <key>] [--interface <name>] [--home <path>]   (step 4)
  new [<slug>] --from <link> [--home <path>]                (step 5)
  add --release <link or release> [--home <path>]           (step 5)
  deps sync [--offline]                                              (S425)
  deps init [--offline] [--provider <ReleaseRef> <channel-link>]...  (S425; not built yet)
  deps update <ReleaseRef> [--channel <link>] [--offline]            (S425; not built yet)
  deps update --watane <version> [--offline]                        (S425; S427-3)
  publish --push [--owner <account>] [--no-source] [--home <path>] [--wait <seconds>]  (step 6)
  release [--resume <request-id>]                                   (S425)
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
| `mod.invalid` | 1 | each `pkg` `Violation`, or a visible name that vanishes during dev's file scan (5.1) | `[<rule>] <message>`, with the violation's `file`; preserve wit-parser `--> <file>:<line>:<col>` locations when present, using the more specific WIT file relative to the mod | — |
| `mod.cargo_key` | 1 | a key of `logic/Cargo.toml` outside 5.2 | ``logic/Cargo.toml: `<key>` is not allowed`` | `Remove it. Allowed: <list>` |
| `mod.dependency` | 1 | a dependency outside the allowlist, or of a refused form | ``dependency `<name>` is not in the allowlist`` / `... must be a version requirement` / `... requires <req>, the allowlist has <version>` | `Use only: <direct crates with versions>` |
| `mod.logic_file` | 1 | a file of `logic/` outside 5.3 | `logic/build.rs is not allowed: the builder runs no build script` (one text for each kind) | `Remove <file>` |
| `mod.symlink` | 1 | a symbolic link in the mod folder | `<file> is a symbolic link` | `Replace it with a file` |
| `mod.no_contract_tests` | 1 | a logic part and no `tests/*.json` | `the mod has a logic part and no contract test` | `Add tests/<name>.json (see AGENTS.md)` |
| `mod.self_dependency` | 1 | `add` of the mod itself | `a mod cannot depend on itself` | `Pass the folder of another mod to add` (for `add --release`: `Pick the link or release of another mod, then run: watane-dev add --release <link> --dir <canonical mod folder>[ --home <resolved home>]`; `<link>` is literal, `--home` only when given) |
| `mod.dependency_cycle` | 1 | the local providers make a cycle | `<a> -> <b> -> <a> is a cycle` | From `add`: `Do not add <provider slug>: it already depends on this mod`. From traversal: `Remove mods:<slug> from deps.json and wit/deps/<slug>/ in <absolute folder>` (without ` and wit/deps/<slug>/` when that folder does not exist) for the edge that closes the cycle. |
| `mod.provider_missing` | 1 | a local provider has no folder in `.watane-dev.json`, or the folder is gone | `the local provider <slug> has no known folder` | `Run: watane-dev add <folder of <slug>> --dir <absolute folder of the mod whose deps.json names it>, then run: <rerun>` (`<rerun>` the command's own, 2.4; S402 user-sim) |
| `build.resolve` | 1 | cargo cannot resolve with the allowlist | cargo's text | `Use only the crates and features of the allowlist: <list>, then run: <rerun>` |
| `build.compile` | 1 | each rustc error | the rustc message, with its location | `Correct the Rust error at the reported location, then run: <rerun>` |
| `build.reads_outside` | 1 | the compiler read a file outside the folders of 6.4 step 6 | `the build read <path>, outside the mod`; for n > 1 outside `.wit` paths, one problem: `the build read <n> .wit files under <folder>, outside the mod` | `Remove the include_bytes!, include_str!, include! or #[path] that names it`; for a path ending in `.wit`: `Point wit_bindgen::generate! in logic/src at this mod's own wit/ folder (path: "../wit"), not at <path>` (`<folder>`, their deepest common ancestor, for n > 1); each ends `, then run: <rerun>` |
| `build.imports` | 1 | each `Violation` of `Mod::check_component` | `[component] <message>` | — |
| `test.unit` | 1 | each failed unit test | the panic message | — |
| `test.unit_limit` | 1 | a unit test binary passed the time or memory limit | `unit tests stopped at <test> after <n> s` / `... used more than 512 MiB` | — |
| `test.contract_file` | 1 | a test file does not parse or has a wrong field | serde's text, or the field | `See the contract test form in AGENTS.md` |
| `test.contract` | 1 | each failed contract step | `<file> step <n> (<call>): expected <x>, got <y>` | — |
| `publish.version_exists` | 1 | the app already published this slug and WIT package version, or POST races with another publish (409 `version_exists`) | `<slug> <version> is already published as <release>; its link is <link>`; if null: `...; it has no link yet: set your site's URL in the watane app`; for POST: the app's message unchanged | `This version is already published. To publish changes, raise the version in wit/world.wit, then run: <rerun>` (file `wit/world.wit`) |
| `publish.provider_version` | 1 | 9.7.1: a user of a local provider in the publish order names, in `wit/deps/<slug>/`, another version than the provider folder holds | `<user slug> depends on <slug> <deps version>, and the folder <absolute provider folder> holds <slug> <folder version>` | `Run: watane-dev add <provider folder> --dir <user folder>, then run: <rerun>` |
| `usage.no_source` | 2 | `new --from` of a release whose package holds no source (step 5) | `the release <ReleaseRef> holds no source (no logic/Cargo.toml, logic/src/ or tests/)` | `Build on a release that includes its source, or make a new mod that depends on this one: watane-dev new <slug, or my-<release slug> when none given or it equals the release slug> --dir <canonical destination folder, quoted> && watane-dev add --release <link or ReleaseRef as the maker passed it, quoted> --dir <same folder>[ --home <resolved home>]` |
| `mod.release_provider_missing` | 1 | a provider named with a publisher in legacy `deps.json` (10.1) has no cached package, or a locked provider package or its evidence is absent from the cache (10.3.1) | `the provider <ReleaseRef> is not in the cache of watane-dev` | With `watane.lock`: `Run: watane-dev deps sync --dir <canonical mod folder>`. For the legacy flow in 10.1: `Start the watane app, then run: watane-dev add --release <ReleaseRef>`, plus ` --dir <canonical mod folder>` when `serve` was given `--dir` and ` --home <resolved home>` when given `--home` |
| `deps.lock_invalid` | 1 | bad lock, a locked graph that disagrees with the verified packages or with the maker's world, or an unresolved WIT import (10.3.1) | `cannot use <path>: <cause>`; the cause names the field or the pin | `Correct the named pin in watane.lock (or restore it from version control), then run the command again` |
| `env.deps_platform` | 3 | the running dev version or actual host WIT does not match the applicable pin, or the helper `watane-fetch` is missing (3) | `watane-dev <actual-version> supplies host WIT sha256 <actual-digest>, expected watane-dev <required-version> with host WIT sha256 <required-digest>` (omit both digest clauses if no digest has been pinned yet) | give the runnable setup and retry command of 10.3.1 for the platform and required version |
| `env.deps_cache_locked` | 3 | helper returns `Locked` (dist 5.7.1) | `the release-input cache at <path> is locked` | retry after its owner exits, or use a separate cache root |
| `deps.unavailable` | 3 | a requested online channel or package cannot be read and no verified cache can satisfy it; not produced yet: the helper does not tell unreachable from invalid, so its exit 3 is `deps.verification_refused` (10.3.1) | `cannot read provider <ReleaseRef>: <cause>` | restore the site or populate the verified cache and retry |
| `deps.verification_refused` | 4 | helper exits 3: it rejects signature, identity, release, withdrawal, fork or package evidence, or cannot read the channel; or the package bytes it returns do not have the locked package id | `cannot verify provider <ReleaseRef>: <cause>` (the helper's stderr) | verify the source or explicitly select a usable published release |
| `release.target` | 1 | invalid or missing local controller or source selection | `cannot release <mod>: invalid <field>: <cause>` | select the configured controller or a valid source revision |
| `release.denied` | 4 | controller refused dispatch or release | `release request <request-id> was refused: <cause>` (use `release request was refused: <cause>` without an id) | correct the reported cause before retrying |
| `release.incomplete` | 4 | run or public read-back stopped with a resumable request | `release request <request-id> stopped at <stage>: <cause>` | `Run: watane-dev release --resume <request-id> --dir <canonical mod folder>` |
| `env.git_missing` | 3 | step 6: `publish --push` finds no `git` on `PATH` (10.4) | `the program git was not found on PATH` | `Install git, then run: <rerun>` |
| `env.gh_missing` | 3 | `publish --push` or `release` finds no `gh` on `PATH` | `the GitHub CLI gh was not found on PATH`, followed for `publish --push` by `; publish --push creates repositories with it` | `Install the GitHub CLI (gh), ask the person to run: gh auth login, then run: <rerun>` |
| `env.gh_auth` | 3 | `gh` authentication for `publish --push` or `release` is absent or expired | `gh is not logged in: <gh's last stderr line>` | `Ask the person to run: gh auth login (dev never logs in for them), then run: <rerun>` |
| `env.git_identity` | 3 | step 6: `git var GIT_COMMITTER_IDENT` fails in the mod folder | `git has no name and email for commits: <git's last stderr line, without its guess (got 'user@host...')>` (no colon when stderr is empty) | `Ask the person to run: git config --global user.name "<name>" and git config --global user.email "<email>", then run: <rerun>` |
| `publish.origin_differs` | 1 | step 6: the mod folder's git remote `origin` is not the `repository` of `mod.toml`, or there is no `repository` | `the mod folder's git remote origin is <url>, and mod.toml names <repository, or no repository>` (file `mod.toml`) | `Set repository in mod.toml to the https URL of the origin repository, or change the origin with: git -C '<dir>' remote set-url origin <repository>; then run: <rerun>` |
| `publish.repository_exists` | 1 | step 6: `<owner>/<slug>` exists on GitHub, is not empty, and `mod.toml` names no repository | `https://github.com/<owner>/<slug> exists and holds commits that watane-dev did not push for this mod` (file `mod.toml`) | `Set repository in mod.toml to the https URL of an empty or new repository for this mod, then run: <rerun>` |
| `publish.push_failed` | 4 | step 6: a git or gh command of 10.4.1 failed | `<command> failed in <folder>: <git's or gh's last 5 non-empty stderr lines, a repeated leading "remote: " collapsed to one, trailing whitespace trimmed>` | `<the failed command and the rest of its list>`, shown without dev's transfer guard flags (`-c http.lowSpeed*`), which dev still passes to git |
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

In step 6, `<rerun>` is the canonical publish rerun of 9.7 with `--push`.
A `mod.invalid` from a pkg `mod-toml` violation whose message starts with
`` `repository` `` (pkg 4.2) gets the fix `Set repository in mod.toml to the
https URL of the mod's git repository (for example
https://github.com/<owner>/<slug>), or remove the line`; when the mod's own slug is
readable from `wit/world.wit`, `<slug>` is that slug.
A `mod.invalid` from a pkg `mod-toml` violation whose message starts with
`` `judge` `` (pkg 4.2, S241) gets the fix `Set judge in mod.toml to true only
for the mod that keeps the judge key, with its host under [http] hosts; a mod
that uses a judge does not carry it: remove the line and import the judge
mod's interface (watane-dev add)` (D005 as narrowed, S247). A valid `judge = true` is accepted by
`check`, `test`, `serve`, `install` and `publish` with no problem, and dev
keeps the line wherever it rewrites `mod.toml` (`share`, `new --from`).

Warning codes (step 5 first; step 6 adds `new.fork_unavailable`,
`new.fork_differs` and `publish.fork_unavailable`, 10.4.2): `new.prebuilt_renamed` (a renamed derivative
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
fails, the error names the requested path and the cause. S2 `next`: `Edit wit/world.wit, logic/src/lib.rs and ui/, then run: watane-dev serve --json`. Without `--dir`, it ends ` --dir <the new folder, quoted>` so it runs from where `new` ran.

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
`judge` is `Mod::judge()` (pkg 4.2): the mod keeps a judge key (S247).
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
S4 runs unit tests and then contracts, retaining unit failures while running
contracts so both failures reach the agent.
When `.watane-dev.json` records local providers, `test` builds missing local
provider components and uses the public host plan to check the built
subscriber against those providers before answering ok. A changed subscriber
outlet or imported interface that cannot link returns `mod.invalid` (exit 1)
with a `watane-dev add <provider folder>` fix. A compatible new provider outlet
still links. Contract fakes without local providers do not enter this check.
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
A missing part is null and adds its error; a missing `fake_claude` is null and adds the warning `preview.fake_claude_missing`, never an error (step 11). A discovered toolchain without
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

**new --from** (step 5)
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

**add --release** (step 5)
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

**add** (step 2)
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

**install** (step 2)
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

**publish** (step 3)
```json
{"home": "/abs/.watane",
 "release": "<publisher key>/reading-list@0.1.0",
 "package": "<64 hex>", "source": true, "site": "/abs/site folder", "link": "watane:...#reading-list",
 "providers": [{"provider": "<key>/tags", "listed": true}]}
```
`providers` (step 5) is the app's answer as it is (app 8.1), `[]` when the
answer has none; each `listed: false` adds `publish.provider_unlisted`.
`home` is the resolved home; `package` is the posted package id and `source`
is `Package::has_source()` (false also when the mod has no source files).
`release`, `site` and `link` come from the app's answer; `link` is null
while no site URL is set. Step 6: with `--push`, the result adds `push`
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
  its fix, before any request (DEV-F-54; `publish.local_dependency` is retired, S402).
- `host.declined` and the other errors of one package in a publish order: 9.7.1.
- `env.host_not_running`: repeat publish with `--json`, canonical `--dir`,
  home and explicit wait, as in 9.7 step 2; other environment gaps use doctor.
- Pipeline failures retain their test `next`; other failures follow the rule of 2.1.

**search** (step 4)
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

`deps update --watane <version>` (S427-3) gives `changes` as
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
  packages/<id>          step 5: verified released packages; <id> = PackageId::of(bytes), computed by dev
  providers/<id>/        step 5: Package::unpack of packages/<id>, for previews
  release-inputs/        keyless helper store owned by dist 5.7.1 (S425)
  stages/<h16>/          the stage of a managed project: h16 is the first 16 hex characters of BLAKE3(canonical mod path); `stages/<h16>.lock` is held while a command uses it; `stages/<h16>.providers/<id>/` are its unpacked providers, rebuilt on every preparation (10.3.1)
  host-wit/<sha256>.wit  optional verified old host WIT for a declaration diff (S425)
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
folder, with `/`. `release_providers` (step 5, default `{}`) names the
released providers of this mod and of its providers, with the package id
of each in the cache (10.1), and the link that `add --release` was given
(null for a ReleaseRef or a provider of a provider); `add --release` and
`new --from` write it. An entry's optional `folder` is written only into a
managed stage (10.3.1): it must be `<cache>/stages/<name>.providers/<package>/`.
dev writes it with sorted keys, two-space indent and a final newline.

## 4. The template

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
| `tests/counter.json` (S4) | `template/tests/counter.json` |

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

**The 0.2.0 template** (A5). The files and the order of 4.1 stay. These
parts change; nothing else does.

`wit/world.wit` imports `watane:host/state@0.2.0` and exports `api` with two
async functions. The package line, `get` and the unit tests stay. The old
`changes` remains omitted from the template. An async maker may add an own
outlet using the S452 error-bearing form (pkg 4.7), and contract fakes for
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
   that re-reads on `changed`. The JSON form of WIT values (the table of host
   `TECHNICAL.md` 6.9: records as objects, `option` as null or the value,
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
   reports. S4 runs contracts; fake linking and `deliver` examples arrive
   with links between mods (step 2). Step 10: a mod that imports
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
6. **Contract tests** (S4-2): when the mod has a logic part, at least one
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
(`spec/design/S434.md` 6, A5; `spec/design/A1.md`: with Rust 1.100,
`rustup target add wasm32-wasip3` succeeded, and the offline build of an
async guest succeeded for it). It is the direct target of `wasi:http@0.3`,
which the 0.2.0 host links through wasmtime-wasi's `p3` (`spec/TECHNICAL.md`
2). For such a mod, step 4 also checks `<sysroot>/lib/rustlib/wasm32-wasip3/lib`,
and `env.no_wasm_target` names `wasm32-wasip3` and the fix `rustup target add
wasm32-wasip3`; the release build (6.4 step 5) uses `--target wasm32-wasip3`,
with the rustflags of 6.4 under `target.wasm32-wasip3` too.

What stays on `wasm32-wasip2`: the build of a mod whose world imports
`watane:host@0.1.0`, until R; and the unit tests of every mod (7.1, a
`wasi:cli/command` run with `wasmtime_wasi::p2`; they call pure functions
and no host import, and A1 built and ran an async guest on `wasm32-wasip2`).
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
    `inter-task-wakeup`, plus the default `async` (A5, A6). `async-spawn` gives `spawn_local`, which an async export
    needs to return early and keep working, as `timer-sink.fired` and a
    durable run do (`spec/design/S434.md` 1.3, 4.2; `spec/design/A1.md`,
    row "Async export and async `timer-sink.fired` return early").
    `inter-task-wakeup` lets a timer runner wake a returned future's
    background writer through the durable crate's Rust oneshot channel.
  - `futures` (A5), the dependency of `wit-bindgen`'s `async-spawn`. Without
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
  host-supplied immediate caller `page` (S434 4.2). It records the executing
  mod's identity as the origin. Every other immediate owner, including a mod,
  `host` or `agent:*`, still gets `failed("origin ambiguous")` before a step;
  the terminal failure spends that run id. The same input replays the failure;
  changed input gets `IdReused` until `forget_after` removes the journal.
  later firing, rejoin and cancel compare the resolved origin with the journaled
  one. A maker calling the public `Durable::start` method passes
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
| `fakes` | Optional. Key: an interface of another package without version (`mods:<slug>/<iface>`); a key with `@` is `test.contract_file`. Value: function name → the JSON value that the fake returns, always. This is `watane_host::Fakes` as it is. Step 9: the key may also be an outlet of the mod's own package, for its collects; the value is the whole joined list, as the host would return it. In an async-model world that fake is still a bare list: the guest gets `ok(list)` or `ok([])` with no fake. A refusal cannot be faked; `{"ok":[...]}` or `{"err":...}` fails as `$.ok: expected list`. Step 10: the key may also be `watane:host/manage`, the management interface of the host (host 6.10); with no fake its reads return `[]` and `pending`, and its reductions, `open-page` (S82) and requests succeed (a request with the ids `r1`, `r2`, ... in call order). The key may also be `watane:host/followed-keys`: fake `list` as `{"ok":[{key,location,compromised},...]}` or `{"err":"no-app"}` / `{"err":"unavailable"}`, with `{"ok":[]}` when absent (host Harness 2.6). The key may also be `watane:host/picked-folder`: fake `list`, `read`, `write`, `remove` or `rename`; without a fake the preview uses a disposable root. The key may also be `watane:host/followed-read`: fake `get` as `{"ok":{"status":200,"body":[...]}}` or a 6.14 error, with `not-eligible` when absent. The key may also be `watane:host/env`: fake `get` and `names` as fixed JSON answers; `get` returns the same fake value for every requested name, while absent fakes see an empty environment. The key may also be `watane:host/timers`; without a fake, `firing-origin` returns `none` (host 19.6). The key may also be `watane:host/agent-access`; fake `ask` to answer a profile question in a contract test (host 19.7), while an unfaked `ask` fails with `no fake` (the trap of host 19.1). The `wasi:http/client` fake waits for the A4 host import. The values of any other fake may hold `{"future": ...}` and `{"stream": [...]}` (below). A fake of a function that an imported interface does not have is `test.contract_file`, naming the function, the interface and its functions (read from the built component's imports). |
| `steps` | Required, at least one. Run in order, on one host, so state carries from step to step. |
| `call` | An export function as `watane.js` names it (`<iface>.<fn>`). Runs as the page. |
| `caller`, `scope` | Optional on a `call` step. `caller` is a mod slug. With it, Harness invokes the export as that named caller for this test call. Optional `scope` is the approved request scope; omitted means no scope. A `scope` without `caller` is invalid. |
| `deliver` | Instead of `call`: a subscription export (`<iface>.<fn>`, the short name of the provider's interface), called as the host calls it for an event. Use the function names in the provider's WIT. In 0.2.0 the subscription may be async and await a fake nested provider call. A missing function reports `no_function` and lists the subscription functions exported by `logic.wasm`. Step 9: for a collect, its `returns` checks the mod's own answer. |
| `args` | Optional, default `{}`: an object by parameter name or an array in order. |
| `returns` | The call must succeed with this value. |
| `fails` | `true`: the call must fail. A string: the call must fail, and `"<code>: <message>"` of the error must contain it (`"not_granted"`, `"trap"`, a word of a panic). |
| neither | The call must succeed; any value. |
| `emits` | Optional. The call must send exactly these events, in this order. `event` is `<iface>.<fn>` for an interface of the own package, or `mods:<slug>/<iface>.<fn>`. `args` is an object by parameter name. A failed call sends none. |
| `manages` | Optional (step 10). The call must make exactly these reductions, `open-page` calls and requests of `watane:host/manage`, in this order: `[{"fn": "disable", "args": {"local": "weather"}}]`, with `fn` the WIT function name and `args` by parameter name; reads are not listed. A failed call makes none. It is `watane_host::Outcome.manages` (host 2.6), each `ManageRecord { function, args }` written `{"fn": function, "args": args}`, compared with `json_eq`. |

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

For `watane:host/reader-stream` (S460), `fakes` may give `write` a WIT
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
Values use the JSON encoding of host `TECHNICAL.md` 6.9.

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
  `<value>`. On A3, cross-boundary future payloads are `list<u8>`.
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
contract-test file's own, not the page wire (host `TECHNICAL.md` 6.9, which
writes `{"future": <id>}`). These forms are what dev needs from the Harness
(14); host `TECHNICAL.md` 2.6 owns the Harness and its fakes, 6.9 the JSON
encoding, and their text wins.
For `future<list<u8>>`, `v` is an array of byte numbers; stream chunks accept text or `{"hex":"..."}`.

> 0.2.0: A5 runs async exports and finite future and stream fakes through the
> host Harness (host `TECHNICAL.md` 2.6). The `wasi:http/client` fake uses the
> response form above.

Known limits: Harness reads a mod's own future or stream without a bound if
the mod never resolves or closes it; dev's runner deadline covers a test run.
S449 covers the `wasi:http/client` fake's body parts and failed subsequent
read. The Harness time limit keeps #587 open.

Two values are equal when `json_eq` holds: the same type and members, object members in
any order, numbers by value (`1` equals `1.0`).

### 8.2 The run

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

## 9. Preview and the home host

Once A3 and A4 land, `serve` starts a preview of the 0.2.0 host, and a mod
built for `watane:host@0.2.0` runs in it, async exports and all
(`spec/design/S434.md` 5.1: mods move against preview builds). Until R a
preview also serves 0.1.0 mods, and dev builds them as before (6.1).

> 0.2.0: the preview host is built in A3 and A4; dev's part (the target, the
> template, the fakes) in A5.

The fixture and `--stop` are mutually exclusive. In home mode `--followed-keys` is `bad_request`; a missing, invalid or duplicate-key file makes `Host::set_followed_keys_fixture` return `HostError::BadRequest`. A contract fake for `list` is `{"ok":[...]}` or `{"err":"no-app"}` / `{"err":"unavailable"}`. The serve fixture itself remains a bare array. Preview reuse compares the fixture's absolute path and content hash, or the absence of one. A content change restarts the preview.

P21: `serve --followed-read-fixture <file>` takes a JSON array of `{key,base,explicit_followed,compromised,files:{path:base64}}` rows for preview only; omitted means none. Non-explicit and compromised rows exist only to test refusal; they never serve files. Invalid or duplicate keys fail before serving. It passes `--followed-read <file>` to preview; the host answers from decoded bytes without opening a socket; a missing path is 404 with an empty body. There are no preview trust roots or loopback exemptions in a normal build. Home never uses this fixture. Contract fake `watane:host/followed-read.get` supplies `{"ok":{"status":200,"body":[...]}}` or a 6.14 error; absent fake gives `not-eligible`. `tests/it/scripted_preview.rs::followed_read_fixture` proves no home graph or real member host is used.
P16: `serve --followed-keys-fixture <file>` takes a local UTF-8 JSON file, passes its absolute path as `--followed-keys <file>` to `watane --preview`, and starts a fixture-only `FollowedKeySource` through `Host::set_followed_keys_fixture`. The array contains `{key, location?, compromised}`; absent fixture means `[]`, not `no-app`. Bad JSON, duplicate keys or a missing file is `preview.followed_keys_fixture` before serving. The fixture file is read again on a preview restart; it is not copied into the preview home. Network grants still make real requests to declared hosts.

P22: `serve --env-fixture <file>` takes a local UTF-8 JSON object mapping valid environment names to string values. It rejects duplicate or invalid names before starting a preview (`preview.env_fixture`), then passes a mode-0600 snapshot of the exact validated bytes to `watane --preview --env-fixture`; the source path stays in the result and reuse record. With no file, the preview has an empty environment fixture; it never reads the `watane-dev` process environment for mod variables. Reuse compares the file's absolute path and content hash; changing either restarts the preview. The `serve --json` result names the absolute path or `null` as `env_fixture`. The `watane:host/env` fake returns one value for every `get` name, so present and absent keys need `serve --env-fixture`. Without that fake the Harness environment is empty.

P24a: A contract call step may carry `caller` and optional `scope`; dev passes them to `Harness::call_as`, which supplies caller identity and approved scope for that call only. `serve --caller-scope-fixture <file>` takes a local JSON object mapping provider local names to `{"caller":"<mod slug>","scope":"<text>"}`; `scope` may be absent. Dev validates it with the host's fixture validator before starting, keeps a private mode-0600 snapshot, and passes `--caller-scope-fixture` only to `watane --preview`. The source path and content hash control reuse; the result names the source path or null. A real home refuses the option and does not read the file. With no fixture, preview page calls keep their page caller and no scope. Ordinary local consumer-to-provider calls continue to use their installed Call grant and approved scope.

P17: a mod that imports `watane:host/identity-sign` reaches no real identity in a preview, in `test` or in `serve`: with no fake both functions give `no-identity`, even when `WATANE_HOME` holds one, and only a fake of the contract file (`own-public-key`, `sign`; host 2.6) gives a signature. The fixture `tests/fixtures/signer-holder` is a copy of the host fixture of that name; `tests/it/p17.rs` pins both cases.

### 9.1 Finding programs and hosts

- **The program `watane`**: `WATANE_BIN` (if set and missing:
  `env.watane_missing`); else `watane` beside the running executable; else
  `watane` on `PATH`; else `env.watane_missing`.
- **A running host**: `watane_host::RunInfo::read(home)` gives the port;
  the API base is `http://localhost:<port>/api/`. The host runs when
  `GET <base>status` answers 200 within 2 s, with `home` equal to the
  canonical home. dev never connects to a host other than `localhost`.
- **The HTTP client**: one `ureq::Agent` with `proxy(None)` and a global
  timeout (2 s for `status` and `releases`, `--wait` for install and publish, 60 s in a
  preview). dev sends no `Origin` header. An error answer is
  `{"error": {"code": "...", "message": "..."}}`: code `refused` is
  `host.declined`; any other code is `host.refused`; a timeout is
  `host.no_answer`. Release-list errors are always `host.refused`; a publish
  409 `version_exists` uses 9.7.

- **The program `fake-claude`** (step 11): `WATANE_FAKE_CLAUDE` (if set and
  missing: the warning `preview.fake_claude_missing`); else `fake-claude`
  beside the running executable; else on `PATH`; else the same warning. A
  missing fake is never an error: only a mod that starts Claude Code needs it.

### 9.2 Local providers and order

`deps::local_order(dir)` reads `watane_pkg::Deps::read(dir)` and follows each provider with no
publisher, through the folder that `.watane-dev.json` names for its slug
(`mod.provider_missing` when there is none or it has no `mod.toml`), depth
first, and returns the folders with providers before their users and `dir`
last. A folder seen twice on one path is `mod.dependency_cycle`. Step 5:
a provider with a publisher is the folder `<cache>/providers/<id>/` of its
`release_providers` entry, or its `folder` when that is exactly
`<cache>/stages/<name>.providers/<id>/` (any other `folder` is refused), whose ReleaseRef must equal
`<publisher>/<slug>@<version in wit/deps/<slug>/>`; else
`mod.release_provider_missing`. Its own providers follow the same rule,
and it runs no test pipeline (it is a built package). Each
folder runs the `test` pipeline (sections 5 to 8). Traversal reads dependency
metadata without validating the world, so a pending edit after `add` does
not hide a cycle or a provider's test failure. The first folder that
fails stops the command. Each Problem of a provider gets the prefix
`<provider slug>: ` in its message, its `file` is absolute, and its `fix`
and the command's `next` are
`watane-dev test --json --dir <absolute provider folder>`.

### 9.3 `serve`

1. Read and validate any scripted Responses file (18.4). Resolve
   `deps::local_order(dir)` (9.2), then run the whole `test` pipeline
   (check, build, unit, contract) for each folder, providers first.
   On any error return the test errors without starting or updating a
   preview. Look for an answering preview using the canonical-path hash
   (as in 9.4), its cached ready line and `Client::for_home`. If one answers,
   add `preview.previous` with the served mod's page URL, or the API URL
   when it has no page. Construct URLs from the validated ready port and
   cached installed local name as in step 5; do not follow cached URLs.
   After installation, refresh the cached Ready mods in install order,
   retaining page presence so later source edits cannot hide the old page.
   Failure to find or verify a preview
   adds no warning and leaves the test errors unchanged. This applies only
   to `serve`, never `serve --stop`.
2. Preview folder `P = <cache>/previews/<slug>-<h8>/`, home `P/home`.
   If the host of `P/home` runs (9.1) and `P/ready.json` exists: reuse it
   (`reused` true) when the scripted Responses selection and the three
   profile answers, including absent answers, and the followed-keys, followed-read and env fixtures'
   absolute paths and content hashes (or their absence) still match (18.4, P16).
   If the ready line is missing, the selection changed, a profile answer
   changed, or any fixture's path or hash changed, stop the
   running host (9.4 steps 1 to 3), then start it. Before the restart,
   remove `P/profile-answers.json`, `P/followed-keys-fixture.json`, `P/followed-read-fixture.json`, `P/env-fixture.json`, and `P/caller-scope-fixture.json`.
   `P/profile-answers.json` records the answers;
   `P/followed-keys-fixture.json`, `P/followed-read-fixture.json`, `P/env-fixture.json`, and `P/caller-scope-fixture.json` record each fixture path and hash.
   Step 11: find `fake-claude` (9.1). If found, link it as
   `<P>/claude/fake-claude` (a symbolic link, replaced at each `serve`) and, if
   `<P>/claude/fake-claude.json` does not exist, write the default script of
   18.4; the maker's own script is never overwritten. If not found, add the
   warning `preview.fake_claude_missing` and go on.
3. Start: spawn `<watane> --preview <P/home>` (step 11, with `--fake-claude
   <P>/claude/fake-claude` when step 2 linked it; host 12.2, 19.9) with stdin null, stdout
   piped, stderr appended to `P/watane.log`, and on Unix
   `process_group(0)`, so the preview outlives dev and the agent's shell.
   For an environment fixture, pass `--env-fixture <absolute file>`; when omitted, the host preview starts with an empty fixture. For a caller-and-scope fixture, pass `--caller-scope-fixture <absolute snapshot>`; when omitted, page calls have no mod caller scope.
   For scripted Responses, pass `--scripted-openai <program>` and, when a
   script was supplied, `--openai-script <snapshot>` (18.4). A
   thread reads one line of stdout and ends. dev waits up to 30 s:
   - a line that parses as `watane_host::Ready`: write it to
     `P/ready.json` with mode 0600;
   - a line `{"watane":1,"error":...}`, an exit of the child, or 30 s:
     `env.preview_start` with the host error or the last 20 log lines.
   The host writes nothing more to stdout after the ready line, so closing
   the pipe is safe.
4. `POST <api>install` with `{"folders": [<absolute folders of 9.2>]}`.
   The preview grants what each mod declares and asks nothing (W5). A
   released provider installs from its cache folder as a local mod; the
   preview links it by slug (W27). A
   folder with the slug of an installed local mod updates it; its state
   stays, because the host keys state by identity (`local/<slug>`).
   In a preview, a successful install enables every mod of `folders` (new,
   updated or unchanged) with its state kept (host 4.3, D002); mods outside the
   set keep their state. Accepted cost: a re-serve ends a disable of a supplied
   mod, providers included.
5. Report `pages` from the `installed` answer (`slug`, `local`, `page`),
   build `api` and `mcp.url` from the port in `P/ready.json`, using
   `http://localhost:<port>/api/` and `http://localhost:<port>/mcp/preview`.
   Set `mcp.toolset` to `preview` and take `mcp.token` from the cached ready
   token; without a token, report `mcp: null`. Never follow ready-line URLs.

### 9.4 `serve --stop`

On Windows, `serve` and `serve --stop` return `env.preview_start` before
opening the cache, building the mod or starting and stopping any process.
The preview lifecycle requires Unix process groups.


Stopping never runs `check` or reads the mod's manifest or world. Canonicalize
its folder, compute h8 as in section 3, and find `<cache>/previews/*-<h8>`.
Apply the steps below to every matching preview folder `P`, so stopping also
works after broken edits or a slug change. Report `stopped` true if any host
was stopped; `home` is the first matching home in sorted path order, or null
when no preview folder matches.

1. `RunInfo::read(P/home)`; if none, or the host does not answer with
   `home` = `P/home` in `/api/status`, go to step 4 with `stopped` false.
2. Run `kill -TERM <pid>`.
3. Poll every 100 ms until the host no longer answers `/api/status` for `P/home` (an exited host may stay a zombie until reaped), `kill -0 <pid>` fails, or `run.json` is gone.
   Then wait for the host to release the home lock before deleting the
   folder or restarting the preview. Host TECHNICAL §3 guarantees that the
   lock outlives the state database. The two waits share a 10 s limit.
4. Delete `P`.

### 9.5 `add <mod folder>` (step 2)

Resolve a relative provider folder against the current working folder, independently of `--dir`.
From a provider folder, `add . --dir <consumer>` works with a relative or
absolute consumer folder and records the same relative provider path as
`add <absolute provider> --dir <consumer>`. The command regression
`add::ac4_add_dot_from_provider_with_relative_and_absolute_consumer` proves both forms.
Run elsewhere (the consumer's parent, a subfolder of the provider), `.` is
`usage.provider` naming the canonical folder and the current-folder rule (2.2);
`add::regress_s12b_add_dot_outside_provider_names_folder_and_cwd_rule` proves it.

1. Canonicalize the folders; a missing provider or one without `mod.toml`
   is `usage.provider`. The same canonical folder as this mod is
   `mod.self_dependency`. Traverse the proposed provider edge before
   `Mod::read(provider)`: a path back to this folder is
   `mod.dependency_cycle`, even if the provider has not yet pasted its
   import lines after `add`. Otherwise a failed provider read is
   `check::mod_problems` of its `ModError` (class 1), as in step 2.
2. `watane_pkg::add_provider(dir, &provider, None)`: it copies the WIT into
   `wit/deps/<slug>/` and sets `"mods:<slug>": null` in `deps.json`. Its
   errors are `mod.invalid`.
3. Set `local_providers.<slug>` in `.watane-dev.json` to the path of the
   provider relative to this folder.
4. Report an `import <iface>;` line for each interface of
   `provider.world().exports` and an `export <iface>;` line for each of
   `provider.world().events` (full names with version).

### 9.6 `install` (step 2)

Before any mod traversal or test pipeline, resolve home: `--home`, else
`watane_host::default_home()`; use the canonical existing ancestor plus any
missing suffix (section 3). Read its `RunInfo`. Missing-app retry paths
in `next` use the canonical mod folder, and this resolved home only when the command was given `--home`.
`GET /api/status` must match the home, port and protocol version and
say `mode: "home"` and `app: true`; else `env.host_not_running` with the
cause ("the host of <home> is a preview" / "the host of <home> runs
without the app"). Run 9.2, then one `POST /api/install` with
`{"folders": [...]}`. The host packs the folders, plans, and waits for the
participant in the app. `--wait <seconds>` (default 600) bounds this request.
No answer is `host.no_answer`: `no answer from the home host in <n> s`,
fix `Run again with a longer --wait: <rerun with --wait doubled>` (2.2). A `refused` answer is
`host.declined`: say the person declined installing the requested consumer
slug (or its mod folder) in their watane app. The fix is 2.2's `The person declined in
the app. Ask them, then run: <rerun>`. `api::tests::regress_s12b_declined_fix_does_not_ask_to_correct_and_retry`
proves the message and fix; the fix must not say "correct". App 5xx errors
follow 2.2: 503 `unavailable` is `env.host_not_running`, message
`the watane app of <home> runs but could not open its data: <app message>`,
fix `Ask the person to restart the watane app, then run: <rerun>`.
Other 5xx answers from install, publish, search and releases are `host.failed`
with `[<code>] <message>` and the app-log fix of 2.2. 4xx keeps
`host.refused` and its current fixes (or `host.declined` for consent).
Step 5: a `missing_providers` answer that names
a provider with a publisher gets the fix `Install <ReleaseRef> in the
watane app (from its link), then run: <rerun>`. When
`.watane-dev.json` `release_providers.<slug>.link` is present, use
`Install <ReleaseRef> in the watane app from its link <link>, then run: <rerun>`.
A home installs a release only through the app. dev reports the `installed` answer.
Pipeline failures send no install request and retain the provider-specific
next command and fixes of `serve`.
A project with `watane.lock` runs all of this on its stage (10.3.1).

### 9.7 `publish` (step 3)

A project with `watane.lock` runs steps 1 to 4 on its stage and packs the stage (10.3.1).

1. Before validating the mod or contacting a host, read `Deps::read(dir)`. If a
   provider has no publisher, walk the local providers as 9.2 does (folders from
   `.watane-dev.json`, depth first) without running a pipeline yet: a provider with no
   known folder or no `mod.toml` is `mod.provider_missing`, a cycle
   `mod.dependency_cycle`, and the command stops before any request (DEV-F-54). The
   publish order of 9.7.1 starts from this walk.
2. Resolve the home and check app status through the same path as `install`
   (9.6), before the pipeline. Missing-app `next` repeats `publish` with
   the canonical mod folder, home and any explicit `--wait` (shell quoted).
2b. `Client::releases()` sends `GET /api/releases` with the status timeout
   (2 s). Match the mod's slug and version from `wit/world.wit`, using pkg's
   `Mod` identity. Invalid mods retain the test pipeline's diagnostics. On a
   match, return one `publish.version_exists` (2.2), with the existing release
   and its current link (or the missing-site-URL message), file `wit/world.wit`,
   `result` containing `home`, `release` and `link`, and `next` handing over
   the link when present (with `--push`, `Give the person this link to share: <link>`) or asking for the site URL and the complete canonical
   rerun below when absent. The error fix offers a version change for new code. Run no
   test pipeline, pack or POST. Another slug or version does not block publishing. Error answers are `host.refused`.
3. Test the mod (sections 5 to 8). Failures send no publish request and
   retain the test pipeline's errors and `next`, as `install` does.
4. `watane_pkg::pack(dir, !no_source)`: include source unless `--no-source`.
5. `Client::publish_with_links(&package, wait, &links)` posts to `/api/publish` with
   `Content-Type: application/octet-stream` and `Package::as_bytes()` as
   the body, using the proxy-free localhost transport of `install`.
   `--wait` defaults to 600 seconds and counts only this request: the test
   pipeline of step 4 runs before it (measured in S93 against `fake-watane`, warm
   cache: about 1.1 s to the request and in all; a cold cache about 31 s, all of
   it before the request). The app asks the participant, who sees
   whether source is included; consent is the agreement to include it
   (F-PUB-4). Step 5: the header `Watane-Provider-Links` carries the
   non-null `link` of each `release_providers` entry whose slug is a
   provider in `deps.json` (app 8.1), and the request timeout is `--wait`
   times (1 + the number of providers with another publisher's key), since
   the app asks for the release and then for each listing. The own key is
   inferred from `/api/releases` when it has a release; before the first
   publication, count every published provider as potentially foreign, giving
   enough time for every listing. `dist` signs and writes the site folder. dev reports only
   `home`, the answer's `release`, `site`, `link`, `package` (`Package::id()`)
   and `source` (`Package::has_source()`), as in 2.4, and step 5's `providers`.

A `refused` answer is `host.declined`: `The person declined publishing
<slug> from their watane app`, with 2.2's fix `The person declined in the
app. Ask them, then run: <rerun>`.
The CLI supplies the slug; the fixed `Client::publish` interface carries
only a package and duration. A timeout uses the message and fix of 9.6;
a 409 `version_exists` answer (a race after step 2b) is
`publish.version_exists`, with the app's message unchanged and the same
version-bump fix and file as the preflight refusal. The 409 race path uses
`Raise the version in wit/world.wit, then run: <rerun>` for `next`;
`host.no_answer` uses `Run again with a longer --wait: <rerun with --wait doubled>`.
The rerun is `watane-dev publish --json --dir <canonical mod> [--home <canonical home>]`
(`--home` only when the command was given `--home`),
with `--no-source`, `--push` and an explicit `--owner <account>` (step 6), and explicit `--wait <n>` retained, paths shell quoted.
This includes default homes and timeouts while listing releases, and does
not change error fix texts.
Other errors are `host.refused` with `[<code>] <message>` and `next` equal
to the fix. Success chooses the link-dependent instruction of 2.4.

### 9.7.1 Publishing local providers first (DEV-F-54, F-PUB-9; S402)

When `deps.json` of the mod names a local provider (step 1), publish sends one
publish order instead of the single package of step 5.

1. The own key: `GET /api/releases` (step 2b) also answers `key`, the own publisher
   key (app 8.1.1). A keyless home answers 409 `no_identity` there, which step 2b
   makes `host.refused` with `[no_identity] <message>`, fix `Ask the person to create
   or restore their identity in the watane app, then run: <rerun>`; nothing is sent.
2. The order is `deps::local_order(dir)` (9.2) restricted to the mod folder and the
   folders reached through providers with no publisher, providers before their
   users, `dir` last. Each folder runs the test pipeline as 9.2 says, before anything
   is sent. A provider folder whose slug and version (from its `wit/world.wit`) the
   own channel already lists in `/api/releases` is **reused**: it is not sent, and
   its release is `<own key>/<slug>@<version>`. Every other folder is **sent**. Step 2b
   still applies to `dir` alone: a released `dir` is `publish.version_exists` and
   nothing is sent.
   Before anything is sent, for each user of a local provider in the order, the
   version of `wit/deps/<slug>/` (its parsed `package` declaration,
   `watane_pkg::provider_copy_version`, pkg 4.8; never a text line) must equal the version in the provider folder's
   `wit/world.wit`; else `publish.provider_version`, exit 1, message `<user slug>
   depends on <slug> <deps version>, and the folder <absolute provider folder> holds
   <slug> <folder version>`, fix `Run: watane-dev add <provider folder> --dir <user
   folder>, then run: <rerun>` (S402 adversary). Reuse compares slug and version only:
   a provider changed since its release at the same version, or a withdrawn release,
   is reused as it is (a limit; `/api/releases` carries no package id or withdrawal).
3. Each sent folder is packed (`--no-source` applies to every one) from a staging
   copy in a uniquely named folder created under `<cache>/publish/` for this run
   alone (a temporary folder, removed after packing, so two publishes of one folder
   never share it; S402 adversary): the files
   that `pack` reads from that folder, with `deps.json` rewritten by `Deps::write`
   so that each provider with no publisher names the own key. The maker's folders
   are never changed. The package's provider identity is then
   `<own key>/<slug>@<version in wit/deps/<slug>/>`, which the earlier part of the
   order (or a reused release) provides.
4. `Client::publish_order(&packages, wait, &links)` posts the packages, in order, to
   `POST /api/publish-all` (app 8.1.2) with the framing of app 8.1.2 and one
   `Watane-Provider-Links` header holding the distinct non-null links of the
   `release_providers` of every sent folder (at most 32; more is `host.refused`
   before sending, message `more than 32 provider links`). The request timeout is
   `--wait` times (the number of sent packages + the providers with another
   publisher's key across them).
5. The app answers `published`, one 8.1 answer per release in order, and `stopped`.
   With `stopped` null, the result is that of step 5 for the last answer (the
   mod's own), its `providers` the concatenation of every answer's `providers`,
   plus `published_first`: `[{"release", "package", "site", "link"}]` for each
   sent provider in order, and `reused`: `[<ReleaseRef>]` for each reused one. With
   `stopped` set, the command fails with the error of the stopped package mapped
   as for a single publish (403 `refused` is `host.declined` naming that package's
   slug, 409 `version_exists` is `publish.version_exists`, other codes
   `host.refused` with `[<code>] <message>`), and `result` is `{"home",
   "published": [<ReleaseRef>], "not_published": ["<slug>@<version>"]}`: the
   releases signed before the stop, and the stopped package with every one after
   it (F-PUB-9). A rerun reuses the published ones.
6. `--push` (step 6) pushes the mod's own repository and the site, as today; the
   providers published first get no repository push. That is a limit: their
   releases carry no repository tag until each provider is published with `--push`
   on its own, which reuses nothing and reports `publish.version_exists`.

## 10. Step 4: `search`; step 5: `new --from`, `add --release`; step 6: GitHub

`search` needs no mod folder (`dir` is null). It resolves the home and
checks the app status as `install` does (9.6, step 1: `env.host_not_running`
with the same causes). On a missing app, `next` repeats
`watane-dev search --json <same words> [--publisher <key>] [--interface <name>] [--home <absolute home>]` (`--home` only when given; a filter value that starts with `-` is written `--publisher=<value>`);
quote each word and option value for the shell as in 2.4 (including empty words).
No mod folder is read, even with `--dir`. Then send one `POST /api/search` with
`{"text": <the words joined with one space, or "">, "publisher", "interface"}`
over the proxy-free localhost transport, with a 30 s timeout (a search
makes no network request in the app). dev checks nothing of the query
itself: a `400` answer is `host.refused` with `[bad_request] <message>`,
whose fix is `Check --publisher (a 52-character key) and --interface (for
example mods:reading-list/books or mods:reading-list/books@0.1.0)`. A
search gives no authority and asks the participant nothing. Other error
answers are `host.refused` with `[<code>] <message>`, including `refused`.
For every search request error, `next` is the error's fix. dev never
installs a result: the person does that in the app (F-AGENT-4).

### 10.1 Released packages (step 5)

`Client::fetch(target)` sends `POST /api/fetch` with `{"link": <text>}` or
`{"release": <ReleaseRef text>}` (app 8.3) over the proxy-free localhost
transport, with a 330 s timeout (dist's package timeout plus 30 s). It
reads at most `MAX_PACKAGE_BYTES` + 1 bytes (more is `host.refused`
`[too_large]`). `Package::from_bytes` must accept the body and
`PackageId::of(body)` must equal the `Watane-Package` header; else
`host.refused` `[bad_answer] <detail>`. The package's WIT slug and version
must also match `Watane-Release`.
The `Watane-Release` header parses as a `ReleaseRef` and must
match the request: equal to the asked ReleaseRef, or with the key and
slug of the asked link. Missing or unparseable `Watane-Release` or
`Watane-Package`, a non-package body, a mismatched package id, or a WIT
slug/version mismatch are all `host.refused` `[bad_answer] <detail>`;
nothing is stored. Each uses the fix `The watane app answered with a package
that does not match the request; ask the person to update the watane app,
then run: <rerun>`. `Link` belongs to dist, which dev does
not depend on: dev reads only the key between `watane:` and the first `@`,
and the slug after the last `#`, to match `Watane-Release`; the app validates
the link and answers 400 when it is invalid. dev trusts
the app of its own home for the signature check (dist 5.7); it checks the
bytes again because they cross a socket. Error answers are `host.refused`
`[<code>] <message>`; a 400 gets the fix `Pass a mod link
watane:<key>@<url>#<slug> or a release <key>/<slug>@<version>`.
409 `fetch_refused` keeps `host.refused` `[fetch_refused] <message>`,
fix `Check the link or release with the person who shared it: the watane
app found no release to fetch for it`. 502 `fetch_failed` also stays
`host.refused`, fix `Check the link and that its publisher's site is
reachable, then run: <rerun>`. Other 5xx follow 9.6
(503 `unavailable` → `env.host_not_running`; others → `host.failed`).
No fetch refusal fix asks the agent to check the app.

`store(package)`: first remove any other process's
`<cache>/providers/<id>.<pid>.tmp` (any `<id>` that parses as a `PackageId`, a decimal `<pid>`) whose modification time is over
one hour old, a killed run's leftover (dev has no cross-platform liveness
check; a live unpack takes seconds); a younger one is kept, and a failed
removal never fails the store. Then remove any `<cache>/providers/<id>.<pid>.tmp`
left by this process id. When `<cache>/providers/<id>` is absent, unpack into
that temporary folder and rename it to `<cache>/providers/<id>`.
When the destination already exists, keep it and remove the temporary folder;
a concurrent store winning the rename is handled the same way. Last, write
`<cache>/packages/<id>` (temp file, rename).
No `<id>.<other>.tmp` is ever read or blocks a store.
The paths come only from the id dev computed.

`fetch_providers(dir)`: for each provider of `Deps::read(dir)` with a
publisher, the ReleaseRef `<publisher>/<slug>@<version of
wit/deps/<slug>/>`. If `release_providers.<slug>` names it and its cache
folder `<cache>/providers/<id>` exists, use it (never a `.tmp` folder);
else `Client::fetch({"release"})` and `store`. Then
the same for the providers of that cached folder. At most 32 packages per
command; more is `host.refused` with `too many released providers`.
Record each one in `release_providers` (sorted keys). Return the list.

### 10.2 `new [<slug>] --from <link>` (step 5)

1. `<slug>`, when given, must parse (`usage.slug`). With `--dir` that path
   is the folder, else `./<slug>`; it must not exist (`usage.exists`).
2. Resolve the home and check the app status as `install` (9.6 step 1).
3. `Client::fetch({"link"})`. `!package.has_source()`: `usage.no_source`,
   and nothing is written. The fix's new mod is the given slug, or
   `my-<release slug>` (cut to 40 bytes, no trailing `-`; when that still
   equals the release's slug, its last character becomes `a`, or `b` if it
   is already `a`) when none was given or it equals the release's: it cannot share the release's slug
   (`mod.self_dependency`); its folder is the destination `new --from` used:
   `--dir`, else `./<given slug>` when a slug was given, else `./my-<release slug>`.
4. With no `<slug>`, the slug is the release's, and the folder check of
   step 1 runs now.
5. `package.unpack(folder)` (pkg 6.4: a new folder only; it refuses an
   existing one). Write dev's own `AGENTS.md`, `CLAUDE.md` and
   `.gitignore` of the template (section 4): a package never holds them
   (pkg 6.1), so the instructions that the agent reads come only from
   `watane-dev`, never from the publisher. Remove `logic.wasm` if present
   when the package has `logic/Cargo.toml`: the source rebuilds it, and it
   is absent from `result.files`. A package without logic source keeps its
   built `logic.wasm`, the only logic the new mod has.
6. Set `[origin] release = "<ReleaseRef>"` in `mod.toml` (a `toml::Table`
   edit that replaces an existing `[origin]`; W24: the direct parent).
   Set `name` to the template title for the new slug, exactly as `new <slug>`
   does (section 4). With no explicit slug, use the release's slug for this
   title as well. Keep the publisher's summary and other metadata.
7. When the slug differs, replace the slug in the package line of
   `wit/world.wit` and keep the version, so a same-slug derivative can fit
   in place of its origin (W26). Collect `mentions` (2.4). dev changes no
   other source file: the coding agent edits the code.
   After this rename, if `logic.wasm` is kept and there is no
   `logic/Cargo.toml`, add warning `new.prebuilt_renamed`: message
   `logic.wasm was built for <origin slug>, not <new slug>: it will fail the contract tests until the mod has logic source`,
   fix `Write the logic source under logic/ (logic/Cargo.toml and logic/src) for <new slug>, or run new --from again with the slug <origin slug>`.
   Same-slug derivatives and packages with `logic/Cargo.toml` get no such warning.
8. `fetch_providers(folder)`, then `Mod::read(folder)`: a failure here is
   reported (`mod.invalid`) with the folder kept, because the agent fixes
   it from `mentions`. Any failure before step 5 writes nothing; a failure
   in steps 5 to 7 removes the folder.

### 10.3 `add --release <link or release>` (step 5)

1. Resolve the home and check the app status as `install` (9.6 step 1).
2. `Client::fetch`: a text that starts with `watane:` is a link, else a
   ReleaseRef (`usage.args` when it parses as neither). `store` it.
3. The provider is the cached folder's `Mod`. Its slug equal to this
   mod's: `mod.self_dependency`.
4. `watane_pkg::add_provider(dir, &provider, Some(publisher))` (pkg 4.8):
   its WIT and its own `wit/deps/` entries; `deps.json` gets the key.
   Remove `local_providers.<slug>` from `.watane-dev.json`; set
   `release_providers.<slug>` with the link when one was given.
5. `fetch_providers(dir)` for the providers of the provider.
6. Report as `add` (9.5 step 4), with the fields of 2.4.

No consent: the app fetches and follows, and installs nothing (app 8.3).
Contract tests fake the provider (section 8), so `test` needs no network
and no app. `serve` installs the cached folders in the preview (9.2, 9.3).
`install` in a home needs the provider installed from the app (9.6).

#### 10.3.1 Release-managed projects (S425)

Realises: F-BUILD-5, DEV-F-56.

`watane.lock` opts in to release-managed preparation. Its first format is a
JSON object of at most 128 KiB with `format` (integer `1`), `watane`,
`direct` (the sorted set of direct `ReleaseRef` strings) and `providers`
(records sorted by `release`). `watane` has `version` (an exact distribution
version, in semver grammar: any other text is refused when the lock is read, since a fix pastes it into a shell command) and `host_wit_sha256` (64 lowercase hexadecimal characters from
SHA-256 of the exact host WIT bytes). Each
provider record contains `release`, `base` (a dist channel link with no
slug whose key equals the publisher in `release`), `entry` (`EntryId` text)
and `package` (`PackageId` text). Reject unknown or
duplicate fields, duplicate references and inconsistent slot ownership. The
closure is limited to 32 packages, as in 10.1. Edges come from the verified
packages' provider requirements. Newly discovered bases come from the
maker's explicit link or the signed provider hints of dist 5.11.

`deps init [--offline] [--provider <ReleaseRef> <channel-link>]...` (not built yet: the helper needs the entry and package pins, so it cannot discover them) verifies
the given direct releases, resolves their closure, and writes the running
dev version and its host WIT digest to the initial lock. It reports legacy copies to remove
after comparing them to the staged WIT, before the maker commits the
migration.

`deps sync [--offline]` resolves the locked graph through dist 5.7.1 and
materializes a replaceable project view for the existing tools. `check`,
`test`, `serve`, `install` and release packaging use the same offline
preparation for managed projects. `install` passes the staged files to the
9.6 test and pack path, then requests installation and its usual app
confirmation. Providers still need to be installed in the home as in 9.6.
Call `watane-fetch`, outside the builder sandbox, with `<cache>/release-inputs/`
as its cache root (dist 5.7.1). The helper is `WATANE_FETCH` when set (a missing file is `env.deps_platform`), else
`watane-fetch` (`.exe` on Windows) beside the running executable: no `PATH` search, because the helper
belongs to the pinned distribution. A missing one is `env.deps_platform` naming the path looked at. The helper owns that store's internal layout
and its protocol. Map a busy store to `env.deps_cache_locked` (2.2).
The cache is separate from a participant home. An unpacked directory
alone never satisfies a pin.
Missing or invalid inputs stop the build and name the pin and remedy.

##### What dev builds (S427)

`src/pins.rs` holds the lock and the preparation. `Lock` is read by `read_lock(dir)` (`None` when
the project has no `watane.lock`): every refusal of the format above is `deps.lock_invalid`,
`cannot use <lock path>: <cause>`, the cause naming the field or the pin. Beyond the format:
`format` is `1`; `direct` and `providers` are strictly sorted by the `Display` text of the
release; every `direct` has a record; two records never share a slug; at most 32 records; `base`
is `watane:<key>@<location>` with the key of its release's publisher and no `#slug`; `entry` and
`package` are 64 lowercase hex characters. `write_lock` writes it sorted, as indented JSON with a
final newline, through a temporary file and a rename.

`prepare(dir, lock, env, offline)` runs these steps, and a failure of one stops the rest:

1. The platform pin, before any helper call and with a warm cache too: `watane.version` against
   `CARGO_PKG_VERSION`, then `host_wit_sha256` against the SHA-256 of the host WIT selected for the project's world. Either
   is `env.deps_platform` (2.2) with the setup block below for the required version, ending in
   the command that was run.
2. Offline only: a locked package absent from `<cache>/release-inputs/dist/packages/<package id>` is
   `mod.release_provider_missing` for the first such record, without a helper call.
3. For each record in order, one helper call with `--cache <cache>/release-inputs`, the record's
   `--reference`, `--link <base>`, `--entry`, `--package`, and `--offline` when `offline`. An
   unpacked folder never satisfies a pin: the helper is always called. Exit 0 gives the JSON of dist
   5.7.1; exit 4 is `env.deps_cache_locked`; exit 3 is `deps.verification_refused` with the helper's
   stderr as the cause (the helper does not tell an unreachable site from an invalid input, so
   `deps.unavailable` stays unused until dist separates them); any other exit is `internal`. Dev
   rechecks the result: `reference`, `entry` and `package` are the pin's, and the bytes of the
   returned `path` read as a package whose id is the locked `package`; else
   `deps.verification_refused`. The package is stored by `build_on::store` (legacy
   10.1 folders, never read back for a pin) and, with the stage lock held, unpacked into
   `<cache>/stages/<h16>.providers/<id>/`; that folder is removed and recreated from the verified
   bytes on every preparation, so an edited or planted file there never reaches a stage. Its mod
   must have the record's slug and version.
4. The closure is checked against the verified packages: for each provider and each provider its
   `deps.json` names, the `<ReleaseRef>` its `wit/deps/<slug>/` declares must be a record, and that
   record's `wit/*.wit` must equal the snapshot; a record not reachable from `direct` is refused.
   Each refusal is `deps.lock_invalid` naming the pin.

`stage(dir, lock, prepared, env)` makes `<cache>/stages/<h16>/` (3), under its lock, new on every
run: a copy of the maker's mod (every file but `.git`, `logic/target`, `watane.lock` and
`.watane-dev.json`; a symbolic link is `mod.symlink`) except the generated slots, which are
never taken from the project: `deps.json`, `wit/deps/watane-host` and `wit/deps/<slug>` for each locked slug. A
stage writes nothing in the project; it refuses (`deps.lock_invalid` naming the entry) a generated
folder that holds a subfolder not on the way to a generated file, a link or a non-regular file. A
`wit/deps/<E>` that equals a generated slot name ignoring ASCII case but not exactly (`Reading-List`
for `reading-list`) is `deps.lock_invalid` naming it, in `deps sync` and in a stage, since a
case-insensitive file system would merge the two. `deps sync` also refuses a maker folder of
`wit/deps` whose WIT does not parse as one package; it never removes one. Every other
project-owned `wit/deps/*` is copied. The lock file `<cache>/stages/<h16>.lock` is created when
absent, never truncated, and a link at that path is `internal` naming it: it is never followed. Dev then writes the stage's `.watane-dev.json` (`release_providers` for
every locked provider, each with `folder` set to its unpacked `<h16>.providers/<id>/`, so `deps::local_order` and the preview find the verified folders) and calls
`watane_pkg::materialize_inputs(stage, direct, closure, HOST_WIT)`. A refusal of pkg is reported as
`mod.invalid` with its file. Last, when the stage reads as a mod, the `mods:*` interfaces its world
calls, collects or subscribes to must be exactly `direct` by slug and version, else
`deps.lock_invalid`.

Limit: during a run, the per-stage provider folders are protected only by the stage lock against
cooperating dev processes. A program of the same user that ignores the lock can change them while a
build or preview reads them; spec/TECHNICAL.md section 6 does not protect against another program
of the same user.

`check`, `test`, `serve`, `install` and `publish` of a project with a `mod.toml` and a
`watane.lock` run `prepare` with `offline: true`, then the existing command on the stage. The
outcome then names the maker's folder: `dir` is the canonical mod folder, a relative `file` is
joined to it and a stage path in a message, fix or `next` is replaced by it. `serve --stop` and
the preview key use the stage path, which is the same for every run. A project with no
`watane.lock` never calls the helper and never creates `<cache>/release-inputs/`.
`publish --push` of a managed project is `usage.args` (it needs the maker's git folder; not built
yet). `install` and `publish` pack the stage and keep the consent and home checks of 9.6 and 9.7.

`deps sync [--offline]` runs `prepare` with the given `offline` (no `--offline` argument to the
helper otherwise), makes the stage, and writes the project view: `deps.json` and each file of
`wit/deps/watane-host/` and `wit/deps/<slug>/` (`<slug>` each locked slug), and records each in
`.watane-dev.json` as `generated_view` (a sorted map of relative path to the lowercase SHA-256 hex
of the bytes written). Dev removes or replaces in the project only what it can prove it wrote,
never by guessing from content: before any write, for every path of the new view and every path of
the old record, a file present is replaced or removed only when its bytes hash to the recorded
digest or equal the bytes about to be written. Any other entry (an unrecorded or changed file, a
subfolder, a link, a non-regular file) inside a folder the view writes is `deps.lock_invalid`
naming `wit/deps/<E> holds <entry>`, nothing is removed, and the fix says to move it (a maker
migrating from tracked copies removes them first). With no record (a first sync, or the record
cleared) the same rule applies, so existing files must equal the bytes to be written. A folder is
removed only when it is empty after the recorded files are removed. A file in no generated folder
is never touched, including a `wit/deps/<E>` declaring `mods:<E>` that is not locked. `deps.json`
is dev's whole file: it is replaced without comparison (in a managed project it is dev's own
generated file; a tracked copy from before the migration is in git). A recorded path is used only when every `/`-separated part matches `[a-z0-9._-]+` and is not `.` or `..`
(so `\`, `:`, absolute or drive paths, uppercase and non-ASCII are dropped on every OS); any other names
nothing dev wrote and is ignored. In `deps sync` and every stage, an entry on the way to a generated path
is refused with `deps.lock_invalid` naming it when a case-insensitive or Unicode-folding file system could
merge it with a generated name: under `wit/` and `wit/deps/` any non-ASCII name, and a name equal to
`deps` (under `wit/`) or to `watane-host` or a locked slug (under `wit/deps/`) only ignoring ASCII case;
at the top, a `wit`, `deps.json` or `.gitignore` spelled with other case. `wit` and `wit/deps` must be
spelled exactly in lowercase. An existing `deps.json` is replaced only when its bytes hash to its record in
`.watane-dev.json` or equal the bytes to be written; any other `deps.json` (a maker's, or one edited since) is
refused with `deps.lock_invalid` before any write. `deps.json`,
`.watane-dev.json` and `.gitignore` are written by a temp file of the process's own name, created
new (an existing file is never removed for it), and a rename, never through an existing link or
hard link. A `.gitignore` dev cannot read is refused before any write, never replaced. It adds `/deps.json`, `/.watane-dev.json`, `/wit/deps/watane-host/` and `/wit/deps/<slug>/` for each written
slot to `.gitignore` when a line is absent. Its result is 2.4's, with `changes: null` and
`channels[].freshness` from the helper's `freshness` (`current` is `current`, `cached` is
`unavailable`, `offline` is `offline`) and `head` from its `head`. A project with no `watane.lock`
is `usage.args`.

The running dev version must equal `watane.version`. Hash the exact host
WIT bytes that dev will stage against `host_wit_sha256`, including when
using a restored cache or generated view. The distribution still uses
install 5 checks. Dev needs no copy of its archive. A release-managed checkout keeps
its own WIT, any project-owned non-mod WIT, and the lock in source
control. Dev produces stage-local
`wit/deps/` and `deps.json` for pkg, bindgen and the preview. Outside the
staging area, generated views for repository tests are ignored. Legacy
local `add` and the existing app-dependent forms of `add --release` and
`new --from` continue to work on their existing inputs.

`deps update <ReleaseRef> [--channel <link>] [--offline]` (not built yet, as `deps init`) and
`deps update --watane <version> [--offline]` (S427-3, built) verify the candidate inputs
before committing changes. With `--offline`, provider reads use only the
verified cache. Provider updates report old and new pins, changed WIT
paths and declarations, grant changes and changes to the transitive closure.

Run the Watane update with the chosen version of `watane-dev`. It hashes
the WIT that binary stages and reports the old and new version and digest.
A `--watane` version other than the running one is `env.deps_platform` with the setup block
for that version ending in `deps update --watane <version> [--offline] [--json] --dir <canonical mod folder>` (as given), and
no write. The setup block of `deps sync` ends with that command as given (`--offline`, `--json`,
`--dir <canonical mod folder>`). `--offline` is accepted: the platform pin never reads the network.
Dev keeps each host WIT it stages (every `prepare` and every update) at
`<cache>/host-wit/<sha256>.wit`, through a temporary file and a rename.
Recheck that file against the old digest before showing a declaration diff.
When old WIT is absent or invalid, report its digest and show the new
host declarations. This still updates the pin on a fresh machine. At the
same version a different WIT digest is a refusal, with no pin rewrite.
Update the lock and affected WIT imports as a single recoverable operation.
Report any unresolved import or graph conflict before writing, leaving the
old project inputs usable.

##### Platform setup and retry

Use the existing pinned installer on an Apple silicon (aarch64) Mac, or the Linux CLI
archive of install 4.1 and 5 on a fresh CI runner. For an upgrade, choose
`WATANE_VERSION` and run the matching block from the mod folder. The
final command is the one lock update. For an `env.deps_platform` fix, dev
prints the matching block with the required version assigned instead of
reading `WATANE_VERSION`, and substitutes the original command and
arguments at the end, using the installed binary and canonical mod path
(quoted for the shell as `next` quotes it, without Windows' verbatim
`\\?\` prefix). The Mac block is for macOS aarch64, the Linux block for x86_64
Linux. A release ships no archive for any other platform (install 4), so
there the fix prints no block: `No watane <version> release archive exists
for <os> <arch>: a release ships macOS (aarch64) and Linux (x86_64)
archives only. Build watane-dev <version> from its tagged source for this
machine, then run:`, a newline, and `"watane-dev" <original command and
arguments>`.

Desktop Mac (aarch64):

```sh
v=${WATANE_VERSION:?set WATANE_VERSION to the version without v}
curl -fsSL "https://github.com/civic-tech-pioneer/watane/releases/download/v$v/install.sh" |
  sh -s -- --release "$v" --no-toolchain &&
  "$HOME/.local/bin/watane-dev" deps update --watane "$v"
```

Fresh Linux CI:

```sh
v=${WATANE_VERSION:?set WATANE_VERSION to the version without v}
archive="watane-$v-x86_64-unknown-linux-gnu.tar.gz"
base="https://github.com/civic-tech-pioneer/watane/releases/download/v$v"
stage=$(mktemp -d) && (
  cd "$stage" &&
  curl -fsSLO "$base/SHA256SUMS" &&
  curl -fsSLO "$base/$archive" &&
  awk -v file="$archive" '$2 == file { print; n++ } END { if (n != 1) exit 1 }' \
    SHA256SUMS > archive.sha256 &&
  sha256sum --strict --check archive.sha256 &&
  tar -xzf "$archive"
) && "$stage/watane-$v-x86_64-unknown-linux-gnu/bin/watane-dev" deps update --watane "$v"
```

Use a trusted exact version under install 3.2 and its release checks.
Fresh CI can discard the staging archive once extracted. A normal CI
build of an unchanged lock uses the version in the lock and runs
`deps sync`, then `test`, in place of `deps update --watane`.

### 10.4 Step 6: share on GitHub (W29, W30; designed in S40)

dev itself still opens no connection except HTTP to `localhost`. Step 6
runs the maker's own `git` and `gh` as child processes (`src/share.rs`),
found on `PATH`, with the maker's own login. dev holds no token and
reads none.

**Child processes.** Unlike cargo (6.4), git and gh keep the maker's
environment: they need `HOME`, the credential helper and the SSH agent.
dev adds `GIT_TERMINAL_PROMPT=0`, `GH_PROMPT_DISABLED=1` and
`GIT_LFS_SKIP_SMUDGE=1`, so nothing waits for a person and no filter
fetches from elsewhere, and passes `-c http.lowSpeedLimit=1000 -c
http.lowSpeedTime=60` to every git command that uses the network, so a
stalled transfer ends. Each command is one argument vector, never a shell
line; a URL or path argument comes after `--` where git accepts one.
Standard output is read only where stated below. A failure keeps the last
5 non-empty lines of standard error for the message (a repeated leading
`remote: ` collapsed to one, trailing whitespace trimmed); the fix shows
the commands without the `-c http.lowSpeed*` flags. dev never runs `push --force`,
never rewrites a pushed commit and never deletes a pushed tag.

A remote's URL is always read with `git config --get remote.origin.url`
(the URL as stored), never `git remote get-url`, which applies the
maker's `insteadOf` rewrites. Two URLs are equal when they are equal
after removing one trailing `/` and one trailing `.git`.

**The `gh` calls** (all that dev uses, and all that `fake-gh` answers, 15.4):

| Call | Use | Result |
|---|---|---|
| `gh api user --jq .login` | the login (default owner) | stdout: the login. Not found: `env.gh_missing`. Non-zero with `HTTP 401` or `gh auth login` in stderr: `env.gh_auth`. Other non-zero (no network): `publish.push_failed`. |
| `gh api repos/<owner>/<name> --jq .parent.full_name` | does the repository exist, and what is it a fork of | exit 0: yes; stdout (trimmed) the parent's `<o>/<n>`, or empty or `null` when it is no fork. Non-zero with `HTTP 404` in stderr: no. Else `publish.push_failed`. |
| `gh repo create <owner>/<name> --public` | create it | exit 0, else `publish.push_failed`. |
| `gh api -X POST repos/<uo>/<un>/forks -f name=<slug> [-f organization=<owner>] -F default_branch_only=true --jq .full_name` | fork the origin's repository `<uo>/<un>` (10.4.1 step 3) | accepted only with exit 0 and stdout `<owner>/<slug>`. GitHub answers an account's existing fork of that repository with that fork's name and renames nothing, so another name means "already forked". Anything else is `publish.fork_unavailable`, a warning. Not `gh repo fork`: it refuses `--remote` with a repository argument and renames an existing fork to `--fork-name`. |
| `gh repo edit <owner>/<slug> --default-branch watane` | make the derived mod's branch the fork's default (idempotent) | exit 0, else `publish.push_failed` |

dev builds a GitHub repository URL itself as `https://github.com/<owner>/<name>`;
it parses no URL from gh's output. git rewrites such a URL with the
maker's own `url.<base>.insteadOf` setting, which is how the tests point it
at a local remote (15.4).

`--push` is the GitHub path (W30): it needs gh even when both repositories
exist, because dev cannot know before the app answers whether the site
folder has its repository. A maker on another host publishes without
`--push` and pushes the site folder and the mod with their own git.

**Joining a repository** (the site in step 5, the mod in step 3). When the
folder has no `.git`: `git init -q -b main` and write `.*` to
`.git/info/exclude` (dist's and dev's temporary files and other dot files
never enter a commit). When it has no remote `origin`: `git remote add
origin -- <repository>`. Only when `.git` was just made, and `git
ls-remote -- <repository>` lists any ref: `git fetch -q origin`, and when
`git rev-parse -q --verify origin/main` succeeds, `git reset -q
origin/main` (mixed: the index takes the pushed tree, the files stay), so
the next commit follows the pushed history and keeps the other files of
the repository. A folder that had `.git` (also a derived mod's clone)
keeps its own history and branch.

#### 10.4.1 `publish --push`

`publish [--push] [--owner <account>] [--no-source] [--home <path>] [--wait <seconds>]`.
Without `--push`, publish is 9.7, unchanged.
`--owner <account>` chooses the account or organisation for repositories dev
names itself: `<owner>/<slug>` and `<owner>/watane-channel`. The default is
the gh login. Existing repository URLs remain authoritative. `--owner`
without `--push` is `usage.args` (status 2) naming `--push`. An account
outside 1..=39 ASCII letters, digits and single inner hyphens (no leading
or trailing hyphen) is `usage.args` naming the value. Every publish rerun,
fix and provider `next` with `--push` retains an explicit `--owner <account>`.

1. 9.7 steps 1, 2 and 2b, with a linked release's `next` set to
   `Give the person this link to share: <link>`. Without a link, keep 9.7's
   site-URL rerun. `publish.version_exists` stops before anything below;
   it pushes nothing. (A failed push is finished
   with the commands of `publish.push_failed`, not with a new publish.)
2. Preflight, before the test pipeline and before any file changes:
   `git --version` (not found: `env.git_missing`); `git var
   GIT_COMMITTER_IDENT` in the mod folder (non-zero: `env.git_identity`);
   then `gh api user` (table above), giving the login. `<owner>` is the
   explicit `--owner` or that login; a case-insensitive match uses the login.
3. The mod repository, unless `--no-source`. The folder's origin is
   `remote.origin.url` when `<dir>/.git` exists, else none.
   - `mod.toml` names a `repository`: an origin that is not equal to it
     is `publish.origin_differs`. Else use it, on any host
     (`created: false`, `forked: false`): so does a rerun after a declined
     first push, because `mod.toml` already names the fork.
   - Else, with an origin: `publish.origin_differs` (dev does not guess
     which repository the mod has).
   - Else the repository is `https://github.com/<owner>/<slug>`. The mod
     is derived when `mod.toml` has `[origin]`; its upstream is
     `<uo>/<un>` when `remote.upstream.url` (10.4.2), with one trailing
     `/` and one `.git` removed, is `https://github.com/<uo>/<un>`.
     Then the `.parent.full_name` call on `<owner>/<slug>`:
     - It exists and its parent is the upstream: a fork made by an earlier
       run that did not finish (or whose fork appeared late). Use it
       (`created: false`, `forked: true`).
     - It exists otherwise: when `git ls-remote` lists any ref, dev did not
       make it for this mod: `publish.repository_exists`. An empty one
       (left by a run that the person declined or whose tests failed) is
       reused.
     - It does not exist, and the mod is derived with an upstream: fork it
       (the POST of the table). Accepted: `created: true`, `forked: true`;
       then repeat the `.parent.full_name` call once a second for up to
       10 s, until it answers (GitHub makes a fork asynchronously). Not
       accepted (the account already has a fork of it, the upstream is gone
       or private): warn `publish.fork_unavailable` and create, as below.
     - It does not exist otherwise: create it (`created: true`, `forked:
       false`). A derived mod without an upstream on GitHub (made from the
       package, or from a repository on another host) also warns
       `publish.fork_unavailable`. A derived mod's history then joins
       `upstream`'s as before, without GitHub's fork link. If the create
       fails because the name exists (a late fork), repeat the
       `.parent.full_name` call once and use the fork as above.
     - With a fork (`forked: true`), when the current branch is not
       `watane`: `git branch -m watane`. The derived mod's commits go to a
       branch of their own, so no push meets the fork's `main`. Write `repository = "<that URL>"` into `mod.toml`
     (a `toml::Table` edit, as `[origin]` in 10.2; comments in `mod.toml`
     are lost).
   - Join the repository (above).
   This runs before the pipeline, so `check` sees the new `mod.toml` and
   the package names the repository (W29). Any stop above changes no
   file and creates nothing. When the pipeline then fails or the person
   declines, the empty repository and the `repository` line stay; the
   next run reuses both.
4. 9.7 steps 3 to 5: test, pack, POST, unchanged. Any failure here
   reports as 9.7 and pushes nothing.
5. The site, with `<site>` from the publish answer. When `<site>/.git`
   is absent, the repository is `https://github.com/<owner>/watane-channel`:
   create it when `gh api` says it does not exist (`created: true`), then
   join it (above). dist writes only `head`, `entries/` and `packages/`
   and leaves other entries of the folder alone (dist 4.3). Then
   `git add -A -- head entries packages` (omit paths that neither exist nor are tracked); when `git diff --cached --quiet`
   fails, `git commit -q -m <ReleaseRef>`; then `git push -q origin HEAD`.
6. The mod, unless `--no-source`: `git rm -r -q --cached --ignore-unmatch .`,
   then `git add -f -- <each path of the package except logic.wasm>`
   (a prebuilt mod, with no `logic/Cargo.toml`, keeps `logic.wasm`: it is
   that mod's only logic; S42), so
   the commit holds exactly the source that the person agreed to publish
   (F-PUB-4) and no other file of the folder. When `git diff --cached
   --quiet` fails, `git commit -q -m "<slug> <version>"`. Then `git tag
   <ReleaseRef>` (the answer's release, `<key>/<slug>@<version>`, a valid
   tag name) and `git push -q origin HEAD refs/tags/<ReleaseRef>`. When
   the current branch is `watane`, `gh repo edit <owner>/<slug>
   --default-branch watane` ends the list on every run (it is idempotent,
   so a fork whose first run stopped early still gets it). Files that are not committed stay in the folder,
   untracked.

   The tag is the ReleaseRef, not `v<version>`: a fork shares the tags of
   its upstream, and a derived mod keeps its origin's version (10.2), so a
   same-slug derivative would collide on `v<version>`. A ReleaseRef is
   unique for each release of each publisher.

Steps 5 and 6 run as lists of commands: git with `-C <folder>`, and the
gh call of step 6 as written. The
first command that fails stops its list and gives one
`publish.push_failed`; the other list still runs. Its fix is the failed
command and the rest of its list, joined with ` && ` and shell-quoted as in
2.4, so the agent or the person finishes the push without publishing again.

Result (2.4 `publish` plus `push`):

```json
"push": {
  "site": {"repository": "https://github.com/alice/watane-channel", "created": true,
           "pushed": true, "raw": "https://raw.githubusercontent.com/alice/watane-channel/main/",
           "pages": "https://alice.github.io/watane-channel/"},
  "mod": {"repository": "https://github.com/alice/reading-list", "created": true,
          "forked": false, "tag": "<Alice key>/reading-list@0.1.0", "pushed": true}
}
```

- `repository`: the URL of step 3 or 5; for an existing `<site>/.git`, its
  `remote.origin.url`.
- `forked`: this run made the repository as a GitHub fork of `upstream`.
- `pushed`: the push command succeeded.
- `raw`: when the site's repository is `https://github.com/<o>/<r>` (an
  optional `.git` removed), `https://raw.githubusercontent.com/<o>/<r>/<branch>/`
  with `<branch>` from `git branch --show-current`; else null.
- `pages`: where GitHub Pages would serve the same repository, for the same
  `https://github.com/<o>/<r>` (an optional `.git` removed):
  `https://<o>.github.io/<r>/`, or `https://<o>.github.io/` when `<r>` is
  `<o>.github.io` (compared case-insensitively); null exactly when `raw` is
  null. `raw` stays the default (spec W30): `pages` only names the other choice.
- `mod` is null with `--no-source`. `push` holds the parts that ran, also
  in a failed result; it is absent without `--push`.

`next` on success: with a link, `Give the person this link to share:
<link>`; without a link and with `raw`, `Ask the person to set the site
URL in the watane app to <raw> (or to <pages> if GitHub Pages serves this
repository), then look up the published release link with: <rerun>` (the parenthesis only when `pages` is not null);
without either, the 2.4 text. With `publish.push_failed`, the commands of
each `push_failed` fix, joined with ` && `. The raw URL can serve an older
file for a few minutes after a push; the link stays valid because each
reader verifies what it reads.

#### 10.4.2 The fork of `new --from`

At the first `publish --push`, `--owner <account>` selects the fork's
account (default: gh login). If it differs from the login, compared
case-insensitively, add `-f organization=<owner>` between `-f name=<slug>`
and `-F default_branch_only=true` in the forks POST. When they match,
omit the organization field: GitHub refuses it for the login. The existing
fork check and `publish.fork_unavailable` fallback both use the owner account.
`--owner` usage errors are specified in 10.4.1.

10.2 steps 1 to 4 are unchanged. Then:

1. `store(package)` (10.1) and `Mod::read(<cache>/providers/<id>)`:
   `repository()` (pkg 4.2, already checked by pkg) gives the URL, or
   none. With none, go on with 10.2 step 5 (unpack); no warning.
2. `git -c advice.detachedHead=false -c core.symlinks=false -c
   http.lowSpeedLimit=1000 -c http.lowSpeedTime=60 clone -q
   --branch <ReleaseRef> -- <repository> <folder>` (a link in the
   repository checks out as a plain file, so the check of step 3 sees it). git not found, or a non-zero exit (no network,
   no such repository or tag): remove `<folder>`, warn
   `new.fork_unavailable`, and go on with 10.2 step 5.
3. Check the checkout against the verified package: write the package's
   `logic.wasm` into `<folder>` when it has one, then
   `watane_pkg::pack(<folder>, true)`. Its id must equal the package's id.
   On a difference, or a pack error, remove `<folder>`, warn
   `new.fork_differs` with the first path, in byte order, that is missing,
   extra or different (or the pack error), and go on with 10.2 step 5.
4. Remove from `<folder>` every file and folder that the package does not
   hold, except `.git/`, reading each entry with `symlink_metadata` and
   never following a link: a README, `.github/`, `.claude/`, `.vscode/` and the
   publisher's `AGENTS.md` never reach the new mod. `git -C <folder>
   checkout -q -B main`, `git -C <folder> remote rename origin upstream`.
5. 10.2 steps 5 (without the unpack: guides, `.gitignore`, no
   `logic.wasm`) to 8. Step 6 also removes `repository` from `mod.toml`:
   the new mod gets its own repository at its first `publish --push`:
   a GitHub fork of `upstream` where it can (10.4.1 step 3), and it pushes
   this history, Alice's commits up to the tag included.
   That history is Alice's public history, unchecked except for the tree
   at the tag (section 11, not protected); the pushed tip holds only the
   derived mod's consented source (10.4.1 step 6).

The new folder is a git fork of the mod repository: the tagged history
plus the derived mod's changes, with the publisher's repository as
`upstream`. `new --from` runs no gh and needs no login, so nothing
unverified is ever created on GitHub; the GitHub fork waits for the first
`publish --push`, after the person agreed to publish. The signed
`[origin]` stays the only origin that watane shows (W24).

`new --from` result (2.4) adds `"fork": {"repository": "<URL>", "tag": "<ReleaseRef>"}`,
or null when the folder came from the package. `files` leaves out `.git/`.

Warnings (they never change `ok`):

| Code | Message | Fix |
|---|---|---|
| `new.fork_unavailable` | `could not clone <repository> at <ReleaseRef> (<git not found, or git's last stderr line>); the mod was made from the verified package, with no git history` | `To keep the publisher's history, check that git can reach <repository>, delete <folder>, then run new --from again` |
| `new.fork_differs` | `<repository> at <ReleaseRef> differs from the verified package (<path>: missing, extra or different); the mod was made from the verified package` | `Tell the person: the repository of <slug> does not hold the published source of <ReleaseRef>` |

`publish --push` warning (10.4.1 step 3):

| Code | Message | Fix |
|---|---|---|
| `publish.fork_unavailable` | `could not fork <upstream, or "no upstream repository"> as <owner>/<slug> (<gh's last stderr line, or "the account already has a fork of it">); https://github.com/<owner>/<slug> was created without GitHub's fork link` | — (the release and the push are complete; the signed `[origin]` still names the origin) |

#### 10.4.3 Unattended release and resume (S425)

Realises: F-PUB-10, DEV-F-55.

`release --dir <mod> [--resume <request-id>]` dispatches the enrolled
channel's protected controller workflow using the caller's `gh`
authorization. A new request identifies the configured source repo, exact
commit and mod path, and the version from `wit/world.wit`. A resumed
request names the existing immutable release intent. Dev holds no key.
The source checkout's `watane.release.toml` names `controller_repo`,
`workflow` and `ref_name`; the protected controller validates them again.
The controller's keyless preparation job uses the internal
`release --dir <mod> --package-output <file>` form to run the test pipeline
and write a package with `create_new`; `--no-source` is available for a
multi-mod source repository. This form does not dispatch or read an identity.
Report the request id and run URL promptly, then report completed stages
and the exact release and link when available. A dispatch denial names
the caller or repo configuration to correct. `publish` continues to use
the app, including for participants who use their own static host.

The controller accepts enrolled repo and mod paths from protected source
branches after the required check runs from the configured named apps on
that exact commit. A read-only preparation job tests and packs the
selected revision. It passes an immutable package artifact to the signer.
The signer uses dist 5.2.1 to recheck the package, its canonical release
body, source provenance, exact provider availability and live foreign
provider listings before signing.
The deployment job pushes the signed files to the configured GitHub
Pages destination, verifies them online via dist 5.7.1 and coordinates
source tags under W29. A missing provider or listing, changed content for
an existing version, withdrawn release or conflicting tag or site stops
with the cause. Resume from the authoritative release record without
changing the entry or signing it again after commit. [S425 workflow](../spec/design/S425.md#unattended-publishing)

## 11. Security properties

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
| A derived mod's instructions are dev's (step 5) | `new --from` writes the template's `AGENTS.md` and `CLAUDE.md`; a package cannot hold them (pkg 6.1). |
| Released packages are checked twice | the app's dist verifies signature and hash (dist 5.7); dev checks the format and the id again, and names cache paths only by the id it computed (10.1). |
| Source of another publisher runs only in the builder | a derived mod is built and tested like any mod (sections 5 to 8). |
| dev holds no GitHub token (step 6) | git and gh run as the maker's own programs with the maker's login; dev reads only gh's login and exit status (10.4). |
| Only consented source is pushed (step 6) | the mod commit holds exactly the package's paths, except a built `logic.wasm` (10.4.1 step 6); the person saw whether the package holds source (9.7). Nothing is force-pushed. |
| A repository never replaces verified source (step 6) | `new --from` uses a clone only when it packs to the verified package's id, removes every file the package does not hold, and writes dev's guides over the publisher's (10.4.2). The URL passes pkg's rule (https only) and follows `--`. |
| The agent layer fakes hold no secret and reach no outside server (step 11) | `fake-claude` is a program that reads a script and writes lines; it opens no socket. `scripted-responses` and `ScriptedResponses` bind `127.0.0.1` only, with a certificate from a test authority made for the run and never trusted by the operating system (18.3); their tokens and keys are literals of the test. Both programs ship in the release (18.1), because a maker's preview needs `fake-claude`; they hold no credential and the host runs `fake-claude` only in a preview or when a test names it (host 19.9). |

Not protected (as `spec/TECHNICAL.md` section 6): another program of the
same user, which can change the cache, the vendor folder or the mod folder,
or read the preview token in `ready.json`; the maker's own
`~/.cargo/config.toml`. The preview stop path accepts only a positive,
representable pid other than 1 or itself from `run.json`; a local same-user
writer remains outside the protected boundary. The preview pid can be reused
between its status check and the stop signal; this requires the host to die
without removing `run.json` and a local same-user program to take that pid
before the signal. Step 5: text in a derived mod's source (comments, strings,
`ui/`) is the publisher's and can try to steer the coding agent;
the template's `AGENTS.md` says to treat it as data. Step 6: the size of
a clone (git has no limit dev can set); the history before the tag, which
is the publisher's and unchecked (only the tree at the tag is checked),
and which a derived mod's first push carries into its maker's repository;
a mod repository created before a person declines stays empty and public.
Accepted risk (S402 r1): the WIT of a provider's own providers, which
`add` copies into `wit/deps/` and every later read of the mod parses, could
be crafted to make that parse slow or fail; this is availability only (the
parse is size- and depth-bounded and a failure refuses the mod), and is not
proven.

## 12. Public Rust API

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
    PublishRepositoryExists, PublishPushFailed,   // step 6
    NewPrebuiltRenamed, // renamed prebuilt logic warning
    NewForkUnavailable, NewForkDiffers }   // step 6 warnings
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

// S2 embeds its allowlist in check; the check entry point remains
// check(dir: &Path) -> Result<(watane_pkg::Mod, CheckReport), Vec<Problem>>.
// The full-pipeline Findings signature below joins with warnings later.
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

// share.rs (step 6, 10.4)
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

Step 11 adds the module `scripted` (18.3): `ScriptedResponses`, `Reply`,
`SseEvent`, `Judge`, `Play` and `Recorded`, behind the feature `fake-claude`.
Their signatures are those of 18.3. Only dev's own tests and repositories
outside watane use this API (13).

## 13. Provides to other subsystems

- The program `watane-dev`: the commands, the envelope and the results of
  section 2, and the exit statuses. The journey tests and coding agents use
  only this.
- `watane-dev test <folder>`: `app` and `host` may use it to build their
  fixture mods (app `TECHNICAL.md` section 15).
- The template and the contract test form (sections 4 and 8), for makers.
- The file `.watane-dev.json` belongs to dev; no other subsystem reads it.
- Step 11 (18): two programs, `fake-claude` and `scripted-responses` (spawned by `host` tests, `app` tests, the preview and the repositories of the agent layer, as they spawn `watane-dev`), and the Rust API `ScriptedResponses` of the module `scripted` for dev's own tests and for repositories outside watane. No watane subsystem links the crate (spec §2). Both programs ship in the release (18.1).
- Otherwise no library API: no sibling may depend on the crate `watane-dev`, and the Rust API above is no exception for them.

## 14. Needs from other subsystems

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
- `HOST_WIT: &str`.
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
  `FunctionInfo` join with S5 toolsets; dev's `test.uncovered` does not wait for them.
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
`bad_request`, 503 is `unavailable`. Stage 8 uses fake-watane while S29 builds
the real route. Step 5: `POST /api/fetch` with `{"link"}` or `{"release"}`
answers the package bytes with `Watane-Release` and `Watane-Package`
headers (app 8.3); `/api/publish` adds `providers` (app 8.1).

**pkg** (step 5): `Package::unpack`, `PackageId::of`, `MAX_PACKAGE_BYTES`,
`ReleaseRef: FromStr`, `add_provider(dir, &provider, Some(key))`, and
`Mod::origin`; `mod.toml` `[origin]` (pkg 4.2).

**host** (step 5): a preview links a provider by slug (W27, host 4.2).

**pkg** (step 6): `mod.toml` `repository` and `Mod::repository() -> Option<&str>` (pkg 4.2, stage 8).

**Programs** (step 6): the maker's `git` (2.28 or newer, for `init -b`) and
`gh`, on `PATH` (10.4). They are not siblings; tests use real git and `fake-gh`.

**host** (step 11; host 19.9, 12.2):
- `watane --preview <dir> ... --fake-claude <path>`, which calls `Host::set_fake_claude(&self, program: &Path)` (a preview only): `serve` passes the `fake-claude` it linked (9.3, 18.4). Tests in a participant home give the path through their fake `AccountSource::claude_binary()` (host 19.4).
- The debug-only host hook `Host::set_test_net(&self, TestNet)` and `pub struct TestNet { pub routes: Vec<(String, SocketAddr)>, pub root_pem: String }`: a host test spawns `scripted-responses`, reads its addresses and `ca_pem` from its first line (18.3) and passes `routes` for `api.openai.com` and the judge host with that root. Both `watane_dev_profile` and `debug_assertions` must be set; the hook is absent in release.
- A preview refuses the two Claude Code grants and participant accounts
  (W5; F-MAKE-4). It offers fake Claude Code and, in development builds,
  scripted OpenAI (18.4; host 19.9).

**host** (0.2.0; host 6.6 and 2.6): `ASYNC_HOST_WIT` holds `watane:host@0.2.0`; the
Harness runs an async export to its return, reads each future and stream of
the result to its end into the forms of 8.1, and fakes finite byte-list
futures and byte or byte-list streams. The `wasi:http/client` fake waits for A4.
**pkg** (0.2.0; pkg 4.7): `Mod::read` accepts `watane:host@0.2.0`,
and refuses a payload type that `spec/TECHNICAL.md` 4 does not allow in a linked interface or a
page-callable function as `invalid_mod`. dev only reports it.

The 0.2.0 host and guest path is built in A3 to A5.

**install** (step 11): the distribution of `watane-dev` must pack `fake-claude` and `scripted-responses` beside `watane-dev` (9.1 finds `fake-claude` there), built with `--features fake-claude` (1.1). This is a need of `install/`, which dev does not edit: question 14.

**pkg** (step 11): the grants `ClaudeCode` and `ClaudeCodeShell` (pkg 5.1), so that `check` shows a mod that imports the new interfaces.

**app** (step 11): nothing; the fakes need no app.

**Crates** (step 11): `claude-codes` with its types feature, as a dev-dependency only: the tests of `fake-claude` parse its lines with the kernel's types (agentic-harness TECHNICAL 13; 18.1); for `ScriptedResponses`, a TLS server library and a test certificate generator, both only under the feature `fake-claude`, named by the stage D brief.

**log**, **dist**: nothing directly; through the home host only.

## 15. Test plan

Each oracle is literal, read independently from fixture files, or computed by
an independent tool; never call the code under test for the expectation.
Default `cargo test -p watane-dev` has a 120 s wall budget with binaries compiled.
Cold builds, real preview life cycles and journeys are `slow:`; asserted
execution deadlines are `timing:`. The S16 missing-vendor regression runs by default (S17-1).
The vendor-script integration runs offline only when registry metadata confirms
that the local cache has the crates; otherwise its ignored
`ac3_vendor_script_with_registry_downloads` counterpart runs the bootstrap.

Cache experiment (S13): original cold 33.41 s, same path warm 6.78 s, copied cache 13.68 s; the cache-path remap changes Cargo's rustflags fingerprint, so `tests/support/mod.rs` builds one template and every dev test binary shares that original cache folder, never a copy. The folder is `<target>/tmp/watane-dev-warm` (`CARGO_TARGET_TMPDIR`), built under a file lock and kept between runs, not a `TempDir`; a changed `watane-dev` binary rebuilds the template but keeps the cache's `target/`, so Cargo recompiles only what changed: a `static` is never dropped, so a `$TMPDIR` cache leaked GBs per run (S78). `cargo clean` removes it.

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
| share (step 6) | `tests/it/share.rs` asserts whole command lists on the scripted runner (15.4); here: the command lists of 10.4.1 steps 5 and 6 for a new and an existing `.git`; the `push_failed` fix from the failed index (quoting as 2.4); URL equality (trailing `/`, `.git`); `raw` from stored origin URLs (`https://github.com/o/r`, `.../r.git`, `git@github.com:o/r`, another host); the gh stderr classes (404, 401, `gh auth login`, other); stage 11: first differing path of two packages (missing, extra, different, byte order), GitHub upstream parsing, and the watane branch list ending in repo edit | unit: literal argument vectors and texts; packages built by `watane_pkg::pack` from literal folders, no git run |

### 15.2 Scenario proofs (`tests/` unless qualified)

S427 proofs (`pins::` in `src/pins.rs` and `tests/it/pins.rs`, 10.3.1): `pins::tests::ac1_the_lock_format_is_accepted_and_each_violation_names_its_cause`; `ac2_platform_pin_is_checked_before_any_helper_call`; `ac3_cold_cache_names_the_first_missing_provider`; `ac4_warm_cache_syncs_checks_and_tests_with_no_request` (the real `watane-fetch`, offline, against a cache filled with `watane_dist`'s `fetch_exact`); `ac5_a_newer_upstream_release_never_changes_the_staged_bytes`; `ac6_a_lock_that_disagrees_with_its_closure_is_refused_by_pin`; `ac7_helper_results_map_to_codes_and_the_helper_is_always_called` and `ac7_package_bytes_are_rechecked_against_the_locked_id` (fake helper scripts); `ac8_sync_writes_the_generated_view_and_a_stage_never_takes_it_from_the_project`; `ac9_problems_name_the_makers_files` and `ac9_install_and_publish_send_the_stage_and_keep_the_apps_consent` (`fake-watane`); `pins::tests::write_lock_is_sorted_indented_json_that_reads_back`; `ac10_a_project_without_a_lock_never_calls_the_helper`; `publish_push_is_refused_for_a_managed_project`; `serve_stop_of_a_managed_project_stops_the_preview_of_its_stage`; `fix5_ac3a_...` to `fix5_ac3d_...` (the recorded view, a kept unlocked folder, case-only slot names, a hard-linked `deps.json`), `fix5_a_record_path_outside_wit_deps_is_never_removed`, `fix5_sync_never_removes_a_maker_file_named_like_its_temp_file`, `fix5_sync_never_replaces_a_gitignore_it_cannot_read`; `regress_s427_sync_never_replaces_a_deps_json_it_did_not_write`, `regress_s427_a_lock_version_with_shell_text_never_reaches_a_fix`; `fix6_ac1_...` (unit, plain record keys), `fix6_ac2_...` (non-ASCII and case variants under `wit/`).

S427-3 proofs (`deps update --watane`): `update_ac1_moves_the_platform_pin_and_nothing_else`, `update_ac2_another_version_is_a_setup_block_and_no_write` and `pins::tests::update_ac2_the_setup_block_retry_keeps_a_hostile_folder_one_argument`, `pins::tests::update_ac3_declarations_cover_every_interface_of_the_host_wit`, `update_ac3_a_verified_old_host_wit_gives_a_declaration_diff`, `update_ac4_a_fresh_machine_still_updates_and_lists_the_new_declarations`, `update_ac5_same_version_other_digest_is_refused_and_same_digest_is_a_no_op`, `pins::tests::update_ac6_a_failed_write_leaves_the_old_lock`, `update_ac7_sync_offline_and_test_pass_after_the_update`, `update_ac2_next_syncs_the_providers_before_the_test`, `regress_s427_platform_retry_of_deps_sync_keeps_offline_and_json`.

S39 cleanup proofs: `publish::ac1_default_home_and_publish_retry_paths_are_canonical`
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

Names below identify current proofs, including the slow set. Planned scenarios
without an implementation had no test before S13; this table does not imply
they pass. Command tests keep exit status, envelope and code wiring; detailed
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
| J1 | `journey::ac1_j1_reading_list_on_real_programs` | journey: slow, needs WATANE_BIN |
| S11 | `journey_s11::ac4_s11_call_and_event_across_two_served_mods` | journey: slow, needs WATANE_BIN |

A row marked `planned: <slice>` names future proofs; the map test checks its
scenario coverage but skips proof-function existence until that slice removes the mark.

S17-1 moves `ac3_literal_fresh_counter_failure_and_fresh_state_per_file_dev_f_20` unchanged
to the slow set: it drives the full check/build/unit/contract pipeline;
`ac3_each_contract_file_starts_from_fresh_state` proves fresh state per file on
the committed recommendations component.
`ac6_bad_contract_file_names_file` uses the committed recommendations component,
so its parser/location proof needs no template build.

The successful unit pipeline also proves unchanged dependency timestamps, avoiding
a second command just to check cache reuse.

Removed command assertions and their named replacements (S13):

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

S39 recovery proofs (default suite unless marked):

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
`--fake-claude <program>` (S99). It writes the arguments it was started with,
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

### 15.4 GitHub in tests (step 6)

No dev test reaches GitHub (only app's opt-in `real-github` journeys do,
app 11). Each step-6 test makes, in its temp folder:

- `remotes/`: the bare repositories. fake-gh creates `remotes/<owner>/<name>`
  (no `.git` suffix) with `git init -q --bare -b main`.
- `gitconfig`, passed as `GIT_CONFIG_GLOBAL` (and `GIT_CONFIG_NOSYSTEM=1`):
  `user.name`, `user.email`, and `[url "file://<temp>/remotes/"]
  insteadOf = https://github.com/`. So dev's `https://github.com/alice/x`
  reaches `remotes/alice/x` through git's own rewrite: no seam in dev.
- `bin/gh`: a link to the built `fake-gh`, first on `PATH`. The real `git`
  stays on `PATH` (a link in `bin/`).

Only the `_e2e_` tests of `tests/it/share.rs` (the first push, the second
version, `new --from` then a fork) and fake-gh's own test run git and
`fake-gh` like this: each command is a process start, slow on a guarded
machine. The other step-6 tests run dev in-process (2.5) under
`share::with_runner` (feature `fake-host`): a `Runner` closure gets each
git and gh argument vector (git's folder is its `-C`) instead of a child
process and answers with a scripted exit status, stdout and stderr, or
"not found". They assert the exact command list of 10.4.1 and 10.4.2 and
the result, warnings, errors, fixes and `next` built from the answers.

Stage 10 implements the user, repository lookup and create calls below;
stage 11 implements fork and edit.

`fake-gh` (`src/bin/fake-gh.rs`) reads `FAKE_GH_ROOT` (the `remotes/`
folder) and `FAKE_GH_USER` (unset: not logged in), and answers exactly
the five calls of 10.4. Tests check what was created on `remotes/`:

| Call | Answer |
|---|---|
| `api user --jq .login` | user set: stdout `<user>\n`, exit 0; unset: stderr `To get started with GitHub CLI, please run:  gh auth login`, exit 4 |
| `api repos/<o>/<n> --jq .parent.full_name` | `<root>/<o>/<n>` exists: stdout the content of its file `fake-gh-parent` and a newline, or `null\n` without that file, exit 0; else stderr `gh: Not Found (HTTP 404)`, exit 1 |
| `api -X POST repos/<uo>/<un>/forks -f name=<n> [-f organization=<org>] -F default_branch_only=true --jq .full_name` | `<root>/<uo>/<un>` missing: stderr `gh: Not Found (HTTP 404)`, exit 1. A repository under `<root>/<user>/` whose `fake-gh-parent` is `<uo>/<un>` exists already: stdout `<user>/<its name>`, exit 0, nothing made or renamed (GitHub's one fork per account). Else `git clone -q --bare` it to `<root>/<user>/<n>` (all tags, as a GitHub fork shares them), delete every branch except its default, write `<uo>/<un>` to `fake-gh-parent`, stdout `<user>/<n>`, exit 0 |
| `repo edit <o>/<n> --default-branch <b>` | `git symbolic-ref HEAD refs/heads/<b>` in `<root>/<o>/<n>`, exit 0; no such branch: exit 1 |
| `repo create <o>/<n> --public` | creates the bare repository, stdout `https://github.com/<o>/<n>\n`, exit 0; exists: stderr `GraphQL: Name already exists on this account (createRepository)`, exit 1 |

The optional `organization=<org>` selects `<org>` instead of `<user>` for
the fork folder, existing-fork scan and printed full name. Equal to
`FAKE_GH_USER` (case-insensitively), it is refused with exit 1 and stderr
naming `organization=`. Without it, the fork uses `<user>` as before.

Anything else: stderr `fake-gh: unsupported: <args>`, exit 2.

The test environment of each step-6 command, dev's and the app tests'
`dev_run` alike: `PATH=<temp>/bin:<PATH>`, `GIT_CONFIG_GLOBAL`,
`GIT_CONFIG_NOSYSTEM=1`, `FAKE_GH_ROOT`, `FAKE_GH_USER`. The app tests
build fake-gh with `cargo build -p watane-dev --features fake-host --bin
fake-gh` beside `watane-dev`.

`fake-watane` (15.3) in step 6: an approved publish also writes
`<dir>/site/packages/<id>` (the posted bytes) and `<dir>/site/head` (the
release text and a newline), so the site folder changes with each publish
as dist's does.

The journeys (spec/TECHNICAL.md 8, 9): `app/tests/it/j3.rs::ac2_j3_github`
and `app/tests/it/j5.rs::ac2_j5_github` use the same `remotes/`, `gitconfig`
and `bin/gh`, with the real app. Alice runs `watane-dev publish --push`;
the test then serves a fresh `git clone` of `remotes/alice/watane-channel`
(branch `main`) with the static server of J3, sets that server's URL as
Alice's site URL, and Bob installs from the link. J5: Carol's `new --from`
clones `remotes/alice/reading-list` at the tag (`result.fork` set), and
Carol's `publish --push` forks it as `remotes/carol/ratings`
(`forked: true`), whose default branch `watane` holds Alice's commits and
Carol's. The raw URL itself appears only as text (`raw`,
`next`): the local server stands in for raw.githubusercontent.com.

### 15.5 The agent layer fakes (step 11)

The scripted preview tests in `tests/it/scripted_preview.rs` cover automatic
fallback, validation of the maker's script, and the real preview lifecycle.
The `s114_restart_*` preview unit tests check that shutdown waits for the
home lock after the run marker is gone.

The fakes are tested without the host, by their own clients: `fake-claude`
and `scripted-responses` as child processes that the test drives over pipes, `ScriptedResponses` by
an https client in the test that trusts `ca_pem()`. Oracles are literal
lines and bytes written in the test.

| Test | Checks | Level / oracle |
|---|---|---|
| `fake_claude::ac1_version_default_and_from_script` | `--version` prints `2.1.295 (Claude Code)` by default and the script's version when set; the script is read from the folder of the executable, not from the environment | child process; literal text |
| `fake_claude::ac2_default_script_over_pipes_dev_f_50`, `ac2_script_overrides_and_hooks` | the answer to `initialize` holds `hook_on_failure_supported: true` and `hooks_applied: true` for a request with a hook; a script with the field `false` or absent gives that; `init` defaults to the launch's tools, servers, mode and plugins, and an `init` override changes only its field | child process; literal request and lines |
| `fake_claude::ac6_raw_line_and_hex`, `ac6_ask_check_cancel_and_answers_dev_f_50`, `ac6_expect_interrupt_answers_it`, `ac1_expect_interrupt_consumes_earlier_answer`, `ac2_awaited_ask_takes_only_its_own_answer`, `ac2_answer_naming_no_ask_exits_70`, `ac3_deny_ends_the_turn_at_the_end_of_the_script`, `s100_fix5_ac5_load_rate_counts_and_interrupt`, `s100_fix11_ac1_load_rate_writes_every_entry_at_any_ratio`, `ac6_delta_chunks` | each `do` of 18.2 writes the line it names, in order: a `delta` in chunks, a `message`, `result`, `idle`, `ask` and `check` with and without `await`, `cancel`, `raw` with a `hex` that is not UTF-8 and with a duplicate top-level key | child process; literal lines |
| `fake_claude::ac6_ask_check_cancel_and_answers_dev_f_50` (`error`) | a `check` with `error: true` and with `timeout: true` writes the hook failure and nothing, as the script says | child process; literal lines |
| `fake_claude::ac3_missing_and_forbidden_arguments_exit_64_dev_f_50` | each flag of the list of 18.2 exits 64 naming it; a missing fixed argument exits 64 | child process; literal exit status and text |
| `fake_claude::s100_ac1_long_turn_entries_result_idle`, `s100_ac1_long_turn_defaults` | `long-turn {entries: 3, bytes: 16}` writes `entry 1 xxxxxxxx` to `entry 3 xxxxxxxx`, `result` success and idle; the defaults are 100 entries of 32 bytes; every line parses as `ClaudeOutput` | child process; literal texts |
| `fake_claude::s100_ac2_long_turn_interrupted_session_goes_on` | an `interrupt` after the first entry is answered, fewer than 1000 entries follow, then `result` `error_during_execution` and idle; a following `expect-user` accepts the next `user` message | child process; literal lines |
| `fake_claude::s100_ac3_reply_per_say`, `s100_ac3_reply_per_say_text_until_stdin_closes_and_interrupt` | each `user` message gets a `delta`, a `message` `you said: <it>` (or the given `text`), `result` and idle; `turns` bounds it, without it the program exits 0 when stdin closes; an `interrupt` while it waits is answered | child process; literal lines |
| `fake_claude::s100_ac4_ask_allow_goes_on`, `s100_ac4_ask_deny_ends_the_turn`, `s100_ac4_ask_deny_interrupted_then_interrupt`, `s100_ac4_interrupt_in_place_of_the_answer` | an awaited `ask`: allow logs the answer and goes on; deny writes `denied: <message>`, `result`, idle and skips to the next `expect-user`; the deny `interrupted` followed by the `interrupt` ends the turn and the interrupt is answered; an `interrupt` in place of the answer is answered and ends the turn | child process; literal lines |
| `fake_claude::s100_ac5_load_writes_ten_thousand_entries` | `load {entries: 10000}` writes 10 000 entries of 1024 bytes in order, `result` and idle, within 5 s (the time is printed) | child process; literal texts |
| `fake_claude::s100_ac6_host_permission_arguments_and_unawaited_interrupt` | `--permission-prompts=host --permission-prompt-tool=stdio` are accepted; an `interrupt` no step awaits is answered and logged, never exit 70 | child process; literal lines and log |
| `fake_claude::regress_s100_unawaited_ask_deny_during_long_turn_keeps_the_session`, `regress_s100_answer_to_no_written_request_exits_70` | a deny for an unawaited `ask` during a `long-turn` is consumed and the next `say` is answered; an answer naming no written request exits 70 | child process; literal lines |
| `fake_claude::ac5_lines_no_step_awaits_exit_70` | a line `apply_flag_settings`, `mcp_set_servers`, `set_permission_mode`, a `control_response` with `updatedPermissions` or a second `initialize` exits 70 and is logged; a `user` line, an answer and an `interrupt` (awaited or not, S100) do not | child process; literal lines |
| `fake_claude::ac6_sleep_exit_and_crash_dev_f_50`, `ac6_hang_ignores_stdin_until_killed` | `exit {code: 3}` exits 3 after flushing; `crash` ends by `SIGKILL`; `hang` writes nothing more until it is killed | child process |
| `fake_claude::ac4_log_holds_arguments_environment_and_stdin_in_order_dev_f_50` | `fake-claude.log` holds the arguments, the environment variables and each stdin line, in order | file compared with literal lines |
| `preview::unix::tests::ac7_*` (4 tests), `fake_claude::ac7_serve_passes_the_flag_to_the_host_dev_f_52` (slow) | `serve` links `<P>/claude/fake-claude` (a copy where linking fails), writes the default script once and never overwrites one that exists, and starts the host with `--fake-claude <P>/claude/fake-claude` after `--preview`; without the program, the warning `preview.fake_claude_missing` and no flag; `WATANE_FAKE_CLAUDE` set to a missing file gives the same warning | unit: temp folder, literal script and argument vector; slow: `fake-watane`'s `args.json` |
| `doctor::tests::ac7_fake_claude_field_and_warning_dev_f_52` | `doctor --json` has `fake_claude` set when found, and `null` with the warning `preview.fake_claude_missing` when not | in-process; literal JSON |
| `scripted::ac2_default_script_models_and_404_dev_f_51`, `scripted::ac4_token_and_whole_requests_dev_f_51`, `scripted::ac2_empty_scripts_return_json_errors` | the default stream, models, token checks, request recording, and JSON bodies for built-in 401, 404 and 500 errors | HTTPS client |
| `scripted::ac2_script_in_order_last_repeats`, `scripted::ac3_sse_events_each_one_write_dev_f_51`, `scripted::ac3_cut_has_no_completed`, `scripted::ac3_status_usage_limit_redirect_raw_dev_f_51`, `scripted::ac3_reset_and_stall` | sequence and repeat, the events and statuses of 18.3, redirect, reset, and stall | HTTPS client and literal responses |
| `scripted::tests::ac3_each_event_is_one_write_and_cut_ends_it` | each event write and the boundary of a cut | in-process |
| `scripted::ac4_chunked_body_is_recorded_whole`, `scripted::tests::ac4_chunk_extensions_and_split_reads_preserve_the_body` | whole request bodies across chunk framing, including a chunk with an extension and a separate body read | HTTPS client and parser input |
| `scripted::ac1_two_origins_and_one_authority_dev_f_51`, `scripted::ac7_dropping_the_server_closes_both_listeners` | certificate trust and loopback binding on both origins, and both listeners close after drop | HTTPS client and TCP connections |
| `scripted::ac5_judge_plays_dev_f_51`, `scripted::ac5_judge_key_and_repeat` | `noul` scores, slow and failed plays, redirect, raw reply, key authorization and request counts | HTTPS client and literal JSON values |
| `scripted::ac6_program_default_and_log_dev_f_51`, `scripted::ac6_program_script_file`, `scripted::ac6_program_refuses_unknown_script_fields`, `scripted::ac6_program_ends_on_sigterm` (Unix) | the startup line's exact key set, both TLS origins and logs, a supplied script, one unknown-field refusal (exit 1, empty stdout, the stderr text; the nesting is `scripted_format::tests::ac3_unknown_fields_are_refused_at_every_level`), and termination | child process |
| `scripted_host::ac1_case_3_a_scripted_turn_streams_into_the_mod_with_the_accounts_token`, `scripted_host::ac2_case_19_*`, `scripted_host::ac3_*` | the first consent notice and later streams under a saved consent, account binding and stream outcomes | real host and scripted Responses origin |

**0.2.0 fakes for futures and streams** (A4 removes the fakes of the host-stream
hub and of `https-stream`; A5 builds the new fakes in the host Harness, host 2.6,
and surfaces them in the contract file, 8.1). They replace the fakes
of the host-stream hub and of `https-stream` that the rows above and 18.3
test through `scripted_host::*`:
- a fake function may return a future or a stream, written
  `{"future": ...}` or `{"stream": [...]}`; both are finite, so a test never
  waits for an item that nothing will send;
- a `wasi:http` body arrives in parts, and `"read-error":true` makes the
  read after the last part fail (D-AF4: the Harness fake of `wasi:http/client`);
- no host-stream fake remains: `stream-sink`, `stream-producer` and the
  `streams` fake of the hub have nothing left to feed.

A5 proves the generic forms: a unit test of 8.2 (a step with an `async func`, a
`{"future": ...}` and a `{"stream": [...]}` of three items passes; a changed
item fails it). S449 proves the HTTP fake with a contract test of a mod whose
`wasi:http/client` fake has body `["ab", "cd"]` and `"read-error":true`:
the exact bytes, then the fake's error.

> A5 built generic future and stream fakes. S449 adds the `wasi:http` fake and
> its contract test. The `scripted_host::*` tests keep 0.1.0 compatibility
> coverage.

Other tests that need the host or app are in their own suites (host 19,
app 19) and in agentic-harness TECHNICAL 17 B, D and E.

## 16. Build plan

- S4 (dev): the counter template includes `tests/counter.json`; `test` runs
  check, build, Wasmtime unit tests and contracts through the host Harness.
  `serve` runs that whole pipeline before touching a preview. S11 links
  the file's fakes through Harness and runs `Target::Deliver` through
  `Harness::deliver`. `test.uncovered` reads the exports from `logic.wasm` in dev.
  S8 completes DEV-S-10 outside reads and DEV-S-12 reproducible bytes; both release and unit builds scan compiler dependency files.

| Stage | Build | Needs | Fake until it exists | Done when |
|---|---|---|---|---|
| 0 | crate, `cli`, `outcome`, `env`, text and JSON output, exit statuses | — | — | S-32 for `check` outside a mod: `usage.not_a_mod`, status 2 |
| 1 | `template`, `new`, `check` (5.1 to 5.3) | pkg stages 2 and 3: `Slug`, `Mod::read`, `Violation`, `Grant`, `World` | without pkg: a local slug regex and dev's own rules; the `mod.invalid` path is a test `#[ignore = "needs watane-pkg"]` | S-1, 2, 3, 5, 6, 7, 8; the template passes `Mod::read`. S1 ships the page-only cut: `.gitignore`, `AGENTS.md`, `CLAUDE.md`, `mod.toml`, `wit/world.wit`, `ui/index.html`, `ui/app.js`; no logic, host WIT or tests; `new.next` is `Edit ui/, then run: watane-dev serve --json` |
| 2 | `allowlist`, `scripts/vendor.sh`, `toolchain`, `builder` | host: `HOST_WIT`; pkg stage 4: `check_component` | `HOST_WIT` as a local const copied from `spec/TECHNICAL.md` section 4, marked for removal; `check_component` behind one fn, with an ignored test | S-9 to 13; the template builds |
| 3 | `unit`, `test` pipeline, check stage 6, template contract file | — | — | S4-2: S-14 to 16, S-20 check; S-4 with `contract: null` |
| 4 | `contract`, `json_eq` | host stage 5: `Harness` | `run_steps` tested with closures; integration tests ignored | S-17 to 20; S-4 complete |
| 5 | `preview`, `api`, `doctor`, `fake-watane` | host stage 6: the program, `Ready`, `RunInfo`, `/api/status`, `/api/install` | `fake-watane` | S-21 to 24 on the real `watane`; J1 passes |
| 6 (step 2) | `deps`, `add`, provider traversal in `serve`; `install` checks app status first, tests providers and requests home install | pkg stage 6: `add_provider`; app running for J2 | `fake-watane` | S-25 to 29 |
| 7 (step 3) | `publish`: local-provider refusal, app status, tests, pack, consent POST, result | pkg stage 5: `pack`; app: `/api/publish` | `fake-watane` | S-30, 31 implemented; dev's part of J3 |
| 8 (step 4) | `search`: app status, POST, result, `next` (section 10) | app: `/api/search` (app 8.2) | `fake-watane` answers `/api/search` from `fake.json`, with an empty default | S-33, 34 implemented; dev stage 8 complete |
| 9 (step 5) | `build_on`: 10.1 to 10.3, `release_providers`, 9.2 released providers, `publish.provider_unlisted`, the `missing_providers` fix of 9.6; template `AGENTS.md` lines for `new --from`, `add --release` and source as data | app: `/api/fetch` (app 8.3); host stage 9 (the preview rule) | `fake-watane` answers `/api/fetch` from packages named in `fake.json` | S-35 to S-40 pass; dev's part of J5 |
| 10 (step 6) | `share`: 10.4.1 `publish --push`; the codes and result of 2.2, 2.4; `fake-gh`; the fake-watane site files (15.4); template `AGENTS.md` lines for `publish --push` and asking the person for `gh auth login` | pkg stage 8 (`repository`); the maker's git and gh | `fake-gh`, local bare remotes (15.4) | S-41 to S-46 pass; with the app, J3 on a local remote (`ac2_j3_github`) |
| 11 (step 6) | `share`: 10.4.2, the fork of `new --from`; `fork` in its result; the GitHub fork of 10.4.1 step 3 and `publish.fork_unavailable` | stage 10 | as stage 10 | S-47 to S-51 pass; J5 on a local remote (`ac2_j5_github`) |
| 12 (step 9) | collect fakes and answers in contract tests (8.1); template `AGENTS.md` lines: an own-interface function with a `list` result is a collect, and how to fake it and answer one | host stage 10: collect fakes in `Harness` | none; the stage waits for host | S-52 passes; dev's part of J9 |
| 13 (step 10) | the `watane:host/manage` fake key and the `manages` step field (8.1), with `manages` in the step failure report as `emits` is; the template `AGENTS.md` lines of section 9 for a manager; `check` copies the new `HOST_WIT` (4.1, 5.1) | host stage 11: manage fakes and `Outcome.manages` in `Harness` | none; the stage waits for host | S-53 passes; dev's part of J10 |
| 14 (step 11, stage B) | the feature `fake-claude` and its manifest (1.1); `src/bin/fake-claude.rs` (18.2); the preview part of 18.4: `serve` steps of 9.3, the warning and the `doctor` field of 2.2 and 9.1 | host A2: `claude-code` start, the control protocol (host 19.3), `--fake-claude` (host 19.9); pkg stage 12 (grants) | none; the stage waits for host | DEV-S-54 to DEV-S-57 and DEV-S-64 pass; agentic-harness stage B uses it |
| 15 (step 11, stage D, built in S111) | `src/scripted.rs` (18.3): the Responses routes, usage limits, errors, tool calls, models; the test authority; the program `scripted-responses` | host A4: `https-stream`, the account `openai` (host 19.4), debug-only test routing (host 19.9) | real debug host with `set_test_net` for `scripted_host`; HTTP clients exercise the fake directly | DEV-S-58 to DEV-S-61 and DEV-S-65; agentic-harness stage D uses it |
| 16 (step 11, stage E) | the judge origin of `scripted.rs` and of the program (18.3) | host A5: the account `judge` (host 19.4); stage 15 | none; the stage waits for host | DEV-S-62 and DEV-S-63 pass; agentic-harness stage E uses it |

## 17. Questions for spec/

Each has a proposed answer, which this specification uses.

1. **"Run the tests of the logic part" would run mod code natively.** That
   breaks the Builder boundary (spec §6). Proposal: unit tests run as Wasm
   in Wasmtime with no capabilities; add this to the §6 Builder row.
2. **"No build script"** cannot hold for allowlisted crates (`wit-bindgen`
   has a `build.rs`; its macro is a procedural macro). Proposal: no build
   script or procedural macro in the mod; allowlisted crates are reviewed
   and pinned.
3. **The allowlist** (spec §9, step 1): a vendored directory source that
   ships with `watane-dev`, pinned by a compiled-in `Cargo.lock`; the first
   set is `wit-bindgen`, `serde`, `serde_json`.
4. **The form of a contract test file** (spec §9, step 1): JSON, 8.1.
5. **A local provider has no location.** pkg's `deps.json` maps a slug to a
   publisher or `null`; `serve` and `install` must still build the local
   provider. Proposal: dev keeps the folder in its own `.watane-dev.json`,
   outside every package.
6. **The preview token is only in the ready line**, but a second `serve`
   must reuse the running preview. Resolved: dev keeps the ready line in
   its cache with mode 0600. The preview holds no participant data (W5), so
   this is within spec §6 "not protected: another program of the same user".
7. **F-PUB-4 "where the maker agrees"**: proposal: `publish` includes the
   source unless `--no-source`; the consent view shows it, and the
   confirmation is the agreement.
8. **Where journey tests live** (spec §9): J1 in `dev/tests/`, driving the
   real programs (app proposes the same).
9. **Wasmtime in dev**: spec §2 lists `dev` → `pkg`, `host` only. dev uses
   the `wasmtime` crate directly for unit tests. Proposal: a library, not a
   subsystem, so allowed; the same version as `host`.
10. **One fact in one place for mod authors**: the `watane.js` API and the
    value encoding belong to `host`, but the agent reads them in the
    template's `AGENTS.md`. Proposal: `host` exports a `GUIDE` text that the
    template embeds; until then the template points to host's table and a
    J1 test catches drift.
11. **Contract fakes are constant** (host `Fakes`): a fake cannot fail or
    answer by argument. Proposal: enough for step 1; revisit when a maker
    needs it.

12. **Pending dependency edits after `add`** (S11-3, dev): pkg rejects an
    unused provider until the agent pastes its import or subscription line.
    Traverse `Deps::read` before validating worlds, and check the proposed
    cycle before reading the provider as a `Mod`. This preserves the fixed
    pkg interface and reports DEV-S-26 without modifying either folder.
13. **The fork of `new --from`** (S40, step 6): the sketch ran
    `gh repo fork` in `new --from`. Resolved with the human: `new --from`
    only clones and checks (10.4.2), so nothing unverified reaches GitHub;
    the GitHub fork is made at the derived mod's first `publish --push`
    (the forks API, not `gh repo fork`, which renames an existing fork),
    on a branch `watane` that becomes the fork's default (no push meets
    the fork's `main`), with a new repository and joined history as the
    fallback (one fork per account, an upstream gone or not on GitHub).
    Tags are ReleaseRefs, because a fork shares its upstream's tags.
14. **The distribution must pack the fakes** (step 11): a maker's preview
    needs `fake-claude`, found beside `watane-dev` (9.1), so the release of
    `watane-dev` must hold it, and `scripted-responses` for tests of makers.
    `install/` builds and packs the release; dev does not edit it. Proposal:
    its build uses `--no-default-features --features fake-claude` (1.1) and
    packs both programs beside `watane-dev`. Until then `serve` warns
    `preview.fake_claude_missing`.
15. **Scripted OpenAI in development previews** (decided, S114, option a):
    `serve` starts the S111 `scripted-responses` program through the host's
    separate preview setting (host 19.9). Release hosts and the app's real
    home have no access to the setting. Tests can still spawn the standalone
    program and use the debug-only test routing hook. Subsystems do not link `watane-dev`.
16. **How the host trusts the fake** (step 11): `https-stream` connects to
    `api.openai.com` and to the judge's origin over TLS, and a preview must
    run `fake-claude` in place of `claude`. Decided in host 19.9: the host's
    debug-only `Host::set_test_net` hook (never in a release) maps the
    two names to the addresses of `scripted-responses` and trusts its
    `ca_pem`; `Host::set_fake_claude` (`--fake-claude`) names the preview's
    program. dev holds no seam in the host's production path (14).
17. **The judge's wire shape** (step 11): the checked provider uses TypeSafe
    System One (agentic-harness TECHNICAL 10). The fake answers with a `noul`
    score for each scripted question in `answers`; the provider applies its
    thresholds to those scores (18.3).
18. **The fake's hook failure line** (step 11): the line that `claude`
    writes when a hook callback fails is not in any watane document. 18.2
    names the line `fake-claude` writes; a probe of stage B against the real
    `claude` confirms or corrects it.

## 18. The agent layer fakes (step 11)

For stage F profile questions, `watane-dev serve` accepts
`--profile-manager-answer`, `--profile-access-answer`, and
`--profile-change-answer`, each `allow` or `deny`. They become preview-only
host answers to `agent-access.ask` for the corresponding consent kind. With no
flag, that kind refuses immediately. These answers are for local previews;
a home host always uses its app's consent window.

What a maker's preview and the tests of the agent layer use in place of the
real `claude`, the real OpenAI endpoint and a real judge. The fakes follow
the rules of host 19, which owns the real behaviour (agentic-harness
TECHNICAL 4.4, 4.5, 5, 12, 15, 16); this section says only what each fake
speaks and records.

> 0.2.0: built in A4. Both programs stay; what they feed changes. The
> stream hub (`stream-sink`, `stream-producer`) and `https-stream` are
> 0.1.0 only after A4 (S434 1.1); a 0.2.0 mod reaches `scripted-responses`
> through `accounts.send` or `wasi:http@0.3` and reads the answer as a body
> in parts. `scripted-responses` already sends each event as its own write
> (18.3), so the fake needs no change. The Harness fakes (15.5, 8.1) cover
> futures, streams, a body in parts and a failed read. References to
> `https-stream` below describe 0.1.0 compatibility.

### 18.1 Build

Both fakes are built by the feature `fake-claude`, on by default. Unlike
`fake-host`, the feature stays in the distribution build (1.1): the
programs `fake-claude` and `scripted-responses` ship with `watane-dev`,
because a maker's preview starts `fake-claude` (18.4, F-MAKE-4). They hold
no credential: `fake-claude` opens no socket, and `scripted-responses` only
`127.0.0.1` (DEV-F-5). `fake-claude` uses the `claude-codes` types for its
lines (agentic-harness TECHNICAL 13), so that it and the host read one
shape: the program builds each line as a `serde_json` value, and its tests
parse every line with the crate's `ClaudeOutput` (S99), so a shape the
crate does not read fails there. The `install/` subsystem packs them (question 14).

### 18.2 `fake-claude`

A program that the host starts where it would start `claude` (host 19.3).
The host reaches it through `AccountSource::claude_binary()` (host 19.4),
which a test or a preview points at this file.

**Script.** The host starts `claude` with a fixed environment (host 19.3: no
variable of the test passes), so the script is a file `fake-claude.json` in
the same folder as the executable: a test copies or links the program into a
folder of its own with its script. `fake-claude --version` prints
`<version> (Claude Code)` where `version` is the script's, default
`2.1.295`, the minimum that the host accepts. The script is
`{"version": string?, "initialize": {...}?, "init": {...}?, "steps": [step]}`.

**Arguments.** The program reads the arguments the host gives. If one is a
flag that the host never passes (`--safe-mode`, `--bare`, `--plugin-url`,
`--worktree`, `--bg`, `--cloud`, `--remote-control`, `--chrome`, `--ide`,
`--file`, `--betas`, or a permission mode `auto` or a bypass mode), or if a
fixed argument is missing (`-p`, `--input-format=stream-json`,
`--output-format=stream-json`, `--verbose`, `--restricted`,
`--strict-mcp-config`, `--system-prompt-snapshot=off`, `--setting-sources=`,
a `--settings=`), or if
`--permission-mode=` is not one of `claude`'s names (`default`, `acceptEdits`,
`plan`, `dontAsk`; the host translates its own, 19.3), it
exits with status 64 and names the argument on standard error. It writes
everything it receives to `fake-claude.log` beside the script: one JSON line
for the arguments, for each variable of its environment, and for each line
read from standard input, in order, so a test checks what the host wrote and
that it wrote nothing else. The lines are `{"args":[...]}`, `{"env":{"NAME":"value"}}`, `{"stdin":"<line>"}`, and
`{"error":"<why>"}` before an exit of 64 or 70. The program finds its script and log by
the path it was started with (`argv[0]`), so a link keeps them beside the link.

**Protocol.** It speaks stream-json on standard input and output, and the
control protocol, as `claude` does:

1. It reads the host's `initialize` control request and answers it with the
   script's `initialize` fields. The default answers
   `hook_on_failure_supported: true` and, when the request holds a hook,
   `hooks_applied: true`; the script may say `false`, or leave the field
   out, so that a test shows `mismatch`.
2. It writes the `system/init` line. By default it holds what the launch
   arguments say (tools, MCP servers, agents, permission mode, plugins), so
   the host accepts it; the script's `init` overrides any field (an extra
   plugin, tool or server), so that a test shows `mismatch {field}`.
3. It runs the steps in order.

**Steps** (each an object with one key `do`):

| `do` | Effect |
|---|---|
| `expect-user` | wait for a `user` message from the host; fail (exit 70, the log names the difference) if its text does not hold `contains`, or if the line is anything else |
| `delta` | write `text` as stream events (`stream_event` lines), in pieces of `chunk` bytes (default all at once) |
| `message` | write a finished `assistant` message with `text`, `tool_use` blocks, or both |
| `result` | write the `result` line of a turn, `subtype` and `usage` as given |
| `idle` | write the line by which `claude` reports itself idle (a turn is over then, not at the first `result`; agentic-harness TECHNICAL 4.5 step 6) |
| `ask` | write a `can_use_tool` control request with `tool`, `input` and `tool_use_id` (default: a counter), then, with `await: true`, wait for the host's `control_response` and log it |
| `check` | write a `hook_callback` (PreToolUse) control request, with `await: true` as above; `error: true` writes the line `{"type":"system","subtype":"hook_response","hook_event":"PreToolUse","outcome":"error","tool_use_id":<the check's>}` (the host passes it on unchanged, agentic-harness TECHNICAL 4.5; question 18), `timeout: true` writes nothing more for it and lets the hook's time run out |
| `cancel` | write a `control_cancel_request` for the `ask` or `check` with that `tool_use_id` |
| `raw` | write `line` as given, or `hex` as raw bytes, followed by a newline; for a line that is not UTF-8, a duplicate top-level key, or a line that names a watane item type (agentic-harness TECHNICAL 4.5 step 4; what the host does with such lines is an open question of host 18) |
| `expect-interrupt` | wait for an `interrupt` control request and answer it |
| `sleep` | wait `ms` |
| `exit` | exit with `code` (default 0) after flushing |
| `crash` | kill itself with `SIGKILL`, with nothing flushed |
| `hang` | stop reading and writing, until the host kills it |
| `long-turn` | (S100) a turn of `entries` `assistant` messages (default 100), one every `every-ms` (default 0), each with the text `entry <i> ` (from 1) padded with `x` to `bytes` bytes (default 32); then `result` and `idle`. An `interrupt` that arrives during it is answered, the rest is not written, and the turn ends with a `result` of subtype `error_during_execution` and `idle`. A `user` message that arrives during it is kept for the next step |
| `load` | (S100) the load mode for the stage B budgets (agentic-harness TECHNICAL 17, row B; host 15): without `rate`, `long-turn` with `every-ms` 0 and `bytes` 1024 by default, written in bursts of 64 lines per flush. With `rate: {deltas: 50, entries: 5, bytes: 4096, seconds: N}` (review r1 of S100): for `seconds` (default 10), each second 50 `stream_event` text deltas and 5 finished `assistant` entries of `bytes` text each, spread evenly, whatever the ratio (either count may be 0); an `interrupt` ends it as it ends `long-turn`; then `result` and `idle` |
| `reply-per-say` | (S100) for each `user` message, up to `turns` (default: until standard input closes): write a `delta` and a `message` with the text `<text><what was said>` (`text` default `you said: `), a `result` and `idle`. An `interrupt` while it waits is answered |

`ask` with `await: true` resumes on the answer (S100): an allow goes on with the
next step; a deny writes a `message` `denied: <message>`, a `result` and `idle`,
and skips the steps up to the next `expect-user` or `reply-per-say` (the turn
ended). An `interrupt` that arrives in its place is answered and ends the turn
the same way (`result` `error_during_execution` and `idle`). A deny ends the turn also at the
end of the script: the steps up to the next `expect-user` or `reply-per-say`, or to the end, are
skipped (review r1 of S100). An awaited `ask` or `check` takes only the `control_response`
whose `request_id` is its own; every wait (`expect-user`, `expect-interrupt`, an awaited ask
or check) first consumes and logs a `control_response` to an earlier ask or check the fake
wrote. An `interrupt` that no step awaits is answered and logged, never an
exit 70: the host writes one whenever the consumer asks (host 19.3 step 5); so is a `control_response` to an `ask` or `check` the fake wrote that no step awaits (the deny of host 19.3 step 5), which is logged and consumed, while one whose `request_id` names none exits 70. The
program accepts `--permission-prompts=host` with `--permission-prompt-tool=stdio`
(a launch with `ask: true`) as it accepts `--permission-prompts=none`.

When the host writes a line that no step awaits and that is not one of the
writes of host 19.3 (a `user` message, a `control_response`, a hook answer,
an `interrupt`), the fake exits 70 and logs the line, so a test proves that
the host never writes `apply_flag_settings`, `mcp_set_servers`,
`set_permission_mode`, `updatedPermissions` or a second `initialize`.
It never contacts a model, reads no account file, and needs no sign-in.

### 18.3 `ScriptedResponses` and its judge origin

An https server for tests, in `src/scripted.rs`, also run as the program
`scripted-responses` (below). It binds `127.0.0.1` on a free port for each
of its two origins and serves two fixed names: `api.openai.com` for the
Responses origin and `judge.test` for the judge origin, each with a
certificate made by a test authority created for the run. The authority's
certificate is `ca_pem()`; nothing installs it in the system. A test gives
the host these as `TestNet { routes: [("api.openai.com", responses_addr),
("judge.test", judge_addr)], root_pem: ca_pem }` (host 19.9), so the host
connects to the fake while every check of the account binding (host 19.4)
runs on the URL as written: `https://api.openai.com/v1/responses` and
`judge_origin()`, which is `https://judge.test`, whatever the port.

```rust
pub struct ScriptedResponses { /* origins, scripts, recorded requests */ }
impl ScriptedResponses {
    pub fn start() -> std::io::Result<ScriptedResponses>;   // one Responses origin, one judge origin
    pub fn responses_addr(&self) -> std::net::SocketAddr;
    pub fn judge_addr(&self) -> std::net::SocketAddr;
    pub fn judge_origin(&self) -> String;                   // always `https://judge.test`: the origin a test enters as the judge's
    pub fn ca_pem(&self) -> String;
    pub fn expect_token(&self, token: &str);                // the bearer token a request must carry
    pub fn script(&self, replies: Vec<Reply>);              // consumed in order; the last repeats
    pub fn models(&self, slugs: &[&str]);                   // the answer of GET /v1/models
    pub fn requests(&self) -> Vec<Recorded>;                // Responses origin, in arrival order
    pub fn judge(&self) -> &Judge;
    pub fn log_to(&self, dir: &std::path::Path);           // from now on, each request also as a file (`--log` below)
}
pub struct Recorded { pub method: String, pub path: String, pub headers: Vec<(String, String)>, pub body: Vec<u8> }
pub enum Reply {
    Sse(Vec<SseEvent>),                    // status 200, `text/event-stream`, each event as given
    Status { code: u16, body: String },    // any status, e.g. 500, 503, 429 with a body
    UsageLimit { resets_in_s: u64 },       // 429 with the body of a usage limit (`usage_limit_reached`)
    Redirect(String),                      // 307 with `Location`
    Reset,                                 // close the connection before the first byte
    Stall,                                 // send nothing and keep the connection (an `idle-timeout`)
    Raw { status: u16, headers: Vec<(String, String)>, body: Vec<u8> },
}
pub enum SseEvent {
    Delta(String),                         // `response.output_text.delta`
    ToolCalls(usize),                      // that many `function_call` items, parallel, with call ids
    Completed { input_tokens: u64, output_tokens: u64 },   // `response.completed`, with usage
    Failed { code: String },               // `response.failed`; `usage_limit_reached` is one code
    Raw(String),                           // any line, for a malformed or unknown event
    Cut,                                   // end the body with no `response.completed`
}
pub struct Judge { /* ... */ }
impl Judge {
    pub fn script(&self, plays: Vec<Play>);                // consumed in order; the last repeats
    pub fn expect_key(&self, key: &str);                   // the bearer key a request must carry
    pub fn count(&self) -> usize;                          // every request received, whatever the play
    pub fn requests(&self) -> Vec<Recorded>;
}
pub enum Play {
    Answers(Vec<(String, f64)>),   // question name and noul score
    Down,                       // read the request, then reset the connection
    Slow { ms: u64, then: Box<Play> },
    Unreadable,                 // status 200, a body that is not JSON
    Redirect(String),           // 307 with `Location`
    Raw { status: u16, headers: Vec<(String, String)>, body: Vec<u8> },
}
```

**The program `scripted-responses`** (the form that other subsystems use;
no watane subsystem links the crate, spec §2). Arguments: `[--script
<file>] [--log <dir>]`. It starts both origins, prints one line on standard
output, `{"scripted":1,"responses_addr":"127.0.0.1:<port>","judge_addr":"127.0.0.1:<port>","judge_origin":"https://judge.test","ca_pem":"<PEM>"}`,
and serves until it is killed (SIGTERM). `--script` is a JSON file
`{"token": string?, "models": [string]?, "replies": [Reply]?, "judge_key": string?, "plays": [Play]?}`
whose `Reply`, `SseEvent` and `Play` values are the serde forms of the types
above (externally tagged, kebab-case names; the default script is one `Sse`
with `Delta("ok")` and `Completed`, and one `Answers` with zero scores for
`unsafe` and `off_task`). The judge fake answers in TypeSafe System One's
wire shape: `{"model":"jev-1.14.0","answers":{"<question>":{"type":"noul","noul":<score>}},"usage":{}}`.
`Answers` also accepts scores outside 0 to 1 to script an unreadable judge
response. Repeated question names keep the last score in the answer map.
A malformed `plays` entry is reported as a scripted Responses file
read error, since both origins share one script file.
The program and
preview validation use the same `scripted_format::Script` type and refuse unknown fields in the script and its nested objects; a key such as a comment is refused too (since S119). With `--log`, it
writes each request it receives as `<dir>/responses/<n>.json` or
`<dir>/judge/<n>.json` (`n` from 1: `{"method","path","headers","body_b64"}`),
so a test reads `requests()` and `count()` as the files of the folder.
The standalone program always starts both origins. A development preview binds
its judge account only when the script contains at least one play (18.4).
The ready line's `judge_origin` is the watane-side proof of the judge
binding. The checked provider's own page and end-to-end check are specified
and tested in agentic-harness.

**Shapes** (those of OpenAI's Responses API; a test reads them as literals).
Every response closes its connection (`connection: close`); the body of an
`Sse` is read to the close. `Reply` and `Play` serialize externally tagged
with kebab-case variant names and the field names as written above, e.g.
`{"usage-limit":{"resets_in_s":60}}`, `{"sse":[{"delta":"a"},"cut"]}`,
`"reset"`, `{"slow":{"ms":5,"then":"down"}}`.

- `GET /v1/models`: `{"object":"list","data":[{"id":"<slug>","object":"model","created":0,"owned_by":"openai"}, ...]}`.
- `Delta(t)`: `{"type":"response.output_text.delta","item_id":"msg_1","output_index":0,"content_index":0,"delta":t}`.
- `ToolCalls(n)`: n events in one write, each `{"type":"response.output_item.done","output_index":i,"item":{"type":"function_call","id":"fc_<k>","call_id":"call_<k>","name":"tool","arguments":"{}","status":"completed"}}`; `k` counts from 1 over the life of the server, so every call id is distinct.
- `Completed{i,o}`: `{"type":"response.completed","response":{"id":"resp_1","object":"response","status":"completed","usage":{"input_tokens":i,"output_tokens":o,"total_tokens":i+o}}}`.
- `Failed{code}`: `{"type":"response.failed","response":{"id":"resp_1","object":"response","status":"failed","error":{"code":code,"message":code}}}`.
- `Raw(line)`: the text as given, nothing added (the test writes its own `\n\n`). `Cut` ends the body there; later events are not sent.
- `UsageLimit{resets_in_s}`: 429, `{"error":{"type":"usage_limit_reached","code":"usage_limit_reached","message":"The usage limit has been reached","plan_type":"plus","resets_in_seconds":<resets_in_s>}}`.
- `Status{code,body}`: that status with `body` and `content-type: application/json`. `Raw{..}`: the status line, the headers and the body exactly as given (no length added: the close ends the body).
- A judge body has `model`, `answers` with one `{"type":"noul","noul":<score>}` per question, and `usage`. Clients read fields by name.
- The 401 of a wrong token or key, the 404 of an unknown route, and the 500 of an empty script use `application/json` with `{"error":{"message":"<text>"}}`.
- The log of `--log` is `{"method","path","headers":[["name","value"],...],"body_b64"}` in the order received, written when the request is recorded.

**Responses origin.** It answers `POST /v1/responses` with the next `Reply`
(a text event stream for `Sse`) and `GET /v1/models` with the slugs of
`models`; any other method or path is 404 and recorded. A request without
`Authorization: Bearer <token>` equal to `expect_token` (when set) is
answered 401. It records every request whole, so a test checks each body: a
body that is not one JSON object, one that exceeds 1 MiB, an `input` whose
prefix changes between requests (agentic-harness TECHNICAL 16, case 2),
the headers the host added and those a mod may not set (host 19.4). An
event is sent as `data: <json>` followed by a blank line, one write each,
so a test can cut after any event (`Cut`) or stop mid-stream (`Stall`).
`ToolCalls(n)` makes parallel calls for the loop's limits of 16 jobs and
8 per session (agentic-harness TECHNICAL 16, case 39).

**Judge origin.** A second origin, so that the host's account binding by
origin (host 19.4) is tested against a different one than OpenAI's. It
counts every request it receives, whether it answers, resets or redirects:
`count()` equals the number of requests that reached the server, so a test
proves that a refused request sent nothing (`count()` stays 0: not-owner,
a wrong method, another origin, a redirect target). `Down` reads a request
and resets; `Slow` waits `ms` before its `then`; `Unreadable` answers
status 200 with a body that is not JSON; `Redirect` answers 307; a test points it at the other origin of the same
server (or at the judge's own), whose `requests()` or `count()` show that
the host followed none. `Answers` returns the TypeSafe System One body of
section 18.3 (question 17).
It checks `expect_key` as the Responses origin checks its token, answers a
wrong or missing key 401, and records the request, so a test sees that the
key was added by the host and that the request holds no key of its own.

**Use with a host** (the example is `tests/it/scripted_host.rs`, host 19.9). `Host::open` of a
temp home with `Mode::Home { app: Some(<a Confirm whose accounts() is a fake AccountSource>) }`,
`Host::set_test_net(TestNet { routes: [("api.openai.com", responses_addr), ("judge.test",
judge_addr)], root_pem: ca_pem })`, `expect_token` set to the fake's token, and host's fixture
`https` installed. A mod's `https-stream.start` of `POST https://api.openai.com/v1/responses` with
`account: "openai"` then reaches the fake with `Authorization: Bearer <token>`; every refused
request leaves `requests()` and `judge().count()` at 0. The crate's `[dev-dependencies]` enable
`watane-host` in a debug profile and `tokio` (`rt`, for the async `Host::install`).

### 18.4 In a preview (W5, F-MAKE-4)

Dev records the three profile answers beside the preview. Reuse requires an
exact match of each answer, including `none`; a changed answer restarts the
preview while keeping its home. Before a restart, dev removes the old answer
record, so a failed start cannot leave it as a reuse signal. Two concurrent
`serve` runs on one preview folder can still race over the record.

A preview refuses the Claude Code grants and the participant's accounts
(W5; host 19), so a mod that uses Claude Code in a preview would stop at
once. The maker tools offer the fake `claude` instead:

- `serve` links `fake-claude` into `<P>/claude/` and starts the preview with
  `--fake-claude <P>/claude/fake-claude` (9.3 step 2 and 3; host 19.9). The
  maker's script is `<P>/claude/fake-claude.json`; if it is absent, `serve`
  writes the default `{"steps":[{"do":"expect-user"},{"do":"delta","text":"This is the fake claude."},{"do":"message","text":"This is the fake claude."},{"do":"result"},{"do":"idle"}]}`.
  The maker edits it like a contract test file; the fake reads it at each
  start, so an edit applies to the next session without a new `serve`.
- If `fake-claude` is not found (9.1), `serve` and `doctor` give the warning
  `preview.fake_claude_missing` (2.2), and a start of Claude Code in that
  preview ends `no-binary` (host 19.9).
- On Linux and macOS with a development host, `watane-dev serve [--script <file>]`
  enables scripted Responses when a served mod declares `http.hosts` with
  `api.openai.com`, or when a script is supplied. `--script` takes a path
  relative to the invoking directory and conflicts with `--stop`. Without it,
  `serve` looks for `scripted-responses.json` in the root mod folder. With no
  file the program uses its built-in reply (18.3). The format is the
  standalone program's JSON from 18.3. Its optional `token` is a fixture
  value and defaults on the preview side to `watane-preview`.
- A nonempty `plays` list enables the preview judge account at the program's
  `https://judge.test` origin (host 19.9). The script's `judge_key` is a fixture
  key. It defaults to `watane-preview-judge`. A test build of the provider lists
  `judge.test` in `[http].hosts` and uses the same origin for its judge requests
  and settings page. The app shows the origin entered for that test build when
  it is installed in a participant home under the usual app account rules.
  The host reports the entered origin as `judge_origin` in its ready line, and
  dev includes it in the `serve --json` result, including on reuse. These
  results carry only the origin. If none of the served mods has a granted
  HTTP entry for the judge host, `serve` gives `preview.judge_grant_missing`
  and tells the maker to add the host to `[http].hosts` in the judge client's
  `mod.toml`, import `watane:host/accounts@0.2.0` (or `watane:host/https-stream@0.1.0` for a 0.1.0 mod) in `wit/world.wit`, and rerun
  `serve` with its original options. A script without plays, including one with only
  `judge_key` or an empty `plays` list, leaves the judge account unavailable
  and omits `judge_origin`. Dev passes the same arguments and snapshot in either
  case. When a provider other than System One expects its judge API's own response
  format, use `raw` plays with that format (18.3).
- Dev finds `scripted-responses` beside `watane-dev`, on PATH, or via the
  override `WATANE_SCRIPTED_RESPONSES` (checked first). Dev passes the host
  a private, temporary snapshot of the script and removes it after startup
  (host 19.9). Dev validates a supplied script against the 18.3 format
  before testing the mod. A missing program or a host that rejects the
  setting gives `preview.scripted_openai_missing` and starts or reuses
  an ordinary preview when no script was supplied. A host refusal is remembered
  for a hash of the selected program path and the supplied script's bytes
  and for the live preview port, preserving
  the API and MCP connection on the next serve without a script. A scripted
  refusal's marker keeps the host's cause verbatim after its first line, written in the same step as
  the marker (the first line alone is compared), and the reuse warning's message ends in `: <cause>`; a marker without a cause still reads. With a supplied script,
  invalid input or unavailable scripted preview support fails with
  `env.preview_start` and names the maker's file.
  An unchanged script reuses a live preview. Changing the script or enabling
  or disabling scripted Responses restarts the preview and keeps its data.
  Released tools lack the scripted server until the distribution packs it (question 14).
- Contract tests (8) do not use the fakes: a contract test fakes the host's
  interfaces by key (8.1), and the agent layer's calls are tested with the
  kernel's own tests.

The fake's replies are scripts, never the output of a model, so a preview
shows how a mod handles a stream, not what an agent would say.

> The preview host supports both interface versions. A 0.2.0 mod sends
> account requests through `accounts.send`; an ordinary granted host uses
> `wasi:http@0.3`. `fake-claude` is started as today.
