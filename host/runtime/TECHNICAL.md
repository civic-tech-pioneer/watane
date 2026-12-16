# host runtime: technical specification

How the runtime capability of `host` works today: running mods: the engine, limits, the linker and host interfaces, the call algorithm, state, events and collects, and the contract harness. It realises the requirements of
[FUNCTIONAL.md](FUNCTIONAL.md). Its sections keep their numbers in `host` (2.5, 2.6, 6, 7, 9), so a `TECHNICAL n.m`
citation anywhere in `host` resolves without naming this file; [the index](../TECHNICAL.md) maps each
number to its capability.

## 2.5 Runtime and tools types

Realises: – (the public types of sections 6 and 10)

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

## 2.6 Harness (contract tests for `dev`)

The contract Harness enables state observation in its disposable host.
`take_state_await_warnings() -> Vec<StateAwaitWarning>` drains observations;
each item has `key: String`, `awaited_call: String` (the import interface
without version, followed by its function), and `commit_only: bool`. A key
read before an async package call and written (put or delete) later in the
segment is reported once per key. An overlay of that key at the call permits
only the commit-before-call repair. Observation is enabled only in the Harness. The read snapshot and
first-read conflict baseline remain unchanged across calls (section 7).
Async `watane:host/*` imports are not marked by this package-call check.

Realises: HOST-F-19, HOST-F-48, HOST-F-56

An async stream fake with an empty chunk is refused as `fake stream chunk must not be empty`; a finite stream may contain nonempty text or hex chunks.

```rust
/// Interface without version ("mods:shelf/items") -> function -> JSON result.
/// a collect is faked under the mod's own outlet ("mods:menu/menu").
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
pub struct Outcome { pub value: Value, pub events: Vec<EventRecord>, pub manages: Vec<ManageRecord>,
                     pub requests: Vec<RequestRecord> }
#[derive(Debug, Clone, PartialEq)]
pub struct EventRecord { pub interface: InterfaceName, pub function: String, pub args: Value /* object by name */ }
/// a reduction or request of `watane:host/manage` (6.10), e.g. "disable", {"local":"weather"}.
#[derive(Debug, Clone, PartialEq)]
pub struct ManageRecord { pub function: String, pub args: Value /* object by name */ }
/// a request of 19.6 (e.g. "timers.after", {"id":"t","delay-ms":5}); same shape as `ManageRecord`.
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

the import `watane:host/manage` is faked as 6.10 says, under
the `Fakes` key `watane:host/manage`; its reductions and requests are
recorded in `Outcome.manages`.

a collect of the mod under test returns the JSON of its fake as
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

## 6. Runtime

Realises: HOST-F-6, HOST-F-7, HOST-F-9, HOST-F-10, HOST-F-31, HOST-F-34, HOST-F-80, HOST-F-81, HOST-F-82, HOST-F-83, HOST-F-84, HOST-F-85

### 6.1 Engine

One `wasmtime::Engine` per host:
`Config::new().epoch_interruption(true).wasm_component_model(true).wasm_component_model_async(false).max_wasm_stack(1 << 20)`.
Components are compiled from `logic.wasm` at open and at install. No
compiled artefact is written to disk. A component using component-model async,
including an async export, future or stream, is refused as `invalid_mod` at load.

The engine rule above is for 0.1.0 mods; the 0.2.0 engine below is for 0.2.0 mods.

**0.2.0 engine** (`spec/design/A1.md`). wasmtime `=51.0.1` with the features
`component-model-async` and `task-group-hook`. The engine turns component-model
async on explicitly; epoch yields are not used (6.3). The guest target is
`wasm32-wasip3`. `wasi:http@0.3` comes through wasmtime-wasi's `p3` feature,
which its documentation calls experimental. The human chose to follow its
advisories and to move to each release that fixes one. A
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

**0.2.0 limits** (F-RUN-3 keeps its id). `memory` is 64 MiB for each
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
`effect_entries` and
`effect_bytes` apply to 0.1.0 mods only (19.6).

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

The long-lived store and per-mod driver below are for 0.2.0 mods.

**0.2.0 duration** (I2). There is still no fuel or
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
/// ("host" for the host's own calls).
interface caller {
  who: func() -> string;
  /// the caller's identity: "<publisher>/<slug>", "local/<slug>",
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

/// the management of mods (W35). Importing it is the grant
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
  /// Open or focus the page of a mod. Gives no authority.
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

The agent layer adds the interfaces `streams`, `claude-types`, `claude-code`,
`claude-code-shell`, `claude-session`, `https-stream`, `agent-tools`, `agent-access`,
`timers` and the host-only exports `stream-sink`, `stream-producer` and
`timer-sink` to this package, written in 19.1; the `grant` variant above
gains `claude-code` and `claude-code-shell`, as pkg's `Grant` does.

`delete` is a proposal to spec §4. `manage` is 6.10. It joins the package at `0.1.0`: an interface added to a
package that mods already copy changes no import of an existing mod,
and pkg accepts only `watane:host@0.1.0` (pkg 4.7). A mod that imports
`manage` on a host without it is refused at its plan by pkg (rule
`import`), so it never half-runs.

> For a 0.2.0 mod, the table below holds; the table above links `watane:host@0.1.0` mods.

**0.2.0 package** (C1). The contract is `watane:host@0.2.0`, a clean
break. The host accepts components that import `watane:host@0.2.0`, async included, beside
`0.1.0` (spec 4; pkg 4.7). The interfaces (the WIT of the
agent ones is in 19.1):

| Interface | In 0.2.0 |
|---|---|
| `refusal` | new type-only interface; its closed `code` names each `CallCode` and `limit` kind (6.7, 19.1) |
| `state` | kept; gains `commit` and `state-error::conflict` (7); each function has a WIT error result (6.7) |
| `caller`, `host-info`, `env`, `manage`, `picked-folder`, `followed-keys`, `followed-read` | kept |
| `identity-sign` | kept; `sign` becomes `async` (it waits for the person) |
| `timers`, export `timer-sink` | kept; timers commit with the writes of their invoke (19.6); `timer-sink.fired` becomes `async` |
| `streams`, exports `stream-sink`, `stream-producer` | none for a 0.2.0 mod (19.2) |
| `claude-code`, `claude-code-shell`, `claude-session`, `claude-types` | `start` returns `starting`; `resource session` (19.1) |
| `https-stream` | none for a 0.2.0 mod; `wasi:http@0.3` `send` for granted hosts, `accounts.send` for accounts (19.4) |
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
| agent interfaces (19.1) | `streams`, `claude-session`, `agent-tools`, `timers`: `func_new` of 19.2, 19.3, 19.5, 19.6, no grant check; `agent-access` restricted to `mods:agent` by pkg and runtime, 19.7; `claude-code`, `claude-code-shell`: each function first checks its grant, else `not_granted` (the stub of W9); `https-stream`: 19.4; in a `Harness`, the fakes of 19.1 |
| `watane:host/manage` | `func_new` for each function of 6.10; each first checks the `Manage` grant, else `not_granted`; in a `Harness`, the fakes of 6.10 |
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
not bind to the old import.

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
an already running chain.

> For a 0.2.0 mod, the text below holds; the table above is for a 0.1.0 mod.

**0.2.0 linker** (`spec/design/A1.md`). The engine has component-model
async on. A host import that waits (`identity-sign.sign`, the `claude` and
`session` methods, `accounts.send`, `toolset.call`, `agent-access.ask`, a
nested call to an async export, an async own outlet) is linked with
`func_new_concurrent`; every other
import with `func_wrap`. A plain sync WIT import whose host code blocks
(a sync function that waits for the app) uses `func_wrap_async`: the wasmtime probe (`spec/design/A1.md`) shows that
`func_wrap_concurrent` fails to link on a plain `func`, and that a sync export
blocked there still holds its instance. The grant checks, the catalog reads at
every call and the rule that authority is read from the current catalog at each call do not change. The list of interfaces is the table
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
the library may capture its own identity as the resolved origin;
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

The per-task context below is for 0.2.0 mods.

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
   the outbox to the chain effects (its requests and stream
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


> For a 0.2.0 mod, the 0.2.0 call algorithm below holds; the algorithm above, with one call at a time per mod, is for a 0.1.0 mod.

**0.2.0 call algorithm** (I2, C2). Steps 1 to 3 of the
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
   A commit made after the root call returned starts its own delivery
   drain off the guest actor thread. The finished call's job remains the
   ordering context, with the emitter's usual delivery order (9.2). A later
   call may observe that the guest task group has finished before this commit.
   Wasmtime can reuse a finished group's ID for another call; the host keeps
   the old frame under its own call identity until its return commit completes.
   Only the current owner of a group ID supplies that group's imports. If the
   call's frame is nevertheless absent, it fails with `internal` without ending
   the instance or another call.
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
   checks still apply.
   An owned `wasi:http/types@0.3` request or response moves between stores as
   a `wasi:http` host resource, including inside a wrapper. The sender's
   table entry is removed; the receiver gets a new entry. The source store
   pumps a streamed body while the receiving store reads it. Conversion into
   the receiving store applies its forbidden-header filter and 2 MiB bound.
   While a moved body is in flight, disabling the source mod or ending its store makes the reader get
   `connection-terminated` even if the source already closed its writer; data not yet read is lost.
   The sender's request options are discarded. The receiving mod may build a
   new request with its own options; sending the moved request unchanged uses
   default transport timeouts. Its network grant is checked at `send`.
   Other host resources are admitted only as the owned Ok of a provider export's
   top-level `result<session,E>` (with no host resource in E). The host and pkg
   refuse every other host resource shape at link admission; the allowed hand-off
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
   A pipe carries no host resource except the body inside a moved HTTP request
   or response: pkg and the host refuse other such linked signatures at
   admission (19.1). A `session` can move once only as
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
   call ends as a cancellation. A disable, update or removal of an origin client ends the call of
   every task that carries it and signals each such task. A fence is a call end for step 7. HOST-F-68 holds: no item reaches a
   consumer after its consent is withdrawn.
   An object created through a granted nested call remembers that Call grant
   and the maker's store generation. Withdrawing that grant or disabling, updating or removing
   the maker rejects new object and object-creating calls and waits for admitted
   calls to end. An object that a maker passes as a parameter into another mod's
   call has no grant origin: withdrawing a grant does not fence it; disabling,
   updating or removing the maker does (spec/TECHNICAL.md 4, "Objects across links", a known limit). Revocation has no time bound while an admitted maker method
   does not return; it does not disable that maker. An explicit last-stand-in
   drop waits for the maker's destructor; disabling the holder during that wait
   also waits until the maker ends. Disable, update and
   removal interrupt the maker and advance its Wasmtime epoch before joining
   its actor, so a spinning guest can end. Not yet for a call started during
   `remove`, after an `enable` on the still-enabled mod put in a fresh interrupt: it can
   outlive the remove (watane#795 makes such an `enable` keep its token). A refused method returns `gone` only
   for a top-level `result<_, E>` whose enum or variant `E` has a payload-free
   `gone` case. Otherwise it traps the holder's store; its next call starts a
   new store. A maker's own `not_granted` is an ordinary call error, not an
   object fence refusal. When a holder's store ends, the host
   releases its remaining hands and posts those drops to the maker's actor in
   FIFO order without waiting on the maker's guest code. If an owned object
   arrives in a nested `CallWire` result after its caller's store has ended,
   the missing `discard_wire` leaves it in the maker until the maker's store restarts.
   A posted teardown drop during a borrow method on the same object can fail
   `resource_drop_concurrent`; its error is ignored, so that object may leak
   until the maker store restarts. In Wasmtime 51.0.1, the queued drop task
   returns `Ok(())` even if `resource_drop_impl` returns an error, and the
   caller receives that error through a oneshot. This does not poison the
   maker's store. This is an accepted leak on holder teardown.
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
   interfaces; an async host import, which a task can await on wasmtime 51.0.1, `spec/design/A1.md`). Each
   host-owned import the task waits in returns at once with its WIT cancellation
   error (`cancelled`, or the start's `gone`, 19.8), and each later one fails the
   same way. An admitted async nested `mods:*` call stays pending and its caller
   receives the cancellation code out of band (6.7, rule 2), except
   `caller.cancelled()` and `caller.on-cancel()`: these two always answer, after a
   refusal or a cancellation too, so `cancelled()` returns `true` and `on-cancel()`
   resolves; they never stay pending.
   The admitted nested-call regression test observes both answers promptly when
   its caller drops the import. A cancelled callee and its spawned tasks share
   the cancelled group and cannot write state. The caller can arrange cleanup;
   a later independent call of the callee can release its state (attitudes#137).
   Host-owned work the task started is aborted (a `claude` turn by `interrupt`, a
   `wasi:http` request, a consent wait, a nested call recursively, which signals the
   nested callee in turn; `JoinHandle::abort` for host tasks).
   A callee that honours the signal ends its turn, so dropping a caller's call ends the
   turn for every mod that honours it. The agentic-harness kernel must honour it; watane-dev's
   fakes and contract tests check that a mod's turn ends on the signal. A callee that
   ignores it runs until it returns, holding its own instance and potentially a
   nested emit chain's provider delivery queues (spec 6, Not protected); the backstop is the
   person's disable or removal, which drops the mod's store and every task of the mod
   (spec 6, Not protected). The host never traps or drops a store for a cancellation
   (6.7, rule 3).
8. **Trap.** A trap poisons the mod's one instance (`cannot enter component
   instance`). The host ends that store at once. Every task of the mod fails with
   `trap`: its callers, page handles and pipes see the failure or `Dropped`. Every
   uncommitted transaction is dropped, its pipes and page handles are closed, and its
   suspended host operations are aborted. No host refusal and no cancellation traps (6.7). The next call or timer firing starts a new
   instance; durable runs come back through their timers.
9. **The page adapter**. A page call is answered as soon as the function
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
   result holds a stream is not tool-callable (6.9). A closed page connection closes every page handle.

   On `/channel`, the messages for these handles are `{"type":"future","future":"<id>","value":<JSON>}`,
   `{"type":"stream","stream":"<id>","seq":<u64>,"value":<JSON>}` and
   `{"type":"stream-end","stream":"<id>"}`. The `value` of a byte list is a JSON
   array of byte numbers. The `/channel` reply naming a future or stream handle reaches the
   page before any `future`, `stream` or `stream-end` message for that handle, including on a completed run's
   rejoin. These messages go to the connection that made the call;
   the adapter bounds its queued messages to 16 MiB and closes a lagging connection.

   Known limit: a stream stopped between its call's return and
   the reply can leave the page with a named handle but no `stream-end` until the
   connection closes. Known limit: if a later element of a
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
   closes the reader (accepted race).

   A per-owner generation count survives removal; a later install under the
   same identity can infer that identity's prior attach count (accepted
   within one identity's scope).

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

**0.2.0 additions.** The wasmtime probe (`spec/design/A1.md`) shows that a trap poisons the instance and that a host
import that returns `Err` traps the guest. It shows no guest-task cancel, and wasmtime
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

For a 0.2.0 mod, the page adapter holds: A future or stream in a result, at any depth, becomes a page handle, `{"future": <id>}` or `{"stream": <id>}`. A resource stays not callable, and so does a function with a future or stream parameter. The host excludes a function whose result holds a host resource at any depth, future and stream payloads included, from page and tool callable lists and answers `no_function` before invoking it from a page (6.6 step 9). `/call` answers `no_function` for a function whose result holds a future or stream: it runs only on `/channel`. A tool call awaits each future (`spec/design/S434.md` 1.4) and never carries a resource. An agent tool call waiting on a future has no deadline; an export that never resolves can hold that caller's tool call and thread. A function whose result holds a stream at any depth, the payloads of its futures included, is not tool-callable: the host decides it from the signature before any call, and the tool list shows it as `no_function`, as `/call` does.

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

### 6.11 Followed keys (P16)

```wit
interface followed-keys {
  enum error { no-app, unavailable }
  record followed-key { key: string, location: option<string>, compromised: bool }
  %list: func() -> result<list<followed-key>, error>;
}
```

`FollowedKeySource: Send + Sync + 'static` has `fn list(&self) -> Result<Vec<FollowedKey>, FollowedKeyError>`. `FollowedKey` has `key: String`, `location: Option<String>`, and `compromised: bool`; `FollowedKeyError` is `Unavailable`. `Confirm::followed_keys(&self) -> Option<Arc<dyn FollowedKeySource>>` delivers the app source; `None` maps to WIT `no-app`, and `Unavailable` maps to `unavailable`. The preview source is internal to host. A failed second grant check after taking a snapshot fails the whole call with `not_granted`; it never returns the snapshot. The linker handles this import with a live grant check before and after the source call.

App supplies `FollowedKeySource` over `Dist::followed()`: sorted `(ChannelView.channel.to_string(), ChannelView.base, matches!(ChannelView.status, Status::Compromised { .. }))` for records with `followed == true`, including `follow_derived`. Exclude own identity and non-followed index/listing records. A missing base yields `location: none`; a compromised record remains visible. Do not fetch a channel. Check the live `FollowedKeys` grant before and after the snapshot. No app yields `no-app`; an empty list yields `[]`. In preview mode a fixture source returns `[]` by default, even with no app. An ungranted import uses the W9 stub and fails the whole call with `not_granted`.

### 6.12 Identity signing (P17)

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

> For a 0.2.0 mod: `sign` is an `async func` (`spec/design/S434.md` 1.3, 19.1): the host runs `IdentitySigner::sign` off its store's thread, so the guest's task waits for the person while the instance serves other calls, and no guard holds the wait. The 0.1.0 path below still calls the signer on its calling thread. The trait, the errors and the checks stay.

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

`watane:host/caller@0.1.0` also defines `request-scope: func() -> option<string>`. Only an inbound provider Call frame may return a scope: the broker supplies the authenticated caller, callee and interface, and rechecks that caller's currently approved Call for that provider and interface. The returned bytes are the scope from the pinned caller release, or the checked installed package `mod.toml` for a local caller, at the unversioned Call key, if that exact scope was approved; otherwise none. A bound `to` receives the scope; the pinned provider does not receive it while the bind is active. On local re-install, `same_consent` compares old and proposed checked package scopes. A provider cannot select another caller. Nested calls save and restore frames; collect subscribers use their own frame and cannot inherit an unrelated scope. The async collect refusal path aborts the current frame after awaiting a blocking task; concurrent frame changes remain an unproven limit of this pattern, also used by nested calls.

## 7. State

Realises: HOST-F-8, HOST-F-37

One redb database at `state/state.redb`.

| Table | Key | Value |
|---|---|---|
| `s/<id>`, one per mod | `&str` state key | `&[u8]` value |
| `sizes` | `&str` `<id>` | `u64` stored bytes (keys + values) |
| `timers` | `&str` `<id>/<timer id>` (`timers/<mod>/<id>` in 19.6) | `&str`: JSON text `{"due":<unix ms>,"origin":"<identity of the origin client>"}`; not counted in `sizes` |
| `host` | `&str` name; the one key `generation` | `u64`: the start number that `host-info.generation()` returns (19.1); not counted in `sizes` |
| `scratch` | `&str` the 32 hex chars of a scratch workspace id (19.3, Folders) | `&str`: the identity of its owner, the origin client of the launch that made it; not counted in `sizes` |
| `sessions` | `&str` a Claude Code session id, as `system/init` reports it (19.3, Folders, "Sessions are the origin client's") | `&str`: the identity of the origin client whose run reported it; not counted in `sizes` |

`<id>` is the first 32 hex chars of `blake3(identity)`. State follows the
identity, not the local name.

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

the `timers.after` and `timers.cancel` of a chain that reach its
top-level invoke (19.6, the chain rule) are written to the `timers` table in
the write transaction of that invoke's commit, also when its own overlay is
empty; so a top-level call's writes and the chain's timers commit whole or
not at all, and a rolled-back call's timers are never written. Every commit keeps redb's default
durability (full: one fsync per write); a request is applied only after its
chain's commits (N4, 19.6).

A put of the stored value is no change, so a page that re-reads on
`changed` cannot loop through a read function that writes the same value.

The per-task transaction and `state.commit` below are for 0.2.0 mods.

**0.2.0 state** (C2, C11). A transaction belongs to a task (6.5), not to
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

## 9. Events

Realises: HOST-F-32, HOST-F-33, HOST-F-46, HOST-F-47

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
   `event.hop + 1`), caller `mod:<emitter>` (origin client the
   subscriber, never the emitter; 19, Terms), invoke the subscriber's
   subscription export, the same function name, the same values. On
   success, append its committed events to the queue. Only the emitter's
   pages get each event message; the subscriber's pages do not get the
   provider's event. On failure, log
   `watane: event <interface>.<function> from <emitter> to <subscriber> failed: <code>: <message>`
   and go on. For an async subscription's `err(code)`, `<code>` uses the WIT
   spelling (for example `conflict`). The host drops only that delivery's
   writes and events; even `err(trap)` does not end the
   subscriber's instance. No retry.
6. When the queue is empty, send `{"type":"changed"}` to each mod whose
   state changed in the top-level call or any delivery, in local-name
   order.

Order: events of one emitter arrive in emission order. The emitter never
learns its subscribers. The queue is in memory; a crash loses undelivered
events.

> For a 0.2.0 mod, the text below holds; a 0.1.0 mod gets the synchronous delivery above, before the top-level call returns.

**0.2.0 delivery** (C10). The events of a commit, at a task's return or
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
wait cycle. A detached task's commit after its root call has
finished is queued to a background drainer for its emitter. At most one such
thread runs per emitter. A background drainer takes any ready queue head,
regardless of emitter or job, and waits when no head is ready or a subscriber
does not return. It preserves commit order and has no delivery timeout.
The detached work shares its root job's 256-delivery cap (6.6 step 6). A drainer
that fails to start leaves its queue waiting for a later detached commit; a host
panic in a drainer can poison the pending lock or leave an emitter active, so
that emitter's queue stays stuck until a restart.

### 9.4 Collect

A call by collector C to a collect function of its outlet O runs inside
C's invoke, from the `func_new` of the outlet:

1. Subscribers: from the current catalog, the enabled mods with a
   subscription link to (C, O) and the `Subscribe` grant, in local-name
   order: the set of 9.2 step 4.
2. For each subscriber S: Invoke(S, its subscription export of O, the same
   function, the same values, ctx with depth + 1, caller `mod:<C>`),
   as a nested call (6.6). S and every call
   nested in it run with S as origin client, never C's (19, Terms); C's
   origin client is back when the collect returns.
   - On success: append
     S's list to the answer. For an async outlet, unwrap the subscription's
     `ok(list)` first. S's writes commit and its events join the
     chain effects, as for a nested call.
   - On any other error, including an async subscription's `err(code)`: S's
     writes and events are dropped (6.6 step 5).
     Log `watane: collect <interface>.<function> of <C> from <S> failed:
     <code>: <message>`, and go on. For an async `err(code)`, `<code>` uses the
     WIT spelling; legacy failures keep their Rust Debug spelling. An
     `err(code)`, including `err(trap)`, does not end S's instance. For an async
     outlet, a malformed answer from a link that an older host made is left out and
     logged; S's call succeeded, so its writes and events stand. In a legacy
     world a wrong element type on a link that an older host made fails C's call
     (spec 6). No retry. Catalog open does not re-check links made by an
     older host; reaching this path requires a malformed subscriber installed
     before the upgrade.
3. Before lowering an async joined answer into C, charge each validated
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

## Not designed yet

Nothing beyond the entries of the sections above.
