# S596 review round 1: host answers
Subsystem: host
Effort: medium
Depends on: S596-1
Slice: S596 — a Claude session reaches its mod's tools, and the tool's mod sees which session calls

## Goal
Only the tool frame called directly by a session sees its identity. Nested callees see the calling mod, and host session guards and documentation reflect that boundary.

## Acceptance
1. AC1: The review adversary's nested Claude MCP test turns green; an OpenAI session-tools twin proves the same boundary.
2. AC2: A mismatched hand-off removes the stopped bridge; session identity generation has one helper; ended parent session tools report `cancelled`.
3. AC3: The maker-facing WIT and full vendored copies explain the frame rule; host integration and gate pass.

## Spec
`spec/TECHNICAL.md` 6; `host/agent/TECHNICAL.md` 19.5; `host/claude/TECHNICAL.md` 19.3.

## Interface
`caller.identity()` returns the host-minted session identity only to a directly called tool frame. Nested mod calls retain the calling mod identity. No WIT signature changes.

## Files
Host runtime, agent, fixture, test, WIT, and agent/Claude documentation files; this brief.

## Changed tests
`host/tests/it/s596_direct.rs` gains the review's adversary test, its OpenAI twin and guard cases. `s596_link.rs` and `program/catalog.rs` keep hand-off and package digest coverage. `runtime.rs` checks WIT copies.

## Out of scope
New authority for a handed-off session or Windows Claude execution.
