Subsystem: pkg
Effort: medium
Depends on: none
Slice: S524 — review round 1 pkg answers
## Goal
The no-`gone` list agrees with the host's fallback rule and uses names people can read in install consent.
## Acceptance
AC1. A `gone` variant case with a payload is listed as lacking a usable `gone` answer; a payload-free case is not.
AC2. Listed names use `<interface>.<resource>.<method>`, with no wit-parser marker, for imports and exports.
AC3. pkg TECHNICAL and FUNCTIONAL record the API and object admission behavior; focused shape tests cover aliases and nested objects where practical.
## Spec
spec/TECHNICAL.md 4 Objects across links; pkg/TECHNICAL.md 4.7; PR #775 review round 1 F1.3, F1.5, P1.1 and P1.2.
## Interface
`Mod::object_methods_without_gone(&self) -> &[String]` remains the host/app API; each string has the form `<interface>.<resource>.<method>`.
## Files
pkg/src/, pkg/tests/, pkg/TECHNICAL.md, pkg/FUNCTIONAL.md.
## Changed tests
`pkg/tests/it/async_world.rs` no-`gone` list expectations change to the public method name; existing resource admission tests keep their accepted shapes.
## Out of scope
Host runtime behavior and host/TECHNICAL.md, which waits for PR #771.
