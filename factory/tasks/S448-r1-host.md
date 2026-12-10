Subsystem: host
Effort: medium
Depends on: none
Slice: S448 review round 1 — resource lifetime and concurrent import fences
## Goal
Close F1.1 through F1.5 using the review's red tests, implement the deputy's dropped-future and NFKC rules, and align host specs with the shipped 0.2.0 WIT. Keep the existing hub only for current use; add no further hub use.
## Acceptance
AC1. Host link check refuses any host resource outside a provider export's top-level result<session,E> Ok, including option/list/record wrappers and own/borrow session parameters, before running a mod. The review's R1/R2 tests now expect clean link refusal. The valid two-mod handoff still works.
AC2. Dropping starting progress, a session future, an unreachable session, or a toolset future closes dependent resources and Claude processes; a refused second handoff closes its stranded rep. A dropped toolset future while consent waits stops its question and discards late approval. Use review R3 and a toolset drop regression.
AC3. Every toolset open exit other than Ready closes its handle, including Refused, Gone and timeout. Review R4 shows 33 denials ask 33 times.
AC4. A 33rd toolset.call fails the whole task with Limit(ToolCalls), using the review's test change. MCP 33rd-call response is the specified CallError tool result with isError:true, tested at respond level.
AC5. say/answer/interrupt/compact, toolset.call and agent-access.ask all check task activity/fence on concurrent entry. A cancelled/refused task cannot drive Claude, tools or consent; a fake-backed post-cancel test proves no side effect.
AC6. say refuses fail-closed when the first character's NFKC form starts with '/'. Host 18 records Q40 scratch/runs and deny facts, Q41 held ask path and open real-Claude probe, Q43 accepted/refused character facts and fail-closed rule. Host 19.1 records the accepted second-handoff callee-state limit and matches actual WIT refusal signatures. Host 19.5 records dropped toolset future as stopped. Host 6.7 and pkg 4.7 agree on link shape. Remove stale async-sign note.
AC7. Required polish: P1.4 replaces fixed sleeps with condition-based waits; P1.7 closes call slots on all exits and ended_v2 entries on failed send; P1.2 maps direct_call errors or records the chosen mapping in 19.5. P1.6/P1.8 only where cheap. No new use of the host-stream hub.
## Spec
spec/TECHNICAL.md 6; host/TECHNICAL.md 6.6, 6.7, 10, 18 Q40/Q41/Q43, 19.1, 19.3, 19.5, 19.7; PR #608 review round 1 and deputy ruling.
## Interface
The accepted host resource link shape is exactly provider export result<session,E> Ok. The package task enforces the same public shape. No WIT wire format change beyond making host 19.1 document existing signatures. Use existing CallError Limit(ToolCalls), cancellation and refusal codes.
## Files
host/src/runtime/; host/src/agent/; host/src/tools.rs; host/wit/v0.2.0/host.wit only if contract correction requires; host/TECHNICAL.md; host/tests/it/ and fixtures; host/tests/fixtures/build.sh.
## Changed tests
host/tests/it/s448_session.rs, agent_tools.rs, streams.rs, runtime.rs and new review adversary module/fixtures must pin the review red cases and preserve existing 0.2.0 behavior. Search all host tests, including ignored slow tests, before editing.
## Out of scope
S449 hub removal, account-bound HTTPS and wasi:http; new security mechanisms not required by the ruling.
