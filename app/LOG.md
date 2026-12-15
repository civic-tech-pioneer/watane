# app: spec change log

Newest entries first. A record: it says why the contracts changed; FUNCTIONAL and TECHNICAL hold the rules.

## 2026-12-15: scenario ids carry the unit

The human (Merlijn): "We should instead just make sure that these identifiers are not overlapping."

- every scenario id is `APP-S-<n>` (was `S<n>`), in the contracts only; records keep the old form.
- the three scenarios of a managing mod's reads, stops and page opens, named after a build step (`S82 ...`), are APP-S-73 to APP-S-75; pkg's acceptance A2 is cited as PKG-S-2.

## 2026-12-14: charters (proposal for Merlijn's approval)

The human (Merlijn): "every unit (project, subsystem, capability) has its own VISION, governed by its parent's".

- proposed for VISION: the app charter rewritten into the template (statement, Role, Responsibilities, Secrets, Never with ids app:VB1 to app:VB5, Collaborators). Kept: Why, the goal rows and Success, in the same words except that "launcher" is "manager", J2/J3 are named as the second and third journeys, and the boundary list became Never lines with an owner ("a framework" dropped: it is a technology choice, kept in TECHNICAL 2). Answer pending.
- proposed: a charter per capability: consent (app:VB6 to VB8), windows (VB9 to VB11), channels (VB12 to VB14), machines (VB15, VB16), agents (VB17, VB18). Answer pending.

## 2026-12-14: split: app into consent, windows, channels, machines, agents

A change of form: requirements, scenarios and sections moved whole, with their ids and section numbers.

- consent (TECHNICAL 4, 5.2, 6, 17; APP-F-12 to 19, 70 to 75, 88): cohesion: consent decides how a request is put to the participant and words each grant; coupling: the others reach it only through a request and its answer (`Broker`, `Request`, `Answer`) and the grant words; code: `src/consent.rs`, `src/mark.rs`, `src/words.rs`, `ui/consent.*`; complexity: a change of a consent view is built from 4, 5.2, 6 and 17 alone.
- windows (5, 5.1, 5.3, 5.4; APP-F-5 to 11, 20 to 24, 62 to 69, 76 to 79, 93): cohesion: windows shows the mod pages, the manager and Settings; coupling: through the commands (7) and the views they return; code: `src/views.rs`, `src/main_mod.rs`, `ui/`; complexity: the manager's design (5.3) is read alone.
- channels (8, 9, 9.1 to 9.7; APP-F-28 to 49, 89): cohesion: channels knows the identity and the channels the participant publishes, follows and finds; coupling: through the commands, the local API routes and `HostConfirm`/`DistConfirm`; code: `src/api.rs`, `src/confirm.rs`, `src/find.rs`, `src/build_on.rs`, `src/configuration.rs`, `src/channel_handoff.rs`, `src/controller_state.rs`; complexity: a slice of publish or find reads 8 and 9.
- machines (9.8; APP-F-50 to 61): cohesion: machines knows the own machines; coupling: through its commands, `Join`/`Reach` requests and `HitView.from`; code: `src/machines.rs`, `ui/machines.js`; complexity: 9.8 holds the design whole.
- agents (19; APP-F-80 to 87): cohesion: agents knows the participant's agent accounts; coupling: through `AccountSource` to the host, the commands of 19.5 and the agent consents; code: `src/accounts.rs`, `src/chatgpt.rs`, `src/claude_bin.rs`, `ui/settings-agents.js`; complexity: 19 holds its own tests and security properties.
- the index keeps 1, 2, 3, 7, 10, 11, 13, 14, 15 (shared: crate, startup, commands, driver, test plan, errors, security, interfaces) and APP-F-1 to 4, 25 to 27, with a new map section 20; `Core`, the commands and startup stay shared code.
- tests that read the specs by path read the capability documents (`support::app_spec`, `src/api.rs`).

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
