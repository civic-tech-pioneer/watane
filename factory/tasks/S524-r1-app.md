Subsystem: app
Effort: low
Depends on: S524-r1-pkg
Slice: S524 — review round 1 consent names
## Goal
The consent warning tests use the real public object method name format.
## Acceptance
AC1. Consent displays a real `<interface>.<resource>.<method>` name through textContent and keeps warnings for makers and holders.
AC2. Duplicate warning prose is reduced where cheap without hiding any affected mod.
## Spec
spec/TECHNICAL.md 4 Objects across links; app/TECHNICAL.md install warnings; PR #775 review round 1 F1.5, P1.7 and deputy ruling.
## Interface
Consume pkg's method-name strings unchanged.
## Files
app/src/, app/tests/.
## Changed tests
Update the existing object-method warning DOM and Rust fixtures that used an invented name.
## Out of scope
Host runtime, pkg parsing and host/TECHNICAL.md.
