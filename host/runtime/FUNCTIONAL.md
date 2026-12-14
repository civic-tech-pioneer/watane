# host runtime: functional specification

What the runtime capability of `host` does: running mods: the engine, limits, the linker and host interfaces, the call algorithm, state, events and collects, and the contract harness. It offers a call into a mod, with its caller, limits and committed state; event delivery.
Ids keep their `HOST-F-<n>` form, unchanged by the split; requirements that span capabilities are in
[the index](../FUNCTIONAL.md). Fixtures are in TECHNICAL 13.1.

## 2. Requirements

### 2.1 Sandbox and limits (serves V5)

- **HOST-F-6** The host must run each call of a logic part in a new sandboxed instance, with no directory, no environment variable, no argument and no socket. Traces: F-RUN-2.
  > 0.2.0, implemented in S443 (A3): the host runs each mod in one long-lived sandboxed instance, started at its first call or timer firing and ended at disable, update, removal or a trap, with the same denials; a trap ends that instance and fails every task of the mod.
  > 0.2.0 limit: a nested value whose lifted host copy passes the hostcall fuel budget ends the caller's instance with `trap` before the inbound check (host 6.2); at default limits this includes a 17 MiB byte list.
- **HOST-F-7** If a call exceeds its memory or nested-call-depth limit, then the host must stop it and report the limit by name. Calls have no fuel or wall-time limit. Traces: F-RUN-3.
  > 0.2.0: built in A3; until then the code limits each call. The memory limit is 64 MiB for each mod instance; the host must also refuse, with limit `handles`, a host import that would give it a handle past 10 000 in the instance, returning its WIT error and failing the task's call with that limit's code (host `TECHNICAL.md` 6.7); a trap by the guest's own handle past it ends the instance. The host must also refuse, with limit `inbound`, a new nested call that would put more than 100 tasks, 1 000 handles or 16 MiB into one callee from one caller (1 000 tasks, 5 000 handles and 32 MiB from all callers), failing it in the caller before anything is lowered (6.2). The same bounds apply to what a provider lowers into its caller; past them the caller's nested call fails `limit` `inbound` and nothing is lowered. That allowance counts nested calls between mods only; a tool call into a mod (`toolset.call`, a `/mcp` `tools/call`) is not charged to it, and the host must refuse, with limit `tool_calls`, a tool call past 32 in flight on one `/mcp` token or one `toolset` resource (6.2, 10.3; A4), beside the 32 calls in flight of a `/channel` connection. No refusal traps the task; if A3 cannot show that the instance goes on, it asks the product owner (6.7, rule 3).
- **HOST-F-9** If a mod without the storage grant reads or writes its state, then the host must fail the call with "not granted". Traces: F-RUN-2, F-RUN-7.
- **HOST-F-31** When a mod calls an import that is not linked or not granted, the host must fail that call with "not granted" and still run the mod for its other calls. Traces: F-RUN-2, F-RUN-5.
  > 0.2.0: built in A3; until then the code fails the call. A refused host-owned import must return its WIT `not-granted` error to the mod while the host fails the task's call with `not_granted`, drops its uncommitted writes, signals cancellation, fences later imports and goes on with the mod's other calls (6.7, rules 1 and 3). An admitted async nested `mods:*` call stays pending under rule 2.
- **HOST-F-34** A named-host network grant permits outgoing HTTPS requests only to its exact named host. A separately approved any-host grant permits `wasi:http` sends to HTTPS hosts the mod chooses, excluding every local address at the address actually dialed. A preview never reaches real network through that grant. Traces: F-RUN-7, F-RUN-10.

### 2.2 State (serves V1)

- **HOST-F-8** The host must keep private state for each mod, and commit the writes of a call only when that call succeeds. Traces: F-RUN-8.
  > 0.2.0, implemented in S443 (A3): the host commits the writes of a task when it returns its value, before the value is passed on; a commit that would lose another task's update fails `conflict`, and `state.commit` commits what a task wrote so far.

### 2.3 Callers and host interfaces (serves V2, V5)

- **HOST-F-10** The host must tell a logic part who called it (`page`, `agent:<handle>` or `mod:<local name>`), from the entry point of the call and never from the request. Traces: F-RUN-5, F-AGENT-1.
- **HOST-F-80** On 0.2.0, `identity-sign.sign` must be an async import that suspends only its calling task while the participant decides, with the existing 600-second decision bound. The same mod instance must serve another call while that decision waits; a cancelled or withdrawn call must not sign. Traces: F-RUN-12.
- **HOST-F-81** A mod must read its own installed identity during an ordinary call and a timer firing through `caller.self-identity`. This read must not reveal the origin outside a timer firing. Traces: F-RUN-16.
- **HOST-F-82** The host must link `watane:workflow/workflow@0.1.0` to the provider named by the caller's `Call` grant, pass its result future and failure variant between component stores, and admit only its synchronous `status` method among 0.2.0 nested Call imports and exports. Traces: F-RUN-16.
- **HOST-F-83** A workflow timer must preserve its origin through a host restart and fall back when that origin is removed; a maker's workflow must not run under that fallback. The host's caller and timer context must let the library distinguish two origins through one middle mod, including a genuine origin equal to the workflow mod after a link reversal. Traces: F-RUN-16, HOST-F-73.

### 2.4 Events and collects (serves V2)

- **HOST-F-32** When a call that emitted events succeeds, the host must deliver each event as one call into each granted subscriber, in the order of emission. The emitter must not learn its subscribers. Traces: F-RUN-6.
- **HOST-F-33** If an event chain reaches 8 hops, then the host must drop the event and log it. Traces: F-RUN-3, F-RUN-6.
- **HOST-F-46** When a mod calls a collect, the host must call the same function in each enabled subscriber that holds the subscription grant, in local-name order, inside the collector's call, and return their lists joined in that order. The collector must not learn who answered. Traces: F-RUN-9, J9.
- **HOST-F-47** If an answer of a collect fails, then the host must leave it out, drop its writes and events, log it, and go on with the next subscriber. A subscriber that spins can keep its collector waiting. Traces: F-RUN-3, F-RUN-9.

### 2.5 Provider readers (serves V2)

- **HOST-F-84** A 0.2.0 provider must learn within one second when its own page reader drops, detaches or is replaced, even when the writer is a later call instance. Another mod and a page without an actual connection must not claim or observe that reader. Traces: F-RUN-3.
- **HOST-F-85** A 0.2.0 provider must write a bounded stream item with a millisecond timeout. A blocked write returns `timed-out` without holding the writer past the bound; a stale reader cannot receive a later reader's bytes. Traces: F-RUN-3.

### 2.6 Contract tests (serves V3)

- **HOST-F-19** The host must run one built mod alone, with a fake for each import that it calls, on the same runtime that runs installed mods. Traces: F-MAKE-3, F-MAKE-4.
- **HOST-F-48** In a contract test, the host must answer a collect with its fake, or with the empty list when the file gives none. Traces: F-MAKE-3, F-RUN-9.

## 3. Scenarios

- **S4 State commits on success** (HOST-F-8). Given `counter` installed.
  When `api.add` is called twice, then `api.get` returns 2. When
  `api.add-then-fail` is called, then the call fails with code `trap`, and
  `api.get` still returns 2.
- **S5 No storage grant** (HOST-F-9). Given `counter` installed with the
  storage grant withdrawn. When `api.add` is called, then it fails with
  code `not_granted` and the message names `watane:host/state`.
- **S7 Memory** (HOST-F-7). When `hog`'s `api.grow(2000)` (2000 pages of
  64 KiB) is called, then it fails with limit `memory`.
- **S9 No device access** (HOST-F-6). When `hog`'s `api.probe` lists `/`,
  reads `HOME` and opens a TCP socket, then it returns `["no-dir",
  "no-env", "no-socket"]`.
- **S10 Caller** (HOST-F-10). When `shelf`'s `items.who` is called from the
  page, from MCP with a token of handle `alice-agent`, and through `recs`'s
  `api.who-of-shelf`, then it returns `page`, `agent:alice-agent` and
  `mod:recs`.
- **S16 Contract harness** (HOST-F-19). Given `recs` alone, with a fake for
  `shelf/items.all` that returns `["Dune"]`. When `api.suggest` is called,
  then it returns `"Dune"` and the outcome records the event that `recs`
  emitted.
- **S24 Calls and events** (HOST-F-30, 32). Given `shelf` and `recs`
  installed with all grants. When `shelf`'s `items.add("Dune")` succeeds,
  then `recs` has received `events.added("Dune")` exactly once, and
  `recs`'s `api.suggest` returns `"Dune"` through its call to `shelf`.
- **S25 Withdrawn grant** (HOST-F-31, 36). Given S24. When the call grant
  of `recs` on `shelf/items` is withdrawn, then `recs`'s `api.suggest` fails
  with code `not_granted`, and `recs`'s `api.ping` still succeeds.
  > 0.2.0: built in A3. `api.suggest` fails `not_granted` under host 6.7, rule 2 when its admitted async nested import stays pending; the instance goes on and `api.ping` still succeeds. A refused host-owned import instead returns its WIT error under rule 1.
- **S26 Hop limit** (HOST-F-33). Given two mods that each re-emit the
  event they receive. When one emits, then exactly 8 deliveries happen.
- **S27 Network** (HOST-F-34). Given `https` granted `example.org` only.
  When it requests `https://example.com/` or `http://example.org/`, then
  the request fails with `destination` and no connection is made.
  A request to `https://example.org/` succeeds in `tests/it/https_stream.rs` against the test HTTPS server.
- **S36 Collect** (HOST-F-46). Given `menu` and the subscribers `item-a`
  and `item-b`, all granted, and `item-c` installed with its subscription
  grant withheld. When `menu`'s `api.items` runs, then it returns
  `["a", "b"]`, and `item-c` was not called.
- **S37 Failed answer** (HOST-F-47). Given S36 and `item-bad`, granted,
  whose answer writes to state and then traps. When `api.items` runs, then
  it returns `["a", "b"]`, the log names `item-bad`, and `item-bad`'s state
  is unchanged. A spinning subscriber keeps the collector waiting until it returns or the host closes.
- **S39 Collect fake** (HOST-F-48). Given a harness of `menu` with no fake,
  `api.items` returns `[]`; with the fake `{"mods:menu/menu": {"ask":
  ["x"]}}`, it returns `["x"]`.
