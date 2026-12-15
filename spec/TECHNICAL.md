# Technical specification: watane

How watane does what `FUNCTIONAL.md` says. This file names the subsystems,
what each one owns, and what flows between them. The exact interface of a
subsystem is in its own `TECHNICAL.md`, and only there.

## 1. Constraints

- **TC-1** All trusted code is Rust.
- **TC-2** A logic part is a WebAssembly component (WASI 0.3, built for `wasm32-wasip3`), run by
  Wasmtime (`spec/design/A1.md`).
- **TC-3** A page is plain web content (HTML, CSS, JavaScript) on an origin of its own.
- **TC-4** The contract of a mod is WIT: its exports, its imports and its events.
- **TC-5** The app is Tauri 2. The host also runs with no app.
- **TC-6** No function needs a server that a participant must trust.
- **TC-7** macOS (aarch64) first, Linux (x86_64) second.
- **TC-8** Parts should talk in the component model's own forms (functions, and async functions,
  `future` and `stream` where the WASI version in use has them), and watane should add a mechanism
  of its own only where those forms cannot carry what a requirement needs, naming that requirement:
  a mechanism of its own is code that only watane maintains and that every maker learns beside the
  standard one. Under `watane:host@0.2.0` watane keeps three, each with its requirement:
  linking across mods, which carries a future or a stream from the store of one mod to that of
  another (V5, each mod in its own store); fences, which end a link, a host resource or a
  suspended host operation when the grant, consent, link, install or enable state it depends on
  is withdrawn (V5, withdrawal; HOST-F-68); and durable wake-up, the `timers` kept in host state
  with their origin client (F-RUN-16, the origin-client rule). They are specified in section 4
  and in `host/TECHNICAL.md` 6 and 19; `spec/design/S434.md` ("The model") gives the reasons.
  Everything else of the old host streams and requests moves into a mod, into the library of
  F-RUN-16, or goes (O-2, section 11).
  > 0.2.0: built in A3 (pipes, fences, the timer rule) and A4 (the removals); until then host 19.2
  > and 19.6 run.

## 2. Subsystems

Each subsystem is one folder beside `spec/`, in one git repository.

| Subsystem | Reason to exist | Depends on | Program | Step |
|---|---|---|---|---|
| `pkg` | Defines what a mod and a package are. | none | none | 1 |
| `host` | Runs the installed mods together and guards every authority. | `pkg`, `log` | `watane` | 1, 2 |
| `dev` | Lets a maker and a coding agent make a mod. | `pkg`, `host` | `watane-dev` | 1 |
| `app` | Gives the participant a window, and the one place for every approval. | `host`, `dist`; `node` from step 8 | the desktop app | 2 |
| `log` | Makes statements that others can verify: the identity and the signed channel. | none | none | 3 |
| `dist` | Moves releases between people: publish, follow, find. | `log`, `pkg` | `watane-fetch` and release signer (S425) | 3, 4, 5 |
| `net` | Connects machines directly: node keys, classes, the wire, pairing, sync (`PEERS.md`). | `log` | none | 8 |
| `node` | Joins `dist` and `net`: the holder, the sync loops, the always-on program. | `dist`, `net` | `watane-node` | 8 |
| `install` | Puts watane on a machine: a script, a packer, a release workflow and their documents. | none (it packs the programs of `host`, `dev`, `node` and `app`) | `install.sh` | 7 |

```text
programs     watane-dev        watane        desktop app      watane-node
subsystems   dev ──▶ host ◀── app ──▶ node ──▶ dist
                                       └─────▶ net
base         pkg (used by dev, host, dist)      log (used by host, dist; net: types only)
```

Rules:
- When a demand could be met either by watane (a subsystem in the table
  above) or by a mod on watane's interfaces, the design should place it in a
  mod, and give watane the general capability that the mod lacks rather than
  the demand itself: watane stays a thin layer between the operating system
  and the mods, and the mods do the work (VISION, "an empty host" and "a
  narrow substrate"). A design that places such work in watane writes its
  reason in its decision row (section 7). The vault and the gateway are mods
  on a minimal host in this way (the terms of `FUNCTIONAL.md`), and
  statements between people are carried by mods (V7).
- No cycle. A subsystem uses only the subsystems in its "Depends on" cell.
  A type of a lower subsystem can pass through a higher one: `app` gets the
  types of `pkg` and `log` through the re-exports of `host` and `dist`.
- `host` never signs, and never fetches a channel or a package. A request
  of a mod with a network grant is the mod's own. `dist` never runs a mod.
- `dev` never signs. The host and the app never compile a mod.
- `log` is opened only by `dist`. `dist` passes the backup and the restore
  of the identity through to `app`.
- `dist` and `net` do not know each other. `net` defines the holder trait;
  `node` implements it over `dist` and runs the loops between them (step 8).
  `app` reaches `dist` and `net` through `node` from step 8.
- `install` owns a script, a packer, a workflow and documents, and no code
  that another subsystem calls; its one crate (`watane-install`) holds
  tests only (`install/TECHNICAL.md` 1). It is the one subsystem that
  nothing depends on and that is not part of watane at run time.
- The inner modules of a subsystem are its own business (its `TECHNICAL.md`).
- Each subsystem has a crate `watane-<name>` at the root of its folder.
  Under log, `watane-log-windows-fs` is the shared Windows platform crate.
  Log, net, dist, host and app may depend on it on Windows. It is the
  production crate designated for `unsafe` FFI to Windows security and file APIs.
  The app crate keeps its own lint table without `unsafe_code`; review keeps its
  `unsafe` use in the macOS test driver FFI (app TECHNICAL 10).
  The root `Cargo.toml` is a workspace: a subsystem's crate becomes a member
  when it is created. The workspace uses resolver `3`, one root `Cargo.lock`
  and the shared root `target/`; S1 members are `pkg`, `host`, and `dev`.
  A dependency on a sibling is a path dependency
  (`{ path = "../pkg" }`).
  One version of Wasmtime and of each wasm-tools crate is in the build: wasmtime `=51.0.1` with
  the features `component-model-async` and `task-group-hook`, and `wasi:http@0.3` through
  wasmtime-wasi's `p3` module, which is experimental: watane follows wasmtime's advisories and
  moves to each release that fixes one (`spec/design/S434.md` 7, H1 answer (a);
  `spec/design/A1.md`).
  The Wasmtime 51.0.1 pin and component-model async engine are implemented in S443 (A3).

## 3. The mod

A mod is a folder. The WIT world is its contract; nothing else repeats it.

```text
mod.toml        name, summary, repository, [http] hosts / any_host, [env] prefix, [request_scopes], [origin] release
wit/world.wit   package mods:<slug>@<version>; the exports, imports and events
wit/deps/       the WIT of each provider, and of watane:host
deps.json       each provider mods:<slug>: its publisher key, or null if local
logic/          a Rust crate that builds to logic.wasm      (optional)
logic.wasm      the built logic part                        (optional)
ui/             index.html and its files                    (optional)
tests/          contract tests
```

The slug and the version are in the WIT package line, and nowhere else. The
version of a provider is the version of its WIT in `wit/deps/`. A mod with
only a page still has a world, which may be empty. The exact rules are in
`pkg/TECHNICAL.md`.

**Grants come from the world.** A mod asks for exactly what its world
imports and exports. There is no second list.

| In the world | Grant |
|---|---|
| import `watane:host/state` | private storage |
| import `wasi:http@0.3` or `watane:host/accounts`, with hosts in `mod.toml` | network access to those hosts; `wasi:http@0.2` is refused at `Mod::read` |
| import an interface of another package | a call to that interface of the provider in `deps.json` |
| export an interface of another package | a subscription to those events and collects of that provider |
| import `watane:workflow/workflow` (F-RUN-16) | a call to that interface of the provider in `deps.json` |
| export `watane:workflow/workflow` (F-RUN-16) | none: other mods start its durable workflows under a call grant |
| import an interface of its own package | none: these are the events and collects that the mod sends |
| import `watane:host/caller` | none: always present; `request-scope()` reads only the approved scope of the active caller |
| import `watane:host/env` (P22), with `[env] prefix` | `Env { prefix }`; read matching non-host-owned names and values |
| import `watane:host/picked-folder` (P16) | `PickedFolder`; host-created empty folder for this installed mod |
| import `watane:host/followed-keys` (P16) | `FollowedKeys`; followed public keys, optional locations and compromised flags |
| import `watane:host/followed-read` (P21) | `FollowedRead`; bounded GET beneath an explicitly followed base of a non-compromised channel |
| import `watane:host/identity-sign` (P17) | `IdentitySign`; read own public key and ask for one app-confirmed signature |
| import `watane:host/manage` (step 10) | the management of mods (W35) |
| import `watane:host/claude-code` (step 11) | `ClaudeCode`: start Claude Code to read and change files in folders the participant chose (W38) |
| import `watane:host/claude-code-shell` (step 11) | `ClaudeCodeShell`: also run programs and use the web, inside Claude's sandbox (W38) |
| import `claude-types`, `claude-session`, `agent-tools`, `timers`; export `timer-sink` (step 11) | none (W38) |
| import `watane:host/https-stream`, `streams`; export `stream-sink`, `stream-producer` (step 11) | 0.1.0, removed in A4 (S434 1.1): none; `https-stream` reaches only the hosts of the mod's `Http` grants (W38) |

The 0.2.0 rows accept `wasi:http@0.3` and `accounts`, and the workflow Call row accepts
`watane:workflow/workflow@0.1.0` with its named provider. The 0.1.0 rows remain until R.

**Events and collects.** A function of an interface that a mod imports from
its own package is an **event** when it returns nothing (0.1.0 sync) or
`result<_, watane:host/refusal@0.2.0.code>` (async model), and a **collect**
when it returns `list<T>` (0.1.0 sync) or
`result<list<T>, watane:host/refusal@0.2.0.code>` (async model). Any other
result is refused (pkg 4.7). One
interface may hold both. A subscriber exports the interface and so answers
both; one subscription grant covers them.

**Package.** A package is the built mod folder as one canonical file: equal
input gives equal bytes. It holds `mod.toml`, `wit/`, `deps.json`,
`logic.wasm`, `ui/` and, where the maker agrees, the source (`logic/` and
`tests/`). It is at most 64 MiB. The package id is the BLAKE3 hash of its
bytes.

**Text forms.** A publisher key is 52 characters of z-base-32 (`log`
defines it, `pkg` uses the same text). A release is named
`<publisher key>/<slug>@<version>`; a channel publishes each version of a
slug at most once, so this name is unique. The id of a log entry is used
only inside its own channel.

**Identity of a mod.** A mod is `<publisher key>/<slug>`, and a local mod is
`local/<slug>`. `deps.json` pins the publisher of each provider, so a WIT
package name alone never binds a provider. A local mod can depend on local
mods; a publish refuses a dependency with no release. The one exception to
the pin is a provider that the participant picks in the consent view
(F-BUILD-3, W26).

**Installed mod.** One model: the verified package, unpacked into
`<home>/mods/<local name>/`, with a record of its package id, its release,
its publisher and its approved grants. The host gives each installed mod a
local name that is unique in that host. The origin of the page and the tool
names use the local name. The private state is kept by the identity of
the mod, so that kept data comes back when the mod is installed again.

## 4. Host interfaces

A logic part reaches the host only through `watane:host`:

```wit
package watane:host@0.2.0;

interface state {             // private storage of this mod
  get: func(key: string) -> option<list<u8>>;
  put: func(key: string, value: list<u8>);
  delete: func(key: string);
  commit: func() -> result<_, state-error>;  // commits what the call wrote so far; `conflict` (spec/design/S434.md 2.3)
}
interface caller {            // "page", "agent:<handle>" or "mod:<local name>"
  who: func() -> string;
  identity: func() -> string; // step 11: <publisher>/<slug>, local/<slug>, page or agent:<handle-name> (host 19.1)
  request-scope: func() -> option<string>; // P22: current approved Call only
  cancelled: func() -> bool;  // 0.2.0, built in A3: the call's cancellation signal is set (host 6.6 step 7)
  on-cancel: async func();    // 0.2.0, built in A3: resolves when it is set; always answers (host 6.7)
}
interface env {              // P22: host 6.15
  get: func(name: string) -> option<string>;
  names: func() -> list<string>;
}
interface picked-folder { ... } // P16: signature and confinement in host 6.13
interface followed-keys { ... } // P16: signature in host 6.11
interface followed-read { ... } // P21: signature and checks in host 6.14
interface identity-sign { ... } // P17: signature in host 6.12; `sign` is an async func
interface manage { ... }      // step 10 (W35): reads, reductions, requests; host 6.4, 6.10
// step 11 (W38), in 0.2.0 (spec/design/S434.md 1.3; signatures in host 19.1):
//   timers, export timer-sink (`fired` is an async func);
//   claude-code, claude-code-shell, claude-session, claude-types: one `start` per grant that
//     returns `starting { progress: stream<progress>, session: future<result<session, start-error>> }`;
//     `session` is a resource (events, say, answer, interrupt, compact);
//   agent-tools: `open` returns a `future` of a `toolset` resource (describe, async call);
//   agent-access: `ask` is an async func that returns a stream;
//   accounts: `send(account, request)` returns `sending`: `progress` and a `future` of the response;
//   wasi:http@0.3 `send` to exact `Http` hosts or, under `HttpAny`, checked public addresses (S481).
// removed: streams, https-stream, stream-sink, stream-producer.
```

> 0.2.0: built in A3 (`state.commit`, `timer-sink.fired`) and A4 (async `identity-sign.sign`, the
> agent surface, `wasi:http@0.3`, the removals); until A3 the code serves only
> `package watane:host@0.1.0` (`state` has no `commit`, `timers` has a sync `fired`, the streams
> and `https-stream` below are the code's own) and the host refuses async at load (A0). From A3,
> builds of main accept components that import `watane:host@0.2.0`, with async, beside 0.1.0
> (the preview builds the mods move against, `spec/design/S434.md` 5.1); the release R accepts
> only 0.2.0 (C1).

**Agent layer (step 11).** The interfaces `claude-types`, `claude-code`,
`claude-code-shell`, `claude-session`, `agent-tools`, `agent-access`, `accounts` and
`timers`, all `watane:host/<name>@0.2.0`, join the imports above, with the host-only
export `timer-sink`. Sessions and toolsets are host resources; the host records the
owner of each and checks it at each method (`spec/design/S434.md` 1.3). A mod reaches a granted host
with `wasi:http@0.3` `send`, and an account-bound request with `accounts.send`. Their
WIT, the launch of `claude`, the accounts, the tools, the requests, the consents and
the errors are in `host/TECHNICAL.md` 19.

> 0.1.0, removed in A4 (S434 1.1): the interfaces `streams` and `https-stream`, and the host-only
> exports `stream-sink` and `stream-producer`, all `watane:host/<name>@0.1.0`. Host streams
> (host 19.2), the chain rule of host 19.6 and `https-stream` (host 19.4) keep their text and
> headings, because the code and its `//!` lines cite them.

**One instance for each mod (C2).**

- A mod is a reactor with one long-lived instance. The host starts it at the first call or
  timer firing of the mod, and ends it at disable, update, removal or a trap. It may end an
  instance that has no task and no handle, to free memory. Each call, nested call, event delivery
  and timer firing is a task in that instance. One thread drives each running instance, so a
  mod that spins does not stall another mod. The host finds the root task of a host call through
  wasmtime's task-group hook, and keys the caller, the origin client and the transaction by it.
  Memory is limited for each mod instance (section 6, Sandbox).
  The long-lived 0.2.0 instance and task-group contexts are implemented in S443 (A3).
- Each call keeps a transaction of its own, owned by its root task. The writes of a call commit
  when it returns its value: the host receives the value, commits, and only then passes the
  value on. If the commit fails with `conflict`, the caller gets that error instead of the
  value. In a nested call, the writes of each mod commit when its own call returns. A trap
  drops the transaction. An async export may go on working after it returns: its later writes
  go to a new transaction that commits only at `state.commit`. What is uncommitted when the
  task or the instance ends is dropped. `state.commit` commits what the call wrote so far, with
  its timers, and starts a new transaction.
  `state-error::conflict` means that another call committed a key that this transaction read
  and then wrote. Nothing is written; the call can read again and retry. A blind write wins
  last.
  The per-task 0.2.0 transaction, conflict check and timer commit are implemented in S443 (A3).
- A sync export holds the instance, also while it waits in an async import. The host also
  starts a call to a sync export only when no other sync call of the mod is between its start
  and its commit, so that a load, a nested call and a save stay in one sync call
  before another sync call begins. Async commits do not wait for this gate;
  if a sync call commits first and changes a value an overlapping async call
  read, the async commit gets `conflict` (`spec/design/S434.md` 2.2). pkg accepts only a
  component whose exports all come from one instance (pkg 4.7); that pkg can tell such a
  component is not yet shown (`spec/design/A1.md`), and A3 proves it.
  > 0.2.0: built in A3 (the gate and pkg's refusal); until then each call has its own instance,
  > so the code needs neither, and the host refuses async at load (A0).
- An outside effect happens when the call makes it: an awaited request reaches its target when
  the call returns from it. A nested call that is rolled back does not take its effect back.
  A maker who needs an effect once gives it a key that the receiver deduplicates, or makes the
  workflow durable (section 9, F-RUN-16).
  > 0.2.0: built in A4; until then the requests of host 19.6 apply after the chain commits.
- An event is a call to an interface of the mod's own package. The host
  queues it and, after the commit of the call (at its return or at `state.commit`), delivers it
  as one task in each granted subscriber, in commit order.
  > 0.2.0: built in A3; until then the host delivers it after the call succeeds, as one call into
  > each granted subscriber.
- A collect (step 9) runs inside the call that makes it. The host invokes
  the same function in each granted subscriber, in local-name order, as a
  nested call, and returns the concatenation of their lists. A subscriber
  that fails is left out and logged; its writes and events are dropped.
  The collector never learns who answered, as an emitter never learns its
  subscribers. A collect link is an edge from the collector to the
  subscriber, so a subscriber of a collect cannot also call its collector
  (no cycles, as for calls).
- An own outlet and its matching subscription may be async in 0.2.0 (A7,
  S466). Their payloads carry no `future`, `stream` or resource (C10): one
  completed value is copied to many subscribers. An async-model outlet returns
  a typed result with the host refusal code. Provider and subscriber use the
  same interface, async included; the host refuses a mismatched subscription
  at link. A mod with a nested call or an
  async own outlet exposes only async entry functions (pkg 4.7).
  > 0.2.0: async admission was built in A3 and amended by A7 (S466); before
  > A3 the host refused every async function at load (A0).
- A future or stream that crosses a link or reaches a page (C8) is
  `future<list<u8>>`, `stream<u8>` or `stream<list<u8>>`. Wasmtime 51 has no public reader for a payload type
  known only at run time, so a pipe for another type is not available
  (`spec/design/A1.md`). pkg refuses any other
  payload type in a linked interface or a page-callable function at `Mod::read`, as
  `invalid_mod` (pkg 4.7). A nested-call result with a future or stream inside
  an `option`, `result`, record or other wrapper is also refused at admission;
  the host cannot re-pipe a wrapped result. A nested-call parameter containing
  a future or stream is also refused: its end cannot move into the provider's store.
  Inside one mod any payload is fine. A host-defined `session` moves
  between stores once, from its owner, and a `toolset` never does (host 6.6 step 5, 19.1); a resource that a mod defines and a
  `wasi:http` request or response cross as objects (next item). A pipe
  holds at most one item in flight (host 6.6 step 5). Widening the rule later, when a generic reader exists,
  changes no mod.
- **Objects across links** (F-RUN-17, F-RUN-18, F-INST-17; probed in
  `spec/design/objects/PROBES.md`). A resource crosses a link as a parameter or a result of a
  nested call, also inside a record, variant, list, `option` or `result`.
  - A resource that a mod defines stays in its maker's store. The holder gets a stand-in, a
    resource type the host makes at run time (`ResourceType::host_dynamic`). The host forwards
    each method call on a stand-in to the maker's instance, runs it there and copies the answer
    back; a new object in the answer becomes a new stand-in. When the last stand-in is dropped,
    the host runs the maker's destructor.
  - An `own` handle moves: once a mod passes it on, its old handle fails (Wasmtime's handle
    table enforces this). A `borrow` lasts for one call. Two mods never share an object.
  - Holding is the authority: a method call on a stand-in needs no call grant (F-RUN-5). A mod
    gets an object only from a call it may make, or from a mod that holds one.
  - Each object records the grants and the install generation of its maker that it was made
    under. Withdrawing such a grant, or disabling, updating or removing the maker, raises the
    object's generation. The host then refuses each new call and waits until the calls in flight
    end (a fence, as for pipes), so no call reaches the maker after it.
  - A refused call answers `gone` when the method's result is `result<T, E>` and `E` is an
    `enum` or `variant` with a case named `gone`; the host makes that case from the run-time
    type, and the holder decides what to do with it. Any other method traps the holder's
    instance, under the trap rule of section 6: Wasmtime cannot fail one task without ending the
    instance. pkg lists such methods when it reads a mod, and the plan warns of them (F-INST-17).
  - The link type check compares a resource that a mod defines by its maker's interface and its
    name, and each of its methods by name and exact signature. A mismatch is `no_function` at
    link time.
  - A `wasi:http` request or response is a host resource in each store's table. The host takes
    it out of the sender's table, converts it, and puts it into the receiver's; its body becomes
    a pipe between the two stores, so both must keep running while it flows. A send is checked
    against the network grant of the mod that sends it, not of the mod that built the request.
  - A `toolset` still never crosses, and a `session` keeps its one hand-off. Objects end at a
    restart: a durable workflow cannot store one. A typed stream between mods waits for a
    Wasmtime version with a generic reader (section 9).
- Cancellation is cooperative: the host cannot stop one guest task (wasmtime 51.0.1 stops a task
  only by dropping the whole store; `spec/design/A1.md`, cancellation row). When a caller's call
  ends, the host closes each stream end it returned to that caller, so the callee's next
  write fails, and sets the call's cancellation signal (`caller.cancelled()`,
  `caller.on-cancel()`; host 6.6 step 7). A callee that honours the signal ends its turn; one that
  ignores it runs until it returns, holding its own instance and, for a nested emit chain, the
  provider delivery queues described in section 6, Not protected. A
  cancellation by another mod never traps the callee or drops its store (host 6.7, rule 3).
- An import with no grant is linked to a stub. A call to it fails the
  whole call with the code `not_granted`, which the page shows. The mod
  itself still loads. The host fails the call for its caller and signals that task; the instance goes on (host 6.7, rules 1 and 3).
- `watane:host/picked-folder` uses the W9 stub when ungranted. The host gives it checked operations on its bound root, never a WASI preopen or a page-supplied path.
- `watane:host/followed-read` uses the W9 stub when ungranted. A granted call asks the app for current eligible key/base pairs and permits only bounded GET; no mod-supplied URL is used (host 6.14).
- `watane:host/env` uses the W9 stub when ungranted. A granted `get` or `names` uses only the approved prefix and the host-owned-name exclusions (host 6.15).
- `watane:host/followed-keys` uses the W9 stub when ungranted, so a call fails the whole chain with `not_granted`. With a live grant it gets an app snapshot, not direct dist access.
- The base WASI interfaces are linked with nothing behind them: no
  directory, no environment variable and no socket.

## 5. What flows between the parts

| From | To | Through |
|---|---|---|
| page | its own mod | `watane.js`: `call(fn, args)` and `on(fn)`, over `/channel` on the origin of the mod |
| mod | host | the WIT interfaces of section 4 |
| mod | mod | WIT imports that the host links and grants; events |
| agent | host | MCP at `/mcp/<toolset>`, with a token |
| `watane-dev` | a preview host | it starts the program `watane` on a preview home, then uses the local API |
| `watane-dev` | the home host | the local API of the running app: `host` answers status, list, plan and install; `app` adds publish, search (step 4) and fetch (step 5) on the same port |
| app | `host`, `dist` | library calls in one process |
| `dist` | a static web host | HTTP GET to read; a folder of plain files to publish |

**Homes.** A home is one data directory with one running host. The app
uses the home of the participant, which holds the identity. A preview uses
a home of its own, with no identity and no data of the participant.

**Homes.** The home layout is `host`'s. It reserves `log/` for `log`,
`dist/` for `dist`, `app/` for `app` and `net/` for `net`; a preview home has none of them.

**The local API** is HTTP on the loopback interface of a running host. The
host listens on `127.0.0.1` and `::1` with one port, because macOS looks up
`*.localhost` at `::1` first. Any local program can send a request. That is
safe because a request has no authority of its own: in the home host, each
install, grant and signature waits for the confirmation of the participant
in the app. The app gives that confirmation inside its process, never over
the local API. Remove, disable, grant, revoke and tokens have no route on
the local API at all. An error is `{"error": {"code", "message"}}`.

## 6. Security model

| Boundary | Protects | How |
|---|---|---|
| Sandbox | The device and the host from a logic part | Wasmtime; a memory limit for each mod instance (64 MiB), plus a budget of 10,000 component handles for each instance (a host import that would pass the budget is refused with `limit`, `handles` as host 6.7 says; a handle the guest itself makes past it traps); an inbound allowance for each pair of mods, at most 100 tasks, 1 000 handles and 16 MiB in flight from one caller into one callee, and 1 000 tasks, 5 000 handles and 32 MiB for each callee from all callers, checked before anything is lowered (the allowance runs both ways: a nested result charges the caller-provider pair, and a typed collect answer charges the subscriber-collector pair and the collector's total, using at least the receiver's canonical flat size), past which a new call fails in the caller with `limit`, `inbound` (host 6.2; A3 builds it); each mod has its own store, and a trap ends only that mod's instance: all its tasks fail with `trap`, its uncommitted transactions, pipes and page handles are dropped or closed, and the next call or timer firing starts a new instance (host 6.6, 6.7) |
| Linker | The host and other mods from an ungranted import | only granted imports reach a provider; the rest are stubs |
| Network grant (P16, S481) | Other hostnames from a mod with an `Http` grant; local addresses from a mod with `HttpAny` | `wasi:http@0.3` `send` reaches exact named grants or, under separately approved `HttpAny`, any HTTPS host whose resolved address is public. The broad path resolves once and dials a checked address; mixed local/public answers refuse. Both paths keep no redirect and request/response size bounds (host 6.8, 19.4; `spec/design/S481.md`). A preview holding `HttpAny` has no real-network path (scoped fakes only). Legacy `https-stream` retains named-host authority only. |
| Followed read (P21) | Other locations from a mod with a `FollowedRead` grant | the first current explicitly followed base of a followed, non-compromised record; local-address guard at every connect; bounded GET beneath its path, no redirects or credentials (host 6.14) |
| Host-made folder (P16) | Projects, configuration, account files and other mods' roots from a granted mod | the host creates an empty root beneath its fixed private parent, outside these locations; it stores the root identity per installed identity, refuses links, hard links and escapes, and rechecks every operation (host 6.13). The app cannot submit a path. Agent protected reads also deny `folders/` (host 19.3). |
| Followed keys (P16) | The participant's follow graph and installed publisher inventory from ungranted mods | per-mod `FollowedKeys` check on each call; app provides only `Dist::followed()` public key, optional base and compromised flag; no private identity material (host 6.11) |
| Mod signing (P17) | The participant's identity from hostile or ungranted mods | `IdentitySign` checked before public-key read and before and after each app confirmation; one yes for one purpose and payload digest; key stays in log; domain-separated signed bytes (host 6.12, app 6, dist 5) |
| Origin | The host and other mods from a page | one origin for each mod; a strict content policy; `/call` accepts only the exact origin |
| Broker | Mods from each other | the caller comes from the transport, never from the request; a grant check at each call and at each answer of a collect, except a method call on an object the caller holds (section 4, objects); no cycles of call and collect links; a provider reader channel is keyed by the executing mod's installed identity, never an identity supplied by its caller (S460) |
| Page adapter (S460) | A provider's reader presence from a forged page claim | `reader-stream.attach` accepts only the host's live connection of the executing mod's own page; the adapter owns returned stream handles and ends them when that connection closes or a later attach replaces one; no page field can set reader presence (host 6.6, `spec/design/S460.md`) |
| Objects (F-RUN-17) | A maker's state and authority from mods that do not hold its object, and from holders after a withdrawal | the object stays in its maker's store; each call goes through the host, which checks the object's generation (a fence) and the holder's handle; a handle moves, never copies; the maker's authority is used only through its own methods. What a holder may then do with that authority is the maker's design (F-MAKE-7), not a host check |
| Toolset | Mods and the participant from an agent | only the calls of the toolset; a token for each run; no request with an `Origin` header |
| Local API | The participant from web pages and local programs | no request with an `Origin` header; no request has authority without the confirmation floor |
| Builder | The maker's device from mod source | offline build, locked dependencies from a reviewed allowlist, no build script or procedural macro in the mod; unit tests run as Wasm with no capabilities |
| Verification | The participant from web hosts and other people | signatures, a hash chain, package hashes; fork detection |
| Confirmation floor | The participant from agents and tools | each install, grant, signature and pick of a provider needs a confirmation in the app, with the participant-authorized unattended release workflow as the release-only signing exception (F-AGENT-4, F-PUB-10); only a participant-started new-home import may reuse a configuration as confirmation, after it verifies against the home's identity and exactly covers the pinned releases, approved grants and bindings; a continuing-home import asks again; the app arms the one-shot initial digest only from dist's verified configuration during `configuration_import` (F-CONF-3; host 12.1, app 9.4.1 and dist 4.1.1) |
| Manager (step 10) | Mods and the participant from a managing mod | the `Manage` grant checked at each function and before each effect; reads, three reductions (disable, withdraw a grant, close a page) and opening a page only; every install, update, enable, grant and removal is a request that the app decides in the consent view, which names the manager, one open at a time; an effect happens when the manager's call makes it (C3); `Manage` and `IdentitySign` cannot coexist in one mod world; no signature, no consent answer, no identity (W35; host 6.10, app 17) |
| Install (step 7) | The participant's machine from a tampered download | TLS to GitHub; the SHA-256 of the archive from the `SHA256SUMS` of the same release, checked before any file is written; the version checked against a pattern before it reaches a URL; removals only of paths that watane installs, whatever the receipt says; no root; the toolchain only after a typed yes; a release built with a read-only token and no cache (`install/TECHNICAL.md` 3.2, 5, 7, 8.5, 10) |
| Agent layer (step 11) | The participant, their folders and accounts, and other mods, from agents and from the mods that run them | the properties of agentic-harness 14 that watane files hold: a mod cannot widen `claude` past its launch (one argument per value, fixed flags, the host owns stdin, `initialize` and `init` checked); a mod cannot run a denied skill by name (a message that starts with `/` is refused, `slash-command`); a failing check cannot let a tool run (`onFailure: block` confirmed); a check answers `none` or `deny`, never `allow`; writes cannot plant code that runs later (protected paths); other mods’ folder roots cannot be read (`<home>/folders/` denied to file tools); no mod sees a credential that the app or the host holds (tokens and keys stay with the app and the host; MCP tokens on fd 3; handle names, not handles; `claude`'s file tools denied the credential files and any `allow` answer outside the workspaces); a plan token goes only to OpenAI's agent endpoints and a judge key only to its judge (account binding, no redirects, `POST`, the origin of the provider's `[http]`); a mod in the middle gains no authority (consents per origin client, carried by identity and checked where an effect lands, and no timer left carrying a removed mod; a mod can read the resolved origin client only during its own timer firing, and that read confers no authority (host 19.6); a subscriber is its own origin client; a toolset consent covers only the functions it named, less those of a removed mod or a new manager; the providers' `sessions` refuse any caller but the kernel); a session is private (one consumer; the host records the owner of each session and toolset and checks it at each method); outside effects happen when a call makes them (C3), so a repeated call changes nothing only where the maker gives it a key or a numbered item; an ask shows the call that will run (the host builds each `ask`, `check` and `ask-resolved` item itself) (W38, W39; host 19, app 19) |
| Vault and gateway (decided 2026-12-02, not built; section 9) | The participant's secrets from the mods that the participant did not grant them | the host keeps no secret for mods (F-VAULT-1); a mod reads a secret only through a granted call to a vault, or the grant `Env { prefix }`, which never yields a variable that the host uses and shows the matching names; a request scope reaches only the provider it was approved for, only for that caller, unchanged, and a changed scope is a new grant; a preview gets fixture variables only |
| Node (step 8) | The participant from other machines | the caller's node key from the QUIC handshake; class from the device list only; limits in bytes before work; pull only; pairing confirmed in the app (`net/TECHNICAL.md` 6) |

> 0.2.0: built in A3 (the instance, the budget, the trap rule) and A4 (`wasi:http@0.3`, host
> resources, the effect rule); until then the code limits memory for each call, has no handle
> budget, checks with `https-stream`, and applies a request after its chain commits.

For the step 11 shell grant, the host sets
`permissions.blockReadsOutsideWorkingDirectories: true`. Claude's sandbox
then blocks reads outside the workspace folders and permits the system and
toolchain paths it requires. Its network
allowlist and strict mode cover sandboxed commands. Claude's in-process
`WebFetch` follows one `WebFetch(domain:<d>)` permission allow per listed
domain and has no permission prompt surface. The host sets one
`permissions.deny` rule for each Claude Code 2.1.330 built-in
preapproved WebFetch host absent from the participant's list; deny wins over
Claude's preapproval. A redirect to a different host requires a fresh
matching rule, except that Claude follows a redirect between hosts that differ only
by a leading `www.` (A3.2). `WebSearch` runs on Anthropic's server-side
backend and reaches no host from the participant's machine. No host egress
component is used (V27). WebFetch also contacts `claude.ai` for its own
domain-safety preflight, regardless of the participant's list.

Not protected in the first version:
- Where authority goes once an object is handed out: the plan shows the grants between mods,
  not which objects will pass between them at run time. The design guide (F-MAKE-7), the agent
  check (F-MAKE-8) and people's own evaluations (V6) cover it.
- A holder of an object whose methods leave no room for `gone` ends its instance when the
  maker is stopped or removed (section 4, objects); the plan warns of it (F-INST-17).
- An explicit last-object drop waits for the maker's destructor; disabling the
  holder during that wait also waits until the maker ends (S524 review R3.1).
- Hostile WIT type DAGs (pkg 4.7): `scan_signature` repeats work on shared type
  branches, so a small WIT can make `Mod::read` take exponential time and stall
  plan or install. Memoization that preserves the depth refusal is upkeep.
- Dynamic `Val` imports other than `reader-stream.write` can lift a byte list
  into one host value per byte before that import checks its size. This can
  amplify host memory while one call runs. S460 uses a typed `Vec<u8>` lift
  for `write`; converting the older imports is separate upkeep.
- Cancellation (`spec/design/S434.md` 2.2; `spec/design/A1.md`): dropping a caller's future does not stop the callee's task,
  and the host cannot stop one task of a mod; it only signals it and closes returned stream ends (host 6.6
  step 7). It closes returned stream ends, but a returned future end stays pending: Wasmtime 51
  cannot close that end without fabricating a value or ending the whole instance. A mod that ignores the cancellation signal keeps its own task running until it returns or
  the person disables it; it holds its own instance and may hold a provider's delivery queue as described below. A cancellation by another mod never traps the
  callee (host 6.7, rule 3). A refused nested call may leave pending tasks in several mod instances,
  each until it returns or its mod is disabled. A3 builds what this entry describes.
- A mod that holds a nested emit chain open also holds the delivery queue of each provider whose event it caused.
- Host refusal with a WIT error (host 6.7, rule 1): a guest that receives the
  error can run on despite its caller's call having failed and its cancellation
  signal being set. It holds its own instance, and a nested emit chain can also
  hold provider delivery queues as above. The host fences its later imports and drops its
  uncommitted transaction, so the task cannot commit or deliver a successful
  result; the person can disable the mod to end its instance.
- Parked nested refusal (host 6.2): a refused nested call holds its lifted arguments on the host until its task ends, so a hostile mod can hold about 48 host bytes per refused list byte many times over until the person disables it.
- Inbound allowance (host 6.2): a caller mod can fill its own allowance into a callee (100 tasks,
  1 000 handles, 16 MiB) and make its own calls to that callee fail `limit`, `inbound`. Many callers
  can fill the callee's total (1 000 tasks, 5 000 handles, 32 MiB) and so block each other's new
  calls to it and the pipe items of calls in flight, which wait until room frees.
  A callee that ignores cancellation keeps its caller's inbound allowance occupied until its task ends.
  The allowance bounds what callers lower into a callee and what a provider lowers into its caller. A provider that sets no `backpressure` (host 6.6
  step 2) can still exhaust its own budget under many callers, and then host 6.7 applies
  (`spec/design/S434.md` 2.1). A pipe item larger than the pair allowance (16 MiB, 1 000 handles) could never fit; the host drops
  it at once and closes both ends of its pipe, never leaving it waiting: the producer's next write and the
  consumer's read fail as on a closed pipe, and the host logs `limit`/`inbound` with the pipe's link;
  neither mod receives a `limit` error value for it (host 6.2). Tool calls are not charged
  to this allowance; their own bound is 32 in flight per `/mcp` token or `toolset` (host 6.2, 10.3).
  A3 builds what this entry describes (A4 the tool-call bound).
- Detached commits can queue host-side events, publications and chains behind a subscriber that does not return; neither the instance memory allowance nor the inbound allowance covers that queue, so load can exhaust host memory (host 9.2).
- Pipe sum (C9, `spec/design/S434.md` 1.1): the byte budgets of host streams are gone and no cap replaces them. Each pipe
  and page reader holds one item, or one read of at most 64 KiB of a `stream<u8>` (host 6.6 step 5), and an item is bounded by the
  memory limit of the instance that made it. The sum over all pipes of all mods has no cap: it
  is device use, which V5 leaves to quitting watane and removing the mod.
- S433 (V5; spec/LOG O-1): a looping mod holds its call thread and lock until the person disables or removes it, or restarts watane. Calls queued behind it hold threads too; nested calls can hold multiple locks. A detached event drainer can stay parked while other emitters keep their queues nonempty; up to one thread per detached emitter then retains a Host reference until all emitter queues empty. A synchronous shared `workflow.status` import can likewise wait for its provider while holding the caller's instance (host 6.4). If disabled or removed mod A waits at, or runs inside, mod B's call, A ends when B returns or the person disables B too; A's removal waits that long. Tables and nested stores retain their size bounds but can occupy that memory for the same unbounded duration. Event outbox count and byte caps are per invoke, not per chain: sibling nested invokes can accumulate more events in one chain. Effect-log count and byte caps are per chain (host 6.2); a subscriber that overflows the log or, through a link made before S466, answers a legacy collect with the wrong element type can fail the collector's whole call. A collect's answers can occupy unbounded host memory before lowering; a typed answer reaches the inbound check only after it has been built there. The inbound charge counts at least the receiver's canonical flat size, including a conservative floor for tiny elements; the guest's own lift overhead remains unmetered under V5. These are accepted device-use limits under V5; other host allocations remain subject to their existing bounds.
- P22: the protected environment registry lists names the host and app code read and Claude receives; a library's non-secret tuning variable is not listed. Names added after consent opens may be read under an approved prefix. A granted mod may retain or relay a returned value. Displayed control and backslash escapes still leave lookalike escape sequences, combining marks, and Unicode normalization forms that can make different scopes look alike; the provider may disregard the scope. A different folder mod installed later under the same `local/<slug>` receives that caller identity's approved scope, as with the existing local-identity limit.
- P22 scope relay: an intermediate caller may forward an unscoped request using its own approved Call scope; the provider sees the intermediate caller and that caller's scope.
- P22 consent races: a manager re-grant checks the displayed Call and scope before granting, but the check and grant are not atomic; an update can commit between them. A Call withdrawn while an update consent is open may be checked in that consent and granted again when the participant approves it.
- Unattended releases (S425): whoever controls the release secret store or obtains its copy of the participant's identity seed can sign as the participant, including other kinds of statements and other signing domains. Agents are directed not to read, copy or print the seed. This is a policy for agents running outside Watane. W39 does not enforce it. A coding agent given the participant's own GitHub login is that GitHub actor and can submit control-ref requests. Such a login supplies no app handoff proof. Agents use scoped dispatch credentials under S425. The workflow checks limit the trusted release program. An unattended release can reach followers without a new question and run under existing grants under F-INST-7, just like an app-confirmed release. The key itself carries the full identity authority. Disabling the workflow stops authorized automation, and withdrawing a release warns readers that see the withdrawal. Neither operation invalidates a copied seed or retracts a signature. A leaked key requires a new channel key and explicit migration of trust and pins.
- P21: file names the mod requests can carry its data to explicitly followed locations; eligibility responses reveal to the mod whom the person follows, and requests reveal that interest and the person's IP to those hosts. A granted mod may retain or relay bytes it read. A followed host may track requests or lie about content; TLS authenticates the host name, not the member. An in-flight request may finish after withdrawal or unfollow. A person-given name may resolve inside their network; the local-address check refuses the connection. Dist 4.5 records the address-translation limit for embedded IPv4 forms interpreted only by a local translator (including network-specific NAT64 and Teredo).
- P16 folder (A3.1): a granted mod may plant scripts or data in its own folder; if a person later deliberately runs or opens them, they execute with that person's authority. Data already read or copied out cannot be recalled after withdrawal. A granted provider can relay folder contents to a caller with only a `Call` grant.
- P16 folder host cost: host-side work per call is bounded by the folder operation limits, not the mod memory limit.
- P16 folder R1.3: a crash between exclusive creation and catalog commit can leave an unbound random root; the host does not sweep unrecorded roots, because a sweep cannot distinguish them from a person’s files. The root is inaccessible to mods and must be cleaned up by the person.
- P16 folder A1.3: a crash after a delete-data catalog commit and before folder deletion can also leave an unrecorded root. It is inaccessible to mods and needs manual cleanup.
- P16 folder delete-data limit: a hostile granted mod can make deletion of its own folder fail by creating a deep or otherwise undeletable tree; the root remains inaccessible and `Host::open` logs and skips failed orphan cleanup so other mods still open.
- P16 folder identity limit: a local mod reinstalled or updated under the same `local/<slug>` identity inherits its kept or bound root, just as kept state does; an update with no new grant needs no confirmation.
- P16 AR1 (folder): an operation already under way may finish after withdrawal, including an atomic rename after the final grant check.
- P16 AR2 (folder): a malicious local mount under the fixed parent may block I/O; bounded operations and timeouts cannot guarantee interrupting a kernel wait.
- P16 AR5 (folder): a deleted root identity may be reused by the filesystem; a local actor must cause this.
- P16 AR6 (folder), A3.2: bind-mount aliasing or control of the host home by a local actor may expose otherwise protected files; the host cannot detect every alias. The local actor is outside the mod grant boundary.
- P17: a person may approve malicious bytes; the app shows the asker, exact purpose, length and digest, not a decoded statement. A returned signature stays valid after withdrawal. A granted provider can relay an ungranted caller's ask, and an agent tool call can open its prompt; each needs the person's yes. A public-key read without a per-read prompt may reveal the key of a never-published home, linking the participant to what the mod sends. A mod's queue of asks can delay other consents. While a mod's signing prompt is open, other calls into that mod wait; disabling or removing it does not interrupt a P17 prompt: `still_granted` refuses after the answer or after its 600 s timeout, and removal waits for that call lock (host 6.3). After backup restore on a new home, the local P17 signed marker is absent: the person can choose to join machines and delete a key that made P17 signatures. A `local/<slug>` asker names no publisher; any folder mod with that slug signs as it. A mod verifies signatures itself: a logic part's allowlist has no Ed25519 crate yet, so a page verifies with WebCrypto Ed25519, or a later slice adds a reviewed crate to the allowlist.
- Saved configuration (log 4.4, host 12.1): someone holding another person's identity seed and signed configuration can start a home under that identity and install its exact grants without a new prompt. Possession of the seed is outside this model, as for P17 backup restore. A participant persuaded to restore an attacker's seed and file may import the attacker's grants (A3.3); verification also does not check whether the own channel is compromised after seed theft (A3.4). A hostile host at a derived pin base can serve an older chain prefix and hide a withdrawal published after the save; the pinned bytes and grants are those approved (S403 A4.1).
- P16: data a mod already read stays with it after withdrawal. A provider with `FollowedKeys` may relay keys to a caller whose own plan shows only a `Call` grant; a network provider may send a caller's data.
- P16 AR1 (Http): a `wasi:http` request or body already under way may finish after withdrawal; new requests are refused.
- P16 AR3: a granted network hostname can resolve to loopback or LAN; the existing checks do not block these addresses.
- P16 AR4 (FollowedKeys): a stored followed-channel base may be private or LAN; the list shares it with the granted mod.
- the maker's own binary can write a false ready line during a local preview;
  that binary is part of the maker's trusted tools;
- before an agent session is initialized, stopping during a consent wait can
  leave its question open; closing it by mapping Stop to cancel before
  `initialized` is agentic-harness's console's to do;
- another program of the same user. It can read and write the files of the home, and
  it can call the loopback addresses of the host as if it were a page;
- a compromised operating system;
- a vault or gateway mod that the participant granted, within its grants:
  two mods may hold the same prefix; install consent names the other mods that hold it. Each granted mod sees the secrets it reads and the requests and answers it carries,
  and watane does not check that a provider honours a request scope
  (F-VAULT-4); the participant chooses which ones to trust;
- A scope can contain lookalike characters or enough escaped LF text to push details below the fold. Consent isolates the scope and displays controls and backslashes as escapes, but a provider interprets its original text and may disregard it (R4).
- Environment names added after install may be read under an existing prefix without having appeared in install consent; the app shows the names present when consent opens and refreshes manager details. A Finder start and a terminal start may have different process environments.
- a fault in Wasmtime: all mods run in the host process (decision W7);
- a web host that withholds new statements. It can delay, but not forge;
- two independent writers using one identity can fork the channel. A home
  restored from a backup or an app older than the enrollment slice can
  write without observing an enrolled channel's fence. Replaying a prior
  enrollment as the participant can also defeat that fence if a controller
  accepts a stale export or enrolls over an open slot. Own machine
  replicas hold no identity (W33). S425 requires an exclusive writer
  handoff between the enrolled app and workflow (W43).
- a compromised repository, maintainer account or release workflow: it can
  replace the archive and its checksums together, and the piped script is not
  covered by a checksum (`install/TECHNICAL.md` 5, 10);
- a compromised own machine, within its trust: it can withhold, and lie
  about completeness, until the participant removes it (`PEERS.md` 12);
- the agent layer (step 11), beyond its boundary (agentic-harness 14): the
  shell grant's network allowlist names a host, not a port, TLS SNI or HTTP
  Host header; a listed host may be used with any of those values; the
  judge account reaches any `POST` path of the origin the participant
  entered; `claude` itself within its limits, and a prompt injection within
  what the profile allows; an allowed package-runner word (`test`,
  `install`, `add`, `ci`, `uv pip`, `sync`, ...) runs the project's own scripts, and an
  allowed command's own options (`git -c`, GNU `sed`'s `e`) or a first word
  that the allow list misses can run others, inside the shell grant's
  sandbox only, and only for a profile the participant made or adopted with
  that allow rule; an allowlisted domain may resolve to loopback, LAN or
  link-local addresses (V27), and the participant owns that network list;
  preapproved WebFetch hosts that Claude Code adds after 2.1.330 stay reachable
  until the host's list and the CI pin are bumped (A3.1); Claude follows a
  redirect between hosts that differ only by a leading `www.` (A3.2); the
  refusal of an unlisted host for a sandboxed command rests on a CI probe
  (A3.4, host 19.3); unmeasured: with a nonempty list, the system trust service
  `com.apple.TrustEvaluationAgent`, outside the Seatbelt profile and sandbox
  proxy, may fetch AIA `caIssuers` and OCSP URLs named in a certificate it
  evaluates, and those URLs may name any host, not only a CA host (the human
  accepted this #262 residual on 2026-12-01; host 19.3); whether a
  subagent prompt that starts with `/` runs a skill (not probed, V26); a
  duplicate key nested in an ask's `input` is read last-wins, so the ask
  shows the call that will run only while the host serializes the item
  itself rather than passing `claude`'s bytes (host 19.3); the plan usage of
  the participant's own Claude or ChatGPT account. Claude's read block
  re-opens other `~/.claude` folders, including `plugins`, `skills`, `rules`,
  `agents` and `commands`; participant hooks or plugins may put secrets there. The
  host narrowly denies reads of `~/.claude/session-env` and
  `~/.claude/plugins/data` in shell sessions. The host omits
  `CLAUDE_CODE_OAUTH_TOKEN` from shell starts (Q39 b), and workspace and
  account consents include their provider (Q38). Still open in host 18:
  one session reading another's scratch or run folder (Q40); a
  symlink planted in a workspace past the deny rules (Q41); `say` content
  shape and lookalikes of `/` (Q43).

## 7. Decisions of this fresh start

Each one closes a gap of the old specification. Veto any of them.

| # | Decision |
|---|---|
| W1 | Six subsystems (eight from step 8: `net`, `node`). `host` is one subsystem; its inner modules need no cross-subsystem contract. |
| W2 | The WIT world is the contract. `mod.toml` holds only what WIT cannot say. Grants come from the world. Consents (workspace, account, toolset) are stored with the grants (host 4.4; W38). |
| W3 | An installed mod has one model: a verified folder in the home. A mod has at most one logic part. |
| W4 | A local mod installs unsigned and is marked local. |
| W5 | A preview has no identity and no data of the participant. It grants each mod what the mod declares, with no question, except that it refuses the two Claude Code grants and the accounts: dev's fakes stand in (W38; dev 18). |
| W6 | The home host gives a toolset token only in the app, or from a toolset consent of the participant (an agent's handle, W38). A preview prints its token where it starts. |
| W7 | All mods run in the host process, in the Wasmtime sandbox. One process for each mod is a later hardening. |
| W8 | Pages are served only on the origins of the host, also inside the app. |
| W9 | An ungranted import is a stub that fails at the call, not a failure to load the mod. |
| W10 | Distribution is static files first. Direct transfer between own machines comes in step 8; between friends and strangers later (`PEERS.md` 10). |
| W11 | The first version has no trust policy. Safety is signatures, hashes, fork detection, isolation and consent. |
| W12 | An agent has a toolset and a token, and the confirmation floor holds. Finer tool controls come later; the agent layer's boundary is W39. |
| W13 | `dist` uses app confirmation for app statements and other signature paths. The participant-authorized release signer may sign only `release` entries on the enrolled own channel outside the app (F-AGENT-4, F-PUB-10). P17 signs purpose-labelled mod bytes only after a fresh app confirmation. Mods cannot access the key. `net` signs only with its own node key, and only the forms of `net/TECHNICAL.md` 4.3. |
| W14 | `deps.json` pins the publisher of each provider. |
| W15 | The statement kinds are `profile`, `release` and `withdraw`. Step 4 adds the kinds of an index: `list` (a mod), `include` (another index) and `unlist` (dist 4.1). |
| W16 | A release is named `<publisher key>/<slug>@<version>` outside its channel. |
| W17 | The slug and the version are in the WIT package line `mods:<slug>@<version>`, not in `mod.toml`. |
| W18 | After a restore of the identity, nothing is signed until the newest statement of the own channel is known. |
| W19 | A confirmation with no answer is a no: closing the consent view, quitting the app, or 10 minutes without an answer. |
| W20 | An index is a channel, not a new thing: any channel may hold `list`, `include` and `unlist` statements, and it is an index for a participant who chooses it from its link. The own channel always counts. A listing names a mod, never a version or bytes: those come only from the publisher's channel. (step 4, S26 draft) |
| W21 | Includes go one level deep: the listings of an included index count, its includes do not. A home reads a bounded number of channels because of listings (dist 5.9), and never a listed address on its own device or network. (step 4, S26 draft) |
| W22 | Search is local: a filter over the channels already read and verified, by words in the text, by publisher key and by interface (offered, sent as events, or used). No network, no global ranking; the order uses only the participant's own choices. (step 4, S26 draft) |
| W23 | watane ships with no index and no default channel. The participant adds the first index from a link that a person gave them. (step 4, S26 draft) |
| W24 | A derived mod names the release it was made from in `mod.toml` `[origin]`; the release body carries it (pkg 7, since step 3). It is the publisher's claim: watane shows it as such and never checks it against the origin's channel. The origin is the direct parent, not the first ancestor. (step 5, S32) |
| W25 | A provider's channel that this home has no record of is read from the bases of the live `list` and `include` statements that name its key in the channels the home already reads (dist 5.11). When a release depends on a provider of another publisher, the publish asks the participant to `list` that provider in the own channel, so the consumer's channel says where its providers live. No new format. (step 5, S32) |
| W26 | A mod **fits** in place of a named provider when it has the same slug and satisfies every interface that the consumer calls or subscribes to from it (pkg 5.2), whatever its publisher. It binds only after the participant picks it in the consent view; the host keeps the pick as a bind of that consumer, asks for each new bind, and deletes the bind when the picked mod is removed (host 4.5). (step 5, S32) |
| W27 | A preview matches a provider by slug and interface, not by publisher: it holds no participant data (W5), and dev installs a published provider there from a folder. (step 5, S32) |
| W28 | The mods that derive from a mod are a search over the channels already read, filtered by origin publisher and slug (dist 5.10); no new statement. (step 5, S32) |
| W29 | A mod with source has its own git repository; `mod.toml` `repository` names it, so the signed package carries the link. Packages stay in the channel's site folder: `dist`, `log` and the release body do not change. A fork on GitHub is never a trust fact: the origin is still the signed `[origin]` (W24). A derived mod's folder is a git clone of its origin's repository at the release's tag, used only when it holds the verified source; at its first `publish --push` its repository becomes a GitHub fork of the origin's where GitHub allows it, else a new repository with that public history (dev 10.4). (step 6) |
| W30 | GitHub is the default host, not a requirement (V4). `watane-dev publish --push` runs the maker's own `git` and `gh`; watane holds no account and no token (F-MAKE-6). The default base of the link is the raw URL of the site repository (`https://raw.githubusercontent.com/<owner>/<repo>/<branch>/`); GitHub Pages or any other static host also works, because the base is only where to read. Without `--push`, publish writes the folder as before; a maker on another host pushes it with their own git. (step 6) |
| W31 | A link names a channel by key and a **location**: a URI, read by the resolver of its scheme (`dist` 4.2). `http` and `https` are the only resolvers now; a node resolver comes with `PEERS.md` stage D3, and others (a purl, a content address) when a step needs them. A link whose scheme has no resolver here still parses: the listing stays live, and a read from it fails with the scheme named. So a later scheme never breaks an older reader's view of an index. |
| W32 | `net` is off until the participant turns it on. No relay, DHT, bootstrap host or public peer is on by default; each is one choice, named in its consent. A personal node serves strangers nothing in step 8. (step 8) |
| W33 | A replica holds no participant key: `log` and `dist` open a home with no identity, which can read, verify and store but never sign. Own machines are bound by a device list that the anchor's node key signs, never by a public statement. (step 8) |
| W34 | **Collect** (step 9): an own-package import whose function returns `list<T>` asks every granted subscriber and returns their answers concatenated, in local-name order; a function with no result stays an event; any other result is refused. It reuses the subscription link and the `Subscribe` grant: no new grant kind, no new file, no new host interface. A collect link is a cycle edge from collector to subscriber; event links stay no edges. A failing subscriber is skipped, not fatal; the collector does not learn who answered. Answers carry no source: a collector that must address one answerer later says so in the answer type (for example a command id), and reaches it with an event. |
| W35 | **Management interface** (step 10): the host offers the management of mods through `watane:host/manage`; importing it is the grant `Manage`, the fifth kind, shown in the plan like any other. What a manager may do follows the direction of authority. It reads (the installed mods, their grants, links and origins) and reduces (disable, withdraw a grant, close a page) directly, because a hostile manager can then only make things do less. It asks for each addition (install, update, give a grant, pick a provider) and for a removal that deletes data; the request goes to the consent view, which decides it as if the participant had started it (F-AGENT-4). A world importing both `manage` and `identity-sign` is refused by pkg; it never signs, answers a consent or reaches the identity. The app's own manager is a native view on the same functions. Designed in S73: the WIT and the effects in host 6.4 and 6.10, the grant in pkg 4.5 and 5.1, the consent words and requests in app 17. |
| W36 | **Main mod**: at start the app opens the main mod, else its manager (F-APP-1, F-APP-7). The choice is the participant's and lives in the app's part of the home; the host knows nothing of it. A mod proposes itself with `main = true` in `mod.toml` (pkg 4.2), and only a mod with a page may; the app takes the proposal at install when no main mod is set. A shell is a mod like any other: there is no application level above mods. |
| W38 | **The agent layer** (step 11; agentic-harness TECHNICAL, N3 accepted 2026-11-20): mods run agent sessions on the participant's own Claude or ChatGPT plan. It is a layer of mods on the host: the kernel `mods:agent` and the two providers `mods:claude-code` (unchecked, and checked by a judge) live in their own repositories. watane gives them the host interfaces of host 19 (streams, the launch of `claude`, HTTPS streams with accounts, agent tools, requests and timers, consents, errors), the two grants `ClaudeCode` and `ClaudeCodeShell` of pkg 5.1, the app's accounts and consents of app 19, and dev's fakes of dev 18 (the binary `fake-claude`, the test server `ScriptedResponses` with its judge origin). Consents (workspace, account `openai`, toolset) are kept by the host with the grants, per origin client, and withdrawn like grants. The host reaches tokens, keys and the `claude` path only through the in-process trait `AccountSource` that the app implements; with no app, or no entry, it fails `no-app` or `no-account`. watane holds no key and runs no service. |
| W39 | **The agent layer's boundary** (agentic-harness 14): a mod cannot widen `claude` past its launch, a failing check cannot let a tool run, no mod sees a credential that the app or the host holds, a token and a judge key go only to the endpoints they are bound to, a mod in the middle gains no authority (consent per origin client), a session is private to its owner, and the confirmation floor (F-AGENT-4) holds: agent runtime calls go through app confirmation for installs, grants and signatures. An authorized build agent may dispatch the separate release workflow in F-PUB-10. The security row and its "Not protected" lines are in section 6. An agent tool call may open a P17 signing prompt through a granted mod; each signature still needs the participant's yes, and the prompt names the tool origin client when known. The host and app files that hold each property are named in agentic-harness 14; a slice that changes one gets the adversary step. |
| W40 | **P16 network words and followed keys (proposed):** the existing `Http` grant and wire format keep their behavior, and its words say that it can send data. `FollowedKeys` is a per-mod, withdrawable read of followed public keys, optional bases and compromised flags, supplied by app. The host interprets no statement format. |
| W41 | **P17 app-confirmed mod signing (proposed):** import `watane:host/identity-sign` requests a withdrawable `IdentitySign` grant. A read returns the own public key; each signature over length-delimited purpose and payload bytes gets its own app confirmation. The result includes the bound asker identity. The message has prefix `watane/mod-sign/1\0`, distinct from log entries. Host never interprets a statement or verifies signatures; consumers verify. |
| W42 | **P16 host-made folder (proposed):** `PickedFolder` is a per-mod, withdrawable grant. The host creates and binds one new empty root under its private fixed parent; no picker, page or package supplies a path. The app approves or withholds authority. Confirmed and automatic updates retain a granted binding; a dropped import keeps the root unreachable until a later re-import and app grant. Withdrawal and keep-data removal retain the files; delete-data removal deletes them. |
| W43 | Release-managed maker projects prepare exact provider packages with the keyless dist helper, and take host WIT from the pinned Watane distribution. Preparation verifies as for app fetch, and builds use only verified cached inputs. The enrolled release workflow and app share one channel writer, with a durable handoff and a release-only unattended signer. The participant provisions the signing environment, and each signature with their identity outside that release operation uses the app (F-BUILD-5, F-PUB-10, F-AGENT-4, dev 10.3.1 and 10.4.3, dist 5.2.1 and 5.7.1). |

## 8. Build order

| Step | Build | Done when |
|---|---|---|
| 1 Make | `pkg` (mod folder, world, grants, pack); `host` (run a mod, state, pages, toolset, preview); `dev` | J1 passes |
| 2 Run together | `host` (plan, install, links, grants, events, removal); `app` | J2 passes |
| 3 Publish | `log`; `dist` (own channel, publish folder, follow); the confirmation in `app`; `watane-dev publish` | J3 passes |
| 4 Find | `dist` (index, search, updates, withdrawals); the views in `app` | J4 passes |
| 5 Build on | `dev` (derive, depend on a release); `host` (binds); `dist` (provider bases, derived search); `app` (fetch, pick, derived view) | J5 passes |
| 6 Share on GitHub | `pkg` (`repository`); `dev` (`publish --push`, `new --from` forks the repository) | J3 and J5 pass with GitHub as the host (in tests, local git remotes and `fake-gh`, dev 15.4) |
| 7 The real world | `install` (a person can get watane: J7); then nothing new: each fake of the journeys gives way to the real thing (`factory/PLAN.md`) | J7 passes on a clean Mac; the journeys pass on real hosts and machines |
| 8 Own machines | `log` and `dist` (a keyless open; the holder methods); `net` (stage D1 of `PEERS.md`); `node` (`watane-node`); `app` (turn on, pair, devices, relay, DHT switch) | J8 passes |
| 9 Extension points | `pkg` (the event or collect rule of an outlet function); `host` (collect in the linker and the call algorithm; collect edges in the cycle check; fakes for collects in `Harness`); `dev` (collect fakes and answers in contract tests, the template text); `app` (the words of a subscription) | J9 passes |
| 10 Own manager | `pkg` (the `Manage` grant, stage 11); `host` (`watane:host/manage`, its requests to the confirmation, manage fakes in `Harness`; stage 11); `dev` (the manage fake and `manages` in contract tests; stage 13); `app` (the words of the grant and of each request, the windows a reduction closes; stage J, after stage I) | J10 passes |
| 11 Agent layer | `pkg` (two grants); `host` (interfaces of host 19, stages A1 to A5); `dev` (`fake-claude`, `ScriptedResponses`; dev 18); `app` (accounts, consents, the `claude` setting, the judge key; stage L) | the watane parts of stages A to E of agentic-harness 17 pass; J11 passes (on the real `claude` with the consent steps at stage C) |

Factory (VISION step 6) follows the agent layer. See the [draft build order](design/factory/TECHNICAL.md#6-build-order-after-this-design).

A journey test drives the real programs. A step is not done on the tests of
one subsystem alone. J1 lives in `dev/tests/`; J2, J3 and J4 live in
`app/tests/`, because they drive the app. J5 lives in `app/tests/` too.
J7 lives in `install/tests/clean_mac.sh`, because it needs a clean Mac.

## 9. Not designed yet

- F-RUN-17, F-RUN-18, F-INST-17 (objects between mods): designed in section 4 (objects across links); the host, pkg and app documents and the code follow in one slice, and until it merges they still describe the old rule (host 6.6 step 4). Not designed yet: the consent before a `session` is handed on, which mod's settings govern a moved `wasi:http` request (its size limits and timeouts), a `toolset` that moves, and typed streams between mods, which wait for a Wasmtime version with a generic reader (about 53 or 54; wasmtime#11161).
- F-MAKE-7 (the design guide): not designed yet. F-MAKE-8 (the agent check before install and before publishing): not designed yet; it comes after packaging and distribution work well.
- F-INST-12, F-INST-13, F-INST-16: designed in S403 (`pkg` 4.2 and 7, `host` 4.2 and 4.3, `app` 6.2 and 9.4.1); S404 builds them.
- F-INST-14: not designed yet (update settings and auditor statements); F-INST-15: startup check designed in `app` 9.5 and `dist` 4.1.1, built in S405.
- F-CONF-1 to F-CONF-5: designed in S403 (`log` 4.4, `host` 12.1, `app` 9.4.1, `dist` 4.1.1; design rationale in `spec/design/S403.md`); S405 builds them. Local entries are reserved in version 1 and built later.
- F-RUN-16: the library `watane-durable` that each workflow mod links keeps its journal in that mod's own state and resumes through its timers; every durable workflow offers the shared interface `watane:workflow@0.1.0` (`spec/design/S434.md` 4). A mod that runs other mods' workflows, for handing a running workflow between mods, comes later on the same interface.
- F-LOOK-1 and F-LOOK-4 for the app are designed (`app/TECHNICAL.md` 5.3.1 and 5.2). Not designed yet: the menu of stage I beyond its tokens, and mod windows.

Steps 1 to 3 are designed in the documents of the subsystems: the builder
allowlist and the contract test form in `dev`, the grant words in `app`,
the local name in `host`, the published folder, the link and the statement
bodies in `dist`, the backup format in `log`. These wait for their step:

Step 4 is designed (S26 draft, W20 to W23): the statements of an index,
the read set and the search in `dist/TECHNICAL.md` 4.1, 5.9 and 5.10; the
find view and `/api/search` in `app/TECHNICAL.md` 7, 8.2 and 9.6;
`watane-dev search` in `dev/TECHNICAL.md` 10.

Step 5 is designed (S32, W24 to W28): `new --from` and `add --release` in
`dev/TECHNICAL.md` 10; binds and the preview rule in `host/TECHNICAL.md`
4.2 and 4.5; provider bases, `Fetched.link` and the origin filter in
`dist/TECHNICAL.md` 5.7, 5.10 and 5.11; `/api/fetch`, the pick request, the
provider listings of a publish and the derived view in `app/TECHNICAL.md`
6, 8.1, 8.3 and 9.7.

Step 6 is designed (S40, W29, W30): the `repository` key and its grammar
in `pkg/TECHNICAL.md` 4.2 (pkg stage 8); `publish --push`, the fork of
`new --from`, their results, errors and warnings in `dev/TECHNICAL.md`
10.4 (dev stages 10 and 11). In the default suite, a local bare
repository per GitHub repository, git's own `insteadOf` rewrite of
`https://github.com/`, and `fake-gh` on `PATH` stand in (dev 15.4); J3 and
J5 each gain a journey on that stand-in (`app/tests/it/j3.rs::ac2_j3_github`,
`app/tests/it/j5.rs::ac2_j5_github`), served from a clone of the pushed site
repository. Only the opt-in `real-github` journeys reach GitHub, in
throwaway repositories they create and delete (app 11).

Step 7's first slice, installing, is designed (S50a): `install/` holds the
script, the release archive, the checksums, the Gatekeeper step, the release
workflow, upgrade and uninstall, and the clean-Mac test (`install/TECHNICAL.md`
1 to 12; build plan in 11). Linux is stated out of scope there (9).

Step 8 is designed (`PEERS.md`, `net/VISION.md`, `net/FUNCTIONAL.md`,
`net/TECHNICAL.md`; W31 to W33; S59): `node/` (the holder over `dist`, the
calls to `net`, `watane-node`; node stages 1 to 3), the keyless open in
`log/TECHNICAL.md` 5.5 (stage L6), the keyless open and the holder methods
in `dist/TECHNICAL.md` 5.12 (stage S8), and the views in
`app/TECHNICAL.md` 9.8 (stage G). W31 changes the link parser
now, before any second scheme is published.

Step 9 is designed (W34): the outlet rule in `pkg/TECHNICAL.md` 4.5; the
collect in `host/TECHNICAL.md` 4.2, 6.4, 6.6 and 9.4; fakes and answers in
`dev/TECHNICAL.md` 8.1; the grant words in `app/TECHNICAL.md` 4. It needs
nothing of steps 7 and 8, so it can be built beside them. J9 lives in
`app/tests/`.

Step 10 is designed (W35; S73): `watane:host/manage` in
`host/TECHNICAL.md` 6.4 and 6.10 (reads, reductions, requests, when they
take effect, the request table, the `catalog` page message, `Confirm::
{manage, reduced}`, `Requester::Mod`; host stage 11); the grant `Manage`
and its release encoding in `pkg/TECHNICAL.md` 4.5, 5.1 and 7.2 (pkg stage
11); the manage fake and `manages` in `dev/TECHNICAL.md` 8.1 (dev stage
13); the words, the consent requests and J10's tests in `app/TECHNICAL.md`
17 (app stage J). J10 lives in `app/tests/it/j10.rs`. The human answered
the six choices on 2026-11-16 (`host/TECHNICAL.md` 18, Q28 to Q33): a
removal that keeps the data, and an enable, are requests; a manager may
install from a channel the home does not read, after a first consent to
read its link; a manager may open or focus a page (`open-page`), never
while a consent is open; the consent view offers "Deny and stop asks
from <mod>", which withdraws `Manage`; and every party that may call a
manager uses its grant, like every grant (S82 builds Q30 to Q32).

Step 11 is designed (W38, W39; S95): the interfaces, streams, the launch of
`claude`, the accounts, the tools, the consents and the errors in
`host/TECHNICAL.md` 19 (host stages A1 to A5); the grants in
`pkg/TECHNICAL.md` 4.5, 5.1 and 7.2; the fakes in `dev/TECHNICAL.md` 18; Sign
in with ChatGPT, the consent words, the `claude` setting and the judge key in
`app/TECHNICAL.md` 19 (app stage L). Answered by the human on 2026-11-21 (host
18, Q34 to Q36): restart detection is the interface `host-info` with
`generation()` (host 19.1), `ask-resolved {by: answered}` carries `outcome`, and
the host-item rules of agentic-harness 4.5 (`ask-resolved`, `wrapped`) are in
host 19.3. The kernel and the providers are
specified and built in agentic-harness. J11 lives in `app/tests/`. It comes
before the factory (step 6) in the order of work, and numbers 11 only
because steps 7 to 10 were named first.

- F-VAULT-4 and F-VAULT-5: designed in S430 (`spec/design/S430.md`; pkg 4.2, 5.1, 7.1, 7.2; host 4.2, 6.15; app 4; dev 9); S431 builds them. F-VAULT-1 and F-VAULT-2 remain for the vault and gateway mods.

The human fixed these on 2026-12-02 (`spec/design/vault/PROPOSAL.md`, a
record): the host stays minimal, and the vault and the gateway are mods,
not watane subsystems (inferred: their own repositories). watane does not
recognise a vault or a gateway: a call to one is a `Call` grant like any
other. A gateway is a provider of an interface, so the participant picks
which one serves a mod (F-BUILD-3). A request scope is an opaque block in
the caller's `mod.toml` for an interface that it imports, carried in the
release (a new field of the release body, pkg 5.1 and 7.2), shown in the
install consent and read by that provider for its caller; pkg and the
host check only its size and form (inferred). A mod may set its own
`Authorization`, `Cookie` and `Proxy-*` headers except `Proxy-Connection` on direct `wasi:http`
requests to its granted `Http` or `HttpAny` hosts, under the same header
restriction and the `HttpAny` public-address check; the host still refuses
them on an account-bound request (the human; host 19.4). Legacy
`https-stream` retains its 0.1.0 header policy. S430 resolves the provider read as `caller.request-scope()`, an unversioned Call key, exact scope-byte consent, a 4096-byte limit and inert escaped consent text (F-APP-4). `Env { prefix }` uses a WIT import and `[env]` table; the WASI context of host 6.5 remains empty. The environment is that of the
app's process: an app started from the Finder does not see variables set
in a shell profile. A gateway with only named-host grants reaches only the hosts of its own `[http] hosts`
(pkg 4.2, at most 16), so its configuration cannot add a destination. A gateway separately approved for the S481 any-host grant can reach an HTTPS host its caller names, subject to the public-address check (host 6.8).
Once a gateway mod serves the Jev mod, a slice retires the account
`judge` (host 19.4, app 19.4) and the mark `judge = true` (pkg 4.2, app 16
Q13, dev 2.2); the account `openai` stays.

The main mod (W36) and the manager of the app are not a step: they are
app stage I (`app/TECHNICAL.md` 5.3, 5.4), with the `main` key in
`pkg/TECHNICAL.md` 4.2 (pkg stage 10).

## 10. Reference material

`../colos` holds the prototypes. They are reference, not a base: code is
written new here, against these specifications. Each subsystem names the
prototypes that taught the most.

## 11. Open

No question is open. O-2 is settled:

- O-2, settled (the human accepted `spec/design/S434.md` on 2026-12-08, C1 to C11 and H1).
  Which of watane's own mechanisms give way to the component model's async forms under TC-8:
  host streams, their ids, owner checks on streams, batches and deferral **moved** into the
  component model (futures, streams, `async func`) and into the mods' own code, with the page
  adapter and the kernel's own numbering; the byte budgets and the chain rule of requests were
  **removed** (C3, C9).
  Three mechanisms **stay** in watane, each with its requirement named under TC-8 (section 1):
  linking across mods (pipes), fences, and durable wake-up (`timers`). Durable workflows go into
  an optional **library**, `watane-durable`, with the shared interface `watane:workflow@0.1.0`,
  not into the host (section 9, F-RUN-16). System-one's start, poll and expiry become one async
  function and a durable run (`spec/design/S434.md` 5). Three host parts also stay, and are not
  among the three: the accounts, the owner checks of sessions and toolsets, and the `claude`
  launcher. Each part is built in A3 to A6 and released in R
  (`spec/design/S434.md` 6).
