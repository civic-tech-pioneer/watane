Subsystem: pkg
Effort: low
Depends on: none
Slice: S448 — final review cut records hostile WIT scan limit

## Goal
Record the deputy's accepted type-DAG scan limit, without changing code or adding polish.

## Acceptance
1. pkg TECHNICAL 4.7 says scan_signature can take exponential time on a type DAG and stall Mod::read on hostile WIT; memoization is upkeep.
2. spec TECHNICAL 6 Not protected records the same limit.
3. Run touched pkg tests and factory/check.sh S448-r3-pkg against the pre-task commit.

## Spec
pkg/TECHNICAL.md 4.7; spec/TECHNICAL.md 6 Not protected; PR #608 review comment 7605864024 and deputy ruling 7605899953.

## Interface
No code, WIT, or public API change.

## Files
pkg/TECHNICAL.md; spec/TECHNICAL.md.

## Changed tests
None: documentation records a known limit and changes no behavior.

## Out of scope
Memoization, P3 polish, and unrelated pkg rules.
