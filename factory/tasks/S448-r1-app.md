Subsystem: app
Effort: low
Depends on: none
Slice: S448 review round 1 — consent test polish
## Goal
Apply the cheap APP-F pin and test-fixture cleanup from review P1.10 without changing consent behavior.
## Acceptance
AC1. The S448 repeat-denial test uses APP-F's required pin comment form and no misleading live `_home` binding; it still verifies a fresh ask after denial.
AC2. Remove the fifth duplicate HostConfirm test literal only if a small local helper makes the tests simpler; otherwise record why it is left.
## Spec
app/AGENTS.md pinned test comment rule; app/FUNCTIONAL.md APP-F-82; PR #608 P1.10 and deputy ruling.
## Interface
No interface change; the host and pkg tasks do not depend on this task's code.
## Files
app/src/confirm.rs.
## Changed tests
app/src/confirm.rs::s448_toolset_denial_can_be_asked_again_app_f_82 retains exact words and repeat-denial behavior.
## Out of scope
GUI dependency repair, S449 account consent, broad test refactoring.
