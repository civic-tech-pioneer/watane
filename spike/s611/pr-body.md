## S611 spike — answer

The cost is in watane's host binding. `Transaction::get` reads and copies 96 KB in about **0.027 ms** in the native test. The present `state.get` linker turns the byte vector into a JSON array, decodes that array into one dynamic Wasmtime `Val::U8` per byte, then lowers the resulting list into the guest. The decode accounts for about **82%** of a large get in this debug mod run. A throwaway typed `Vec<u8>` binding reduces guest-observed 96 KB get from **48.2 ms to 0.90 ms** here. This confirms S607's size-dependent host-path question, though this debug build has a higher absolute rate than S607's provider run.

**Recommendation:** make a production host slice to use a typed byte-list binding for `watane:host/state@0.2.0.get`, retaining the active-call, storage-grant, and refusal checks. Keep the public WIT unchanged. Expected rate from this prototype is roughly **0.01 ms/KB in the same debug setup**, versus about 0.5 ms/KB for the dynamic binding here. An optimized build should be measured in that slice before projecting an exact S607/CI rate. The cost is the host's, not the caller's.

This PR is a **draft, throwaway spike**. Do not merge or arm auto-merge. The deputy reads this write-up; no review team follows.

## Method

- Started from `origin/main` on `spike/S611`. Used S607's value sizes and guest-side call boundary ([triage#161](https://github.com/civic-tech-pioneer/triage/issues/161)); this is a focused get microprofile, not S607's full import or provider stack.
- At each size (200, 28,500, 52,000, 96,000 bytes), put one value and make 30 warmed reads. Report medians. The native test starts a new state transaction per read. The mod test calls the echo fixture's `s611-timed-read` export, which starts its timer immediately before `state::get` and stops after the bytes reach guest memory. Each exported call gets a fresh mod instance, as in ordinary host calls.
- Host timers separate snapshot/table open; redb lookup and first copy; read bookkeeping including a second copy into the conflict map; JSON array construction; JSON-to-WIT `Val` decoding. The residual between the linker timer and guest timer includes callback return, canonical ABI lowering, and trace overhead. `S611_TYPED=1` substitutes a typed `Vec<u8>` binding with the same store and mod.
- Commands and raw per-read lines are in `spike/s611/README.md` and `spike/s611/results/`. All three profile tests passed. The default binding was also rerun without tracing after the typed path was added; it passed. `cargo fmt --check` and `git diff --check` passed.

## Native get (milliseconds; share of native total)

| Value | snapshot/table | redb + first copy | bookkeeping + second copy | total |
|---:|---:|---:|---:|---:|
| 0.2 KB | 0.0013 (67%) | 0.0003 (15%) | 0.0004 (19%) | 0.0020 |
| 28.5 KB | 0.0013 (37%) | 0.0013 (37%) | 0.0009 (26%) | 0.0036 |
| 52 KB | 0.0013 (27%) | 0.0018 (38%) | 0.0017 (35%) | 0.0047 |
| 96 KB | 0.0027 (11%) | 0.0032 (12%) | 0.0212 (77%) | 0.0275 |

## Through the mod, present dynamic binding (milliseconds; share of guest-observed get)

| Value | state call | JSON array | JSON → WIT `Val` | return/lower residual | guest total |
|---:|---:|---:|---:|---:|---:|
| 0.2 KB | 0.021 (15%) | 0.007 (5%) | 0.066 (52%) | 0.040 (28%) | 0.143 |
| 28.5 KB | 0.039 (0.3%) | 0.930 (7%) | 10.255 (83%) | 1.220 (9%) | 12.824 |
| 52 KB | 0.054 (0.2%) | 1.713 (8%) | 19.024 (82%) | 2.265 (9%) | 23.237 |
| 96 KB | 0.092 (0.2%) | 3.264 (7%) | 38.702 (82%) | 4.403 (10%) | 48.194 |

Each cell is a median of 30 samples; shares use per-call ratios, so medians in a row do not necessarily add to the total median. The state call here includes trace printing after the native stage timers. It is still tiny next to dynamic conversion at large sizes.

## Typed binding comparison

| Value | present dynamic guest get | typed guest get | speedup |
|---:|---:|---:|---:|
| 0.2 KB | 0.143 ms | 0.035 ms | 4.1× |
| 28.5 KB | 12.824 ms | 0.283 ms | 45× |
| 52 KB | 23.237 ms | 0.523 ms | 44× |
| 96 KB | 48.194 ms | 0.895 ms | 54× |

The typed path is about 0.009 ms per KB at 28.5–96 KB in this run. Its guest timer still includes entry, store access, canonical ABI transfer, and guest-side timing.

## What held and limits

- S607's main inference held: the time grows with bytes read, while the store's read is a tiny share. The caller's JSON decode is outside the `state.get` timer and cannot explain the guest-observed cost; watane's host JSON/`Val` bridge does.
- The 0.1 ms/KB **absolute** rate from S607 did not reproduce here: this local unoptimized host test measured about 0.5 ms/KB with the existing binding. The different build and workload prevent an absolute comparison. The size slope and typed-binding improvement are the evidence for the recommendation.
- Per-call stderr tracing adds a fixed cost most visible at 0.2 KB. Wasmtime's canonical ABI lowering was measured as a residual, not profiled internally. The typed comparison is a prototype, not a fully reviewed production change. No full host suite or CI proof was run; this branch is never to merge.
