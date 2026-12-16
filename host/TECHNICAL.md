# host: technical specification

How `host` realises its FUNCTIONAL. `host` is split into capabilities ([FUNCTIONAL.md](FUNCTIONAL.md),
section 0); this index holds what they share and the map in section 20. Section numbers are unique
across the index and the capabilities. Requirement ids `HOST-F-<n>` refer to the FUNCTIONAL of a
capability or of this index. `spec/TECHNICAL.md` sections are cited as "spec §n" in every `host`
document. Build history, and the questions on where `host` and `spec/` differed, moved to
[NOTES.md](NOTES.md).

Two versions of the host interface run side by side, `watane:host@0.1.0` and `@0.2.0`. A
requirement or section states the rule for a 0.1.0 mod; a note "For a 0.2.0 mod" states where a
0.2.0 mod differs. Both are current.

## 20. Capabilities

Realises: – (the split of `host` into capabilities; how a reader finds a section)

Each section number lives in exactly one document of `host`. A `TECHNICAL n.m` citation resolves in
the document whose capability holds it below; the sections not listed are in this index.

| Capability | Sections | Code | Depends on |
|---|---|---|---|
| [catalog](catalog/TECHNICAL.md) | 2.4, 3, 4, 5, 6.10 | `src/home.rs`, `src/catalog.rs`, `src/manage.rs` | runtime (the import check, 5.3) |
| [runtime](runtime/TECHNICAL.md) | 2.5, 2.6, 6, 7, 9 | `src/runtime/`, `src/state.rs`, `src/harness.rs`, `src/preview_caller.rs`, `src/identity_sign.rs`, `src/picked_folder.rs`, `src/followed_read.rs`, `src/env.rs` | catalog (links and grants at each call) |
| [edge](edge/TECHNICAL.md) | 8, 9.3, 10, 11, 12 | `src/server.rs`, `src/pages.rs`, `src/bus.rs` (page bus), `src/watane.js`, `src/tools.rs`, `src/api.rs`, `src/confirm.rs`, `src/bin/` | catalog, runtime |
| [agent](agent/TECHNICAL.md) | 19 | `src/agent/` except `src/agent/claude/` | catalog (consents), runtime (the call algorithm) |
| [claude](claude/TECHNICAL.md) | 19.3 | `src/agent/claude/`, `src/agent/accounts.rs` | agent, catalog |

The index keeps the crate (1), the public facade, errors and names (2.1 to 2.3), the test plan (13),
the security properties (14), and what `host` provides and needs (16, 17).

## 1. Crate

Realises: – (the crate that every capability builds into)

One crate at the root of this folder.

```toml
[package]
name = "watane-host"
version = "0.1.0"
edition = "2024"
rust-version = "1.95"

[lib]
name = "watane_host"

[[bin]]
name = "watane"
path = "src/bin/watane.rs"

[dependencies]
watane-pkg = { path = "../pkg" }
watane-log = { path = "../log" }
wasmtime = "48.0.11"                          # LTS line; default features
wasmtime-wasi = "48.0.11"
wit-parser = "0.254.2"                       # doc comments; version already resolved in Cargo.lock
axum = "0.8.9"
tokio = { version = "1.53", features = ["rt-multi-thread", "macros", "net", "signal", "sync", "time", "io-util"] }
futures-util = { version = "0.3", default-features = false, features = ["std"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
thiserror = "2"
redb = "4.5"
blake3 = "1.8"
base64 = "0.22"
getrandom = "0.3"
# The tokio feature `process` and a process-group crate run `claude` (19.3). The HTTPS client of
# `https-stream` (19.4): one HTTP/1.1 connection per stream, made of
hyper = { version = "1", default-features = false, features = ["client", "http1"] }
hyper-util = { version = "0.1", default-features = false, features = ["tokio"] }   # TokioIo
http-body-util = "0.1"                       # the body's frames, a `Full` request body
tokio-rustls = { version = "0.26", default-features = false, features = ["ring", "tls12"] }
rustls = { version = "0.23", default-features = false, features = ["ring", "std", "tls12"] }
webpki-roots = "1"                           # the roots of every connection (19.4: webpki roots)
url = "2"                                    # the one parse of a request URL (19.4)
# and the tokio feature `io-util`. All were in Cargo.lock already. No `reqwest`: it follows
# redirects unless told, adds headers and retries; hyper's connection does none of them.
# SSE is split by `Sse` in `https_stream.rs` (a small parser of the WHATWG rules, tested), so no
# `sse-stream` crate. rustls runs on `ring`, as every other crate of the workspace that uses it.

[features]
test-streams = []                            # test source, held consumer, clock and writer stats for streams; tests only

[dev-dependencies]
tempfile = "3"                               # test homes; Harness uses getrandom
reqwest = { version = "0.12", default-features = false, features = ["json", "stream"] }
tower = { version = "0.5", features = ["util"] }
rcgen = "0.14"                               # the certificates of the test server of `https_stream.rs`
watane-host = { path = ".", features = ["test-streams"] }   # host's own tests (19.9)
```

Evidence: wasmtime 48 (an LTS line) asks for `wit-parser` ^0.254.1 in its
`Cargo.toml`. Cargo.lock resolves it to 0.254.2, so `host` and `pkg` link
one copy. Since the colos prototype
(wasmtime 38): `LinkerInstance::func_new` takes a closure
`Fn(StoreContextMut<T>, ComponentFunc, &[Val], &mut [Val])`, and HTTP
requests use the `https-stream` client of 19.4. Local toolchain: rustc 1.97,
target `wasm32-wasip2`.

### 1.1 Layout

| Path | Job |
|---|---|
| `build.rs` | selects the Cargo development profile for the scripted OpenAI preview (19.9) |
| `src/lib.rs` | `Host`, re-exports, `HOST_WIT`, `WATANE_JS`, `DEFAULT_PORT` |
| `src/error.rs` | `HostError`, `CallError`, codes (section 2.2) |
| `src/home.rs` | home layout, lock, `home.json`, `run.json`, `LocalName`, `default_home` (section 3) |
| `src/home/scripted_openai.rs` | preview-only loopback settings and TLS root (19.9) |
| `src/catalog.rs` | sources, plan, install, update, remove, grants, `installed.json` (section 4); package and release checks (5.1, 5.2) |
| `src/manage.rs` | the manager's functions, request table, manage effects (6.10) |
| `src/runtime/mod.rs` | engine, registry snapshot, the import check (sections 5.3, 6) |
| `src/runtime/call.rs` | the call algorithm (6.6), event delivery (9.2) |
| `src/runtime/linker.rs` | host interfaces, links, stubs, outlets, fakes |
| `src/runtime/reader_stream.rs` | provider reader channels, page presence, bounded write and end notifications (6.6) |
| `src/runtime/limits.rs` | `Limits`, limiter, error classification |
| `src/runtime/json.rs` | JSON to WIT values, JSON Schema, WIT type text |
| `src/state.rs` | redb store and transactions (section 7) |
| `src/bus.rs` | outbox records, delivery, page bus and SSE adapter (section 9) |
| `src/server.rs` | bind, routing by `Host` header, guards, `Served` (section 8) |
| `src/pages.rs` | files, headers, `/call`, `/events` |
| `src/watane.js` | the page library (section 8.5) |
| `src/tools.rs` | toolsets, tokens, MCP (section 10) |
| `src/api.rs` | local API (section 11) |
| `src/confirm.rs` | `Confirm`, `InstallRequest`, `Answer` (section 12) |
| `src/picked_folder.rs` | P16 fixed parent, root identity, checked operations, deletion and orphan recovery (6.13) |
| `src/harness.rs` | `Harness` for contract tests (section 2.6) |
| `src/bin/watane.rs` | the program (section 12.2) |
| `src/bin/watane/scripted_openai.rs` | development CLI settings and lifetime of the scripted Responses child (19.9) |
| `wit/host.wit` | the `watane:host` package (section 6.4; 19.1) |
| `src/agent/mod.rs` | the host functions of `streams` and `timers` at the call (19.2, 19.6), the effects of a chain and their application after its commit |
| `src/agent/streams.rs` | stream table, FIFO per consumer, batches, backpressure, ends (19.2) |
| `src/agent/claude/` (`launch.rs`, `run.rs`, `control.rs`, `init.rs`, `mod.rs`) and `src/agent/accounts.rs` | launch parsing, flags, the process, stdin and stdout, `initialize` and `init` checks (19.3) |
| `src/agent/https_stream.rs` | `https-stream.start` at the call, one HTTPS connection per stream, SSE splitting, idle timeout, the account `openai` with its consent, the live-stream table for withdrawal, sign-out and a lost grant (19.4) |
| `src/agent/https_stream/preview.rs` | checked OpenAI streams through the preview's loopback fake (19.9) |
| `src/agent/timers.rs` | timers per mod in host state (19.6); request effects are in `src/runtime/call.rs` |
| `src/agent/consent.rs` | consents per origin client in `installed.json` (19.7) |
| `src/agent/tools.rs` | the handles, their toolset consents, tokens and jobs (19.5) |
| `tests/*.rs`, `tests/fixtures/` | section 13 |

## 2. Public API

Realises: HOST-F-10, HOST-F-20 (the facade, errors, names and callers every capability shares)

Everything not listed here is private. All public types implement `Debug`
(`Mode` and `Host` by hand, without the `Confirm` object).
View types derive `Clone, Serialize` (and `Deserialize` where noted).

### 2.1 Host

```rust
pub use {watane_log, watane_pkg};   // the types of this API (section 17); app needs no direct dependency
pub const HOST_WIT: &str = include_str!("../wit/host.wit");
pub const WATANE_JS: &str = include_str!("watane.js");
pub const DEFAULT_PORT: u16 = 47341;  // of a participant home (section 12.2)

pub enum Mode {
    /// The home of a participant. `app` answers confirmations; `None` refuses them.
    Home { app: Option<Arc<dyn Confirm>> },
    /// A preview: grants what each mod declares, never asks.
    Preview,
}

pub struct Host { /* private; Send + Sync */ }

impl Host {
    pub fn open(home: &Path, mode: Mode, limits: Limits) -> Result<Arc<Host>, HostError>;
    pub fn home(&self) -> &Path;
    pub fn is_preview(&self) -> bool;

    // catalog (section 4)
    pub fn plan(&self, sources: Vec<Source>) -> Result<Plan, HostError>;      // plan_with(sources, vec![])
    /// a plan in which each bind replaces the pinned provider of one consumer (4.5).
    pub fn plan_with(&self, sources: Vec<Source>, binds: Vec<Bind>) -> Result<Plan, HostError>;
    pub async fn install(&self, plan: Plan, requester: Requester) -> Result<Vec<InstalledMod>, HostError>;
    /// A participant-started import into a newly created home only (4.3, 12.1).
    pub async fn install_initial_configuration(&self, plan: Plan, withhold: Vec<(LocalName, Grant)>) -> Result<Vec<InstalledMod>, HostError>;
    /// Existing-home import: always call Confirm::install, even for an unchanged plan.
    pub async fn install_existing_configuration(&self, plan: Plan) -> Result<Vec<InstalledMod>, HostError>;
    pub fn mods(&self) -> Vec<InstalledMod>;                       // sorted by local name
    pub fn get(&self, local: &LocalName) -> Option<InstalledMod>;
    /// Read the checked mod from its active catalog tree under the catalog mutex (4.3).
    pub fn read_installed_mod(&self, local: &LocalName) -> Result<Mod, HostError>;
    pub fn enable(&self, local: &LocalName) -> Result<(), HostError>;
    pub fn disable(&self, local: &LocalName) -> Result<(), HostError>;
    pub fn remove(&self, local: &LocalName, delete_data: bool) -> Result<(), HostError>;
    pub fn grant(&self, local: &LocalName, grant: &Grant) -> Result<(), HostError>;   // only a declared grant
    pub fn revoke(&self, local: &LocalName, grant: &Grant) -> Result<(), HostError>;
    pub fn grant_folder(&self, local: &LocalName) -> Result<(), HostError>; // P16: native app only (4.4)
    // 19.4, 19.7, 19.9
    pub fn withdraw_consent(&self, local: &LocalName, consent: &Consent) -> Result<(), HostError>;
    pub fn account_changed(&self, account: &Account);
    pub fn set_followed_keys_fixture(&self, path: &Path) -> Result<(), HostError>; // preview only; [] by default
    pub fn set_followed_read_fixture(&self, path: &Path) -> Result<(), HostError>; // preview only; decoded files in memory
    pub fn env_names(&self, prefix: &str) -> Vec<String>; // P22: current filtered names; no values
    pub fn set_env_fixture(&self, path: &Path) -> Result<(), HostError>; // P22: preview only, before serving
    pub fn set_fake_claude(&self, program: &Path) -> Result<(), HostError>;   // a preview only
    #[cfg(all(watane_dev_profile, debug_assertions))]
    pub fn set_test_net(&self, net: TestNet);
    #[cfg(feature = "test-streams")]   // 19.9
    pub fn test_stream(&self, consumer: TestConsumer) -> Result<TestStream, StreamError>;
    #[cfg(feature = "test-streams")]
    pub fn set_test_clock(&self, clock: TestClock);
    #[cfg(feature = "test-streams")]
    pub fn test_stats(&self) -> TestStats;
    #[cfg(feature = "test-streams")]   // 19.9
    pub fn hold_agent_runs(&self) -> AgentHold;   // `waiting()`, `finished()`, `release()`; Drop releases

    // runtime (section 6)
    /// The callable functions: `world().exports` only, never a subscription export (6.6 step 2).
    pub fn functions(&self, local: &LocalName) -> Result<Vec<FunctionInfo>, HostError>;
    /// Blocking. Needs a thread with at least 16 MiB of stack.
    pub fn call(&self, caller: &Caller, local: &LocalName, function: &str, args: Value) -> Result<Value, CallError>;
    /// Runs `call` on a new thread with a 16 MiB stack.
    pub async fn call_async(self: &Arc<Self>, caller: Caller, local: LocalName, function: String, args: Value) -> Result<Value, CallError>;

    // tools (section 10)
    pub fn set_toolset(&self, name: &ToolsetName, entries: Vec<String>) -> Result<(), HostError>;
    pub fn remove_toolset(&self, name: &ToolsetName) -> Result<(), HostError>;
    pub fn toolsets(&self) -> BTreeMap<ToolsetName, Vec<String>>;
    pub fn issue_token(&self, toolset: &ToolsetName, handle: &Handle) -> Result<Token, HostError>;
    pub fn end_token(&self, id: &TokenId) -> bool;                  // false: no such live token
    pub fn tokens(&self) -> Vec<TokenInfo>;

    // server (section 8)
    pub async fn serve(self: &Arc<Self>, port: u16, extra_api: axum::Router) -> Result<Served, HostError>;
}

pub struct Served { pub port: u16, /* private: shutdown sender, join handle */ }
impl Served {
    pub fn page_url(&self, local: &LocalName) -> String;   // "http://<local>.localhost:<port>/"
    pub fn api_url(&self) -> String;                       // "http://localhost:<port>/api/"
    pub fn mcp_url(&self, toolset: &ToolsetName) -> String; // "http://localhost:<port>/mcp/<toolset>"
    pub async fn shutdown(self);                           // stops, removes run.json
}

pub fn default_home() -> Result<PathBuf, HostError>;       // section 3.1
pub fn judge_origin(text: &str) -> Result<String, HostError>; // 19.4
pub struct RunInfo { pub watane: u32, pub pid: u32, pub port: u16, pub mode: String }  // Serialize, Deserialize
impl RunInfo { pub fn read(home: &Path) -> Result<Option<RunInfo>, HostError>; }

/// The ready line of the program `watane` (section 12.2). Serialize, Deserialize.
pub struct Ready {
    pub watane: u32, pub mode: String, pub home: PathBuf, pub port: u16, pub api: String,
    pub mcp: Option<String>, pub token: Option<String>, pub mods: Vec<ReadyMod>,
    pub judge_origin: Option<String>,
}
pub struct ReadyMod { pub local: LocalName, pub page: Option<String> }
```

Product callers pass `Limits::default()` to `Host::open`; tests lower one.

`call_async` returns only after its worker releases every host reference,
including those of the event deliveries it waits for. Within the shutdown
bound of 12.2 (5 s in all: routers get 4 s, then connections, requests and
blocking work get the rest), `Served::shutdown` waits for them to release
their host references. If they finish within that bound, dropping the last
caller handle releases the home synchronously. If the bound expires, shutdown returns anyway; running work can still hold
the home until it ends.

### 2.2 Errors

```rust
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    BadRequest(String),                                    // "bad_request"
    Busy(PathBuf),                                         // "busy"
    ModeMismatch { path: PathBuf, found: &'static str },   // "mode_mismatch"
    BadHome { path: PathBuf, reason: String },             // "bad_home"
    InvalidMod { input: String, reason: String },          // "invalid_mod"; input: folder path or slug; reason: pkg's error text
    Verify { check: VerifyCheck, reason: String },         // "verify"
    MissingProviders(Vec<MissingProvider>),                // "missing_providers"
    Cycle(Vec<LocalName>),                                 // "cycle"
    AmbiguousProvider { consumer: LocalName, provider: Provider, candidates: Vec<LocalName> }, // "ambiguous_provider"
    // message: "<consumer> needs <provider> and <n> installed or planned mods fit: <c1>, <c2>; pick one to settle it"
    // candidates are distinct, in natural order (digit runs by number, the rest by bytes).
    // A message names a provider's publisher by the 10-character fingerprint (`<fp>/<slug>`,
    // `local/<slug>` for none); MissingProviders reads "<fp>/<slug> at <version> needed by <mod>".
    // The JSON `missing` array keeps the full provider.
    Refused(String),                                       // "refused"
    NoFunction(String),                                    // "no_function" (incompatible async link)
    StalePlan,                                             // "stale_plan"
    PlanConflict { consumer: LocalName, reason: String },         // "plan_conflict"
    StageFailure { local: LocalName, reason: String },           // "stage_failure"
    NoSuchMod(String),                                     // "no_mod"
    NotDeclared { local: LocalName, grant: Grant },        // "not_declared"
    BadName { value: String, rule: &'static str },         // "bad_name"
    BadToolsetEntry { entry: String, reason: String },     // "bad_toolset_entry"
    NoSuchToolset(String),                                 // "no_toolset"
    PortInUse(u16),                                        // "port_in_use"
    AlreadyServing,                                        // "already_serving"
    Internal(String),                                      // "internal" (I/O, redb, wasmtime)
}
impl HostError { pub fn code(&self) -> &'static str; pub fn status(&self) -> u16; }
impl Serialize for HostError   // the JSON form below

pub enum VerifyCheck { Kind, ReleaseBody, PackageHash, Mismatch }
// serialized snake_case: "kind", "release_body", "package_hash", "mismatch" (section 5.2)

pub struct CallError { pub code: CallCode, pub message: String }
pub enum CallCode { BadRequest, NoMod, NoFunction, Disabled, NotGranted, Trap, Limit(Limit), Internal }
pub enum Limit { Memory, Depth, StateSize, StateQuota, CallBuffer }
```

Each `Display` text names the cause and the thing (mod, grant, path,
check). JSON form of a `CallError`:
`{"code":"limit","limit":"memory","message":"..."}`; `limit` is present only
for code `limit`. JSON form of a `HostError`:
`{"code":"<code>","message":"<Display>"}`, plus `"missing":[...]` for
`missing_providers`, `"check":"<check>"` for `verify`, `"cycle":[...]` for
`cycle`.

| HostError code | HTTP status |
|---|---|
| `bad_request`, `bad_name`, `not_declared`, `bad_toolset_entry` | 400 |
| `refused` | 403 |
| `no_mod`, `no_toolset`, `no_function` | 404 |
| `busy`, `mode_mismatch`, `missing_providers`, `cycle`, `ambiguous_provider`, `plan_conflict`, `stale_plan` | 409 |
| `invalid_mod`, `verify` | 422 |
| `bad_home`, `port_in_use`, `already_serving`, `stage_failure`, `internal` | 500 |

The local API has one more code, `not_found` (404), for an unknown API route
(8.1). It is not a `HostError`: the transport layer answers it before any
handler runs.

| CallCode (JSON `code`) | HTTP status on `/call` |
|---|---|
| `bad_request` | 400 (413 and 415 for size and type, section 8.2) |
| `no_mod`, `no_function` | 404 |
| `disabled` | 409 |
| `not_granted`, `trap`, `limit` | 422 |
| `internal` | 500 |

### 2.3 Names and callers

```rust
pub struct LocalName(String);   // grammar: section 3.2; Display, AsRef<str>, Ord, Hash, Serialize, Deserialize (validated)
impl LocalName { pub fn parse(s: &str) -> Result<LocalName, HostError>; }
pub struct ToolsetName(String); // [a-z][a-z0-9-]{0,30}
pub struct Handle(String);      // [a-z][a-z0-9-]{0,30}
// both: parse(&str) -> Result<Self, HostError>, Display, Ord, Serialize, Deserialize (validated)

pub enum Caller { Page, Agent(Handle), Mod(LocalName) }
// `watane:host/caller.who` returns "page", "agent:<handle>", "mod:<local>" (and "host" for the
// host's own calls, 19.1); `caller.identity` returns the caller's identity text (19.1).
// In 0.2.0, `caller.self-identity` returns the executing mod's installed identity,
// also in its own timer firing. It reveals no origin client.
```

## 13. Test plan

Realises: – (the fixtures and tests of every capability)

Tests are offline and follow the oracle rule of `AGENTS.md`. The HTTP tests
use `reqwest` with `ClientBuilder::resolve("<name>.localhost", addr)` so the
`Host` header is real.

### 13.1 Fixtures

`tests/fixtures/src/<name>/` holds the guest crates (Rust, `wit-bindgen =
"0.57"`, `crate-type = ["cdylib"]`). `tests/fixtures/build.sh` builds each
with `cargo build --release --target wasm32-wasip2` and copies the result
to `tests/fixtures/mods/<name>/logic.wasm`. The built files are committed,
so `cargo test` needs no wasm toolchain. Each `mods/<name>/` is a mod
folder in pkg's format, package `mods:<name>@0.1.0`.

| Fixture | World |
|---|---|
| `counter` | import state and caller; import own-package outlet `changes { counted: func(count: u32); }`, called by `add`; export `api { add: func() -> u32; add-then-fail: func(); get: func() -> u32; who: func() -> string; }`; `ui/index.html`, `ui/app.js` |
| `echo` | import state; export `api` with identity functions for bool, each integer width, f32, f64, char, string, list, tuple, record, variant, enum, flags, option and result (with and without payloads); `opt-opt: func(x: option<option<u32>>)`, `put`, `read`, `delete`, `put-twice` for state limits and isolation, `nan` and `infinity` for float output |
| `hog` | export `api { spin: func(); grow: func(pages: u32); probe: func() -> list<string>; ping: func() -> string; fresh: func() -> u32; }`; `ping` checks recovery after a limit; `fresh` checks that instances share no globals |
| `shelf` | import state, caller, outlet `events { added: func(title: string); }`; export `items { add: func(title: string); add-then-fail: func(title: string); all: func() -> list<string>; who: func() -> string; }` |
| `recs` | `deps.json` `{"mods:shelf": null}`; import state, `mods:shelf/items`, outlet `events { suggested: func(title: string); }`; export `mods:shelf/events` (subscription, stores each title), `api { suggest: func() -> string; received: func() -> list<string>; ping: func() -> string; who-of-shelf: func() -> string; }` |
| `loop-a`, `loop-b` | each: outlet `events { ping: func(n: u32); }`, subscribes to the other's `events`, counts receipts in state and re-emits; `loop-a` exports `api { start: func(); count: func() -> u32; }`, `loop-b` exports `api { count: func() -> u32; }` |
| `cyc-a`, `cyc-b` | each imports an interface that the other exports |
| `net` | `[http] hosts = ["example.org"]`; export `api { get: func(url: string) -> result<u16, string>; }` |
| `empty` | `mod.toml` and an empty world; no part |
| `menu` | outlet `menu { ask: func() -> list<string>; clicked: func(id: string); }`; export `api { items: func() -> list<string>; ping: func() -> string; click: func(id: string); }`, where `items` returns `ask()` and `click` calls `clicked`; its world is named `shell`, because the outlet already has the name `menu` |
| `item-a`, `item-b`, `item-c` | `deps.json` `{"mods:menu": null}`; export `mods:menu/menu`: `ask` returns `["a"]`, `["b"]`, `["c"]` and puts the state key `asked`; `clicked` puts the state key `clicked` |
| `item-bad` | as `item-a`; `ask` puts a state key, runs a fixed busy loop and then traps |
| `item-loud`, `item-ear` | `item-loud` subscribes to `menu` and has the outlet `mods:item-loud/loud` (`noted`); its `ask` emits `noted` and then traps, its `clicked` emits `noted`; `item-ear` subscribes to that outlet and puts the state key `heard` |
| `item-back` | as `item-a`, and imports `mods:menu/api` |
| `manager` | `mod.toml` `name = "Desk"`; import caller and `watane:host/manage`; export `api` with one function per function of 6.10, each passing its arguments through and returning the result as it is (`mods`, `disable`, `withdraw`, `close-page`, `open-page`, `request-install`, `request-update`, `request-enable`, `request-grant`, `request-remove`, `request`), plus `open-page-then-fail(local: string)`, which calls `open-page` and then traps, `close-open-close(local: string)`, which queues those three page effects in order, `disable-then-fail(local: string)`, which calls `disable` and then traps, and `disable-then-read(local: string) -> bool`, which calls `disable` and returns the `enabled` of that mod from `mods` |
| `latch` | import state; export `api { trip: func(key: string) -> bool; }`: `true` and puts the key when it is absent, else `false`. Its write commits when its call succeeds, even if the caller then traps (6.6), so it remembers across a rolled-back call what `relay` cannot |
| `relay` | `deps.json` `{"mods:latch": null}`; import state, caller, `streams`, `timers`, `mods:latch/api`; export `api { open: func() -> result<string, string>; push: func(s: string, text: string) -> result<_, string>; close: func(s: string); cancel: func(s: string); hand-off: func(s: string) -> result<_, string>; resume: func(s: string) -> result<_, string>; after: func(id: string, ms: u64) -> result<_, string>; cancel-timer: func(id: string); after-then-fail: func(id: string, ms: u64); mode: func(m: string); forward: func(up: string, down: string, write: bool); received: func() -> list<string>; ended: func() -> list<string>; fired: func() -> list<string>; who: func() -> string; }` (each `result` error is the WIT error case's name, e.g. `"not-yours"`) and the host-only exports `stream-sink`, `stream-producer`, `timer-sink`. `close(s)` closes with `closed`, or with `gone` while `mode` is `close-gone` (the test of the host-only outcome, 19.2). It keeps an `index` key of the `got/` keys, since `state` cannot list. `items(s, batch)`: when `forward` named `s` as an `up`, it pushes each body to that `down` and puts nothing else (with `write`, it also puts `last/<s>` = the last seq: one write per batch, for `V8`), and answers `defer` when a push fails `full`; else it puts each body at `got/<s>/<seq as 20 digits>` and the key `who/<s>` = `caller.identity()` (HOST-S-56; a forwarded batch writes no key, so the load test sees no state bytes written per item). Then it answers by `mode` (state key, default `taken`): `taken`, `defer`, `trap` (traps), `trap-once` (calls `latch.trip("<s>/<first seq>")` and traps when it returns `true`, else answers `taken`). `received` returns the values of `got/` in key order. `stream-sink.ended` and `stream-producer.ended` add the line `<s> <outcome case>` (e.g. `"<s> consumer-failed"`) to `ended`; `ready(d)` adds `<d> ready` and calls `resume` for each `up` forwarded to `d`, and `stream-producer.ended(d, ..)` resumes them too (the forwarding rule of 19.2); `fired` adds the id to `fired`. `who` returns `caller.identity()` |
| `relay-front` | import `mods:relay/api`; export `api { after-then-fail: func(id: string, ms: u64); push-then-fail: func(s: string, text: string); who: func() -> string; }`; the first two call that function of `relay` (`after`, `push`), which succeeds, and then trap: the nested request and push that 19.6 drops; `who` returns `relay`'s `who` (HOST-S-56) |
| `tool`, `tool-plus`, `tool-manage` (19.5) | package `mods:tool`; import caller; export `api { hello: func(name: string) -> string; double: func(n: u32) -> u32; who: func() -> string; slow: func(ms: u32) -> string; refuse: func() -> result<string, string>; boom: func(); }`: `hello` has the doc lines `Says hello.` and `@parallel`, `double` has `Doubles a number.` and `@idempotent`, `who` returns `caller.identity()`, `slow` sleeps `ms`, `refuse` returns `err("refused")`, `boom` traps. `tool-plus` is the same package with one more function, `extra() -> string`, so that installing it is an update that gains a function (HOST-S-65). `tool-manage` is the same package and functions with the import of `manage` (used by `boom`), so that installing it is an update that gains `Manage` |
| `toolbox` (19.5) | import state, caller, streams, `agent-tools`, `claude-types`, `claude-code`; export `api { open: func(toolsets: list<string>) -> result<string, string>; describe: func(handle: string) -> result<list<string>, string>; call: func(handle, key, tool, args: string) -> result<string, string>; call-twice: func(..) -> list<string>; open-describe: func(toolsets: list<string>) -> string; open-many: func(toolsets: list<string>, n: u32) -> list<string>; close: func(handle: string); items: func(s: string) -> list<string>; ended: func() -> list<string>; who: func() -> string; start: func(launch: string) -> string; }` and the host-only `stream-sink`. An error is the case's name (`unknown-handle`; `consent-pending:<what>`). `describe` gives one line per tool, `name\|parallel\|idempotent\|description\|input-schema`. `call-twice` calls twice in one chain and returns both stream ids; `open-describe` opens and describes in one chain; `open-many` opens `n` handles in one chain (each a handle or the error's name); `items` and `ended` read what its sink took |
| `toolbox-front` (19.5) | `deps.json` `{"mods:toolbox": null}`; import caller, `mods:toolbox/api`; export `api { open, describe, call }` passing through, so that `toolbox` runs with the front as origin client |

The mutual fixtures copy only provider interfaces and outlets into
dependency worlds, without back-references. Their real components
run on the preview install path.

### 13.2 Tests

| File | Checks | Oracle |
|---|---|---|
| `src/home.rs` unit | local name grammar and derivation | a literal table: `notes` ok; `a`, 24 bytes ok; 25 bytes, `-a`, `a-`, `a--b`, `A`, `a_b`, `2x`, `é` refused; slug `reading-list` → `reading-list`; a 40-byte slug → its first 21 bytes; taken `notes` → `notes-2` |
| `src/runtime/json.rs` unit | each row of 6.9, both ways, and the error paths | literal JSON and literal `Val` trees |
| `tests/it/json.rs` | `echo` round trips through `Host::call` | literal JSON in and out; `opt-opt` is `no_function` |
| `tests/it/harness.rs` | HOST-S-16 fake imports and conversion errors; subscription deliver and call separation; event records, independent homes, rollback, named and positional args, cleanup, invalid folders | literal values and events; directory absence after drop |
| `tests/it/runtime.rs` | FUNCTIONAL HOST-S-4 to HOST-S-9; depth with `Limits { depth: 1 }` over `recs` → `shelf` → ok and depth 0 → `limit`/`depth`; state isolation (`counter` and `shelf` with the same key) | literal values; after `drop(host)` the test opens `state/state.redb` itself and reads `s/<id>` with `id` computed from the literal identity string |
| `tests/it/program/events.rs` | HOST-S-24, HOST-S-26; order: `add("A")`, `add("B")`, `add("C")` → `received` = `["A","B","C"]`; a failed call emits nothing | literal lists and counts |
| `tests/it/program/pages.rs` | HOST-S-11, HOST-S-12, HOST-S-13; a page answers alike over `127.0.0.1` and `[::1]`; path refusals (`/../x`, `/a//b`, `/.env`, `/%2e%2e/x`, `/a\b`); unknown `Host` → 421; `/watane.js` bytes equal `src/watane.js` read from disk; a 404 has `text/plain` | status codes, literal header strings, file bytes |
| `tests/it/mcp.rs` | HOST-S-14, HOST-S-15; `tools/call` output for ok, err and a trap; batch → `-32600`; notification → 202; `initialize` version choice | literal JSON-RPC responses |
| `tests/it/program/catalog.rs` | HOST-S-16 to HOST-S-23, HOST-S-25, HOST-S-28, HOST-S-29; the pinned publisher (a provider of another publisher does not link); an update keeps a withdrawn grant withdrawn | a `Confirm` fake that counts calls and answers from a script; directory listings of the active `generations/<id>/mods/`; its `installed.json` parsed as plain JSON |
| `tests/it/program/api.rs` | the four endpoints; `Origin` → 403; HOST-S-22; HOST-S-30; W37: a `POST /api/install` of two new folders calls `Confirm::installed` once with `requester` `LocalApi` and both names in `new` in install order; a denied install and a failing plan call it never; an unknown API route → 404 `not_found`; a `/call` dropped mid-spin leaves the server answering and `Served::shutdown` within its 5 s bound | status codes, literal JSON; the `Confirm` fake's record of calls |
| `tests/it/program.rs` | HOST-S-1, HOST-S-2, HOST-S-3 through `env!("CARGO_BIN_EXE_watane")`; SIGTERM removes `run.json`; `--bad` exits 2 | the stdout line parsed as plain JSON; exit codes; file presence |
| `tests/it/program/hostile.rs` | `/call` with a subscription function → 404 (`ac12_s11_page_cannot_call_a_subscription_function_host_f_12`); a body field `caller` → 400; `/call` with the origin of another mod → 403; `/api/...` with any `Origin` → 403; `Host: evil.example:<port>` → 421; a token of toolset `a` on `/mcp/b` → 403; a 2 MiB `/call` body → 413; `counter` without storage grant cannot read state that it wrote before the revoke (`ac8_s12a_storage_after_revoke_cannot_read_old_state_host_f_9_host_f_35_host_f_36`); exact and repeated Host checks on both loopbacks; preflight without CORS; streamed and declared oversized bodies; mod/API route isolation; raw path tricks; cross-origin events; HOST-S-11 to HOST-S-13 through the program | status codes, literal headers and JSON, fixture page bytes; every step-1 probe uses `Preview` |
| `tests/it/binds.rs` | HOST-S-33 to HOST-S-35: signed picks, persistence, bind-only updates, removal, validation, preview matching and local API rejection | literal binds, links, JSON, caller and confirmation count |
| `tests/it/https_stream.rs` | HOST-S-27: wrong host and scheme give `destination` without a socket; a granted HTTPS host succeeds | literal error and test server request count |
| `tests/it/manage.rs` | HOST-S-40 to HOST-S-47 with `manager`, `counter`, `shelf`, `recs` in a participant home whose `Confirm` fake records `reduced`, `manage` and `install` calls and answers `manage` from a script; the harness rows of 6.10; `manager` refused at plan when the world lacks `manage` but the component imports it (5.3) | literal `mod-info` JSON; `installed.json` parsed as plain JSON; the fake's recorded calls; request ids matched by the regex `^[0-9a-f]{32}$`; page-bus messages read from `/events` of a served manager |
| `tests/it/streams.rs` | agentic-harness cases 7, 36 and 51 (host parts) and 58, with `relay`, `latch` and the test streams of 19.9 (feature `test-streams`: `Host::test_stream`, `TestConsumer::Held`, `TestClock`, no `claude`, HTTPS or agent tools): 19.2 and FUNCTIONAL HOST-S-48 to HOST-S-52; a page consumer through a served `relay` and a `reqwest` reader of `/events`; a page that stops reading is a reader that stops polling the body, with items of 64 KiB so the socket buffers fill | literal item numbers and bodies read from the consumer's state; `ended` lines; `TestStream::deliveries()` |
| `tests/it/requests.rs` | agentic-harness cases 20 and 21 with `relay`; the rows of 19.6 (limits, replacement, rollback); with `relay-front` for the nested rollback; FUNCTIONAL HOST-S-53 to HOST-S-56 | literal `fired` lines; `timers` table read from `state/state.redb` after `drop(host)`; a restart on the same home |
| `tests/it/agent_tools.rs` | 19.5, 19.7, 10.2, 10.3; FUNCTIONAL HOST-S-56 (agent), HOST-S-60, HOST-S-65, HOST-S-68: a home whose `Confirm` fake holds each consent answer, the fake `claude` that copies fd 3, and `toolbox`, `toolbox-front`, `tool`, `tool-plus`, `manager`; `open` `not-granted`; the question's fields; `consent-pending` and `consent-refused`; the stored list in `installed.json`; annotations; keys and jobs; foreign and same-chain handles; the manager's functions; a gained function; `remove` and a `grant` of `Manage`; `--mcp-config=/dev/fd/3` and the token on `/mcp/agent` (listed tools, 403 on another route, 401 after `close` and after either mod ends, never in an item, argument or file); withdrawal | literal strings and JSON; `installed.json` parsed as plain JSON; the ended lines of `toolbox`; HTTP status codes |
| `tests/it/agent_load.rs` (`#[ignore = "slow: load budgets and V8"]`) | the load budgets (host/NOTES.md, build plan): 8 `Host::test_stream(TestConsumer::Mod(relay))`, each forwarded by `relay.forward(up, down, false)` to a stream that a served page of `relay` opened on `/channel`; each body starts with its send time; 60 s at 100 items/s each; then `api.cancel` of one page stream from the page; then the `V8` run (15) again with `write` true | p95 item delay (send time to the `/channel` read); `cancel` channel call to its `stream-end` message; writer busy share and state bytes per item from two `Host::test_stats()` readings; every page stream's seqs read in order with no gap |
| `tests/it/verify.rs` | HOST-S-31, HOST-S-32 | a `watane_log::Log` on a temporary directory signs the body with `append(RELEASE_KIND, ..)`; the expected `ReleaseRef` text is built from `Log::identity()` and literals; bytes are changed by the test |

Install acceptance: a diamond provider graph and conflict; a required versus optional withheld grant and affected dependents; a failed late package stage leaves no node installed; crash at either side of the pointer rename recovers one complete generation; changed digest after consent refuses. Configuration import acceptance: same-home replay after revoke opens ordinary consent; a `Requester::Mod` install matching a file still calls `Confirm::install`; a new-home exact import uses the one-shot initial path.

## 14. Security properties

Realises: – (the security properties across capabilities; V5)

| Property | Enforced by | Tests |
|---|---|---|
| A logic part has no device access | empty `WasiCtx` (6.5); import check (5.3) | HOST-S-9, HOST-S-17 |
| Call resources stay bounded | memory limiter; depth; state limits (6.2) | HOST-S-7, runtime |
| An ungranted import never reaches a provider | link and grant read from the current catalog at each nested call (6.6); stub otherwise | HOST-S-25 |
| A holder cannot call a withdrawn object or keep the maker running through its teardown | the relay checks each holder hand and maker generation, fences admitted calls on grant or maker loss, and posts store-teardown drops without waiting for another mod's guest code (runtime 6.6 steps 4 to 6) | `tests/it/s524.rs`, `s524_review_fence.rs`, `s524_review_lifetime.rs`, `s524_r2_spin.rs`, `s524_r2_drop.rs` |
| The caller comes from the transport | `Caller` set by the entry point; `mod:` only by the linker; `/call` refuses unknown fields | HOST-S-10, hostile |
| Only the host calls a subscription | `/call` and tools exclude subscription exports (6.6 step 2) | hostile |
| A page reaches only its own mod | one origin per mod; exact `Origin` on `/call`; CSP; COOP and CORP (8.2, 8.3) | HOST-S-11, HOST-S-12 |
| No DNS rebinding | exact `Host` check (8.1) | hostile |
| Only this machine reaches the server | binds only `127.0.0.1` and `::1`, never a wildcard address (8.1) | pages |
| The local API has no authority | `Origin` refused; install needs the app in a home; no destructive route (11, 12.1) | HOST-S-21, HOST-S-22, hostile |
| An agent reaches only its toolset | 256-bit tokens, stored as hashes, bound to toolset and handle; `Origin` refused (10.2, 10.3) | HOST-S-15 |
| A tool name names its mod | local-name prefix; `_` in no local name and no WIT id (3.2) | HOST-S-14 |
| A release is what its publisher signed | `Entry` and `Package` exist only after their checked decoders; the checks of 5.2 | HOST-S-31, HOST-S-32 |
| A provider is the pinned one | publisher equality in linking (4.2 step 7); the one exception is a bind, which only the app passes after the participant picked it, and which the consent view shows (4.5); a preview compares no publisher (W27) | catalog, `tests/it/binds.rs` |
| State is private | one table per identity; host functions touch only the calling mod's table (7) | runtime |
| A collect asks only granted subscribers, and does not name them | the set of 9.2 step 4, read from the current catalog at each collect; the answer list carries no source (9.4) | HOST-S-36 |
| A collect cannot deadlock | collect links are cycle edges (4.2 step 8) | HOST-S-38 |
| Only a participant-started new-home import reuses signed consent | `install_initial_configuration` requires the app's one-shot confirmation bound to catalog revision 0, the initial empty home and plan digest; `LocalApi`, `Mod` and ordinary `install` never use it; continuing-home imports call `install_existing_configuration` and `Confirm::install` (4.3, 12.1; app 7, 9.4.1) | configuration import replay and caller tests |
| A manager only reduces on its own | reads and the three reductions are the only acting functions; each addition is an `Ask` that only the app decides; a manager-started install asks whenever its plan changes a mod, and a plan of only `Unchanged` entries installs nothing, asks nothing and follows nothing (6.10, 12.1; app 17.3) | HOST-S-41 to HOST-S-44 |
| A manager acts only while it holds the grant | the grant check at each function and again before each effect; pending requests dropped when it loses the grant (6.10) | HOST-S-45 |
| A failed manager call changes nothing | manage effects join the chain only on the manager's success (6.10) | HOST-S-46 |
| A manager holds at most one request in the consent view | one pending request per manager (6.10); it may ask again after an answer, until the participant withdraws `Manage` | HOST-S-44 |
| A manager reaches no identity, signature or consent answer | `watane:host/manage` has no such function; the host never signs; only the app answers `Confirm` (W35) | review rule |
| A network grant is bounded | HTTPS only: named `Http` grants use the exact host list; separately approved `HttpAny` resolves once, requires every answer to be public by 6.14, dials a checked address with TLS against the original name and no proxy, and uses preview fakes only (6.8, 19.4) | HOST-S-27 |
| A followed read is narrow | explicit-follow provenance, checked address and base path (6.14) | P21 host tests |
| An environment grant is narrow | each read checks the live prefix and protected-name registry; previews have only fixture values (6.15) | P22 env contract tests |
| A request scope belongs to its caller | current inbound Call frame and approved caller scope, empty otherwise (6.15) | P22 scope contract tests |
| A preview never holds participant data | mode fixed in `home.json`; one host per home (3.1) | HOST-S-2, HOST-S-3 |
| No path escapes `ui/` | path rules and canonical prefix (8.3) | pages |
| A mod cannot widen `claude` past its launch | the grammar and one argument per value; `--restricted`; fixed flags; closed subagent keys; the host owns stdin; the `initialize` and `init` checks (19.3). Files: `src/agent/claude/launch.rs`, `init.rs`, `control.rs`, `run.rs` | agentic-harness cases 12 to 17 |
| A mod cannot run a denied skill by name | `slash-command` (19.3). File: `src/agent/claude/control.rs` | agentic-harness case 11 |
| A failing check cannot let a tool run | `onFailure: block` confirmed in `initialize` (19.3). Files: `init.rs`, `control.rs` | agentic-harness cases 10, 14 |
| "Safe" cannot widen the mode | a check is answered `none` or `deny`, never `allow` (19.3). File: `control.rs` | agentic-harness case 15 |
| Writes cannot plant code that runs later | the protected paths of the host's `--settings=` (19.3). File: `run.rs` | agentic-harness case 18 |
| No mod sees a credential that the app or the host holds | tokens, keys and the `claude` path only through `AccountSource`; MCP tokens on fd 3; handle names, not handles (19.4, 19.5); the protected reads of 19.3 (deny rules, relative file-tool allows and no bare one, no `allow` answer outside the workspaces by path or pattern). Files: `src/agent/https_stream.rs`, `src/agent/tools.rs`, `src/agent/claude/launch.rs`, `run.rs`, `control.rs`, app account files | HOST-S-63, HOST-S-67, HOST-S-68; `tests/it/https_stream.rs` |
| A plan token goes only to OpenAI's agent endpoints | the account binding of `openai`, the forbidden headers, no redirects (19.4); the preview binds the fake token to loopback with TLS name verification (19.9). Files: `src/agent/https_stream.rs`, `src/agent/https_stream/preview.rs` | agentic-harness case 19 |
| A judge key goes only to its judge | the binding of `judge`: identity, value, one origin parse, `POST`, `[http]`, no redirects, `no-account` (19.4). File: `https_stream.rs` | agentic-harness cases 19, 33 |
| A mod in the middle gains no authority | consent per origin client, carried with the chain by identity (19.7); a subscriber is its own origin client (19, Terms); the grants and the origin client checked again at apply (19.6); the firing-origin read confers no authority (19.6); a toolset consent covers only the functions it named, and `remove` or a `grant` of `Manage` drops that mod's names from it (19.5, 4.4); `remove` leaves no timer carrying the removed mod (4.4); a tool on borrowed authority opens no handle, stream or timer (19.5, Borrowed authority). Files: `src/agent/consent.rs`, `src/agent/mod.rs`, `src/runtime/call.rs`, `src/runtime/events.rs` | HOST-S-61, HOST-S-62, HOST-S-65, HOST-S-66, HOST-S-68 |
| A stream has one consumer and cannot starve the host | consumer rules, byte budgets, the lag clock and the deferral backstop (19.2). File: `src/agent/streams.rs` | agentic-harness cases 36, 51, 58 |
| A repeated call changes nothing | job keys and numbered items (19.5, 19.2). Files: `tools.rs`, `streams.rs` | `tests/it/streams.rs`, `tests/it/agent_tools.rs` |
| An ask shows the tool call that will run | the host serializes each `ask` and `check` from its own parsed value, with the call's `tool_use_id` and `expires-at`; no `claude` line passes as a host item (19.3). File: `control.rs` | `tests/it/claude.rs` |
| A rolled-back call has no outside effect | requests and stream effects ride up the chain and apply only after its durable commit; a deferred or failed call drops its own and those of the calls nested in it (19.6). File: `src/runtime/call.rs` | agentic-harness cases 21, 36; HOST-S-53 |

Not protected (spec §6): another program of the same user, which can read
the home and call `/call` or `/events` with a forged `Origin`, and can write
`runs/pids` naming a live group leader of that user with its true start time
and boot id, which the host then kills at open, or plant `runs/` as a link to a
folder it controls after the cleanup, or mount a file system under `runs/`
that the cleanup walks or that stalls it (3.1 step 3), or build a tree under `runs/` deeper than about 10,000 levels,
which can overflow `remove_dir_all` in the cleanup at open (same user, outside the
mod sandbox; accepted); a
compromised OS; a fault in Wasmtime; a privileged network change that adds
`::1` after a host started without it (8.1): `[::1]:<port>` is then free for
another program until the host restarts. For the agent layer (agentic-harness TECHNICAL
14): the kernel is known by its slug; the host does not pin its publisher;
`claude` itself within its limits; a prompt injection within what a
launch allows; an allowed command word that the list of 19.3 misses, or a
package-runner word that runs the project's own scripts, inside the shell
grant's sandbox only; an allowlisted domain may resolve to a local address,
which the participant must block in her network list (`V27`); the judge account
reaches any `POST` path of the origin the
participant entered; plan usage; a launch is as safe as the grant, and the
grants are the participant's (W38, W39). The protected-reads answer rule
(19.3) checks a file tool's path when `answer` is called; a link swapped
between that check and the moment `claude` opens the file (by a sandboxed
`Bash` under the shell grant, or another program) is not caught there, and
the deny rules of the host's `--settings=` are the limit (accepted by the
product owner). Resource use under a compromised
`claude`: a process that keeps `claude`'s
stdout open and never ends it (a `setsid` grandchild) keeps that run's reader
thread, pipes and run folder until it exits; the stream itself still ends at a
cancel, disable or app quit (accepted by the product owner). One
stream's kept ask input (up to 64 asks of up to 4 MiB) can hold its origin
client's whole 128 MiB budget, so the owner's other streams get `full` and end
`lagging` (accepted by the product owner). And each `claude` stdout line takes the host's chains gate
and sums the pending pushes of every chain in flight, so a mod that keeps many
chains with many queued pushes makes every line slower, and an apply that holds
the gate delays them; a running per-origin total of pending push bytes would
make it constant time. A cost, not a wrong decision.

Also accepted, not protected (deputy decisions):
a picked workspace path that another same-user program changes after the last
canonical check, while a consent waits (19.3, Protected paths);
a failed `timers_removed` inside a running host (a redb write fault, no crash)
leaves timer rows that a reinstall of the same identity inherits until the next
open sweeps them; a mod update that races a queued tool dispatch gives a
generic error instead of `unknown-tool` (19.5; the call is still refused); a
judge key stays in use after `claude-code` is withdrawn (it still goes only to
its judge), and a caller that holds a key learns which granted host is its
judge origin; a different local package with the same slug is the same
identity (4.1), so after Storage is approved again it can recover the records
that a `remove` kept (4.2 step 6); the home lock may close just before the
database when a thread holds the database past the host at process exit and a
restart follows at once; a dangling `scripted-responses.json` symlink reads as
no script, and by design (19.9) a request without `account: "openai"` to
`api.openai.com` still goes to the real host, with no token; the response
headers `openai-organization`, `openai-project` and `set-cookie` of
`api.openai.com` reach the mod (account identifiers, not credentials; a mod
cannot send `Authorization` or `Cookie` on `https-stream`; the fix, if ever: drop them in
`head_item`); extra request headers on `POST /v1/responses` pass (the host
sends only the checked route; an allow list would close it); a request body can
start OpenAI work that outlives the stream (plan usage); underscore header names
are not refused (no proxy sits in the host's client).

## 16. Provides to other subsystems

Realises: – (what host offers the other subsystems)

| To | Item |
|---|---|
| `app` | `Host::open` with `Mode::Home { app: Some(..) }`; the `Confirm` trait, `InstallRequest`, `Answer`, `Requester`; `plan`, `install`, `mods`, `get`, `enable`, `disable`, `remove`, `grant`, `revoke`; toolsets and tokens; `serve(port, extra_api)`, `Served::{page_url, mcp_url}`; `PlanEntry`, `InstalledMod`, `MissingProvider`; `default_home`; `DEFAULT_PORT`; the re-exports `watane_pkg`, `watane_log` (no direct dependency needed) |
| `app` | Existing items, nothing added: toolset UI = `mods()` + `functions(local)` (no subscription export), entries `<local>:<interface>.<function>`; give back a withheld grant = app's consent view, then `grant` (4.4); "replaces" = `Change::Update`; "derived from" = `InstalledMod.origin` |
| `app` | the page origin `http://<local>.localhost:<port>/` to load as a top-level view, on `127.0.0.1` and `::1` (8.1); CSP `frame-ancestors 'none'`; close a mod's view on disable or remove; `<home>/app/` reserved (3.1); `extra_api` routes set their own body limit (8.1) |
| `dist` (through `app`) | `Source::Release { package: Package, entry: Entry }` for `plan`, as `Fetched` gives them; `MissingProvider.release` (a `ReleaseRef`) to fetch; `InstalledMod.release` (a `ReleaseRef`) to compare with updates and withdrawals; `<home>/dist/` and `<home>/log/` reserved (3.1) |
| `app` | `Confirm::{manage, reduced}`, `ManageRequest`, `RequestId`, `Ask`, `ManageOutcome`, `Reduction`, `Requester::Mod` (12.1); install with `Requester::Mod(by)` for a manager's install and update (6.10) |
| `app` (W37) | `Confirm::installed`, `Installed` (12.1): one call after each install that wrote the catalog, any requester |
| `dev` | the manage fakes of 6.10 under the `Fakes` key `watane:host/manage`; `Outcome.manages`, `ManageRecord` (2.6); `HOST_WIT` with `manage` |
| `dev` | the program `watane` (12.2), `Ready`, `RunInfo::read`, the local API (11), `default_home`; `Harness`, `Fakes`, `Outcome`, `EventRecord` (2.6; `FunctionInfo` joins HOST-S-5); `HOST_WIT` for `wit/deps/watane-host/`; `WATANE_JS`; the JSON encoding (6.9); the CSP rule that a page has no inline script (the template must load its script from a file). The HOST-S-11 cut lists deferred Harness items. |
| `pkg` | the `watane:host` interfaces of 19.1 as imports and exports, for pkg's import check (pkg 4.5): imports `streams`, `claude-types`, `claude-code`, `claude-code-shell`, `claude-session`, `https-stream`, `agent-tools`, `timers`, `caller.identity`, and `host-info` (19.1, the row of pkg 4.5); exports `stream-sink`, `stream-producer`, `timer-sink`; the grants `ClaudeCode`, `ClaudeCodeShell` (the WIT `grant` variant of 6.4) |
| `app` | `Confirm::{accounts, consent}` (one consent method for the three consents), `AccountSource`, `JudgeAccount`, `AccountError::{NoAccount, Unavailable}`, `Account::{OpenAi, Judge}`, `Consent` (with its `what` text as the key), `ConsentRequest` (`origin`, `via`, `consent`, `profile`, `functions`), `ConsentAnswer`; `Host::{withdraw_consent, account_changed, profile_manager_leases, end_profile_manager}`; `judge_origin`; `InstalledMod.consents`; the reserved `<home>/app/accounts/` is the app's (3.1) |
| `dev` | `Outcome.requests`, `RequestRecord`, the harness fakes of 19.1; `HOST_WIT` with the new interfaces; `watane.js` with the host-owned `/channel` connection; the `claude` argument and stdin rules of 19.3 for `fake-claude`; the account binding of 19.4 for `ScriptedResponses`; `Host::set_fake_claude`, `Host::set_fake_agent_access`, and the preview `--fake-profile-*-answer` flags; `watane --preview .. --fake-claude <path>`; debug-only `Host::set_test_net(TestNet { routes, root_pem })` (19.9) |
| the agent layer mods (W38) | the interfaces of 19.1 to 19.8; `caller.identity()` values; the grants `claude-code`, `claude-code-shell` |

The re-emit pattern for mods of other capabilities (C6 of the collective-stack
ledger): an event reaches the subscribing mod's subscription export only, never
that mod's pages (9.2 step 5, 8.5). For its pages to follow the event, the
subscriber re-emits an event of its own from that export. Its world exports the
provider's `mods:<provider>/events` interface (a subscription, with `deps.json`
naming the provider and the `Subscribe` grant) and imports its own `events`
interface (an outlet). No state write is needed for the event to reach its
pages; the fixture writes state only so its test can wait for `changed` (9.2
step 6). The fixtures `beacon` and `follow`, `tests/it/follow.rs`, and
`tests/fixtures/mods/follow/tests/reemit.json` show it; the JSON contract also
runs with `watane-dev test`. The host integration test pins the full
provider-to-importer-to-page path. The `watane-dev test` contract pins only the
importer's subscription delivery and re-emission: its single-mod harness
injects the provider event and does not serve a page.

## 17. Needs from other subsystems

Realises: – (what host needs from the other subsystems)

From `pkg`, as `../pkg/TECHNICAL.md` sections 3 to 8 give it; the host
uses nothing else:

```rust
Slug, Version, InterfaceName /* namespace() package() interface() version() satisfied_by() */,
PackageId, PublisherKey /* from_bytes([u8; 32]) */, ReleaseRef, Provider, Grant /* same_authority() */;
// each: Display, serde (text, or pkg's form for Provider and Grant), Clone, Eq, Ord, Hash
Mod::read(dir) -> Result<Mod, ModError>;  mod.check_component() -> Result<(), ModError>;
mod.{slug(), version(), name(), summary(), http_hosts(), origin() /* Option<&ReleaseRef> */, world(), grants()};
mod.logic() -> Option<PathBuf>; mod.page() -> Option<PathBuf>;   // a part exists when Some
World { exports, events, collects, calls, subscriptions: Vec<InterfaceName>, storage: bool, http: bool, manage: bool }
pack(dir, false) -> Result<Package, PackageError>;
package.{id() -> PackageId, unpack(dest) -> Result<Mod, PackageError>};
RELEASE_KIND; Release::decode(&[u8]) -> Result<Release, ReleaseError>;
release.check(&Mod, &Package) -> Result<(), ReleaseError>;   // Mismatch { field }
```

Errors are shown by their `Display` text. `Grant::same_authority` is
in pkg; the host needs it.

From `log` (its section 2): `Entry` (built only by `Entry::decode`
or `Log::append`) with `author()`, `kind()`, `body()`; `PublicKey::as_bytes()`,
whose `Display` is pkg's `PublisherKey` text; `Log::{open, append, identity}`
in tests (13.2).

from `pkg`, `Grant::ClaudeCode` and `Grant::ClaudeCodeShell`
(text `claude-code`, `claude-code-shell`; JSON `{"kind":"claude-code"}`,
`{"kind":"claude-code-shell"}`; ordered after `Manage`; release CBOR `[5]`
and `[6]`; release grant limit 85 after P16) and `World` flags for the new imports and
the three exports, among them `World::host_exports` (pkg 4.5, 5.1, 7.2, 8).
The annotations of 19.5 come from WIT doc comments only (pkg question 21):
pkg adds no `[tools]` table. From `app`: `Confirm::consent` and
`Confirm::accounts` with an `AccountSource` (19.4, 19.7; app 19), which owns
the consent words, the consent view, Sign in with ChatGPT, the account files
`<home>/app/accounts/openai.json` and
`<home>/app/accounts/judge/<provider mod id>.json`, and the `claude` binary
setting. P16: app supplies `FollowedKeySource` for public keys, optional bases and compromised flags from `Dist::followed()`; no host to dist dependency. Pkg appends `FollowedKeys` with release tag `[7]`.

From `dev` (18): the programs `fake-claude` and `scripted-responses` for tests
(no watane crate links `watane-dev`, spec §2).

From `app`: an implementation of `Confirm` (with `manage`
and `reduced`, app 17), and routes for `dist` under `/api/`. From `dist`: nothing directly.

## Not designed yet

Nothing beyond the entries of the sections of each capability.
