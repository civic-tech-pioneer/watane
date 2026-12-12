Subsystem: host
Effort: medium
Depends on: none
Slice: S448 — final review cut for cancellation and resource lifetime

## Goal
Make exactly the four round 3 fixes ruled by the deputy, with no new mechanism or polish. Restore the cancellation abort, consume v2 resource borrows before refusal, keep the held session alive on macOS, and make the toolset and ask tests prove their refusal. Record the update race limit in host 19.1. If any fix needs more than its stated change, stop and report which one.

## Acceptance
1. F3.2: refuse_inactive_concurrent always aborts and rejects on a fence refusal; remove the Cancelled skip.
2. F3.1: link_host_fn v2 takes the session/toolset borrow before checking the fence. The adversary's post-cancel events and describe red tests pass without trapping or ending held resources.
3. F3.ci: the macOS held-session test stays strict; inspect its failing CI log and make test (macos-26) green through the ruled fixes, without loosening the held-session assertion.
4. F3.3: the tool name is s448-tool-fence_api_mark; both toolset and ask tests wait for post-cancel-done and assert post-cancel-result is Err. Show that each test goes red with only its refusal disabled, using a disposable mutation without a persistent bypass.
5. host TECHNICAL 19.1 records that old-actor trap cleanup during update can close a new actor's sessions.
6. Run touched tests and factory/check.sh S448-r3-host against the pre-task commit. Do not add P3 polish.

## Spec
host/TECHNICAL.md 6.7 and 19.1; spec/TECHNICAL.md 6; PR #608 review comment 7605864024 and deputy ruling 7605899953.

## Interface
No WIT or public API change beyond the two adversary test fixture exports. F3.1 uses existing v2 host resource markers and link_host_fn.

## Files
host/src/runtime/linker.rs; host/tests/it/adv_s448.rs; host/tests/it/s448_session.rs; host/tests/fixtures/src/s448-provider/src/lib.rs, host/tests/fixtures/src/s448-toolbox/src/lib.rs, their WIT and built fixture wasm; host/TECHNICAL.md. Touch only files required by the four fixes.

## Changed tests
host/tests/it/adv_s448.rs adds the two post-cancel events/describe red tests; host/tests/it/s448_session.rs strengthens the toolset and ask tests and retains the held-session assertion. Existing s448_session and runtime tests must pass.

## Out of scope
P3.1–P3.7, earlier polish, new cancellation mechanisms, and any change to the held-session assertion.
