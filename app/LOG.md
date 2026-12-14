# app: spec change log

Newest entries first. A record: it says why the contracts changed; FUNCTIONAL and TECHNICAL hold the rules.

## 2026-12-14: history out

The human (Merlijn): "no version history in documents (git holds it)".

- records moved to NOTES.md, as written: TECHNICAL 12 (build plan, stages A to L), 17.6 and 19.7 (its rows repeated), 16 (questions for spec/, all answered; each answer is stated in the section it names). The bundle note of 12 (Info.plist and ATS) is a fact and moved to TECHNICAL 1.
- build stage letters, step numbers, slice ids, review rounds and dates removed from the contracts; the Stage column of the command table removed.
- FUNCTIONAL areas named by what they hold, not by step ("Step 3: Publish" is "Identity and publish"); "the main mod and the manager are designed and not built" removed (both are built); APP-F-88 and APP-F-89 get their own area.
- "0.2.0: built in A4; until then ..." written as what holds for a mod on `watane:host@0.1.0` and on `watane:host@0.2.0` (A4 is built).
- brought to today: startup opens `Node` (not `Dist`) and serves `api::router_node`; `fetched/` dropped from the app folder (no code writes it).

## 2026-12-14: adopted by spec-adopt

The human (Merlijn): "It's fine to try it as a pilot, ... if it's successful, we should implement it across everything."

- areas cite the goals they serve (inferred from the Goals served table); every TECHNICAL section has a `Realises:` line (inferred from section titles and the ids each section cites, plus the spec requirements the app's sections hold: F-INST-1, 2, 4, 5, 7, 12, 13, 16, F-APP-3, 4, 5, 8, 9).
- `## Not designed yet` added: F-INST-17 (the plan's warning of objects that leave no room for "gone"), which spec designs and app does not describe yet.
- "shall" written as "must"; "may not reopen" written as "never reopens".
- citations of host and agentic-harness sections written as cross-unit citations.
