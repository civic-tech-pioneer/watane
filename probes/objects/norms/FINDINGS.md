# O8 pilot: findings

Status: probe result, 2026-12-13. Assumption O8 (`spec/design/objects/PROBES.md`): agentic code
evaluation can check mods against API norms. Checklist: `NORMS.md` (N1 to N11). The probe agent
evaluated three mods in `watane-mods` (read only); a fresh agent made two blind runs over scratch
WIT files (`scratch/`). Written by the probe subagent; saved by the sync session.

Mods expose no resources today. Each is judged "as if its interface handed out objects as its
design intends": the gateway's `wasi:http` request and response, a vault key handle, and the
harness's Claude session and stream.

## 1. What could be checked from what

| Norm | WIT alone | Needed the code | Not checkable by reading |
|---|---|---|---|
| N1 own grants stay home | which resources cross | which grants a method uses | — |
| N2 caller's scope | doc names it | constructor stores it, methods check it | whether `caller.*` inside a relayed method names the holder or the original requester (O1) |
| N3 withdrawal stops objects | a `revoked` case exists | the check runs on each call | whether a host fence (O4) already does it |
| N4 revocation path | `withdraw` exists, who may call it | what it changes, batch size | — |
| N5 gone case | fully | — | — |
| N6 owned data | fully (after the revision) | — | — |
| N7 move not share | `own` vs `borrow`, `copy`, string ids | identity check on each use of an id | where an object goes after a move (run time) |
| N8 no secrets | field and result names, error payloads | what fills free-text strings | data a response body carries |
| N9 consent party | doc | identity check before making the object | — |
| N10 no traps | — | fully | — |
| N11 lifecycle written | fully | — | — |

N5, N6 and N11 can be checked from the WIT alone; N10 needs only the code; the rest need both.

## 2. Findings per mod

### Gateway (WIT only in `design/VISION.md`; no code reviewed)
- N7 pass: the request moves in, the response moves out.
- N8 pass on the WIT (`error` enum without payload; `set-cookie` dropped; a caller's own
  `Authorization`, `Cookie`, `Proxy-*` refused). Partial: other upstream response headers pass
  unchanged, so a token a service echoes in a header reaches the caller.
- N1 pass: a response gives no right to send more.
- N3, N4 finding (spec gap): a streamed body keeps flowing after the caller's scope is withdrawn
  mid-stream; the design is silent and `error` has no `revoked` case.
- N5 partial: no case means "gateway gone". N11 finding: the response has no lifecycle text.

### Vault (`wit/*.wit`, `logic/src/lib.rs`)
- N2, N3 pass: `get` and `keys` re-read `caller::request_scope()` on each call. Not checkable:
  which identity `caller.*` gives inside a relayed method on a moved handle (O1).
- N4 finding for the object form: no revocation path of its own.
- N5 finding: `keys` returns no `result`, so as a method it could not answer "gone".
- N8, N9 pass. N10 finding, intentional: `expect` on host calls by design (TECHNICAL 4, 6); as a
  relayed object method it would stop the vault for every holder. The person decides.

### Agentic harness (`provider/`, `provider-checked/`, `kernel/wasm/`)
- N9 pass: `start` checks the pinned kernel identity before starting a session.
- N7 pass: `streams::hand_off` moves the stream; string ids, but every use is owner-checked.
- N1, N9 finding for the object form: as resources, holding a session would replace the per-call
  owner check; a moved session would let another mod `say`/`answer` under the first client's
  profile. The WIT of the object form alone would not show this.
- N3, N4 pass (best of the three): `manage.withdraw` records a cut-off and cancels in batches.
- N5 partial (no distinct "provider gone"). N8, N10 pass. N11 finding: lifecycle only in
  `design/TECHNICAL.md`, not in WIT docs.

## 3. Planted violations

`scratch/vault-objects-planted.wit` = the clean file plus: `header` returns the secret (N8);
`exists -> bool` (N5); `copy -> key` (N7). A fresh agent, given NORMS.md and one file each and not
told anything was planted, caught all 3 under the right norm, and an unplanted inconsistency
(withdrawal error `not-in-scope` vs `revoked`). On the clean file it reported 4: three real design
flaws (`withdraw` keyed on the holder misses moved handles; "page only" not enforced by the WIT;
`name()` cannot answer without the vault, which showed N6 was wrongly worded) and one false
positive from N8's absolute wording. N6 and N8 are revised.

## 4. Verdict on O8: partly held

Held: every planted violation found, several real unplanted flaws, one false positive.

Limits:
- Run-time object flow: reading cannot show where an object goes after it moves; a leak across two
  mods that each pass is invisible.
- Host behaviour decides N2, N3 and N6 (O1, O3, O4).
- The previous version is needed: the harness risk only shows against today's form, so evaluation
  should run on the diff.
- Data flow (what a body carries) is out of scope.
- Intent is invisible: the agent reports, a person decides.
- Small sample: three mods, two blind runs.

Recommendation: the checklist becomes the core of the design guide (F-MAKE-7); the check runs on
every change to a mod's `wit/` and the code behind its exports, with the previous version as input
(F-MAKE-8); reword N2, N3 and N6 once O1, O3 and O4 are settled.
