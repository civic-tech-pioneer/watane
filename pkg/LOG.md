# Package spec change log

Newest entries first; records explain changes, while TECHNICAL holds the contract.

## 2026-12-15: scenario ids carry their unit

Scenario ids renamed to `PKG-S-<n>` in this unit's contracts (spec README rule 7), so they never read as slice ids. Records (`NOTES.md`, this log) keep the old ids.

## 2026-12-14: pkg VISION in charter form (proposal)

Proposed for Merlijn's approval with the rollout PR.

- proposed for VISION: the statement "`pkg` is the one place that says what a mod is, what it may ask for, and what bytes stand for it" (the existing words of Why), Role, Responsibilities (7 lines), Secrets and Collaborators, all new.
- proposed for VISION: "Boundaries: pkg never" becomes Never lines pkg:VB1 to pkg:VB4, each with its owner; "keeps a second list of grants" moved into a responsibility; "depends on another watane subsystem" moved to Collaborators.
- proposed for VISION: Goals served and Success without technology or section numbers ("WIT world" is "contract"; "on macOS and Linux" is "every platform"; "no rule coded twice" is "accept and refuse exactly the same").
- Reviewed by two fresh reviewers against the template; the second found one departure (a Never line without an owner), removed.

## 2026-12-14: pkg documents state what holds today

Form, by the rollout of the spec structure. No rule changes meaning except where listed for Merlijn in the PR.

- History out: step, stage, slice, plan-item and question references removed from FUNCTIONAL and TECHNICAL; "until A4" and "from release R" notes now state today's rule (0.1.0 and 0.2.0 both accepted) and the refusal of 0.1.0 sits under FUNCTIONAL Later.
- FUNCTIONAL areas regrouped by what pkg does, each with `serves`; "shall" written as "must"; requirement ids unchanged.
- TECHNICAL: `Realises:` on every section (inferred, for review). Records moved to NOTES.md: section 12 (build plan) and section 15 (questions for spec/).
- split check: none (coupling: the most common change, a new grant, touches classification 4.5, types 5.1 and the release encoding 7.2 together; a split along those lines would separate requirements that always change together).

## 2026-12-14: adopted by spec-adopt

Merlijn approved rolling the spec structure out to every watane subsystem and mod (thread "Restructure watane project, pkg, log, dist, install specs"). `factory/config.toml` gains `[spec]` with levels, subsystems and records (`S[0-9]{3}`, the slice ids); spec-lint findings are errors from here on.

## 2026-12-09: review round 1 pipe payload admission

Deputy ruling in [PR #580](https://github.com/civic-tech-pioneer/watane/pull/580#issuecomment-7555409106):

> Pipe payloads are `u8` or `list<u8>` until A4 adds a host-type pipe; refuse wrapped futures and streams at admission unless the host re-pipes them all. A nested component that makes a second core instance is refused.

- PKG-F-31 and TECHNICAL 4.7 changed (decided): pkg admits byte payloads only and refuses wrapped nested-call result ends. The one-instance check includes nested component instantiation.
- PKG-F-31 and TECHNICAL 4.7 also refuse nested-call parameters that carry an end (inferred from F1.1's cross-store boundary): the host cannot move a parameter end into the provider's store.
- TECHNICAL 2's dependency table and Wasmtime version were corrected to match the built workspace (P1.7).

## 2026-12-09: D006 async nested-call admission

Deputy answer to the build team's BLOCKED S443 question, recorded in
[PR #580](https://github.com/civic-tech-pioneer/watane/pull/580#issuecomment-7549308533):

> Nested `mods:*` calls: 0.2.0 admits them only as async imports to async exports, with no synchronous entry path of the caller that can block on them (admission refuses any other shape).

- TECHNICAL 4.7 and 4.9 changed (decided): pkg refuses synchronous nested-call functions and synchronous callable exports of an async-model nested caller, and checks that the component ABI agrees with its WIT. The 0.1.0 world remains accepted.
- The conservative caller-export rule follows from WIT metadata: it does not prove which export can reach an imported function.
- A3 refuses an async-model mod's own event or collect outlet under rule `import`; its sync void or list result cannot carry a D006 WIT refusal code. Existing 0.1.0 outlets continue to load, and the 0.2.0 outlet ABI remains undecided.
