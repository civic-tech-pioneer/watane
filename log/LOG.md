# log: log of spec changes

A record, newest first: never cite it as a rule.

## 2026-12-15: scenario ids carry their unit

Scenario ids renamed to `LOG-S-<n>` in this unit's contracts (spec README rule 7), so they never read as slice ids. Records (`NOTES.md`, this log) keep the old ids.

## 2026-12-14: log VISION in charter form (proposal)

Proposed for Merlijn's approval with the rollout PR.

- proposed for VISION: the statement, Role, Responsibilities (6 lines), Secrets and Collaborators, new; Why keeps its words and adds its row in the project TECHNICAL.
- proposed for VISION: "Boundaries" becomes Never lines log:VB1 to log:VB5, each with its owner, without the dated choice, slice id or requirement ids; "never a general signing oracle" became the responsibility "signs no other bytes" and log:VB3; "never more than one identity per directory, no key server or escrow" became the first responsibility.
- proposed for VISION: Success without file names or step numbers ("the entry and backup formats do not change after step 3" is "a statement or backup made today verifies in every later version").
- Reviewed by a fresh reviewer against the template; its one departure (a Never line without an owner) and one borderline owner are fixed.

## 2026-12-14: log documents state what holds today

Form, by the rollout of the spec structure. No rule changes meaning.

- History out: step, slice, plan-item (P17 is now "mod signing") and review references removed from FUNCTIONAL and TECHNICAL; the error strings that code prints keep their text.
- FUNCTIONAL: areas named by what log does, each with `serves`; "shall" written as "must"; the terms identity and channel are the project's, so the lower copies went; the "Step 4: Find" note (no new function) moved to NOTES.md.
- TECHNICAL: `Realises:` on every section (inferred, for review). Records moved to NOTES.md: section 9 (build plan) and section 12 (questions for spec/).
- split check: none (complexity: one crate whose documents a slice reads whole; identity, entries and channels share the one directory, key and store, so no part has a narrow offer).

## 2026-12-14: adopted by spec-adopt

Merlijn approved rolling the spec structure out to every watane subsystem and mod (thread "Restructure watane project, pkg, log, dist, install specs"). `factory/config.toml` gains `[spec]` with levels, subsystems and records (`S[0-9]{3}`, the slice ids); spec-lint findings are errors from here on.
