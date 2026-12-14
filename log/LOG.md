# log: log of spec changes

A record, newest first: never cite it as a rule.

## 2026-12-14: log documents state what holds today

Form, by the rollout of the spec structure. No rule changes meaning.

- History out: step, slice, plan-item (P17 is now "mod signing") and review references removed from FUNCTIONAL and TECHNICAL; the error strings that code prints keep their text.
- FUNCTIONAL: areas named by what log does, each with `serves`; "shall" written as "must"; the terms identity and channel are the project's, so the lower copies went; the "Step 4: Find" note (no new function) moved to NOTES.md.
- TECHNICAL: `Realises:` on every section (inferred, for review). Records moved to NOTES.md: section 9 (build plan) and section 12 (questions for spec/).
- split check: none (complexity: one crate whose documents a slice reads whole; identity, entries and channels share the one directory, key and store, so no part has a narrow offer).

## 2026-12-14: adopted by spec-adopt

Merlijn approved rolling the spec structure out to every watane subsystem and mod (thread "Restructure watane project, pkg, log, dist, install specs"). `factory/config.toml` gains `[spec]` with levels, subsystems and records (`S[0-9]{3}`, the slice ids); spec-lint findings are errors from here on.
