# S596 review round 1: package tests
Subsystem: pkg
Effort: low
Depends on: none
Slice: S596 — a Claude session reaches its mod's tools, and the tool's mod sees which session calls

## Goal
Pin the accepted identified-session alias shape and refuse its unsafe wrappers and session-tools hand-offs.

## Acceptance
1. AC1: The aliased record is accepted for provider export and consumer import, and excessive alias depth is refused.
2. AC2: Parameters, Err arms, option and bare wrappers, and session-tools crossing a link are refused on both sides.
3. AC3: The diagnostic shorthand is documented and the package gate passes.

## Spec
`pkg/TECHNICAL.md` 5.1 and `host/agent/TECHNICAL.md` 19.1.

## Interface
No package parser behavior or public signature changes.

## Files
`pkg/tests/it/async_world.rs`, `pkg/TECHNICAL.md`, and this brief.

## Changed tests
`s596_identified_session_aliases_consumer_and_depth` and `s596_identified_session_wrappers_and_session_tools_refused` extend existing S596 shape coverage.

## Out of scope
Changing the established refusal text or link grammar.
