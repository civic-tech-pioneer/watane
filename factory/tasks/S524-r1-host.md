Subsystem: host
Effort: medium
Depends on: S524-r1-pkg
Slice: S524 — review round 1 host answers
## Goal
Disabling a maker ends live work promptly, only relay fence refusals end a holder, and a holder restart releases its last stand-ins.
## Acceptance
AC1. Disable interrupts a live maker method before waiting for its relay drain.
AC2. Maker-raised `not_granted` reaches the holder as an ordinary error and leaves its instance usable; a relay fence refusal alone maps to `gone` or a trap.
AC3. Holder disable, update, or trap releases its relay hands and completes each last maker destructor.
AC4. A plan warning is not silently lost when an installed mod cannot be re-read.
AC5. Small review polish is applied where bounded; unsafe stream/future object signatures are refused at admission or recorded for upkeep.
## Spec
spec/TECHNICAL.md 4 Objects across links and 6 Broker/Objects; host/TECHNICAL.md 6.6 and 6.7; PR #775 review round 1 F1.1, F1.2, F1.4, P1.3-P1.8 and deputy ruling.
## Interface
Consume pkg's existing `Mod::object_methods_without_gone(&self) -> &[String]`; relay fence failures are distinguished from maker errors without changing public CallCode.
## Files
host/src/lib.rs, host/src/catalog.rs, host/src/runtime/ except call.rs, host/tests/it/, host/tests/fixtures/. Do not edit host/TECHNICAL.md until PR #771 merges and main is merged here.
## Changed tests
Add review red tests in host/tests/it/ for disable, maker error, holder restart and plan warnings. Preserve existing `s524` and `s448_session` tests, including ignored slow tests.
## Out of scope
R2 pending human decision; host/TECHNICAL.md final edit after PR #771; S525 HTTP object transport.
