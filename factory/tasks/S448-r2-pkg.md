Subsystem: pkg
Effort: low
Depends on: none
Slice: S448 — review round 2 alias scan bound

## Goal
Make the pkg resource alias scan refuse shapes whose alias depth exceeds 64, as the deputy ruled.

## Acceptance
1. At more than 64 alias levels, Mod::read fails closed for host resource shapes. Add the validator's red test or an equivalent test.
2. Valid aliases at the permitted depth retain their existing behavior. Add P2.4 mutant rows only if cheap.
3. Run focused tests and factory/check.sh S448-r2-pkg against the pre-task commit.

## Spec
spec/pkg/TECHNICAL.md 4.7; .claude/skills/foreman/SKILL.md sections 1, 2, 4, 5; PR #608 review round 2 and deputy ruling.

## Interface
No public API change. The pkg scan continues to return its current result type but treats depth overflow as an invalid resource shape.

## Files
pkg/src/world.rs and its tests; spec/pkg/TECHNICAL.md only if needed.

## Changed tests
pkg/src/world.rs resource alias and link-shape tests: depth 65 is refused and ordinary aliases remain accepted.

## Out of scope
Host runtime link handling and unrelated pkg formats.
