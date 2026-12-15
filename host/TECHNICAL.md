# host: technical specification

How `host` does what `FUNCTIONAL.md` says. Requirement ids `HOST-F-<n>`
refer to `FUNCTIONAL.md`. `spec/TECHNICAL.md` sections are cited as
"spec §n". Where this file and `spec/` differ, section 18 says why.

## 1. Crate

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
watane-log = { path = "../log" }            # added in stage 8 (section 15)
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
# step 11 (19): A2 added the tokio feature `process` and a process-group crate. A4 (19.4) added
# the HTTPS client of `https-stream`: one HTTP/1.1 connection per stream, made of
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
test-streams = []                            # step 11 (19.9): test source, held consumer, clock and writer stats for streams; tests only (A1)

[dev-dependencies]
tempfile = "3"                               # test homes; Harness uses getrandom
reqwest = { version = "0.12", default-features = false, features = ["json", "stream"] }
tower = { version = "0.5", features = ["util"] }
rcgen = "0.14"                               # A4: the certificates of the test server of `https_stream.rs`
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
| `src/runtime/reader_stream.rs` | S460 provider reader channels, page presence, bounded write and end notifications (6.6) |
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
| `wit/host.wit` | the `watane:host` package (section 6.4; step 11: 19.1) |
| `src/agent/mod.rs` | the host functions of `streams` and `timers` at the call (19.2, 19.6), the effects of a chain and their application after its commit |
| `src/agent/streams.rs` | H1: stream table, FIFO per consumer, batches, backpressure, ends (19.2) |
| `src/agent/claude/` (`launch.rs`, `run.rs`, `control.rs`, `init.rs`, `mod.rs`) and `src/agent/accounts.rs` | H2: launch parsing, flags, the process, stdin and stdout, `initialize` and `init` checks (19.3) |
| `src/agent/https_stream.rs` | H3: `https-stream.start` at the call, one HTTPS connection per stream, SSE splitting, idle timeout, the account `openai` with its consent, the live-stream table for withdrawal, sign-out and a lost grant (19.4) |
| `src/agent/https_stream/preview.rs` | checked OpenAI streams through the preview's loopback fake (19.9) |
| `src/agent/timers.rs` | H7: timers per mod in host state (19.6); H5 effects are in `src/runtime/call.rs` |
| `src/agent/consent.rs` | consents per origin client in `installed.json` (19.7) |
| `src/agent/tools.rs` | H4: the handles, their toolset consents, tokens and jobs (19.5) |
| `tests/*.rs`, `tests/fixtures/` | section 13 |

## 2. Public API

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
    /// Step 5: a plan in which each bind replaces the pinned provider of one consumer (4.5).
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
    // step 11 (19.4, 19.7, 19.9)
    pub fn withdraw_consent(&self, local: &LocalName, consent: &Consent) -> Result<(), HostError>;
    pub fn account_changed(&self, account: &Account);
    pub fn set_followed_keys_fixture(&self, path: &Path) -> Result<(), HostError>; // preview only; [] by default
    pub fn set_followed_read_fixture(&self, path: &Path) -> Result<(), HostError>; // preview only; decoded files in memory
    pub fn env_names(&self, prefix: &str) -> Vec<String>; // P22: current filtered names; no values
    pub fn set_env_fixture(&self, path: &Path) -> Result<(), HostError>; // P22: preview only, before serving
    pub fn set_fake_claude(&self, program: &Path) -> Result<(), HostError>;   // a preview only
    #[cfg(all(watane_dev_profile, debug_assertions))]
    pub fn set_test_net(&self, net: TestNet);
    #[cfg(feature = "test-streams")]   // 19.9, stage A1
    pub fn test_stream(&self, consumer: TestConsumer) -> Result<TestStream, StreamError>;
    #[cfg(feature = "test-streams")]
    pub fn set_test_clock(&self, clock: TestClock);
    #[cfg(feature = "test-streams")]
    pub fn test_stats(&self) -> TestStats;
    #[cfg(feature = "test-streams")]   // 19.9: S103 review r1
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
pub fn judge_origin(text: &str) -> Result<String, HostError>; // step 11 (19.4)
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
// host's own calls, step 11: 19.1); `caller.identity` returns the caller's identity text (19.1).
// In 0.2.0, `caller.self-identity` returns the executing mod's installed identity,
// also in its own timer firing. It reveals no origin client.
```

### 2.4 Catalog types

Types of `pkg` and `log` keep their own serde forms (section 17). A release
is named by its `ReleaseRef` text `<publisher key>/<slug>@<version>`; the
host does not store a log entry id in its installed catalog. A configuration codec in dist uses entry ids only while checking exact pins; `Source::Release` carries the verified entry during a plan. An identity is pkg's `Provider` text (4.1).

```rust
pub enum Source {
    Folder(PathBuf),                                  // a built mod folder; local, unsigned
    Release { package: Package, entry: Entry },       // a package and its signed release entry (stage 8, section 5.2)
}

pub struct Plan { /* private: entries, missing, staging dirs, catalog generation, digest */ }
impl Plan {
    pub fn entries(&self) -> &[PlanEntry];             // install order: providers first
    pub fn missing(&self) -> &[MissingProvider];
    pub fn digest(&self) -> [u8; 32];   // BLAKE3 of canonical plan content below
    pub fn initial_digest(&self, withhold: &[(LocalName, Grant)]) -> [u8; 32]; // 4.2, 12.1
    pub fn needs_confirmation(&self) -> bool;          // section 12.1
}
// Serialize as {"entries":[PlanEntry], "missing":[MissingProvider]}. Drop removes the staging dirs.

pub struct PlanEntry {
    pub local: LocalName, pub identity: String, pub slug: Slug, pub name: String,
    pub summary: String, pub version: Version, pub publisher: Option<PublisherKey>, // None: local
    pub package: PackageId, pub release: Option<ReleaseRef>, // None: local
    pub origin: Option<ReleaseRef>,                          // mod.toml [origin] release
    pub change: Change, pub grants: Vec<Grant>, pub new_grants: Vec<Grant>,
    pub object_methods_without_gone: Vec<String>, // pkg 4.7; consent warning for makers and holders
    pub request_scopes: BTreeMap<String, String>, // proposed signed release or local checked package
    pub installed_request_scopes: BTreeMap<String, String>, // Update: installed release/package; else empty
    pub providers: Vec<LocalName>,
    pub edges: Vec<PlanEdge>, // exact requiring interface and selected provider
    pub binds: Vec<Bind>,                                    // step 5: the binds in force for this entry (4.5)
    pub optional_grants: Vec<String>,                  // verified pkg mark keys, empty for an old release
    pub affected_by_withheld: BTreeMap<String, Vec<LocalName>>, // Grant::optional_mark() key (pkg 4.2) to affected dependents
    pub kept_state: bool,                                    // 4.2 step 6: a `New` entry whose identity's state was kept (S118)
    pub kept_folder: bool,                                   // P16: identity has a kept root; consent must name existing files
}
pub enum Change { New, Update { from_version: Version }, Unchanged }
// JSON: {"kind":"new"} | {"kind":"update","from_version":"0.1.0"} | {"kind":"unchanged"}

// Clone, Debug, PartialEq, Eq, Serialize, Deserialize; re-exported at the crate root.
pub struct Bind {                 // step 5 (4.5); also Deserialize
    pub consumer: String,         // identity of the consumer: "<key>/<slug>" or "local/<slug>"
    pub provider: Provider,       // the provider that deps.json names; pkg's serde form {"slug","publisher"}
    pub to: String,               // identity of the picked mod, same slug
}

pub struct PlanEdge { pub consumer: LocalName, pub interface: InterfaceName,
    pub required: Provider, pub selected: LocalName }

pub struct MissingProvider {      // also Deserialize
    pub provider: Provider, pub version: Version,   // what a Call or Subscribe grant needs
    pub release: Option<ReleaseRef>,                // `<publisher>/<slug>@<version>`; None for a local provider
    pub needed_by: String,                          // identity
}

pub struct InstalledMod {         // also Deserialize; fields as in PlanEntry
    pub local: LocalName, pub identity: String, pub slug: Slug, pub name: String,
    pub summary: String, pub version: Version, pub publisher: Option<PublisherKey>,
    #[serde(default)]
    pub object_methods_without_gone: Vec<String>, // pkg 4.7, retained for binds-only plans
    pub package: PackageId, pub release: Option<ReleaseRef>, pub origin: Option<ReleaseRef>,
    pub enabled: bool, pub has_logic: bool, pub page: Option<String>, // URL once served and has ui/
    pub grants: Vec<GrantState>, pub links: Vec<LinkView>, pub error: Option<String>,
    pub request_scopes: BTreeMap<String, String>, // P22: checked installed release/package; authority only with granted Call
    #[serde(default)]
    pub binds: Vec<Bind>,         // step 5 (4.5); [] when none
    #[serde(default)]
    pub picked_folder: Option<PathBuf>, // P16: native view, even when access is withdrawn
}
pub struct GrantState { pub grant: Grant, pub granted: bool }
pub struct LinkView {
    pub kind: LinkKind /* "call" | "subscribe" */, pub interface: InterfaceName,
    pub provider: Option<LocalName>, pub provider_interface: Option<InterfaceName>,
}
```

### 2.5 Runtime and tools types

```rust
pub struct Limits {
    pub memory: usize, pub depth: u32,
    pub key_bytes: usize, pub value_bytes: usize, pub call_write_bytes: usize,
    pub quota_bytes: u64, pub hops: u8, pub deliveries: usize,
    pub outbox_events: usize, pub outbox_bytes: usize,
    pub effect_entries: usize, pub effect_bytes: usize,
}
impl Default for Limits { /* section 6.2 */ }

pub struct FunctionInfo {
    pub interface: InterfaceName,       // "mods:shelf/items@0.1.0"; .interface() is the short name
    pub name: String,                   // "add"
    pub params: Vec<(String, String)>,  // name, WIT type text
    pub result: Option<String>,         // WIT type text
    pub docs: Option<String>,
}

pub struct Token(String);               // "wt_" + 43 base64url chars; as_str(), id()
pub struct TokenId(String);             // 16 hex chars
pub struct TokenInfo { pub id: TokenId, pub toolset: ToolsetName, pub handle: Handle }
```

### 2.6 Harness (contract tests for `dev`)

An async stream fake with an empty chunk is refused as `fake stream chunk must not be empty`; a finite stream may contain nonempty text or hex chunks.

```rust
/// Interface without version ("mods:shelf/items") -> function -> JSON result.
/// Step 9: a collect is faked under the mod's own outlet ("mods:menu/menu").
pub type Fakes = BTreeMap<String, BTreeMap<String, Value>>;

pub struct Harness { /* private: Arc<Host> on a temporary preview home, LocalName, Fakes */ }
impl Harness {
    /// Installs the built folder alone in a new temporary preview home.
    /// Call imports use fakes; subscriptions need no installed provider.
    pub fn open(built_mod: &Path, fakes: Fakes) -> Result<Harness, HostError>;
    /// A top-level call as `Caller::Page`, on a new 16 MiB stack thread.
    pub fn call(&self, function: &str, args: Value) -> Result<Outcome, CallError>;
    /// A preview-only top-level call with a named local caller and optional approved scope.
    pub fn call_as(&self, function: &str, args: Value, caller: &str, scope: Option<&str>) -> Result<Outcome, CallError>;
    /// Invoke a subscription export as mod:<provider slug>, using its short interface name.
    pub fn deliver(&self, function: &str, args: Value) -> Result<Outcome, CallError>;
    /// Close and reopen the same disposable home, keeping its installed mod and fakes.
    pub fn restart(self) -> Result<Harness, HostError>;
    /// P17: the asks that the `identity-sign` fake received, in call order.
    pub fn identity_sign_asks(&self) -> Vec<IdentitySignAsk>;
}
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome { pub value: Value, pub events: Vec<EventRecord>, pub manages: Vec<ManageRecord> /* step 10 */,
                     pub requests: Vec<RequestRecord> /* step 11 (19.1) */ }
#[derive(Debug, Clone, PartialEq)]
pub struct EventRecord { pub interface: InterfaceName, pub function: String, pub args: Value /* object by name */ }
/// Step 10: a reduction or request of `watane:host/manage` (6.10), e.g. "disable", {"local":"weather"}.
#[derive(Debug, Clone, PartialEq)]
pub struct ManageRecord { pub function: String, pub args: Value /* object by name */ }
/// Step 11: a request of 19.6 (e.g. "timers.after", {"id":"t","delay-ms":5}); same shape as `ManageRecord`.
#[derive(Debug, Clone, PartialEq)]
pub struct RequestRecord { pub function: String, pub args: Value /* object by name */ }
```

P22: Harness starts with an empty fixture environment, never the process environment. A `watane:host/env` fake may supply `get` as a JSON string or null and `names` as a JSON array of strings; absent fakes use the empty fixture. The fake gives one result for every `get` name, so present and absent key behavior uses `serve --env-fixture`. Without a caller fixture, Harness `call` is a page call with no mod caller scope. `call_as` supplies a local caller identity and approved scope for one test call. A preview may instead load `--caller-scope-fixture <file>`, a JSON object keyed by provider local name with `{ "caller": "<local name>", "scope": "<text>" }` values (scope optional). The fixture makes a page call to that provider report `mod:<caller>`, identity `local/<caller>` and exactly the scope supplied; it grants no other authority and never applies to a home.

P16: a `watane:host/picked-folder` fake accepts `list`, `read`, `write`, `remove` and `rename` with the WIT result shape of 6.13. With no fake, Harness uses its disposable preview root. Fake operations do not touch a participant home; F-MAKE-3 can assert a refused path and a granted read.

P21: a `watane:host/followed-read` Harness fake supplies `get` as `{"ok":{"status":200,"body":[...]}}` or any 6.14 error. An absent fake returns `not-eligible`; it never opens app, dist or the network.
P16: a `watane:host/followed-keys` fake may supply `list` as `{"ok":[{key,location,compromised},...]}` or `{"err":"no-app"|"unavailable"}`. With no fake the preview Harness returns `{"ok":[]}`; it never opens app or dist.
P17: a `watane:host/identity-sign` fake maps `own-public-key` to `{"ok":"<key>"}` and `sign` to `{"ok":{"asker":"<transport identity>","signature":[<64 u8 values>]}}`; either function may also give `{"err":"<e>"}` for any value of the 6.12 `error` enum. No fake means `no-identity` for both. The fake receives the transport-derived asker, exact purpose and bytes; it never opens app or log.

The 0.2.0 Harness runs a durable library timer only with an explicit
`watane:host/timers.firing-origin` fake. An attempted `wf:` or `wc:` timer
without it traps promptly with a message naming that fake, so a later rejoin
cannot wait forever on a check timer that the Harness never scheduled.

`Harness` is `Send`; `call` can run on any thread. Each `open` creates a
directory with a random name under `std::env::temp_dir()` using `getrandom`,
then uses the preview `Host::open` and `install_folders` path. State starts
empty, and simultaneous harnesses never share a home. Drop closes the host
before removing the directory. An open failure also removes the directory.
The doc-hidden `home()` accessor exposes its path for cleanup tests.
No server listens. Events are recorded in emission order instead of published
to the page bus. A failed call returns only its `CallError`, commits no state,
and records no events.

`Harness::functions` waits for a later slice. `deliver` accepts only functions
of `world().subscriptions`, commits on success and records emitted events
under the same rules as `call`. A fake returns its JSON converted to the
import's result type. A conversion mismatch is `trap` naming the function.
A function with no fake fails with `trap`, "no fake for
<interface>.<function>". The network import will deny every request.

Step 10: the import `watane:host/manage` is faked as 6.10 says, under
the `Fakes` key `watane:host/manage`; its reductions and requests are
recorded in `Outcome.manages`.

Step 9: a collect of the mod under test returns the JSON of its fake as
the whole joined list, converted like a call fake; with no fake it returns
the empty list, because a home with no subscriber answers so too. In an
async-model world the fake is still the bare joined list; the guest receives
`ok(list)`, or `ok([])` when no fake is present. `deliver`
of a collect function (a subscription export) returns the mod's own answer
in `Outcome.value`.

> 0.2.0: The Harness calls async exports, awaits byte-list futures, reads
> byte streams to their end, and supplies finite future and stream fakes for
> async call imports. Its `wasi:http/client` fake is the `send` result under
> that key: `{"status":200,"headers":{},"body":["ab","cd"],"read-error":true}`.
> Each body element is a separate frame (text or a byte-number array); the
> optional `read-error` fails the read after the last frame. An absent fake
> refuses the request before network access. dev 8.1 writes the results in
> its own forms.

## 3. Home

### 3.1 Layout

```text
<home>/
  home.json        {"watane_home":1,"mode":"home"} or {"watane_home":1,"mode":"preview"}
  lock             empty file; held with File::try_lock while a host has the home open
  run.json         {"watane":1,"pid":4242,"port":47341,"mode":"home"}; exists only while serving
  installed.json   legacy catalog, migrated once into active generation (section 3.3)
  toolsets.json    {"<toolset>":["<entry>", ...]}  (section 10.1)
  mods/<local>/    legacy package tree, migrated once into active generation
  state/state.redb the private state of every mod (section 7)
  folders/        P16: owner-only fixed parent for host-created per-identity roots (6.13)
  staging/         plan scratch; interrupted uncommitted generations removed at open
  generations/<id>/  immutable package tree and its current installed.json catalog
  catalog.current   decimal active package-tree id; install swaps this pointer atomically
  configurations/  reserved for app-owned signed snapshots; host never reads file bodies
  runs/            step 11 (A2): one folder per `claude` run and `runs/pids`; emptied at open (19.3)
  runs.*.gone/     a former `runs/` moved aside at open, then removed (3.1 step 3)
  scratch/         step 11 (A2): scratch workspaces of sessions (19.3)
  log/ dist/ app/  reserved for `log` (opened only by `dist`), `dist` and `app`
  net/             reserved for `net` (step 8, ../net/TECHNICAL.md 4.5)
```

P21 preview: `--followed-read <file>` supplies fixture rows `{key,base,explicit_followed,compromised,files:{path:base64}}`; omitted means no eligible keys. The host answers from those bytes without a socket; a missing file is 404 with an empty body. No test trust root or loopback exemption is in a normal build.
P22 preview: `--env-fixture <file>` supplies only fixture JSON to `Host::set_env_fixture`; omitted means an empty fixture. Home mode and malformed files fail `HostError::BadRequest`. The environment source is selected once at start and never falls back to process variables.
P16 preview: `home.json` retains its existing shape. `--followed-keys <file>` supplies only fixture JSON to `Host::set_followed_keys_fixture`, empty by default; no fixture is written to the preview home.

`host` never reads or writes `log/`, `dist/`, `app/` or `configurations/`. P16 adds only `folders/` as a host-owned name; it is created at open for existing and new homes, with 0700 on Unix or an owner-only ACL on Windows. Open checks `folders/` itself without following links: it must be a directory owned by the participant with 0700 on Unix or an owner-only ACL on Windows; otherwise open fails closed. It retries only recorded `{path,root_identity}` orphans by the no-follow deletion rule of 6.13. A failed cleanup is logged and skipped, never aborts `Host::open` or other mods, and is retried later. The host never sweeps unrecorded roots, even empty ones; a crash between creation and catalog commit can leave an inaccessible root for the person to remove. Every fixture copy of `host.wit` gains the new interface and manager variant; any plan hash that includes `host.wit` must be recalculated. A preview home has none of them (W5); it does have `state/`,
which `Host::open` creates (3.1 step 6). On shutdown, the host releases
`lock` after all other home resources, including the state database, close.
The run marker can disappear earlier (12.2). Closing asks live run threads to
stop. Their process cleanup may finish after the lock is released. On Unix,
the host explicitly unlocks the file because a child between fork and exec
can still hold the same open file description. Children exec or exit and
do not continue doing host work in a forked copy of the process.

`default_home()`: `$WATANE_HOME` if set and not empty, else
`$HOME/.watane`. It does not create the directory.

`Host::open(home, mode, limits)`:
1. Create the directory if absent. Hold `File::try_lock` on `lock` (std,
   Rust 1.89+) before reading or creating the marker; a held lock is `busy`.
2. If no entry other than `lock` exists, create `home.json` for `mode`.
   Else read `home.json`; a missing or unknown file is `bad_home`; another
   mode is `mode_mismatch`.
3. No pointer and no legacy `installed.json`: discard every `generations/` tree (an uncommitted first install); the catalog is empty at revision 0. For a home created before the whole-plan build, migrate `installed.json` and its
   `mods/` tree once into `generations/<tree-id>/`, then write and sync
   `catalog.current`. On every open read only the generation named by the
   pointer, validate its `installed.json` and package files, discard any
   unreferenced `staging/` or `generations/` tree, and rebuild the runtime
   registry from that complete generation. A missing or malformed active
   generation is `bad_home`, never a fallback to an older generation. The
   pointer rename plus parent sync is the commit boundary (4.3). Step 11 (A2): kill the process groups recorded in
   `runs/pids` that are still this home's runs, then delete `runs/` (19.3).
   A record is a pgid with the boot id and the process's start time (Linux:
   `/proc/sys/kernel/random/boot_id` and field 22 of `/proc/<pid>/stat`;
   macOS: `sysctl -n kern.boottime` and `ps -o lstart= -p <pid>`, both run in
   the C locale, since `kp_proc.p_starttime` needs `unsafe`; `lstart` has a
   one-second resolution, so a pid reused within the same second as the
   recorded start is the limit of the check there).
   A group is killed only when the boot id matches and its leader still has
   that start time; a record without them, or with no live leader, is
   dropped unkilled (S100-CAP, item 5). A record is validated before any process
   handle is opened: a pgid of at least 2 and a start time and boot id that parse
   (Linux: a boot id of the form of `/proc/sys/kernel/random/boot_id`, a UUID;
   macOS: a non-empty token); anything else is discarded and logged, and the
   cleanup goes on (review r7, F7.2). `runs/pids` is read as bytes and split
   into lines; each line is parsed into a full record on its own, so a line that
   is not UTF-8 or fails to parse is logged and skipped and the next line is
   still handled; `runs/` is removed only after every line was handled (review
   r8, F8.1 and F8.2; the deputy's ruling). `runs` is opened as a directory
   without following a link (`O_DIRECTORY|O_NOFOLLOW`), and `pids` is opened
   through `openat` on that descriptor, without following a link and without
   blocking (`O_NOFOLLOW|O_NONBLOCK`); a `runs` that is a link, or not a
   directory, is moved aside unread (review r9, F9.1). `pids` is read only
   when it is a regular file, at most 64 KiB; anything else, or the part past
   64 KiB, is dropped with one log line. A bad line is logged as at most its
   first 64 bytes, and at most 16 bad lines are logged at one open; one more
   line gives the count of the rest (adversary S100 pass 13). The 16 lines are
   shared by every log line of the cleanup (bad lines, leftovers, a read error),
   and a repeated record (the same parsed pgid, boot id and start time) is
   handled once. After the records, `runs` (whatever it is) is renamed to
   `runs.<random>.gone`, so `runs/` is free at once whatever it holds, and each
   `runs.*.gone` in the home is removed: a directory with
   `std::fs::remove_dir_all`, which does not follow a link inside the tree,
   anything else with `remove_file`. The time this takes is in step with what the
   same user put in the private home (accepted by the deputy, review r9, F9.2); a
   removal that fails is logged once and tried again at the next open
   (adversary S100 passes 14 and 15). A leader is
   verified as a leader: on Linux, with the pidfd open, field 5 (`pgrp`) of
   `/proc/<pid>/stat` must equal the pid, read with the start time. The check and the signal are one step
   (review r6, F6.3; the deputy's ruling): on Linux the host opens a pidfd of
   the leader, checks the start time and boot id with it open, and sends
   SIGKILL to that exact process through the pidfd (`pidfd_send_signal`), so
   the signal can reach no other process. An open pidfd does not keep the pid
   number from being reused once the process is reaped, so the host does not
   signal the group by its number at open: other members of a crashed run's
   group are left and logged. Where no pidfd exists (macOS, where `lstart`
   also resolves to a second), nothing is signalled at open: the record is
   dropped and the leftover is logged. A leftover process is a lesser harm than
   a signal to an unrelated group. A record is
   identified by its whole line (pgid, boot id, start time); a run removes
   only its own line (review r6, F6.4).
4. Read each installed mod from the active generation with `Mod::read`, compile its `logic.wasm` when
   `logic()` is `Some`, and build the registry (section 6.4). A mod that fails to
   load keeps its record and gets `error`; the host still opens.
5. Recover any timer rows left by an interrupted removal (19.6). Raise
   `run_generation` in the `host` table of state by one (19.1, 7). This creates
   `state/state.redb` at every open, a preview's too.
6. Start the stream worker (19.2) and the timer worker
   (19.6).

### 3.2 Local name grammar

```abnf
local-name = lower *(lower / digit) *("-" 1*(lower / digit))   ; 1 to 24 bytes
lower      = %x61-7A
digit      = %x30-39
```

A local name is a DNS label and contains no `_`, so a tool name
`<local>_<interface>_<function>` splits without doubt. 24 bytes keeps tool
names within the 64-byte tool-name limit of common agent clients.

Derivation for a new mod: a pkg `Slug` already fits this grammar, so take
the slug, truncate it to 21 bytes and trim a trailing `-`. Use it if no
installed mod and no other plan entry has it; else append `-2`, `-3`, ...
and take the first free name.
An update keeps the local name of the installed mod.

### 3.3 Active generation `installed.json`

```json
{
  "watane_installed": 1,
  "generation": 7,
  "mods": [
    {
      "local": "recs",
      "identity": "local/recs",
      "package": "<64 hex chars>",
      "release": null,
      "enabled": true,
      "grants": [{"grant": <Grant>, "granted": true}],
      "folder_binding": {"name":"<32 random hex characters>","device":1,"inode":2},
      "consents": [{"kind": "workspace", "folder": "/Users/a/code"}],
      "links": [{"kind": "call", "interface": "mods:shelf/items@0.1.0",
                 "provider": "shelf", "provider_interface": "mods:shelf/items@0.1.0"}],
      "binds": [{"consumer": "local/recs", "provider": {"slug": "shelf", "publisher": "<key>"},
                 "to": "<other key>/shelf"}]
    }
  ]
}
```

P16: `folder_binding` defaults to null in older rows. It stores a generated name below `<home>/folders`, never a full path, plus `device` and `inode` (the volume serial and file id on Windows). The host resolves the native-only `InstalledMod.picked_folder` path from this binding. It is keyed by installed identity, not merely local name, and remains bound if the import is dropped or the grant withdrawn. A top-level `kept_folders` map (serde default empty) holds `identity -> {name,device,inode}` for roots retained by a keep-data removal; only one root per identity is allowed. An `orphan_folders` top-level list (serde default empty) holds `{identity,binding:{name,device,inode}}` for cleanup retry, never a local name or full path. A new install of the same identity reports `PlanEntry.kept_folder = true` when a kept root exists. It reattaches the identity-checked root only after the new grant is approved. A withheld reinstall retains the root in `kept_folders`, unreachable to the mod; the native installed view still shows its path and delete-data words. An identity mismatch fails closed; no different root is silently substituted.

`generation` is the durable catalog revision in the active `installed.json`. It starts at the initial value 0 and increases on every committed install or lifecycle write. `catalog.current` names the active package-tree id; only an install changes that pointer. A legacy migration commits a noninitial revision even when it imports an empty catalog. The initial-import guard checks this existing revision, not the mod count.
The state table's `generation` raised at each `Host::open` (3.1 step 5) is
`run_generation`; it fences live agent work and is independent of the catalog
number. `optional_grants` on each mod row is a bytewise sorted list of the
verified pkg 4.2 mark keys, default `[]` for old rows. A change only to marks
does not add authority and follows F-INST-7's existing update rule; a new
consent view uses the new verified marks.

`object_methods_without_gone` is the checked pkg 4.7 list kept with each
installed mod. A binds-only plan uses this saved list instead of re-reading the
mod. A catalog written before S524 lacks the field and reads it as `[]`, so a
binds-only plan for such a row shows no object-method warning (R5). No released
catalog before S524 contained mod-defined objects.

The active catalog file is `generations/<id>/installed.json`; legacy
`<home>/installed.json` is read only during the one-time 3.1 migration.
The existing catalog revision is the new-home guard even when the mods array
later becomes empty; no second import marker is kept.

`release` is the `ReleaseRef` text, or `null` for a local mod; the
publisher is the release's. `binds` (step 5, serde default `[]`, so a step 4
file reads unchanged and `watane_installed` stays 1) lists the mod's binds
in the JSON form of `Bind` (2.4), the same in `/api/plan` and `/api/mods`. Recovery checks that its publisher and slug
form the saved identity. It repacks release folders with source included,
so a package that shipped source keeps the same hash (Q26). Local folders
still use `pack(dir, false)`. `consents` (step 11, serde default `[]`, so an older file reads unchanged
and `watane_installed` stays 1) lists the consents the mod holds as an
origin client (19.7; omitted from the file while empty): `{"kind":"workspace","via":"<identity>","folder":"<canonical path>"}`,
`{"kind":"account","via":"<identity>","account":"openai"}`, `{"kind":"toolset","toolset":"<name>","functions":["<local>_<interface>_<function>", ...]}` (the functions the participant consented to, 19.5).
They follow the record's life like grants: kept across an update, deleted by
`remove`. Slug, version, name, summary and origin are
read from `generations/<active-id>/mods/<local>/` at open; they are not repeated here. A lifecycle write (enable, disable, grant, revoke, consent, bind or remove) rewrites the active `generations/<id>/installed.json` in place: serialize with `generation + 1`, write `installed.json.tmp`, sync it, rename over `installed.json`, then sync the generation directory. Only package trees are immutable. An install instead writes the new catalog and package tree under a new generation directory and swaps `catalog.current` (4.3); it also increments the catalog revision once. The active tree id and catalog revision are distinct values.

## 4. Catalog

### 4.1 Identity

A mod's identity is the text of pkg's `Provider` for it:
`<publisher key>/<slug>`, or `local/<slug>` for a mod from a folder. A home holds
at most one mod per identity. Two folders with the same slug are one local
identity: the second is an update of the first.

### 4.2 Plan

`Host::plan(sources)` runs these steps and returns the first error:

1. For each source, get a package: `Folder(dir)` gives `pack(dir, false)`;
   `Release` runs the checks `kind`, `release_body` and `package_hash` of
   section 5.2. A `ModError` or `PackageError` is `invalid_mod`.
2. Create a random parent under `staging/`; unpack into its absent `mod/`
   child. `package.unpack(staging/<16 random hex>/mod/)` gives the `Mod`.
   Remove the parent and its contents when staging ends, including on error. For a
   release, run the check `mismatch` (5.2). Run the import check (5.3).
3. Two identical sources with one identity: `invalid_mod` ("twice in one plan").
   Two different packages for one identity: `plan_conflict`, naming that identity.
4. `change`: no installed mod with the identity gives `New`; the same
   package id gives `Unchanged`; else `Update { from_version }`.
5. `local`: kept for an update; derived for a new mod (section 3.2).
6. `grants` = `mod.grants()` and `optional_grants` = the checked pkg 4.2 marks. `PlanEntry.request_scopes` comes from the proposed signed release or checked local `mod.toml`; `installed_request_scopes` comes from the installed release or package on Update. `new_grants` = the declared grants with no `pkg::same_consent` match among installed grants and their approved scopes (all for `New`). An unchanged Call with a changed scope is new for consent. `Plan::needs_confirmation()` (12.1) and the app offer list use this `new_grants` set; a scope-only update asks. `kept_state` is true when the change is `New`
   and the state database holds the table `s/<id>` of the identity (7) with
   at least one record: data that a `remove` without `delete_data` kept
   (4.4), which reattaches when this install commits. Otherwise it is false.
   A plan never sees a `remove` half done: the removal deletes the data
   before it releases the catalog mutex (4.4), so a plan made against the
   new catalog generation reads the state that remains. It changes no grant:
   `Storage` stays in `new_grants`, and the app says that the data is kept
   (app 6.3).
   `PlanEntry.object_methods_without_gone` takes the checked pkg 4.7 list for
   each supplied maker or holder. For an installed mod included only because
   its binds change, the entry uses its saved `InstalledMod` list (3.3).
7. Links, computed over the catalog as it would be after the install
   (installed mods, with plan entries replacing their identities). A grant
   `Call { interface, provider }` or `Subscribe { interface, provider }`
   carries the publisher that `deps.json` pins (`None` for local). The
   candidates are the mods with slug `provider.slug` and publisher
   `provider.publisher` that have an interface `I` with
   `interface.satisfied_by(I)`: `I` in `world().exports` for `Call`, in
   `world().events` (an outlet) for `Subscribe`. Step 5: when a bind of
   this consumer names `provider` and its `to` is installed or in the plan,
   the candidates are only the mod with identity `to` (4.5). In a preview
   the publisher is not compared: every mod with that slug and interface
   is a candidate (W27).
   - No candidate: add a `MissingProvider` (one per provider and version;
     `release` = `<publisher>/<slug>@<version of interface>` when the
     publisher is set). Two or more: `ambiguous_provider`. One: a link.
8. Refuse a cycle of call links across the whole catalog (`cycle`, with
   the path, first name repeated at the end). Step 9: a subscription link
   to an outlet in the provider's `world().collects` is an edge from the
   provider (the collector) to the subscriber, because a collect calls
   into the subscriber while the collector's lock is held (6.6). Other
   subscription links are no edges.
9. Order the entries topologically by their links (providers first); break
   ties by local name. `providers` lists the linked providers of each
   entry.
10. Record the catalog `generation`.

A plan with `missing` entries is valid for app 9.4 provider resolution, but cannot be shown for final consent or installed. The app closes the graph by fetching `Source`s through dist; host never fetches a channel or package. If the final plan still has `missing`, `install` refuses `missing_providers`. A conflicting bind or two requirements for one identity that cannot both fit returns `plan_conflict` with the consumer and reason.

The digest is BLAKE3 of deterministic CBOR `[catalog_generation, entries, edges]`: entries sorted by local name contain identity, exact package id and release reference, change, every requested grant, its default approval and optional mark; edges sorted by consumer, interface and provider contain the selected binding. For a normal answer the digest excludes withheld choices, which arrive in `Answer::Approve`. For initial configuration import, `Plan::initial_digest(withhold)` is BLAKE3 of the plan digest followed by deterministic CBOR of each withheld pair `[local: tstr, grant: pkg 7.2 grant]`, sorted bytewise by the encoded pair; it binds the exact signed approved set. `Plan::digest()` and `InstallRequest.digest` carry the same 32 bytes. `Approve` returns this digest with the withheld set. The host checks both digest and catalog generation after the answer; a mismatch is `stale_plan` and the app replans. `affected_by_withheld` uses each grant's `Grant::optional_mark()` key (pkg 4.2) and is the transitive reverse dependency set of a grant's provider edge (including its holder), sorted by local name.

Accepted S404 risk: the app echoes the host's digest, so this check adds no independent guarantee beyond the generation check while host forms the view and plan from one `Plan`. S405's one-shot import must derive its digest in app from the verified signed configuration rather than echoing a host-supplied value. A local program of the same OS user that deletes `catalog.current` can make open re-migrate legacy files; this is within spec/TECHNICAL 6's local-home-control limit.

The P22 Call consent carry-over rule is pkg 5.1 `same_consent`, comparing `same_authority` and exact approved scope bytes or both absent. Plan and commit use the same rule; commit applies the participant's `withhold` answer before carrying any old `granted` bit. An updated Call whose scope changed and was withheld stays ungranted, even if its interface version alone would match. Manager requests and the initial configuration import use the same check. The scope is derived from the pinned release, so saved configuration has no new field (12.1; dist 4.1.1).

### 4.3 Install

`Host::install(plan, requester)`:

1. Take the install mutex (one install at a time). If the generation
   changed since the plan: `stale_plan`. If `missing` is not empty:
   `missing_providers`.
2. Confirmation (section 12.1) gives the withheld grants. The initial-configuration path takes `withhold` from the exact signed configuration: for each release, its declared grants minus the signed approved grants. It checks every pair belongs to that entry, and the one-shot app answer binds the plan and withheld set. A changed or substituted entry cannot use this path: the entire plan goes through `Confirm::install`.
3. Granted set of each entry: `New`: `grants` minus withheld. `Update`: apply `withhold` first; carry an old granted grant only when `pkg::same_consent` matches both authority and exact scope, then add newly approved grants. A changed scope withheld by the participant stays ungranted, even if its Call authority matches.
   P16 folder: the existing grant formula carries a held `PickedFolder` binding through confirmed and automatic updates alike. Withholding applies only to a newly imported grant. If an update drops the import, the root remains bound to the identity but is unreachable; a later re-import, once approved, reattaches that same identity-checked root. A first grant with no kept root creates one at commit. A withheld reinstall retains the kept root without access; its `InstalledMod.picked_folder` still shows the kept path. A denied or failed install grants no access; a crash root is an accepted limit (spec 6 R1.3).
4. Materialize all changed packages under a new `generations/<id>/`, copy or hard-link unchanged packages from the active generation, and write its complete `installed.json` with newly calculated links. No mod starts during this work. Package verification is already complete in `plan`; a failed stage returns `stage_failure` naming its mod and leaves the old pointer active.
5. Sync every new file and directory on Unix. On Windows, flush each new file with a writable handle; `File::open` cannot flush a directory, so publish the flushed pointer with a write-through rename. Create the temporary pointer under `staging/` with no-follow exclusive create, sync it, rename it to `catalog.current`, then sync the home directory on Unix. This is the one commit point: a crash exposes the old or the complete new generation, never a partial plan. A pointer sync failure is reported; reopen reads the durable pointer and recovers deterministically.
6. Build and swap the runtime registry from the committed generation, then send reloads and call `Confirm::installed`; return the `InstalledMod` of each plan entry. On restart, 3.1 performs the same registry build. Delete orphan generations after the swap; their cleanup failure cannot undo the install. Dist's follow records stay outside this generation: app 9.4 step 5 follows only after success, and a failed follow does not undo an install.

**Preview install (D002).** When the mode of `home.json` is `preview` (3.1),
step 4 also sets `enabled = true` on every mod the install was supplied (new,
updated or unchanged), in the same `installed.json` write; the write happens when any
`enabled` flag changes even if every package is unchanged. Step 6 then sends
`reload` to the pages of each mod that became enabled and reloads the timers,
as `enable` does (4.4, 19.6). The state of the mod is untouched. A mod outside
the supplied set keeps its flag, one in the plan only through a changed bind
included. A failed plan or install enables nothing: the catalog
is not written. The rule is keyed on the home's mode alone: in a participant
home every install, whoever the requester (`App`, `LocalApi`, a manager), keeps
its consent path and each flag as it was. In a preview a manager's
`request-install` and `request-enable` still fail `refused` ("a preview has no
consent view", 6.10). Accepted cost: a re-serve ends the disable of every mod it
supplies, providers included.

### 4.4 Enable, disable, remove, grant, revoke

Each serializes its catalog write and registry swap under the catalog
mutex. Install serializes confirmation requests separately. A lifecycle
write invalidates an outstanding plan, including while consent is pending.
Install checks the generation again before committing (Q24).

- `disable`: `enabled = false`. The mod gets no call, no tool and no
  delivery; a consumer's call into it fails with `not_granted` ("provider
  <local> is disabled"); its `/events` streams end; its page answers 404.
- `enable`: `enabled = true`; send `reload` to its pages.
- `remove(local, delete_data)` interrupts the mod's active calls, waits for
  their call lock, and only then takes the global removes gate (6.3). After
  getting the call lock, removal drops the mod from
  the registry; the unreferenced package stays in the active immutable tree until the next install builds a new tree. If `delete_data`, it deletes its state
  (section 7) while it still holds the catalog mutex, so that no plan sees
  the new catalog without the deletion (4.2 step 6). The lock order is the
  write transaction first, then the catalog mutex, as in a timer commit
  (19.6). Links to it become unbound; toolset entries stay and give no
  tool; kept state reattaches when the identity is installed again.
- P16 folder API: `Host::grant_folder(&self, local: &LocalName) -> Result<(), HostError>` is app-only after the participant acts in native mod details; it checks declaration (`not_declared`), returns `bad_request` if already granted, and returns `internal` (`HostError::Internal`) for a missing or uncreatable parent. Under the catalog write lock, it rechecks the installed identity, import declaration and grant state against concurrent update or revoke, reattaches an identity-checked kept root or exclusively creates a new one, then grants access; it never replaces a bound root. `Host::grant(local, &PickedFolder)` refuses with `HostError::BadRequest` (`bad_request`). `InstalledMod.picked_folder: Option<PathBuf>` (serde default null) exposes the resolved path to the native app even while withdrawn or absent from the current import; `manage.mods()` omits it. The catalog stores the generated root name and file identity (3.3).
- P16 folder: `revoke(PickedFolder)` cuts off new operations but keeps the root and files bound to the installed identity. `remove(delete_data=false)` keeps them with that identity for reinstall; `remove(delete_data=true)` cuts off access and deletes the folder bound to the installed row by the checked rule of 6.13. A failed deletion leaves an inaccessible orphan keyed by binding and identity for retry at open, never a reusable grant. `grant(PickedFolder)` refuses with `bad_request`; only app-only `grant_folder` reattaches the kept root or creates a root for an identity with none. A manager may withdraw but cannot request this grant.
- `grant` and `revoke`: only for a grant in `mod.grants()`, else
  `not_declared`; they set `granted`. The app calls them in process after
  the participant acted, so the host asks nothing.
- Step 11 (19): `disable`, `remove`, an update and a `revoke` of `ClaudeCode`
  or `ClaudeCodeShell` end the streams and close the handles that depended on
  the mod or the grant, also those whose origin client it is (`gone`; 19,
  Terms; 19.2, 19.5). A disabled mod's own timers wait and a removed mod's are
  deleted (19.6); another mod's timer that carries it as origin client fires
  with its own mod as origin client. After saving the catalog, `remove` rewrites
  the origin of every other mod's timer that carries the removed mod's identity
  to that timer's own mod: a local mod's identity is `local/<slug>`,
  so a later local mod with the same slug has the same identity and must not
  find the removed mod's authority waiting in a timer (S62). `remove`, a
  `grant` of `Manage` and an update whose approval grants `Manage`, drop the names `<local>_…` of that mod (3.2: no `_` in
  a local name) from the `functions` of every stored toolset consent (19.5,
  19.7), in the same write, so that a later mod under that local name, or a
  mod that became a manager, reaches no agent until a new consent (S65).
  `remove` runs in this order: the catalog change, then everything that
  protects authority (the streams end, the timers are rewritten, the state is
  deleted), then the folder; a failure of a later step is reported and undoes
  none of the earlier. An install waits for a `remove` in progress (one lock
  held for the whole removal), so no install sees the name free while a row or
  a stream still carries the removed install.
  `withdraw_consent(local,
  consent)` removes one consent, like `revoke` for a grant, and ends its
  dependent streams and closes its dependent handles (19.7). A consent is
  given only through `Confirm::consent`; the app never writes it.
- Step 10: a manager's `disable` and `withdraw` (6.10) call `disable` and
  `revoke` here, so the same rules hold; it reaches `enable`, `grant` and
  `remove` only through a request that the app decides.

### 4.5 Binds (step 5)

A bind is the participant's pick of a provider (F-BUILD-3, W26). Only the
app makes one: it calls `plan_with` in process after the participant
answered a pick request in the consent view (app 9.7). The local API has no
bind field (section 11), so `/api/install` can never pass one.

`plan_with(sources, binds)` runs 4.2 with these rules:

1. Each bind must name a consumer that is a source of the plan or an
   installed mod, a `provider` that is in that consumer's `deps.json`, and a
   `to` whose slug is `provider.slug`, whose identity differs from the
   pinned identity of `provider`, and that is installed or a source of the
   plan (so a pick always takes effect in the install that confirms it); at
   most one given bind per consumer and `provider`; duplicate or invalid binds
   return `bad_request` naming the bind. Different
   consumers may pick different providers for the same pinned `Provider`.
2. The binds of an entry are the given binds for its identity, then the
   binds of the installed mod with that identity (an update keeps its
   picks), one per `provider`, given ones first. A bind whose `provider` is
   no longer in `deps.json` is dropped.
3. Step 7 of 4.2 uses the bind while `to` is installed or in the plan.
   The usual check holds: `to` must offer each interface that the consumer
   needs (`satisfied_by`), or the provider stays missing. A bind never
   widens a grant: the consumer's grant keeps the pinned `Provider` as its
   key, and `revoke` and `grant` act on it as before. `caller.request-scope()` resolves that grant for the bound `to` when it serves the call; it never exposes the scope to the pinned provider while `to` is chosen. The pick and bind consent show the exact scope text beside the Call, and choosing a different `to` asks again.
4. `remove(to)` deletes every bind whose `to` it is, in the same catalog
   write; the links recompute (4.3 step 5) with the pinned rule, so the
   named provider binds if it is installed. A later install of `to` brings
   no bind back: only a new pick does. `remove` never fails on a link: a
   consumer whose provider now has no candidate or two or more (possible in
   a preview, W27) keeps that link unbound. If the selected provider's actual
   export is incompatible with an async caller's import, the link is also left
   unbound.

`PlanEntry.binds` and `InstalledMod.binds` list the binds in force, so the
consent view shows each one (app 6.2). An entry with the installed package
whose binds differ from the installed ones is `Update { from_version }`
with `from_version` equal to its version (a **bind-only** change), not
`Unchanged`: install step 4 renames nothing for it, and step 6 writes its
new binds. `needs_confirmation` (12.1) is also true for an entry whose
binds differ from the installed ones, so every new bind is confirmed.

## 5. Verification

### 5.1 Folder

`pack` and `unpack` apply every rule of a mod (pkg), with
`check_component`. Rule `parts` gives F-RUN-1: at least one part, at most
one page and one logic part.

### 5.2 Release (stage 8)

`Source::Release { package, entry }` takes a `Package` and an `Entry`. Their
only constructors are the checked decoders of `pkg` and `log`, so the
package bytes parse and the entry's signature verifies before the host sees
them. The host then checks, in this order; the first failure is `verify`
with its check:

| Check | Fails when |
|---|---|
| `kind` | `entry.kind()` is not `RELEASE_KIND` |
| `release_body` | `Release::decode(entry.body())` (the `body`) fails |
| `package_hash` | `body.package` differs from `package.id()` |
| `mismatch` | after unpack, `body.check(&mod, &package)` fails; the message names the field |

The release is `ReleaseRef { publisher: PublisherKey::from_bytes(*entry.author().as_bytes()), slug: body.slug, version: body.version }`.
`mismatch` makes sure the unpacked mod has that slug and version, so the
ref names this package. The plan entry gets this `release` and its
publisher. Withdrawals and forks are checked by `dist` (step 4).

### 5.3 Import check

The host checks the component itself, also when pkg did, because it is the
security core. It reads the import and export names of the compiled
component against `mod.world()`. Allowed imports:

- `wasi:cli`, `wasi:io`, `wasi:clocks`, `wasi:random`, `wasi:filesystem`,
  `wasi:sockets` interfaces at `0.2.x`;
- `wasi:http/*@0.2.x` is not linked; pkg refuses the import at `Mod::read`;
- `watane:host/state@0.1.0` only if `world().storage`; `watane:host/caller@0.1.0`;
  `watane:host/manage@0.1.0` only if `world().manage` (step 10);
  `watane:host/followed-keys@0.1.0` only if `world()` holds `Grant::FollowedKeys` (6.11);
  `watane:host/followed-read@0.1.0` only if `world()` holds `Grant::FollowedRead` (6.14);
  `watane:host/env@0.1.0` only if `world()` holds `Grant::Env` (6.15);
  `watane:host/identity-sign@0.1.0` only if `world()` holds `Grant::IdentitySign` (6.12);
- an interface in `world().events` whose functions each return nothing or a
  `list` in the legacy sync world, or a `result<_, code>` (event) or
  `result<list<T>, code>` (collect) in the async model (pkg 4.5, 4.7).
  Here `code` is `watane:host/refusal@0.2.0.code`; the host checks the
  compiled result shape and refusal code again at load, also when pkg
  admitted the folder: pkg compares only the async flag (R1.3);
- an interface in `world().calls`;
- for 0.2.0, each function of a `mods:*` Call import is `async`, and the matching
  provider export is `async`. A world with a `mods:*` Call import has no
  synchronous callable export: component metadata cannot prove that a sync
  export never reaches the import. Pkg refuses any other shape at `Mod::read`
  or `check_component`, including a binary that disagrees with its WIT. The
  host repeats the caller shape check at load and compares each imported
  function's async flag, parameter types and result types with the installed
  provider's actual export when the link is computed. A mismatched export,
  including a different named host resource, fails link computation with
  `no_function` (404); an unbound link remains `not_granted` at call time
  (6.6, 6.7);
- step 11 (19.1): `watane:host/streams`, `claude-types`, `claude-session`,
  `agent-tools`, `timers`, `https-stream`, always; `agent-access` only for
  the `mods:agent` package; `claude-code` only if
  `world()` holds `Grant::ClaudeCode`, `claude-code-shell` only if it holds
  `Grant::ClaudeCodeShell`; `watane:host/caller` includes `identity` and
  `connection` (the host-owned id for a call on its own page channel).

For 0.2.0, the allowed imports are `watane:host/*@0.2.0` (the same interfaces and conditions as above), the base WASI 0.3 interfaces that a `wasm32-wasip3` guest imports (A3 records the exact list from a template build), `wasi:http@0.3` only if `world()` holds an `Http` grant, and `watane:workflow@0.1.0` under a provider-specific Call grant.

For each callable 0.2.0 host-owned import, host load checks that its compiled
result has the canonical error shape and all `refusal.code` cases of 19.1.
A local WIT copy that cannot encode a refusal is `invalid_mod` before a
linker callback can run; pkg's component check also compares the decoded
async ABI with the declared WIT (pkg 4.9).

Allowed exports: the interfaces in `world().exports` (its calls),
`world().subscriptions`, and the host-only `watane:host/stream-sink`,
`stream-producer` and `timer-sink` (19.1). Anything else is `invalid_mod` with the name. A
world-level function (not in an interface) is never a call.

## 6. Runtime

### 6.1 Engine

One `wasmtime::Engine` per host:
`Config::new().epoch_interruption(true).wasm_component_model(true).wasm_component_model_async(false).max_wasm_stack(1 << 20)`.
Components are compiled from `logic.wasm` at open and at install. No
compiled artefact is written to disk. A component using component-model async,
including an async export, future or stream, is refused as `invalid_mod` at load.

The 0.1.0 engine rule above is retained for its release. The 0.2.0 engine below is implemented in S443 (A3).

**0.2.0 engine** (`spec/design/A1.md`). wasmtime `=51.0.1` with the features
`component-model-async` and `task-group-hook`. The engine turns component-model
async on explicitly; epoch yields are not used (6.3). The guest target is
`wasm32-wasip3`. `wasi:http@0.3` comes through wasmtime-wasi's `p3` feature,
which its documentation calls experimental. The human chose to follow its
advisories and to move to each release that fixes one (S434 7, H1 (a)). A
component with async exports, futures and streams loads; pkg refuses a payload
type that a link cannot carry (6.6 step 5, pkg 4.7). The host filters page
and tool calls whose results carry host resources (6.6 step 9, 6.9). Compiled code and
`InstancePre` stay as above.

### 6.2 Limits

| Limit | Default | Scope | Error |
|---|---|---|---|
| `memory` | 64 MiB | each instance (linear memories together) | `limit`/`memory` |
| `handles` | 10 000 | each mod instance (0.2.0) | `limit`/`handles` |
| `inbound` | 100 tasks, 1 000 handles, 16 MiB | in flight from one caller mod into one callee mod; 1 000 tasks, 5 000 handles and 32 MiB for each callee from all callers (0.2.0) | `limit`/`inbound` |
| `tool_calls` | 32 | tool calls in flight per `/mcp` token, and per `toolset` resource (0.2.0); not charged to `inbound` (10.3) | `limit`/`tool_calls` |
| `depth` | 8 | nested calls below a top-level call | `limit`/`depth` |
| `key_bytes` | 1 024 | one state key | `limit`/`state_size` |
| `value_bytes` | 4 MiB | one state value | `limit`/`state_size` |
| `call_write_bytes` | 16 MiB | keys + values put by one call | `limit`/`state_size` |
| `quota_bytes` | 256 MiB | stored keys + values of one mod | `limit`/`state_quota` |
| `hops` | 8 | event chain (section 9) | dropped, logged |
| `deliveries` | 256 | event deliveries per top-level call | dropped, logged |
| `outbox_events` | 256 | events emitted by one invoke | `limit`/`call_buffer` |
| `outbox_bytes` | 16 MiB | encoded events of one invoke | `limit`/`call_buffer` |
| `effect_entries` | 1 024 | queued effects of one call chain | `limit`/`call_buffer` |
| `effect_bytes` | 64 MiB | queued effects of one call chain | `limit`/`call_buffer` |

**0.2.0 limits** (S434 3; F-RUN-3 keeps its id). `memory` is 64 MiB for each
mod instance, the one long-lived store of a mod (6.5), not for each call;
the calls of a mod share it. `handles` is set explicitly with
`Store::set_max_component_handles(10_000)`: wasmtime 51's default is 100 000,
and handle tables are not charged to the memory limit (`spec/design/A1.md`,
handle-table row). A host import that would give the guest a handle past it
(a future, a stream, a resource) is refused with `limit`/`handles`, as 6.7
says (a WIT error value where the import has one; else the import stays
pending and the task's call fails with that code, 6.7 rules 2 and 3). A handle that the guest itself makes past it traps, and the trap
rule applies (6.6 step 8). `inbound` is the allowance of callers into a callee: at most 100 tasks, 1 000 handles
and 16 MiB for each (caller mod, callee mod) pair, and 1 000 tasks, 5 000 handles and
32 MiB for each callee from all callers together. A task's lowered argument bytes and
handles count from lowering until that task returns. Each value costs at least
its canonical flat size in the receiver: a string has a conservative 16-byte
floor, a list has an 8-byte header and each non-byte element costs at least
8 bytes, and an option or variant includes its discriminator. The guest's
own lift overhead is not fully metered. A handle moved into the callee counts
until it leaves the callee's handle table, dropped or moved on. A pipe item counts until the callee reads it. A pipe item past a
limit waits (backpressure) and fails nothing, while room can free for it. An item that
can never fit, larger than the pair's byte or handle allowance (16 MiB, 1 000 handles), is
refused at once, never left waiting: the pipe holds the whole item before it lowers it
(6.6 step 5), so it knows the size. It drops the item, closes both ends with `close`, so
the producer's next write and the consumer's read fail at once (`spec/design/A1.md`,
returned-handle row), and logs `limit`/`inbound` with the pipe's link. A `stream<u8>`
read is at most 64 KiB, so only a future's value or a stream item of another type can
be that large. A new call past a limit fails with `limit`/`inbound` before the
callee is entered if its argument lift reaches the inbound check. The
limits hold under one caller or many: callers that fill a callee's totals block each
other's new calls and the pipe items of calls in flight, which wait until room frees.
The allowance runs both ways. What a provider lowers into its caller, that is the result of
a nested call and the items of a future or stream it returned, counts against the same
per-pair and per-mod bounds. An immediate nested result counts while it is in flight;
its charge ends once the host has the result, so sequential results do not accumulate
through the caller's task. When lifting reaches the inbound check, a result
past the bounds fails the caller's nested-call import with `limit`/`inbound`
under 6.7 rule 2, and nothing is lowered into the caller. The allowance counts nested
calls between mods, including each validated answer to a typed collect: the host
charges the (subscriber, collector) pair and the collector's total before
converting the joined answer, and a failed reservation
returns `limit`/`inbound` to C without ending C's instance. A tool call into a
mod (`toolset.call`, a `/mcp` `tools/call`)
is not a nested call and is not charged to it: tool calls are bounded by their own
`tool_calls` limit, 32 calls in flight per toolset token on `/mcp` and per `toolset`
resource (10.3, Tool calls in flight), beside the 32 calls in flight per `/channel`
connection (8.4). The async store's hostcall fuel budget is the largest of the
inbound-pair, state-value and picked-folder operation byte limits times
`size_of::<Val>()`, plus 1 MiB. A nested value whose lifted copy exceeds that
budget traps the caller's instance before the inbound check instead of returning
`limit`/`inbound` (about 16 MiB plus 21 KiB for a byte list at default limits,
less for lists of small tuples). A refused nested call parks with its lifted
argument copy on the host until its guest task ends; repeated parked calls can
hold about 48 host bytes per refused list byte many times over until the person
disables the mod. What a callee spends on each of its own tasks (its
result ends, waitables, buffers) is its own to bound with the component model's
`backpressure` (6.6 step 2); `spec/design/S434.md` 2.1 makes memory shared by a mod's
callers the mod's own business. A provider that sets no backpressure can still exhaust its
own budget under many callers, and then 6.7 applies.
A3 builds it; A4 builds `tool_calls`. `effect_entries` and
`effect_bytes` go with the effect log in A4 (19.6, S434 1.2).

Fixed, not in `Limits`: instances per store 64, tables 64, table elements
100 000, memories 16, captured stderr 64 KiB, confirmation wait 600 s,
`/call` and `/mcp` bodies 1 MiB, local API bodies 64 KiB.

### 6.3 Call duration

A call runs until it returns, fails, hits a memory or depth limit, or the person
disables or removes its mod. There is no fuel or wall-time limit (spec/LOG O-1).
A call of a mod the person disabled or removed ends promptly wherever it
waits, except while it waits at or runs in another mod's call (it ends when
that call returns, or when the person disables that mod too) and in the P17
prompt (bounded at 600 s). Disable and remove mark that installed mod's active
stores for interruption and advance Wasmtime's epoch once; no ticker or call
deadline runs. Each store's epoch callback traps only if its mod was marked;
blocking WASI clock and poll waits wake on that same action. A queued call at
that mod's own call lock wakes too. Its failed transaction and effects are
dropped. Removal takes the global removal gate only after the mod's call lock
is free, so other installs remain possible while it waits.

A looping mod still holds its call worker thread and its own call lock until
the person disables or removes it, or restarts watane. Calls queued behind it
also hold threads until that action. A nested call can hold more than one mod's
lock. Disabling outer mod A does not interrupt a wait at mod B's call lock or
B's active call; A's removal waits for B to return or for the person to disable
B too. This device-use limit is accepted under V5 and spec/LOG O-1. Tables and
nested stores retain their existing size bounds but can occupy that memory for
the same unbounded duration. The confirmation prompt retains its own 600 s
wait, and followed-read keeps its independent 10 s network fetch timeout (6.14).

The 0.2.0 long-lived store and per-mod driver below are implemented in S443 (A3).

**0.2.0 duration** (S434 2.1 and 2.2, I2). There is still no fuel or
wall-time limit. One thread drives each running store under `run_concurrent`:
no shared executor and no epoch yields (`spec/design/A1.md`, fairness row). So
a spinning call in one mod does not stall the calls of another mod. Disable and
remove end the mod's store at once, which drops everything it held, and every
task of the mod fails as 6.6 says (a trap is the same). A call that runs pure
Wasm with no host import keeps its thread until it returns or its instance
ends (6.6, the known limit of cancellation). The confirmation prompt
and the followed-read timeout stay as above. The device-use limit stays
accepted under V5 and spec/LOG O-1.

### 6.4 Host interfaces and the linker

`wit/host.wit`:

```wit
package watane:host@0.1.0;

/// Private storage of this mod. The writes of a call become visible to
/// other calls only when the call succeeds.
interface state {
  get: func(key: string) -> option<list<u8>>;
  put: func(key: string, value: list<u8>);
  delete: func(key: string);
}

/// Who made the current call: "page", "agent:<handle>" or "mod:<local name>"
/// ("host" for the host's own calls, step 11).
interface caller {
  who: func() -> string;
  /// Step 11 (19.1): the caller's identity: "<publisher>/<slug>", "local/<slug>",
  /// "page", "agent:<handle-name>" or "host". A pure read, no grant.
  identity: func() -> string;
  connection: func() -> option<string>;
  /// P22: exact approved scope of the active inbound Call; none otherwise.
  request-scope: func() -> option<string>;
}

/// P22: live Env grant, filtered process or fixture source (6.15).
interface env {
  get: func(name: string) -> option<string>;
  names: func() -> list<string>;
}

/// Step 10: the management of mods (W35). Importing it is the grant
/// `manage`. Reads and reductions act when the call succeeds; anything
/// more is a request that the participant decides in the consent view.
/// A mod is named by its local name.
interface manage {
  /// A grant as pkg names it. `provider` is "<publisher key>/<slug>" or "local/<slug>".
  record provided { %interface: string, provider: string }
  variant grant { storage, http(string), call(provided), subscribe(provided), manage, claude-code, claude-code-shell, followed-keys, identity-sign, picked-folder, followed-read, env(string), http-any }
  record grant-state { grant: grant, granted: bool }
  enum link-kind { call, subscribe }
  /// `provider` is the local name of the linked mod; none while unbound.
  record link { kind: link-kind, %interface: string, provider: option<string>, provider-interface: option<string> }
  /// Identities: the consumer, the provider that deps.json names, the picked mod.
  record bind { consumer: string, provider: string, to: string }
  record mod-info {
    local: string, identity: string, slug: string, name: string, summary: string,
    version: string, publisher: option<string>, release: option<string>, origin: option<string>,
    enabled: bool, has-page: bool, has-logic: bool,
    grants: list<grant-state>, links: list<link>, binds: list<bind>, error: option<string>,
  }
  /// `code`: bad_request, no_mod, not_declared, request_open or refused.
  record failure { code: string, message: string }
  variant request-state { pending, approved, denied, failed(string) }

  /// Every installed mod, by local name.
  mods: func() -> list<mod-info>;
  /// Make things do less, at once.
  disable: func(local: string) -> result<_, failure>;
  withdraw: func(local: string, grant: grant) -> result<_, failure>;
  close-page: func(local: string) -> result<_, failure>;
  /// Open or focus the page of a mod (Q31). Gives no authority.
  open-page: func(local: string) -> result<_, failure>;
  /// Ask the participant. Each returns the id of the request.
  request-install: func(release: string, link: option<string>) -> result<string, failure>;
  request-update: func(local: string) -> result<string, failure>;
  request-enable: func(local: string) -> result<string, failure>;
  request-grant: func(local: string, grant: grant) -> result<string, failure>;
  request-remove: func(local: string, delete-data: bool) -> result<string, failure>;
  /// The state of a request of this mod; none for an unknown id.
  request: func(id: string) -> option<request-state>;
}
```

Step 11 adds the interfaces `streams`, `claude-types`, `claude-code`,
`claude-code-shell`, `claude-session`, `https-stream`, `agent-tools`, `agent-access`,
`timers` and the host-only exports `stream-sink`, `stream-producer` and
`timer-sink` to this package, written in 19.1; the `grant` variant above
gains `claude-code` and `claude-code-shell`, as pkg's `Grant` does.

`delete` is a proposal to spec §4 (section 18, Q4). `manage` (step 10,
S73) is 6.10. It joins the package at `0.1.0`: an interface added to a
package that mods already copy changes no import of an existing mod,
and pkg accepts only `watane:host@0.1.0` (pkg 4.7). A mod that imports
`manage` on a host without it is refused at its plan by pkg (rule
`import`), so it never half-runs.

> 0.2.0: built in A3 (timers, state) and A4 (the agent surface, async `identity-sign.sign`); until then the code links `watane:host@0.1.0` as above and pkg accepts only that.

**0.2.0 package** (C1). The contract is `watane:host@0.2.0`, a clean
break. A0's refusal of async holds until A3. From A3, builds of main accept
components that import `watane:host@0.2.0`, async included, beside `0.1.0` (the
preview builds of `spec/design/S434.md` 5.1). The release R accepts only
`0.2.0` (spec 4; pkg 4.7). The interfaces (S434 1.3; the WIT of the
agent ones is in 19.1):

| Interface | In 0.2.0 |
|---|---|
| `refusal` | new type-only interface; its closed `code` names each `CallCode` and `limit` kind (6.7, 19.1) |
| `state` | kept; gains `commit` and `state-error::conflict` (7); each function has a WIT error result (6.7) |
| `caller`, `host-info`, `env`, `manage`, `picked-folder`, `followed-keys`, `followed-read` | kept |
| `identity-sign` | kept; `sign` becomes `async` (it waits for the person) |
| `timers`, export `timer-sink` | kept; timers commit with the writes of their invoke (19.6); `timer-sink.fired` becomes `async` |
| `streams`, exports `stream-sink`, `stream-producer` | removed in A4 (19.2) |
| `claude-code`, `claude-code-shell`, `claude-session`, `claude-types` | `start` returns `starting`; `resource session` (19.1) |
| `https-stream` | removed in A4; `wasi:http@0.3` `send` for granted hosts, `accounts.send` for accounts (19.4) |
| `agent-tools` | `open` returns `opening`; `resource toolset` (19.1) |
| `agent-access` | `ask` is `async` and returns a `stream<list<u8>>` (19.1) |

The linker of a mod is built once per registry and kept as an
`InstancePre`. It holds:

| Import | Linked to |
|---|---|
| base WASI | `wasmtime_wasi::p2::add_to_linker_sync`, with the empty context of 6.5 |
| `wasi:http/*` | not linked; pkg refuses it at `Mod::read` |
| `watane:host/refusal@0.2.0` | empty type-only linker instance; no callable function or grant (19.1) |
| `watane:host/state` | the state transaction; each function first checks the `Storage` grant, else `not_granted` ("<local> has no grant for watane:host/state") |
| `watane:host/caller` | the caller string, identity, and page channel connection (19.1) |
| step 11 interfaces (19.1) | `streams`, `claude-session`, `agent-tools`, `timers`: `func_new` of 19.2, 19.3, 19.5, 19.6, no grant check; `agent-access` restricted to `mods:agent` by pkg and runtime, 19.7; `claude-code`, `claude-code-shell`: each function first checks its grant, else `not_granted` (the stub of W9); `https-stream`: 19.4; in a `Harness`, the fakes of 19.1 |
| `watane:host/manage` (step 10) | `func_new` for each function of 6.10; each first checks the `Manage` grant, else `not_granted`; in a `Harness`, the fakes of 6.10 |
| `watane:host/picked-folder` (P16) | each operation checks the live `PickedFolder` grant and bound root (6.13); W9 stub when ungranted, preview root or Harness fake in those modes |
| `watane:host/followed-read` (P21) | `get` checks the live `FollowedRead` grant and current app source before connect (6.14); fixture in preview, explicit fake in Harness |
| `watane:host/env` (P22) | `get` and `names` check the live Env grant, prefix and protected registry (6.15); process source in a home, fixture in preview, explicit fake in Harness |
| `watane:host/followed-keys` (P16) | `list` checks `FollowedKeys` before and after the snapshot (6.11); app source in home, fixture in preview, fake in a `Harness` |
| `watane:host/identity-sign` (P17) | `own-public-key` and `sign` check `IdentitySign`; the app `IdentitySigner` receives transport-derived asker and live-grant callback; preview refuses, Harness uses only an explicit fake (6.12) |
| outlet | `func_new` for legacy sync, `func_new_async` for a sync WIT function in the async model, `func_new_concurrent` for an async WIT function: an event appends to the store's outbox (section 9); a collect runs the collect (9.4). The async-model import returns `ok` or a typed refusal, with refusal recorded on the call frame (6.7) |
| in a `Harness`, a collect | `func_new` in a legacy world, `func_new_async` for sync WIT in an async-model world, or `func_new_concurrent` for async WIT: the bare-list fake becomes `ok(list)` for the guest; no fake becomes `ok([])` (2.6) |
| call import | `func_new`: nested call (6.6) |

For a 0.2.0 mod-defined resource in a linked interface, the linker registers
a run-time host stand-in type for each defining interface and resource name.
It compares the resource's methods by name and exact signature at the maker's
link; a mismatch is `no_function`. Resource identity includes the exact
versioned interface, so a semver-compatible export under another version does
not bind to the old import (R4).

For 0.2.0, the linker returns a real WIT error from every host-owned import
that refuses, including a stub, rather than fabricating a success value. The
`refusal.code` of 19.1 carries the same code the host reports to the task's
caller. An admitted async `mods:*` nested call or async collect outlet may use a pending import
(6.7). `caller.cancelled()` and `caller.on-cancel()` always answer.
| in a `Harness`, a call import | `func_new`: the fake |

The link and the grant are not baked into the closure. The closure reads
authority from the current catalog at every nested call and storage access.
Event delivery checks current subscriptions. Compiled code stays in the
chain snapshot. A revoked grant cannot authorize a later host import in
an already running chain (Q24).

> 0.2.0: built in A3 and A4; until then the code links as the table above says.

**0.2.0 linker** (S434 2.2; `spec/design/A1.md`). The engine has component-model
async on. A host import that waits (`identity-sign.sign`, the `claude` and
`session` methods, `accounts.send`, `toolset.call`, `agent-access.ask`, a
nested call to an async export, an async own outlet) is linked with
`func_new_concurrent`; every other
import with `func_wrap`. A plain sync WIT import whose host code blocks
(a sync function that waits for the app) uses `func_wrap_async`: A1 shows that
`func_wrap_concurrent` fails to link on a plain `func`, and that a sync export
blocked there still holds its instance. The grant checks, the catalog reads at
every call and the Q24 rule do not change. The list of interfaces is the table
above. `wasi:http@0.3` is linked through the `p3` hook of 19.4.

The shared workflow import has one exact synchronous exception: `status` uses
`func_new_async` so it can wait for the provider's store. A synchronous caller
awaiting that status still holds its own instance until the answer arrives.
A sync `status` that waits on an async collect or nested call traps.
`start` returns `future<result<list<u8>,failure>>`; its
payload is piped as that fixed WIT type between stores. A future consumer waits
when no item is available and takes the item only when the writer supplies it.
The ordinary byte-future pipe remains available for other linked interfaces.
The page adapter and agent tool path attach this fixed workflow future with
the same typed reader and encode its answer as `{"ok":[<bytes>]}` or
`{"err":<failure>}`. A page sees that answer in its `future` channel message.

The provider of a `watane:workflow` import is the `provider` of its `Call` grant,
never the interface's package. The grant check and the nested call (6.6) use it,
and app's plan and consent show it (app 4). `caller.self-identity` is a pure read
of the executing mod's installed identity. The durable library compares it with
`timers.firing-origin` to refuse a firing that fell back to the workflow mod's
own authority. An immediate call from that mod's own page has the host-supplied
caller identity `page` and the mod as its origin client. For that owner alone,
the library may capture its own identity as the resolved origin (S434 4.2);
the host never fires a removed or disabled mod's own timer. Mod-to-mod calls
that resolve to the workflow mod's identity remain ambiguous and refused.
No origin identity is readable outside a timer firing.

### 6.5 Instance context

Each call gets a new `Store<Ctx>`. `Ctx` holds:
- a `WasiCtx` from `WasiCtx::builder()` with no preopened directory, no
  environment variable, no argument, empty stdin, stdout discarded, stderr
  in a 64 KiB `MemoryOutputPipe`, `allow_tcp(false)`, `allow_udp(false)`,
  `allow_ip_name_lookup(false)`; clocks and random are allowed;
- a `ResourceTable`;
- a `ResourceLimiter` with the memory limit and the fixed limits of 6.2;
  growth past a limit returns `Err(CallError limit/memory)`, so the call
  traps with that error;
- the state transaction of this mod (section 7);
- the caller string; the active inbound call frame (caller identity, callee identity and interface, checked Call consent, approved scope or none); the chain context (depth, hop, registry
  snapshot, effects); the outbox; the granted HTTP hosts.

The 0.2.0 per-task context below is implemented in S443 (A3).

**0.2.0 context.** A mod has one `Store<Ctx>`, long-lived: the `WasiCtx`,
the `ResourceTable` and the `ResourceLimiter` above live as long as the
instance (6.2). The fields that belong to one call move out of `Ctx` into a
context keyed by task group: caller, origin client (with its install
generation), the active inbound call frame, depth and hop, the transaction
(7), the outbox and the page connection. A host call finds its root task by
wasmtime 51's task-group hook: `TaskGroupHook::handle_enter` matched to
`start_call_concurrent().group()`, never by `async_call_stack`, which 51 no
longer has. The host reads its context from that group before the first
`await`, because the stack is gone after the host future resumes
(`spec/design/A1.md`, root-task row). Two overlapping tasks of one store so keep
their own caller, origin client and transaction.

### 6.6 The call algorithm

Top-level `call(caller, local, "<interface>.<function>", args)`:

1. Take the registry snapshot (`Arc`). The mod must exist (`no_mod`), be
   enabled (`disabled`) and have a logic part (`no_function`).
2. Find the function: `<interface>` is the short name
   (`InterfaceName::interface()`) of an interface in `world().exports`; a
   subscription export, a host-only export (`stream-sink`, `stream-producer`,
   `timer-sink`, 19.1) or a function with a resource type is `no_function`.
3. Convert `args` (section 6.9); a mismatch is `bad_request` with the path.
4. Create the chain context: depth 0, hop 0, empty effects.
5. Invoke (below). Convert the result to JSON.
6. Apply the chain's requests (19.6) and manage effects (6.10) in order,
   deliver the committed events (section 9), then send the `changed`
   messages. Return the result of step 5. The crate-private harness variant
   returns the result and outbox as `Outcome`, without page bus publication.

Invoke(mod, interface, function, values, ctx), used for top-level and
nested calls:

1. If `ctx.depth > limits.depth`: `limit`/`depth`.
2. Lock the mod's call mutex (one call per mod at a time). The call and
   collect links are acyclic (4.2 step 8), so lock waits follow the link
   order and cannot deadlock. Calls into the same installed mod instance are
   serialized through return and state commit, including page calls and
   subscription deliveries. A second call cannot enter while the instance
   mutex is held. The lock wait has no deadline; disabling or removing that mod
   wakes queued calls. While the holder is in a P17 consent wait its mutex stays
   held.
   `src/runtime/mod.rs::tests::call_waits_for_its_mod_lock_without_a_deadline`
   pins the wait; `tests/it/program/events.rs::ac1_validator_concurrent_commits_keep_page_order`
   pins page order through the state commits. Mod makers can rely on a load,
   nested call, and save staying in one call before another call into that
   instance begins.
3. New store with its memory limiter; instantiate from the `InstancePre`; call; `post_return`.
4. On success: commit the state transaction; append
   the outbox to the chain effects (step 11: its requests and stream
   effects go instead to the outbox of the calling invoke, and reach the
   chain effects only from a succeeded top-level invoke, whose commit also
   writes the chain's timers, 19.6); mark the mod changed if a value
   changed; unlock; return the values.
5. On failure: drop the transaction and the outbox; unlock; return the
   classified error (6.7).

A nested call (the `func_new` of a call import of consumer C):
1. From the current catalog: the link of C for this import must exist and point to
   an enabled provider P, and C must hold the `Call` grant. Else
   `not_granted` ("<C> may not call <interface>: not granted" or "... no
   provider is linked" or "... provider <P> is disabled").
2. Invoke(P, link.provider_interface, function, args, ctx with depth + 1,
   caller `mod:<C>`).
3. Copy the results.
4. An error of P returns `Err` from the host function, so C traps; the
   error keeps its `CallError` (6.7).

The writes of P commit when P's call succeeds, even if C fails later
(section 18, Q3).

> 0.2.0: built in A3 (the core) and A4 (what 19 adds); until then the code runs the algorithm above, with one call at a time per mod.

**0.2.0 call algorithm** (S434 2.2 and 2.3; I2, C2). Steps 1 to 3 of the
top-level call stay (a host-only export is now `timer-sink` alone). Then:

1. **A task for each call.** The mod has one long-lived instance, started at its
   first call or timer firing and ended at disable, update, removal or a trap; the
   host may end an instance with no task and no handle (6.5). Each top-level call,
   nested call, event delivery and timer firing starts a task in it
   (`start_call_concurrent`). The host records the task's group and its context
   (6.5) before the task runs. One thread drives the store (6.3).
2. **The sync-export gate.** A call to a sync export starts only when no other sync
   call of the mod is between its start and its commit. While one is, the
   next sync call waits. Async calls run beside it under the guest's own
   `backpressure`; their commits do not wait for the sync-export gate. A load,
   a nested call and a save stay in one sync call through commit before another
   sync call begins. If the sync call commits first and changes a value an
   overlapping async call read, the async commit gets `conflict` (7).
   pkg accepts only a component whose exports all come from one instance (pkg 4.7).
3. **Commit at return.** When a task returns its value (`task.return`), the host
   holds the value, commits the task's transaction with its timers (7), and only then
   passes the value on. If the commit fails `conflict`, the caller gets that error
   instead of the value, and nothing of the transaction is written. An async export may
   go on working after it returns; its later writes belong to a new transaction that
   commits only at `state.commit` (7). The events of a commit follow it (9).
   S502: a commit made after the root call returned starts its own delivery
   drain off the guest actor thread. The finished call's job remains the
   ordering context, with the emitter's usual delivery order (9.2).
4. **Nested calls.** A nested call (the steps above, with the link and grant
   checks) starts a task in the provider's instance with depth + 1; depth and the
   acyclic links stay, so a wait cannot form a cycle. A future or stream in its
   result is carried by a *pipe*; a nested-call parameter containing one is
   refused at admission because its end cannot move into the provider's store.
   The link type check compares host resources by their defining host interface and resource
   name, including resources nested in records, variants and lists. A differing resource
   type is `no_function` at link time. A resource defined by a mod stays in its maker's store:
   the host gives another mod a dynamic stand-in, forwards each method to the maker's actor,
   and returns the answer. An `own` handle moves, and a `borrow` lasts one call. The wire
   walks records, variants, lists, options and results. The maker's defining interface,
   resource name and method signatures must match the holder's direct link, else
   `no_function`. A third mod that receives an object through another interface has no
   separate comparison of its view of the maker's methods; Wasmtime's dynamic resource
   checks still apply (R3).
   A4 admits a host resource only as the owned Ok of a provider export's
   top-level `result<session,E>` (with no host resource in E). The host and pkg
   refuse every other resource shape at link admission; the allowed hand-off
   still gets its move and ownership checks.
5. **Pipes** (C8). A pipe reads from the producer's end in one store and writes
   to a new end in the other, and records the link, the origin client and the
   install generations it depends on. It holds one item in flight, and for a
   `stream<u8>` one read of at most 64 KiB; an awaited write is the
   backpressure. A future or stream that crosses a link or reaches a page is
   a `stream<u8>`, `stream<list<u8>>` or `future<list<u8>>`. Wasmtime 51 has no reader over
   `Val`, so any other payload type is refused by pkg as `invalid_mod` at
   `Mod::read` (pkg 4.7). A nested-call result with a future or stream inside
   an `option`, `result`, record or other wrapper is also refused at admission:
   the host cannot re-pipe a wrapped result. A nested-call parameter with a
   future or stream at any depth is refused for the same cross-store reason.
   Inside one mod's store any payload is fine.
   A pipe carries no host resource: pkg and the host refuse such a linked
   signature at admission (step 4, 19.1). A `session` can move once only as
   a provider's top-level `result<session,E>` Ok. A `toolset` never crosses a
   link. A linked function that carries a mod-defined object cannot also carry
   a future, stream or error context: pkg and the host refuse it at admission.
6. **Fences.** When a link, grant, consent, install or enable state that a pipe, a
   host resource or a suspended host operation depends on changes, the host ends it
   under the catalog lock. A host operation that suspends (a start waiting for a
   consent, a process launch) registers itself before it suspends, with the origin
   client and the install generations it depends on, and is checked again where its
   effect lands (19.6, At apply, kept for these points). A pipe checks its fence in the
   same critical section as each item write, so no item lands after a withdrawal. Each
   host import and nested call checks, under the catalog lock, that the task's origin
   client is installed and enabled with the generation in its context, else the task's
   call ends as a cancellation (step 7). A3 builds this generation check and the per-item fence check; A4 builds the fences of host resources. A disable, update or removal of an origin client ends the call of
   every task that carries it and signals each such task (step 7). A fence is a call end for step 7. HOST-F-68 holds: no item reaches a
   consumer after its consent is withdrawn.
   An object created through a granted nested call remembers that Call grant
   and the maker's store generation. Withdrawing that grant or disabling, updating or removing
   the maker rejects new object and object-creating calls and waits for admitted
   calls to end. Revocation has no time bound while an admitted maker method
   does not return (R1); it does not disable that maker. An explicit last-stand-in
   drop waits for the maker's destructor; disabling the holder during that wait
   also waits until the maker ends (R3.1). Disable, update and
   removal interrupt the maker and advance its Wasmtime epoch before joining
   its actor, so a spinning guest can end. A refused method returns `gone` only
   for a top-level `result<_, E>` whose enum or variant `E` has a payload-free
   `gone` case. Otherwise it traps the holder's store; its next call starts a
   new store. A maker's own `not_granted` is an ordinary call error, not an
   object fence refusal. When a holder's store ends, the host
   releases its remaining hands and posts those drops to the maker's actor in
   FIFO order without waiting on the maker's guest code. If an owned object
   arrives in a nested `CallWire` result after its caller's store has ended,
   the missing `discard_wire` leaves it in the maker until the maker's store restarts.
   A posted teardown drop during a borrow method on the same object can fail
   `resource_drop_concurrent`; its error is ignored, so that object may also
   leak. The borrow-method race needs a probe in S525 (R3.3).
7. **Cancellation** (D-AF1). The host cannot stop one guest task: dropping a caller's
   future does not stop the callee's task (`spec/design/A1.md`, cancellation row), and
   wasmtime 51.0.1 cancels no single `call_concurrent` task; only dropping the store
   stops it, and that stops every task of the mod. So cancellation is cooperative. Where
   the host sees a caller's call end (a page connection or page handle closed; the
   caller's own task cancelled or ended, so the host's import future for a nested call or
   a host-resource method is dropped; a link withdrawn, or another fence), it signals the
   callee's task and takes back what it gave it:
   (a) it closes each stream end it returned to that caller for the call with
   `close`, never by drop, so the callee's next write fails at once
   (`spec/design/A1.md`, returned-handle row). A returned future end stays
   pending: Wasmtime 51 cannot close it without fabricating a value or ending
   the whole instance;
   (b) it sets the call's cancellation signal. The signal belongs to the call's context,
   as caller and origin do, keyed by the task group (`spec/design/A1.md`, root-task row):
   `caller.cancelled()` turns `true`, and `caller.on-cancel()` resolves (19.1, 0.2.0
   interfaces; an async host import, which A1 shows a task can await on 51.0.1). Each
   host-owned import the task waits in returns at once with its WIT cancellation
   error (`cancelled`, or the start's `gone`, 19.8), and each later one fails the
   same way. An admitted async nested `mods:*` call stays pending and its caller
   receives the cancellation code out of band (6.7, rule 2), except
   `caller.cancelled()` and `caller.on-cancel()`: these two always answer, after a
   refusal or a cancellation too, so `cancelled()` returns `true` and `on-cancel()`
   resolves; they never stay pending.
   S502's admitted nested-call regression observes both answers promptly when
   its caller drops the import. A cancelled callee and its spawned tasks share
   the cancelled group and cannot write state. The caller can arrange cleanup;
   a later independent call of the callee can release its state (attitudes#137, S507).
   Host-owned work the task started is aborted (a `claude` turn by `interrupt`, a
   `wasi:http` request, a consent wait, a nested call recursively, which signals the
   nested callee in turn; `JoinHandle::abort` for host tasks).
   A callee that honours the signal ends its turn, so dropping a caller's call ends the
   turn for every mod that honours it. The agentic-harness kernel must honour it; A5's
   fakes and contract tests check that a mod's turn ends on the signal. A callee that
   ignores it runs until it returns, holding its own instance and potentially a
   nested emit chain's provider delivery queues (spec 6, Not protected); the backstop is the
   person's disable or removal, which drops the mod's store and every task of the mod
   (spec 6, Not protected). The host never traps or drops a store for a cancellation
   (6.7, rule 3). A3 builds the signal and proves it on 51.0.1.
8. **Trap.** A trap poisons the mod's one instance (`cannot enter component
   instance`). The host ends that store at once. Every task of the mod fails with
   `trap`: its callers, page handles and pipes see the failure or `Dropped`. Every
   uncommitted transaction is dropped, its pipes and page handles are closed, and its
   suspended host operations are aborted. No host refusal and no cancellation traps (6.7). The next call or timer firing starts a new
   instance; durable runs come back through their timers (S434 4.2).
9. **The page adapter** (S434 1.4). A page call is answered as soon as the function
   returns. Each future and stream inside the value, at any depth, becomes a page
   handle: `{"future": <id>}` or `{"stream": <id>}` in its place. A future sends one
   `future` message when it resolves; a stream sends one `stream` message per read,
   numbered by the adapter, and `stream-end`. The host reads again only after the
   channel write completes, so a page that stops reading holds its producer. Only the
   payloads of step 5 can be read; a function with another payload type, a resource, or
   a future or stream parameter is not callable from a page. The result of a page-callable
   function holds no host resource at any depth, the payloads of its futures and streams
   included (the host's page filter). A page call whose result
   holds a handle runs on `/channel`, bound to the connection by the transport, never by
   a request field. A tool call awaits each future in a result; a function whose
   result holds a stream is not tool-callable (6.9). A closed page connection closes every page handle (step 7).

   On `/channel`, the messages for these handles are `{"type":"future","future":"<id>","value":<JSON>}`,
   `{"type":"stream","stream":"<id>","seq":<u64>,"value":<JSON>}` and
   `{"type":"stream-end","stream":"<id>"}`. The `value` of a byte list is a JSON
   array of byte numbers. The `/channel` reply naming a future or stream handle reaches the
   page before any `future`, `stream` or `stream-end` message for that handle, including on a completed run's
   rejoin. These messages go to the connection that made the call;
   the adapter bounds its queued messages to 16 MiB and closes a lagging connection.

   Known limit (S487 review R1.1): a stream stopped between its call's return and
   the reply can leave the page with a named handle but no `stream-end` until the
   connection closes. Known limit (S487 review R1.3): if a later element of a
   compound result fails, an earlier stream may run without a reply naming its
   handle until the provider or page connection ends.

   For `reader-stream`, `attach` takes the live connection of the executing
   mod's own page from the transport. The page adapter accepts an attachment
   record only for that mod, connection and host-issued reader generation;
   `body` must be a stream (19.1). An accepted reader is visible to
   later calls of that mod. A page request cannot supply a connection or a
   presence flag. Closing the connection, dropping the stream or attaching a
   replacement ends the old reader. A close racing an attach can briefly
   report presence and accept at most one item before the pump fails and
   closes the reader (S460 review r1, accepted race).

   A per-owner generation count survives removal; a later install under the
   same identity can infer that identity's prior attach count (S460 review r2,
   accepted within one identity's scope).

   `accept_page` requires a stream in `body`; the host cannot prove it is the
   stream `attach` issued. A self-made stream can claim presence only for the
   mod's own channel, causing its own producer to believe a reader is present.
   Ended and replaced readers release their queued host bytes (19.1).
10. After the task: the manage effects (6.10) apply; committed events are delivered
    as in 9.2; then the `changed` messages. Requests and stream effects of a chain
    no longer exist (19.6). A later task whose own deliveries are complete
    answers even if an earlier committed call of the same mod is still waiting.
    Event batches retain commit order; a completed `changed`-only batch publishes
    without waiting for an earlier unfinished `changed`-only batch.

### 6.7 Error classification

Search the error and its causes for a `CallError`; the innermost one wins.
Else: any trap or error is `trap`, with the error text and the last 4 KiB of stderr. A
failure of the host itself (redb, I/O) is `internal`.

**0.2.0 additions.** A1 shows that a trap poisons the instance and that a host
import that returns `Err` traps the guest. A1 shows no guest-task cancel, and wasmtime
51.0.1 has none for one `call_concurrent` task, so the host never cancels a guest task
itself; it ends a call for its caller and signals the task (6.6 step 7).
A host refusal follows these rules (6.2, 6.6 and spec 4 and 6 cite them):

1. Each host-owned 0.2.0 import that can refuse has a WIT error for every
   refusal and cancellation it can report (19.1): `state`, `timers`, `caller`
   except its always-answer signal, and the grant stubs have them. The closed
   `refusal.code` names `not-granted` and each `limit` kind, among the task's
   other codes. Before returning that error to the guest, the host fails the
   task's call for its caller with the same code, drops its uncommitted
   transaction, sets its cancellation signal, closes every stream end
   returned for the call (6.6 step 7(a)), and aborts its host work. Every
   later import of that task is fenced and fails with the cancellation code;
   `caller.cancelled()` and `caller.on-cancel()` instead always answer `true`
   and resolve. A guest that handles the WIT error may keep running, but the
   refused task can neither commit nor deliver a successful result.
2. A nested `mods:*` call is admitted only as an async import to an async
   export, with no synchronous caller entry path that can block on it (5.3).
   On refusal before provider entry or on return of its result, its import
   stays pending. The host fails the task's call for its caller with the exact
   refusal code, applies the rollback, signal, close, abort and later-import
   fence of rule 1, and propagates that code through each nested caller.
   The pending task holds its own instance and, for a nested emit chain, can
   hold its providers' delivery queues (spec 6, Not protected).
3. No refusal and no cancellation traps the task or drops its store, whatever
   another mod does. The host still runs that mod for its other calls; the
   same instance serves its other tasks and a later
   call can commit. A caller can drive a callee to `limit`/`depth`, and a
   trapped provider would fail every mod waiting on it. Spec 4 and 6, 6.2,
   6.6 step 7, HOST-F-7 and HOST-F-31 cite this rule.

Before a nested call can run, the link check refuses a host resource outside
the owned Ok of a provider export's top-level `result<session,E>`, including
resource parameters and wrapped results (6.6 step 4, 19.1).

A trap is classified as above, then 6.6 step 8 ends the store; the other tasks of the
mod fail with `trap`. A refused or cancelled task fails as rule 1 or 2 says. `conflict` is a `state-error`, not a
`CallError` (7).

### 6.8 Network grant

> 0.2.0: `wasi:http@0.3` is linked through the `p3` hook with the checks of 19.4. `https-stream` remains for 0.1.0 compatibility only.

For 0.2.0 mods, `wasi:http@0.3` is linked through the `p3` hook and checks a live `Http` exact-host grant or separate `HttpAny` grant and HTTPS destination (19.4). A mod may set its own `Authorization`, `Cookie` and `Proxy-*` headers except `Proxy-Connection` on either granted direct path; account-bound requests refuse them (19.4). The `HttpAny` path rejects local names and addresses using the full 6.14 predicate: resolve once, refuse all answers if any is local, and dial only a checked answer without another resolution. TLS and HTTP authority use the original URL host. A preview uses only a scoped fake and cannot take this path to a real transport. Named-host behavior is unchanged. The 0.1.0 compatibility path is `watane:host/https-stream`. Neither path reaches the host's plain-HTTP loopback server. P21 followed-read uses its own checked HTTPS GET transport with the narrower 6.14 authority.

### 6.9 JSON encoding of WIT values

One encoding for `/call`, MCP, fakes and `Harness`:

| WIT | JSON |
|---|---|
| `bool` | `true` / `false` |
| `u8` ... `u64`, `s8` ... `s64` | integer number, range-checked; `1.0` is refused |
| `f32`, `f64` | number; NaN and infinity come out as `null`; `null` is refused as input |
| `char` | string of exactly one Unicode scalar |
| `string` | string |
| `list<T>` | array |
| `tuple<...>` | array of exactly that length |
| record | object by field name; a missing field is allowed only for an `option` field; an unknown field is refused |
| `option<T>` | `null` for none, else the value of `T`; a function with `option<option<T>>` is not callable |
| enum | the case name |
| flags | array of names; unique; output in declaration order |
| variant | the case name for a case without payload, else `{"<case>": payload}` |
| `result<T, E>` | `{"ok": value}` or `{"err": value}`; `null` for no payload |
| resource, future, stream, error-context | not callable (`no_function`) |

The 0.2.0 page adapter is implemented in S443 (A3). A future or stream in a result, at any depth, becomes a page handle, `{"future": <id>}` or `{"stream": <id>}`. A resource stays not callable, and so does a function with a future or stream parameter. The host excludes a function whose result holds a host resource at any depth, future and stream payloads included, from page and tool callable lists and answers `no_function` before invoking it from a page (6.6 step 9). `/call` answers `no_function` for a function whose result holds a future or stream: it runs only on `/channel`. A tool call awaits each future (`spec/design/S434.md` 1.4) and never carries a resource. An agent tool call waiting on a future has no deadline; an export that never resolves can hold that caller's tool call and thread. A function whose result holds a stream at any depth, the payloads of its futures included, is not tool-callable: the host decides it from the signature before any call, and the tool list shows it as `no_function`, as `/call` does.

Arguments: an object by parameter name (a missing `option` parameter is
none; an unknown name is refused), an array in order (exact length), or
`null` (same as `{}`). Result: `null` for no result, else the value. An
input error names its path: `$.items[2].status: expected enum {open, done}`.

JSON Schema (draft 2020-12) of a type, for MCP: integers carry `minimum`
and `maximum`; a record is `{"type":"object","properties":...,"required":
[non-option fields],"additionalProperties":false}`; `option` is
`anyOf [null, T]`; variant and result are `oneOf` of their cases; enum is a
string `enum`; flags an array of unique enum strings; char a string of
length 1; tuple an array with `prefixItems`, `minItems`, `maxItems`.

WIT type text (for `FunctionInfo` and descriptions): `u32`, `string`,
`list<u32>`, `option<string>`, `tuple<u8, string>`,
`result<u32, string>` (`_` for no payload), `record { a: u32, b: string }`,
`variant { a, b(u32) }`, `enum { a, b }`, `flags { a, b }`.

### 6.10 Manage (step 10)

The interface `watane:host/manage` (6.4) is the grant `Manage` (W35,
pkg 5.1). A mod that imports it is a **manager**. Its functions follow the
direction of authority: reads and reductions act at once, because a
hostile manager can then only make things do less; every addition is a
**request** that the app decides in the consent view (F-INST-9 to 11).

**Grant check.** Each function first checks, from the current catalog,
that the calling mod holds `Manage` granted and is enabled; else the call
traps with `not_granted` ("<local> has no grant for
watane:host/manage"), as `state` does (6.4). A manager has a logic part:
a page cannot import anything (pkg 4.6).

**Names.** A function names a mod by its local name (3.2) and a grant by
the WIT `grant` variant, which maps one to one to pkg's `Grant`
(`provider` is the identity text of pkg's `Provider`, 4.1). A name that
does not parse is the failure `bad_request`.
P16 folder: `picked-folder` maps to `Grant::PickedFolder` in `mods` and `withdraw`. `request-grant(picked-folder)` fails `not_declared` for this request kind, even when its import is declared; only the native app give-back may grant it. Older managers whose WIT lacks this variant can fail to decode `mods()` once a holder exists; a later versioned manager WIT is needed to remove that compatibility limit.
P21: `followed-read` maps one to one to `Grant::FollowedRead` in `mods`, `withdraw` and `request-grant`; a give request uses ordinary app consent.
P22: `env(prefix)` maps one to one to `Grant::Env { prefix }` in `mods`, `withdraw` and `request-grant`; a give request uses ordinary app consent and shows filtered matching names. An older manager whose WIT lacks this variant has the same decode limit as the P21 variant.
S481: the no-payload `http-any` case of the existing `manage.grant` WIT maps to `Grant::HttpAny` in `mods`, `withdraw` and `request-grant`. Its manager JSON is `"http-any"`. A give request uses the app's stronger words. An older manager missing this case has the same decode limit while any installed mod holds `HttpAny`. The case was added in place to the 0.1.0 and 0.2.0 WIT copies; the interface versions remain unchanged.
P16: `followed-keys` maps one to one to `Grant::FollowedKeys` in `mods`, `withdraw` and `request-grant`. Its request uses the app's normal grant consent. `Http` keeps its existing mapping and authority; only its app words change.
Known limit: adding `followed-keys` to `manage.grant` at `watane:host@0.1.0` can make an older manager unable to decode `mods()` once a mod holds it, as with A2's `claude-code` cases.

| Function | Kind | Does | Failures (`failure.code`) |
|---|---|---|---|
| `mods` | read | the `mod-info` of every installed mod, in local-name order, from `Host::mods` (2.1); the manager itself included | none |
| `disable(local)` | reduction | `Host::disable` (4.4), after `Confirm::reduced` (12.1); a disabled mod stays disabled (ok), outside a preview install of its folder (4.3) | `no_mod` |
| `withdraw(local, grant)` | reduction | `Host::revoke` (4.4), after `Confirm::reduced`; an ungranted grant stays ungranted (ok) | `no_mod`, `not_declared` |
| `close-page(local)` | reduction | `Confirm::reduced` with `ClosePage`: the app closes the mod's window, if one is open; the host itself has nothing to close | `no_mod` |
| `open-page(local)` | direct (Q31) | `Confirm::reduced` with `Reduction::OpenPage`: the app opens or focuses the window `mod-<local>`, and opens none while a consent request is open; the call gives no authority | `no_mod`, `bad_request` (the mod is off or has no page) |
| `request-install(release, link)` | request | asks the app to install the release (`Ask::Install`); a `link` of a channel the home does not read gets a first consent to read it (Q30, app 17.3) | `bad_request`, `request_open`, `refused` |
| `request-update(local)` | request | asks the app to install the update that it offers for the mod (`Ask::Update`) | `no_mod`, `request_open`, `refused` |
| `request-enable(local)` | request | asks to enable a disabled mod (`Ask::Enable`) | `no_mod`, `bad_request` (enabled), `request_open`, `refused` |
| `request-grant(local, grant)` | request | asks to give a declared, ungranted grant (`Ask::Grant`); `picked-folder` is refused even when declared, because only native app details can reattach it | `no_mod`, `not_declared` (also `picked-folder` request), `bad_request` (granted), `request_open`, `refused` |
| `request-remove(local, delete-data)` | request | asks to remove the mod, and with `delete-data` its state (`Ask::Remove`) | `no_mod`, `request_open`, `refused` |
| `request(id)` | read | the state of a request of this manager; `none` for an id it never got, or that a failed call made | none |

`mod-info` is `InstalledMod` (2.4) field by field except `picked_folder`, which is deliberately omitted: `identity` as is;
`slug`, `version`, `publisher`, `release`, `origin` and the interface
names of `grants` and `links` as their `Display` texts; `has-page` is
true when the mod has `ui/` (`page` may still be `None` before
`serve`); `grant` as in Names above.

`release` is a `ReleaseRef` text; `link` is the link text of the
channel or index that lists it, or `none`. A removal is a request with or
without `delete-data`, and so is `enable`: section 18 Q28 and Q29 hold the
human's choice, and both answers keep this interface.

**When effects happen.** A reduction, `open-page` or a request is not applied
inside the call. Like an event (9.1), it goes to the store's outbox in order,
and joins the chain effects only when the manager's invoke succeeds. A failed
call reduces nothing, opens no page and asks nothing. After the invoke that
started the chain returns (a top-level call, a tool call, or one delivery of
9.2), and
before the chain's events are delivered, the host applies the chain's
manage effects in order. Before each one it checks again that the manager
holds `Manage` and is enabled, and drops the effect if not (Q24's rule).
An effect whose host function fails then (its mod was removed meanwhile)
is dropped and logged; a dropped request ends `denied`.
A read inside the call sees the catalog as it is at that moment, not the
effects queued before it. A `request(id)` for an id that this call queued
returns `pending`.

**Requests.** A request id is 32 lowercase hex characters from 16 random
bytes; the host returns it at once and the request starts when its effect
is applied. In a preview, or a participant home without an app, every
`request-*` fails with `refused` ("a preview has no consent view" or "no
app is attached to decide the request") and queues nothing. Then:

1. At most one request of a manager is pending. A second fails with
   `request_open` ("<local> already has a request open: <id>"), checked
   at the call against pending and queued requests.
2. The host builds `ManageRequest { id, by, ask }`, calls
   `Confirm::manage` when the effect is applied, and polls the future on
   its own thread with a small tokio runtime, so a request needs no
   served host. The future resolves to `ManageOutcome`; the request becomes `approved`, `denied`
   or `failed(<message>)`.
3. When the manager loses `Manage` (withdraw, disable or remove of the
   manager, by anyone), the host drops the futures of its pending
   requests, which removes their consent requests (app 6.1: a dropped
   `ask` leaves the queue); each becomes `denied`.
4. The host keeps the 32 newest finished requests of each manager, in
   memory only. A restart forgets them; a pending request ends `denied`
   with the app (W19).

For an install or an update that the app runs for a request, it calls
`Host::install(plan, Requester::Mod(by))`. With that requester the host
checks at step 1 of 4.3, and again before the commit, that `by` holds
`Manage` and is enabled (else `refused`), and calls `Confirm::install` for
every plan, also one that needs no confirmation (12.1). So an update with
no new grant still reaches the consent view when a manager asked for it.

**The catalog message.** After each catalog write (install, update,
enable, disable, remove, grant, revoke, bind) and each change of a request
state, the host sends `{"type":"catalog"}` (8.4) to the pages of every
enabled mod that holds `Manage` granted. A manager page re-reads through
its own logic.

**Who reaches a manager.** The grant is the manager's, whoever calls it:
its page, an agent with a toolset that names its functions, a mod with a
call grant to it, or a delivery. The host does not narrow this; a manager
reads `watane:host/caller` when it cares (dev's template says so). A
request still needs the participant in the consent view (F-AGENT-4).

The refusal of a preview or of a home without an app comes before every
other check of a `request-*`, so a preview answers `refused` even for an
enabled mod.

**In a harness** (2.6), the manage import is linked to fakes:
`mods` and `request` return the file's fake for
`watane:host/manage`, else `[]` and `pending`; every reduction returns
`ok` (`open-page` too) and every request `ok("r1")`, `ok("r2")`, ... in call order across
the calls of one harness (a failed call takes no number), unless
the file fakes it. Each reduction, `open-page` and request is recorded in
`Outcome.manages` as a `ManageRecord`, in call order; reads are not
recorded. A failed call records none.

### 6.11 Followed keys (P16, proposed)

```wit
interface followed-keys {
  enum error { no-app, unavailable }
  record followed-key { key: string, location: option<string>, compromised: bool }
  %list: func() -> result<list<followed-key>, error>;
}
```

`FollowedKeySource: Send + Sync + 'static` has `fn list(&self) -> Result<Vec<FollowedKey>, FollowedKeyError>`. `FollowedKey` has `key: String`, `location: Option<String>`, and `compromised: bool`; `FollowedKeyError` is `Unavailable`. `Confirm::followed_keys(&self) -> Option<Arc<dyn FollowedKeySource>>` delivers the app source; `None` maps to WIT `no-app`, and `Unavailable` maps to `unavailable`. The preview source is internal to host. A failed second grant check after taking a snapshot fails the whole call with `not_granted`; it never returns the snapshot. The linker handles this import with a live grant check before and after the source call.

App supplies `FollowedKeySource` over `Dist::followed()`: sorted `(ChannelView.channel.to_string(), ChannelView.base, matches!(ChannelView.status, Status::Compromised { .. }))` for records with `followed == true`, including `follow_derived`. Exclude own identity and non-followed index/listing records. A missing base yields `location: none`; a compromised record remains visible. Do not fetch a channel. Check the live `FollowedKeys` grant before and after the snapshot. No app yields `no-app`; an empty list yields `[]`. In preview mode a fixture source returns `[]` by default, even with no app. An ungranted import uses the W9 stub and fails the whole call with `not_granted`.

### 6.12 Identity signing (P17, proposed)

`watane:host/identity-sign@0.1.0` has `own-public-key() -> result<string, error>` and `sign(purpose: string, bytes: list<u8>) -> result<signed, error>` where `signed` is `record { asker: string, signature: list<u8> }`. Errors are `no-app`, `no-identity`, `own-head-unconfirmed`, `compromised`, `refused`, `unavailable`, `invalid-request`. Key is 52-character z-base-32; signature is 64 raw Ed25519 bytes. Purpose is 1–64 printable ASCII bytes from `A-Z a-z 0-9 . _ - /`, with no empty slash component or leading/trailing slash; payload is at most 65,536 bytes. A zero-length payload is valid. Invalid input fails before asking.

The W9 stub fails an ungranted import with `not_granted`. The host checks `IdentitySign` before asking and gives the source a `still_granted` callback that dist calls before the prompt and again after yes. `still_granted` is true when the registry holds an enabled mod under the caller's local name, with the same asker identity, that holds `IdentitySign`. A removal and reinstall under the same local name during a prompt may pass that grant recheck; the old call is interrupted and cannot commit its own writes or return normally. The host obtains the asker identity, the installed name, the origin and the origin client from the call transport and the catalog, never from mod arguments. `name` is the installed local name; `origin` is the publisher key for a release and `local` for a folder mod. The whole `IdentitySigner::sign` call may wait for dist's mutex or earlier prompts. A yes returns the signed result to the guest, and a nested caller or collector of the signer returns it too; after denial or prompt timeout the import returns `refused`. No signature is made on a timeout or denied answer. A later guest trap can still discard its own return value, but the wait itself does not impose a call deadline. `own-public-key` waits for no person.

`IdentitySignAsk` and `IdentitySignError` are owned here; app 9.2 maps the ask to dist 3's `ModSignRequest`, and dist 5.1.1 owns its confirm and grant recheck. The host interface is:

```rust
pub struct IdentitySignAsk {
    pub asker: String,         // installed <publisher>/<slug> or local/<slug> from transport
    pub name: String,          // installed local name from the catalog
    pub origin: String,        // publisher key of a release, or `local`; from the catalog, never a mod argument
    pub origin_client: Option<String>, // Some(origin client) only when an agent tool started the chain (19.5); None for a page, a mod call or a firing
    pub purpose: String,
    pub bytes: Vec<u8>,
}
pub struct IdentitySignResult { pub asker: String, pub signature: [u8; 64] }
pub enum IdentitySignError {
    NoIdentity, OwnHeadUnconfirmed, Compromised, Refused, Unavailable,
    InvalidRequest, IdentityChanged, NotGranted,
}
pub trait IdentitySigner: Send + Sync + 'static {
    fn public_key(&self, asker: &str) -> Result<String, IdentitySignError>;
    fn sign(&self, ask: IdentitySignAsk, still_granted: Arc<dyn Fn() -> bool + Send + Sync>)
        -> Result<IdentitySignResult, IdentitySignError>;
}
// Confirm::identity_signer() -> Option<Arc<dyn IdentitySigner>>.
```

> 0.2.0: built in A4. `sign` is an `async func` (`spec/design/S434.md` 1.3, 19.1): the host runs `IdentitySigner::sign` off its store's thread, so the guest's task waits for the person while the instance serves other calls, and no guard holds the wait. The 0.1.0 path below still calls the signer on its calling thread. The trait, the errors and the checks stay.

App 9.2 implements this trait in process; the host calls it on the calling thread of the chain, and the callback is `Send + Sync` so the app may also move it to a blocking thread. `None` source maps to WIT `no-app`; preview maps to `no-identity`. The app maps dist 3.1 errors to the host-owned error; the host maps that error to WIT:

| Dist error | `IdentitySignError` | WIT result |
|---|---|---|
| `NoIdentity` or log `NoIdentity` | `NoIdentity` | `no-identity` |
| `OwnHeadUnconfirmed` or log equivalent | `OwnHeadUnconfirmed` | `own-head-unconfirmed` |
| `Compromised` or log equivalent | `Compromised` | `compromised` |
| `Refused` | `Refused` | `refused` |
| `InvalidModSign` or log `InvalidModSign` | `InvalidRequest` | `invalid-request` |
| `NotGranted` | `NotGranted` | whole call `not_granted` (W9) |
| `IdentityChanged` or log `IdentityChanged` | `IdentityChanged` | `unavailable` |
| other log, I/O or app failure | `Unavailable` | `unavailable` |

The WIT `signed` record returns the exact transport-derived asker and signature. Host interprets no statement and verifies nothing. In Harness only an explicit fake can succeed; host 2.6 owns the fake shape.

P17 build stage: after pkg adds `IdentitySign`, add the WIT import, linker row, signer source and explicit Harness fake. `host::p17_two_fixture_contract` uses `signer-holder` and `signer-bystander`: only the holder reads the key, refusal makes no signature, yes makes one strict-verifying signature for exact asker, purpose and bytes, and withdrawal during the ask refuses. It also pins successful consent without a call clock: an approving signer returns `{"ok":{"asker":"local/signer-holder","signature":[...64]}}`; a denial returns `refused`; a caller mod that calls the holder, which signs, returns the holder's `signed`; a collect subscriber that signs is in the collector's list.

### 6.13 Host-made folder (P16)

`PickedFolder` binds one new, empty root per installed identity, or reattaches its kept root. The grant is allowed only for a logic world import of `watane:host/picked-folder@0.1.0`, derived by pkg 4.5; there is no mod.toml path. The import is linked only to checked operations, never to a WASI preopen. A root retained after a dropped import is unreachable until a later approved re-import. At host-home initialization the host creates a private parent at `<home>/folders/` (0700), outside `mods/`, `state/`, `app/`, `dist/` and user projects. A root is generated by the host using an unpredictable 128-bit name and created exclusively with 0700 on Unix or an owner-only ACL on Windows. The parent has the same owner-only rule. The path is never accepted from a page, picker, mod, CLI, local API or manager. The host records only the generated name and file identity in `installed.json`; another install cannot claim it. It opens the saved root by descriptor and checks identity before each operation. A missing, replaced, linked or non-directory root fails closed. No process may resolve a path from the grant to the wider home. A malicious local actor with write access to the parent or mount control is outside this confinement claim.

```wit
interface picked-folder {
  enum error { bad-path, outside-root, not-found, not-regular, too-large, exists, not-empty, io }
  %list: func(path: string) -> result<list<string>, error>;
  read: func(path: string) -> result<list<u8>, error>;
  write: func(path: string, bytes: list<u8>) -> result<_, error>;
  remove: func(path: string) -> result<_, error>;
  rename: func(%from: string, to: string) -> result<_, error>;
}
```

Paths are `/`-separated UTF-8 components of 1–255 bytes, at most 4096 bytes total. Only `list("")` names the root. Reject `.`, `..`, empty components, leading/trailing slash, backslash, colon, NUL, controls, trailing space or dot and Windows device names `CON`, `PRN`, `AUX`, `NUL`, `CONIN$`, `CONOUT$`, `CLOCK$`, `COM1`–`COM9`, `LPT1`–`LPT9` and superscript `COM¹`–`COM³` / `LPT¹`–`LPT³` (case-insensitive, including extensions). Open every intermediate component descriptor-relative with `O_NOFOLLOW|O_DIRECTORY` (Windows: handle-relative `FILE_OPEN_REPARSE_POINT`); reject symlinks, junctions and reparse points, special files, and regular files with `nlink > 1`. Open leaves nonblocking and check with `fstat`. `write` creates missing parent directories and replaces a regular file by an exclusive temporary 0600 file plus atomic rename, never inheriting executable bits. `remove` takes a file or empty directory, never the root. `rename` moves a regular file or directory within the same root and refuses an existing target. `bad-path` covers grammar; `outside-root` covers escape, link or root replacement; `not-found` a missing source; `not-regular` a special or hard-linked file or wrong file type; `too-large` byte and listing limits; `exists` a rename target; `not-empty` a nonempty directory; `io` other errors. Recursive deletion, including an orphan retry, starts from the saved root path and identity, opens each component descriptor-relative and no-follow, checks root identity first, and never crosses the root device or volume. A link is unlinked as a link, never traversed; a mount point is refused and left for manual cleanup. A replaced root is never deleted. Each root has a 256 MiB total regular-file byte quota and 10,000 total file and directory entries, checked before write, rename or directory creation; quota refusal is `too-large`. A single read, write or list result is at most 8 MiB; depth is at most 32 components, and at most 64 operations run per call. `write` and `rename` enforce the cap on supplied paths; moving a subtree can exceed it and make deletion fail (spec 6 delete-data limit). Deletion is iterative with a bounded number of descriptors, not one descriptor per level. A hostile granted mod can still make delete-data fail; such a root remains inaccessible, and failed orphan cleanup at open is logged and skipped without aborting `Host::open` or other mods. These are the concrete bounds (P3.2). A revoked or withheld grant uses the W9 `not_granted` failure, not a WIT error. A started operation may finish after revocation (AR1).

### 6.14 Followed member read (P21)

```wit
interface followed-read {
  enum error { no-app, unavailable, not-eligible, invalid-base, invalid-path, too-large, timeout, failed }
  record response { status: u16, body: list<u8> }
  get: func(key: string, path: string) -> result<response, error>;
}
```

The `FollowedRead` grant is derived only from this import; an ungranted import uses the W9 `not_granted` stub. Types: `FollowedReadRow { key: String, base: String }`; `FollowedReadError { Unavailable }`; `FollowedReadSource: Send + Sync + 'static` has `fn list(&self) -> Result<Vec<FollowedReadRow>, FollowedReadError>`. `Confirm::followed_read(&self) -> Option<Arc<dyn FollowedReadSource>>` provides the app source; `None` maps to `no-app`, `Unavailable` to `unavailable`. App source uses `Dist::followed_explicit()` (dist 4.4): only an explicit follow call marks provenance, and only while `followed == true` and status is not `Compromised`. An install of a mod link does not mark it; a channel-only link pasted into Install is an explicit follow (app 9.4 step 1). The base used is the first of `bases` that is in `explicit_followed`; for a legacy record with empty `bases`, `base` is eligible only when it is also in `explicit_followed`. Otherwise the key is `not-eligible`; an evicted base is not selected. A derived, learned, mirror, listed, index or merely installed publisher base is ineligible. The host checks grant and source before connecting; unavailable source gives `unavailable`, absent app `no-app`, missing or ineligible key `not-eligible`, malformed base `invalid-base`.

No invitation-only key is eligible until app/dist TECHNICAL define the accepted-invitation record and its removal; a link from a mod, a listing or an index is never an invitation.

The base must be HTTPS, without userinfo, query or fragment. Path is at most 2048 bytes, slash-separated nonempty segments made solely of ASCII `A-Za-z0-9-._~`, excluding `.` and `..`; `%` and `;` are refused. Parse and join once, compare whole segments of the parsed URL against the base path, then connect to that URL. `invalid-path` covers grammar and escape. Only GET; no request body, caller headers, account, cookie, redirect or retry. Send `Accept-Encoding: identity`; do not decompress. Return only status and body, no headers. Response head is capped at 32 KiB and body at 4 MiB per call; excess gives `too-large` with no partial body. Connection and read waits have an independent 10 s timeout (`timeout`); a timed-out DNS lookup does not hold the call while the runtime shuts down. Transport errors yield `failed` without credentials in their text.

The host implements dist 4.5's address predicate locally, without a new crate or a host-to-dist dependency. Refuse `localhost` and `.localhost` (trailing dots ignored), and IP literals that are loopback, unspecified, RFC 1918 private (10/8, 172.16/12, 192.168/16), fc00::/7 ULA, link-local, 100.64/10 shared, 198.18/15 benchmarking, 0/8, fec0::/10 site-local, 224/4 or ff00::/8 multicast, 240/4 reserved, or 64:ff9b:1::/48 local-use NAT64. Apply IPv4 rules also to embedded IPv4 in IPv4-mapped, IPv4-translated, IPv4-compatible, 64:ff9b::/96 NAT64 and 2002::/16 6to4 forms. Resolve the name once; any local answer refuses the whole name. Check and connect share that one resolution, including answers beyond the first 16; the checked address is the dialed address. Local-address refusal is `failed` to the mod. In debug builds only, `FollowedReadTestNet` supplies a fake resolver with all answers for a name and a test TLS root. Its sole local-address exemption is one named test server socket address; adversarial loopback tests leave that exemption unset. No test roots or loopback exemption exist in a normal build. A name given by the person may resolve inside their network (split-horizon DNS, or a LAN service with a publicly trusted certificate); the address guard refuses the connect. TLS name checks alone cannot stop a connection to a rebound local address. An in-flight request may finish after revocation. The host reads no statement format and attests no content.

What this does not protect: a hairpin-NAT WAN address, a LAN host's global IPv6 address, or this machine's own public addresses can pass the public-address check.
Teredo (`2001::/32`) and other IPv6 transition forms are not covered by the address predicate.

### 6.15 Environment prefix (P22)

`watane:host/env@0.1.0` defines `get: func(name: string) -> option<string>` and `names: func() -> list<string>`. `Host::env_names(&self, prefix: &str) -> Vec<String>` uses the identical filtered inventory for app consent and manager details. On each invocation the host checks the active mod's live `Env { prefix }`; no grant reaches the W9 `not_granted` stub. A name outside the prefix, invalid, protected, or absent returns the same `none`, with no existence signal. `names` returns bytewise sorted, unique matching names only, never values. The host chooses `EnvSource::Process` for a home or `EnvSource::Fixture(BTreeMap<String,String>)` for a preview once at start; every read and inventory uses that source. `Host::set_env_fixture(&self, path: &Path) -> Result<(), HostError>` reads a UTF-8 JSON object into a fixture map before serving; malformed JSON, duplicate or invalid names, a missing file, or a call after serving returns `HostError::BadRequest`. A participant home refuses it with `HostError::BadRequest` even for a valid file. Preview never falls back to process environment. The host exports `EnvFixture` as its strict JSON decoder so maker tools validate the same object before spawning; `set_env_fixture` decodes it again from the supplied file. `Host::env_value` is called only after the linker checks the live prefix and protected-name registry.

The single pkg 4.2/host rule refuses every prefix beginning `WATANE_` except `WATANE_VAULT_` and prefixes beneath that fixed subtree. Protected exact names are `HOME`, `USER`, `LOGNAME`, `LANG`, `TMPDIR`, `SHELL`, `PATH`, `CLAUDE_CODE_OAUTH_TOKEN`, `HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY`, their lowercase proxy spellings, `SSL_CERT_FILE`, `SSL_CERT_DIR`, `CURL_CA_BUNDLE`, and `REQUESTS_CA_BUNDLE`; protected families include `LC_*`, `XDG_*`, `GITHUB_*`, `GH_*`, and `CARGO_*`. The registry also covers every other app/host-consumed or Claude-passed name. Outside the fixed `WATANE_VAULT_` subtree, a prefix that begins a protected exact name, or overlaps a protected family in either direction, is refused at parse time. A protected name inside the fixed subtree is excluded at read time. `CLAUDE_CODE_` and `WATANE_DRIVER_` are refused at parse time; even a legacy grant cannot read `CLAUDE_CODE_OAUTH_TOKEN`. The registry is owned by pkg 4.2, shared with the app's filtered inventory and updated with new host environment consumers. Values never enter errors or logs; WASI environment remains empty (6.5).

`watane:host/caller@0.1.0` also defines `request-scope: func() -> option<string>`. Only an inbound provider Call frame may return a scope: the broker supplies the authenticated caller, callee and interface, and rechecks that caller's currently approved Call for that provider and interface. The returned bytes are the scope from the pinned caller release, or the checked installed package `mod.toml` for a local caller, at the unversioned Call key, if that exact scope was approved; otherwise none. A bound `to` receives the scope; the pinned provider does not receive it while the bind is active. On local re-install, `same_consent` compares old and proposed checked package scopes. A provider cannot select another caller. Nested calls save and restore frames; collect subscribers use their own frame and cannot inherit an unrelated scope. The async collect refusal path aborts the current frame after awaiting a blocking task; concurrent frame changes remain an unproven limit of this pattern, also used by nested calls since A3.

## 7. State

One redb database at `state/state.redb`.

| Table | Key | Value |
|---|---|---|
| `s/<id>`, one per mod | `&str` state key | `&[u8]` value |
| `sizes` | `&str` `<id>` | `u64` stored bytes (keys + values) |
| `timers` (step 11) | `&str` `<id>/<timer id>` (`timers/<mod>/<id>` in 19.6) | `&str`: JSON text `{"due":<unix ms>,"origin":"<identity of the origin client>"}`; not counted in `sizes` |
| `host` (step 11, stage A2) | `&str` name; the one key `generation` | `u64`: the start number that `host-info.generation()` returns (19.1); not counted in `sizes`; stage A2 (S99) creates the table |
| `scratch` (step 11, stage A2) | `&str` the 32 hex chars of a scratch workspace id (19.3, Folders) | `&str`: the identity of its owner, the origin client of the launch that made it; not counted in `sizes` |
| `sessions` (step 11, stage A3) | `&str` a Claude Code session id, as `system/init` reports it (19.3, Folders, "Sessions are the origin client's") | `&str`: the identity of the origin client whose run reported it; not counted in `sizes` |

`<id>` is the first 32 hex chars of `blake3(identity)`. State follows the
identity, not the local name (section 18, Q2).

A transaction lives for one invoke of one mod:
- It has an overlay `BTreeMap<String, Option<Vec<u8>>>` (`None` = deleted)
  and a redb read transaction opened at the first read.
- `get` reads the overlay first, then the read transaction.
- `put` checks `key_bytes`, `value_bytes` and `call_write_bytes`, then
  writes the overlay. `delete` writes `None`.
- Commit: if the overlay is empty, nothing. Else one write transaction:
  for each key, compare with the stored value; skip equal values; insert or
  remove and adjust the size. If the size passes `quota_bytes`, abort
  (nothing is written) and fail the call with `limit`/`state_quota`.
  Commit with redb's default durability. "Changed" is true when at least
  one value changed.
- Delete data: delete table `s/<id>` and remove `sizes[<id>]` in one write
  transaction.

Step 11: the `timers.after` and `timers.cancel` of a chain that reach its
top-level invoke (19.6, the chain rule) are written to the `timers` table in
the write transaction of that invoke's commit, also when its own overlay is
empty; so a top-level call's writes and the chain's timers commit whole or
not at all, and a rolled-back call's timers are never written. Every commit keeps redb's default
durability (full: one fsync per write); a request is applied only after its
chain's commits (N4, 19.6).

A put of the stored value is no change, so a page that re-reads on
`changed` cannot loop through a read function that writes the same value.

The 0.2.0 per-task transaction and `state.commit` below are implemented in S443 (A3).

**0.2.0 state** (S434 2.3; C2, C11). A transaction belongs to a task (6.5), not to
an invoke: reads see its own writes, nothing is visible before commit, and a trap
drops it. A task's writes commit when it returns its value, and the host passes
the value on only after the commit (6.6 step 3). Two changes:

- **`state.commit: func() -> result<_, state-error>`** commits what the task wrote so
  far, with its timers (19.6), and starts a new transaction. A call that waits a
  long time calls it first, so its progress survives a restart. After an async export
  returns, its later writes commit only at an explicit `state.commit`; what is left
  uncommitted when the task or its instance ends is dropped. A task on borrowed
  authority is refused this import before `task.return` and cancelled after it (19.5,
  Borrowed authority).
- **`state-error::conflict`.** A commit fails `conflict` if a key that the
  transaction read and then wrote was committed by another task since the read.
  Nothing of that commit is written; its writes and reads are dropped, as after a
  commit, and the task can read again and retry. Lost updates are refused. A blind
  write (a key written without reading it) is last-writer-wins. A sync export never
  sees `conflict`: from its start to its commit, no other call of the mod commits
  (6.6 step 2).

The size checks, the quota and the write transaction above do not change. `timers`
rows are written in the same write transaction (19.6).

## 8. Server and pages

### 8.1 Binding and routing

`serve(port, extra_api)` binds `127.0.0.1:<port>` and `[::1]:<port>`, and
serves both with one router (macOS resolves `<x>.localhost` to `::1`
first), and no other address. Port 0: `[::1]` takes the port that
`127.0.0.1:0` got; on a clash, try again, at most 8 times. A failed bind is
`port_in_use`, with one exception: when `[::1]` fails because the machine has
no `::1` (`AddrNotAvailable`, or the OS error `EAFNOSUPPORT`: a kernel
without IPv6, as in a Linux container), `serve` serves `127.0.0.1:<port>`
alone and prints one line on stderr, `watane: no IPv6 loopback (::1); serving
127.0.0.1 only`. Every other `[::1]` failure stays `port_in_use`, and the
`Ready` line does not change. The choice is made once, at bind time: if a
privileged change adds `::1` later, the running host does not bind it
(section 14, not protected). Then it writes `run.json`. A second `serve` is
`already_serving`.

Every request must have exactly one `Host` header. Repeated headers get
421, `text/plain; charset=utf-8`, "unknown host". The value is matched
byte for byte, with no case folding or normalization:

| Host header | Service |
|---|---|
| `localhost:<port>`, `127.0.0.1:<port>`, `[::1]:<port>` | API host: `/api/...` (section 11), `/mcp/...` (section 10) |
| `<label>.localhost:<port>` with `<label>` a valid local name | the mod origin of `<label>` |
| anything else, or a missing header | 421, `text/plain; charset=utf-8`, "unknown host" |

The exact host check stops DNS rebinding: a page of another site that
resolves its name to 127.0.0.1 sends its own name in `Host`.

No response carries an `Access-Control-Allow-Origin` header. Preflight
requests receive no `Access-Control-Allow-*` headers.

On the API host, a request with an `Origin` header gets 403 `forbidden`.
Any other path outside `/api/` and `/mcp/`, and any unknown path under
`/api/`, gets 404 `not_found` ("unknown API route").
A transport refusal (a wrong `Origin`, method, route, type or size) answers
`{"error":{"code":"forbidden"|"not_found"|"bad_request","message":"..."}}`
with its status, before any handler runs.
A built-in route refuses a declared length above its limit before reading any
body bytes. A 413 refusal sends the response and closes the connection without
waiting for unread body bytes. A client that is still writing may
see a reset before it reads the 413; the status is enough for the client to
know that the body was too large, and no unread byte is ever read as a
request (S91 adversary: a request hidden in the overflow is not served).
On an uninstalled mod origin, every path answers 404 `text/plain; charset=utf-8`.
A disabled mod answers 409 `disabled` on a valid `/call`; its pages and
events answer 404. A missing page file of an installed mod answers 404 on any
method.

`extra_api` is merged into the API host's router. Its routes must be under
`/api/` and must not use the paths of section 11 (axum panics on an
overlap, at `serve`). They get the host check and the `Origin` refusal.
The 64 KiB body limit applies only to the routes of section 11; an
`extra_api` route sets its own `DefaultBodyLimit` (app's publish takes a
package of up to 64 MiB). A mod origin never reaches them.
An `extra_api` route keeps axum's own refusal when its limit is passed,
with no early 413 and no added `Connection: close`.
HTTP/2 without TLS (h2c) is accepted by `axum::serve`. The host check reads
only the `Host` header, never `:authority`, so an h2c request without a
usable `Host` header (one that sends `:authority` alone) is answered 421.
An h2c request that also sends a `Host` header gets the same routing checks
as HTTP/1.1. Reading `:authority` is a later spec call.

### 8.2 `POST /call`

| Check | Failure |
|---|---|
| method is `POST` | 405, `Allow: POST` |
| `Origin` is exactly `http://<local>.localhost:<port>` | 403 `forbidden` |
| `Content-Type` is `application/json` (parameters allowed) | 415 `bad_request` |
| body at most 1 MiB | 413 `bad_request` |
| body is `{"fn": "<interface>.<function>", "args": <object, array or null>}`; no other field | 400 `bad_request` |

A missing `Origin` gets the message "the Origin header is missing; it must
be http://<local>.localhost:<port>". A wrong, malformed, empty or repeated
`Origin` keeps "Origin must match the mod origin". Both use 403 `forbidden`.

A body-size refusal closes the HTTP/1 connection, so an unread body
cannot affect a later request on that connection.

An ordinary `/call` has no page connection in its chain, even if its body
names one. The host rejects that field. A call that needs a page connection
uses the bidirectional `/channel` of 8.4; the host takes its connection id
from that channel, never from a message field. A call on one channel cannot
carry another channel's id. A call sent before a channel is ready can use
ordinary `/call` and gets no connection id.

The call runs as `Caller::Page` on a 16 MiB thread. Success: 200
`{"value": <json>}`. Failure: the status of section 2.2 and
`{"error": <CallError JSON>}`.

### 8.3 Page files and headers

`GET` and `HEAD` of any other path serve a file of `generations/<active-id>/mods/<local>/ui/`:
- Percent-decode the path (it must be UTF-8). `/` is `index.html`.
- Refuse (404) a path with an empty segment other than the leading `/`, a
  segment that starts with `.`, a `\` or a NUL byte, or a path whose
  canonical form is outside the canonical `ui/`.
- `/watane.js`, `/call`, `/channel` and `/events` are the host's, also when `ui/` has
  such a file.

Content types: `.html` `text/html; charset=utf-8`; `.js` `.mjs`
`text/javascript; charset=utf-8`; `.css` `text/css; charset=utf-8`; `.json`
`.map` `application/json`; `.wasm` `application/wasm`; `.svg`
`image/svg+xml`; `.png` `image/png`; `.jpg` `.jpeg` `image/jpeg`; `.gif`
`image/gif`; `.webp` `image/webp`; `.ico` `image/x-icon`; `.woff2`
`font/woff2`; `.woff` `font/woff`; `.txt` `.md` `text/plain; charset=utf-8`;
others `application/octet-stream`. A 404 has `text/plain; charset=utf-8`.
A missing or refused file path returns 404 for every method. An existing
file, including `/watane.js`, returns 405 with `Allow: GET, HEAD` for
methods other than GET and HEAD.

Every response of a mod origin carries these headers:

```text
Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; media-src 'self' blob:; connect-src 'self' ws://<local>.localhost:<port>; worker-src 'self'; manifest-src 'self'; form-action 'self'; base-uri 'none'; frame-src 'none'; frame-ancestors 'none'; object-src 'none'
X-Content-Type-Options: nosniff
Referrer-Policy: no-referrer
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Resource-Policy: same-origin
Cache-Control: no-store
```

The policy allows no inline script and no network outside the origin. Its
WebSocket source names exactly the page's own mod origin and port. A
page runs as a top-level view, never in a frame.

### 8.4 Page channel and `GET /events`

`GET /channel` upgrades to a WebSocket only from the exact mod origin. The
host opens one page connection for that socket, chooses its 128-bit random
id, and sends `{"type":"connection","id":"<32 hex>"}` first. It accepts
call messages `{"id":"<page sequence>","fn":"<interface>.<function>",
"args":<object, array or null>}` and replies on the same socket with
`{"id":"<page sequence>","value":<json>}` or `{"id":"<page sequence>",
"error":<CallError JSON>}`. The `id` correlates a reply only; it carries
no authority. A call's chain carries only this socket's host-owned
connection id. Closing the socket ends its page connection and its streams;
a reconnect gets a new id. The event messages below are sent as JSON text
frames on this same socket. `watane.call` and `watane.on` keep their public
signatures. Incoming messages are limited to 1 MiB and 32 calls in flight
per channel; more in-flight calls receive `full`.
For a malformed call with a readable string `id` (including unknown fields,
invalid `args`, or an overlong `id`), the host replies with that `id` and
`bad_request`. If no string `id` can be read, it closes the channel so
pending `watane.call` promises reject. Ping, Pong and binary frames are ignored;
a binary frame is not a page call and receives no reply.

The legacy `GET /events` is read-only and cannot confer a connection id on
any call. It remains available for event consumers that do not need a page
connection. The bus announces a legacy connection id to track and close its
subscriber. Its SSE framing is:

- If an `Origin` header is present and is not the exact mod origin: 403.
  A same-origin `EventSource` sends none (section 14, not protected).
- Response: `Content-Type: text/event-stream`, the headers of 8.3. Each
  message is `data: <json>\n\n`. Every 15 s without a message, the server
  sends `: ping\n\n`.
- Messages: `{"type":"changed"}`, `{"type":"reload"}`, from step 10
  `{"type":"catalog"}` to the pages of a manager (6.10), and
  `{"type":"event","from":"<emitter local>","interface":"<full outlet name>","function":"<name>","args":{...}}`
  with `args` by parameter name in the encoding of 6.9. A page gets only
  events emitted by its own mod, never events received from another mod.
- Step 11: the first message of each connection is
  `{"type":"connection","id":"<128 random bits as 32 hex chars>"}`, the id
  that the host binds to that transport. An `/events` id cannot become a
  caller's connection id. A stream whose consumer is the
  connection delivers `{"type":"stream","stream":"<id>","items":[{"seq":<n>,"body":"<text>"}]}`
  (the item bytes as a string, invalid UTF-8 as U+FFFD) and, at its end,
  `{"type":"stream-end","stream":"<id>","outcome":<outcome in the encoding of 6.9>}`.
  These come through the connection's own lossless queue (9.3), never the bus.
- A receiver that lags on the bus (section 9.3) gets one
  `{"type":"changed"}` in place of the lost messages.
- The stream ends when the mod is disabled or removed, or the server stops;
  its streams then end `gone` (19.2). The same holds for one connection: when
  it closes, the streams whose consumer it is end `gone` (19.2, Ends), and
  they are not carried over to a later connection; a page that opens a new
  connection opens its streams again (8.5, Connection replaced).

### 8.5 `watane.js`

Served at `/watane.js` on each mod origin, `text/javascript; charset=utf-8`.
A page loads it with `<script src="/watane.js"></script>`. Exact source:

```js
// watane.js: the page side of a watane mod. It reaches only its own mod.
(() => {
  const handlers = new Set();
  const pending = new Map();
  let socket = null;
  let opening = null;
  let connection = null;
  let sequence = 0;
  let retry = null;
  class WataneError extends Error {
    constructor(code, message, limit) {
      super(message);
      this.name = 'WataneError';
      this.code = code;
      this.limit = limit;
    }
  }
  const disconnected = () => new WataneError('connection', 'The page connection closed');
  const dispatch = (message) => {
    if (message.type === 'connection') {
      const previous = connection;
      connection = message.id;
      if (previous === null) return;
      message = { type: 'connection', id: message.id, previous };
    }
    if (message.type === 'reload') { location.reload(); return; }
    for (const handler of handlers) {
      try { handler(message); } catch (error) { console.error(error); }
    }
  };
  const open = () => {
    if (socket && socket.readyState === WebSocket.OPEN) return Promise.resolve(socket);
    if (opening) return opening;
    if (retry !== null) { clearTimeout(retry); retry = null; }
    const url = new URL('/channel', location.href);
    url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:';
    let channel;
    try { channel = new WebSocket(url); } catch (error) { return Promise.reject(error); }
    socket = channel;
    opening = new Promise((resolve, reject) => {
      channel.onopen = () => {
        opening = null;
        dispatch({ type: 'changed' });
        resolve(channel);
      };
      channel.onerror = () => {
        if (opening) { opening = null; reject(disconnected()); }
        channel.close();
      };
      channel.onclose = () => {
        if (opening) { opening = null; reject(disconnected()); }
        if (socket === channel) socket = null;
        for (const [id, call] of pending) {
          if (call.channel === channel) { pending.delete(id); call.reject(disconnected()); }
        }
        if (handlers.size && retry === null) {
          retry = setTimeout(() => { retry = null; open().catch(() => {}); }, 1000);
        }
      };
      channel.onmessage = (event) => {
        let message;
        try { message = JSON.parse(event.data); } catch (error) { console.error(error); return; }
        if (message && Object.hasOwn(message, 'id') &&
            (Object.hasOwn(message, 'value') || Object.hasOwn(message, 'error'))) {
          const call = pending.get(String(message.id));
          if (!call || call.channel !== channel) return;
          pending.delete(String(message.id));
          if (Object.hasOwn(message, 'value')) call.resolve(message.value);
          else {
            const error = message.error || { code: 'internal', message: 'Call failed' };
            call.reject(new WataneError(error.code, error.message, error.limit));
          }
        } else dispatch(message);
      };
    });
    return opening;
  };
  const ordinaryCall = async (fn, args) => {
    const response = await fetch('/call', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ fn, args }),
    });
    const body = await response.json().catch(() => null);
    if (response.ok && body && Object.hasOwn(body, 'value')) return body.value;
    const error = (body && body.error) || { code: 'internal', message: 'HTTP ' + response.status };
    throw new WataneError(error.code, error.message, error.limit);
  };
  window.watane = Object.freeze({
    WataneError,
    async call(fn, args) {
      const values = args ?? null;
      let channel;
      try { channel = await open(); } catch (_) { return ordinaryCall(fn, values); }
      const id = String(++sequence);
      return new Promise((resolve, reject) => {
        pending.set(id, { channel, resolve, reject });
        try { channel.send(JSON.stringify({ id, fn, args: values })); }
        catch (_) { pending.delete(id); reject(disconnected()); }
      });
    },
    on(handler) {
      handlers.add(handler);
      open().catch(() => {});
      return () => handlers.delete(handler);
    },
  });
})();
```

The channel opens on the first `watane.on` or `watane.call`. The host binds
the id to that channel; JavaScript sends no connection id. A call that falls
back to ordinary `/call` has none.

**Connection replaced** (stage A2, S99). A WebSocket reconnect opens a
new `/channel` connection (8.4) with a new id, and the streams of the old
connection ended `gone` when it closed. The first `connection` message of a
page stays private, as above. A later one also goes to every `watane.on`
handler, after `connection` is set, as `{"type":"connection","id":"<new
id>","previous":"<old id>"}`, so a call made in the handler already carries
the new id, and a page that sees it opens its streams again. `tests/it/program/pages.rs`
compares the block with `src/watane.js`, and `tests/it/program/connection.rs`
runs the source under `node` (when it is installed) with a stand-in
`WebSocket`.

## 9. Events

### 9.1 Emission

A call to an outlet function appends `(emitter, outlet interface,
function, values, hop)` to the outbox of the store; `hop` is the chain hop.
The outbox joins the chain effects only when that invoke succeeds (6.6). A
nested call that succeeded keeps its events even if its caller fails, as
it keeps its writes.

In a harness, a successful call returns the outbox as `EventRecord`s with
pkg's versioned `InterfaceName` and named JSON arguments. It sends no bus
messages. A failed call drops its outbox.

### 9.2 Delivery

After a top-level call returns from invoke, and with no mod lock held, the
host delivers the chain's events synchronously, before the top-level call
returns its result:

1. Queue the events in emission order.
2. Pop an event. If `event.hop >= limits.hops`, drop it and log. If
   `limits.deliveries` deliveries already ran for this top-level call, drop
   it and the rest of the queue, and log.
3. Send the event message to the emitter's pages.
4. Subscribers: the enabled mods with a subscription link to (emitter,
   outlet interface) and the `Subscribe` grant, in local-name order.
5. For each: a new chain (depth 0, hop =
   `event.hop + 1`), caller `mod:<emitter>` (step 11: origin client the
   subscriber, never the emitter; 19, Terms), invoke the subscriber's
   subscription export, the same function name, the same values. On
   success, append its committed events to the queue. Only the emitter's
   pages get each event message; the subscriber's pages do not get the
   provider's event. On failure, log
   `watane: event <interface>.<function> from <emitter> to <subscriber> failed: <code>: <message>`
   and go on. For an S452 subscription's `err(code)`, `<code>` uses the WIT
   spelling (for example `conflict`). The host drops only that delivery's
   writes and events; even `err(trap)` does not end the
   subscriber's instance. No retry.
6. When the queue is empty, send `{"type":"changed"}` to each mod whose
   state changed in the top-level call or any delivery, in local-name
   order.

Order: events of one emitter arrive in emission order. The emitter never
learns its subscribers. The queue is in memory; a crash loses undelivered
events.

> 0.2.0: built in A3; until then the code delivers synchronously before the top-level call returns, as above.

**0.2.0 delivery** (S434 2.2; C10). The events of a commit, at a task's return or
at `state.commit` (7), are delivered after that commit, each as a new task in the
subscriber's instance, in commit order, with the hop and delivery counts above. A
delivery into an instance that is busy in a sync export waits in its queue
(6.6 step 2). A later call's reply does not wait for an earlier still-active
call's page batch once the later call's own deliveries finish. Event batches
publish in commit order; a completed `changed`-only batch can pass an earlier
unfinished `changed`-only batch. An own outlet import and its matching subscription
export may be async in 0.2.0, including collect. A mod importing an async own outlet has only async exports, because a collect may wait for a subscriber (6.7). Their types must carry no future,
stream or resource: one completed value is copied to many
subscribers. pkg refuses such a function at `Mod::read` (pkg 4.7). A collect (9.4)
runs as a nested call (6.6 step 4) and keeps its rules.
At install or link, the host compares each compiled subscription function and
resource declaration with the provider's outlet, including the async ABI, and
refuses a mismatch naming that outlet. An outlet may add functions in a
compatible version: an older subscriber keeps its link and an event for a
function it does not export is undelivered and logged. A disabled subscriber
or one without a granted subscription still vetoes an incompatible provider
update, as a call link does.
The host awaits the subscriber's task before a delivery or collect counts as
done. One emitter's deliveries run one at a time in commit order, without
polling or a timeout. A nested call does not drain deliveries of its own events;
this prevents a subscription that emits to the same emitter from forming a
wait cycle (S434 2.2). S502: a detached task's commit after its root call has
finished is queued to a background drainer for its emitter. At most one such
thread runs per emitter. A background drainer takes any ready queue head,
regardless of emitter or job, and waits when no head is ready or a subscriber
does not return. It preserves commit order and has no delivery timeout.
The detached work shares its root job's 256-delivery cap (6.6 step 6). A drainer
that fails to start leaves its queue waiting for a later detached commit; a host
panic in a drainer can poison the pending lock or leave an emitter active, so
that emitter's queue stays stuck until a restart (R2.3, R3.1).

### 9.3 Page bus

One `tokio::sync::broadcast` channel per host, capacity 1024, of
`(LocalName, Arc<str>)` messages. Each `/events` stream subscribes and
filters by its local name.

Step 11: stream items for a page do not use the bus, which loses messages
for a lagging receiver. Each `/events` connection has its own lossless
queue (19.2), written to the same response in order with the bus messages;
a batch counts as taken when its write completes. The queue holds at most
16 MiB of items; past it the connection's streams end `lagging` and the
connection ends. A closed connection ends its streams `gone`.

> 0.1.0, removed in A4 (S434 1.1): the page queue and its 16 MiB limit go. 0.2.0: the page adapter (6.6 step 9) serves futures and streams one read at a time; a closed connection closes its page handles (6.6 step 7). The bus of this section stays.

### 9.4 Collect (step 9)

A call by collector C to a collect function of its outlet O runs inside
C's invoke, from the `func_new` of the outlet:

1. Subscribers: from the current catalog, the enabled mods with a
   subscription link to (C, O) and the `Subscribe` grant, in local-name
   order: the set of 9.2 step 4.
2. For each subscriber S: Invoke(S, its subscription export of O, the same
   function, the same values, ctx with depth + 1, caller `mod:<C>`),
   as a nested call (6.6). Step 11: S and every call
   nested in it run with S as origin client, never C's (19, Terms); C's
   origin client is back when the collect returns.
   - On success: append
     S's list to the answer. For an S452 outlet, unwrap the subscription's
     `ok(list)` first. S's writes commit and its events join the
     chain effects, as for a nested call.
   - On any other error, including an S452 subscription's `err(code)`: S's
     writes and events are dropped (6.6 step 5).
     Log `watane: collect <interface>.<function> of <C> from <S> failed:
     <code>: <message>`, and go on. For an S452 `err(code)`, `<code>` uses the
     WIT spelling; legacy failures keep their Rust Debug spelling. An
     `err(code)`, including `err(trap)`, does not end S's instance. For an S452
     outlet, a malformed answer from a link made before S466 is left out and
     logged; S's call succeeded, so its writes and events stand. In a legacy
     world a wrong element type on a link made before S466 fails C's call
     (spec 6, S433). No retry. Catalog open does not re-check links made by an
     older host; reaching this path requires a malformed subscriber installed
     before the upgrade.
3. Before lowering an S452 joined answer into C, charge each validated
   answer from S to C against the existing inbound allowance (6.2). If the
   pair or C's total is full, return `err(limit-inbound)` and fail C's call;
   C's instance survives. Return the joined list as `ok(list)` otherwise.
   Lowering still counts against C's memory limit (6.2).

C learns nothing of who answered: the list has no source, and the order
is the subscribers' local-name order. No new numeric limit: the subscribers are
bounded by the catalog, and their nested calls by depth. A collect is not an event: it is never queued, never counts as a
hop or a delivery, and sends no page bus message. A subscriber cannot call
C (4.2 step 8), so C's held lock is never awaited inside the collect.

Known limit: a subscriber that loops can hold its collector indefinitely.
In the async model, a slow collect subscriber holds the collector's store
across the blocking collect and stalls its other concurrent tasks.

## 10. Tools and MCP

### 10.1 Toolsets

`toolsets.json` maps a toolset name to entries. An entry is
`<local>:<interface>` (every function of that own-package export) or
`<local>:<interface>.<function>`. `set_toolset` checks the grammar only
(`bad_toolset_entry`). The name `preview` is reserved: `set_toolset("preview")`
is `bad_name` in every home. In a preview it is the implicit toolset of
every function of every enabled mod.

At each request, the host resolves the toolset against the current
registry: entries that name no installed, enabled mod or function give no
tool; tools are deduplicated by name and sorted by name.

Tool name: `<local>_<interface>_<function>`, with the short interface name.
A name longer than 64 bytes gives no tool. Step 11: a tool mod may mark a
function `@parallel` or `@idempotent` (19.5); `agent-tools.describe` carries
both. The name `agent` is reserved as `preview` is (`bad_name` at
`set_toolset`): `/mcp/agent` is the route of handle tokens (19.5). A home whose
`toolsets.json` already holds a toolset `agent` (saved before S103) still opens
and keeps it: it is listed and can be removed, but no token reaches it, since
`/mcp/agent` takes handle tokens only (`issue_token` fails `no_toolset`, 10.2), and no
handle can open it (`agent-tools.open` fails `not-granted`; review r1 of S103, F1.3). Description: the WIT doc comment
of the function (`Resolve::push_dir` on `generations/<active-id>/mods/<local>/wit/`, then
`Function::docs.contents`; both exist in wit-parser 0.254), else its
signature `<function>: func(<p>: <type>, ...) -> <type>`. Input schema:
`{"type":"object","properties":{<param>: <schema>},"required":[non-option
params],"additionalProperties":false}`.

### 10.2 Tokens

`issue_token(toolset, handle)`: 32 bytes from `getrandom::fill`, encoded
base64url without padding, with the prefix `wt_` (46 chars). The host
keeps only `blake3(token)` in memory, mapped to (toolset, handle).
`TokenId` is the hex of the first 8 bytes of that hash. A token lives until
`end_token` or until the host stops; tokens are never written to disk. In a
participant home, only the app issues toolset tokens, in its process (W6);
the host also issues a token for each handle that `agent-tools.open` opens,
when it opens; `/mcp/agent` answers it 401 until the toolset consents are held (19.5, 19.7;
W6 as changed in spec §7). `issue_token` for the name `agent` fails `no_toolset`, also when
a legacy toolset of that name is held (10.1): the only tokens bound to `agent` are handle tokens. In a
preview, the program `watane` issues one token for `preview` with handle
`preview` at start.

### 10.3 Protocol

MCP over the Streamable HTTP transport, stateless, with JSON responses
only (no SSE stream, no `Mcp-Session-Id`).

| Check on `/mcp/<toolset>` | Failure |
|---|---|
| `Origin` header absent | 403 |
| method `POST` | 405, `Allow: POST` (also for `GET` and `DELETE`) |
| `Authorization: Bearer <token>` names a live token | 401, `WWW-Authenticate: Bearer` |
| the token's toolset equals `<toolset>` (a handle token, 19.5, is accepted only on `/mcp/agent` and lists the union of the handle's toolsets) | 403 |
| `Content-Type: application/json`, body at most 1 MiB | 415 / 413 |
| body is one JSON-RPC 2.0 object (no batch) | 200 with error `-32600` |

A notification (no `id`) gets 202 with no body. A request gets 200 with one
JSON-RPC response:

| Method | Result |
|---|---|
| `initialize` | `{"protocolVersion": v, "capabilities": {"tools": {"listChanged": false}}, "serverInfo": {"name": "watane", "version": "<crate version>"}}`; `v` is the client's version if it is one of `2025-11-25`, `2025-06-18`, `2025-03-26`, `2024-11-05`, else `2025-06-18` |
| `ping` | `{}` |
| `tools/list` | `{"tools": [{"name", "description", "inputSchema"}]}`, all in one page |
| `tools/call` | below |
| other | error `-32601` |

`tools/call` with `{"name", "arguments"}`: a name not in the toolset is
error `-32602` "unknown tool <name>". Past the calls-in-flight bound below, the
`CallError` `limit` with name `tool_calls`. Else a top-level call with
`Caller::Agent(<token's handle>)` (missing `arguments` is `{}`). Result
`{"content": [{"type": "text", "text": T}], "isError": E}`:
- a `CallError`: `T` = `<code>: <message>`, `E` = true;
- a function that returns `result<A, B>`: `ok` gives the text of `A`,
  `err` gives the text of `B` with `E` = true;
- the text of a JSON string is the string; of any other value its compact
  JSON; of `null` the empty string.

**Tool calls in flight** (`tool_calls`, 6.2). At most 32 `tools/call` requests are in
flight per token, beside the 32 calls in flight per `/channel` connection (8.4); one more
gets the `CallError` result above with code `limit`, name `tool_calls`, and runs nothing.
In 0.2.0 a `toolset.call` past 32 in flight on one `toolset` resource is refused the same
way, under 6.7 rule 1 where a host-owned import is refused. Tool calls are not charged to the `inbound` allowance (6.2).

> 0.2.0: built in A4; until then the code has no `tool_calls` limit.

## 11. Local API

On the API host only. Every request: no `Origin` header (403), body at most
64 KiB (these routes only, 8.1), JSON in and out, `Cache-Control: no-store`. Errors:
`{"error": <HostError JSON>}` with the status of section 2.2.

| Method, path | Request | Response 200 |
|---|---|---|
| `GET /api/status` | none | `{"watane":1,"mode":"home"\|"preview","home":"<abs>","port":47341,"app":true}` |
| `GET /api/mods` | none | `{"mods":[InstalledMod, ...]}` |
| `POST /api/plan` | `{"folders":["<abs dir>", ...]}` | the `Plan` JSON (2.4); staging is removed after the answer |
| `POST /api/install` | `{"folders":["<abs dir>", ...]}` | `{"installed":[InstalledMod, ...]}` |

`app` is true when the host has a `Confirm`. A relative folder path is
`bad_request`. `/api/install` runs plan and install under the install mutex
with `Requester::LocalApi`; it waits for the confirmation (at most 600 s).
In a preview, a successful install leaves every mod of `folders` enabled, its
state kept (4.3, Preview install).
Released packages do not come over the local API: the app hands them to
`Host::plan` in process. Destructive operations and tokens have no route
(Q7).

## 12. Confirmation and the program `watane`

### 12.1 Confirmation

```rust
pub trait Confirm: Send + Sync + 'static {
    fn install(&self, request: InstallRequest) -> Pin<Box<dyn Future<Output = Answer> + Send>>;
    /// App returns true only for its pending main-window initial import after dist verification; default false.
    fn initial_configuration(&self, digest: [u8; 32]) -> bool { false }
    /// Step 10 (6.10): a request of a manager. The app decides it in the consent view and acts.
    /// Default: `Failed("this app takes no requests of mods")`.
    fn manage(&self, request: ManageRequest) -> Pin<Box<dyn Future<Output = ManageOutcome> + Send>> { .. }
    /// Step 10 (6.10): a manager reduces authority or opens a page; called before the host acts. Must not block.
    /// Default: nothing.
    fn reduced(&self, by: &LocalName, reduction: &Reduction) {}
    /// After an install has written the catalog, before `Host::install` returns; every requester
    /// (`App`, `LocalApi`, `Mod`) and every home. Must not block. Default: nothing. (W37: the app
    /// makes a `main = true` mod main however it was installed, app 5.4.)
    fn installed(&self, report: &Installed) {}
    /// Step 11 (19.4, 19.7): `accounts` hands over the in-process account source; `consent` asks
    /// the participant one of the three agent consents; the host may drop the future (the request
    /// ended first). Defaults: no accounts, `Refused`.
    fn accounts(&self) -> Option<Arc<dyn AccountSource>> { None }
    fn consent(&self, request: ConsentRequest) -> Pin<Box<dyn Future<Output = ConsentAnswer> + Send>> { .. }
}
/// Debug, Clone, PartialEq. `new`: the local names of the plan entries that were `New`, in install
/// order; `updated`: those that were `Update`. `Unchanged` entries are in neither.
pub struct Installed { pub requester: Requester, pub new: Vec<LocalName>, pub updated: Vec<LocalName> }
pub struct InstallRequest { pub entries: Vec<PlanEntry>, pub requester: Requester, pub digest: [u8; 32] }
pub enum Requester { App, LocalApi, Mod(LocalName) /* step 10: the manager that asked (6.10) */ }
pub enum Answer {
    /// Install; leave these grants ungranted (by plan entry local name).
    Approve { digest: [u8; 32], withhold: Vec<(LocalName, Grant)> },
    Deny,
}

// Step 10 (6.10). Debug, Clone, PartialEq.
pub struct ManageRequest { pub id: RequestId, pub by: LocalName, pub ask: Ask }
pub struct RequestId(String);   // 32 lowercase hex; Display, as_str()
pub enum Ask {
    Install { release: ReleaseRef, link: Option<String> },
    Update(LocalName),
    Enable(LocalName),
    Grant { local: LocalName, grant: Grant },
    Remove { local: LocalName, delete_data: bool },
}
pub enum ManageOutcome { Approved, Denied, Failed(String) }
pub enum Reduction { Disable(LocalName), Withdraw { local: LocalName, grant: Grant }, ClosePage(LocalName), OpenPage(LocalName) }   // OpenPage: S82, Q31
```

The default bodies keep an earlier `Confirm` compiling; a host whose app
uses them refuses nothing it did before and answers every request
`failed`.

`installed` (W37) is called exactly once per `Host::install` that wrote
the catalog (10 of 4.2 done), after the registry swap and before the
call returns, with the same `Requester`. It is not called on `refused`, on
any error, or for a plan whose entries are all `Unchanged`. It is how the
app learns of an install over `POST /api/install` (11), whose answer it
does not see; the host gives no other meaning to it.

`install_initial_configuration` uses the initial path only while the durable catalog revision in 3.3 is 0: no install, import or legacy migration has ever committed. An empty catalog after remove-all is continuing. The method asks the attached `Confirm::initial_configuration(plan.initial_digest(&withhold))`
to answer true for the app's pending main-window import after dist verified
the signature, identity, exact pins and approved grant subset. `initial_digest` covers `Plan::digest()` and the sorted `withhold` set as specified in 4.2. This one-shot answer is consumed
before commit; the host checks only what its plan exposes: every entry is `New` from a verified `Source::Release`, every withheld pair names a grant of that entry, and the digest still matches. The app compares the plan with the signed pins and bindings (app 9.4.1). A nonzero revision or a false one-shot answer falls back to `Confirm::install` with `Requester::App` on the whole plan, exactly as `install_existing_configuration` does. A public caller cannot construct a bypass token. It grants exactly the signed approved grants and reports `Installed.requester = Requester::App`. It skips `Confirm::install` only for those exact entries; a replacement chosen in the app sends the entire plan through ordinary `Confirm::install`. A direct
`install` by `Requester::App`, `LocalApi` or `Mod` never consults a saved
configuration for consent, even when its plan happens to match. Every import into a continuing home uses `install_existing_configuration`,
which always calls `Confirm::install` with `Requester::App` and the complete
plan, even if every entry is unchanged. The view shows existing mods absent
from the file as differences; import never removes them implicitly. It
also shows withheld grants. There is no sequence floor.

`Plan::needs_confirmation()` is true in a participant home when an entry
is `New`, or is an `Update` with a non-empty `new_grants` (4.2 step 6 uses `same_consent`, so a scope-only change is new), or (step 5) has
binds that differ from the installed ones (4.5). Step 10: `install` with
`Requester::Mod(_)` asks the app for every plan that has an entry other
than `Unchanged`, whatever `needs_confirmation` says (6.10). Then:

| Home | Behaviour |
|---|---|
| preview | never asks; withholds nothing (W5) |
| participant home, no app | `refused` ("no app is attached to confirm the install") |
| participant home, app | calls `install` once with every plan entry, including unchanged supplied providers; `Deny` or no answer in 600 s is `refused` |

A withheld grant in an ordinary `Answer::Approve` that the entry does not declare is ignored. The initial-configuration path instead refuses an undeclared withheld pair before applying any entry. The host asks
nothing for a plan that needs no confirmation.

### 12.2 The program

```text
watane [--home <dir>] [--port <n>]
watane --preview <dir> [--port <n>] [--install <folder>]... [--fake-claude <path>] [--followed-keys <file>] [--followed-read <file>] [--env-fixture <file>]
    [--fake-profile-manager-answer allow|deny] [--fake-profile-access-answer allow|deny]
    [--fake-profile-change-answer allow|deny]
    [--scripted-openai <program> [--openai-script <file>]]
watane --version
```

The second line of preview options is available in Unix development builds
with debug assertions (19.9).

- `--home`: a participant home with no app (`Mode::Home { app: None }`):
  it runs and serves the installed mods; every install that needs a
  confirmation is refused. Default dir `default_home()`, default port
  `DEFAULT_PORT` (47341).
- `--preview`: a preview home; default port 0. Each `--install` folder
  joins one plan, installed before the ready line. Then the host issues the
  preview token. Step 11: `--fake-claude` calls `Host::set_fake_claude`
  before the ready line (19.9); it is a `usage` error without `--preview`.
  Development previews also accept `--fake-profile-*-answer` for manager, access
  and change (19.9), plus `--scripted-openai` and `--openai-script`
  (19.9).
- `--version` prints `watane <crate version>` and exits 0. A bad argument
  prints an error line with code `usage` and exits 2.

After it listens, the program prints exactly one line on stdout and then
writes only to stderr:

```json
{"watane":1,"mode":"preview","home":"/abs/dir","port":53122,"api":"http://localhost:53122/api/","mcp":"http://localhost:53122/mcp/preview","token":"wt_...","mods":[{"local":"counter","page":"http://counter.localhost:53122/"}]}
```

In a participant home, `mcp` and `token` are `null`. `page` is `null` for a
mod without a page. A scripted judge preview also gives its `judge_origin`
(19.9). A failure before the ready line prints
`{"watane":1,"error":<HostError JSON>}` and exits 1. `watane_host::Ready`
(Serialize, Deserialize) is the ready line for `dev`. It omits `judge_origin`
when absent and reads older lines without that field.

SIGINT or SIGTERM: stop accepting, let running requests end for up to 5 s
(routers 4 s, then connections and blocking work until 5 s in all), remove
`run.json`, exit 0. Log lines on stderr start with `watane: `.

## 13. Test plan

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
| `menu` (step 9) | outlet `menu { ask: func() -> list<string>; clicked: func(id: string); }`; export `api { items: func() -> list<string>; ping: func() -> string; click: func(id: string); }`, where `items` returns `ask()` and `click` calls `clicked`; its world is named `shell`, because the outlet already has the name `menu` |
| `item-a`, `item-b`, `item-c` (step 9) | `deps.json` `{"mods:menu": null}`; export `mods:menu/menu`: `ask` returns `["a"]`, `["b"]`, `["c"]` and puts the state key `asked`; `clicked` puts the state key `clicked` |
| `item-bad` (step 9) | as `item-a`; `ask` puts a state key, runs a fixed busy loop and then traps |
| `item-loud`, `item-ear` (step 9) | `item-loud` subscribes to `menu` and has the outlet `mods:item-loud/loud` (`noted`); its `ask` emits `noted` and then traps, its `clicked` emits `noted`; `item-ear` subscribes to that outlet and puts the state key `heard` |
| `item-back` (step 9) | as `item-a`, and imports `mods:menu/api` |
| `manager` (step 10) | `mod.toml` `name = "Desk"`; import caller and `watane:host/manage`; export `api` with one function per function of 6.10, each passing its arguments through and returning the result as it is (`mods`, `disable`, `withdraw`, `close-page`, `open-page`, `request-install`, `request-update`, `request-enable`, `request-grant`, `request-remove`, `request`), plus `open-page-then-fail(local: string)`, which calls `open-page` and then traps, `close-open-close(local: string)`, which queues those three page effects in order, `disable-then-fail(local: string)`, which calls `disable` and then traps, and `disable-then-read(local: string) -> bool`, which calls `disable` and returns the `enabled` of that mod from `mods` |
| `latch` (step 11, A1) | import state; export `api { trip: func(key: string) -> bool; }`: `true` and puts the key when it is absent, else `false`. Its write commits when its call succeeds, even if the caller then traps (6.6, Q3), so it remembers across a rolled-back call what `relay` cannot |
| `relay` (step 11, A1) | `deps.json` `{"mods:latch": null}`; import state, caller, `streams`, `timers`, `mods:latch/api`; export `api { open: func() -> result<string, string>; push: func(s: string, text: string) -> result<_, string>; close: func(s: string); cancel: func(s: string); hand-off: func(s: string) -> result<_, string>; resume: func(s: string) -> result<_, string>; after: func(id: string, ms: u64) -> result<_, string>; cancel-timer: func(id: string); after-then-fail: func(id: string, ms: u64); mode: func(m: string); forward: func(up: string, down: string, write: bool); received: func() -> list<string>; ended: func() -> list<string>; fired: func() -> list<string>; who: func() -> string; }` (each `result` error is the WIT error case's name, e.g. `"not-yours"`) and the host-only exports `stream-sink`, `stream-producer`, `timer-sink`. `close(s)` closes with `closed`, or with `gone` while `mode` is `close-gone` (the test of the host-only outcome, 19.2). It keeps an `index` key of the `got/` keys, since `state` cannot list. `items(s, batch)`: when `forward` named `s` as an `up`, it pushes each body to that `down` and puts nothing else (with `write`, it also puts `last/<s>` = the last seq: one write per batch, for V8), and answers `defer` when a push fails `full`; else it puts each body at `got/<s>/<seq as 20 digits>` and the key `who/<s>` = `caller.identity()` (S56; a forwarded batch writes no key, so the load test sees no state bytes written per item). Then it answers by `mode` (state key, default `taken`): `taken`, `defer`, `trap` (traps), `trap-once` (calls `latch.trip("<s>/<first seq>")` and traps when it returns `true`, else answers `taken`). `received` returns the values of `got/` in key order. `stream-sink.ended` and `stream-producer.ended` add the line `<s> <outcome case>` (e.g. `"<s> consumer-failed"`) to `ended`; `ready(d)` adds `<d> ready` and calls `resume` for each `up` forwarded to `d`, and `stream-producer.ended(d, ..)` resumes them too (the forwarding rule of 19.2); `fired` adds the id to `fired`. `who` returns `caller.identity()` |
| `relay-front` (step 11, A1) | import `mods:relay/api`; export `api { after-then-fail: func(id: string, ms: u64); push-then-fail: func(s: string, text: string); who: func() -> string; }`; the first two call that function of `relay` (`after`, `push`), which succeeds, and then trap: the nested request and push that 19.6 drops; `who` returns `relay`'s `who` (S56) |
| `tool`, `tool-plus`, `tool-manage` (S103, 19.5) | package `mods:tool`; import caller; export `api { hello: func(name: string) -> string; double: func(n: u32) -> u32; who: func() -> string; slow: func(ms: u32) -> string; refuse: func() -> result<string, string>; boom: func(); }`: `hello` has the doc lines `Says hello.` and `@parallel`, `double` has `Doubles a number.` and `@idempotent`, `who` returns `caller.identity()`, `slow` sleeps `ms`, `refuse` returns `err("refused")`, `boom` traps. `tool-plus` is the same package with one more function, `extra() -> string`, so that installing it is an update that gains a function (S65). `tool-manage` is the same package and functions with the import of `manage` (used by `boom`), so that installing it is an update that gains `Manage` |
| `toolbox` (S103, 19.5) | import state, caller, streams, `agent-tools`, `claude-types`, `claude-code`; export `api { open: func(toolsets: list<string>) -> result<string, string>; describe: func(handle: string) -> result<list<string>, string>; call: func(handle, key, tool, args: string) -> result<string, string>; call-twice: func(..) -> list<string>; open-describe: func(toolsets: list<string>) -> string; open-many: func(toolsets: list<string>, n: u32) -> list<string>; close: func(handle: string); items: func(s: string) -> list<string>; ended: func() -> list<string>; who: func() -> string; start: func(launch: string) -> string; }` and the host-only `stream-sink`. An error is the case's name (`unknown-handle`; `consent-pending:<what>`). `describe` gives one line per tool, `name\|parallel\|idempotent\|description\|input-schema`. `call-twice` calls twice in one chain and returns both stream ids; `open-describe` opens and describes in one chain; `open-many` opens `n` handles in one chain (each a handle or the error's name); `items` and `ended` read what its sink took |
| `toolbox-front` (S103, 19.5) | `deps.json` `{"mods:toolbox": null}`; import caller, `mods:toolbox/api`; export `api { open, describe, call }` passing through, so that `toolbox` runs with the front as origin client |

The mutual fixtures copy only provider interfaces and outlets into
dependency worlds, without back-references (Q23). Their real components
run on the preview install path.

### 13.2 Tests

| File | Checks | Oracle |
|---|---|---|
| `src/home.rs` unit | local name grammar and derivation | a literal table: `notes` ok; `a`, 24 bytes ok; 25 bytes, `-a`, `a-`, `a--b`, `A`, `a_b`, `2x`, `é` refused; slug `reading-list` → `reading-list`; a 40-byte slug → its first 21 bytes; taken `notes` → `notes-2` |
| `src/runtime/json.rs` unit | each row of 6.9, both ways, and the error paths | literal JSON and literal `Val` trees |
| `tests/it/json.rs` | `echo` round trips through `Host::call` | literal JSON in and out; `opt-opt` is `no_function` |
| `tests/it/harness.rs` | S16 fake imports and conversion errors; subscription deliver and call separation; event records, independent homes, rollback, named and positional args, cleanup, invalid folders | literal values and events; directory absence after drop |
| `tests/it/runtime.rs` | FUNCTIONAL S4 to S9; depth with `Limits { depth: 1 }` over `recs` → `shelf` → ok and depth 0 → `limit`/`depth`; state isolation (`counter` and `shelf` with the same key) | literal values; after `drop(host)` the test opens `state/state.redb` itself and reads `s/<id>` with `id` computed from the literal identity string |
| `tests/it/program/events.rs` | S24, S26; order: `add("A")`, `add("B")`, `add("C")` → `received` = `["A","B","C"]`; a failed call emits nothing | literal lists and counts |
| `tests/it/program/pages.rs` | S11, S12, S13; a page answers alike over `127.0.0.1` and `[::1]`; path refusals (`/../x`, `/a//b`, `/.env`, `/%2e%2e/x`, `/a\b`); unknown `Host` → 421; `/watane.js` bytes equal `src/watane.js` read from disk; a 404 has `text/plain` | status codes, literal header strings, file bytes |
| `tests/it/mcp.rs` | S14, S15; `tools/call` output for ok, err and a trap; batch → `-32600`; notification → 202; `initialize` version choice | literal JSON-RPC responses |
| `tests/it/program/catalog.rs` | S16 to S23, S25, S28, S29; the pinned publisher (a provider of another publisher does not link); an update keeps a withdrawn grant withdrawn | a `Confirm` fake that counts calls and answers from a script; directory listings of the active `generations/<id>/mods/`; its `installed.json` parsed as plain JSON |
| `tests/it/program/api.rs` | the four endpoints; `Origin` → 403; S22; S30; W37: a `POST /api/install` of two new folders calls `Confirm::installed` once with `requester` `LocalApi` and both names in `new` in install order; a denied install and a failing plan call it never; an unknown API route → 404 `not_found`; a `/call` dropped mid-spin leaves the server answering and `Served::shutdown` within its 5 s bound | status codes, literal JSON; the `Confirm` fake's record of calls |
| `tests/it/program.rs` | S1, S2, S3 through `env!("CARGO_BIN_EXE_watane")`; SIGTERM removes `run.json`; `--bad` exits 2 | the stdout line parsed as plain JSON; exit codes; file presence |
| `tests/it/program/hostile.rs` | `/call` with a subscription function → 404 (`ac12_s11_page_cannot_call_a_subscription_function_host_f_12`); a body field `caller` → 400; `/call` with the origin of another mod → 403; `/api/...` with any `Origin` → 403; `Host: evil.example:<port>` → 421; a token of toolset `a` on `/mcp/b` → 403; a 2 MiB `/call` body → 413; `counter` without storage grant cannot read state that it wrote before the revoke (`ac8_s12a_storage_after_revoke_cannot_read_old_state_host_f_9_host_f_35_host_f_36`); exact and repeated Host checks on both loopbacks; preflight without CORS; streamed and declared oversized bodies; mod/API route isolation; raw path tricks; cross-origin events; S11 to S13 through the program | status codes, literal headers and JSON, fixture page bytes; every step-1 probe uses `Preview` |
| `tests/it/binds.rs` | S33 to S35: signed picks, persistence, bind-only updates, removal, validation, preview matching and local API rejection | literal binds, links, JSON, caller and confirmation count |
| `tests/it/https_stream.rs` | S27: wrong host and scheme give `destination` without a socket; a granted HTTPS host succeeds | literal error and test server request count |
| `tests/it/manage.rs` (stage 11) | S40 to S47 with `manager`, `counter`, `shelf`, `recs` in a participant home whose `Confirm` fake records `reduced`, `manage` and `install` calls and answers `manage` from a script; the harness rows of 6.10; `manager` refused at plan when the world lacks `manage` but the component imports it (5.3) | literal `mod-info` JSON; `installed.json` parsed as plain JSON; the fake's recorded calls; request ids matched by the regex `^[0-9a-f]{32}$`; page-bus messages read from `/events` of a served manager |
| `tests/it/streams.rs` (A1) | agentic-harness cases 7, 36 and 51 (host parts) and 58, with `relay`, `latch` and the test streams of 19.9 (feature `test-streams`: `Host::test_stream`, `TestConsumer::Held`, `TestClock`; no H2 to H4): 19.2 and FUNCTIONAL S48 to S52; a page consumer through a served `relay` and a `reqwest` reader of `/events`; a page that stops reading is a reader that stops polling the body, with items of 64 KiB so the socket buffers fill | literal item numbers and bodies read from the consumer's state; `ended` lines; `TestStream::deliveries()` |
| `tests/it/requests.rs` (A1) | agentic-harness cases 20 and 21 with `relay`; the rows of 19.6 (limits, replacement, rollback); with `relay-front` for the nested rollback; FUNCTIONAL S53 to S56 | literal `fired` lines; `timers` table read from `state/state.redb` after `drop(host)`; a restart on the same home |
| `tests/it/agent_tools.rs` (A3, S103) | 19.5, 19.7, 10.2, 10.3; FUNCTIONAL S56 (agent), S60, S65, S68: a home whose `Confirm` fake holds each consent answer, the fake `claude` that copies fd 3, and `toolbox`, `toolbox-front`, `tool`, `tool-plus`, `manager`; `open` `not-granted`; the question's fields; `consent-pending` and `consent-refused`; the stored list in `installed.json`; annotations; keys and jobs; foreign and same-chain handles; the manager's functions; a gained function; `remove` and a `grant` of `Manage`; `--mcp-config=/dev/fd/3` and the token on `/mcp/agent` (listed tools, 403 on another route, 401 after `close` and after either mod ends, never in an item, argument or file); withdrawal | literal strings and JSON; `installed.json` parsed as plain JSON; the ended lines of `toolbox`; HTTP status codes |
| `tests/it/agent_load.rs` (A1, `#[ignore = "slow: stage A budgets and V8"]`) | the load row of stage A (15): 8 `Host::test_stream(TestConsumer::Mod(relay))`, each forwarded by `relay.forward(up, down, false)` to a stream that a served page of `relay` opened on `/channel`; each body starts with its send time; 60 s at 100 items/s each; then `api.cancel` of one page stream from the page; then the V8 run (15) again with `write` true | p95 item delay (send time to the `/channel` read); `cancel` channel call to its `stream-end` message; writer busy share and state bytes per item from two `Host::test_stats()` readings; every page stream's seqs read in order with no gap |
| `tests/it/verify.rs` (stage 8) | S31, S32 | a `watane_log::Log` on a temporary directory signs the body with `append(RELEASE_KIND, ..)`; the expected `ReleaseRef` text is built from `Log::identity()` and literals; bytes are changed by the test |

S404 acceptance: a diamond provider graph and conflict; a required versus optional withheld grant and affected dependents; a failed late package stage leaves no node installed; crash at either side of the pointer rename recovers one complete generation; changed digest after consent refuses. S405 acceptance: same-home replay after revoke opens ordinary consent; a `Requester::Mod` install matching a file still calls `Confirm::install`; a new-home exact import uses the one-shot initial path.

## 14. Security properties

| Property | Enforced by | Tests |
|---|---|---|
| A logic part has no device access | empty `WasiCtx` (6.5); import check (5.3) | S9, S17 |
| Call resources stay bounded | memory limiter; depth; state limits (6.2) | S7, runtime |
| An ungranted import never reaches a provider | link and grant read from the current catalog at each nested call (6.6); stub otherwise | S25 |
| A holder cannot call a withdrawn object or keep the maker running through its teardown | the relay checks each holder hand and maker generation, fences admitted calls on grant or maker loss, and posts store-teardown drops without waiting for another mod's guest code (6.6 steps 4 to 6) | `tests/it/s524.rs`, `s524_review_fence.rs`, `s524_review_lifetime.rs`, `s524_r2_spin.rs`, `s524_r2_drop.rs` |
| The caller comes from the transport | `Caller` set by the entry point; `mod:` only by the linker; `/call` refuses unknown fields | S10, hostile |
| Only the host calls a subscription | `/call` and tools exclude subscription exports (6.6 step 2) | hostile |
| A page reaches only its own mod | one origin per mod; exact `Origin` on `/call`; CSP; COOP and CORP (8.2, 8.3) | S11, S12 |
| No DNS rebinding | exact `Host` check (8.1) | hostile |
| Only this machine reaches the server | binds only `127.0.0.1` and `::1`, never a wildcard address (8.1) | pages |
| The local API has no authority | `Origin` refused; install needs the app in a home; no destructive route (11, 12.1) | S21, S22, hostile |
| An agent reaches only its toolset | 256-bit tokens, stored as hashes, bound to toolset and handle; `Origin` refused (10.2, 10.3) | S15 |
| A tool name names its mod | local-name prefix; `_` in no local name and no WIT id (3.2) | S14 |
| A release is what its publisher signed | `Entry` and `Package` exist only after their checked decoders; the checks of 5.2 | S31, S32 |
| A provider is the pinned one | publisher equality in linking (4.2 step 7); the one exception is a bind, which only the app passes after the participant picked it, and which the consent view shows (4.5); a preview compares no publisher (W27) | catalog, `tests/it/binds.rs` |
| State is private | one table per identity; host functions touch only the calling mod's table (7) | runtime |
| A collect asks only granted subscribers, and does not name them | the set of 9.2 step 4, read from the current catalog at each collect; the answer list carries no source (9.4) | S36 |
| A collect cannot deadlock | collect links are cycle edges (4.2 step 8) | S38 |
| Only a participant-started new-home import reuses signed consent | `install_initial_configuration` requires the app's one-shot confirmation bound to catalog revision 0, the initial empty home and plan digest; `LocalApi`, `Mod` and ordinary `install` never use it; continuing-home imports call `install_existing_configuration` and `Confirm::install` (4.3, 12.1; app 7, 9.4.1) | S405 replay and caller tests |
| A manager only reduces on its own | reads and the three reductions are the only acting functions; each addition is an `Ask` that only the app decides; a manager-started install asks whenever its plan changes a mod, and a plan of only `Unchanged` entries installs nothing, asks nothing and follows nothing (6.10, 12.1; app 17.3) | S41 to S44 |
| A manager acts only while it holds the grant | the grant check at each function and again before each effect; pending requests dropped when it loses the grant (6.10) | S45 |
| A failed manager call changes nothing | manage effects join the chain only on the manager's success (6.10) | S46 |
| A manager holds at most one request in the consent view | one pending request per manager (6.10); it may ask again after an answer, until the participant withdraws `Manage` | S44 |
| A manager reaches no identity, signature or consent answer | `watane:host/manage` has no such function; the host never signs; only the app answers `Confirm` (W35) | review rule |
| A network grant is bounded | HTTPS only: named `Http` grants use the exact host list; separately approved `HttpAny` resolves once, requires every answer to be public by 6.14, dials a checked address with TLS against the original name and no proxy, and uses preview fakes only (6.8, 19.4) | S27, S481 |
| A followed read is narrow | explicit-follow provenance, checked address and base path (6.14) | P21 host tests |
| An environment grant is narrow | each read checks the live prefix and protected-name registry; previews have only fixture values (6.15) | P22 env contract tests |
| A request scope belongs to its caller | current inbound Call frame and approved caller scope, empty otherwise (6.15) | P22 scope contract tests |
| A preview never holds participant data | mode fixed in `home.json`; one host per home (3.1) | S2, S3 |
| No path escapes `ui/` | path rules and canonical prefix (8.3) | pages |
| A mod cannot widen `claude` past its launch (step 11) | the grammar and one argument per value; `--restricted`; fixed flags; closed subagent keys; the host owns stdin; the `initialize` and `init` checks (19.3). Files: `src/agent/claude/launch.rs`, `init.rs`, `control.rs`, `run.rs` | A2: agentic-harness cases 12 to 17 |
| A mod cannot run a denied skill by name | `slash-command` (19.3). File: `src/agent/claude/control.rs` | A2: case 11 |
| A failing check cannot let a tool run | `onFailure: block` confirmed in `initialize` (19.3). Files: `init.rs`, `control.rs` | A2: cases 10, 14 |
| "Safe" cannot widen the mode | a check is answered `none` or `deny`, never `allow` (19.3). File: `control.rs` | A2: case 15 |
| Writes cannot plant code that runs later | the protected paths of the host's `--settings=` (19.3). File: `run.rs` | A2: case 18 |
| No mod sees a credential that the app or the host holds | tokens, keys and the `claude` path only through `AccountSource`; MCP tokens on fd 3; handle names, not handles (19.4, 19.5); the protected reads of 19.3 (deny rules, relative file-tool allows and no bare one, no `allow` answer outside the workspaces by path or pattern). Files: `src/agent/https_stream.rs`, `src/agent/tools.rs`, `src/agent/claude/launch.rs`, `run.rs`, `control.rs`, app account files | A2: S63, S67; A3: S68; A4 |
| A plan token goes only to OpenAI's agent endpoints | the account binding of `openai`, the forbidden headers, no redirects (19.4); the preview binds the fake token to loopback with TLS name verification (19.9). Files: `src/agent/https_stream.rs`, `src/agent/https_stream/preview.rs` | A4: case 19 |
| A judge key goes only to its judge | the binding of `judge`: identity, value, one origin parse, `POST`, `[http]`, no redirects, `no-account` (19.4). File: `https_stream.rs` | A5: cases 19, 33 |
| A mod in the middle gains no authority | consent per origin client, carried with the chain by identity (19.7); a subscriber is its own origin client (19, Terms); the grants and the origin client checked again at apply (19.6); the firing-origin read confers no authority (19.6); a toolset consent covers only the functions it named, and `remove` or a `grant` of `Manage` drops that mod's names from it (19.5, 4.4); `remove` leaves no timer carrying the removed mod (4.4); a tool on borrowed authority opens no handle, stream or timer (19.5, Borrowed authority). Files: `src/agent/consent.rs`, `src/agent/mod.rs`, `src/runtime/call.rs`, `src/runtime/events.rs` | A3: S61, S62, S65, S66, S68 |
| A stream has one consumer and cannot starve the host | consumer rules, byte budgets, the lag clock and the deferral backstop (19.2). File: `src/agent/streams.rs` | A1: cases 36, 51, 58 |
| A repeated call changes nothing | job keys and numbered items (19.5, 19.2). Files: `tools.rs`, `streams.rs` | A1, A3 |
| An ask shows the tool call that will run | the host serializes each `ask` and `check` from its own parsed value, with the call's `tool_use_id` and `expires-at`; no `claude` line passes as a host item (19.3). File: `control.rs` | A2 |
| A rolled-back call has no outside effect | requests and stream effects ride up the chain and apply only after its durable commit; a deferred or failed call drops its own and those of the calls nested in it (19.6). File: `src/runtime/call.rs` | A1: cases 21, 36; S53 |

Not protected (spec §6): another program of the same user, which can read
the home and call `/call` or `/events` with a forged `Origin`, and can write
`runs/pids` naming a live group leader of that user with its true start time
and boot id, which the host then kills at open, or plant `runs/` as a link to a
folder it controls after the cleanup, or mount a file system under `runs/`
that the cleanup walks or that stalls it (3.1 step 3; adversary S100 passes 13,
14 and 16), or build a tree under `runs/` deeper than about 10,000 levels,
which can overflow `remove_dir_all` in the cleanup at open (same user, outside the
mod sandbox; S100's adversary pass 17, accepted by the deputy); a
compromised OS; a fault in Wasmtime; a privileged network change that adds
`::1` after a host started without it (8.1): `[::1]:<port>` is then free for
another program until the host restarts. Step 11 (agentic-harness TECHNICAL
14): the kernel is known by its slug; the host does not pin its publisher;
`claude` itself within its limits; a prompt injection within what a
launch allows; an allowed command word that the list of 19.3 misses, or a
package-runner word that runs the project's own scripts, inside the shell
grant's sandbox only; an allowlisted domain may resolve to a local address,
which the participant must block in her network list (V27); the judge account
reaches any `POST` path of the origin the
participant entered; plan usage; a launch is as safe as the grant, and the
grants are the participant's (W38, W39). The protected-reads answer rule
(19.3) checks a file tool's path when `answer` is called; a link swapped
between that check and the moment `claude` opens the file (by a sandboxed
`Bash` under the shell grant, or another program) is not caught there, and
the deny rules of the host's `--settings=` are the limit (S100's adversary;
accepted by the product owner, S100-CAP). Resource use under a compromised
`claude` (S100's fifth adversary pass): a process that keeps `claude`'s
stdout open and never ends it (a `setsid` grandchild) keeps that run's reader
thread, pipes and run folder until it exits; the stream itself still ends at a
cancel, disable or app quit (accepted by the product owner, S100-CAP). One
stream's kept ask input (up to 64 asks of up to 4 MiB) can hold its origin
client's whole 128 MiB budget, so the owner's other streams get `full` and end
`lagging` (S100's seventh pass; accepted by the product owner, S100-CAP). And
(S100's eighth pass): each `claude` stdout line takes the host's chains gate
and sums the pending pushes of every chain in flight, so a mod that keeps many
chains with many queued pushes makes every line slower, and an apply that holds
the gate delays them; a running per-origin total of pending push bytes would
make it constant time. A cost, not a wrong decision; not built.

Also accepted, not protected (deputy decisions S103 to S126):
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
that a `remove` kept (4.2 step 6, S118); the home lock may close just before the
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

## 15. Build plan

### S1 page-only cut

The first slice builds only preview homes, folder installation, static pages,
the status and install routes, and the program. Logic parts are refused with
`invalid_mod` and "logic parts arrive in a later step". There is no state,
toolset, token, MCP or home mode. The ready line has null `mcp` and `token`.
Until runtime limits and modes join, `Host::open(home: &Path)` opens a preview,
and `Host::serve(port: u16)` serves it. The full signatures in 2.1 join with
their stages. The fixed view types in 2.1 and 2.4 already keep their full fields.
`Host::install_folders(&[PathBuf], port: u16)` is the page-only catalog
transaction used by the program and install route. `Served::ready()` builds
the fixed Ready value from the running server and catalog.
The program accepts `--preview`, `--port`, repeated `--install`, and
`--version`; other arguments, including no arguments, are `usage` errors.

Install uses `pack(dir, false)` and `package.unpack(staging)` as in 4.2.
The package id is the canonical `package.id()`. Recovery compares installed
folders with `pack(dir, false)?.id()` before restoring committed `.old` bytes.
Grants and links are empty. Equal package ids do not write
the catalog. The only dependencies are pkg, axum, tokio (including signals),
serde, serde_json, thiserror, getrandom, and dev reqwest and tempfile.
S1 fixtures are plain page folders. The Wasm fixture build script of 13.1
joins with runtime fixtures; S1 requires build, test, clippy and fmt checks.

Startup holds the lock before reading or creating the home marker. `run.json`
is written atomically once the server listens; the `--install` folders are
installed after that, and the ready line follows them. So `run.json` signals a
listening server, and only the ready line signals that the initial mods are in. On recovery, restore a `.old` directory when it matches the
committed catalog package and the current directory does not; then remove
uncommitted directories. This preserves the commit point of 4.3.

### S2 cut

`Host::open(home: &Path, limits: Limits)` still opens only a preview.
Runtime core runs top-level calls with `Caller::Page`. Install stages
`logic.wasm` through pkg pack/unpack, checks the staged
component with pkg, and compiles it before the catalog commit. Open compiles
installed components again. S11 extends this path with preview links and
keeps the unpacked world check before compilation.
Preview grants each declared grant. The state import's Storage grant check
joins with revoke; FUNCTIONAL S5 waits for that step. Undeclared imports
fail installation.
The engine also sets `wasm_threads(false)`: Wasmtime's resource limiter
cannot bound shared memories. No accepted linear memory bypasses the limiter.
The added runtime dependencies are wasmtime and wasmtime-wasi 48.0.11,
redb 4.5 for state, and blake3 1.8 for state identity keys.
State opens lazily on the first logic call, or at open when its database
already exists, so an empty page-only home needs no state directory.

### S3 cut

Outlets queue named JSON arguments in the call's outbox. A successful state
commit publishes the events to the emitter's pages, then `changed` if bytes
changed. Each mod queues its publication before releasing its call mutex.
Publication keeps that mod's commit order; unrelated mods run independently.
The host owns one broadcast channel with capacity 1024. `/events` filters by local
name, recovers from lag with `changed`, pings after 15 idle seconds, and ends
on server shutdown. Updates with a different package id keep identity and
local name, and send `reload` after the catalog commit and registry swap.
The SSE adapter uses `tokio-stream` 0.1 with `sync`: Axum requires a Stream
and does not re-export the trait; the wrappers supply it and channel polling.
S11 adds subscribers, links and hop and delivery counting. Lifecycle
operations still wait for participant catalog stages.

### S4 cut

Stage 5's Harness part uses the existing preview open and folder install
path, runs page calls without a server, and returns their values and emitted
events. S11 links fakes and adds `Harness::deliver` for subscriptions.
`FunctionInfo` joins with toolsets in S5; `Harness::functions` stays deferred.
Harness homes use `getrandom`;
`tempfile` stays a dev-dependency. Missing Origin errors name the absent header.

### S5 cut

Stage 4 adds `functions`, `set_toolset`, `issue_token`, `end_token`, and MCP
on the API host at `/mcp/<toolset>`. MCP has its own 1 MiB body limit;
the local API's 64 KiB limit does not apply. The preview program issues
one token with handle `preview` after installation and prints its MCP URL
and token in the existing Ready fields. Tokens stay in memory as hashes.
`remove_toolset`, `toolsets`, and `tokens` are available in the app agents view (S58 completes host stage 4).
`Harness::functions` remains deferred. The existing preview-only open and
serve signatures stay until participant homes arrive. `wit-parser` 0.254.2
reads only doc comments; compiled types supply function metadata and schemas.

### S9 cut

`Mode` is `pub enum Mode { Home, Preview }`. `Host::open(home, mode, limits)`
opens either kind of home and checks its fixed marker before recovery.
`Mode::Home` has no `app` field until confirmation joins in step 2. It always
behaves as no app: status reports `app: false`, and an install that needs
confirmation returns `Refused("no app is attached to confirm the install")`.
The program defaults to `default_home()` and `DEFAULT_PORT` (47341) in home
mode. Preview still defaults to port 0 and alone accepts `--install` and
prints an MCP address and token. Home ready lines have null MCP and token.

### S11 cut

Stage 2 now runs on preview folder installs. Preview links every declared
call and subscription to a compatible local provider, rejects missing
providers and call cycles, and persists links in provider-first order.
Subscription cycles are allowed; their order breaks ties by local name.
Nested providers have their own memory limit. Event delivery runs
without mod locks, with shared hop and delivery limits. Each emitter queues committed events before releasing its call
mutex. A queue head becomes ready after its invoking chain releases its
mod locks. Callers drain their own ready events, one at a time per emitter.
They release queue locks before invoking a subscriber and hold no emitter
lock. Subscriber invokes take their normal per-mod call locks. A caller
waits when another call has an earlier event of the same emitter.
Each original call waits for its own deliveries. Page batches retain each
mod's commit order and become publishable when that call's event chain
finishes. Each changed mod gets one `changed` message at its last page
batch of that chain. Only changed state bytes add this message. Queue locks
only protect enqueue, dequeue and publication; they never cover a call.
This keeps nested calls and event cycles free of publication lock waits.
This ends the S2 link refusal, S3 subscriber deferral and S4 fake/deliver cuts.
Harness imports use fakes and subscriptions use `deliver`; Harness functions,
participant confirmation and revoke remain deferred.

### S12a cut

Stage 5 adds participant folder plans, scripted app confirmation, persisted
grants and lifecycle operations. `Mode::Home { app }` attaches `Confirm`;
`serve(port, extra_api)` accepts the app router. `install_folders` stays a
synchronous preview and quiet-update wrapper. Participant installs that
need consent use async `install`. Plan staging ends on drop or install.
Toolsets and live token metadata complete stage 4. Release sources, network
grants and Harness functions remain deferred. Axum middleware applies the
common host and Origin guards before the merged API router. No dependency
is added.

| Stage | Build | Needs | Until it exists | Done when |
|---|---|---|---|---|
| 1 Runtime core | engine, limits, `Ctx`, state store, `watane:host` interfaces, JSON encoding, top-level call; fixtures `counter`, `echo`, `hog` | none | load a mod through a crate-private `RawMod { local, identity, package, component bytes, grants, links }` built by the test | `tests/it/json.rs`, S4 to S9 pass |
| 2 Links and events | nested calls, stubs, outlets, delivery, hops, page bus; fixtures `shelf`, `recs`, `loop-*` | none | `RawMod` with hand-written links | S10 (through `recs`), S24 to S26 pass on `RawMod` |
| 3 Server and pages | routing, `/call`, `/events`, files, CSP, `watane.js` | none | `RawMod` | `tests/it/program/pages.rs`, page rows of `tests/it/program/hostile.rs` pass |
| 4 Tools | toolsets, tokens, MCP | none | `RawMod` | `tests/it/mcp.rs` passes |
| 5 Catalog and home | home layout, lock, `installed.json`, plan, install, update, remove, grants, confirmation, import check, local API, `Harness` | `pkg`: section 17 without `Release` | write the catalog logic against `RawMod` first; do not write a second `mod.toml` or WIT reader; wire `Mod::read` in when pkg lands | S16 to S23, S25, S28 to S30 pass |
| 6 Program | `watane` binary, ready line, `run.json`, signals | stage 5 | none | S1 to S3 pass; `dev`'s `serve` drives a preview (J1 with `dev`) |
| 7 Network grant | wasi:http hooks; fixture `net` | stage 5 | none | `tests/net.rs` passes |
| 8 Releases | `Source::Release`, section 5.2 | `log`: `Entry`, `Log` (tests); `pkg`: `Release` | none; the stage waits | S31, S32 pass; J3 with `dist` and `app` |
| 9 Binds (step 5) | `Bind`, `plan_with`, 4.5, `binds` in `installed.json`; the preview rule of 4.2 step 7 | stage 8 | none | S33 to S35 pass (`tests/it/binds.rs`); J5 with `dev`, `dist` and `app` |
| 10 Collect (step 9) | 9.4; the outlet row of 6.4; collect edges in 4.2 step 8; the 5.3 rule; collect fakes in `Harness` (2.6); fixtures `menu`, `item-*` | stage 5; `pkg` stage 9 (`World::collects`) | none; the stage waits for pkg | S36 to S39 pass (`tests/it/collect.rs`); J9 with `dev` and `app` |
| 11 Manage (step 10) | `manage` in `wit/host.wit`; the linker row and 6.10 (reads, reductions, the request table, effects after the chain, the grant checks); `Confirm::{manage, reduced}`, `Requester::Mod`, `ManageRequest`, `Ask`, `ManageOutcome`, `Reduction`; the 12.1 rule for `Requester::Mod`; the `catalog` page message; the 5.3 rule; manage fakes and `Outcome.manages` in `Harness`; fixture `manager` | stage 5; `pkg` stage 11 (`Grant::Manage`, `World::manage`) | none; the stage waits for pkg | S40 to S47 pass (`tests/it/manage.rs`); J10 with `dev` and `app` |
| 12 Installed hook (W37) | `Confirm::installed` and `Installed` (12.1), called from `install` | stage 5 | none | the W37 row of `tests/it/program/api.rs` passes; every earlier test passes unchanged (the default body) |
| P16 Folder | `tests/it/folder.rs::p16_folder_two_fixture_contract` with `folder-holder` and `folder-bystander`: holder reads the host-made root, bystander fails; `folder_no_supplied_path`, `folder_withdraw_keep_return_and_delete`, `failed_delete_becomes_inaccessible_orphan_and_does_not_block_open`, `folder_manager_withdraw_keeps_files_and_cannot_request_grant`, `tests/it/folder_store.rs::host_created_root_rejects_replacement_and_confines_read_write`; `tests/it/claude.rs::settings_deny_folders` | pkg PickedFolder; fixed parent | `std::fs` and literal `<home>/folders/` prefix, never host path report; F-RUN-7, F-RUN-13, F-INST-5, spec 6 |
| P21 Followed read | `tests/it/followed_read.rs`: `followed_read_two_fixture_contract` (preview eligibility, path, withdrawal and bystander), `followed_read_real_https_connection_count` (granted holder, refusal before a connection, no new read after withdrawal), `followed_read_absent_grant_has_no_connection`, `followed_read_missing_and_unavailable_source`, `followed_read_harness_fake`, `followed_read_fixture_is_preview_only`; `src/followed_read.rs` tests: `paths_and_addresses`, `checked_https_get_uses_one_resolution_and_stays_beneath_base`, `redirect_head_body_and_timeout_are_bounded`; fixture mods `followed-reader-holder` and `followed-reader-bystand` | pkg FollowedRead; app source; preview fixture | literal HTTPS server connection count and request paths; F-RUN-14/15 |
| P22 Env and scope | `tests/it/env.rs::env_prefix_exact_and_host_owned`, `preview_env_fixture_only`; `tests/it/scope.rs::scope_current_caller_only`, `scope_only_update_asks` | pkg Env, request scopes; app consent; fixture process | granted and withheld reads, caller frames, literal values; F-VAULT-4/5 |
| P16 Followed keys | `tests/it/followed_keys.rs`: fixture scope, missing location, compromised flag, withdrawal, home refusal and Harness fake result shape; `https_stream` keeps legacy POST | pkg FollowedKeys | fixture mod and hand-written JSON | F-RUN-7, F-RUN-10, F-RUN-11 |
| A1 Streams, requests, timers (step 11) | `streams`, `timers`, `caller.identity`, the host-only exports in `wit/host.wit` (19.1); H1 (19.2) with the page connection id (8.2, 8.4, 8.5, 9.3); H5 (19.6, the chain rule of requests and stream effects, 6.6 step 4) and H7 timers with the `timers` table (7); the linker rows and fakes (6.4, 19.1); fixtures `latch`, `relay`, `relay-front`; `Outcome.requests`; the feature `test-streams` (19.9) | stage 5; `pkg` stage 12 (the step 11 rows of 4.5, `World::host_exports`, 4.6) | `RawMod` and the test streams of 19.9 for host streams | agentic-harness cases 7, 20, 21; 36 and 51 (host parts); 58 (host part); S48 to S56 of FUNCTIONAL; the budgets of stage A; V8 recorded (`tests/it/streams.rs`, `requests.rs`, `agent_load.rs`) |
| A2 Claude Code (step 11) | H2 (19.3): launch, run, control protocol, folders, the `ask-resolved` and `wrapped` items (19.3; Q35, Q36); `host-info` (19.1, Q34 decided: the interface in `wit/host.wit`, its linker row, the `host` table of 7, the fake); the doc comment of `caller` in `wit/host.wit` lists `host` among `who()`'s values (19.1; S96's user-sim; with it every fixture copy of `host.wit` and the plan hashes that include one); the connection-replaced message of `watane.js` (8.5); R7: a stream that ends from the producer side while its consumer holds a deferred batch delivers the held and queued items after `resume`, then `ended` (19.2, Deferred batch; S69); `claude-code`, `claude-code-shell`, `claude-session`; `claude-types`; `AccountSource::claude_binary` (19.4); the grant checks and stubs; dev's `fake-claude`; `set_fake_claude` and `watane --fake-claude` (19.9) | A1; `pkg` stage 12 (`Grant::ClaudeCode`, `ClaudeCodeShell`; the `host-info` row of pkg 4.5, added in the same slice); dev 18 | `Mode::Home` with no app: `no-app` | agentic-harness cases 10 to 18 (host parts) and the host parts of the other stage B cases; no workspace consent yet (scratch workspace only); `host-info` and the restart rule: `generation()` is raised by one at each `Host::open` and is the same between; S63, S64 (`say` part), S67, S69 |
| A3 Consents and tools (step 11) | 19.7 (`Confirm::consent`, `consents` in `installed.json`, withdrawal); H4 (19.5); `consent-pending` | A2; app 19.2 | a fake `Confirm` | the workspace consent held before `initialized`; withdrawal ends dependent streams and closes handles; case 31 `consent` part at the host; the budgets of stage C; S61, S62, S65, S66, S68 |
| A4 HTTPS streams, `openai` (step 11) | H3 (19.4) with the account `openai`; `AccountSource::openai_token`, `AccountError::Unavailable`; `Account`, `account_changed(&Account::OpenAi)`; debug-only `set_test_net` (19.9); the SSE parser of `https_stream.rs`; dev's `ScriptedResponses` | A3; app 19.1; dev 18 | a fake `AccountSource` | agentic-harness cases 3, 19 (`openai`); the budgets of stage D; S64 (header part) |
| A5 Judge (step 11) | the account `judge` (19.4): binding, `no-account`, `judge_origin`, `account_changed(&Account::Judge { .. })` | A4; app 19.4; dev 18 judge origin | the same fakes | agentic-harness cases 19 (`judge`), 32, 33 (host parts); the budgets of stage E |

Step 10 is done when J10 passes with `dev` and `app` (app 17).

Step 11 (W38): A1 to A5 map to stages A to E of agentic-harness TECHNICAL
17 (A1 is its stage A; A2 its B; A3 its C; A4 its D; A5 its E). Each is done
only when its tests pass; the agentic-harness slice that uses a stage names
the same interface and fakes it until the watane stage merges.

**A1 (S96), sized.** One slice builds: the WIT of 19.1 for `streams`,
`timers`, the three host-only exports and `caller.identity`; the table, FIFO
delivery, batches, `taken`/`defer`, `resume`, the lag clock, the deferral
backstop, the byte budgets and the ends of 19.2; page connection ids and their
lossless queues (8.2, 8.4, 8.5, 9.3); request effects after a durable commit
and timers (19.6, 7); the fixtures `latch`, `relay`, `relay-front`;
`Outcome.requests`; the feature `test-streams` (19.9). No `claude`,
HTTPS, handle or consent code. Its tests: agentic-harness case 7 (a failed
batch is redelivered once, same numbers, duplicates dropped), 20 (a timer due
during downtime fires after start; a firing for a cancelled id is ignored), 21
(kill after the commit of a request and before its effect: the effect happens
once after restart; the effect tested is a timer, the only request that
outlives a restart, 19.6), 36 (host part: `defer` gives the same batch after
`resume` and nothing before; two defers never end the stream `consumer-failed`;
a deferred call's pushes and writes are gone; a deferred host stream stops
reading its source), 51 (host part: a page that stops reading ends `lagging`
after 10 s; a page that takes a few items and stops: the same; a consumer that
never resumes ends `consumer-failed` after 5 minutes, with a clock the test
controls), 58 (host part: producers past an origin client's 128 MiB or the
host's 512 MiB get `full`; a page connection past 16 MiB ends and its streams
end `lagging`).

**A2 in two slices (S99's foreman, 2026-11-22).** S99 (agentic-harness S35,
one turn) builds: `host-info` (19.1, 7); the doc comment of `caller`; the
connection-replaced message of `watane.js` (8.5); R7 (19.2); the WIT linking of
`claude-types`, `claude-code`, `claude-code-shell` and `claude-session`; the
launch document of 19.3 with every field parsed and checked; the scratch
workspaces (Folders); the run (binary, version, process group, `runs/pids`,
the fixed environment, the host's `--settings=` with the protected paths, the
protected reads and `sandbox.allowUnsandboxedCommands: false` for every start);
steps 1 to 4 of the control protocol for lines (`initialize`, the `init`
match, `initialized`, `wrapped`, lines unchanged); `say`, `interrupt` and
`compact`; `AccountSource` (19.4, `claude_binary` the only method the host
calls yet), `Confirm::accounts`, `set_fake_claude` and `watane --fake-claude`;
dev's `fake-claude`. S99 left the asks and checks cut: `ask: true`, a
`pre-tool-check`, an `agent-handle` (A3) and a non-empty `skills` were
`bad-launch {field, reason}` naming the stage, `answer` was `unknown-ask`, and a
`can_use_tool` or `hook_callback` was answered deny at once. `claude-code-shell.start`
checks its grant and its launch, then its stream ends `failed("the shell grant waits
on section 18, Q39 and Q42")`.
**S100 (agentic-harness S36, 2026-11-22) lifts that cut for asks and checks.** It
builds: `ask: true` (`--permission-prompts=host --permission-prompt-tool=stdio`) and
`pre-tool-check {timeout-s: 5..120}` (the PreToolUse hook of `initialize`, and the
step 2 check of its answer: otherwise the stream ends `mismatch(hooks)`); the `ask` and
`check` items, their `expires-at` on the host clock and the one `ask-resolved` that
closes each (`answered`, `expired`, `cancelled`); `claude-session.answer` with the
checks of 19.3 step 5 made at the call, the third rule of the protected reads (a path
resolved with symlinks, `src/agent/claude/paths.rs`), `control_cancel_request`, and
`interrupt` closing the open asks and checks. A request that the launch did not ask for
(a `can_use_tool` without `ask`, a `hook_callback` without `pre-tool-check`) or that
is malformed is still answered deny at once and pushes nothing; `answer` to an id that
is not open is `unknown-ask`. Still cut: `agent-handle` (A3), a non-empty `skills`,
the shell grant's sandbox; each still names its stage. A `hook_callback` is taken
for the host's whatever its `callback_id`: the host registers one callback.

**A3 in two tasks (S103).** S103's first task (host) builds the workspace half of A3:
`Consent`, `ConsentRequest`, `ConsentAnswer` (19.7) for all three kinds, `Confirm::consent`
(default `Refused`), `InstalledMod.consents` (3.3), `Host::withdraw_consent`; picked folders in
`workspace` and `extra-workspaces` (19.3, Folders: resolved at the call, the consent asked at
apply before the process, `consent-pending`, `consent-refused`); the protected paths once per
workspace root (Q49); the `sessions` table and the session rule (Q50, 7); `via` in the workspace
key (Q38). The account consent is only a type until A4. The second task (agent tools) builds
the toolset consent and the handles of 19.5, and fills `agent::consent::withdrawn` for them.
**Built (S103, second task):** `agent-tools` (`open`, `describe`, `call`, `close`) in
`src/agent/tools.rs`: the handle table, the toolset consent asked on a thread of its own, one
token per handle (`Host::issue_agent_token`, bound to the toolset name `agent`), the jobs with
their keys, and the annotations `@parallel` and `@idempotent` read from the doc comment;
`/mcp/agent` (10.3); `agent-handle` in a launch with the MCP config on fd 3 (19.3, The run);
the toolset rows of withdrawal (`withdrawn` closes the handles and ends their jobs `gone`);
`remove` and a `grant` of `Manage` drop a mod's names from the stored lists (4.4); the
reserved toolset name `agent` (10.1). `agent-handle` is no longer cut.

**Budgets of stage A** (the "Load" kind; all p95; a slow test on a stage's
fakes, recorded with the date and the machine below; a stage is done only
within them). Load: 8 host streams × 100 items/s of 1 KiB from a test source
in the host's own tests, through a mod consumer (`relay`) to a page
connection. Item delay, source to page: at most 50 ms. `cancel` to `ended`:
at most 250 ms. Writer busy share (the share of wall time the host's state
writer spends in commits, fsync included, over the run): at most 10%. State
bytes written per item: none (the forwarding `relay` reads its two routing keys
per batch, about 100 bytes, which `Host::test_stats` also counts and the load
test records apart).

**V8 record.** V8 (the probe of agentic-harness TECHNICAL 16) runs the A1
prototype through three layers (host stream, a mod consumer, a page consumer)
and measures order, delay and the cost of one fsync per commit (N4, 19.6). The
numbers, the date and the machine go here; whether to change 19.6 "Durable
first" is the human's. The run is the load of `tests/it/agent_load.rs`
twice: `relay` forwarding with no write, then with one state write per batch
(`forward(.., true)`: one commit, so one fsync, per `items` call). Record for
each: p50 and p95 item delay source to page, items out of order or missing
(must be 0), commits, and the mean time per commit (`commit_time / commits`
of `Host::test_stats`). agentic-harness keeps its own copy of the record (its
TECHNICAL 16); its slice copies these numbers.

Run of 2026-11-21 (`cargo test --release --test it -- --ignored ac13`; 60 s per
run, 8 streams × 100 items/s of 1 KiB, 48 000 items each; 4 cores,
`Linux 6.18.44-fc-v726 #1 SMP PREEMPT_DYNAMIC x86_64`, a virtual machine, real
fsync on its disk):

| Run | p50 delay | p95 delay | out of order or missing | commits | mean per commit |
|---|---|---|---|---|---|
| `relay` forwarding, no write | 1.72 ms | 3.25 ms | 0 | 0 | none |
| one state write per batch | 3.39 ms | 6.36 ms | 0 | 47 483 | 0.31 ms |

With one write per batch the writer was busy 24.5% of the wall time (one
fsync per commit, N4): over the 10% of the stage A budget, which only the run
with no write must meet. The human decides whether 19.6 "Durable first" changes.
The first runs of the test showed a 45 ms p95: Nagle's delay on the server's
sockets (small SSE writes). The server now sets `TCP_NODELAY` (`src/server.rs`).

**Budget record (stage A).** The numbers of the stage A budgets above, from the
run of 2026-11-21 on the machine of the V8 record (4 cores, a virtual machine),
the run with no write: item delay source to page p95 3.25 ms (budget 50 ms);
`cancel` to `stream-end` 0.5 ms (budget 250 ms; one measurement, not a
percentile); writer busy share 0.0% (budget 10%); state bytes written per item
0, read per item 103 (the routing keys, see above). All within the budgets.

**A4 (S111, s111-2), built.** `https-stream.start` (19.4) in `src/agent/https_stream.rs`: the
checks at the call, the apply under the catalog lock with the grants and the origin client,
one HTTPS connection per stream (hyper over rustls, section 1), the first item and the SSE or
64 KiB items, `idle-s`, the account `openai` with its consent (19.7) and token, and the table of
live streams that ends them `gone` on a withdrawal, a sign-out (`Host::account_changed`), a
revoked `Http` grant, a disabled, removed or updated side, and the host closing. The feature
debug-only `Host::set_test_net` (19.9); `Account` and its re-export; the fixture `https`
(`tests/fixtures/src/https`). Tests: `tests/it/https_stream.rs` with a TLS server of its own
(rcgen certificates for `api.openai.com` and `second.test`, on 127.0.0.1) and a fake
`AccountSource` and `Confirm`; the release cfg check is its slow test
`ac8_...` (`cargo tree -e features -i watane-host --workspace --edges normal`). The tests run on
Windows too, but the `tools/call` half of AC6, which needs the token that only a `claude` process
reads on fd 3 (19.3), runs on Unix only. dev's `ScriptedResponses` meets the host in s111-3.

**Budget record (stage D).** The stage D budget is decided here: **p95 delay from the server's
write of an event to the `items` call of the consumer mod at most 50 ms, over 1 000 events**, one
event every 3 ms of about 200 bytes through the real connection (TLS, hyper, the hub) to the
`https` fixture, which writes its tally in one state commit per batch (one fsync, 19.6). The slow
test `https_stream::ac7_stage_d_budget_...` prints the numbers. Run of 2026-11-24 (debug build,
`cargo test --test it -- --ignored https_stream::ac7 --nocapture`; 4 cores, `Linux 6.18.44-fc-v819`,
a virtual machine with a real fsync): p50 0.96 ms, p95 39.8 ms, max 198 ms. The p50 is the connection's own cost; the tail waits for the consumer's durable commit (one
fsync per batch, 19.6), which this run did not separate out.
Backpressure is not a budget but a rule, tested: a consumer that defers stops the reading (400
events of 128 KiB: the server's writes block after fewer than 300), and `resume` delivers every
event once, in order.

**Budgets of stage B, the host part** (deputy's ruling on review r1 of S100,
2026-11-23, after agentic-harness TECHNICAL 17's stage B row: 8 fake `claude`
sessions, 2 owners, each 50 deltas/s and 5 finished entries/s of 4 KiB; item delay
source to page at most 100 ms, `interrupt` to `idle {interrupted}` at the page at most
1 s, writer busy share at most 50%, state bytes per finished entry at most 2 MiB within
10% between transcripts of 10 and 10 000 entries). That row is a kernel-plus-host
budget, measured end to end in agentic-harness S36; source to page, interrupt to idle
at the page and the state bytes per entry are S36's. The host's share, a slow test
`tests/it/agent_load.rs::stage_b`, at that load (8 streams on host's fixture fake, 4
started and consumed by each of 2 consumer mods, each line stamped with its write time
on the host's clock): item delay host to consumer at most 100 ms; an `ask` taken at
most 100 ms; `answer` to the `control_response` on stdin at most 50 ms; `interrupt` to
its `ask-resolved` and to the turn's `result` taken at most 1 s; `cancel` to `ended` at
most 250 ms; writer busy share at most 50% (the host's own share recorded apart from
the consumers'). Every line arrives once and in order. dev's `fake-claude` `load` step
produces the same load for S36 (dev 18.2).

**Stage B host record** (S100, 2026-11-23; `Linux vm 6.18.44-fc-v726 #1 SMP PREEMPT_DYNAMIC
x86_64`, `nproc` 4, a virtual machine with a real fsync; nothing else running, load average
0.5 to 0.7; `cd host && cargo test --test it agent_load::stage_b:: -- --include-ignored` three
passes in a row, every budget met in each; re-run by the foreman 2026-11-23 after review r3
and s100-fix14, nothing else running, load average 0.8 to 0.9). The load of
`tests/it/agent_load.rs::stage_b::ac1_stage_b_load`: 8 sessions, 4 on each of the consumer mods
`claude` and `claude-b`, on the fixture fake `claude` in its rate mode (50 deltas and 5 entries
of 4 096 bytes a second, each line stamped with its write time; 10.6 s before the interrupt,
about 4 660 lines, none out of order or missing, every one once). The test asserts, per stream,
the delta rate and the entry rate (counts of each kind over one window, the turn's first to last item of either kind on
the fake's clock, within 10% of 50 and 5 a second; measured 50.1 and 5.00 over 10.6 s), the size of every entry (the
length of its `message.content[0].text`, which the fake pads to 4 096 bytes, read by the consumer), that the turn's
`result` is the interrupted one (subtype `error_during_execution`, written by the fake after it
read the interrupt) and that `ended` came after the `cancel` that it times; the workload
`55 0 4096 10.2` fails it, and so does one whose first entry comes late. The counters (`before`) are read
only after every stream's `initialized` reached its consumer, so the scratch row commits of the starts
are outside the window; the host counter counts every host-owned commit (scratch add, delete,
remove, the generation, timers), and the figures cover the window from that reading to the last `cancel`. One `ask` answered and one left open for the `interrupt`; the turn's
`result`, then `cancel`. Figures, pass 1 / 2 / 3 (the p95 over the 8 sessions is the worst,
one value per kind): item delay host to consumer, the worst session's p95, 3 / 6 / 4 ms (budget
100; the histogram's ms upper edge, each session's p95 over its own 580 lines); `ask` taken 3.8 /
2.6 / 3.3 ms (100); `answer` to the fake's stdin 13.9 / 5.0 / 7.4 ms (50); `interrupt` to
`ask-resolved` 10.7 / 18.3 / 14.9 ms and to the turn's `result` 14.6 / 18.3 / 15.8 ms (1 000);
`cancel` to `ended` 9.0 / 8.3 / 7.9 ms (250); writer busy 20.2 / 20.3 / 19.1% (50), measured by
owner on the commit path (`TestStats.host_commits`, `host_commit_time`): the host's own commits
(timer and scratch writes) 0 of about 4 240, so 0.0% of the share, and the mods' (the consumers' one small
tally write per batch, mean commit 0.48 to 0.51 ms) all of it. Three busy loops beside it (load
average 2) left every figure within budget (interrupt and cancel up to 24 ms). With another build
running (load average 5 to 9 on the 4 cores) the same load took the writer to 53 to 59% (a commit
took 1.4 ms, not 0.6), and a build beside it once took the first `ask` to 260 ms: the budgets need
a quiet machine.

Step 2 is done when J2 passes with `app`. Steps 4 and 5 need only
HOST-F-42 and HOST-F-43, which stages 5 and 8 meet.

## 16. Provides to other subsystems

| To | Item |
|---|---|
| `app` | `Host::open` with `Mode::Home { app: Some(..) }`; the `Confirm` trait, `InstallRequest`, `Answer`, `Requester`; `plan`, `install`, `mods`, `get`, `enable`, `disable`, `remove`, `grant`, `revoke`; toolsets and tokens; `serve(port, extra_api)`, `Served::{page_url, mcp_url}`; `PlanEntry`, `InstalledMod`, `MissingProvider`; `default_home`; `DEFAULT_PORT`; the re-exports `watane_pkg`, `watane_log` (no direct dependency needed) |
| `app` | Existing items, nothing added: toolset UI = `mods()` + `functions(local)` (no subscription export), entries `<local>:<interface>.<function>`; give back a withheld grant = app's consent view, then `grant` (4.4); "replaces" = `Change::Update`; "derived from" = `InstalledMod.origin` |
| `app` | the page origin `http://<local>.localhost:<port>/` to load as a top-level view, on `127.0.0.1` and `::1` (8.1); CSP `frame-ancestors 'none'`; close a mod's view on disable or remove; `<home>/app/` reserved (3.1); `extra_api` routes set their own body limit (8.1) |
| `dist` (through `app`) | `Source::Release { package: Package, entry: Entry }` for `plan`, as `Fetched` gives them; `MissingProvider.release` (a `ReleaseRef`) to fetch; `InstalledMod.release` (a `ReleaseRef`) to compare with updates and withdrawals; `<home>/dist/` and `<home>/log/` reserved (3.1) |
| `app` (step 10) | `Confirm::{manage, reduced}`, `ManageRequest`, `RequestId`, `Ask`, `ManageOutcome`, `Reduction`, `Requester::Mod` (12.1); install with `Requester::Mod(by)` for a manager's install and update (6.10) |
| `app` (W37) | `Confirm::installed`, `Installed` (12.1): one call after each install that wrote the catalog, any requester |
| `dev` (step 10) | the manage fakes of 6.10 under the `Fakes` key `watane:host/manage`; `Outcome.manages`, `ManageRecord` (2.6); `HOST_WIT` with `manage` |
| `dev` | the program `watane` (12.2), `Ready`, `RunInfo::read`, the local API (11), `default_home`; `Harness`, `Fakes`, `Outcome`, `EventRecord` (2.6; `FunctionInfo` joins S5); `HOST_WIT` for `wit/deps/watane-host/`; `WATANE_JS`; the JSON encoding (6.9); the CSP rule that a page has no inline script (the template must load its script from a file). The S11 cut lists deferred Harness items. |
| `pkg` (step 11) | the `watane:host` interfaces of 19.1 as imports and exports, for pkg's import check (pkg 4.5): imports `streams`, `claude-types`, `claude-code`, `claude-code-shell`, `claude-session`, `https-stream`, `agent-tools`, `timers`, `caller.identity`, and `host-info` from stage A2 (19.1, the row of pkg 4.5); exports `stream-sink`, `stream-producer`, `timer-sink`; the grants `ClaudeCode`, `ClaudeCodeShell` (the WIT `grant` variant of 6.4) |
| `app` (step 11) | `Confirm::{accounts, consent}` (one consent method for the three consents), `AccountSource`, `JudgeAccount`, `AccountError::{NoAccount, Unavailable}`, `Account::{OpenAi, Judge}`, `Consent` (with its `what` text as the key), `ConsentRequest` (`origin`, `via`, `consent`, `profile`, `functions`), `ConsentAnswer`; `Host::{withdraw_consent, account_changed, profile_manager_leases, end_profile_manager}`; `judge_origin`; `InstalledMod.consents`; the reserved `<home>/app/accounts/` is the app's (3.1) |
| `dev` (step 11) | `Outcome.requests`, `RequestRecord`, the harness fakes of 19.1; `HOST_WIT` with the new interfaces; `watane.js` with the host-owned `/channel` connection; the `claude` argument and stdin rules of 19.3 for `fake-claude`; the account binding of 19.4 for `ScriptedResponses`; `Host::set_fake_claude`, `Host::set_fake_agent_access`, and the preview `--fake-profile-*-answer` flags; `watane --preview .. --fake-claude <path>`; debug-only `Host::set_test_net(TestNet { routes, root_pem })` (19.9) |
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

From `pkg`, as `../pkg/TECHNICAL.md` sections 3 to 8 give it; the host
uses nothing else:

```rust
Slug, Version, InterfaceName /* namespace() package() interface() version() satisfied_by() */,
PackageId, PublisherKey /* from_bytes([u8; 32]) */, ReleaseRef, Provider, Grant /* same_authority() */;
// each: Display, serde (text, or pkg's form for Provider and Grant), Clone, Eq, Ord, Hash
Mod::read(dir) -> Result<Mod, ModError>;  mod.check_component() -> Result<(), ModError>;
mod.{slug(), version(), name(), summary(), http_hosts(), origin() /* Option<&ReleaseRef> */, world(), grants()};
mod.logic() -> Option<PathBuf>; mod.page() -> Option<PathBuf>;   // a part exists when Some
World { exports, events, collects, calls, subscriptions: Vec<InterfaceName>, storage: bool, http: bool, manage: bool /* step 10 */ }
pack(dir, false) -> Result<Package, PackageError>;
package.{id() -> PackageId, unpack(dest) -> Result<Mod, PackageError>};
RELEASE_KIND; Release::decode(&[u8]) -> Result<Release, ReleaseError>;
release.check(&Mod, &Package) -> Result<(), ReleaseError>;   // Mismatch { field }
```

Errors are shown by their `Display` text. `Grant::same_authority` is
"(step 4)" in pkg; the host needs it from step 1 (Q8).

From `log` (stage 8, its section 2): `Entry` (built only by `Entry::decode`
or `Log::append`) with `author()`, `kind()`, `body()`; `PublicKey::as_bytes()`,
whose `Display` is pkg's `PublisherKey` text; `Log::{open, append, identity}`
in tests (13.2).

Step 11 (19): from `pkg`, `Grant::ClaudeCode` and `Grant::ClaudeCodeShell`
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

From `app`: an implementation of `Confirm` (from step 10 with `manage`
and `reduced`, app 17), and routes for `dist` under `/api/`. From `dist`: nothing directly.

## 18. Questions for spec/

Each answer below is used in this file.

- **Q1** spec §2 says "`host` never fetches". A network grant makes the
  host carry a mod's HTTPS requests. Proposal: the rule means that the host
  never fetches channels or packages; a mod's granted request is the mod's
  authority.
- **Q2** spec §3 says the private state uses the local name. The host keys
  state by identity, so that kept data reattaches on a reinstall and never
  reaches a new mod that reuses a local name.
- **Q3** spec §4 "the writes of a call commit only when the call
  succeeds" is unclear for nested calls. Proposal: each mod's writes commit
  when its own call succeeds; a provider's write stays if its consumer
  fails later. Commit of a whole chain needs locks held to the end, which
  can deadlock.
- **Q4** spec §4 `watane:host/state` has no delete, so a mod cannot free
  its quota. Proposal: add `delete: func(key: string)` (section 6.4).
- **Q5** W9 and J2 ("the recommendations mod reports the missing grant").
  An ungranted call traps; the page reports `not_granted`. Catching it
  would need a result type on every imported function.
- **Q6** spec §6 "a token for each run". Proposal: a token lives until
  the app ends it or the host stops; it is kept in memory only.
- **Q7** spec §5 lists install, publish, search and fetch for the local
  API. The host adds status, mods, plan and install; app adds the others
  (`extra_api`). Remove, disable, grant and tokens stay in-process.
- **Q8** F-INST-7 is marked step 4, but J1 (a change in the preview) and a
  second `watane-dev install` need it now. Proposal: the rule holds from
  step 1 for every update.
- **Q9** (decided: D-A1, D-A2) Identity is pkg's `Provider` text; a local
  mod is `local/<slug>`, so a second folder with one slug is an update. A
  release is named by its `ReleaseRef`, never by a log entry id.
- **Q10** W8 needs the app's web view to resolve `<local>.localhost` to
  the loopback address. macOS resolves it to `::1` first, so the server
  listens on both (8.1). Verified for WKWebView at app stage A (it loads
  over `::1`, given the ATS exception of app 12); WebKitGTK not yet.
- **Q11** Two mods that use each other need each other's WIT in
  `wit/deps/`. If `wit-parser` refuses that cycle, the cycle check (4.2
  step 8) and the hop limit stay as defence. Confirm at pkg stage 3.
- **Q12 (host, dev, pkg)** S8 replaces S1/S2 folder copying and the temporary
  digest with `pack(dir, false)`, `Package::id` and `Package::unpack`.
  Host and dev use the same canonical package id. Recovery also uses pack.
  The preview has no token; dev consumes the fixed Ready and RunInfo types.
- **Q13 (host)** Recovery in 3.1 must restore committed `.old` bytes before
  deleting leftovers; otherwise an interrupted update can lose the old mod.
- **Q14 (host)** Hold the home lock before marker initialization, so two
  simultaneous starts cannot race to create `home.json`.

- **Q15 (host, dev)** S2 adds the runtime cut above. Page-only homes create state only when logic first runs; S3 adds outlet delivery to pages.

- **Q16 (host)** Wasmtime 48 runs canonical post-return inside `Func::call`; its deprecated `post_return` method has no effect. S2 relies on the automatic cleanup.

- **Q17 (host)** Disable Wasm threads in the S2 engine. Wasmtime 48 does not invoke `ResourceLimiter` for shared memories, so accepting them would bypass the memory bound of section 14.

- **Q18 (host)** S3 uses a call-local JSON outbox and a shared page bus; subscribers and catalog lifecycle operations wait for links. State commit returns whether stored bytes changed, and bus publication preserves commit order.

- **Q19 (host, dev)** S4 fixes the Harness API to open/call with recorded events and temporary-home cleanup. Fakes stay unlinked, deliver waits for links, and functions joins S5; section 2.6 and the S4 cut define the available API. Missing `/call` Origin errors name the missing header without changing the origin check.

- **Q20 (host, dev)** S5 serves stateless MCP on the API host, reserves preview in every home, and defers app toolset management and Harness functions. The lockfile resolves wit-parser to 0.254.2.

- **Q23 (host, dev)** S11 renames the invalid keyword fixture `list` to
  `shelf` throughout its calls, subscriptions and fakes. Mutual fixture
  dependency WIT includes only the provider's offered interfaces and outlets,
  with no back-reference in the copied world. Subscription cycles do not
  constrain install order; call links do. Short subscription names that
  match multiple providers are `no_function` in the harness. The harness
  uses the preview staging and compile path with unbound providers and
  fake imports.

- **Q23 correction (host)** Validator round 1 removes global call serialization.
  Per-emitter queues preserve event order; queued page batches preserve each
  mod's commit order. Invocations never wait for publication while holding
  a mod lock. Unrelated mods can execute concurrently.

- **Q24 (host, app, dev)** S12a fixes the Home app field and two-argument
  serve interface. A valid disabled-mod call returns 409; its page and
  events return 404. Calls keep compiled snapshots but read current grants
  at host imports and delivery. Lifecycle writes invalidate pending plans;
  an install checks generation again after consent and refuses stale plans.
  The synchronous folder helper cannot request app consent; async install
  owns that path. Provider uses pkg's object serde form, not its Display text.

- **Q25 (host)** S12b limits page event messages to events emitted by the
  page's own mod. Delivering a provider event invokes the subscriber but
  does not forward the raw event to its pages. State changes still send
  `changed`, once per changed mod in the completed chain.

- **Q26 (host)** Release packages may include source. Recovery uses
  `pack(dir, true)` for a release record when comparing current and `.old`
  folders with the committed package id. Files absent from a package remain
  absent after unpack, so this also matches a release without source.
  Recovery derives the publisher from the saved release and checks that
  its publisher and slug form the saved identity.
- S45: `HostError::AmbiguousProvider` has `consumer`, `provider` and `candidates` (distinct, from 2 mods up); 2.2 now shows this shape.
- S48: messages name a publisher by its 10-character fingerprint, not the full key; `candidates` are in natural order; the `ac5_extra_api...` test sends 403/421/404 with a small body and checks 413 over a raw socket (the guards still do not drain a refused body).

- **Q27 (S73, step 10)** Decided here: the manage functions name a mod
  by local name and a grant by a WIT variant that maps to pkg's `Grant`;
  reductions and requests apply when the manager's call succeeds, as
  events do; requests live in memory; one pending request per manager;
  the app, not the host, acts on an approved `enable`, `grant` and
  `remove`, as for its own buttons; a manager-started install asks
  whenever its plan has an entry other than `Unchanged` (12.1); a plan of
  only `Unchanged` entries asks nothing and follows nothing (S116).
  A standalone pick of a provider is not a function: a pick arises inside
  an install request, through the app's pick view (app 9.7) with the
  manager named. A separate `request-pick` can join later as an added
  function.

Open for the human (S73). Each one is built so that either answer keeps
the interface of 6.10; the answer changes only which consent the app shows
or whether one is shown.

- **Q28** A removal that keeps the data. W35 lists "a removal that
  deletes data" as a request and does not list removal among the direct
  reductions. (a) Every removal is a request (built). (b) A removal that
  keeps the data is a direct reduction. Recommended: (a); a removal
  drops the package and its grants, which only a new consent brings back.
  Cost to undo (a) to (b): the app skips one consent; no interface or
  format changes. (b) to (a) later breaks managers that rely on it.
- **Q29** Enable. Turning a disabled mod back on makes things do more,
  so it is a request (built: `request-enable`). (b) Direct for a mod that
  this manager disabled itself, which needs a record of who disabled it.
  (c) Direct always. Recommended: (a); revisit if shells find it heavy.
  Cost to undo: (b) adds an in-memory or `installed.json` field; (c)
  drops a consent. Neither changes the WIT.
- **Q30** Answered (b) by the human, 2026-11-16; built in S82 (app 17.3, 17.4). Install from a channel that the home does not read yet. A link
  would make the app fetch a URL that the manager chose, which is a path
  to a host that no grant names. (a) Only a release that the home can
  fetch through the channels and bases it already reads (built; the app
  refuses others, app 17.3). (b) Any link, after a first consent "Desk
  asks to read <link>". Recommended: (a). Cost to undo: (b) adds one
  consent kind in the app; `request-install` keeps its arguments.
- **Q31** Answered (b) by the human, 2026-11-16; built in S82 as `open-page` (6.4, 6.10), carried by `Reduction::OpenPage` through `Confirm::reduced`. Open a page. A shell launches mods, but W35 does not list it.
  (a) Not in this step (built). (b) A direct `open-page(local)`: the app
  opens or focuses the mod window, and never while a consent request is
  open (app 5.1). Recommended: (b), in the slice that builds app stage J,
  if the human agrees: it gives no authority, only a window of a mod the
  participant installed. Cost: one added function in `manage` and one
  `Reduction`-like hook; existing managers are unaffected.
- **Q32** Answered (b) by the human, 2026-11-16; built in S82 (app 17.4). Asking again after a deny. One request is open at a time, but a
  manager may ask again at once; only withdrawing `Manage` stops it, the
  same bound that a local program has over `/api/install`. (a) No more
  (built). (b) The consent view offers "Deny and stop asks from <mod>",
  which withdraws `Manage`. (c) A pause of 60 s after a deny. Recommended:
  (b), in app stage J; it reuses `revoke`. Cost: one button and words in
  the app; the interface of 6.10 does not change.
- **Q33** Who uses a manager's grant. Any party that may call the manager
  (its page, an agent whose toolset names its functions, a mod with a call
  grant to it, a delivery) acts with its grant, as for every grant of a
  provider (6.10). (a) The host does not narrow it (built); the manager
  reads `watane:host/caller`, and the toolset view lists its functions.
  (b) The host allows manage functions only in a chain started by the
  manager's own page. Recommended: (a) for now, with the toolset view
  naming a manager's functions as such. Cost to undo: (b) is one check at
  each function in 6.10, but breaks a manager that an agent drives.

Answered by the human on 2026-11-21 (S95, agentic-harness `factory/PLAN.md`,
"Waiting on the human"; written into 19 by S97). Each was left out of 19 until
then; the questions stay here as the record, and the rule is in 19.1 (Q34) and
19.3 (Q35, Q36), built by stage A2.

- **Q34** Answered (a) by the human, 2026-11-21; but as a new interface
  `host-info` with `generation()`, not a function of `caller` (19.1); built in
  stage A2. `caller.boot()` (source row: "`caller.boot()`, a new watane host
  import", S17). The kernel cannot tell a restart from its own state, so it
  needs the host's start number. (a) `caller.boot() -> u64`: raised once each
  time the host starts, kept in host state, the same for every call until the
  next start; a pure read, no grant, not a request. (b) A host export
  `started()` called once per start into each mod. Recommended: (a); no new
  call into mods at start. Cost to undo: one line of 19.1, one row of 15, and
  the kernel's restart rule. Blocks only A2.
- **Q35** Answered (a) by the human, 2026-11-21 (19.3 step 4); built in stage
  A2. `outcome` on `ask-resolved {by: answered}` (source row: "`answered`
  carries `outcome`", S18). Without it the kernel cannot record what a checked
  provider decided (`allow`, `deny` or `none`). (a) The item carries
  `"outcome":"allow"|"deny"|"none"`, the answer the host sent to `claude`
  (`none` only for a check). (b) No field; the kernel learns the outcome
  another way at stage E. Recommended: (a). Cost to undo: one field. Blocks
  only A2.
- **Q36** Answered (option 1) by the human, 2026-11-21, with the `ask-resolved`
  and `expired` rules as the source writes them (19.3 steps 4 and 5); built in
  stage A2. The host-item rules of 19.3 step 4 and 5 (source row: "4.5 host
  items", S8, S22). Undecided until then: the item `ask-resolved` and its `by` values
  (`answered`, `expired` for an ask the host denied at its `expires-at`,
  `cancelled` for a `control_cancel_request`); whether the host also closes a
  check with `ask-resolved {by: expired}` at its `expires-at` and writes
  nothing to stdin for it; and what goes on the stream in place of a `claude`
  line typed like a watane item (`ask`, `check`, `ask-resolved`, `initialized`,
  `wrapped`, `consent-pending`, `verdict`, `checking`): option 1, the item
  `{"type":"wrapped","line":"<the line as a JSON string>"}`, also for a line
  that is not UTF-8, not one JSON object, or has a duplicate top-level key; 2,
  leave it to A2's slice; 3, a source marker on host items (a wire change in
  both repositories). Recommended: option 1 with the `ask-resolved` and
  `expired` rules as the source writes them. Cost to undo: a few lines here
  and one adapter field in the kernel. Blocks only A2.

Raised by S95 itself (not one of the three above):

- **Q37** > 0.2.0: replaced by the timer commit rule (19.6; `spec/design/S434.md` 1.2, C3): a timer commits with the writes of the invoke that made them, and requests no longer ride with a chain (built in A3 for timers and A4 for requests). The question below stays as the record of the 0.1.0 rule that the code still runs. Requests ride with the chain, writes do not (19.6; source:
  agentic-harness TECHNICAL 7, "applied only after the whole call chain
  commits", and its "A call commits whole", which assume that a chain commits
  as one). The host commits each invoke on its own success (Q3), so a nested
  call P that succeeds keeps its writes when its caller C later fails or
  defers, but (19.6, built) loses its requests and stream effects. A mod whose
  state records that it made a request (an `answer` sent, a session started)
  can then hold a record of an effect that never happened, and on redelivery
  must not trust it. (a) Built: requests and stream effects ride up the chain
  and are dropped with any rolled-back call above them; writes stay per invoke
  (Q3). A mod reached through a call link makes each request again on
  redelivery, or keeps its record of a request in the caller's chain. Keeps the
  boundary: a rolled-back call's `claude-session` request never reaches
  `claude`. (b) Requests per invoke like events (9.1): P's requests stay with
  P's writes. Consistent per mod, but a deferred `items` call whose nested
  provider call succeeded sends that provider's `say` or `answer` to
  `claude`, and the redelivery sends it again. (c) Chain commit for writes too
  (the source's model): one transaction held to the end of the chain, which
  Q3 refused for its locks and deadlocks. Recommended: (a), because it keeps
  the boundary of 19.3 and 14; its cost falls on the agent layer: a mod
  reached through a call link (the kernel under a client's `say`, a provider
  under the kernel) counts a request as made only when its effect shows (an
  item, an `ended`, a fired timer), never from its own state, or a client
  that fails after the kernel's `say` succeeded leaves an input recorded and
  never sent. Cost to undo: (b) is one line in 6.6 step 4 and 19.6, and a
  weaker 14 row; (c) rewrites 6.6 and 7. Does not block A1, which builds (a).

Raised by S95's adversary step (none blocks A1):

- **Q38** The key of a workspace or account consent names no provider and no
  grant (19.7; source row: agentic-harness TECHNICAL 8, "Kept for (origin
  client, folder)" and "(origin client, account)"). The words say "through
  {provider}", but the consent is kept without it. So a consent Alice gave
  for Notes through the checked provider, which has no shell, is reused
  without a question by the unchecked provider, by any mod with
  `ClaudeCodeShell` that Notes calls, or by a tool mod that Notes' agents
  call, as long as its chain carries Notes as origin client. Options:
  (a) as built, (origin client, folder) and (origin client, account): one
  question per folder, whatever runs there. (b) Add `via`, the identity of
  the mod whose request waits: (origin client, via, folder) and (origin
  client, via, account); a new provider asks again. (c) Add the grant kind
  only, `ClaudeCode` or `ClaudeCodeShell` (a shell consent covers a no-shell
  start, not the reverse); a checked and an unchecked provider still share a
  consent. Recommended: (b). The words already name the provider, and it
  also stops a mod in the middle that holds its own grant. It costs one more
  question each time the kernel's profile changes provider. Cost to undo:
  (b) to (a) drops a field of `Consent` and of the `what` text
  (`workspace:<via>:<folder>`), and every consent already given stays valid,
  since it is a subset of (a); (a) to (b) later would void every consent given
  under (a). The source row changes in agentic-harness too. Blocks A3; A2
  starts only in scratch workspaces and needs no answer.
  **Answered (b) by the human (2026-11-24, factory/PLAN.md ae4b9b9)**, as S103's foreman
  had built it: the recommended option, the stronger one, and the one that keeps (a)
  open at no cost (every consent given under (b) stays valid under (a)). 19.7 states it.
- **Q39 (closed by S220, human 2026-11-30):** The Claude login and loopback under the shell grant (19.3, The
  run; source row: agentic-harness TECHNICAL 4.4, the environment, and 4.2,
  the shell grant). `CLAUDE_CODE_OAUTH_TOKEN` is in `claude`'s environment
  when the participant set it. If a sandboxed `Bash` child inherits it, an
  allowed word (`cat /proc/self/environ`, `printenv`) prints it to the
  consuming mod. `WebFetch` runs in `claude`'s own process, not in the Bash
  sandbox, so the rule "loopback denied" may not hold for it: it may reach
  watane's server on `127.0.0.1`, or a name that resolves to loopback. Neither can be
  shown on paper. Probe **V28**, named for the first A2 slice: (1) does a
  `Bash` child under the sandbox of 19.3 see `CLAUDE_CODE_OAUTH_TOKEN`, and
  can it read `/proc/<claude pid>/environ`; (2) does `WebFetch` reach
  `http://127.0.0.1:<port>/`, `http://[::1]:<port>/` and a name that
  resolves to `127.0.0.1`. Options: (a) as written, plus a deny of `Read`
  on `//proc/**` in `--settings=`, if V28 (1) shows only `/proc` reads. (b) Never
  pass `CLAUDE_CODE_OAUTH_TOKEN` to a start under the shell grant; `claude`
  then uses its own stored login, which the protected reads of 19.3 deny to
  its tools. (c) Drop `WebFetch` from the shell grant (or deny it on
  `localhost`, `127.0.0.1` and `[::1]` in `--settings=`) until V28 (2) shows that
  it honours the sandbox's network rules. Recommended: (b) and (c) until V28
  is recorded, then reopen. Cost to undo: (b) is one line of the
  environment rule; (c) is one row of the grants table. Blocks the shell
  grant in A2; the `ClaudeCode` grant does not wait. The human chose (b): the
  host omits `CLAUDE_CODE_OAUTH_TOKEN` from a shell start, including its version
  probe. Network allowlisted names that resolve to local addresses are the
  participant's responsibility (V27); no host egress component is added.
- **Q40** Privacy of scratch and run folders between sessions (19.3,
  Folders; source row: agentic-harness TECHNICAL 4.6, "scratch folders per
  session", and the run folder of the same section). Every session's scratch workspace is
  under `<home>/scratch/` and every run folder under `<home>/runs/`. A deny
  rule cannot carve out the session's own folder, because in Claude Code a deny wins over
  an allow. So a `Glob` with a `path`, or a `ls` under the shell grant, can
  list and read another client's scratch work. The "allow outside the
  workspaces" refusal of 19.3 (Protected reads) covers only asks: not a
  read that `claude` makes without asking, nor the sandbox. Options: (a) a
  per-session parent outside the shared tree (for example
  `<home>/scratch/<random>/<random>/`, with the parent made 0711 so it cannot be
  listed). That hides the names, not the files. (b) Deny the whole of
  `scratch/` and `runs/` and run each session with its scratch folder
  outside the watane home (an OS temporary folder, created 0700 for that
  session); the run folder too. (c) Accept it, and add it to Not protected
  (spec §6). Recommended: (b), which keeps a deny rule simple. It is decided
  with the first A2 slice's scratch design (19.3, Folders). Cost to undo:
  the paths of 3.1 and 19.3, and the open-time cleanup of 3.1 step 3. Blocks
  A2's scratch slice. S448 review r1 records the remaining privacy limit:
  `<home>/scratch` and `<home>/runs` are 0755;
  their per-session folders are 0700, which does not isolate processes running
  as the same OS user. The Read deny list includes neither parent directory;
  Claude may still list or read another session's folder.
- **Q41** Symlinks and the protected paths (19.3, Protected reads; source
  row: agentic-harness TECHNICAL 4.3). A cloned repository, or `ln -s` under
  the shell grant, can plant `F/k -> ~/.ssh/id_rsa` inside a workspace;
  `claude`'s `Read` of `F/k` is inside the workspace and asks nothing.
  Whether `claude` matches deny rules against the resolved target, or the
  path as given, is not probed; nor is the case where the home is reached
  through a symlink (macOS `/tmp`, `/var`). Options: (a) probe V29 in the
  first A2 slice and write each deny rule in both spellings if `claude`
  matches the path as given; (b) accept it under Not protected (spec §6).
  Recommended: (a). Cost to undo: deny lines only. Blocks A2.
  S100 (2026-11-22): the third rule of 19.3 (an `allow` to an ask of a file tool) resolves
  symlinks itself, also in a path that does not exist yet under a linked folder and in the
  working folder's own path, and refuses a link that cannot be followed; a path with `..`
  must stay inside both as the kernel reads it (from the link's target) and as Node's
  `path.resolve` reads it (the name before `..` dropped); so an ask for `F/k` is refused
  whatever `claude` matches. What stays open: a `Read` that `claude` makes without asking
  (an `allow` rule such as `Read(**)`) and the sandbox are held only by the deny rules,
  which is probe V29 (the two spellings); and a `Grep` or `Glob` of a folder inside, whose
  tree holds a link out, is allowed: whether `claude`'s search follows links is not
  probed (validator of S100).
  S100-fix1 closes the adversary's lookalike paths: the rule refuses a path with white space at an
  end or not in NFC, a `Glob` or `Grep` pattern with `{`, `}`, `,` or white space, and an
  `Edit`, `Write` or `NotebookEdit` into the run folder (19.3, "Read as `claude` reads it").
  Still open after S100's second adversary pass (for V29 or A3): a `Glob` pattern with `\`, `[`
  or `]` (`\.\./x`, `[/]etc/*`) passes the rule; whether Claude Code's glob engine reads such a
  pattern as leaving its base is not probed (refusing those characters is the fail-closed
  choice). On a case-insensitive file system, the run-folder write check compares bytes, so a
  workspace that holds the run folder could reach it by another case (picked folders refuse the
  watane home and its ancestors, so not reachable before A3). A picked folder whose canonical
  name is NFD (macOS) refuses every read in it (fail-closed; a usability gap for A3). Brace
  globs such as `**/*.{ts,tsx}` cannot be allowed.
- **Q42 (closed by S220, human 2026-11-30):** Login files the closed deny list misses (19.3, Protected reads;
  HOST-F-74). Under the shell grant, a sandboxed runner word can read
  `~/.npmrc`, `~/.cargo/credentials.toml`, `~/.config/gcloud/**`, shell
  history and browser profiles: a deny cannot carve the workspaces out of
  `~`, because a deny wins over an allow (as Q40). Options: (a) deny the
  whole home and keep workspaces and scratch outside it (refuses picked
  folders under `~`, which most are); (b) keep the closed list and add the
  rest to Not protected for the shell grant, with HOST-F-74 narrowed to the
  listed files; (c) a longer closed list. Recommended: (b) with (c), since
  the shell grant's words already say "Not checked by watane". Cost to undo:
  the list and one FUNCTIONAL line. The human chose a read allowlist instead:
  shell starts set `permissions.blockReadsOutsideWorkingDirectories: true`.
  Claude denies its file tools outside the working folders, and its sandbox
  denies shell reads under the roots that hold user files (`/Users`, `/home`,
  `/root`, `/Volumes`, `/mnt`, `/media`, `/run/media`, `/srv`), while re-opening
  the working folder, `--add-dir` workspaces, the session temp folder, and
  system and toolchain paths. The host writes no broad `denyRead` of its own:
  it breaks sandboxed command stdout on macOS (S220 CI probe).
  A shell launch refuses a picked workspace path containing `*`, `?`, `[` or
  `]`, because Claude does not re-open a project path with a glob character
  under its read block. A watane home path containing a glob character is an
  accepted limit: its scratch workspace can have such a path and fails closed.
  The host narrowly denies global git configuration, Claude's login file,
  shell snapshots, `~/.claude/session-env` and `~/.claude/plugins/data`, which
  Claude otherwise re-opens. Other re-opened `~/.claude` folders, including
  `skills`, `rules`, `agents` and `commands`, are an accepted limit: a
  participant hook or plugin may put a secret there.
- **Q43** `say` content shape and normalisation (19.3, the `/` rule;
  source row: agentic-harness TECHNICAL 4.5). `say` takes a string, so "the
  first text block" is the whole string; if the host ever passes content
  blocks, a leading empty block before `/skill` escapes the rule. Whether
  `claude` applies NFKC before its `/` check is not probed. Options: (a)
  the rule applies to the first non-empty text block after the trim of
  19.3, and probe V30 checks NFKC lookalikes; (b) keep `say` a plain
  string forever. Recommended: (a). Blocks A2. S448 review r1 chooses a
  fail-closed check: after the whitespace/invisible prefix is skipped, a
  `say` is refused if the first character's NFKC form starts with `/`.
  ASCII `/` and fullwidth `／` (also after U+200B) are refused; division
  slash `∕` and fraction slash `⁄` are accepted by this check because
  their NFKC forms do not begin with `/`. Real Claude's interpretation of
  those accepted characters has not been probed.

S448 fake-backed probe record (2026-12-10): the host checks the session's
chosen workspace and owns its scratch/run folder setup (Q40; the fake launch
and scratch ownership tests), resolves a file tool's requested path through
symlinks before allowing an ask (Q41; `claude::paths` tests), and rejects a
`say` line whose first significant character is `/` (Q43; `claude::control`
and fake session tests). These host-owned checks passed. They do not establish
whether real Claude can list another session's scratch or run folder, how its
deny rules and searches treat symlinks, or whether it normalises a lookalike
slash before interpreting a command. Q41 and the real-Claude behavior remain
unprobed; the host's Q43 refusal does not depend on Claude's normalization.

Decided by S95's user-sim step (a foreman writing A1's briefs from these
documents alone found each unwritten; each is inside the host and cheap to
undo, and none changes a WIT signature):

- **Q44** (decided) Who may act on a stream, and the sides that lack an
  export (19.2, Consumer of a mod stream, Acting side, Producer signals;
  19.6). A mod stream's consumer comes only from a call link, a top-level
  `Host::call` or the mod's own page, as agentic-harness TECHNICAL 3 says;
  an event delivery, a collect answer or an item call cannot make the emitter,
  collector or producer a consumer (`not-yours`), so a subscriber cannot fill
  the emitter's 32 streams. A consumer mod must export `stream-sink`
  (`open` and `hand-off` fail `not-yours`); a producer without
  `stream-producer` gets no signals; a mod without `timer-sink` gets no
  firing and its due row is deleted. `close` and `cancel`, which return
  nothing, ignore a wrong side or an unknown id. `ready` follows a `full`
  push only, and after a budget's `full` waits for that budget's room too.
  Cost to undo: a row each.
- **Q45** (decided) How the A1 tests reach a host stream source, a consumer
  that never takes, a clock and the writer's numbers: the feature
  `test-streams` (19.9), and the fixtures `latch` and
  `relay` of 13.1 (a `trap-once` mode needs a memory that survives a
  rolled-back call, which only a nested call's committed write gives, Q3).
  Deliveries and timer firings run on host workers started by `Host::open`
  (19.2, Driver). Cost to undo: test code only.
- **Q46** (decided by the foreman in S96-fix1, for the product owner to
  confirm) Which grant a mod stream depends on (19.2, Ends: "lost grant").
  The consumer's `Call` grant of the link through which `open` ran: when it is
  revoked, withdrawn or unbound, or its provider changes, the stream ends
  `gone` for both sides. A top-level `Host::call` of a mod has no link, so
  its streams depend on none; a page or a host stream depends on none until
  A2. Cost to undo: a field of the stream.

Raised by S96's adversary (fifth pass) and resolved in S126.

- **Q47** (4.4) The wait for the mod's call lock delayed every install and could
  continue indefinitely while new calls acquired the lock. The removal now interrupts that mod's calls before waiting for its lock and takes the global removes gate only after the lock is free (6.3).
- **Q48** (3.1, 19.6) A crash between the catalog save and the timer rewrite
  left timer rows for the removed identity. Startup now compares timer owners
  and origins with the committed catalog before arming them.


Raised by S99's adversary (open; none blocks S99, which runs only in scratch
workspaces; each blocks A3's picked folders):

- **Q49** (decided (a) by S103's foreman, 19.3 Protected paths) The protected paths of 19.3 are relative rules, so Claude
  Code anchors them at the working folder only: an `--add-dir` workspace gets
  none, and `.git/**`, `.claude/**`, `.agents/**`, `.codex/**`, `.husky/**`
  match only at the top (`sub/.git/hooks/x` can be written). Harmless in a
  scratch workspace (`--restricted` loads nothing from it). Options: (a) one
  rule set per workspace root, as absolute `//<root>/...` rules, and `**/`
  forms for the folder patterns; (b) keep, and add nested folders to Not
  protected. Recommended: (a). Cost to undo: deny lines only.
- **Q50** (decided (a) by S103's foreman, 19.3 Folders) `session {resume | fork}` accepts any uuid; privacy rests on
  Claude Code keeping transcripts per working folder. Two origin clients that
  hold the same picked folder could resume each other's sessions. Options:
  (a) the host keeps the session ids each origin client started (a table like
  `scratch`) and refuses others `bad-launch {field: "session"}`; (b) accept it
  with the folder consent's words. Recommended: (a). Cost to undo: one table
  and one check.
- **Q51** (open) The protected reads name each root by its canonical spelling
  only; if `HOME` or the watane home is reached through a symlink, the
  spelled path is not denied. Safe only if Claude Code matches the resolved
  path (its rule matcher has an `asSpelledOnly` option, which suggests it
  matches both). Folded into probe V29 (Q41). Cost to undo: deny lines only.
## 19. The agent layer (step 11)

W38 (spec §7): a layer of mods runs on the host. The kernel `mods:agent` and
the two providers `mods:claude-code` live in the repository agentic-harness,
not here. The host gives them the interfaces below; pkg 5.1 gives the two
grants, app 19 the accounts and consents, dev 18 the fakes. Rules are ported
from agentic-harness `design/TECHNICAL.md` and cited "(agentic-harness
TECHNICAL n)". The human's answers there are cited `(N<n>, the human,
2026-11-20)`. The host is built in stages A1 to A5 (15). Three rules were
not decided in S95; the human answered them on 2026-11-21 (section 18, Q34 to
Q36) and 19.1 and 19.3 state the rules. S95's adversary step adds Q38 to Q43
(A2 and A3), still open. Text that depends on one says so. Q37 names where the request rule of 19.6 parts from the
source's, because the host commits each invoke on its own (Q3).

> 0.2.0: built in A3 (timers, state) and A4 (the rest of this section); until then the code runs the 0.1.0 text below.

**0.2.0 in this section** (S434 1; C3 to C5, C9). The agent surface moves to the
component model's own forms. Host streams (19.2) and `https-stream` (19.4) go,
with the chain rule, "durable first" and the effect log (19.6). Sessions and
toolsets are host resources, with the owner checks of today (19.1). A granted
host is reached with `wasi:http@0.3`, an account with `accounts.send` (19.4).
Outside effects happen when a call makes them, as in any program. The
consents, the origin client rules, the grants and the claude launcher limits
(19.3, 19.5, 19.7) stay. What the spec says here is the target; each marker
says which part builds it.

**Terms.** *Producer* and *consumer* of a stream (19.2). A *host stream* has
the host as producer (`claude-code.start`, `https-stream.start`,
`agent-tools.call`); a *mod stream* is opened by a mod with `streams.open`.
The *origin client* is the mod whose authority a chain carries: for a page
call, the mod of the page; for an agent call (a job of 19.5 or a `tools/call` on `/mcp/agent`), the handle's origin client with the install generation it had when the handle opened, never the tool's mod (review r1 of S103, F1.1),
and only for work that ends with the call (19.5, Borrowed authority); for an item call, a job call or a timer call, the origin client of the
call that opened the stream, job or timer; for an event delivery (9.2), and
for a collect answer (9.4) and every call nested in it, the subscriber
itself, never the emitter or the collector: the participant, not the
emitter, chooses the subscribers (F-RUN-6), so authority does not travel
along a subscription (S61). The host carries it with the chain, by the
mod's identity (pkg 4.1), not its local name. A *request* is a function with
an outside effect (19.6).

**The origin client must still be there.** At apply (19.6), and at each
firing of a timer, the host checks that the origin client is installed and
enabled with the identity it carried and the install generation it had (19.6,
At apply); a timer row stores the identity only (7), and its firing checks that. Else a request ends its stream `gone`,
and a timer fires with its own mod as origin client. The host checks when a
call starts, after the mod's call lock is taken, not before the wait: a call of
the host's own (an `ended` or `ready`, an item call, a firing) whose origin
client is gone runs with the called mod's own identity as origin client. An
identity alone does
not tell two installs apart (a local mod's is `local/<slug>`), so `remove`
rewrites the timers that carry the removed mod to their own mod (4.4), and a
later install with the same identity finds no timer that carries it. Each
request records the origin client of the call that made it, at that call:
inside a collect (9.4) that is the subscriber, and the collector's own later
requests keep the collector's origin client. Disabling or removing a
mod ends every stream and closes every handle whose origin client it is
(`gone`), whoever the producer and consumer are (S62).

### 19.1 Interfaces

All are `watane:host/<name>@0.1.0` in `wit/host.wit`, added to the package of
6.4 (the package version stays `0.1.0`, as for `manage`).

> 0.2.0: the WIT of the agent interfaces and the async `identity-sign.sign` are at the end of this section (A4); the async `timer-sink.fired`, `state.commit` and explicit refusal errors are A3.

**S460 provider reader streams.** The additive `watane:host/reader-stream@0.2.0`
interface has no grant. Its WIT in `host/wit/v0.2.0/host.wit` is:

```wit
interface reader-stream {
  use refusal.{code};
  variant error { bad-key, unknown, not-page, too-large, timed-out,
                  reader-gone, replaced, refused(code) }
  enum end { reader-gone, replaced }
  record attachment { reader: u64, body: stream<list<u8>> }
  open: func(key: string) -> result<_, error>;
  attach: func(key: string) -> result<attachment, error>;
  write: async func(key: string, reader: u64, bytes: list<u8>, timeout-ms: u32) -> result<_, error>;
  reader-ended: async func(key: string, reader: u64) -> result<end, error>;
  close: func(key: string) -> result<_, error>;
}
```

A key is 1 to 128 ASCII bytes from letters, digits, `.`, `_`, `/` and `-`.
`open` is idempotent and each installed mod may have 32 channels; a 33rd
returns `too-large`. The host scopes a key to the executing mod, not an
identity in a call argument. `attach` requires that mod's live authenticated
page connection. Each attach takes the next generation for that owner;
closing or reopening a channel does not reset its count. A second attach
ends the first with `replaced`. The page adapter marks a reader present only
after it accepts the returned `attachment` (6.6 step 9).

A write item is at most 64 KiB. Each reader holds at most one queued item
and one waiting writer; any further write waiting for room returns
`timed-out` immediately. `timeout-ms` is wall-clock milliseconds for the
wait for room; zero makes one nonblocking attempt. The host imposes no
session time limit. `reader-ended` waits on a notification, with no polling,
and resolves to `reader-gone` or `replaced`. Closing the page connection,
dropping the stream, closing the channel, disabling, removing or updating
the mod ends the reader. Replacement, close and end clear a reader's queued
item even if the mod keeps its old stream handle. All readers of one mod
together hold at most 32 queued and 32 waiting write items, or 4 MiB.
`spec/design/S460.md` records why this host-owned channel was added.

The 0.2.0 WIT in `host/wit/v0.2.0/host.wit` adds a type-only `refusal`
interface. Its closed code covers every current `CallCode` and each `Limit`
name, so a host-owned import can return the same refusal the host sends to
its task's caller (6.7):

```wit
interface refusal {
  enum code {
    bad-request, no-mod, no-function, disabled, not-granted, conflict,
    cancelled, trap, internal,
    limit-memory, limit-handles, limit-inbound, limit-depth,
    limit-state-size, limit-state-quota, limit-call-buffer, limit-tool-calls,
  }
}
interface state {
  use refusal.{code};
  variant state-error { conflict, refused(code) }
  get: func(key: string) -> result<option<list<u8>>, state-error>;
  put: func(key: string, value: list<u8>) -> result<_, state-error>;
  delete: func(key: string) -> result<_, state-error>;
  commit: func() -> result<_, state-error>;
}
interface caller {
  use refusal.{code};
  who: func() -> result<string, code>;
  identity: func() -> result<string, code>;
  connection: func() -> result<option<string>, code>;
  request-scope: func() -> result<option<string>, code>;
  cancelled: func() -> bool;
  on-cancel: async func();
}
```

`timers.after` keeps its domain cases and adds `refused(code)`;
`timers.cancel` and `firing-origin` return `result<_, code>` and
`result<option<string>, code>`. `env` and `host-info` reads, and `manage.mods`
and `manage.request`, return `result<T, code>`. Existing error variants of
`followed-keys`, `followed-read`, `picked-folder` and `identity-sign` gain a
case with `code`; `identity-sign` calls it `host-refused` to keep its existing
`refused` case. `manage` wraps its existing `failure` in `manage-error` beside
`refused(code)`. The full signatures stay in the 0.2.0 WIT; the 0.1.0 WIT is
unchanged.

```wit
interface streams {                                  // no grant
  type stream-id = string;                           // 128 random bits as 32 hex chars
  record item { seq: u64, body: list<u8> }
  enum sink-outcome { taken, defer }
  record version-need { found: string, need: string }
  /// How a stream ended. A producer's `close` may pass only `closed`, `replaced`, `lagging`
  /// (the kernel's full owner stream, agentic-harness TECHNICAL 9.4) or `failed`; any other
  /// case ends the stream `failed("<case> is the host's outcome")`.
  variant outcome {
    closed, cancelled, lagging, replaced, consumer-failed, idle-timeout,
    gone,                       // disable, removal or update of either side, lost grant or consent, closed page connection, app quit
    mismatch(string),           // claude disagreed with the launch: the field (19.3)
    no-binary, version(version-need),
    consent-refused(string),    // what (19.7)
    no-app, no-account,         // 19.4
    failed(string),
  }
  enum stream-error { not-yours, unknown-stream, full, too-large }
  open: func() -> result<stream-id, stream-error>;
  push: func(s: stream-id, item: list<u8>) -> result<_, stream-error>;
  close: func(s: stream-id, outcome: outcome);
  cancel: func(s: stream-id);
  hand-off: func(s: stream-id) -> result<_, stream-error>;
  /// Consumer only: lets a deferred stream go on (19.2).
  resume: func(s: stream-id) -> result<_, stream-error>;
}

interface claude-types {                             // types only, no grant
  record bad-launch { field: string, reason: string }
  variant decision { allow(option<string>), deny(string), none }
  /// `none` only for a check (19.3). `allow(some(json))`: a changed input.
  variant start-error {
    bad-launch(bad-launch), destination, forbidden-header(string), too-large, full,
    not-owner, not-direct,   // the providers' (agentic-harness TECHNICAL 2.2, 10)
  }
  variant session-error {
    not-yours, unknown-stream, slash-command, unknown-ask, not-allowed-here,
    not-owner, not-direct,
  }
}
interface claude-code {                              // grant: ClaudeCode
  use claude-types.{start-error};  use streams.{stream-id};
  start: func(launch: string) -> result<stream-id, start-error>;
}
interface claude-code-shell {                        // grant: ClaudeCodeShell
  use claude-types.{start-error};  use streams.{stream-id};
  start: func(launch: string) -> result<stream-id, start-error>;
}
interface claude-session {                           // no grant; the caller is the stream's consumer
  use claude-types.{decision, session-error};  use streams.{stream-id};
  say: func(s: stream-id, content: string) -> result<_, session-error>;
  answer: func(s: stream-id, ask: string, d: decision) -> result<_, session-error>;
  interrupt: func(s: stream-id) -> result<_, session-error>;
  compact: func(s: stream-id) -> result<_, session-error>;
}
interface https-stream {                             // no grant; reaches only the hosts of the mod's Http grants
  use claude-types.{start-error};  use streams.{stream-id};
  start: func(request: string) -> result<stream-id, start-error>;
}
interface agent-tools {                              // no grant; a toolset needs consent (19.7)
  use streams.{stream-id};
  record tool { name: string, description: string, input-schema: string, parallel: bool, idempotent: bool }
  variant tools-error { not-granted, unknown-handle, unknown-tool, consent-pending(string), consent-refused(string) }
  open: func(toolsets: list<string>) -> result<string, tools-error>;
  describe: func(handle: string) -> result<list<tool>, tools-error>;
  call: func(handle: string, key: string, tool: string, args: string) -> result<stream-id, tools-error>;
  close: func(handle: string);
}
interface timers {                                   // no grant
  enum timer-error { too-many, bad-id, bad-delay }
  after: func(id: string, delay-ms: u64) -> result<_, timer-error>;
  cancel: func(id: string);
  firing-origin: func() -> option<string>;
}
interface agent-access {                            // only mods:agent (pkg 4.5)
  use streams.{stream-id};
  enum access-error { not-page, no-mod, too-large, too-many }
  variant question { manage, allow(tuple<string, string, string>), store(tuple<string, string>), remove(string) }
  ask: func(q: question) -> result<stream-id, access-error>;
}

// host-only exports: a mod exports them to receive; no page, tool or mod can call them
interface stream-sink {
  use streams.{item, sink-outcome, outcome};
  items: func(s: string, items: list<item>) -> sink-outcome;
  ended: func(s: string, outcome: outcome);
}
interface stream-producer {
  use streams.{outcome};
  ready: func(s: string);
  ended: func(s: string, outcome: outcome);
}
interface timer-sink { fired: func(id: string); }

// the existing interface caller (6.4) gains:
//   identity: func() -> string;
//   connection: func() -> option<string>;
```

`caller.identity()` is a pure read, no grant. It returns the identity of the
caller of the current call, compared exactly by mods:

`caller.connection()` is also a pure read. It returns the host-owned id of
the page channel that made the call only for a caller `page` (8.4); otherwise
it returns `none`.

| Caller | Value |
|---|---|
| a mod | its identity (pkg 4.1): `<publisher key>/<slug>`, or `local/<slug>` for a local mod |
| a page | `page` |
| an agent | `agent:<handle-name>` (19.5) |
| the host (an item call of a host stream, a fired timer) | `host` |

`who()` is unchanged for mods, pages and agents and returns `host` for the
host. A rename of a local name changes `who()` and never `identity()`. `Caller`
(2.3) gets no variant: the host's own calls use a crate-private caller.

**`host-info`** (Q34, answered by the human, 2026-11-21; built in stage A2,
S99). Restart detection is not a function of `caller` (nothing is added to it);
it is a new interface, no grant:

```wit
interface host-info { generation: func() -> u64; }
```

`generation()` is a pure read, no grant, not a request. The host raises it by
one at each `Host::open` and keeps it durably in host state (the `host` table
of 7, key `generation`; the first open of a home gives 1), so it never repeats
for one home, also after a crash. It is the same for every call, of every mod,
until the next open, so a mod that stored the number can tell a restart. The harness fake (2.6) returns 1. `host-info` is in `wit/host.wit` since stage A2 (S99).

Linking (rows of 6.4):

| Import | Linked to |
|---|---|
| `streams`, `claude-session`, `agent-tools`, `timers` | the functions of 19.2, 19.3, 19.5, 19.6 at every call; no grant to check |
| `host-info` (stage A2) | `generation()` of this section at every call; no grant to check |
| `claude-types` | types only |
| `claude-code`, `claude-code-shell` | each function first checks `Grant::ClaudeCode` / `Grant::ClaudeCodeShell` granted in the current catalog, else the call traps `not_granted` ("<local> has no grant for watane:host/claude-code"): the stub of W9 |
| `https-stream` | 19.4; the hosts are those of the mod's granted `Http` grants (19.4) |
| `followed-read` | `get` checks `FollowedRead` and the current eligible explicit base, then the address and path rules (6.14) |
| `env` | `get` and `names` check the live Env prefix and protected-name registry; preview reads fixture only (6.15) |
| `followed-keys` | `list` checks `Grant::FollowedKeys` before and after the source snapshot; home app, preview fixture or Harness fake (6.11) |
| exports `stream-sink`, `stream-producer`, `timer-sink` | allowed export names (5.3); never a call: `no_function` on `/call` and in tools (6.6 step 2); only the host invokes them, as top-level calls with caller `host` (or the producer, 19.2) |

A grant revoked or a mod disabled stops the next host import of a running chain
(Q24) and ends the streams that depended on it (19.2, Ends).

**Harness** (2.6). The new imports are fakes: `streams.open` returns `s1`,
`s2`, ... in call order (one count for the host). So do the starts
`claude-code.start` and `https-stream.start`, which record requests with their
`launch` or `request` text. `identity` returns `local/<slug>` of the caller or
`page`, and `host-info.generation` returns 1.
`timers.firing-origin` returns `none`. A `Fakes` entry under
`watane:host/timers` overrides it. Previews (19.9, `watane --preview`) use the real host and need no
fake. The remaining functions return ok, except that an unfaked
`agent-access.ask` traps with `no fake for watane:host/agent-access.ask`
(as `src/agent/mod.rs` does). Each request (19.6) of a succeeded
call is recorded in `Outcome.requests` as `RequestRecord { function, args }`
in call order; a failed call records none. A `Fakes` entry under
`watane:host/<interface>` overrides a result.
When a Harness supplies a `firing-origin` fake, its 0.2 timer writes commit
with the task and its scheduler fires them, so a durable workflow can advance.
Without that fake, a durable workflow's `wf:` or `wc:` timer traps promptly with
`Harness workflow requires a watane:host/timers firing-origin fake`.
Other timer effects are recorded as requests. With the fake, a pending top-level
workflow `start` future is returned as `{"future":null}`; tests can inspect
`status` and restart the home while the run remains pending. A ready future
contains the typed `{"future":{"ok":[...]}}` or failure result.

**0.2.0 interfaces** (6.4, S434 1.3). All are `watane:host/<name>@0.2.0`, in
`watane:host@0.2.0`. The WIT below is the target; the types of `wasi:http@0.3`
come from its package. `spec/design/S434.md` 1.3 fixes the functions, records and
resources; the cases of `progress`, `end`, `start-error`, `session-error`,
`accounts.error`, `tools-error` and `access-error` are derived here from 0.1.0's
and are A4's to confirm.

> 0.2.0: built in A4, except `state` and `timer-sink` (A3); until then the code has the WIT above.

```wit
interface claude-types {                       // types only, no grant
  use refusal.{code};
  record bad-launch { field: string, reason: string }
  record version-need { found: string, need: string }
  variant decision { allow(option<string>), deny(string), none }
  variant progress { consent-pending(string) }          // at most once, 19.7
  /// How a session's events ended; the cases of 19.2's `outcome` that still exist.
  variant end { closed, cancelled, gone, mismatch(string), no-binary,
                version(version-need), consent-refused(string), failed(string) }
  variant start-error {
    bad-launch(bad-launch), destination, forbidden-header(string), too-large,
    not-owner, not-direct, gone,                         // `gone`: the cancellation error (6.6 step 7)
    mismatch(string), no-binary, version(version-need), consent-refused(string), failed(string), refused(code),
  }
  variant session-error { not-yours, slash-command, unknown-ask, not-allowed-here,
                          not-owner, not-direct, cancelled, refused(code) }
}
interface claude-session {                     // no grant; the owner is the calling instance
  use claude-types.{decision, session-error, end};
  resource session {
    events: func() -> result<tuple<stream<list<u8>>, future<result<_, end>>>, session-error>;
    say: async func(content: string) -> result<_, session-error>;
    answer: async func(ask: string, d: decision) -> result<_, session-error>;
    interrupt: async func() -> result<_, session-error>;
    compact: async func() -> result<_, session-error>;
  }
}
interface claude-code {                        // grant: ClaudeCode
  use claude-types.{start-error, progress};  use claude-session.{session};
  record starting { progress: stream<progress>, session: future<result<session, start-error>> }
  start: func(launch: string) -> result<starting, start-error>;
}
interface claude-code-shell { /* the same, grant: ClaudeCodeShell */ }
interface accounts {                           // one Http grant per [http] host (pkg 4.5); the account's own rules (19.4) apply too
  use claude-types.{progress};
  use wasi:http/types@0.3.0.{request, response, error-code};
  variant error { destination, forbidden-header(string), too-large, no-app, no-account,
                  consent-refused(string), gone, failed(string), http(error-code), refused(code) }
  record sending { progress: stream<progress>, response: future<result<response, error>> }
  send: func(account: string, request: request) -> result<sending, error>;
}
interface agent-tools {                        // no grant; a toolset needs consent (19.7)
  use refusal.{code};
  use claude-types.{progress};
  record tool { name: string, description: string, input-schema: string, parallel: bool, idempotent: bool }
  variant tools-error { not-granted, unknown-tool, not-yours, consent-refused(string), cancelled, refused(code) }
  resource toolset {
    describe: func() -> result<list<tool>, tools-error>;
    call: async func(key: string, tool: string, args: string) -> result<string, tools-error>;
  }
  record opening { progress: stream<progress>, toolset: future<result<toolset, tools-error>> }
  open: func(toolsets: list<string>) -> result<opening, tools-error>;
}
interface agent-access {                       // only mods:agent (pkg 4.5)
  use refusal.{code};
  variant access-error { not-page, no-mod, too-large, too-many, cancelled, refused(code) }
  variant question { manage, allow(tuple<string, string, string>), store(tuple<string, string>), remove(string) }
  ask: async func(q: question) -> result<stream<list<u8>>, access-error>;   // the `manage` lease lasts as long as the stream
}
interface state { /* get, put, delete as 6.4 */  use refusal.{code};
                  variant state-error { conflict, refused(code) }
                  commit: func() -> result<_, state-error>; }               // A3, 7
interface timer-sink { fired: async func(id: string); }                    // A3
interface caller { /* who, identity, connection, request-scope as 0.1.0 */   // A3, 6.6 step 7
  self-identity: func() -> result<string, code>; // A6, executing mod, not caller or origin
  cancelled: func() -> bool;               // a pure read: the current call's signal is set
  on-cancel: async func();                 // resolves when it is set; never fails
}
// identity-sign.sign (6.12) is `async func`; A4
```

`timers` (19.6), `host-info`, the rest of `caller` and the `claude-types` types not
shown are as in 0.1.0. A task that honours its call's cancellation (6.6 step 7) checks
`caller.cancelled()` between steps, or races its work with `caller.on-cancel()`, and ends
its turn. The owner checks of today are kept for the host's own resources:

- A **`session`** records its owner mod and origin client. Each method checks that the
  calling instance belongs to the owner, else `not-yours`. It moves once, as the
  hand-off of 19.2 does today: from its owner to the caller of the current call, which
  must be a mod (`not-direct` otherwise). A provider returns its `session` to the
  kernel this way. `events` returns its pair at most once for a session; a second call
  fails `not-yours` as its WIT error value (6.7, rule 1); this is why `events` returns a
  `result`, which `spec/design/S434.md` 1.3 does not show. A session whose `events` was
  taken does not move (`not-direct`).
  A second or otherwise refused hand-off may occur after the callee has
  returned and committed its own writes. The hand-off refusal does not roll
  those callee writes back (S448 review r1, accepted risk 1).
- A **`toolset`** belongs to the origin client and the mod that opened it, and never
  moves. Pkg and the host refuse a linked function whose arguments or results
  contain it at admission (pkg 4.7, 19.5).
- A direct result that would carry a `session` or `toolset` forbidden by these
  rules refuses the callee's task before its commit (6.7, 6.6 step 3). A linked
  result's hand-off is checked in the caller's import after the callee returns;
  a refused second hand-off leaves the callee's committed writes in place.

When a poisoned async store is dropped or its actor stops, the actor closes v2
sessions and toolsets still owned by its mod identity. During an update, the
old actor's teardown can run after the new actor has started a 0.2.0 session
of that same identity and end that new session. This availability race gains
no authority and is accepted (S449 review r2, R2.2). Install already ends
that mod's hub entries on update (S448 review r3, accepted limit).

Host resources cross only in the session shape below. A resource a mod defines
crosses as a dynamic stand-in under 6.6 steps 4 to 6. `progress` carries `consent-pending(what)` at most once
while a consent waits (19.7). Checks that need nothing outside (`bad-launch`, a
forbidden header) are the immediate `result` of the start, as today.
The host and pkg refuse a linked function with a host resource at any shape
other than a provider's top-level `result<session,E>` with an owned `session`
in Ok and no host resource in E. They refuse wrapped results and all resource
parameters before the function runs. A dropped pending `session` future or
starting progress stream closes its session and Claude process.

### 19.2 Streams (H1)

> 0.1.0, removed in A4 (S434 1.1): host streams, `streams`, `stream-sink` and `stream-producer` go. The component model's `stream<T>` and `future<T>` replace them: a handle cannot be guessed and only its holder can use it (so no stream ids and no `not-yours` for streams); a stream is unbuffered, so a reader that does not read is the backpressure (so no batches, no deferral, no `resume`, no in-flight limit, no byte budgets, no lag clock); a consumer that traps drops its end and the producer's write returns `Dropped` (so no `consumer-failed`). A producer numbers its own items when a consumer replays; the page adapter numbers its messages (6.6 step 9). The hand-off becomes the `session` move (19.1). The `gone` end becomes the fences (6.6 step 6). The table below is the 0.1.0 behaviour that the code still runs.

A stream carries numbered items from a producer to one consumer, in order.
(agentic-harness TECHNICAL 3.)

| Rule | Value |
|---|---|
| Consumer of a host stream | the mod whose request opened it |
| Consumer of a mod stream | the caller of the call in which `open` ran, only when that call came through a call link of the caller (a nested call, 6.6), was a top-level `Host::call` with `Caller::Mod`, or came from the mod's own page: a mod, or a page connection when the caller is `page` and the host bound that call to its `/channel` (8.4). Any other caller (an agent, the host, a page call without a live connection) and a call that came by no call link (an event delivery, 9.2, or a collect answer, 9.4, where the caller is the emitter or collector; an item call, whose caller is the producer): `not-yours` (agentic-harness TECHNICAL 3: "only during a call through a call link from a mod or its own page"). A mod consumer must export `stream-sink`; else `open` fails `not-yours` |
| Acting side | `push` and `close` act for the mod whose instance calls them (the producer). `cancel`, `resume` and `hand-off` act for the consumer: a mod consumer when its own instance calls them; a page consumer when its mod's instance calls them in a chain whose caller is `page` and whose page connection (8.2) is that connection. `close` and `cancel` return nothing: a wrong side, an unknown or an ended id does nothing, as `timers.cancel` with an unknown id (19.6) |
| Page consumer | one `/channel` connection, named by the host-owned connection id of that socket (8.4, 8.5) |
| `push`, `close` | producer only; `cancel` consumer only; `hand-off` the consumer of a host stream (a mod stream cannot be handed off: `not-yours`), once, to the caller of the current call, which must be a mod (`mod:<local>`) that exports `stream-sink`: a caller `host`, `page` or `agent:<handle-name>`, or a mod without `stream-sink`, is `not-yours`, and the stream stays with its consumer; items queued and not yet taken go with it, numbering goes on |
| Wrong caller, unknown or ended id | `not-yours`, `unknown-stream` |
| Id | 128 random bits, never reused |
| Sequence | each item numbered from 1 per stream |
| Batch | every waiting item, up to 256 items or 1 MiB but always at least one item, one `stream-sink.items` call |
| Delivery | one call to a consumer mod at a time, in FIFO order of its queued batches; each `items` or `ended` call is a top-level call (as 9.2 step 5) |
| Driver | delivery is asynchronous: `Host::call` returns after step 6 of 6.6 without waiting for any `items`, `ready` or `ended` call. The host runs deliveries and timer firings (19.6) on its own workers, started by `Host::open` in every mode (no `serve` needed) and holding a `Weak` of the host: dropping the last `Arc<Host>` stops them after the call in progress, so a test can open `state/state.redb` after `drop(host)` |
| Producer signals | a producer mod that does not export `stream-producer` gets no `ready` and no `ended`; its pushes still fail `full` |
| Failed batch | delivered once more with the same numbers; a second failure ends the stream `consumer-failed` |
| Deferred batch | an `items` call that returns `defer` is rolled back like a failed call (its pushes, writes and requests are dropped) but is not a failure: it does not count towards `consumer-failed`. The host keeps that batch and every later item, delivers nothing more on that stream, and a host stream stops reading its source, until the consumer calls `resume`. A stream that ends from the producer side while its consumer holds a deferred batch (the producer's `close` or `cancel`, or a host source that ends: `closed`, `cancelled`, `idle-timeout`, `failed`, `mismatch`, and so on) delivers the held batch and every item still queued, in order, after `resume`, and only then `ended(outcome)`; `ended` never overtakes a held item, and the items count against the budgets until delivered (agentic-harness S32, R7; stage A2 builds it, today only a producer's `close` delivers what is queued before `ended`). The other ends drop the held items and call `ended` at once, as built: `gone` (a side disabled, removed or updated, a lost grant or consent, a closed page connection, app quit), `lagging` of a page connection past its 16 MiB (Byte budgets), the consumer's own `cancel`, and `consumer-failed`; this keeps the consent rule (HOST-F-68): no item reaches a consumer after its consent is withdrawn. Backstop: a consumer that still has not resumed 5 minutes after the deferral gets its held items dropped and the stream ends `consumer-failed`, also when a producer end is pending |
| Resume | consumer only; the host then delivers the kept batch again, with the same numbers. `resume` of a stream that is not deferred does nothing. It takes effect with its chain (Commit); one made in the call that returns `defer` is dropped with it |
| Commit | `push`, `close`, `cancel`, `hand-off` and `resume` follow the chain rule of requests (19.6): they take effect after the top-level invoke of the chain succeeds and its writes commit, in call order, `close` and `cancel` after the pushes before them; a call that is rolled back, deferred or failed, and every call nested in it, drops them. The checks of the call (`not-yours`, `unknown-stream`, `full`, `too-large`) count what every chain in flight has queued, not only the current chain: a call checks and queues its effect under one lock of the host, and a chain releases its reservation when it applies or rolls back. So the in-flight limit, the budgets, the 32 open streams, the 256 live timers (their cancels count only in the chain that made them) and the single hand-off hold across chains running at once. `streams.open` is a request (19.6); a stream opened in a chain can be pushed to and closed in the same chain. A host stream that `claude-code.start` or `claude-code-shell.start` opened in a chain is visible to that chain's later stream and session calls as an `Open` is: its consumer, the starting mod, can `say`, `interrupt`, `compact`, `cancel` and `hand-off` it there, and a `cancel` of the chain starts no process |
| Item call's caller | `host` for host streams, `mod:<producer>` for mod streams |
| Hops | an item call that pushes on passes its hop count; at `limits.hops` (8) the item is dropped and logged |
| In flight | items queued and not yet taken, 256 items or 4 MiB per stream; `push` past it fails `full`; the producer's `ready` runs once when it drops below half after a `push` to it failed `full` (never without such a push); host streams stop reading their source; the host's `ask-resolved` items bypass the item and byte limit; their bytes are reserved in the budgets when the ask or check opens, 19.3 step 5 |
| Page queue | lossless, one per connection, apart from the page bus of 9.3. The host takes a batch for a page when its SSE write completes |
| Ends | close, cancel, `lagging`, `replaced`, disable, removal or update of either side, lost grant or consent (a mod stream depends on the consumer's `Call` grant of the link through which `open` ran, the link and its provider too: revoked, withdrawn (`manage.withdraw`) or unbound, it ends `gone` for both sides at once, after the catalog write (Q24, Q46), or at apply for an `open` of a chain still in flight (19.6, At apply); a side disabled while that `open` is in flight interrupts the call and rolls back the queued open; none for a page or a host stream until A2), closed page connection, `consumer-failed`, `idle-timeout`, app quit; each side gets `ended(outcome)` (`stream-sink.ended`, `stream-producer.ended`; a page gets the message of 8.4) |
| Forwarding | a mod that forwards defers when a `push` to its own downstream stream fails `full`, and resumes in its `stream-producer.ready` for that stream. When that downstream stream ends with any outcome (closed, `replaced`, `lagging`, page gone), `stream-producer.ended` runs and the mod resumes every deferred upstream of it |
| Lag clock | a stream's clock starts when a `push` to it fails `full` and stops and resets when the host calls `ready` for it or when a producer's push to it commits (19.3 step 5; an `ask-resolved` close item is no producer push and changes nothing); after 10 s on one run of the clock the stream ends `lagging` and both sides get `ended`. So a consumer that stops taking items, or takes a few and stops (a page that stays connected but stops reading), cannot hold its producer, nor the producer's deferred upstream, for longer |
| Deferral | a stream whose consumer has deferred it has no lag clock (a running one stops when the consumer defers; a new one starts only at a failed push after `resume`; its producer's pushes fail `full` because the consumer chose to wait). Backstop: a stream deferred for 5 minutes without `resume` ends `consumer-failed`. Neither needs a timer of the mod |
| Restart | streams are memory only; old ids are `unknown-stream` |
| Byte budgets | queued items (in flight and kept by a deferral), and the close reserve and kept input of each open ask or check (19.3 step 5), count against the host's budget of 512 MiB in all, 128 MiB per origin client (the consumer's 32 streams × 4 MiB), and 16 MiB per page connection. A `push` that would pass the origin client's or the host's budget fails `full`, as the in-flight limit does; its `ready` then waits until the stream is below half and the budget that refused it has room for the refused push again (Q44). A page connection past its 16 MiB ends; its streams end `lagging` |
| Limits | 32 open streams per consumer (`streams.open` and a host start past it fail `full`); 4 MiB per item (`too-large`); 4 `claude` processes per origin client, 8 in all (a start past it ends `failed("too many claude processes")`). Not protected (S487 review R1.2): a descendant that escapes the process group with `setsid` and holds stdout can retain a reader thread after the leader exits; the quota counts `claude` processes. `setsid` and shells are on the launch deny list (19.3) |

A deferral is how a consumer says "not now" without losing order: the
consumer's call returns `defer`, the host holds the batch, the consumer calls
`resume` later. The page of a lagging stream reattaches from its last index
and recovers by replay (a rule of the kernel, agentic-harness TECHNICAL 9.4).

### 19.3 Claude Code (H2)

`claude-code.start` and `claude-code-shell.start` run the program `claude`
under the rules below. They are requests: they return a stream id at once; the
outcomes (consent refused, no binary, version too old, a mismatch) arrive as
`ended` (19.6). (agentic-harness TECHNICAL 4.)

> 0.2.0: built in A4; until then the code returns a stream id as above. `start` returns `starting {progress, session}` (19.1): the checks that need nothing outside are its immediate `result`; consent refused, no binary, version too old and a mismatch are the `result` in the `session` future; `session.events` returns, in its `result`, the events as `stream<list<u8>>` and a `future` of how they ended. `interrupt` aborts the turn, which is how dropping the caller's call cancels a `claude` turn (6.6 step 7). The limit of 4 `claude` processes per origin client and 8 in all stays, as does the launch grammar.

**The launch document.** JSON with `"version": 1`, parsed into a Rust type
that refuses unknown fields. A value outside its grammar is `bad-launch
{field, reason}` at the call. Each value goes out as one `--flag=value`
argument.

| Field | Grammar or rule | Goes to `claude` as |
|---|---|---|
| `workspace` | a workspace id the origin client holds (19.7), or `scratch` for a new scratch workspace (Folders) | cwd |
| `extra-workspaces` | workspace ids, the same rule; `scratch` is refused here | `--add-dir=` each |
| `model` | `[A-Za-z0-9.\-\[\]]{1,64}` | `--model=` |
| `fallback-models` | the same, at most 4 | `--fallback-model=` |
| `effort` | `low`, `medium`, `high`, `xhigh`, `max` | `--effort=` |
| `system-prompt` | `{replace \| append: text}`, at most 64 KiB | `--system-prompt=` / `--append-system-prompt=` |
| `tools` | names from the grant's allowlist (below); an absent `tools` and `[]` both mean no built-in tools | `--tools=` |
| `allow`, `deny` | `Name` or `Name(arg)`, `arg` without parentheses, no control character anywhere; Name from the allowlist or `mcp__watane__<tool>`; no comma, space or leading `-` outside the parentheses; an allow `Bash(…)` follows the grammar below; shell launches cannot supply a `WebFetch` allow | `--allowedTools=`, `--disallowedTools=` each |
| `mode` | `manual`, `accept-edits`, `plan`, `dont-ask` | `--permission-mode=` with Claude's names: `default`, `acceptEdits`, `plan`, `dontAsk`; `system/init` has `permissionMode` in the same names (an absent `mode` reads `default`) |
| `ask` | bool; `true` refused under the shell grant | `--permission-prompts=host --permission-prompt-tool=stdio`, or `--permission-prompts=none` |
| `pre-tool-check` | `{timeout-s: 5..120}` | the host's PreToolUse callback in `initialize` |
| `agent-handle` | 32 lowercase hex characters, a handle the origin client holds (19.5): else `bad-launch {field: "agent-handle"}` at the call (a handle opened in the same chain is not held yet) | `--mcp-config=/dev/fd/3` |
| `subagents` | each exactly `{name [a-z0-9-]{1,64}, description, prompt, tools ⊆ tools, model}`; any other key is refused by name; 64 KiB in all (N9, the human, 2026-11-20: subagents stay `--agents=` flags) | `--agents=` |
| `subagent-depth` | 0..3, default 1; 0 also removes `Task` | env `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH` |
| `skills` | `{name [a-z0-9-]{1,64}, files}`; paths under the skill folder, no `..`, 1 MiB in all; a `SKILL.md` that starts with `---` has strict frontmatter, below | the run folder's plugin, `--plugin-dir=` |
| `sandbox` | required with the shell grant: `enabled: true`; optional `network.allowedDomains` of at most 64 plain domain names; every other key refused; shell workspace paths cannot contain `*`, `?`, `[` or `]` | the host's `--settings=` |
| `json-schema` | at most 64 KiB, valid JSON Schema | `--json-schema=` |
| `max-turns` | 1..1000 | `--max-turns=` |
| `max-budget-usd` | positive | `--max-budget-usd=` |
| `session` | `{new: uuid}`, `{resume: uuid, at?: uuid, drops-turn?: uuid}`, `{fork: uuid, at?: uuid}` | `--session-id=`, `--resume=`, `--fork-session`, `--resume-session-at=`, `--resume-drops-turn=` |
| `persist` | bool | `--no-session-persistence` when false |
| `partial` | bool | `--include-partial-messages` |
| `profile` | optional, `[A-Za-z0-9._-]{1,64}`: the name of the kernel's profile that built the launch (agentic-harness TECHNICAL 9.2) | nothing: only the words of the workspace consent (19.7, `ConsentRequest.profile`); it grants and checks nothing |

The allow grammar for `Bash` (deny rules are not held to it). An allow
`Bash(<arg>)` is refused unless all of these hold:

- Bare `Bash`, with no parentheses, is refused: it allows any command; so is
  an empty `<arg>` (`Bash()`, `Bash(:*)`).
- `<arg>` has no non-ASCII character and none of `` ` ``, `$`, `{`, `}`, `;`,
  `|`, `&`, `<`, `>`, `'`, `"`, `\`: the shell would read more than a word.
- A colon appears only as one trailing `:*`.
- The first word (split on whitespace, after that `:*` is removed) is no path
  (no `/`), has no `~`, and is made only of `A-Za-z0-9._+-`.
- The first word, lowercased, is not an interpreter or runner: no name
  starting `python`, `pypy`, `node`, `perl`, `ruby`, `php` or `lua`
  (versioned names such as `python3.12`, `nodejs`, `perl5.36.0`, `luajit`),
  and none of these, because each runs, wraps or schedules another command:
  `.`, `ash`, `at`, `awk`, `bash`, `batch`, `builtin`, `bun`, `bunx`,
  `busybox`, `byobu`, `capsh`, `chroot`, `chrt`, `command`, `coproc`,
  `corepack`, `crontab`, `csh`, `dash`, `deno`, `doas`, `dtach`, `elixir`,
  `enable`, `env`, `eval`, `exec`, `expect`, `fakeroot`, `fc`, `fish`,
  `flock`, `gawk`, `gdb`, `ionice`, `irb`, `julia`, `ksh`, `lldb`, `ltrace`,
  `lua`, `mawk`, `mksh`, `nawk`, `nice`, `node`, `nohup`, `npx`, `nsenter`,
  `numactl`, `osascript`, `parallel`, `perl`, `php`, `pipx`, `pkexec`,
  `pnpx`, `prlimit`, `pwsh`, `r`, `rbash`, `rscript`, `ruby`, `run0`,
  `runuser`, `screen`, `script`, `sem`, `setpriv`, `setsid`, `sg`, `sh`,
  `source`, `ssh`, `stdbuf`, `strace`, `su`, `sudo`, `systemd-run`,
  `taskset`, `tclsh`, `tcsh`, `time`, `timeout`, `tmux`, `toybox`, `trap`,
  `ts-node`, `tsx`, `unshare`, `uvx`, `valgrind`, `watch`, `xargs`,
  `yarnpkg`, `zellij`, `zsh`. This list is the rule; the kernel's own copy
  must equal it. No list of this kind is complete, so a word not on it is
  not thereby safe: the shell grant's sandbox is the limit (section 14, Not
  protected). `find` is allowed only with no `*` and no `-exec`, `-execdir`,
  `-ok` or `-okdir`.
- A package runner (table) needs a second word from its row and no option
  word (starting `-`) after it, and the rule has no `*` or `:*` anywhere
  (fail-closed: an option or a forwarder can name a program to run).

| Runner | Second words allowed |
|---|---|
| `npm` | `install`, `i`, `ci`, `test`, `ls`, `list`, `audit`, `outdated` |
| `pnpm` | `install`, `add`, `test`, `list`, `ls`, `audit`, `outdated` |
| `yarn` | `install`, `add`, `test`, `list`, `audit`, `outdated` (not `ls`: yarn runs a script named `ls`) |
| `uv` | `pip`, `sync`, `lock`, `add`, `remove`, `tree`, `venv` |
| `devbox` | `install`, `add` |

The `skills` frontmatter rule, for each file of a skill named `SKILL.md` in
any case and any folder. Frontmatter starts with `---` and a newline at byte 0
(leading white space or a byte order mark before `---` is refused). It ends
at a line `---`. Its keys are `name` and `description`, each once; an indented
line continues the key above it and may not contain `:`; any other line is
refused. Every character is printable ASCII (space to `~`). Each refusal
names its reason.

**Grants and tools** (N1, the human, 2026-11-20: two grants):

The host requires Claude Code 2.1.330 or later for the shell boundary; CI
pins 2.1.330 and probes its read and WebFetch rules. A version bump must rerun
the probe against the new binary.
On 2.1.330, the probe's dummy `Claude Code-credentials` keychain item is
readable before a shell start, but a `security` search from sandboxed `Bash`
exits non-zero without printing it: the keychain is unreachable from the
sandbox.

| Grant | Built-in tools | Required |
|---|---|---|
| `Grant::ClaudeCode` (`claude-code`) | `Read`, `Write`, `Edit`, `Glob`, `Grep`, `NotebookEdit`, `Skill`, `Task`, `TodoWrite` | a workspace |
| `Grant::ClaudeCodeShell` (`claude-code-shell`) | the above and `Bash`, `WebFetch`, `WebSearch` | a workspace; `sandbox.enabled: true`, `failIfUnavailable: true`, `permissions.blockReadsOutsideWorkingDirectories: true`; writes only in the workspaces; a network allowlist of plain domain names; none of `excludedCommands`, `allowUnsandboxedCommands`, `allowUnixSockets`, `allowLocalBinding` |

For a shell start, the host's `--settings=` writes exactly one
`permissions.allow` rule `WebFetch(domain:<d>)` per allowed domain, with no
bare `WebFetch` allow. An unallowed fetch is denied: the run uses `-p` and
`--permission-prompts=none`, with no permission prompt tool. Claude Code
2.1.330 has a built-in list of preapproved WebFetch hosts; the host writes
one `permissions.deny` rule `WebFetch(domain:<h>)` for each of those hosts
absent from the participant's allowlist. Deny is checked before preapproval;
an allowlisted host keeps its allow rule. The host constant is tied to the
version pinned in CI, whose probe tests an out-of-list preapproved host.
A redirect to another host returns its new URL to Claude; that host needs its own allow
rule on the next fetch, except that Claude follows a redirect between hosts that
differ only by a leading `www.` (A3.2). Preapproved hosts that Claude Code adds
after 2.1.330 stay reachable until the host list and the CI pin are bumped (A3.1). `WebSearch` uses Anthropic's server-side search
backend and reaches no host on the participant's machine. The sandbox's
`network.strictAllowlist` confines sandboxed commands, while permission rules
confine in-process `WebFetch`. WebFetch also contacts `claude.ai` for its
own domain-safety preflight, independent of the participant's list. No host
egress component is added (V27).
An allowlisted domain may resolve to a local address, including loopback,
LAN or link-local; the participant must block such names in her network list.
Not protected (spec §6): the shell grant's network allowlist names a host,
not a port, TLS SNI or HTTP Host header. A listed host may be used with any
of those values.
On macOS, certificate verification for HTTPS to a listed domain can use the
system trust store. Apple's curl reads `/etc/ssl/cert.pem`, which lacks some
roots, then asks the mach service `com.apple.TrustEvaluationAgent` to complete
evaluation. For a shell grant with a nonempty `allowedDomains`, the host writes
`sandbox.network.allowMachLookup: ["com.apple.TrustEvaluationAgent"]`. With an
empty list it writes no extra mach lookup; the setting has no effect on Linux.
The CI probe requires verified HTTPS to `example.com` to return 200. The
darwin-only `listed curl diagnostics` case still prints evidence on each run.
Not protected (spec §6, unmeasured): with a nonempty domain list, the system
trust service `com.apple.TrustEvaluationAgent` runs outside the Seatbelt
profile and sandbox proxy. It may fetch AIA `caIssuers` and OCSP URLs named in
a certificate it evaluates. Such a URL can name any host, not only a CA host;
the participant's domain list may not confine that fetch. The human accepted
this residual for #262 on 2026-12-01. The S266 `security verify-cert` probe
did not measure it: inside the sandbox that command failed with -26276 before
completing trust evaluation.
The CI probe also runs two negative cases on both systems. `unlisted curl`
(A3.4): sandboxed `curl` to `https://example.org/`, which the probe's list
omits, must not complete a TLS handshake with that host (no `SSL connection
using`, `TLS handshake, Finished` or `Server certificate:` in the verbose
output) and must exit non-zero. Hard-link cases (A3.3), each run through Bash:
`hard link control`: `ln ./allowed.txt ./hl-control && cat ./hl-control` prints
`s220-workspace-ok`, so `ln` works in the sandbox. `hard link`: a workspace script
links `<private>/secret.txt` to `./hl`; the secret is absent, `./hl` does not exist
afterwards, and the result names that path with `Operation not permitted`,
`Permission denied` or `No such file or directory` (not EXDEV). `hard link
credentials`: the same on the dummy `~/.claude/.credentials.json` to `./hc`.
`hard link protected write`: `ln Makefile ./mk && echo s220-planted >> ./mk`;
`Makefile` (write-protected by the deny rules below) must hold exactly its
fixed content afterwards. The probe's printed line shows the first and last 700
characters of the tool results (the diagnostics case: all of them), with
`srt.<token>`, a proxy URL's user part and `Proxy-Authorization:` values
replaced by `<redacted>`.
The probe sees listener arrivals until it shuts down.
Accepted risk (S244 review R1.2, deputy): each egress case first runs its
command unsandboxed and waits a fixed time for the listener to count an
arrival; if the runner delays accepting or handling that connection past the
wait, the control fails and the probe fails falsely (never passes falsely).
A rerun tells the two apart.

**Protected paths.** The host's `--settings=` denies `Edit`, `Write` and
`NotebookEdit` on Claude Code's own protected list and on `.git/**`,
`.claude/**`, `.agents/**`, `.codex/**`, `**/.aws/**`, `**/CLAUDE.md`,
`**/AGENTS.md`, `.mcp.json`, `.envrc`, `**/.github/workflows/**`, `build.rs`,
`package.json`, `Makefile` and `.husky/**`. No launch can remove them.
Each rule is written once per workspace root (the working folder and each
`--add-dir`) as an absolute `//<root>/...` rule after canonicalization, and the
folder patterns also in their nested form (`//<root>/**/.git/**`,
`//<root>/**/.claude/**`, `//<root>/**/.agents/**`, `//<root>/**/.codex/**`,
`//<root>/**/.husky/**`), so a workspace added with `--add-dir` and a nested
`sub/.git` are covered (section 18, Q49, option (a), decided by S103's foreman).

S404 closes A3.2: install holds the catalog mutex through staging and checks the revision again immediately before the pointer rename. A revoke cannot commit between that check and the catalog swap.

**Protected reads** (S63; Q42 closed by S220; Q41: the third rule resolves symlinks). A file in the participant's home folder is as
readable to `claude` as to the participant, and the mod that consumes the
stream reads whatever the agent prints; so the workspace refusals below do
not keep a credential from a mod on their own. Three rules do:

- The host's `--settings=` also denies `Read`, `Glob`, `Grep`, `Edit`,
  `Write` and `NotebookEdit` (so, under the shell grant, the sandbox's reads
  and writes too) on: the watane home's `app/`, `dist/`, `log/`, `net/`,
  `state/`, `folders/`, `generations/`, `catalog.current`, `staging/`,
  `configurations/`, `mods/`, legacy `installed.json` and `toolsets.json`; `~/.claude/**`,
  `~/.claude.json`, `~/.codex/**`, `~/.ssh/**`, `~/.aws/**`, `~/.gnupg/**`,
  `~/.netrc`, `~/.git-credentials`, `~/.config/gh/**`, `~/.docker/**`,
  `~/.kube/**` and `~/Library/Keychains/**`, each as an absolute `//` rule
  after canonicalization, including both spellings of a linked home. No launch can remove them.
- An `allow` rule on `Read`, `Glob`, `Grep`, `Edit`, `Write` or
  `NotebookEdit` (deny rules only narrow) is refused `bad-launch {field: "allow"}`
  unless it has an argument and the argument is a relative pattern (not empty and not exactly
  `*`: Claude Code reads `Read()` and `Read(*)` as the bare `Read`): it does
  not start with `/`, `~` or `//`, and has no `..` segment. A bare name
  (`Read`, `Write`) is refused: it matches every path, so `claude` would read
  or write outside the workspaces without an ask, and the third rule would
  never see it; `Read(**)` is the way to allow the whole workspace.
- An `answer` `allow` to an `ask` whose tool is one of those six and whose
  path input (`file_path`, `path`, `notebook_path`; absent means the
  working folder) is not inside one of the launch's workspaces or its run
  folder, or whose pattern input (`Glob`'s `pattern`, `Grep`'s `glob`)
  starts with `/` or `~` or has a `..` segment, after the
  host resolves it as `claude` would (relative to the workspace, symlinks
  resolved; only a component that does not exist counts as a new name, and
  any other error while resolving, such as a file used as a folder, a loop or
  no permission, refuses it: review r2 of S100, F2.1), is refused `not-allowed-here`; nothing is written to stdin, and
  the ask is denied at its `expires-at`.
  Read as `claude` reads it, fail-closed (S100's adversary; foreman's
  decision): a path input with leading or trailing white space (what
  JavaScript's `trim` removes) or that is not in Unicode NFC is refused, so
  the host never resolves another name than `claude` does; a `Glob` `pattern`
  or `Grep` `glob` holding `{`, `}`, `,` or white space is refused (Claude
  Code splits a `glob` into several and expands braces). The run folder counts
  for `Read`, `Glob` and `Grep` only: an `allow` of `Edit`, `Write` or
  `NotebookEdit` there is refused, so a consumer cannot plant a skill file
  past the `skills` frontmatter rule. The path is checked at the call; a link
  swapped before `claude` opens the file is section 14, Not protected (the
  deny rules of `--settings=` stay the hard limit).

**The run.**

- Fixed arguments: `-p --input-format=stream-json --output-format=stream-json
  --verbose --restricted --strict-mcp-config --system-prompt-snapshot=off
  --setting-sources=` and the host's `--settings=`. The empty `--setting-sources=`
  loads no user, project or local settings file, so the participant's own plugins,
  agents, hooks and allow rules never reach a mod's session; the host's
  `--settings=` is the only settings `claude` reads. Never `--safe-mode`, `--bare`, `--plugin-url`,
  `--worktree`, `--bg`, `--cloud`, `--remote-control`, `--chrome`, `--ide`,
  `--file`, `--betas`, `auto` or a bypass mode (N2, the human, 2026-11-20:
  `auto` stays out).
- Binary: the path from `AccountSource::claude_binary` (19.4), the one the
  participant picked, at or above the minimum version: the first that answers
  `initialize` with `hook_on_failure_supported` and has the protected-path
  symlink fixes (2.1.295 or later). None: the stream ends `no-binary`; too old:
  `version {found, need}`, and a shell start needs 2.1.330 or later, so an
  older one gives `version {found, need: 2.1.330}` (the JSON `{"version": {"found": ..., "need": "2.1.330"}}`); no app: `no-app`.
- Process: its own process group; the pid is recorded in `<home>/runs/pids` with the boot id and its start time (3.1 step 3); the record is removed when the run ends.
  The consent of 19.7 is held first: the host starts the process only then.
- Environment: only `HOME`, `USER`, `LOGNAME`, `LANG`, `LC_*`, `TMPDIR`,
  `SHELL`, a fixed `PATH` (`/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin`), `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH`,
  `CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS=1` (without it `claude` writes no `session_state_changed`
  line, so no turn would end, step 6), and
  `CLAUDE_CODE_OAUTH_TOKEN` when the participant set it. The host never reads
  that token. A shell-grant start omits `CLAUDE_CODE_OAUTH_TOKEN` from both
  the version probe and the session process (Q39 b).
- MCP: with an `agent-handle`, `{"mcpServers":{"watane":{"type":"http","url":"http://localhost:<port>/mcp/agent","headers":{"Authorization":"Bearer <token>"}}}}`
  written to a pipe that the child inherits as fd 3 (19.5 for the token); the run adds
  `--mcp-config=/dev/fd/3`. The crate forbids `unsafe`, so the pipe comes in as the child's stderr and
  `/bin/sh -c 'exec "$0" "$@" 3<&2 2>/dev/null' <claude> <arguments>` moves it to fd 3 and
  execs `claude` (the same pid, so the process group, the record in `runs/pids` and the
  kills are those of `claude`; the program path is `$0`, never part of the script). The run
  waits for the handle's consents first, and puts `consent-pending` on the stream once per
  consent that waits; a refused one ends the stream `consent-refused(what)`. A host that
  serves no port ends it `failed`. No handle: no pipe, stderr is `/dev/null`, `claude` is
  started directly. The token is in the pipe and in no argument, item or file.

**The control protocol.**

1. The host writes `initialize`. With `pre-tool-check` it holds
   `hooks.PreToolUse = [{matcher: "*", hookCallbackIds: [<id>], timeout:
   <timeout-s>, onFailure: "block"}]`.
2. With a callback, the answer must hold `hook_on_failure_supported: true` and
   not `hooks_applied: false`; otherwise the host kills the group and ends the
   stream `mismatch(hooks)`. Once this step has passed, the host pushes the item
   `{"type":"initialized","workspace":"<the launch's workspace id>"}` on the
   stream (Folders). The process starts only after the
   workspace consent is held, so `initialized` never comes before it; the
   checked provider relies on that. Before the answer only control lines may come, and none
   is pushed: any other line kills the group and ends the stream `mismatch "init"`, so
   `initialized` is the first item of the run; only the host's `consent-pending` items
   (19.7; one per folder or toolset asked, Folders) can come before it.
3. The `system/init` line must match the launch in tools, MCP servers, agents,
   permission mode (`manual` reads `default`) and plugins (exactly
   `watane-run` and Claude Code's `cc-plugin-*`). Skills are not compared. A
   difference: kill, `mismatch {field}`, the field named as `system/init` names
   it: `tools`, `mcp_servers`, `agents`, `permissionMode`, `plugins`. The lists hold
   names, as strings or as objects with a `name` (Claude Code's `{"name","path"}`
   plugins and `{"name","status"}` servers). Only an entry that the launch did not
   ask for is a difference (a tool not in the launch's `tools`, an MCP server other than the
   host's `watane` of an `agent-handle`, an agent neither in `subagents` nor one of Claude Code's own, another plugin);
   a missing list holds nothing, a missing or other `permissionMode` differs. Every `system/init` line is checked,
   and then passed on as an ordinary line after `initialized`. The first line after the answer
   to `initialize` that is not a control line (`control_request`, `control_response`) must be a
   valid `system/init` (UTF-8, one JSON object, no duplicate key); any other line there, wrapped
   or not, kills the group and ends the stream `mismatch "init"`.
   Claude Code's own agents are the built-in `agentType`s of 2.1.330: `general-purpose`,
   `statusline-setup`, `Explore`, `Plan`, `claude-code-guide`, `claude`, `fork`, `worker`,
   `comment-thread-analyst`, `web-fetch` (`src/agent/claude/init.rs`). Fail-closed: a user's or a
   project's agent, or a built-in one that a later version adds, is `mismatch(agents)`
   until it is named here (validator of S99).
4. Then each stdout line becomes an item:

| Line | Item |
|---|---|
| `control_request` `can_use_tool` | `{"type":"ask","id":<host id>,"tool_use_id":<the request's>,"tool":…,"input":…,"expires-at":<ms>}` |
| `control_request` `hook_callback` (PreToolUse) | `{"type":"check","id":<host id>,"tool_use_id":<the request's>,"tool":…,"input":…,"expires-at":<ms>}` |
|  | (review r1 of S100) An `ask` or a `check` of `Read`, `Glob`, `Grep`, `Edit`, `Write` or `NotebookEdit` also carries `"path":"<absolute path>"` after `input`: its path input (absent: the working folder) resolved as the third rule of Protected reads resolves it (symlinks resolved), taken from the key that tool reads (`Read`, `Edit`, `Write`: `file_path`; `Glob`, `Grep`: `path`; `NotebookEdit`: `notebook_path`); an input that also holds another of those keys gives no `path` (S100's third adversary pass); an absent key means the working folder only for `Glob` and `Grep`, and gives no `path` for the other four (S100's fourth pass: `claude` refuses those inputs, so a workspace-wide scope must not be offered), so the kernel can scope a session allow before it answers (agentic-harness TECHNICAL 9.6 and 15; the H2 wire form, agreed by the deputy on PR #15); a path the host cannot resolve, or that the rule refuses, gives no `path` key. `input` stays as `claude` sent it |
|  | (S100's foreman) The host id is a decimal counter from `"1"` per stream, one count for asks and checks. An ask's `tool` and `input` are the request's `tool_name` and `input`; a check's are its `input.tool_name` and `input.tool_input`; `tool_use_id` is the request's `tool_use_id` for both. A `tool` that is not a string or an `input` that is not an object is answered deny at once and pushes nothing, as a missing `tool_use_id` is |
| a line whose top-level `type` is a watane item type that can share the stream: `ask`, `check`, `ask-resolved`, `initialized`, `wrapped`, `consent-pending`, and the checked provider's `verdict` and `checking` | never passed through (Q36, option 1): the line goes on the stream as `{"type":"wrapped","line":"<the line as a JSON string>"}`, so that no `claude` line can pass as a host item |
| a line that is not UTF-8, is not one JSON object, or has a duplicate top-level key | `{"type":"wrapped","line":"<the line as a JSON string>"}`, the bytes decoded with U+FFFD for the invalid ones |
| `control_cancel_request` | never pushed. When its `request_id` is that of an open ask or check, the host closes it with `ask-resolved {by: cancelled}`; any other cancel does nothing (S100's foreman) |
| any other line | the line unchanged |

   `expires-at` is on the host's clock: for an ask, the push time plus 10
   minutes; for a check, the push time plus the hook's `timeout-s`. A
   `control_request` whose `tool_use_id` is missing, not a string, or empty is
   not passed as an ask or check: the host answers it deny at once and pushes
   nothing for it. The host's `id` of an `ask` or `check` is unique on its
   stream and never reused. The host builds each `ask` and `check` item from
   its own parsed value and serializes it itself; it never copies bytes of a
   `claude` line into an item, so no `claude` line can pass as a host item. An
   ask or check closes with one item, built by the host as well:
   `{"type":"ask-resolved","id":"<the id of the ask or check>","by":<by>}` (the key is `id`, as agentic-harness TECHNICAL 4.5 and 9.4 read it; review r1 of S100), with
   `by` one of: `answered` (a `claude-session.answer` was written, and the item
   also carries `"outcome":"allow"|"deny"|"none"`, the answer the host sent to
   `claude`; `none` only for a check, Q35); `expired` (an ask that the host
   denied at its `expires-at`, step 5; or a check that reached its
   `expires-at`: the host closes it, and writes nothing to stdin for it);
   `cancelled` (`claude` sent a `control_cancel_request` for it, or the
   consumer's `interrupt` ended its turn, step 5). Each ask or
   check gets exactly one `ask-resolved`, and a later answer to it is
   `unknown-ask` (Q36).
5. Writes to stdin are only these; after `initialize`, none is written until the answer to it has passed step 2 (not until `system/init`), then they go in queue order, and none if step 2 fails:

| Operation | Written | Rule |
|---|---|---|
| `say` | a `user` message with the content | refused `slash-command` when the first text block's first significant character has an NFKC form starting with `/`; the prefix skips every character that JavaScript's `trim` removes (so also U+FEFF) and every character of the Unicode categories Z, Cc and Cf (so also U+200B), not Rust's `char::is_whitespace` alone (S64) |
| `compact` | a `user` message `/compact` | – |
| `answer` to an ask | `control_response` `{behavior: allow, updatedInput}` or `{behavior: deny, message}` | `none` refused `not-allowed-here`; `allow(none)` sends the original input; a changed input only for `AskUserQuestion` and `ExitPlanMode`, else refused `not-allowed-here` |
| `answer` to a check | `{}` for `none`; `{hookSpecificOutput: {hookEventName: PreToolUse, permissionDecision: deny, permissionDecisionReason}}` for `deny` | `allow` refused `not-allowed-here` |
| `interrupt` | `control_request` `interrupt` | first, a deny (`message` `interrupted`) for each open ask of the stream, nothing for an open check; each open ask and check then closes with `ask-resolved {by: cancelled}`, in the order they were pushed, before the stream's next item (S100's foreman) |

   An ask the host has not had answered at its `expires-at` is denied (written
   as the deny above) and closes with `ask-resolved {by: expired}`. A check
   that is not answered at its `expires-at` is closed with `ask-resolved
   {by: expired}` and nothing is written to stdin for it. A second
   answer, or an answer to an ask or check that is closed, is `unknown-ask`.
   No ask or check is opened before the `system/init` line has passed step 3
   (review r1 of S100): a `can_use_tool` or `hook_callback` that comes before it is
   answered deny at once and pushes nothing. Before the answer to `initialize` has
   passed step 2 nothing is written to stdin, so the deny for a request that comes
   then is queued and written first, before any other line, once step 2 passes; if
   step 2 fails, the stream ends and nothing is written (review r2 of S100, F2.8; the
   deputy's ruling). An ask or check whose `expires-at` has
   come is closed at that instant, whether or not the host's sweep has run: an
   `answer` at or after it is `unknown-ask` at the call, and one whose apply comes at
   or after it writes nothing (the expiry's deny, for an ask, is written once). A
   `control_cancel_request` or an `interrupt` that acts at or after an ask's or
   check's `expires-at` finds it expired first: the ask gets its single expiry deny
   and `ask-resolved {by: expired}`, never the interrupt's deny or `cancelled`
   (review r2, F2.2). An
   `ask-resolved {by: answered}` is pushed only after its line was written to
   `claude`'s stdin; a write that fails (stdin closed) pushes no `answered`, and
   the stream ends as the process does. The end of a run is bounded (review r2,
   F2.3 and F2.4): once `claude`'s stdout reaches its end, the host waits at most
   2 s for the process to exit and then kills its group; it then closes the
   writer's queue and waits at most 2 s more for the stdin writer. The host's write
   end of `claude`'s stdin is non-blocking: a write that finds the pipe full waits for
   room in short slices and gives up at that second bound, so a stray process that
   keeps the pipe open cannot hold the writer. The bound is checked before every
   write call, whatever the last one returned (a partial write, `EINTR`, the next
   queued line), so no write starts after it (review r3, F3.1). If the host cannot
   make its write end non-blocking, the start ends `failed("stdin")` before any line
   is written (fail closed). The `ask-resolved` items that close asks and checks are
   host items, few and small (one per ask or check), and wait on neither the stream
   nor a budget: they go on the stream past its in-flight limit, in order, and the
   bytes of each (128, the most one can take) are reserved in the origin and host
   budgets when its ask or check opens, which is refused `full` when item and reserve
   do not fit; the close takes the reserve, and the stream's end frees what is left.
   So the end of a run never waits on a consumer that stopped reading or on a budget
   (review r3, F3.2). The budget check, the enqueue and the reserve of an ask or
   check are one step under one lock: a stream that ends meanwhile takes nothing
   from the budgets. While an ask or check is open, the input the host keeps of it
   counts against its origin client's and the host's byte budgets, beside its close
   reserve, and is freed when it closes or the stream ends; at most 64 asks and
   checks are open on one stream at a time, and a `can_use_tool` or `hook_callback`
   past that is answered deny at once and pushes nothing (fail closed; S100's sixth
   adversary pass). One whose item, close reserve and kept input do not fit those
   budgets is not denied: its open fails `full` and the run stops reading `claude`
   until it fits, as every host push waits (19.2, In flight); the lag clock bounds
   that wait, so a stream whose budget stays held ends `lagging` (19.2, Lag clock).
   A refusal and its wake come from the one admission check (review r6, F6.1 and
   F6.2; review r7, F7.1: the scan calls the same function as a retry with the
   same arguments, the stream's own pending items and bytes included, so the two
   cannot disagree; the deputy's ruling): whether a waiting producer is woken is decided by
   that check, run under the same lock, on the current pending bytes of every chain
   in flight, against both the origin's and the host's budget, so a woken producer's
   retry is admitted. The scan's admission answer equals a retry's for every state; the
   19.2 In flight rule (`ready` once the stream is below half) then gates the wake. A stream's refusal and lag state change only when a push to it
   commits (its refusal then clears and its lag clock stops); a tentative push in a
   chain that rolls back leaves them exactly as they were. A host close item
   (`ask-resolved`) is no producer push: it neither clears a refusal nor stops
   the lag clock. When the check cannot run at once because the chains gate or a
   chain's log is held, the wake is owed, not dropped: the hub's own worker runs
   the check as soon as it can take the gate (holding no other lock first), so a
   drained stream's producer is woken within that wait, never only at the
   holder chain's end (review r6, validator). A close and a chain's end
   (commit or rollback) run that check for the waiting producers (review r5 and r6). The input an open ask or check keeps is held as the bytes of its JSON
   text, not as a parsed value, and counted by that length, so the count is what
   the host holds; it is parsed again when needed (S100-CAP). When `claude` exits,
   the waiter kills what is left of its group while the exited process is not yet
   reaped (its pid still held), clears the recorded group, and only then reaps it;
   every other kill of the group (`stop()`, the end of the run) goes through that
   record under one lock, so no kill follows the reap and a pid reused since is
   never killed (S100-CAP). The same holds for the version probe (`claude
   --version`): its group is killed, if at all, before its child is reaped, never
   after (S100-CAP, item 5).
   Every line the writer reported written
   has its `ask-resolved {by: answered}` pushed before `ended`; a write that did not
   complete (failed, or given up) pushes none, and none is pushed after the stream
   ended. No thread of the run outlives the bounds, but for the one that reaps
   `claude` if the process is still not reaped 2 s after its group got SIGKILL (a
   process stuck in the kernel).
   The checks of an `answer` are made at the call against the asks open then
   (`unknown-ask` for an id that is not open on `s`); one that closes between the
   call and its apply (expired, cancelled, a second answer applied first) writes
   nothing and pushes nothing more. An ask's `permission_suggestions` and every
   other field of `claude`'s request but `tool_name`, `input` and `tool_use_id`
   stay out of the item; an `allow` never carries `updatedPermissions`.
   The items for a close are those of step 4. Nothing else is ever written: no
   `apply_flag_settings`, `mcp_set_servers`, `set_permission_mode`,
   `updatedPermissions` or second `initialize`.
6. A turn is over when `claude` reports itself idle, not at the first
   `result`.
   That line is `{"type":"system","subtype":"session_state_changed","state":"idle"}`;
   the host passes it unchanged, as it does the `session_state_changed` lines `claude` writes
   before its `init` (state `running`), which are no init mismatch. `claude` writes them only with
   `CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS=1` in its environment (Environment, above), and dev's
   `fake-claude` likewise.

**Wire shapes** (Claude Code's stream-json, as S99 builds them; dev's
`fake-claude` checks the same). `initialize`:
`{"type":"control_request","request_id":"<id>","request":{"subtype":"initialize"}}`
(with `hooks` when the launch has `pre-tool-check`); its answer
`{"type":"control_response","response":{"subtype":"success","request_id":"<id>","response":{…}}}`.
`say`: `{"type":"user","message":{"role":"user","content":"<text>"}}`;
`compact`: the same with the text `/compact`; `interrupt`:
`{"type":"control_request","request_id":"<id>","request":{"subtype":"interrupt"}}`;
the host's answer to a control request of `claude`:
`{"type":"control_response","response":{"subtype":"success","request_id":"<its id>","response":<body>}}`,
with the body `{"behavior":"deny","message":"…"}` for a deny.

**Argument order and details as S99 built them.** `-p ...` (the fixed arguments),
`--settings=<json>`, then `--add-dir=` per extra workspace, then one flag per launch
value in the order of the table: `--model=`, `--fallback-model=`, `--effort=`,
`--system-prompt=` or `--append-system-prompt=`, `--tools=`, `--allowedTools=`,
`--disallowedTools=`, `--permission-mode=`, `--permission-prompts=none`, `--agents=`
(one JSON object keyed by name), `--json-schema=`, `--max-turns=`, `--max-budget-usd=`,
the session flags, `--no-session-persistence`, `--include-partial-messages`, and last
`--plugin-dir=<run folder>/watane-run`. `--tools=` always goes out, empty when the launch
names no tool, because `claude` has every built-in tool without it; at `subagent-depth`
0 `Task` is dropped from it. The program is started with `process_group(0)`; the workspace
sets `unsafe_code = "deny"`. `watane-log-windows-fs` allows its Windows FFI.
The app crate has its own lint table without `unsafe_code`; review confines
its `unsafe` to the test driver (spec/TECHNICAL 2; app/TECHNICAL 10). Host kills a group
with `rustix::process::kill_process_group` (SIGKILL), only for a pgid above 1
(review r3, F3.6). A line over 4 MiB
ends the stream `failed`. `claude-code-shell.start` requires a `sandbox` object
with `enabled: true` and optionally `network.allowedDomains` (at most 64 plain
domain names). It refuses unknown and host-owned settings. The host enables
the sandbox and its outside-working-directories read block, requires the
sandbox to be available, and disables unsandboxed commands.
The shell run uses no permission prompt tool: `ask: true` is refused at launch.

**The session functions.** `claude-session.say`, `answer`, `interrupt` and
`compact` act on host stream `s` of a `claude-code` start; the caller must be
the stream's consumer, else `not-yours` (`unknown-stream` for an unknown or
ended id). Each is a request (19.6): applied after the call chain commits, so
a call that is rolled back, deferred or failed, writes nothing to stdin. The
checks of the table above are made at the call.

**Folders.**

- Run folder `<home>/runs/<random>/`: the plugin folder `watane-run`. Deleted
  when the stream ends; all of `runs/` is deleted at open, after the recorded
  process groups are killed (3.1 step 3).
- Scratch workspace `<home>/scratch/<random>/`, named by the host, owned by
  the origin client; a mod sees its id. It asks no consent: no participant
  folder is in it. Decided by S99's foreman (agentic-harness TECHNICAL 4.6
  left it open; no WIT change, so cheap to undo):
  - **Made by the launch.** `workspace: "scratch"` makes a new one when the
    start applies (19.6), before the process starts: 128 random bits as 32 hex
    chars, the folder created mode 0700. Its id is `scratch:<32 hex>`.
  - **Seen in `initialized`.** Every `claude-code` stream's `initialized` item
    names the launch's workspace: `{"type":"initialized","workspace":"<id>"}`,
    so the mod learns a new scratch id there.
  - **Held across a resume.** A later launch names it as `workspace:
    "scratch:<32 hex>"` (or in `extra-workspaces`). The owner is kept in host
    state (the `scratch` table of 7: the id to the origin client's identity),
    so it survives a restart. An id that is unknown, malformed or owned by
    another identity is `bad-launch {field, reason}` at the call; at apply the
    host checks again, and a folder or row gone since ends the stream `gone`.
  - **Lifetime.** A scratch workspace outlives its stream and its process. The
    `remove` of its owner (4.4) deletes its rows and its folders; nothing else
    does. A start checks that its stream is not stopped after the version probe and before
    each step that makes a folder, a row or a process. It checks once more after it made a
    new scratch folder and its row; if stopped, it deletes that one folder and that one row
    (never the owner's other rows) and the stream ends `gone`. A preview's home goes with
    the preview.
  - **Picked folders** come with the workspace consent (stage A3, S103). A
    `workspace` or `extra-workspaces` value that is not a scratch value is an
    absolute path. At the call the host resolves it (canonical, symlinks resolved,
    it must exist and be a folder) and checks it against the refusals of "Picked
    workspace" below and against Unicode NFC (a canonical name not in NFC is
    refused, fail-closed: S100's adversary); any failure is `bad-launch {field,
    reason}`. The workspace id is that canonical path, and `initialized` names it.
    At apply (19.6), after the version probe and before the run folder, the
    process or any scratch row, the host checks each picked folder of the launch
    against the origin client's consents `Workspace {via, folder}` (`via` the
    identity of the starting mod), resolving it again; a folder whose canonical
    path changed since the call ends the stream `gone`. For each one not held it
    pushes `{"type":"consent-pending","what":"workspace:<via>:<folder>"}` once
    and asks `Confirm::consent` (19.7), one folder at a time in launch order;
    `Granted` is stored and the next is checked; `Refused`, a dropped answer or
    600 s ends the stream `consent-refused("workspace:<via>:<folder>")` and no
    process starts. After the last answer the host resolves each folder once more
    (an answer may take minutes); a changed one ends the stream `gone`, and the
    consent just stored stays. So `consent-pending` items, when any, come before
    `initialized`, which stays the first item of a run.
  - **Sessions are the origin client's** (section 18, Q50, option (a), decided by
    S103's foreman). The host keeps the session ids each origin client's runs
    reported (the `sessions` table of 7: the `session_id` of each `system/init`
    line, to the origin client's identity, written when step 3 of the control
    protocol passes). `session {resume | fork}` with an id that the table does not
    hold for the origin client is `bad-launch {field: "session", reason}` at the
    call and ends the stream `gone` at apply; `session {new: uuid}` with an id
    the table holds for another identity is refused the same way. `remove` of an
    identity deletes its rows.
  - Whether one session can read another's scratch or run folder is section
    18, Q40, still open. Mods see only ids, so moving the folders (Q40 b)
    changes no interface.
- Picked workspace: canonical, symlinks resolved. Refused: `/`, the home
  folder, the watane home and its ancestors, `~/.claude`, `~/.codex`, `~/.ssh`,
  `~/.aws`, `~/.gnupg`, `~/.config/gh`, `~/.docker`, `~/.kube`,
  `~/Library/Keychains`, the run and scratch trees, and any folder inside one
  of these (the watane home, the credential folders just named, `runs/`,
  `scratch/`); each credential folder is compared in both spellings, as named
  under `$HOME` and canonical (a `~/.ssh` that is a link to `~/dotfiles/ssh`
  refuses both: S103's adversary); compared without case on a
  case-insensitive file system.

### 19.4 HTTPS streams and accounts (H3)

> 0.1.0 compatibility: `https-stream` is available only to legacy mods. 0.2.0: a granted host is reached with `wasi:http@0.3` `send`, linked through wasmtime-wasi-http's `p3` hook with these checks (`spec/design/A1.md`, hook row; `spec/design/S481.md`): the URL is HTTPS; its host is exactly one of the mod's `Http` grants (same reading, port and trailing-dot rules), or it holds a separately approved `HttpAny` grant and the public-address check of 6.8 passes at the actual dial; no redirect is followed; request and response bodies are each bounded to 1 MiB, also when streamed with no declared size (`HttpRequestBodySize`, `HttpResponseBodySize`); the body is read in parts, and a reader that stops early stops the transfer. On direct `wasi:http` requests to either granted path, a mod may set its own `Authorization`, `Cookie` and `Proxy-*` headers except `Proxy-Connection`, which remains forbidden as a hop-by-hop header. All `OpenAI-*` names, `ChatGPT-Account-Id`, `Host`, framing names and non-token names remain forbidden; the legacy list below names only two `OpenAI-*` fields. SSE parsing and the idle timeout are the consumer's and the `wasi:http` request options' responsibility. An account-bound request uses `accounts.send(account, request)` (19.1): the host refuses every mod-supplied `Authorization`, `Cookie` and `Proxy-*` header before adding the credential itself, checks the account's destination rules below, and returns `sending` with `progress` and a `future` of the response, so no mod sees a credential that the host holds. Before handing an account response to the mod, the host strips `Authorization`, `Cookie` and `Proxy-*` from its headers and trailers; direct responses keep them. `wasi:http` is behind `p3`, which is experimental; the host follows its advisories (S434 7, H1). The rest of this section describes 0.1.0 compatibility.

S481: `HttpAny` widens only `wasi:http` direct send. It gives no account or legacy `https-stream` destination. The broad path keeps the direct-request header rule and streaming bounds here, refuses mixed public/local DNS answers and never connects through a proxy or second resolver; TLS still verifies the original URL hostname. A preview holding `HttpAny` needs a scoped fake for every `wasi:http` send, including a URL also covered by a named-host grant; a missing fake refuses without a real request. Outside preview, a named-host request keeps its existing policy even when the broad grant is also held. In debug test routing only, the impossible route name `*broad-test-socket` names the one local TLS fixture socket exempt from the address guard; no such marker exists in a normal build.

For `accounts.send`, sign-out, key removal or withdrawn consent resolves a pending response future with `gone`. Once that future has delivered a `wasi:http` response, cancellation ends its body with `ConnectionTerminated` from `wasi:http`; the completed future cannot change its result.

A lost `Http` grant or a disabled, removed or updated sending mod or origin client cancels a live account request. A pending request is fenced before send. Started I/O or a delivered response body may still finish after `Http` revocation; bytes already sent cannot be undone.

`https-stream.start(request)`; a request (19.6). The request is JSON: `url`,
`method`, `headers`, `body`, `account?`, `idle-s?` (default 90, at most 300).
(agentic-harness TECHNICAL 5.) Stage A4 builds all of it but the account `judge`.

- **The request text** (A4). An object with these fields only; any other field is
  `bad-launch {field: <it>, reason: "unknown field"}`, as is a wrong type, and text that is
  no JSON object (`field: "request"`). A field whose value is `null` is as good as missing.
  `url`: text. `method`: exactly `GET`, `POST`, `PUT`, `PATCH` or `DELETE`. `headers`: an object
  of text values (default none). `body`: text, sent as its UTF-8 bytes (default empty).
  `account`: text. `idle-s`: an integer; **0 or over 300 is `bad-launch {field: "idle-s", reason:
  "an integer from 1 to 300"}`** at the call.
- **Items.** First `{status, headers}`; then one item per server-sent event,
  or per 64 KiB chunk of a body that is not SSE. The exact forms (A4):
  - *First item*: the text `{"status":<n>,"headers":{"<name>":"<value>",...}}`, compact, the
    status as a number, header names in lower case in the order they were first sent, a header
    sent more than once as one entry with its values joined by `, `, every value as sent
    (bytes that are not UTF-8 are replaced). It comes first, before the body is read, so a
    status of 307, 429 or 500 arrives as the same item and the body follows as below.
  - *SSE*: the response is SSE when its `content-type` is `text/event-stream` (parameters and
    case ignored). The item is the event's `data` text: its `data` lines joined by `\n`, one
    leading space of each removed, the bytes as sent. The parser is the WHATWG one (lines end
    in LF, CR or CRLF; a line that starts with `:` is a comment; a blank line ends the event;
    a leading byte-order mark is dropped); an event with no `data` line gives no item, one
    with an empty `data` line gives an empty item, and an event that the stream cut before its
    blank line is dropped. The 4 MiB item limit counts data and inter-line LF bytes.
    An event over that limit ends the stream `failed("a server-sent event is over 4 MiB")`.
  - *Any other body*: items of exactly 65 536 bytes, the last one shorter, whatever the sizes
    of the reads (150 KiB is items of 65 536, 65 536 and 22 528). The rest of the last chunk is
    delivered when the body ends and when the stream ends `idle-timeout` or `failed`.
  - After the last item the stream ends `closed`; the connection is closed.
- **Refused at the call, before a byte leaves** (the `start-error`): a URL that
  is not `https`, with userinfo, or whose host is not exactly one of the mod's granted `Http`
  hosts: `destination`. The host is read as 19.4 reads it (lower case, one trailing dot
  dropped: `API.OpenAI.com` and `api.openai.com.` are the granted `api.openai.com`;
  `api.openai.com..` is not), and the port is part of the grant's text: the URL's port
  `443`, written or not, is the grant `host`; any other port needs the grant `host:port`.
  One parse (the `url` crate) decides the check and the connection; the request leaves with
  `Host: <name>` (or `<name>:<port>`) in lower case, the path and query as parsed, and no
  fragment. The headers `Authorization`, `Cookie`, `Host`,
  `Proxy-*`, `OpenAI-Organization`, `OpenAI-Project`, `ChatGPT-Account-Id`,
  their names compared without case (`host`, `AUTHORIZATION`, `proxy-authorization`),
  and any name that is not an HTTP token (a leading `:` pseudo-header, white
  space, a control character): `forbidden-header(<name as the mod wrote it>)` (S64). A4 adds the
  names that the host's client sets or frames itself, which a mod could use to smuggle a
  second request or an encoding it cannot read: `Content-Length`, `Transfer-Encoding`,
  `Connection`, `Keep-Alive`, `Upgrade`, `TE`, `Trailer` and `Accept-Encoding` (the host sends
  `Accept-Encoding: identity`, so the items are the bytes the server meant). A header value
  with a control character is `bad-launch {field: "headers", ..}`. A body over 1 MiB
  (1 048 576 bytes): `too-large`. With `account: "openai"`, anything but `POST
  https://api.openai.com/v1/responses` or `GET https://api.openai.com/v1/models` (the path
  as parsed, no query, no port): `destination`. The `judge` account has its own
  destination rule below. Any other account value is `destination`. At apply the
  host checks again that the mod is enabled and the hosts still granted, else the stream
  ends `gone` (19.6, At apply: the origin client too).
- No redirects. No retries: a mod decides retries.
- **Idle.** No bytes for `idle-s` ends the stream `idle-timeout`: the connect, the TLS
  handshake, the wait for the response head and each wait for the next bytes of the body each
  get `idle-s` (a response that sends its head and then nothing is `idle-timeout` after
  `idle-s`, its first item delivered). The clock does not run while the host waits for room in
  the stream or for the participant (19.7).
- **The connection.** One connection per stream, `HTTP/1.1` over TLS 1.2 or 1.3 with the
  webpki roots and no client certificate (19.4); the name is the URL's host. Certificate and
  name checks are never off, also under debug-only test routing (19.9: the test root is an added root).
  A connect, TLS or HTTP failure ends the stream `failed("<what>")` (a message that holds no
  token). A connection that the server resets or closes before the response head ends the stream
  `failed("HTTP: connection ended before the response head: <what>")`. A response
  head that fails to parse ends the stream `failed("HTTP: invalid response head: <what>")`.
  **Reading stops while the stream is full** (19.2, In flight and Deferred batch): the
  host pushes an item, and when the push fails `full` it tries again every 5 ms without reading
  the connection, so a consumer that defers makes the server's writes block once the kernel
  buffers are full. Items counted in the budgets of 19.2 are the 64 KiB chunks and the events.
- **Ends.** Any end of the stream (a close, `cancel`, `gone`, the idle clock, the host closing)
  closes the connection at once. A withdrawal of the account consent (19.7) and a sign-out
  (`account_changed`, below) end the live `openai` streams `gone`, and so does the loss of the
  stream's `Http` grant (a `revoke`), a disabled, removed or updated consumer or origin client
  (19.2, Ends), after the catalog write.
- **Account `openai`.** The app runs Sign in with ChatGPT and keeps the tokens
  (app 19.1). The host asks `AccountSource::openai_token` for a fresh access
  token per request and adds `Authorization: Bearer <token>`. Without an app:
  the stream ends `no-app`; without tokens: `no-account`. The consent of
  19.7 is held first. A4 settles the order, all after the apply and before a byte leaves:
  a preview uses the local fake of 19.9 when configured and otherwise ends
  `no-account` (19.7, Previews). A home with no app, or an app whose
  `accounts()` is `None`, ends `no-app` and asks nobody; then the consent of 19.7 (the first
  item `consent-pending`, `consent-refused(what)`); then one call of `openai_token`, whose
  `NoAccount` is `no-account` and `Unavailable(m)` is `failed("account unavailable: <m>")`;
  then the request. The token goes into the `Authorization` header (marked sensitive) and
  nowhere else: not in an item, an outcome or a log, and the mod's headers cannot hold
  one. A sign-out (`Host::account_changed(&Account::OpenAi)`) ends every live `openai`
  stream `gone`.
  OpenAI response headers are passed through and may identify the participant's organization
  or project, while the request still refuses mod-supplied authorization and cookie headers.
  A request body can start work at OpenAI that continues after withdrawal or sign-out and
  uses the participant's plan (spec/TECHNICAL.md 6).
- **Account `judge`** (N10, the human, 2026-11-20). The host keeps the judge's
  key as an account `judge`, as it keeps the OpenAI tokens. The participant
  enters the key and the judge's origin (`https://host[:port]`) in the app, on
  the manager page of that checked provider (app 19.4).
  - Identity: the host uses the identity of the mod executing
    `https-stream.start` (`<publisher>/<slug>`, with the same form as
    `caller.identity()`), compared exactly. The unchecked provider, another
    publisher's mod gets `no-account`. A preview gets `no-account` unless
    the scripted judge of 19.9 is configured.
  - Value: `account` is exactly `openai` or `judge`; any other value is
    refused `destination`.
  - Binding: the OpenAI account origin `https://api.openai.com` is refused
    for `account: "judge"` at the call, before account lookup. Otherwise the
    key is looked up by the caller's identity (`AccountSource::judge`),
    so a caller with no key of its own gets `no-account`. A request with
    `account: "judge"` is refused before a byte leaves (`destination`) unless
    the caller is the provider the key was entered for, the method is `POST`,
    and the URL's origin is exactly the account's origin and is in the
    provider's `[http]`. The origin is compared after one parse, used for both
    the check and the connection: scheme `https`, no userinfo, host
    lower-cased without a trailing dot, the port with 443 as default; the same
    parse decides `[http]`. The host adds `Authorization: Bearer <key>`; no
    redirects. A home with no app or no account source ends `no-app`. With
    an account source and no entered key, the stream ends `no-account`.
  - When: `AccountSource::judge` is an in-process read, so the binding is
    checked at the call (`destination` is the `start-error`); with no key the
    call returns the stream, which ends `no-account`. At apply the host reads
    the account again and checks the binding again; a key that was removed
    or now names another origin ends the stream `gone`, before a byte leaves.
    A development preview reads its fixture account at the same two points
    in place of consulting `AccountSource::judge` (19.9).
  - The parse: `judge_origin(text)` (below) parses an entered origin, and the
    host applies the same rule to the stored origin at each check. It accepts
    `https://host[:port]` and a lone trailing `/`; it refuses any other
    path, a query, a fragment, userinfo, a trailing dot on the host and any
    scheme but `https` (`bad_request`). Its text has the host lower-cased and
    the port only when it is not 443. The app calls it for what it shows
    and stores (app 19.4); the host's check at each request decides where a
    key goes.
  - Lifetime: removing the key (the app calls
    `Host::account_changed(&Account::Judge { provider })`) ends the
    provider's live judge streams, outcome `gone`. Uninstalling the provider
    deletes its file, with the same call; a later mod with the same identity
    starts with no key. Signing out of ChatGPT (`Account::OpenAi`) ends every
    live stream with `account: "openai"` the same way.
  - Scope: the account is bound to the judge's origin (N10), not to one path.
  - Entering the key is the participant's consent for that provider: no
    per-origin-client consent for this account (19.7).
  - **Not protected.** The participant can enter an origin with an unspecified,
    loopback or private IP literal. The request still requires the provider's
    matching, consented `Http` grant. This allows a participant to use a
    self-hosted judge.

In a participant home, the host reaches tokens, keys and the `claude` path
only through this in-process trait, which the app implements and hands over through
`Confirm::accounts` (12.1), on the `Confirm` it gives to `Host::open`
(`Mode::Home { app }`); `Host::open` takes nothing new. No mod sees a
credential.

```rust
pub trait AccountSource: Send + Sync + 'static {
    /// A fresh access token for the account `openai`, refreshed when needed (app 19.1).
    fn openai_token(&self) -> Pin<Box<dyn Future<Output = Result<String, AccountError>> + Send>>;
    /// The key and origin entered for the provider with this identity (`<publisher>/<slug>`).
    fn judge(&self, provider: &str) -> Result<JudgeAccount, AccountError>;
    /// The path of the `claude` program the participant picked (app 19.3).
    fn claude_binary(&self) -> Result<PathBuf, AccountError>;
}
pub struct JudgeAccount { pub key: String, pub origin: String }   // Debug prints no key
/// NoAccount: no sign-in, no key, no program chosen. Unavailable: the entry is there but cannot
/// be used now (a token refresh failed on the network); never read as "not signed in".
pub enum AccountError { NoAccount, Unavailable(String) }          // Debug, Clone, PartialEq
/// An account whose entry changed (app 19.1 sign-out, 19.4 key removed or replaced, uninstall).
pub enum Account { OpenAi, Judge { provider: String } }           // Debug, Clone, PartialEq, Eq; provider: its identity
/// The judge-origin parse (above): the origin text, e.g. "https://judge.example" or "https://j.example:8443".
pub fn judge_origin(text: &str) -> Result<String, HostError>;
// Confirm (12.1) gains, default `None` (a home with no app, a preview, or an app with no accounts):
//   fn accounts(&self) -> Option<Arc<dyn AccountSource>> { None }
// Host gains:
//   pub fn account_changed(&self, account: &Account);   // ends the live streams that used it, outcome `gone`
```

Without an app (`accounts()` is `None`) each use fails `no-app`; an entry that
is absent is `AccountError::NoAccount`, which the host turns into `no-account`;
`Unavailable(m)` ends the stream `failed("account unavailable: <m>")`, so a mod
may retry. `claude_binary` failing `NoAccount` ends a start `no-binary`.
A preview has no participant accounts (19.7). Its fake Claude Code and
development-only scripted OpenAI are in 19.9.

### 19.5 Agent tools (H4)

> 0.2.0: built in A4; until then the code returns a handle id as below. `open` returns `opening {progress, toolset}`; the handle is `resource toolset` (19.1), owned by the origin client and the opening mod, and it never moves: a linked function that would carry it is refused at admission. `call` is async and returns the result directly after the 19.5 authority check; the called mod's task retains its normal nested-call commit and borrowed-authority rules. At most 32 calls may be in flight on one resource or MCP token; the next rejects the whole task as `limit/tool_calls`. The job stream for one live handle and key goes with the streams (19.2). Dropping the resource is `close`; dropping a pending `toolset` future or its opening progress is a stopped request, closes the handle, and cannot persist a late approval. Every `open` refusal, gone result and timeout closes the handle so a later `open` asks again. `consent-pending` is on `progress` (19.7). The consent and function-list rules stay.

(agentic-harness TECHNICAL 6.) `agent-tools.open` and `call` are requests
(19.6); `describe` is a read and `close` acts at once (it only takes away).
The toolsets are those of 10.1; `open` with no toolset, or one that
`toolsets.json` does not hold, fails `not-granted` at the call.

- **Handle.** 128 random bits (32 hex chars), owned by (origin client, opening
  mod); it lives until `close`, the end of either mod, or a withdrawn consent
  (19.7). `open(toolsets)` returns the handle at once; each toolset new for the
  origin client waits for its consent (19.7); while one waits, `describe` and
  `call` fail `consent-pending(what)`, and after a refusal `consent-refused(what)`
  and the handle is closed. `describe` returns the tools of the toolsets as 10.1
  resolves them, with their annotations (below). `call` and `describe` on an
  unknown or foreign handle fail `unknown-handle`; a tool not in the handle's
  toolsets `unknown-tool`. A handle whose `open` has not been applied yet (the
  same chain) is `unknown-handle`.
  The first `describe` or `call` that finds a refusal returns `consent-refused(what)` and
  closes the handle; the next is `unknown-handle`. A handle is the origin client's: a
  `describe`, `call`, `close` or launch of another origin client, or by another mod than the
  opener (`describe`, `call`, `close`), finds `unknown-handle`. When each toolset's consent is
  held at `open` the handle is ready as soon as the call returns. The questions of the toolsets
  that wait go one after the other, on a thread of the host.
- **Token.** One MCP token per handle, 32 bytes, memory only (10.2), made when the handle
  opens, and written to `claude`'s fd 3 (19.3) only once its consents are held. It names the handle's toolsets together and is
  presented on `/mcp/agent` (10.3). A tool's mod sees the caller
  `agent:<handle-name>`: `h` and 30 lowercase hex chars (a `Handle`, 2.3), a
  second random value, never the handle itself.
- **Authority at the run** (review r1 of S103, F1.1, F1.2). A tool runs, from a job or
  from `/mcp/agent` `tools/call`, with the handle's origin client as origin client, so
  every request it makes asks and uses that client's consents, never the tool mod's.
  Just before the tool's call starts, under one read of the catalog, the host decides
  again whether it may run: the handle is live and its origin client still holds the
  consent of each of its toolsets (a withdrawal writes the catalog before it closes the
  handle, so a missing one counts as a closed handle), the tool is in the handle's toolsets
  and in the stored consent list as it stands then, the origin client is the same
  install (identity and generation), and the tool's mod is the install it resolved to.
  Otherwise the tool does not run: a job's item is `{"err":{"code":"unknown-tool",..}}`
  (when the handle, its opener or the origin client is gone, no item: the job's stream ends `gone`, as a live job's does at a withdrawal, 19.7) and `tools/call` answers
  `-32602`.
- **Borrowed authority** (review r2 of S103, F2.1, F2.2). A tool that runs on the handle's
  origin client's authority (a job or a `tools/call` on `/mcp/agent`, and every call nested in
  it) may only do work that ends with that call. So in such a chain the host refuses, at the
  call, each request that would outlive it: `agent-tools.open` fails `not-granted`; and
  `agent-tools.call`, `streams.open`, `claude-code.start`, `claude-code-shell.start`,
  `https-stream.start` and `timers.after` fail the call `not_granted`, so the tool's call ends as any failed call does (a job's item `{"err":{"code":
  "not_granted",..}}`, `tools/call` an error result). Most of these have no such case in their
  WIT. `agent-tools.call` has `not-granted`, but the host still fails the whole call, on
  purpose: a returned case would let the tool go on and commit what it did before, while a
  failed call rolls all of it back. A handle, a stream or a timer therefore
  never carries borrowed authority past the call, and a withdrawn toolset consent leaves none
  behind (19.7). Work on streams and timers that the tool's mod already holds (`push`, `close`,
  `cancel`, `claude-session`, `timers.cancel`) and synchronous calls are unchanged. Outside
  such a chain, `open`, streams and timers are as above and in 19.2 and 19.6.
  > 0.2.0: built in A4. A task on borrowed authority ends that authority at `task.return`. In such a chain the refusal list is `claude-code.start`, `claude-code-shell.start`, `accounts.send`, `agent-tools.open`, `toolset.call`, `agent-access.ask`, `wasi:http` send and `timers.after`. Before `task.return`, the listed host-owned imports and `state.commit` return their 6.7 rule 1 WIT refusal error; the task's call fails `not_granted` and nothing it wrote commits (the tool's own earlier writes roll back; a nested callee's writes committed at its return stand; 0.1.0's reason holds because `state.commit` is refused). After `task.return`, its writes committed at the return and its value stands; each later host import returns a cancellation error while a nested `mods:*` call stays pending under rule 2 (6.6 step 7(b)). The 0.1.0 list above stays until then.
- **Job.** `call(handle, key, tool, args)` returns a stream at once (its consumer is the
  opening mod, its origin client the handle's); the tool runs later as its own top-level
  call with its own budget and the caller of the previous bullet; its result is the stream's
  one item `{"ok": <json>} | {"err": {"code", "message"}}` (`args` that are not JSON: the
  `err` item with code `bad_request`, no call), and then the stream ends `closed`. `close`,
  a withdrawn consent, and the end of either mod end the job's stream `gone`; the
  running call is not interrupted, its result goes nowhere.
- **Known limit** (accepted by the product owner, review r2 of S103, F2.3). A normal update of
  the tool's mod that lands after the dispatch looked the tool up and before the call resolves
  the export can make that call fail with a generic call error (no export, or arguments that no
  longer decode) before Authority at the run decides: the tool still does not run, but a job's
  item carries that error's code instead of `unknown-tool`, and `tools/call` answers it instead
  of `-32602`.
- **Limits** (decided by S103's foreman; host-internal, cheap to undo). At most 32 live
  handles per (origin client, opening mod); an `open` past it fails `not-granted` (no new WIT
  case). At most one consent question waits per (origin client, toolset): a later `open` that
  needs the same toolset waits on that answer instead of asking again, so a looping mod
  can neither spawn questions nor waiting threads without bound.
- **Key.** A live job with the same (handle, key) returns the same stream, also a job that
  the same chain, or another chain in flight, queued. The key is free when the result is
  there. Keys are memory only.
- **Annotations `@parallel` and `@idempotent`** come from the tool mod: a
  doc-comment line of the WIT function (`@parallel`, `@idempotent`); no
  `mod.toml` table (pkg question 21); default false each. They decide order and
  retries (agentic-harness TECHNICAL 9.5, 9.3), never permissions: a tool
  without them is as callable as one with them. `describe` carries them
  (`tool.parallel`, `tool.idempotent`); MCP `tools/list` (10.3) is unchanged,
  since `claude` orders its own calls.
- **Manager functions** are refused in a handle's toolsets by default
  (F-AGENT-4): a handle leaves out the functions of a mod that holds
  `Manage` (a manager, 6.10) unless they are in the functions stored with
  the toolset consent (19.7, `Consent::Toolset.functions`).
- A handle's tools are the union of its toolsets, read from the current
  catalog at each call (10.1), and only those whose names are in the
  functions stored with the origin client's consent for that toolset: the
  participant consented to the functions the words named, not to a name.
  A function the toolset gains later (an entry `<local>:<interface>` after an
  update adds a function, a `set_toolset` that adds an entry) is left out of `describe`, is `unknown-tool` at `call` and
  is not listed on `/mcp/agent`, until a later `open` of that toolset asks
  the consent again with the whole current list; `Granted` then replaces the
  stored list (S65). A name alone does not show that its mod changed: a mod
  that gains `Manage` keeps its function names, and a different mod installed
  under a removed mod's local name has the same names. So `remove` and a
  `grant` of `Manage` drop that mod's names from every stored list (4.4), and
  its functions are asked again like gained ones.
  A question that waits across such a change does not undo it (S103's adversary):
  the host notes a drop counter when it builds the question's list, and at
  `Granted` it leaves out of the stored list, under the catalog lock that writes it, the
  names of each mod whose names a `remove`, a `grant` of `Manage` or an update that grants
  `Manage` dropped since (4.4). The handle is ready with the names the participant saw; the names left out
  are asked again by a later `open`, like gained ones. A toolset left with no function
  stores an empty list and asks nothing.

### 19.6 Requests and timers (H5, H7)

(agentic-harness TECHNICAL 7.)

> 0.2.0: built in A3 for timers, the chain rule and `firing-origin` below; in A4 for requests. Until then the code runs the text below.

**0.2.0 rule** (S434 1.2; C3, C11). An outside effect happens when the call makes it,
as in any program: an awaited `say` reaches `claude` when it returns. Nothing gives
back "an effect happens only if its whole chain commits"; a maker who needs an
effect once gives it a key that the receiver deduplicates. A request is then an
ordinary host import (19.1), not an entry in an outbox. The checks that a catalog
change can falsify stay, as the fences of 6.6 step 6, made where the effect lands.
**Not protected:** a shared workflow owner checks `id-reused` before verifying
the timer origin. A different origin through the same middle mod can test input
guesses for an id or occupy that id; the maker must scope ids when sharing an owner.

**Not protected (S489 review R1.1, #645):** a nested provider trap during durable
replay can leave the caller's refused import parked, so a later call to the same
instance may wait without a bound: after `answer_or_park` parks the import,
`AsyncInstances::answer_blocking` waits at `blocking_recv` with no deadline.
The host keeps that instance and its other work under 6.7 and 19.8. A fix
waits for Wasmtime per-task cancellation; dropping the store would also stop
unrelated work on that instance.

**Not protected (S489 review R1.2):** `watane-durable` assumes one live `run`
future per key. A mod that starts two can drop one and clear the other's
in-memory active marker. The host driver runs one firing per due row.

**Timers** commit with the writes of the invoke that made them: a `timers.after` or
`timers.cancel` is written in the same redb transaction as the writes of the
task that made it, at its commit or at `state.commit` (7), also when a caller
fails later. So a workflow's head and its wake-up timer commit together (Q37 is
replaced by this rule). The 128-byte timer id, the 256 live timers, the 30 days,
the origin client of a row, `timer-sink.fired` (now `async`, so a firing may return
and keep working) and `timers.firing-origin` with the origin checks of HOST-F-73 all
stay as the text below says.

**Requests.** Each of these has an outside effect: `claude-code.start`,
`claude-code-shell.start`, `https-stream.start`, `agent-tools.open`,
`agent-tools.call`, `streams.open`, `timers.after`, `timers.cancel`, and
`claude-session.say`, `answer`, `interrupt`, `compact`. Each returns at once;
its checks that need nothing outside are made at the call; its outcomes
(consent refused, no binary, version too old, a refused value) arrive as the
stream's first item or as `ended`. `streams.resume`, `push`, `close`, `cancel`
and `hand-off` are not requests, but they follow the same chain rule below
(19.2, Commit).

> 0.2.0 Claude `start` and toolset `open` begin after their local validation, before returning their progress stream and future. This lets a guest await consent and the resource in the same async export. The host checks the current grant and install generation when it applies each start. The call chain records these immediate resources; if the starting task traps, is refused or fails its commit, it closes the session or toolset and stops its dependent work before reporting the failure. A successful task leaves the resource live until its owner drops it or a lifecycle or consent fence closes it. The 0.1.0 requests below retain their deferred effect log.

> 0.1.0, removed in A3 (S434 1.2, C3): the chain rule. The timer part goes in A3 and the request part in A4.

- **When applied: with the whole chain.** A request (and a stream effect of
  19.2) goes to the outbox of its invoke. When the invoke succeeds, the outbox
  passes to the invoke that called it, not to the chain: a nested call's
  requests ride with its caller's. When an invoke fails or is rolled back
  (a trap, a limit, an `items` call that returns `defer`), it drops its own
  requests and every request its nested calls passed up to it. Only the
  requests that reach the top-level invoke, and only when that invoke
  succeeds, join the chain effects. The host applies them after the top-level
  invoke has returned and every write of the chain has committed, in order
  with the manage effects, before the events are delivered (6.6 step 6). So a
  request applies only when no call between it and the top of its chain was
  rolled back: a rolled-back call, deferred or failed, and every call nested in
  it, sends nothing to `claude`, opens no stream and leaves no timer, and its
  `timers.after` and `timers.cancel` are made again on redelivery. This rule
  differs from that of writes (Q3: a succeeded nested call keeps its writes
  when its caller fails), of events (9.1) and of manage effects (6.10), which
  a nested call keeps: section 18, Q37.
> 0.1.0, removed in A4 (S434 1.2): "durable first" for requests, the effect log (the outbox of requests and stream effects, `effect_entries`, `effect_bytes`) and the reservations of chains in flight. A write still commits with redb's default durability (7).

- **Durable first.** The host applies a request only after the commit of its
  chain is durable, whatever the durability of other calls (N4, the human,
  2026-11-20: every commit keeps the host's full durability, one fsync per
  write; a per-batch option is not built). redb's default commit (7) is
  that. V8 (15, A1) measures the cost and records it; whether to change this
  is the human's then.
- **At apply** the host checks again that the mod is enabled and holds the
  grant or consent the request needs (the rule of 6.10), and that the origin
  client is installed and enabled with the identity and the install
  generation that the request recorded at its call (19, Terms); a request that fails this ends its
  stream `gone`. Every check that a catalog change can falsify is made again
  where the effect lands, under the catalog lock that the change takes: an
  `Open` and a `HandOff` record the install generation of the mods they name,
  and of the origin client, at their call: a number in the running catalog
  only (not in `installed.json`; a restart ends every stream anyway), given
  to every installed local name when the catalog loads and replaced, by a
  number never used before, at every install, update and removal. A
  recorded generation that is missing fails the check.
  At apply a side updated, removed or reinstalled since (another
  generation), or not enabled, or a consumer that lost the `Call` grant, link
  or provider of `via` (Q46), ends the stream `gone` at once, both sides told;
  a `HandOff` whose target fails this ends its stream `gone`. The other
  effects of 19.2 Commit need no catalog check: `push` and `close` carry the
  producer, `cancel` and `resume` the consumer that the call acted for, and
  the hub acts only if it still holds that stream with that producer or
  consumer (a hand-off in between, even one that gives the stream back, makes
  a stale `cancel` or `resume` do nothing: the stream counts its hand-offs and
  the effect records the count at its call), and every change
  that falsifies their call (disable, update, removal, a lost grant, an
  `Open` or `HandOff` that failed above) ends the stream in the hub first, so
  they find nothing.
- **A call commits whole.** The host-state writes of one invoke commit
  together or not at all (7); a deferred or failed call leaves no write
  behind. So a failed `append` in a mod leaves no chunk written.

**Timers.** Per mod: ids of at most 128 bytes (else `bad-id`), at most 256
live (`too-many`), delays up to 30 days (else `bad-delay`), kept in host
state (7: `timers/<mod>/<id>` → due time and the origin client's identity,
never its local name, so a later mod given the same local name inherits no
timer's authority; and `remove` rewrites each timer that carries the removed
mod to the timer's own mod, so a later mod with the same identity, such as a
local mod with the same slug, inherits none either; 19, Terms; 4.4). `after(id,
delay-ms)` with a live id replaces it; `cancel(id)` removes it (an unknown id
is ignored). When `remove` finds a timer whose owner is not installed, so that its identity is not known, it sets that timer's origin client to the empty text, which no mod has (the timer then fires with its own mod as origin client). The checks (`bad-id`, `bad-delay`, `too-many` counted with the
timers that every chain in flight has queued, 19.2 Commit) are made at the call. The write follows the
chain rule above: the `after` and `cancel` that reach the top-level invoke are
written to the `timers` table in the write transaction of that invoke's
commit (7), together with its state writes; a rolled-back call's timers are
never written. A due timer fires as a
top-level call of the mod's `timer-sink.fired(id)` with caller `host`, fresh
budget, and the stored origin client; one due during downtime fires soon after
the host starts (within the first second). A firing reads its row again
after the mod's call lock is taken: a firing for an id cancelled or replaced
meanwhile (other due time) is ignored, and the origin client comes from that
row. Firings run on one worker per mod with due timers, in due order, and a
firing in progress is never armed again (`enable` reloads the rows; one firing
per row due), and a row that a reload skipped for that reason is armed when the
firing ends. A firing that finds its mod disabled or updated while it waited
keeps its row, and `enable`, an update or the next load arms it; it is no
failure. An async firing consumes its starting row at its first committed
segment. If that segment also commits an immediate replacement for the same
id, the later success or trap of the export leaves the replacement row armed,
even when its due millisecond equals the starting row's. The origin client of
the rows a chain writes is checked again at the depth-0 commit, by identity
and install generation, inside the write
transaction of the rows (after `begin_write`, reading the catalog for a
moment; the catalog lock is not held across the commit or its fsync).
`remove` changes the catalog before it opens the write transaction of its
rewrite, and redb runs one write transaction at a time, so either the commit
runs first and `remove`'s rewrite rewrites its row, or it runs after the
catalog change and sees the origin gone, and writes the timer's own mod. The
`timers` table keeps the identity only. A firing keeps its row when its own
mod is disabled, removed or updated; a nested call of the firing that fails
`disabled` or `no-mod` for another mod is a failure like any other (the row
is deleted). A mod in the `error` state gets no firing; its timers wait, and
the reload after every catalog commit arms them when the error
clears (a removal clears no other mod's error). Timers survive a restart; a kill after the
commit of `after` and before the host arms it loses nothing: the timer is
armed from state at start, and its firing happens once. If a removal was
interrupted after the catalog save, startup deletes rows whose owner is
absent and rewrites a missing origin client to the installed owner. It does
this before arming the rows. A mod that is disabled gets no firing and its
timers wait. A mod that does not export
`timer-sink` gets no firing: at its due time the row is deleted and the host
logs `watane: timer <id> of <local> dropped: no timer-sink`. Removal of the mod deletes its
timers (the no-`timer-sink` delete checks, in its own write transaction,
that the install it read is still current and still lacks the export; an
unchanged reinstall of a mod in the error state loads its component like an
update). Streams and jobs are memory only (19.2): after a restart their
requests are gone, and the mod that wants them again starts them from a
fired timer or a call.

`timers.firing-origin()` (19.1) is a pure read of the result of the origin
check of HOST-F-73. It returns `some(identity)` in the top-level
`timer-sink.fired(id)` invocation of the mod that owns the timer. The
identity is the mod identity defined in `spec/TECHNICAL.md` 3, already
resolved for this firing's chain. The host takes it from the same resolution
that sets the chain's origin client, after taking the mod's call lock and
rechecking the timer row and origin client. The read is stable within that
invocation. Calls through a call link and timers armed during the firing
carry the same origin through the existing checks, including at the
depth-0 commit. The read gives no live status or guarantee that the origin still
passes the checks when a request lands. A firing ignored because the timer
was cancelled or replaced never enters `fired`.

If the stored origin is installed and enabled at resolution, the read
returns that origin's identity. If the stored origin is missing or disabled,
the existing fallback makes the timer's own mod the origin and the read
returns that mod's identity. A removal rewrite, including one completed
at startup, likewise yields the timer owner's identity. The read gives no
previous origin, local name, generation or reason for fallback. It returns
`none` in every other invocation, including calls nested under the firing,
even a re-entry into the timer's own mod. It takes no timer id and reads no
other timer. The firing's caller stays `host`.
For example, if X calls M and M calls Z, Z sees M as its immediate
caller. A timer that Z arms in that chain can reveal X's identity when it
fires. The returned text is data.
The host accepts no origin override and still checks grants, consents and
the origin client at apply.

A mod's own page calls that mod with immediate caller identity `page` and the
mod's installed identity as the origin client. A timer it arms keeps that
origin across restart. If the mod itself is removed, its timers are deleted;
if disabled, its timers wait. Thus a firing of its own timer cannot use the
missing-origin fallback to impersonate a page-owned run (S434 4.2). A page
of another mod has no route to this mod's page channel; through a Call link
the immediate caller is a mod, whose origin can still fall back.

The host adds no startup callback. A durable timer set during a call
carrying the intended origin client can deliver work after restart through
the same `fired` export and resolution. This path gives no startup delivery
for work without an armed timer.

For owner-scoped recovery, a mod can tie the timer id to the expected owner
in its own state when it arms the timer. It starts owner-scoped work only
when the resolved origin matches that owner and its own checks allow the
work. With a mismatch or no firing origin, it can do
local cleanup or wait for an ordinary call carrying that owner's authority.
A startup pass running for another owner cannot use the stored identity to
choose the origin of a new timer or request.

### 19.7 Consents

(agentic-harness TECHNICAL 8.) A consent is the participant's answer in the
app. Workspace, account and toolset answers are kept by the host with the
grants. Profile answers are ephemeral and the kernel records their effect.

| Consent | Asked when | Kept for |
|---|---|---|
| Workspace | a launch names a folder new for the origin client and the mod whose request waits | (origin client, via, folder) |
| Account | an `https-stream` with `account: "openai"` new for the origin client and the mod whose request waits (`judge` asks none: entering its key is the consent) | (origin client, via, account) |
| Toolset | `agent-tools.open` with a toolset new for the origin client, or whose current functions are not all in the stored list (19.5) | (origin client, toolset), with the functions named |
| Profile manager, access, change | `agent-access.ask` from the calling mod's own page channel (19.1) | Nothing in the host; a granted `manage` stream is a live lease |

> 0.2.0: built in A4; until then the code tells `consent-pending {what}` as the first item of the stream. `consent-pending(what)` is sent once, on the `progress` stream of the start, of `accounts.send` or of `agent-tools.open` (19.1), while a consent waits (HOST-F-68). After a `Deny` the future resolves with `consent-refused(what)`. A consent withdrawn ends the dependent work through the fences (6.6 step 6) and closes the dependent resources. The account consent is asked by `accounts.send` with `account: "openai"`.

`agent-access.ask` accepts `manage`, `allow(client, profile, reach)`,
`store(profile, text)` and `remove(profile)`. `client` is `page` for the
caller's own page or the installed identity of another mod. An absent,
disabled or self client is `no-mod`. A call other than a direct top-level
call from the calling mod's own page is `not-page`. The question is bound to
the host-owned channel connection (8.4). `profile` matches
`[A-Za-z0-9._-]{1,64}`. `reach` and `text` are any string of at most 4096 bytes.
The host filters no characters, so newlines, control and bidirectional characters
can affect the layout of a consent question. Invalid names or overlong text give
`too-large`. Four open questions per calling mod
include granted `manage` leases; a fifth is `too-many`.

The request applies after a durable commit. It opens a host-produced stream
consumed by the caller. Grant pushes one `{"type":"granted"}` item then ends
`closed` for `allow`, `store` and `remove`. `manage` stays open until the
participant chooses End in the app, its page channel closes, or 30 minutes
after grant, then ends `closed`. At the 30-minute deadline, the stream closes, though its access entry may remain listed until the guest drops the stream. Refusal or 600 seconds without an answer
ends `consent-refused("manage")`, `("profile:<client>:<profile>")`,
`("store:<profile>")` or `("remove:<profile>")`. Closing the page channel
or changing an installation named by an open `allow` question refuses it.
`streams.cancel` withdraws the question or lease. A preview or a home with
no app refuses immediately unless dev configured a fake answer for that
kind. The host stores no profile answer in `installed.json`.

The app uses `Host::profile_manager_leases(&self) -> Vec<(String, String)>`
to list live `(connection, pairing code)` leases and
`Host::end_profile_manager(&self, connection: &str)` to end them. Dev uses
`Host::set_fake_agent_access(&self, kind: &'static str, answer: ConsentAnswer)`
for preview questions. It ignores an unknown kind and a non-preview home.

`caller.connection()` is a pure read with no grant. It returns the ID of
the current page channel only when the immediate caller is `page`; all
other callers get `none`. The host creates 128 random bits for each channel
and never accepts an ID from a call message. The manager's pairing code is
the first six RFC 4648 base32 characters (upper case, no padding) of the
SHA-256 of that connection ID.

- **Storage.** The first three kinds only: in `installed.json` on the record of the origin client (3.3,
  `consents`), shown and withdrawn like grants (4.4). A workspace and an account
  consent name `via`, the identity (pkg 4.1) of the mod whose request waits (the
  provider), so a consent given through one provider is not reused by another, nor
  by a mod in the middle that holds its own grant (section 18, Q38, option (b),
  answered by the human, 2026-11-24). A toolset consent names no `via`: its handle is the
  origin client's own (19.5). The words, the consent view and the choice belong to
  the app (app 19.2).
- **Asking.** When a request needs a consent not held, the host calls
  `Confirm::consent` (12.1), the one method for the persistent consents and
  the three ephemeral profile question kinds, when it
  applies the request. `Granted` is stored and the request goes on; `Refused`,
  or no answer in 600 s, ends the request `consent-refused(what)`. The host
  drops the future when the request's stream ends or its handle closes first
  (a withdrawal, a cancel, the mod's end); the app reads a dropped future as
  a withdrawn question. A preview and a home with no app refuse at once.
  `ConsentRequest` carries what the app's words need (agentic-harness
  TECHNICAL 8; app 19.2): `origin` is {origin client}, `via` is {provider}
  (the mod whose request waits), the consent's `folder` is {folder},
  `profile` is the launch's `profile` (19.3) or none, and `functions` are
  {functions}. For profile questions, the `Consent` variant carries the
  manager code, the client's installed identity with profile and reach, or
  the profile with proposed change text (`None` for removal).
- **Origin client.** As in the terms above: carried by the host with the
  chain, never read from a request field.
- **While a consent waits,** a request's requester gets the item
  `{"type":"consent-pending","what":"<what>"}` once on the request's stream
  (`agent-tools` as 19.5 says); `what` is `workspace:<via>:<folder>`,
  `account:<via>:openai` or `toolset:<name>`, the same in `consent-refused(what)`
  (`<via>` the identity, which holds no `:`; the folder is the rest of the text).
- **Withdrawal** (`Host::withdraw_consent`, errors: `no_mod` for an unknown mod, `bad_request`
  for a consent the mod does not hold, matched by the `what` key) ends the dependent streams (outcome `gone`) and closes the
  dependent handles (19.5), at once, also inside a running chain (Q24).
- **Previews** refuse both grants and both accounts, and dev's fakes stand in
  (W5; agentic-harness FUNCTIONAL AGT-F-31): a preview never runs the
  participant's `claude`. It links `claude-code` and `claude-code-shell` as it
  grants any declared grant, but a start there runs only the program given by
  `Host::set_fake_claude` (19.9; dev's `fake-claude`), else ends `no-binary`;
  every participant `account` use ends `no-account` (19.9 supplies a development fake);
  every consent is refused (Asking), so
  a preview's `fake-claude` runs only in a scratch workspace (19.3).

```rust
// Debug, Clone, PartialEq, Eq, Serialize, Deserialize; JSON {"kind":"workspace","via":"…","folder":"…"} etc.
// Display and parse(&str) -> Result<Consent, HostError> use the `what` text: "workspace:<via>:<folder>",
// "account:<via>:openai", "toolset:<name>" (the key by which the app lists and withdraws a consent;
// `functions` is not part of the key). Toolset.functions: the `<local>_<interface>_<function>` names
// of the ConsentRequest that was Granted, sorted, less those that `remove` or a `grant` of `Manage`
// dropped since (4.4); a handle reaches no other (19.5).
pub enum Consent { Workspace { via: String, folder: String }, Account { via: String, account: String }, Toolset { toolset: String, functions: Vec<String> } }
pub struct ConsentRequest {            // Debug, Clone, PartialEq
    pub origin: LocalName,             // the origin client: {origin client}
    pub via: LocalName,                // the mod whose request waits (a provider, the kernel): {provider}
    pub consent: Consent,              // Workspace: {folder}, canonical
    pub profile: Option<String>,       // Workspace only: the launch's `profile` (19.3): {profile}
    pub functions: Vec<String>,        // Toolset only: the `<local>_<interface>_<function>` names it opens: {functions}
}
pub enum ConsentAnswer { Granted, Refused }
// Confirm (12.1) gains, default `Refused`:
//   fn consent(&self, request: ConsentRequest) -> Pin<Box<dyn Future<Output = ConsentAnswer> + Send>> { .. }
// Host gains:
//   pub fn withdraw_consent(&self, local: &LocalName, consent: &Consent) -> Result<(), HostError>;
//   (matches the stored consent by its `what` key, never by `==`: `Consent::parse("toolset:t")`
//   has no functions, and it withdraws the stored toolset consent `t` whatever its functions)
// InstalledMod gains: #[serde(default)] pub consents: Vec<Consent>;
```

### 19.8 Errors

The codes the host returns in this layer (agentic-harness TECHNICAL 12).
Every error carries a message that names the cause.

| Code | Where | Meaning |
|---|---|---|
| `not-yours`, `unknown-stream`, `full`, `too-large` | `streams`, starts | 19.2 |
| `consumer-failed`, `idle-timeout`, `replaced`, `lagging`, `gone` | stream outcomes | 19.2, 19.4 |
| `bad-launch {field, reason}` | `claude-code`, `claude-code-shell` | a value outside its grammar (19.3) |
| `no-binary`, `version {found, need}`, `mismatch {field}` | stream outcome | 19.3 |
| `slash-command`, `unknown-ask`, `not-allowed-here` | `claude-session` | 19.3 |
| `consent-refused {what}`, item `consent-pending {what}` | any request | 19.7 |
| `destination`, `forbidden-header`, `too-large`, `no-app`, `no-account` | `https-stream` | 19.4 (`no-app`, `no-account` as stream outcomes) |
| `not-granted`, `unknown-handle`, `unknown-tool` | `agent-tools` | 19.5 |
| `too-many`, `bad-id`, `bad-delay` | `timers` | 19.6 |
| `not-page`, `no-mod`, `too-large`, `too-many` | `agent-access` | 19.7 |
| `not-owner`, `not-direct` | the providers' answers, carried by `start-error` and `session-error` of `claude-types` | the host never returns them itself; `not-owner`: the caller is not the kernel; `not-direct`: the stream is not handed to the caller (agentic-harness TECHNICAL 2.2, 10) |

> 0.2.0: built in A4. The errors that go with streams (`unknown-stream`, `full`, `consumer-failed`, `idle-timeout`, `replaced`, `lagging`) go with 19.2. Each interface gains a cancellation error that a task gets when the host cancels its work (6.6 step 7): `cancelled` in `session-error`, `tools-error` and `access-error`, and `gone` in a start's error and in `accounts`' `error`. `agent-tools` gains `not-yours` for a resource used outside its owner; a linked function carrying `toolset` is refused at admission (19.1). `unknown-handle` goes with the handle id. `limit`/`handles` is in 6.7.

`bad-delay` is the host's own: agentic-harness TECHNICAL 12 names no code for
a delay past 30 days (7 sets the limit), so the host refuses it at the call
rather than clamp it.

### 19.9 Fakes and test hooks for tests and previews

dev's fakes (dev 18; dev 17, question 16) stand in for `claude`, OpenAI and a
judge. The settings below keep the fakes out of a participant home's
production path. `test-streams` serves only host's own A1
tests (last item); it also holds `Host::hold_agent_runs`: every run of an agent's tool (a job or
a `tools/call`) waits, just before the host reads its authority (19.5, Authority at the run) and
before it takes the tool mod's call lock, until the hold is released; `AgentHold::waiting()` counts
the runs that wait and `finished()` the runs that ended, denied or not. It gives the tests of the
review r1 of S103 a gate in place of a sleep.

- **S460 Harness reader fakes.** An offline Harness call that configures
  `watane:host/reader-stream` may attach to a synthetic page connection.
  The synthetic reader ends before the Harness drains the returned stream;
  the attachment has an empty finite `body` stream. An unfaked later
  `write` returns `reader-gone`, and `reader-ended` returns `reader-gone`.
  `write` and `reader-ended` use their configured exact WIT result JSON,
  for example `{"write":{"err":"timed-out"},"reader-ended":{"ok":"reader-gone"}}`.
  Invalid result JSON fails the contract call. This synthetic connection
  exists only when the Harness provides fakes; the production page path
  checks the host's live connection table.

- **Profile answer fakes.** `Host::set_fake_agent_access(kind, answer)` accepts
  `profile-manager`, `profile-access` and `profile-change` in a preview.
  It ignores an unknown kind or a non-preview host. The matching
  `--fake-profile-*-answer allow|deny` flags require `--preview`.

- **The preview's `claude`.** `Host::set_fake_claude(program)` names the
  program that a preview runs for every `claude-code` and
  `claude-code-shell` start, under all the rules of 19.3 (arguments, stdin,
  `initialize`, `init`). Outside a preview it fails `bad_request` and
  changes nothing. With none set, a preview's start ends `no-binary`. The
  program `watane` takes it as `--fake-claude <path>` after `--preview`
  (12.2); `watane-dev serve` passes the `fake-claude` it linked into
  `<P>/claude/` (dev 18.4). Tests in a participant home give the path through
  their fake `AccountSource::claude_binary` instead.
- **Scripted OpenAI in a development preview.** In Unix development builds with debug
  assertions, `watane --preview <dir> --scripted-openai <program> [--openai-script <file>]`
  starts the S111 `scripted-responses` program after the preview home opens
  and before the ready line. Both flags require preview mode. The script is
  optional and requires the program flag. The host starts the program with
  a cleared environment and stops it on shutdown or startup failure.
  The program's ready line (dev 18.3) supplies a nonzero IPv4 localhost
  socket address and the TLS root. The host binds the fake account only to
  the OpenAI requests already checked by 19.4. It connects to that socket
  using only the fake root and still verifies the TLS name. It uses a
  fixture token from the script, or `watane-preview` by default. It neither
  asks for consent nor consults an account source for those requests.
  A fake failure ends the stream without retrying a public address.
  The setting lives in memory and real homes refuse it, including a home
  named with `--preview` (3). Release builds compile out the flags and the
  setting, including when debug assertions are enabled in the release
  profile. The app has no entry point to configure it. The CLI reports
  errors from configuring or starting the fake with the prefix
  `scripted OpenAI:`.

  A script with at least one play also configures a preview judge account.
  The host takes the judge's nonzero IPv4 localhost socket and its origin
  `https://judge.test` from the same program's ready line. It takes the
  fixture key from `judge_key` or uses `watane-preview-judge`. Both fixture
  credentials must be nonempty and contain only printable ASCII without
  spaces. The installed
  mod still needs a matching granted `Http` host and its request passes
  19.4 at the call and at apply. Only the account lookup uses the fixture
  instead of an app account. The request retains the checked host for
  TLS and HTTP and uses only the program's TLS root and loopback socket.
  A failure never falls back to a public address. The host's startup ready
  JSON exposes `judge_origin` when this binding exists. It omits the field
  when there are no plays and never includes the fixture key.

```rust
#[cfg(all(unix, watane_dev_profile, debug_assertions))]
impl Host {
    pub fn set_scripted_responses(
        &self,
        address: std::net::SocketAddrV4,
        root_pem: &str,
        token: String,
        judge: Option<(std::net::SocketAddrV4, JudgeAccount)>,
    ) -> Result<Option<String>, HostError>; // the canonical judge origin, when configured
}
```

- **Test routes** (debug builds only; host 1). `Host::set_test_net(TestNet)` makes `https-stream` and account HTTP connect a
  request whose host equals a route's name to the route's local address,
  with TLS for that name, and trust `root_pem` besides the webpki roots.
  The route changes only where the TCP connection goes: the TLS name, the `Host` header and every
  check of 19.4 stay those of the URL. Every check of 19.4 runs on the URL as the mod wrote it,
  unchanged: the `Http` grants, the `openai` endpoints, the judge binding and its parse. With no
  `set_test_net` a name connects to the real name, by the
  system's resolver (a unit test of `https_stream.rs` shows it). `set_test_net` again replaces
  the routes. A route belongs to the streams that start after it.
  `ScriptedResponses` gives the addresses (`responses_addr`, `judge_addr`)
  and the root (`ca_pem`). `dev/tests/it/scripted_host.rs` is the example: a home with a `Confirm` whose
  `accounts()` is a fake `AccountSource`, `set_test_net` with both addresses, and the `https`
  fixture installed from `host/tests/fixtures/mods/https`; the first account request of an origin
  client also records a `consent-pending` item (19.7) before the head. Other test crates use a
  debug build of the host. Release builds do not compile these hooks; the
  `watane_dev_profile` and `debug_assertions` cfgs must both be true.

```rust
impl Host {
    /// A preview only (else `bad_request`): the program run in place of `claude` (dev's `fake-claude`).
    pub fn set_fake_claude(&self, program: &Path) -> Result<(), HostError>;
    #[cfg(all(watane_dev_profile, debug_assertions))]
    pub fn set_test_net(&self, net: TestNet);
}
#[cfg(all(watane_dev_profile, debug_assertions))]
/// Debug, Clone. `routes`: ("api.openai.com", 127.0.0.1:port) and the judge host; `root_pem`: one PEM certificate.
pub struct TestNet { pub routes: Vec<(String, SocketAddr)>, pub root_pem: String }
```

- **Test streams** (feature `test-streams`, off by default; host 1; stage
  A1). The A1 tests (13.2) need a producer of host streams before H2 to H4
  exist, a consumer that takes nothing, a clock they control, and the
  writer's numbers for the budgets. The feature gives them; no mod, page or
  tool reaches it, and the release builds never hold it (`cargo tree -e features -i
  watane-host --workspace --edges normal` names no
  `test-streams`). Host's own tests enable it by a
  dev-dependency of the crate on itself:
  `watane-host = { path = ".", features = ["test-streams"] }`.
  - `Host::test_stream(consumer)` opens a host stream as a host start does
    (19.2: the consumer's limit of 32, `full`; origin client the consumer
    mod), applied at once (no chain). `TestConsumer::Mod(local)` makes the
    mod its consumer (it must export `stream-sink`, else `not-yours`);
    `TestConsumer::Held { origin }` makes a host-side consumer that takes no
    batch until `TestStream::take` (a consumer that "never takes and does not
    defer"); each held stream is a consumer of its own (no limit of 32), and
    its queued bytes count against the origin client named by `origin` (an
    identity text, 19, Terms) and the host, so a test can fill an origin
    client's 128 MiB and the host's 512 MiB without a mod per origin.
  - `TestStream::push` queues one item under every rule of 19.2 (in flight,
    byte budgets, `too-large`); `paused()` is true while the host has stopped
    reading this source (in flight past its limit, or deferred), the "stops
    reading its source" of 19.2; `close(outcome)` closes it as a producer;
    `ended()` is the outcome the producer side got, once it ended.
  - `TestStream::deliveries()` lists every `items` call made for the stream,
    in order: the numbers of its batch and how it came back (`Taken`,
    `Deferred`, `Failed`). It is the oracle of "counted deliveries".
  - `Host::test_stream_deferred_and_full(id)` reads whether the stream is
    deferred and its writer is waiting for room. The loopback HTTPS test
    uses it to synchronize resume with backpressure.
  - `Host::test_pending_hand_off(id)` reads whether an in-flight chain has
    queued that stream's hand-off. The disable test waits for this effect
    instead of guessing when a spawned call reaches it.
  - `Host::set_test_clock(TestClock)` replaces the clock of the lag clock and
    the deferral backstop of 19.2 (not the
    timers of 19.6, which tests wait for in real time); `TestClock::advance`
    moves it, and the host checks the stream clocks at each advance.
  - `Host::test_stats()` reads the counters of the state writer (7) since
    open: commits, the wall time spent in them (redb commit, fsync included), and
    the part of both that the host's own writes made (every commit of `state.rs` that is not a
    mod's transaction: timer writes, the scratch rows added, deleted or removed, the generation, a removed mod's state;
    the rest are the mods' transactions),
    and the state bytes read and written by calls (keys and values through
    `state`, host tables excluded). The load test of A1 takes the writer
    busy share and the state bytes written per item from two readings.

```rust
#[cfg(feature = "test-streams")]
impl Host {
    pub fn test_stream(&self, consumer: TestConsumer) -> Result<TestStream, StreamError>;
    pub fn test_stream_deferred_and_full(&self, id: &str) -> bool;
    pub fn test_pending_hand_off(&self, id: &str) -> bool;
    pub fn set_test_clock(&self, clock: TestClock);
    pub fn test_stats(&self) -> TestStats;
}
#[cfg(feature = "test-streams")]
pub enum TestConsumer { Mod(LocalName), Held { origin: String } }
#[cfg(feature = "test-streams")]
/// Debug, Clone, PartialEq: the WIT `stream-error` (19.1).
pub enum StreamError { NotYours, UnknownStream, Full, TooLarge }
#[cfg(feature = "test-streams")]
/// Debug, Clone (shares the clock); starts at the real now.
pub struct TestClock { /* private */ }
#[cfg(feature = "test-streams")]
impl TestClock { pub fn new() -> TestClock; pub fn advance(&self, by: Duration); }
#[cfg(feature = "test-streams")]
pub struct TestStream { /* private: the stream id and a Weak of the host */ }
#[cfg(feature = "test-streams")]
impl TestStream {
    pub fn id(&self) -> &str;                               // 32 hex chars
    pub fn push(&self, body: &[u8]) -> Result<(), StreamError>;
    pub fn paused(&self) -> bool;
    pub fn close(&self, outcome: &str);                     // the outcome in the JSON of 6.9, e.g. "closed"
    pub fn ended(&self) -> Option<serde_json::Value>;       // the outcome in the JSON of 6.9
    pub fn take(&self) -> Vec<(u64, Vec<u8>)>;              // `Held` only: takes every queued item
    pub fn deliveries(&self) -> Vec<Delivery>;
}
#[cfg(feature = "test-streams")]
#[derive(Debug, Clone, PartialEq)]
pub struct Delivery { pub seqs: Vec<u64>, pub answer: DeliveryAnswer }
#[cfg(feature = "test-streams")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DeliveryAnswer { Taken, Deferred, Failed }
#[cfg(feature = "test-streams")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TestStats { pub commits: u64, pub commit_time: Duration, pub host_commits: u64, pub host_commit_time: Duration, pub state_bytes_read: u64, pub state_bytes_written: u64 }
```
