# dev: spec change log

Newest entries first. A record: it says why the contracts changed; FUNCTIONAL and TECHNICAL hold the rules.

## 2026-12-14: history out, charters in template form

The human (Merlijn): "every unit (project, subsystem, capability) has its own VISION, governed by its parent's"; "no version history in documents (git holds it)".

- records moved to NOTES.md: TECHNICAL 16 (build plan) and 17 (questions for spec/).
- build step, stage and slice ids removed from the contracts: requirement prefixes "(step n)", area headings "(step n)", "S4 runs ...", "until R", "once A3 and A4 land", proof paragraphs named by slice.
- rule brought to today: DEV-F-21 said a `wasi:http` body in parts "waits for A4's host import"; the fake exists, so it now says a `wasi:http/client` fake may give a body in parts and fail the read after them. DEV-F-25 says the preview host is a 0.2.0 host that also serves 0.1.0 mods.
- retired id DEV-F-36 no longer cited ("(replaces DEV-F-36)" removed from DEV-F-54).
- proposed for VISION: the charter rewritten into the template (statement, Role, Responsibilities, Secrets, Never with ids dev:VB1 to dev:VB6, Collaborators), and a charter for each capability (make dev:VB7 to VB9, home VB10 to VB12, share VB13 to VB15, release VB16 to VB18, fakes VB19 and VB20); answer pending.

## 2026-12-14: split into capabilities (make, home, share, release, fakes)

The human (Merlijn, in the project thread): "we need to recognize that at some point a functional specification becomes large enough that we need to split it up in capabilities, each of which gets their own functional document and technical document."

Form only: every requirement, scenario and section moved whole, with its id and its number.

- split: dev into make (TECHNICAL 4 to 8; DEV-F-6 to 24, 48, 49, 57 to 61), home (9, 10, 10.1 to 10.3; DEV-F-25 to 29, 31 to 35, 37 to 42, 54), share (10.4, 10.4.1, 10.4.2, 15.4; DEV-F-43 to 47), release (10.3.1, 10.4.3; DEV-F-55, 56) and fakes (18, 15.5; DEV-F-50 to 53). The index keeps 1, 2, 3, 11 to 15 and adds 19 (the map), with DEV-F-1 to 5 and 30 and DEV-S-32.
- split check, four tests:
  - cohesion: make does making a mod on the maker's device; home does running it in a preview and sending it to the participant's home; share does sharing on GitHub; release does release-managed projects; fakes does the agent layer's stand-ins. Each line covers every requirement moved to it.
  - coupling: each reaches the others through one offer (make: the test pipeline; home: a publish and a verified release; release: a stage of verified inputs; fakes: two programs and a server). The cited ids and sections cross the lines less often than they stay inside.
  - code: each matches its own modules (make: `template.rs`, `check.rs`, `allowlist.rs`, `toolchain.rs`, `builder.rs`, `unit.rs`, `contract.rs`, `json_eq.rs`; home: `preview.rs`, `preview/unix.rs`, `api.rs`, `deps.rs`, `build_on.rs`, `bin/fake-watane.rs`; share: `share.rs`, `bin/fake-gh.rs`; release: `pins.rs`, `release.rs`; fakes: `scripted.rs`, `scripted_format.rs`, `preview/openai.rs`, `bin/fake-claude.rs`, `bin/scripted-responses.rs`). `cli.rs`, `outcome.rs`, `env.rs` and `doctor.rs` stay with the index.
  - complexity: TECHNICAL was 3 900 lines; a slice now reads the index (1 430 lines) and one capability (270 to 950 lines).
- split check, not taken: home's preview (9.1 to 9.4) and its sends to the home (9.5 to 9.7, 10) share the finding of programs and hosts (9.1) and the local providers and their order (9.2); the test plan (15.1 to 15.3) stays whole in the index, because its scenario map is one table that a test checks for every scenario.
- `deps init` and `deps update <ReleaseRef>` are not offered by the program: removed from the synopsis of 2 and listed under release's Not designed yet; their sketch stays in 10.3.1.

## 2026-12-14: adopted by spec-adopt

The human (Merlijn): "It's fine to try it as a pilot, ... if it's successful, we should implement it across everything."

- areas cite the goals they serve (inferred from the Goals served table); every TECHNICAL section has a `Realises:` line (inferred from section titles and content); `## Not designed yet` added, empty.
- "shall" written as "must"; "can try to steer" as "can be written to steer" (a description, not a rule); "a mod may not set" as "must not set" (host forbids it).
