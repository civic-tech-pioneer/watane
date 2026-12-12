---
id: D006
date: 2026-12-09
rung: 2
trigger: door-C
door: [C]
docs: [host/TECHNICAL.md#6.7, host/TECHNICAL.md#6.6, host/TECHNICAL.md#6.4, host/TECHNICAL.md#19.1]
blind_agree: true
rounds: 1
codex: local
outcome: concluded
human: pending
---

# D006: S443, how the 0.2.0 host fails a task whose plain sync import is refused

## Frame
S443 (PR #580) found that wasmtime 51.0.1 cannot keep a plain synchronous WIT host import pending after a refusal without holding the mod's store (func_wrap_concurrent/func_new_concurrent refuse a plain func; func_wrap_async holds the store; prototype confirmed). host/TECHNICAL.md 6.7 rule 2 requires the refused import to stay pending; rule 3 forbids a trap and says A3 stops and asks if the pending proof fails. The branch's fallback returned a synthetic default; two adversarial tests show guest code runs past the refusal.
Door C (public WIT interface, security-boundary rule). Kind: judgement plus a fact (settled by the builder's prototype and A1, 6.4).
Clauses (verbatim in the prompts): host/TECHNICAL.md 6.7 rules 1-3, 6.6 step 7, 6.4 0.2.0 linker, 6.6 step 2.

## Claude blind
Claude blind position (written 11:25Z, before reading Codex)
Options:
O1 Change no document: keep rule 2 as written and stop A3 (the done-when's "stops and asks").
   + spec literally says so [6.7 r3]. - leaves the main line (async-first) without a host core; no path forward named.
O2 Make each refusable 0.2.0 import an async WIT func (state, timers, caller except cancelled/on-cancel, nested mods:* calls), linked with func_new_concurrent, so a refused import stays pending without holding the store.
   + keeps 6.7 rule 2 and rule 3 as written; only the 0.2.0 WIT (unreleased) changes [6.4 linker: concurrent works for async funcs; A1].
   - every state read becomes an await; a sync export calling an async import: does it still hold its instance? (6.4: "a sync export blocked there still holds its instance") -> pending inside a sync export still blocks the mod; needs a rule that sync exports get rule-1 errors instead. Unproven on 51.0.1: needs a probe.
O3 Give every refusable 0.2.0 import an explicit error case; the host returns it (rule 1), having already failed the caller's call and set the signal; later imports fail.
   + rule 1 already sanctions failing a task through a WIT error value; guest sees an error, not a fabricated success; works from sync and async exports; no store held.
   - guest code runs after a refusal (only to observe an error; it can no longer reach the caller, commit, or call out: all later imports fail and its transaction is dropped). WIT churn for makers (every state call returns result). mods:* nested-call interfaces are maker-defined: cannot add an error case -> those must be async (O2) or keep the trap.
O4 Synthetic default return after refusal. - guest acts on a fabricated value; violates rule 2; a security semantic (Door H likely).
O5 Trap/restart on refusal. - violates rule 3; one mod can kill a provider every other mod waits on.
Choice: O3 for host-owned imports, with nested mods:* calls async (O2 part), since a refused task in O3 can do nothing observable (its writes drop, its later imports fail, its caller already got the refusal). Con kept: makers must handle result on every refusable import; and a probe must confirm nested async pending does not hold the store.

## Codex blind (verbatim)
**Stop A3 under the existing acceptance rule, then redesign the unreleased 0.2.0 refusal surface around explicit WIT errors. Do not ship synthetic success values or a trap fallback.**

The question is fairly framed as an implementation contradiction. Given the reported prototype, the host cannot simultaneously keep the plain synchronous import unresolved, preserve the instance, and let its other calls progress. Section 6.7 rule 3 expressly anticipates a failed proof and requires escalation. This is a product decision about which contract changes, rather than a choice of linker helper.

Three distinctions need more attention.

First, the import’s WIT type, its canonical lowering, and the calling export’s synchrony are separate constraints. A1 demonstrates that a synchronous export retains its instance while awaiting a host import. Making imports `async` therefore needs further proof; Wasmtime’s documentation also explains that concurrent host functions can still be lowered synchronously. [A1](/Users/merlijn/Documents/local-projects/watane/spec/design/A1.md), [Wasmtime linker documentation](https://docs.rs/wasmtime/latest/wasmtime/component/struct.LinkerInstance.html#method.func_wrap_concurrent).

Second, **ending the caller-facing call does not terminate guest execution**. The design already accepts cooperative cancellation and continued execution. The adversarial tests establish that synthetic values violate the promised unresolved-import behavior; continuation alone does not establish that an unauthorized outside effect occurred. The review must separately examine subsequent authority checks, commits, shared guest memory, and cleanup.

Third, admission cannot settle every refusal. Grants can change during execution; depth, state size, and handle consumption depend on runtime behavior. Also, arbitrary `mods:*` signatures belong to their packages: changing `watane:host` alone cannot give those calls an error channel.

The options are:

1. **Keep the documents and stop acceptance of this 0.2.0 implementation.**

   For: this is exactly the escape prescribed by 6.7 rule 3. It preserves HOST-F-31’s promise that refusal leaves the mod available and avoids silently substituting different security behavior. Existing imports with the appropriate WIT error case can still use rule 1.

   Against: it postpones 0.2.0 and supplies no implementation for the problematic admitted task. That is nevertheless an honest outcome: under the stated evidence, no complete implementation satisfying all the current clauses has been demonstrated. Keeping 0.1.0 unchanged remains available.

2. **Give every supported refusable crossing an explicit host-error result.**

   For: this uses 6.7 rule 1’s established non-trapping path. Plain synchronous functions can immediately return a real refusal without indefinitely retaining the store. State operations, timers, and other host functions would carry suitable errors; nested calls would need an agreed transport-error envelope distinct from the provider’s application errors. An existing `result` is sufficient only if its error type actually represents the refusal.

   For a terminal refusal, the host should first mark the task’s call failed, discard its uncommitted transaction, signal cancellation, close returned ends, and abort dependent host work. It then returns the WIT error. Later imports remain fenced, with the cancellation-query exceptions preserved. Guest code may handle the error, but cannot turn that failed call into a successful commit.

   Against: this changes public signatures and the rule-2 behavior. Nested-call envelopes require corresponding package contracts, bindings, and admission checks; the host cannot silently wrap arbitrary signatures. Returning an error also cannot force a hostile guest to stop or protect its shared heap from its own continued execution.

3. **Make potentially refused imports genuinely asynchronous and retain pending refusal.**

   For: this most closely preserves rule 2’s refusal semantics. A properly suspended async import can remain unresolved while the host independently answers its caller and signals the task.

   Against: changing WIT spelling is insufficient. Synchronous exports still present the 6.4 and 6.6 step-2 obstruction, and synchronous lowering needs consideration. Preserving the progress guarantee may require restricting accepted components or changing the sync-export contract. Permanently pending tasks also retain resources; their accounting cannot disappear merely because their external calls ended. This route needs a new, explicit concurrency proof.

4. **Adopt synthetic continuation, or trap the instance.**

   Synthetic continuation preserves signatures and permits the refused import to return. Its strongest argument is that comprehensive host-side fencing might still deny every later privileged effect.

   Against: it invents successful data where the contract promises no result. Guest code can mutate shared memory, misinterpret fabricated state or caller information, and affect later calls. Some result types have no harmless default. It requires an openly revised contract and substantially more evidence than transaction rollback.

   Trapping reliably stops execution, but A1 shows that it poisons the instance. It violates rule 3 and lets externally induced refusals fail unrelated tasks. Reporting `limit` instead of `trap` cannot repair that blast radius.

My choice is **option 1 immediately, followed by option 2 as the preferred redesign**. Specify task failure separately from guest termination, preserve original refusal codes through affected caller chains, and distinguish terminal refusals from recoverable application errors. Already committed state and completed outside effects cannot be retroactively rolled back.

Its strongest con is the breadth of the interface restriction: arbitrary synchronous mod interfaces cannot transparently acquire host-error cases. That costs compatibility and maker convenience. Because 0.2.0 is unreleased, I would accept that explicit cost before promising an unavailable task-isolation mechanism.
## Merged tree
```
Q  How should the 0.2.0 host fail a task whose plain synchronous host import is refused after admission, given wasmtime 51.0.1 cannot keep such an import pending without holding the store?
   clauses: host/TECHNICAL.md 6.7 rules 1-3; 6.6 step 7; 6.4 0.2.0 linker; 6.6 step 2 (quoted in the blind prompt)
   drivers: no guest execution on fabricated values (6.7 r2); no trap/store drop for a refusal (6.7 r3, HOST-F-31); the caller gets the refusal code (6.7 r2); A3 done-when says stop and ask if the pending proof fails (6.7 r3)
O1 Change no document; stop acceptance of the current branch (done-when).  changes: none  door: none  undo: trivial
   + the rule prescribes exactly this [codex, claude; 6.7 r3]
   - names no way forward; async-first main line stays without a host core [claude] diagnostic: yes
O2 Make refusable imports async WIT funcs and keep rule-2 pending.  changes: host TECHNICAL 19.1 WIT, 6.4  door: C  undo: revert unreleased 0.2.0 WIT
   + keeps rules 2 and 3 verbatim [claude, codex]
   - a sync export awaiting an import still holds its instance (A1; 6.4 "a sync export blocked there still holds its instance"); sync lowering of concurrent host funcs; unproven on 51.0.1 [claude, codex] diagnostic: yes
   - permanently pending tasks keep resources; accounting [codex] diagnostic: no
O3 Give every refusable host-owned import an explicit WIT error case (rule 1 path). Before returning it the host fails the caller's call with the refusal code, drops the transaction, sets the signal, closes returned ends, aborts host work; every later import is fenced (cancelled/on-cancel still answer).  changes: host TECHNICAL 6.7 r2 (narrowed), 19.1 WIT, FUNCTIONAL wording if any  door: C  undo: revert unreleased 0.2.0 WIT and bindings
   + rule 1 already sanctions failing a task through a WIT error value [claude, codex] diagnostic: yes
   + works from sync and async exports, holds no store [claude, codex] diagnostic: yes
   + the refused task cannot turn the failed call into a commit or reach its caller [codex, claude]
   - guest code runs after refusal (on a real error, not fabricated data); cannot protect its own heap from itself [codex, claude] diagnostic: no (same as cooperative cancellation, 6.6 step 7, already accepted)
   - makers must handle a result on every refusable import; WIT churn before 0.2.0 ships [claude, codex]
   - nested mods:* calls: maker-defined signatures cannot gain an error case [claude, codex] diagnostic: yes, open
       sub-options: (a) nested call imports are async in 0.2.0 and stay pending (needs proof as O2) [claude]; (b) a host-defined transport-error envelope around nested calls [codex]
O4 Synthetic default return.  door: H (security relaxation)  - guest acts on fabricated data; some types have no harmless default; violates r2 [claude, codex]
O5 Trap and restart.  - violates r3; one caller can kill a provider others wait on [claude, codex]
Positions: blind: claude O3 (+nested via O2 sub-option a), codex O1 now then O3 (nested via envelope b)
Positions: blind: claude O3 (+nested via async), codex O1 now then O3 (nested via envelope); r1: claude O3 + restricted nested async; codex O3 + restricted nested async (moved by TC-8 and "an envelope cannot inhabit an arbitrary maker signature")
```

## Claude round 1
Claude round 1 (written before reading Codex r1)
1. Strongest case for O2 (not chosen): it keeps 6.7 rules 2 and 3 verbatim, so no security rule changes and no maker has to handle a new error on every state read; and for nested calls to async exports the 6.4 linker already uses func_new_concurrent, which A1 shows can stay pending, so O2 is already the spec's own answer for the async half of the problem.
2. Strongest objection to my choice (O3): it narrows a security rule (6.7 r2) and puts a result type on every refusable host import, a WIT cost makers pay forever for a case (refusal after admission) that is rare; and it leaves nested calls to sync exports unsolved by itself.
3. Nested calls: split by the callee export. To an async export: already concurrent (6.4), stays pending per rule 2: no change. To a sync export: the caller's import is a plain sync func. Narrow rule: a 0.2.0 component's mods:* imports are admitted only as async funcs (pkg refuses a plain sync mods:* import in a 0.2.0 component), so every nested call can stay pending. This needs no envelope and no maker-visible error type; cost: providers' sync exports are reached via an async import (canonical ABI allows async lowering of a sync-lifted export? needs a probe on 51.0.1).
4. Choice: O3 for host-owned imports + nested calls only through async imports (narrow admission rule), with a probe task first that shows a pending async nested import does not hold the caller's store on 51.0.1.

## Codex round 1 (verbatim)
1. **The strongest case for O2**

O2 preserves the strongest distinction in the existing design: a refusal ends the call for its caller without letting the refused guest continue past that import. No fabricated value enters the guest, no trap harms neighbouring tasks, and maker-defined interfaces retain their domain signatures.

There is positive evidence for the required scheduling model. [A1](/Users/merlijn/Documents/local-projects/watane/spec/design/A1.md) shows an async export suspended in a concurrent host import while another call completed on the same instance. Combined with the task-group context and cancellation signal, that suggests a coherent implementation: record the refusal, fail the caller’s side, close its ends, abort host work, and leave the refused operation unresolved.

This also fits TC-8’s preference for component-model forms over additional watane mechanisms. An async import uses an existing form; a universal transport envelope introduces a convention every maker must understand.

The strongest version of O2 therefore includes an admission restriction: **no synchronous execution path may enter an import that the host might leave pending.** Changing WIT declarations alone is insufficient. A1’s sync-export result and 6.4 explicitly establish that a blocked sync export retains its instance. O2 becomes credible through a restricted, demonstrated execution model—not through the word `async`.

2. **The strongest objection to my earlier choice**

“O1 now, then O3 with an envelope” risks treating the envelope as an implementation detail when it changes the public composition model.

The host cannot transparently return `result<T, transport-error>` where the imported function promises `T`. Caller and provider bindings must agree on that shape. Arbitrary maker-defined signatures therefore require an explicit compatibility restriction, changed signatures, or another invocation interface. That has consequences beyond host 19.1, including package validation and tooling. TC-8 makes that architectural cost particularly relevant.

O3 also changes a substantive promise of [6.7 rule 2](/Users/merlijn/Documents/local-projects/watane/host/TECHNICAL.md:1418): the refused import currently never resolves. Returning a real error allows guest instructions to run. Cooperative cancellation already accepts continued guest execution, but that does not make these behaviours identical. A sync guest could receive the error and loop, retaining the instance; it could also trap itself.

The defensible guarantee is narrower: the host neither traps the task nor provides fabricated success data, and the task cannot commit further writes or deliver a successful call result. O3 does not guarantee that the guest cooperates or that neighbouring tasks always progress.

Finally, 19.1’s current `result` types are insufficient by themselves. For example, `state-error` contains only `conflict`. Every applicable refusal and cancellation needs a representable case.

3. **Nested `mods:*` calls**

I now prefer **a restricted version of (a)** before adopting a universal envelope.

For 0.2.0, admit pending-based nested calls only through a component configuration demonstrated to preserve instance progress: async nested-call imports, async target exports, and no synchronous lowering or entry path that can block on those imports. Conservatively, a consumer with synchronous callable exports would be excluded unless validation could establish the required separation.

That restriction matters because [6.6 step 2](/Users/merlijn/Documents/local-projects/watane/host/TECHNICAL.md:1306) adds another obstruction: while a sync call is between start and commit, other commits wait. Even apparent execution progress is insufficient if an indefinitely suspended sync call prevents useful completion.

A1 supports this direction but does **not** prove the complete cross-store refusal path. Acceptance requires a focused 51.0.1 demonstration: refuse an admitted nested call, propagate the exact code through its callers, observe cancellation, and complete another call—including commit—in each affected instance. Include refusal before provider entry and refusal when returning a result. Async annotations alone do not satisfy that test.

There is a narrower rule needing neither general pending support nor a new universal envelope: admit only nested signatures that **already expose suitable explicit WIT error cases**, with a defined mapping for every applicable host refusal. That uses rule 1. An arbitrary domain `result` is insufficient; the host cannot invent the meaning of its error variants. This is viable for a deliberately limited interface set, although standardising those cases starts to resemble (b).

“Only pure calls,” “only small calls,” or “only currently granted calls” cannot provide the same escape. Grants can change, and depth or inbound limits can still refuse execution. Excluding all nested calls would work mechanically but would sacrifice the host’s central composition purpose.

4. **My choice again**

**O1 for acceptance of the current branch; O3 for host-owned imports; restricted (a) for nested calls, conditional on the proof above.**

O3 should make failure terminal in host state before returning the WIT error: preserve the refusal code, discard uncommitted writes, signal cancellation, close returned ends, abort host work, and fence subsequent imports. The signal imports continue answering.

My nested-call preference changed. **TC-8, together with the fact that an envelope cannot transparently inhabit an arbitrary maker signature, changed it.** A bounded admission restriction deserves testing before adding that convention.

If the restricted async path fails, rule 3 still governs: stop acceptance and seek a concrete contract decision. It does not authorise fabricated returns, traps, or an unreviewed envelope.
## Six conditions
1. Same option at the end: yes (O3 for host-owned imports; nested mods:* calls only through async imports to async exports with no blocking sync entry path, proven on 51.0.1; the current fallback is not accepted).
2. Every change named: yes (Codex on nested calls: TC-8 and envelope incompatibility).
3. Diagnostic cons against the choice: nested calls - resolved by the restricted async admission, conditional on a probe (if it fails, rule 3: stop and ask again, no fallback). Guest runs on after a real error - accepted cost by both (same class as 6.6 step 7 cooperative cancellation; a non-cooperating guest holds only its own instance, spec 6 Not protected).
4. Keeps every VISION clause, no Door H: yes. Security test (6.7 r2 narrowed: a refused host-owned import returns an error instead of staying pending): live data - no, the task is fenced (transaction dropped, caller already answered, later imports fail); boundary - no attacker reaches a new asset, no Not-protected line widens; undo - 0.2.0 is unreleased, a revert restores rule 2.
5. Deciding fact backed: yes (builder's prototype on 51.0.1, A1, 6.4 "a sync export blocked there still holds its instance"). The nested-call premise is left to the probe, not to agreement.
6. Each option steelmanned by a side that did not choose it: O1 (both blind), O2 (Codex r1, Claude r1), O4/O5 (Codex blind).

## Outcome
Concluded at rung 2. Ruling sent to S443's builder (PR #580). Spec edits by the build team with spec-change: host TECHNICAL 6.7 (rule 1 covers host-owned imports with error cases; rule 2 narrowed to nested calls), 19.1 WIT error cases, 6.4 linker, the admission rule for nested-call imports (pkg/host), FUNCTIONAL wording where it promises pending.
