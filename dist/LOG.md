# dist: log of spec changes

A record, newest first: never cite it as a rule.

## 2026-12-15: scenario ids carry their unit

Scenario ids renamed to `DIST-S-<n>` in this unit's contracts (spec README rule 7), so they never read as slice ids. Records (`NOTES.md`, this log) keep the old ids.

## 2026-12-14: VISION in charter form (proposal)

Proposed for Merlijn's approval: the statement, role, nine responsibilities, secrets, Never lines dist:VB1 to VB7 with their owners, collaborators by role, and success outcomes without step ids. Goals served keeps V2, V4, V5, V6 and recasts V1 as verifying what own machines hand over. The old boundary "never a second format owner" became dist:VB6 and VB7.

## 2026-12-14: documents state what holds today

History left the contracts: "step N", stage and slice notes are gone, the build plan, the step 5 note and the questions for `spec/` moved to `NOTES.md` (all questions were decided). TECHNICAL gains section 11 (Not designed yet: the participant-only abandon transition) and section 12 (no open question); every section names what it realises. FUNCTIONAL areas name the goals they serve, rules use "must", the duplicate term "compromised" defers to `log`, scenario groups are named by subject, and DIST-F-63 has its own area. `AGENTS.md` no longer points at the moved sections.

Split check: no capability split. The release workflow (5.2.1) fails coupling: its only requirement, DIST-F-5, states the app path and the workflow path together, and both share the one own-channel writer of 5.2. Finding (indexes, search, provider bases: 5.9 to 5.11) fails coupling too: it reads through the follow reads of 5.4 and the local-address rule of 4.5. The release workflow is the nearest candidate if its requirements grow apart from 5.2.

## 2026-12-14: adopted by spec-adopt

Merlijn approved rolling the spec structure out to every watane subsystem and mod (thread "Restructure watane project, pkg, log, dist, install specs"). `factory/config.toml` gains `[spec]` with levels, subsystems and records (`S[0-9]{3}`, the slice ids); spec-lint findings are errors from here on.
