# node: spec change log

Newest entries first. A record: it says why the contracts changed; FUNCTIONAL and TECHNICAL hold the rules.

## 2026-12-15: scenario ids carry the unit

The human (Merlijn): "We should instead just make sure that these identifiers are not overlapping."

- every scenario id is `NODE-S-<n>` (was `S<n>`), in the contracts only; records keep the old form.

## 2026-12-14: history out, split check, charter in template form

The human (Merlijn): "every unit (project, subsystem, capability) has its own VISION, governed by its parent's"; "no version history in documents (git holds it)".

- records moved to NOTES.md: TECHNICAL 9 (build plan), the gaps of TECHNICAL 12, and TECHNICAL 13 (questions, all answered in net).
- rule extracted: "node takes no events of `net` itself: the app and the program each call `Net::events()` once" (from Q2, now in TECHNICAL 5.6).
- rule extracted: TECHNICAL 4.3 and 5.4 state today's query (one net query, interface `null`) instead of the three-query design with a "Built so far" note.
- split check: none (complexity: one slice reads node whole; the program, the one separable group, is five requirements and calls the library's facade).
- proposed for VISION: the charter rewritten into the template (statement, Role, Responsibilities, Secrets, Never with ids node:VB1 to node:VB5, Collaborators); answer pending.

## 2026-12-14: adopted by spec-adopt

The human (Merlijn): "It's fine to try it as a pilot, ... if it's successful, we should implement it across everything."

- areas cite the goals they serve (inferred from the Goals served table); every TECHNICAL section has a `Realises:` line (inferred from section titles); `## Not designed yet` added, empty.
- "shall" written as "must".
- term "hint" removed from node's terms: net's term of the same name (something a node said that is not verified) covers node's use (a head, a hit).
