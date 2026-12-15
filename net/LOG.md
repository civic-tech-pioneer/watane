# net: spec change log

Newest entries first. A record: it says why the contracts changed; FUNCTIONAL and TECHNICAL hold the rules.

## 2026-12-15: scenario ids carry the unit

The human (Merlijn): "We should instead just make sure that these identifiers are not overlapping."

- every scenario id is `NET-S-<n>` (was `S<n>`), in the contracts only; records keep the old form.

## 2026-12-14: history out, split check, charter in template form

The human (Merlijn): "every unit (project, subsystem, capability) has its own VISION, governed by its parent's"; "no version history in documents (git holds it)".

- records moved to NOTES.md: TECHNICAL 9 (build plan with the N1 to N4 build notes), TECHNICAL 12 (questions, all answered; each answer is stated in the section it names), two "known test limit" notes.
- build stage names (N1 to N4, D1, step 8), slice ids and issue numbers removed from the contracts; "until then" written as "until it stores the newer list".
- split check: none (coupling: the device list, the class and the allowance are read by every protocol, pairing, sync and serving alike; complexity: one slice reads net whole).
- proposed for VISION: the charter rewritten into the template (statement, Role, Responsibilities, Secrets, Never with ids net:VB1 to net:VB7, Collaborators); answer pending.

## 2026-12-14: adopted by spec-adopt

The human (Merlijn): "It's fine to try it as a pilot, ... if it's successful, we should implement it across everything."

- areas cite the goals they serve (inferred from the Goals served table); every TECHNICAL section has a `Realises:` line (inferred from section titles and the ids each section cites); `## Not designed yet` added, empty.
- "shall" written as "must".
- terms "own machine", "full machine" and "light machine" removed from net's terms: spec/FUNCTIONAL defines them. net's "own machine" also said "a node in the device list that the anchor signed; its class is trusted", which NET-F-13 states.
- "may not" in TECHNICAL 4.2 (allowances) written as "is refused": the product refuses, so the reading "must not" is the only one.
