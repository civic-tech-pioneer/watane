# dev make: functional specification

What the make capability of `dev` does: it makes a mod from the template, checks it, builds it
and runs its unit and contract tests, all on the maker's device with no network. It offers the
other capabilities the test pipeline that each of their commands runs first.
Ids keep their `DEV-F-<n>` and `DEV-S-<n>` form, unchanged by the split; requirements that span capabilities are in
[the index](../FUNCTIONAL.md). Each `Traces:` line cites ids of `spec/FUNCTIONAL.md`.

## Terms

None beyond those of the index and `spec/FUNCTIONAL.md`.

## Requirements

### 2.1 Create (serves V3)

- **DEV-F-6** When the maker runs `new <slug>`, dev must create a mod folder from the template: a page, a logic part, a WIT world with an interface of async calls, unit tests, a contract test and a guide for the coding agent. The world imports `watane:host@0.2.0`; an async mod may add an event or collect outlet in the error-bearing form. Traces: F-MAKE-1, J1.
- **DEV-F-7** If the slug is not valid, or the target folder exists, then dev must create nothing and name the cause. Traces: F-MAKE-5.
- **DEV-F-8** The template mod must pass `test` with no change. Traces: F-MAKE-1, F-MAKE-2.

### 2.2 Check (serves V3, V5)

- **DEV-F-9** When the maker runs `check`, dev must check the mod folder against the rules of `pkg` and the constraints of the builder, and report each violation. Traces: F-MAKE-2.
- **DEV-F-10** When a check passes, dev must report the grants that the mod asks for, its exports, its imports and its events. Traces: F-MAKE-2, F-INST-1.
- **DEV-F-11** If the logic part has a build script, a procedural macro, a cargo configuration, a toolchain file, a symbolic link, or a dependency outside the allowlist, then dev must refuse the mod and name the item. Traces: F-MAKE-2, F-RUN-2.

The file `wit/deps/watane-host/host.wit` is managed by watane-dev: `check`, `test`, `serve`, `install` and `publish` rewrite it to match the running watane-dev, so commit the new copy when it changes.

### 2.3 Build (serves V3, V5)

- **DEV-F-12** dev must build the logic part with no network access and only with the crates of the allowlist that ships with dev. The 0.2.0 allowlist holds `wit-bindgen` with `async-spawn`, `futures` and the optional `watane-durable` crate. Traces: F-MAKE-2, F-QUAL-1.
- **DEV-F-57** A maker may register a versioned workflow and journal named steps and sleeps with `watane-durable`. A completed step returns its recorded result on replay; changed step order or version fails. A sleep replay waits until its recorded wake time. Traces: F-RUN-16, DEV-F-12.
- **DEV-F-58** The library must record a run head and first timer together, use timer firings to capture and compare origin before running, rejoining or cancelling, and refuse a fallback under the workflow mod's own identity. The same owner with a different origin gets `not-yours`; the ambiguous own-origin case fails before a step. Traces: F-RUN-16, HOST-F-73.
- **DEV-F-59** An unfinished run must retain a recovery timer across restart and each step commit. A replay trap before its next commit retries until its configured attempt count, then ends `failed("recovery")`. Two callers of one run receive the same result. Traces: F-RUN-16.
- **DEV-F-13** If the Rust toolchain has no target that the build needs (`wasm32-wasip2` for unit tests; also `wasm32-wasip3` for a mod of `watane:host@0.2.0`), then dev must stop before it builds and print the command that adds the target. dev must install nothing. Traces: F-MAKE-5.
- **DEV-F-14** If the compiler read a file outside the sources of the mod, the allowlist, the toolchain and the output of the build, then dev must refuse the build and write no `logic.wasm`. Traces: F-MAKE-2.
- **DEV-F-15** The build must see no environment variable of the maker. Traces: F-MAKE-2.
- **DEV-F-16** Two builds of the same sources, with the same toolchain and allowlist, in different folders and on different devices, must give the same `logic.wasm` bytes. Traces: F-PUB-2, F-PUB-3.
- **DEV-F-17** If the built component imports an interface that its world does not import, then dev must refuse it. Traces: F-RUN-2, F-RUN-5.

### 2.4 Test (serves V3)

- **DEV-F-18** When the maker runs `test`, dev must check the mod, build it, run its unit tests and run its contract tests, and report every failure. Traces: F-MAKE-2, F-MAKE-3, J1.
- **DEV-F-19** dev must run the unit tests of the logic part as WebAssembly, with no file, no environment variable, no network, and a limit on time and memory. Traces: F-MAKE-2, F-RUN-2.
- **DEV-F-20** dev must run each contract test file in a new host that holds only the mod under test, with fresh state, on the same runtime as an installed mod. Traces: F-MAKE-3, F-MAKE-4.
- **DEV-F-21** In a contract test, the fake of its file must answer each call to an interface of another package. A call with no fake must fail. On 0.2.0 a step may call an `async func`, await a returned future and read a returned stream to its end, and a fake may return a finite byte-list future or byte or byte-list stream. A `wasi:http/client` fake may give a response body in parts and make the read after them fail. Traces: F-MAKE-3.
- **DEV-F-60** A 0.2.0 provider's contract may fake `reader-stream.write` as `timed-out` and `reader-stream.reader-ended` as `reader-gone`, so the maker can check its lagging and detached-reader paths offline. With a `reader-stream` fake key, a contract attachment has reader 1 and a finite empty body; later unfaked `reader-ended` and `write` report `reader-gone`. Without the key, attach has no page and returns `not-page`. Only `write` and `reader-ended` are fakeable; missing and malformed fakes have deterministic failures. Traces: F-MAKE-3.
- **DEV-F-22** A contract step must pass only when the result, or the failure, and the events where the step names them, equal what the step expects. Traces: F-MAKE-3, F-RUN-6.
- **DEV-F-61** A maker may name a calling mod and its approved request scope on each provider contract call. The provider reads exactly that scope for that call, or none when the caller has no scope. A maker may give `serve` a local caller-and-scope fixture for preview calls without consent. Neither fixture reaches a real home; without one, page calls retain their current caller and no scope. Traces: F-MAKE-3, F-MAKE-4, F-VAULT-4.
- **DEV-F-23** If a mod has a logic part and no contract test file, then `test` must fail. Traces: F-MAKE-3.
- **DEV-F-24** If an exported function is called by no contract step, then dev must warn. Traces: F-MAKE-3.
- **DEV-F-62** During contract tests, if a handler reads a state key, awaits a package call, then writes that key without committing, dev must warn with the handler, key and call. It offers write and commit before the call, or commit then read again afterward; if the key was already in the overlay, it offers only write and commit before the call. The warning does not fail `test`; fakes suffice to exercise the call. Traces: F-MAKE-3.

### 5b. Extension points (serves V2, V3)

- **DEV-F-48** A contract test must fake a collect of the mod under test with the whole list of answers, and use the empty list when the file gives no fake. In an async-model world the fake remains a bare list and the guest gets `ok(list)` or `ok([])`; a refusal cannot be faked. A `deliver` step to a collect that the mod answers must check its answer. Traces: F-MAKE-3, F-RUN-9, J9.

### 5c. Own manager (serves V1, V3)

- **DEV-F-49** A contract test must fake the management interface of the host, and check, in order, each reduction and request that a call of the mod under test makes. Traces: F-MAKE-3, F-INST-9, F-INST-11, J10.

## Offer

When another capability runs a command on a mod folder, make checks, builds and tests the mod as `test` does, and reports each failure; the other capability goes on only when all pass.

## Scenarios

Each scenario is an acceptance test; TECHNICAL 15.2 names its oracle.

| Id | Given | When | Then |
|---|---|---|---|
| DEV-S-1 | an empty folder | `new reading-list --json` | exit 0; the folder holds exactly the template file list; `wit/world.wit` starts with `package mods:reading-list@0.1.0;`; `result.slug` is `reading-list`. |
| DEV-S-2 | a folder `reading-list` exists | `new reading-list --json` | exit 2; error `usage.exists`; the folder is unchanged. |
| DEV-S-3 | `new Reading_List` | — | exit 2; error `usage.slug`; nothing is created. |
| DEV-S-4 | a new template mod | `test --json` | exit 0; unit `passed` equals the number of `#[test]` functions in the template; contract `passed` equals the number of steps in `tests/*.json`. |
| DEV-S-5 | the template with `logic/build.rs` added | `check --json` | exit 1; error `mod.logic_file` names `logic/build.rs`. |
| DEV-S-6 | the template with `rand = "0.9"` in `[dependencies]` | `check --json` | exit 1; error `mod.dependency` names `rand`; the fix lists the allowed crates. |
| DEV-S-7 | the template with `[build-dependencies]`, or `[lib] proc-macro = true` | `check --json` | exit 1; error `mod.cargo_key` names the key. |
| DEV-S-8 | the template with a symbolic link in `logic/src` | `check --json` | exit 1; error `mod.symlink`. |
| DEV-S-9 | a toolchain whose sysroot has no `wasm32-wasip2` for unit tests or no `wasm32-wasip3` for a mod of `watane:host@0.2.0` | `test --json` | exit 3; error `env.no_wasm_target`; the fix is `rustup target add wasm32-wasip2` (or the missing target); cargo did not run. |
| DEV-S-10 | `lib.rs` with `include_bytes!` of a file outside the mod | `test --json` | exit 1; error `build.reads_outside` names the file; no `logic.wasm`; the bytes of the file are in no file of the mod folder. |
| DEV-S-11 | `lib.rs` uses `env!("SECRET")` and the shell sets `SECRET` | `test --json` | exit 1; error `build.compile`. |
| DEV-S-12 | one mod folder at two paths, two caches | `test` in each | equal `logic.wasm` bytes; neither holds the home path, the cache path or the mod path. |
| DEV-S-13 | the build runs with network access denied to the process | `test --json` | exit 0. |
| DEV-S-14 | a unit test that reads `/`, an environment variable and writes a file | `test --json` | the reads fail inside the test; no file is written on the device. |
| DEV-S-15 | a unit test `assert_eq!(1, 2)` named `fails_on_purpose` | `test --json` | exit 1; error `test.unit` names `fails_on_purpose`. |
| DEV-S-16 | a unit test with an endless loop | `test --json` | exit 1 within the limit plus 5 s; error `test.unit_limit`. |
| DEV-S-17 | a contract step `{"call":"api.add","returns":2}` on a fresh counter | `test --json` | exit 1; error `test.contract` with file, step 1, call `api.add`, expected 2, got 1. |
| DEV-S-18 | a mod that imports `acme:books/list` and a test file with a fake for it | `test --json` | the mod receives the fake answer; with no fake, the step fails with "no fake". |
| DEV-S-19 | a step that names `emits` | `test --json` | the step passes only for the same events in the same order. A `deliver` step reaches a subscription export. |
| DEV-S-20 | a mod with a logic part and no `tests/*.json` | `test --json` | exit 1; error `mod.no_contract_tests`. |
| DEV-S-71 | a 0.2.0 provider with a `reader-stream` import | contract steps fake `write` as `timed-out` and `reader-ended` as `reader-gone`; another attaches with the fake key | the guest sees both typed results; the synthetic attachment is `{reader:1,body:{stream:[]}}` and later calls report `reader-gone`; without the key attach returns `not-page`; a non-fakeable function is refused when the file is read and an invalid fake value names the allowed WIT cases. |
| DEV-S-72 | handlers read `count`, await a faked package call and put `count`, including one that rereads and one that had overlaid `count` before the call; two others commit before the call or commit then reread | `test --json` | exit 0 with warnings naming the handlers, `count`, the call and repairs; the overlaid handler offers only write-and-commit before the call; no warning for the two committed handlers. |
| DEV-S-52 | a mod `menu` whose world imports its own `menu { ask: func() -> list<string>; }` and exports `api { items: func() -> list<string>; }` returning `ask()`; and a mod `item` that exports `mods:menu/menu` with `ask` returning `["a"]` | `test --json` with `{"steps": [{"call": "api.items", "returns": []}]}` and then `{"fakes": {"mods:menu/menu": {"ask": ["x", "y"]}}, "steps": [{"call": "api.items", "returns": ["x", "y"]}]}` in `menu`; `{"steps": [{"deliver": "menu.ask", "returns": ["a"]}]}` in `item` | exit 0 for both mods; each step passes. |
| DEV-S-53 | host's fixture `manager` (it imports `watane:host/manage` and passes each function through its `api`); W, a `mod-info` (host 6.4) of `weather` with every field written out | `test --json` with `{"fakes": {"watane:host/manage": {"mods": [W]}}, "steps": [{"call": "api.mods", "returns": [W]}, {"call": "api.disable", "args": {"local": "weather"}, "returns": {"ok": null}, "manages": [{"fn": "disable", "args": {"local": "weather"}}]}, {"call": "api.request-remove", "args": {"local": "notes", "delete-data": true}, "returns": {"ok": "r1"}, "manages": [{"fn": "request-remove", "args": {"local": "notes", "delete-data": true}}]}]}`; then a second file whose only step is that `api.disable` step with `"manages": []` | exit 0 for the first file; the second fails with `test.contract` at step 1 (`api.disable`), naming the expected and the made `manages`. |
