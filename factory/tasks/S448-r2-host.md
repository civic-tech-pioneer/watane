Subsystem: host
Effort: medium
Depends on: none
Slice: S448 — review round 2 resource lifetime and cancellation fence

## Goal
Close the two blocking review findings and the trapped-store resource leak with narrow fixes. Keep the existing host interface and avoid another host-stream hub use.

## Acceptance
1. SessionBridge::deliver_ready closes progress before delivering a ready session; toolset Ready does the same. A lib test observes the ordering on both paths.
2. Fake-backed cancellation tests keep a session alive after its task ends and show no post-cancel Claude line, toolset call, or agent-access ask side effect.
3. async_instance::drive closes all v2 sessions and toolsets owned by a poisoned store in that one place. The adversary's keep-then-trap red case passes. If this cannot fit there, record the limit in host 19.1 and 6.6 step 8.
4. P2.3 drop-only progress and future fixtures, deduplicated adversary link test, and record/tuple/Err-arm shape rows are covered; P2.6 derives the MCP 33rd-call error text from CallError.
5. Touch other polish only where cheap. Run focused tests and factory/check.sh S448-r2-host against the pre-task commit.

## Spec
spec/host/TECHNICAL.md 6.6, 18, 19.1, 19.5; spec/host/TECHNICAL.md 10; .claude/skills/foreman/SKILL.md sections 1, 2, 4, 5; PR #608 review round 2 and deputy ruling.

## Interface
No public WIT/API change. SessionBridge::deliver_ready is private host code. Poisoned-store cleanup acts on existing v2 session/toolset registries.

## Files
host/src/agent/v2.rs, host/src/runtime/linker.rs, host/src/runtime/async_instance.rs, host/src/runtime/mod.rs, host/src/tools.rs, host/tests/it/s448_session.rs, host/tests/it/adv_s448.rs, host/tests/fixtures/**, host/src/agent/tools.rs where needed; spec/host/TECHNICAL.md.

## Changed tests
host/tests/it/s448_session.rs cancellation test must retain the session after task cancellation; host/tests/it/adv_s448.rs link tests deduplicated and trap-leak test added; host lib tests pin delivery order and shape rejection.

## Out of scope
P2.1 and P2.8 upkeep, S449 host-stream removal, and broader resource lifetime redesign.
