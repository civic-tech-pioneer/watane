Subsystem: pkg
Effort: medium
Depends on: none
Slice: S448 review round 1 — linked host resource shape
## Goal
Refuse any host resource in a linked interface except a session in the Ok arm of a provider export's top-level result<session,E>; retain the defining-interface name and existing toolset refusal. Pin the 0.2.0 world and identity-sign grant rules.
## Acceptance
AC1. WIT with option<session>, list<session>, nested record/list ownership, or a session parameter including borrow is refused at link/package admission with a plain link message, before either mod runs; the review's R1/R2 shapes are accepted as red tests and turn into clean refusals.
AC2. A provider export returning result<session,E> remains admitted, including a session re-exported through claude-code or local alias; toolset in the same nested shape is refused.
AC3. identity-sign@0.2.0 derives exactly [IdentitySign] and the existing 0.1.0 world rules remain green.
## Spec
pkg/TECHNICAL.md 4.5, 4.7; host/TECHNICAL.md 6.7 and 19.1; PR #608 review round 1 F1.1, P1.9 and deputy ruling.
## Interface
Provides an exact shape predicate for host link admission: only provider export result<session,E> Ok may carry watane:host/claude-session@0.2.0.session. All other host resources in linked signatures are refused. Host uses the same predicate/contract at its own link check.
## Files
pkg/src/world.rs; pkg/src/component/; pkg/TECHNICAL.md; pkg/tests/it/async_world.rs and adjacent package tests.
## Changed tests
pkg/tests/it/async_world.rs S448 resource tests must assert accepted aliases and refused wrapped/parameter/toolset shapes; pkg/tests/it/p17_identity_sign_grant.rs must pin the 0.2.0 grant. Search all package tests before editing.
## Out of scope
Runtime resource transfer and lifetime, account or network work of S449.
