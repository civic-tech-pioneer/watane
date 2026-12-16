# install: log of spec changes

A record, newest first: never cite it as a rule.

## 2026-12-14: VISION in charter form (proposal)

Proposed for Merlijn's approval: the statement, role, seven responsibilities, secrets, Never lines install:VB1 to VB7 (each old boundary kept, with its owner), collaborators by role, and success outcomes. Goals served gains V3 (the maker tools one command away) in place of the first-version success row. The project parts row now names `dist` among the packed programs (`watane-fetch`).

## 2026-12-14: documents state what holds today

History left the contracts: slice, stage and date notes are gone; the build plan (old section 11) and the questions with their options (old section 14) moved to `NOTES.md`. Each answer used is now a decision: Q1 IN-50, Q9 IN-51, Q13 IN-52, Q15 IN-53 are new, the others map to existing IN rows (NOTES.md lists the map), and IN-9, IN-19 and IN-28 state today's facts in full. Section 14 is now Not designed yet (a release key, dev's installer-aware fix texts, Linux and Intel installs, a check of the built `watane-dev`). FUNCTIONAL areas name the goals they serve, rules use "must", section 4 is Later. Every TECHNICAL section names what it realises. The test heading `### 12.6 Two machines (S55)` lost its slice id; `tests/it/clean_mac.rs` follows.

Split check: no capability split. The release workflow and the clean-Mac harness each have their own files and tests, but no requirement of their own (both serve F-GET-1 through the script's scenarios) and both depend on the archive layout of section 4. They are the candidates if install gains requirements about releasing or proving.

## 2026-12-14: adopted by spec-adopt

Merlijn approved rolling the spec structure out to every watane subsystem and mod (thread "Restructure watane project, pkg, log, dist, install specs"). `factory/config.toml` gains `[spec]` with levels, subsystems and records (`S[0-9]{3}`, the slice ids); spec-lint findings are errors from here on.
