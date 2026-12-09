# Host spec change log

Newest entries first; records explain changes, while FUNCTIONAL and TECHNICAL hold the contract.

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
