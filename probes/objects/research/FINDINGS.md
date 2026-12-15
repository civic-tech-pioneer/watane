# Research findings: O6 and O7

Date: 2026-12-13. Branch `spec/objects-cross-links`. Assumptions O6 and O7 of
`spec/design/objects/PROBES.md`. Written by a research subagent; saved by the sync session.
**[fact]** = read from the named source; **[inference]** = judgement, not tested. No code compiled.

## O6: typed futures and streams across a link

**Verdict: not yet.** No released Wasmtime, release candidate or commit on `main` has a reader or
writer over `Val` for component-model futures or streams. Keep host 6.6 step 5 (byte payloads,
top level of a result) until it exists.

Evidence:
- [fact] Newest stable is 51.0.1 (2026-12-04), which watane pins (`host/Cargo.toml:28-30`);
  newest pre-release 52.0.0-rc.1 (2026-12-05) (crates.io).
- [fact] 51.0.1 `concurrent/future_stream_any.rs`: `FutureAny`/`StreamAny` offer only
  `try_into_*_reader<T>`, `try_from_*_reader<T>` and `close`, all with `T: ComponentType`.
  52.0.0-rc.1 and `main` at b3e41b60 (2026-12-12) are the same.
- [fact] `Val` does not implement `ComponentType`; `ComponentType` has `const ABI`, one per Rust
  type, so a dynamic stand-in type is impossible.
- [fact] Wasmtime copies guest-to-guest future items through `Val::load` internally
  (`futures_and_streams.rs:3456`): the machinery exists but is not public.
- [fact] Tracking issue bytecodealliance/wasmtime#11161 "Support `Val` in `{Future,Stream}Any`",
  reopened 2026-12-03. Three PRs proposed 2026-12-04 (`StreamAny::pipe` + `read_vals`; host
  `StreamAny` from a `Val` producer; the same for futures); maintainer agreed in principle;
  branches public 2026-12-10 (`val-stream-reads`, `val-stream-writes`, `val-futures`); no PR yet.
- [inference] Earliest release with it: 53 (about 2027-01-20); 54 more likely.

Upgrade cost from 51 [inference, about one slice]: 20 files / 302 lines under `host/src` name
`wasmtime`; 5 files / 40 lines use the future/stream API (`runtime/async_instance.rs`,
`runtime/reader_stream.rs`, `runtime/linker.rs`, `runtime/linker/harness_fake.rs`,
`agent/v2.rs`). Wasmtime 52 needs Rust 1.98 (repo pins 1.100.0). p3 APIs change each release.
Not recommended: patching to the unreviewed branches now.

Workarounds until then:
1. Bytes across links (today's rule); mods encode their own typed payloads. No handles inside.
2. Host-compiled typed adapters for a fixed table of types (proven in A1 `pipe.rs`); cannot carry
   types a mod defines.
3. [inference, untested] A host-made pull object (`next: func() -> option<T>` via `func_new`
   over `Val`) in place of `stream<T>`: works with `Val` today, changes the API shape.

Open: does upstream merge before 53 branches (about 2027-01-05)? Does the `Val` path keep resource
identity across instances, and one item in flight?

## O7: showing the person a consent-bound object being passed on

**Verdict: simple for a Claude session; not simple for a toolset.**

How consent works today [fact]:
- `Confirm::consent(ConsentRequest) -> Future<ConsentAnswer>` (`host/src/confirm.rs:55`), default
  `Refused`; 19.7: refused or 600 s ends the request `consent-refused(what)`.
- Ephemeral kinds exist (`Consent::Profile*`, `#[serde(skip)]`, `host/src/agent/consent.rs:16-29`).
- An async wait with stop exists: `host/src/agent/v2_accounts.rs:565-593`.
- Fences in code are a stop/cancel handle plus a recheck where the effect lands
  (`claude/run.rs:922-930`); there is no shared registry of suspended operations.
- The only session move: `host/src/runtime/linker.rs:1312-1365` (`take_session_rep_async` :1322,
  then `v2_sessions.handoff` :1328), async, with the nested call's cancel handle in scope; on
  failure the session stops `gone`.

Sketch [inference]: suspend between :1322 and :1328 (provider committed, host alone holds the
session). Ask with a new ephemeral `Consent::Pass { object, from, to }`; wait with the
v2_accounts select pattern against the cancel handle; after `Granted`, recheck link, grant,
origin client, both install generations and session ownership under the catalog lock; refusal,
timeout, stop or fence reuses the `gone` path. New: the `Pass` kind, the app's words and view,
about 40 lines in `linker.rs`, spec text in 19.7 and 6.6 step 4, tests. Reused: `Confirm::consent`,
the 600 s rule, the select-with-stop pattern, dev fakes, the `gone` path, the generation recheck.

Toolset: never moves today (admission refuses it, host 6.6 step 5). A visible move first needs a
toolset move: ownership, the per-handle MCP token, the owner rule and admission changes.

Open questions: who is asked (origin client or consumer); ask on every pass or store the answer
(frequent asks train people to tap Allow); a sync consumer holds its sync gate up to 600 s (as the
accepted P17 limit); a refusal throws away a started session; with objects in records or
parameters there would be many move sites, so centralise one "move host object" step first.
