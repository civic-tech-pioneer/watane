# host agent: technical specification

How the agent capability of `host` works today: the agent layer apart from Claude Code: streams, requests and timers, callers and consents, HTTPS and accounts, agent tools. It realises the requirements of
[FUNCTIONAL.md](FUNCTIONAL.md). Its sections keep their numbers in `host` (19), so a `TECHNICAL n.m`
citation anywhere in `host` resolves without naming this file; [the index](../TECHNICAL.md) maps each
number to its capability.

## 19. The agent layer

Realises: HOST-F-57, HOST-F-58, HOST-F-59, HOST-F-60, HOST-F-61, HOST-F-62, HOST-F-63, HOST-F-64, HOST-F-65, HOST-F-68, HOST-F-69, HOST-F-70, HOST-F-72, HOST-F-73, HOST-F-75, HOST-F-79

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

Only host resources cross links. A resource a mod defines stays refused in a linked
interface (6.6 step 5). `progress` carries `consent-pending(what)` at most once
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
  that. `V8` (15, A1) measures the cost and records it; whether to change this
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

## Not designed yet

Nothing beyond the entries of the sections above.
