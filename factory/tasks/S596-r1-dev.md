# S596 review round 1: vendored WIT consistency
Subsystem: dev
Effort: low
Depends on: S596-r1-host
Slice: S596 — a Claude session reaches its mod's tools, and the tool's mod sees which session calls

## Goal
Dev's full host WIT copies stay exactly canonical after the maker-facing caller identity comment changes.

## Acceptance
1. AC1: `ac2_fixture_host_wit_matches_host` passes.
2. AC2: The dev gate passes with the refreshed vendored copies.

## Spec
`host/wit/v0.2.0/host.wit` caller interface and `dev/TECHNICAL.md` fixture contract.

## Interface
WIT documentation only; no ABI declaration change.

## Files
Full dev fixture `wit/deps/watane-host/host.wit` copies and this brief.

## Changed tests
`dev/tests/it/contract.rs::ac2_fixture_host_wit_matches_host` checks exact canonical bytes.

## Out of scope
The intentionally partial or malformed WIT test fixtures.
