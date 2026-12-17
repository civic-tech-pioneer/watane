# Host spec change log

Newest entries first; records explain changes, while FUNCTIONAL and TECHNICAL hold the contract.

## 2026-12-15: scenario ids carry their unit

Scenario ids renamed to `HOST-S-<n>` in this unit's contracts (spec README rule 7), so they never read as slice ids. Records (`NOTES.md`, this log) keep the old ids.

## 2026-12-14: split into capabilities (catalog, runtime, edge, agent, claude)

The human (Merlijn, in the project thread): "we need to recognize that at some point a functional specification becomes large enough that we need to split it up in capabilities, each of which gets their own functional document and technical document." And: "every time that we update the specifications of a module, that we should look into whether there is an appropriate split ... If there is no such natural split, we shouldn't force it. If there is one, we should probably take it."

Form only: every requirement, scenario and section moved whole, with its id and its number.

- split: host into catalog (2.4, 3, 4, 5, 6.10), runtime (2.5, 2.6, 6, 7, 9), edge (8, 9.3, 10, 11, 12), agent (19), claude (19.3); the index keeps 1, 2, 13, 14, 16, 17 and adds 20 (the map).
- split check: cohesion, each capability has one line of responsibility (FUNCTIONAL section 0); coupling, each reaches the others through the offers named there; code, each matches modules (`src/agent/claude/`, `src/agent/`, `src/runtime/` with `state.rs`, `catalog.rs` with `home.rs` and `manage.rs`; edge is `server.rs`, `pages.rs`, `tools.rs`, `api.rs`, `confirm.rs` and `bin/`, which can move to one folder); complexity, each is large enough to build a slice from its own two documents and the index.
- split check, not taken: tools (10) and the program (12) alone are too small to warrant a capability; runtime's host interfaces (6.11 to 6.15) share the linker of 6.4.
- records moved to NOTES.md: section 15 (build plan) and section 18 (questions for spec/).
- areas renamed from build steps ("Step 1: Make") to what each capability does, each with `serves`; "shall" written as "must"; probe names `V8`, `V27` to `V30` in backticks; `Realises:` lines added (inferred from section titles, for review).

## 2026-12-09: review round 4 nested byte-list cut

Deputy ruling in [PR #580](https://github.com/civic-tech-pioneer/watane/pull/580#issuecomment-7569788659): a nested call releases its argument charge at task return; a lifted value past the hostcall fuel budget traps; a parked refusal can keep lifted arguments on the host until the person disables the mod.

- HOST-F-6 and TECHNICAL 6.2 changed (decided): the fuel cutoff is an accepted trap limit, and 6.2 names the budget and held copies without calling them transient or bounded.
- TECHNICAL 6.2 changed (decided): argument allowance ends at task return, including before later calls begin.

## 2026-12-09: review round 3 async host limits and publication

Deputy ruling in [PR #580](https://github.com/civic-tech-pioneer/watane/pull/580#issuecomment-7566635040):

> Size the async store's hostcall fuel from the limits that bound the value, times `size_of::<Val>()`, plus slack. A publication with only `changed` does not wait behind an unfinished job. The link check does not support resources yet.

- TECHNICAL 6.2 changed (decided): the dynamic-value hostcall budget permits a bounded transient host-side copy; an immediate nested result releases its charge when the host has the result.
- TECHNICAL 6.6 and 9.2 changed (decided): completed `changed`-only batches pass earlier unfinished `changed`-only batches, while event batches retain commit order.
- TECHNICAL 6.6 clarified (decided): linked resources await a resource-aware check in A4.

## 2026-12-09: review round 2 independent writing replies

Deputy ruling in [PR #580](https://github.com/civic-tech-pioneer/watane/pull/580#issuecomment-7561922346):

> A call that committed and then waits never holds back the reply of a later call of the same mod.

- TECHNICAL 6.6 step 10 and 9.2 changed (decided): a later task replies after its own deliveries even when its page batch remains queued behind an earlier active call; publication retains commit order.

## 2026-12-09: immediate nested results release inbound capacity

Deputy ruling on S443 review round 2: "A nested result counts against the inbound allowance only while it is in flight; say so in host 6.2."

- TECHNICAL 6.2 clarified (decided): an immediate nested result releases its inbound charge once lowered into the caller; sequential results do not accumulate through the caller's task.

## 2026-12-09: review round 1 accepted async limits

Deputy ruling in [PR #580](https://github.com/civic-tech-pioneer/watane/pull/580#issuecomment-7555409106):

> A stream end is closed; a future end stays pending. The sync gate does not hold async commits. An inbound allowance can remain held by a callee that ignores cancellation. Pipe payloads are `u8` or `list<u8>` until A4.

- TECHNICAL 6.6 step 7(a) changed (decided): a cancelled returned stream end closes, while a future end stays pending rather than receiving a fabricated value or ending the instance.
- TECHNICAL 6.6 step 2 changed (decided): the gate serializes sync calls; an overlapping async commit may get `conflict` instead of waiting for that gate.
- TECHNICAL 6.6 step 5 changed (decided): cross-store future and stream payloads are `u8` or `list<u8>`; wrapped nested results are refused at admission because the host does not re-pipe them.
- TECHNICAL 6.6 steps 4 and 5 also refuse nested-call parameters carrying an end (inferred from F1.1's cross-store boundary): the host cannot move that end into the provider's store.
- TECHNICAL 5.3 changed (decided): the host checks the installed provider's actual async export when the link is computed, as required by D006; caller WIT alone is not enough.
- TECHNICAL 6.2 changed (decided): zero-size list and tuple elements incur a minimum inbound-byte charge for Wasmtime's value-lifting work.
- Removed stale pre-A3 status markers from TECHNICAL 6.2 and 6.7 and corrected a stale 6.7 rule citation in 19.1.

## 2026-12-09: D006 explicit refusals in 0.2.0

Deputy answer to the build team's BLOCKED S443 question, recorded in
[PR #580](https://github.com/civic-tech-pioneer/watane/pull/580#issuecomment-7549308533):

> Host-owned 0.2.0 imports carry explicit WIT errors.
>
> Nested `mods:*` calls: 0.2.0 admits them only as async imports to async exports, with no synchronous entry path of the caller that can block on them.
>
> Remove the synthetic-default fallback. No fabricated value, no trap.

- HOST-F-7, HOST-F-31 and S25 changed (decided): a host-owned refusal returns its WIT error, fails the task's call, signals cancellation and preserves the instance; an admitted async nested call stays pending.
- TECHNICAL 5.3, 6.4, 6.6, 6.7 and 19.1 changed (decided): the 0.2.0 nested-call admission rule, closed WIT refusal codes, rollback and import fences follow D006. The 0.1.0 contract is unchanged.
- The component metadata cannot prove that a synchronous caller export never reaches a nested async import, so admission conservatively rejects every synchronous callable export in a 0.2.0 world with a `mods:*` Call import.
- A3 also refuses an async-model mod's own synchronous event or collect outlet at admission and load. That mod-owned WIT signature has no error result for `limit`/`call_buffer`; this fence leaves its future error-bearing ABI open and preserves 0.1.0 outlets.
- Host load checks the compiled 0.2.0 host-owned error result against all closed refusal codes before a dynamic linker callback runs. The regression fixture with a locally altered `state.put -> result<_, string>` exposed the missing admission check.
