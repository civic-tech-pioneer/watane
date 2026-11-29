# Plan

The deputy's state, and only the present (deputy skill, section 0): CI fails this file past 500
lines. History is in `factory/DONE.md`. Upkeep work is in GitHub issues labelled `upkeep` (with
`guard`, `core` or `polish`) and `flaky`. Deputy decisions past their veto window are written into
the spec that owns them; those from before 2026-11-27 wait in `factory/decisions/LOG.md` for that
(issue linked there).

## Deputy handover

From Deputy Rock to Deputy Paper, 2026-11-29 ~03:35 UTC, at 3 merges (watane S175, S172; agentic-harness S170, which completes stage F). One watcher over all three repositories: `watane-mods/factory/scripts/watch-all.sh <state> <600 while a Codex task runs, else 1800> civic-tech-pioneer/watane civic-tech-pioneer/agentic-harness civic-tech-pioneer/watane-factory`; stopped. Codex: a new task resets the model chip to GPT-6.2 Sol; click the chip (664,560 on an 800x600 frame), then the model name (612,494), type "GPT-6 Sol", pick it by its `find` ref, Escape, check the chip, then type in "Do anything". The Codex `watane` environment has no cargo (Waiting on the human): Rust builds go to Claude routines, reviews to Codex (no cargo needed).

- **watane S177** (upkeep: install/ and log/; builder claude after Codex BLOCKED on no cargo, routine `trig_018mRCwCNpZsqZA7ZsiNcUJt`; reviewer codex; PR #165, still draft at 03:20, CI green on 00578e08 mid-build). Next: on `DELIVERED`, CI green, then Codex review r1 (new task, review brief).
- **watane S178** (guard: app flakes #136, #135; builder claude, routine `trig_01PbwzbGgUa4FCtVDKnszPv7` 02:46 UTC; reviewer codex). Next: its PR, then Codex review r1.
- **watane-factory S176** (JF1-2b, main line; builder claude, routine `trig_0151gLc4NL5aZnjh45WcGxMr` 00:52 UTC; reviewer codex; PR civic-tech-pioneer/watane-factory#28, not delivered). Both its providers merged now (watane S172 094804b8, agentic-harness S170 950f2dac): its last task runs on the real host. Watch for S170's real-host finding: a mod that answers the kernel's `offers` collect cannot call the kernel (watane W34 call cycle, agentic-harness TECHNICAL 17); if the factory mod both offers profiles and starts sessions it hits that, and the review should weigh it.
- **Lanes: 3 of 4.** agentic-harness has no stage after F; its open work is upkeep in kernel/ (#162 guard, #146 guard, #112, #102, #155, #168), now free since S170 merged: the natural fourth lane. The next main-line slice, JF1-3b in watane-factory, waits on S176 (same repository) and the human's V7 answer (watane-factory PLAN, Waiting on the human). watane: #62 (deputy decisions into specs) and #167 (S172 polish) wait for a free upkeep lane; #87 and #85 touch `host/src/agent/claude/` and `dev/src/bin/fake-claude.rs`, which have uncommitted work on the Mac.
- **Questions to the human, sent in chat:** Cargo in the Codex env (Waiting on the human here) and V7 sequencing for JF1-3 (watane-factory PLAN). Deputy decisions in the veto window, reported in chat turn by turn: S176 needs no shell path (watane-factory PLAN); S172 R1.1, R1.2, R2.1, R2.2 accepted; S175 risks and #104 out. Not yet written into specs: those above plus the ones Scissors left (Deputy decisions below).

## Slices

The main line: step 11, the agent layer; its next slice, JF1-1, is in flight in civic-tech-pioneer/watane-factory (its PLAN.md; routine `trig_0115fFChXSGujUeQtnujmzEk` 07:35 UTC, builder claude).
The human chose (2026-11-21, "the bridge") to build the agent layer next, driven by the collection's
product owner (watane-mods `/po`, `factory/config.toml` here; watane keeps its own foreman, agents,
check.sh and CI). The design lives in `watane-mods/agentic-harness/design/` (VISION, FUNCTIONAL,
TECHNICAL; N1 to N11 and R1 are the human's answers there). Its TECHNICAL 15 is the checklist of
watane changes the human accepted (N3); TECHNICAL 17 gives each stage its watane part and its
agentic-harness part. A stage's watane slice goes first; the agentic-harness slice that uses it
names the same interface in its sketch and fakes it until this one merges.

### S177: watane upkeep, the installer and log polish (upkeep lane)

Sketched 2026-11-29 by Deputy Rock. Builder codex by rule 3 (last two handed out: watane-factory S176 claude, watane S175 codex); reviewer claude. In flight (cloud, builder codex, Codex task https://chatgpt.com/local/6b0b88c4-9304-83eb-9f6e-84cb80793070 on GPT-6 Sol, 02:12 UTC). BLOCKED 02:20 UTC: the Codex environment has no cargo, so no gate could run. Continued by Claude (routine `trig_018mRCwCNpZsqZA7ZsiNcUJt`, 02:25 UTC) from the branch; builder now claude by rule 4 (Codex side cannot build Rust); reviewer codex (a review needs no cargo; CI runs the suites). Exempt from size (upkeep). spec-check not run: no new rule, only leftovers and known-limit lines. No guard or flake is open outside S172's folders (the host and app flakes #136, #135, #87, #85 wait for S172); #62 waits too (it edits host and app TECHNICAL).

Issues: #95, #96, #97, #98, #100 (install: user-sim and review leftovers of S50b to S135; check each sub-point on main first, close what already holds with the commit or line that holds it), #161 and #162 (log TECHNICAL 4.7 and 7, S175 r2 polish). Outcomes: each sub-point fixed with its check (a red test first where it is behaviour, the line where it is wording), or recorded as a known limit with why, or closed with evidence; `factory/check.sh` and CI green; the PR body lists `Fixes #n` per issue it closes.

Touches: `install/`, `log/TECHNICAL.md`. Constraints: no file S172 edits (`host/`, `app/`, `dev/`, `pkg/`); no interface change; no weaker check; nothing that needs a Mac or a VM in the cloud (#101 stays out; a macOS-only behaviour is CI's macOS job); no release (#78 is the human's). Protects: *polish*.

### S178: the app's two flakes on macOS (guard)

Sketched 2026-11-29 by Deputy Rock. Builder claude by rule 4 (the Codex environment has no cargo, Waiting on the human); reviewer codex. In flight (cloud, builder claude, routine `trig_01PbwzbGgUa4FCtVDKnszPv7`, 02:46 UTC). Small by reason: it guards main's CI, and no main-line slice is free (JF1-3b waits on S176 in the same repository and on the V7 sequencing question; agentic-harness has no stage after F). spec-check not run: no rule changes.

Issues: #136 `manage::adv_s113_unchanged_managed_install_refollows_without_install_consent` and #135 `build_on::windows::ac5_s23_provider_first_then_pick_and_deny`, both failed then passed on one macOS commit. Outcomes: each flake's cause named in its issue and fixed at the cause (both are guards: no `#[ignore]`), with a check that fails without the fix where one can (a forced timing, a repeated run); CI green, the macOS job included; the PR body lists `Fixes #136` and `Fixes #135`.

Touches: `app/` (tests first; product code only where the cause is there). Constraints: no file S177 edits (`install/`, `log/`); leave `host/src/agent/claude/` and `dev/src/bin/fake-claude.rs` alone (uncommitted work on the Mac); no interface change; no weaker check. Protects: *guard*.

## Suite time

Wall time of each subsystem's tests on `main` (`factory/README.md`, "Time and value"): the
default `cargo test` (budget 2 min) and `--include-ignored` (budget 10 min). From the main check
after each merge; under load, say so. A row over budget, or up more than 20% in one slice, makes
that subsystem's next slice a test-cost slice.

| Subsystem | Default | With ignored | Measured |
|---|---|---|---|
| app | 9 s; 95 s with `--features driver` | 79 s (11 slow, no front/real/vm; S90) | main `393ae6c` (MAIN PASS), integration binary, load ~10 to 17 |
| dev | 22 s | 283 s (46 slow, real `watane`) | main `393ae6c`; slow set at `e04b480` (S93), load ~10 |
| dist | 28 s | not measured | main `393ae6c` (MAIN PASS), integration binary, load ~10 to 17 |
| host | 11 s | not measured | main `393ae6c` (MAIN PASS), integration binary, load ~10 to 17 |
| install | 125 s (S94; cloud 8 s) | 483 s | main `b5e54ab`, Mac, integration binary, load ~6 to 11 |
| log | 7 s | not measured | main `393ae6c` (MAIN PASS), integration binary, load ~10 to 17 |
| net | 24 s | not measured | main `393ae6c` (MAIN PASS), integration binary, load ~10 to 17 |
| node | 16 s | not measured | main `393ae6c` (MAIN PASS), integration binary, load ~10 to 17 |
| pkg | 8 s | not measured | main `393ae6c` (MAIN PASS), integration binary, load ~10 to 17 |

## Waiting on the human

- (2026-11-29, Deputy Rock) **Cargo in the Codex `watane` environment.** Third time its tasks had no Rust toolchain (S162 r2, S167 r2, S177 build), so a Codex build team cannot run any gate in watane or watane-factory, and rule 3 (Codex builds two in three) falls back to Claude each time. The environment and its setup script are an account setting: could you add rustup (stable plus the `nightly` rustfmt) and `cargo-hakari` to its setup, and watane-dev for watane-factory? Until then Rust slices build on Claude and Codex reviews.

- (2026-11-25, deputy-5, S122 merged: agentic-harness stage E's watane half is done) **A real judge account for V7.** (2026-11-27, Deputy Paper: stale for stage E, which merged as agentic-harness S127 on 2026-11-26 with Jev as its judge, PR civic-tech-pioneer/agentic-harness#56; N5 decided (a) by the human 2026-11-27, agentic-harness PLAN fc09fb3.) Stage E's checked provider (agentic-harness) needs a judge service the provider can call with a key Alice enters; nothing in the factory can open one (an account is the human's). Which judge (Jev or another), and may the factory use a key of yours in its cloud tests? Blocks agentic-harness stage E, so step 6's JF1.

- **V8 writer busy share (S96).** One durable write per batch costs 24.5% writer busy at stage A's load
  (budget 10%, which S96 applies to the no-write run). Options: (a) keep "durable first" (19.6) and
  accept the write run's share as N4's price (rec: a kernel batch rarely writes); (b) group commits
  across batches (a host change, weaker per-batch durability). Undo: (a) none; (b) a host write path.

- (2026-11-21, from S95; none blocks stage A's A1) Six security questions in host/TECHNICAL 18, each
  with its options there: Q38 the consent key names no provider (`via`), blocks A3 (answered (b) by the human, 2026-11-24: Human answers); Q39 the Claude
  login token and loopback under the shell grant (probe V28; agentic-harness S1's V27 found a
  loopback proxy breach), blocks the shell grant in A2; Q40 sessions read each other's scratch and
  run folders, blocks A2's scratch work; Q41 symlinks past the deny rules (V29), blocks A2; Q42 login
  files the closed deny list misses under the shell grant; Q43 the content shape of `say` and a
  lookalike `/` (V30), blocks A2. Also Q37: requests ride the call chain, but writes commit per
  invoke (host Q3).

- (2026-11-20, from S93; not blocking) The build boundary: wit-bindgen, run by rustc during a
  mod build, opens an absolute `generate!`/include path the mod names (e.g. a macOS autofs
  `/net/<host>/...`) before dev's dep-info check rejects it. dev's own check no longer touches it.
  May a mod's build reach such a path at all? Options: (a) refuse absolute or outside paths in
  `generate!`/include by scanning the source before the build (recommended: cheap, no build
  starts; undo: drop the scan); (b) run the build with no read access outside the mod and the
  cache (sandbox-exec on macOS; strong, platform-specific); (c) accept it as a known limit (the
  maker's own machine, their own mod). PO leans (a).

- S16/S17: should the host mark some MCP tools read-only (`readOnlyHint`), so harnesses like Codex
  call them without an approval setting? Options: (a) no hint; the template `AGENTS.md` documents
  the approval line per harness; (b) a mod declares read-only functions (a new `mod.toml` or WIT
  convention) and the host passes the hint on. Recommendation: (a). The hint is the mod's own
  claim, so a mod could mark a write read-only to skip approval, and (b) adds a format. Cost to
  undo: (a) nothing; (b) a format change in pkg, host and dev. S17 built (a).

## Human answers

- 2026-11-28 (to Deputy Paper): **JF1-ADOPT, yes to both**: civic-tech-pioneer/watane-factory adopted into the collection (adopt.sh, c32ad56 there; a `[watane-factory]` row in the local watane-mods `projects.toml`), mod slug `factory`, signed with the human's own maker identity. The human adds the repository to the Codex `watane` environment; until then both of its teams are Claude. JF1-1 is in flight there (its own PLAN.md).

- 2026-11-28: **Codex runs on GPT-6 Sol, not GPT-6.2 Sol** ("this is the way forward"). OpenAI's Daybreak troubleshooting page: GPT-6.2 Sol and Astra stay on standard safeguards under Daybreak Blue; GPT-6 Sol and Luna get its reduced refusals. GPT-6.2 Sol withheld S162 r2 ("This content can't be shown"); the same brief on GPT-6 Sol came through (approve). Pick it in the composer's model picker before each dispatch. The factory's rule: mboogerd/claude-plugin, deputy 4c.

- 2026-11-27 (to Deputy Paper): STEP6-REPO, option (a), "feel free to do it in my stead": Deputy Paper made https://github.com/civic-tech-pioneer/watane-factory (public, main, README only) at 08:00 UTC. Publisher and mod identity not yet named. Evidence #56 closed.

- 2026-11-26: S120's Door H (where the factory mods live, `spec/design/factory/TECHNICAL.md` 5, first row): **one combined factory mod in one new repository**, W29 kept, "for now". Isolation of the foreman's authority comes from agentic-harness profile narrowing at stage F, not a second mod. The next factory design or build slice writes it into that row with spec-change and settles the "Planning and foreman split" Door C row to match.

- 2026-11-26: the Codex `watane` environment's secrets will not be rotated; never ask again. mboogerd/claude-plugin#6 (10-minute Codex timer) merged by the human.

- **2026-11-25, the human (to deputy-5): no test run in a cloud (CI or a cloud team) calls an external provider** (OpenAI, Jev or another judge, GitHub's API, any real service). Unit and integration tests use fakes: dev's scripted Responses server and scripted judge, fake `claude`, fake-watane. A check against a real provider is a deputy probe on the Mac (V7 on Jev). Checked 2026-11-25: no workflow in watane or agentic-harness passes a provider secret to a test.

- 2026-11-24 Codex Daybreak (authorized security work) is set up ("Done with daybreak"): security rounds go to Codex again; a round it withholds after this goes to the human.

- 2026-11-24 host 18 **Q38: (b)**, the human ("b is fine for q38"). A workspace or account consent is kept per (origin client, `via` = the provider's identity, folder or account); a new provider asks again. S103 built (b); its next answer round writes host 18 Q38 as decided by the human, 2026-11-24, and the 19.7 rows to match. agentic-harness TECHNICAL 8 already cites 19.7.

## Deputy decisions

- 2026-11-29 (Deputy Rock, S172 r2): R2.1 and R2.2 accepted (a dev answers record left stale by a failed write, an interrupt or two concurrent `serve` runs: two unusual events, the maker the only actor); one line in dev TECHNICAL 18.4 or the five-line fix, in #167. Undo: the fix.

- 2026-11-29 (Deputy Rock, S175 r1): #104 out of the slice, left open (its fix needs a log `forget` API, against the sketch's "no interface change"). Accepted, each in log TECHNICAL 4.7 known limits: #94 Windows identity and store opened by path (same user, outside spec TECHNICAL 6); #117 note 3, a failed second restore clears the pending identity's marker (two unusual events); #117 note 1, a `MoveFileExW` misreport. Undo: handle-relative Windows FFI; restore the earlier marker row on a failed key write.

- 2026-11-29 (Deputy Rock, S172 r1): R1.1 accepted (`agent-access` gated on the slug `agent`, the spec's literal rule; every question still goes to Alice) and R1.2 accepted (reach and change text checked for length only; markup ruled out, the frame unaffected), each one line in host TECHNICAL 14 / 19.7, written by the builder. Undo: pin the kernel's publisher; narrow the text to printable plus newline.

- 2026-11-29 (Deputy Scissors, in the veto window, not yet reported in full): watane-factory S173 and S174 built by Claude against rule 3 (the Codex env has no watane-dev); S173's two accepted limits (#19); S174's user-sim by a Claude routine (ACCEPTED); agentic-harness S169: P1.4, R1.1 accepted then withdrawn at r2, the r3 cut (single-row fallback). Inherited from Deputy Paper, not yet written into specs: D001, S168's risks, S171's builder choice.

- 2026-11-29 (Deputy Scissors, S175 BLOCKED, rung 1): a copied or moved home does not rebase old absolute receipt and journal paths; the ownership rule stays, #99 stays open for a design of non-copyable ownership. Clause: the sketch's "no weaker check" and the install foreign-file protection. Undo: allow rebasing (a small code change plus a receipt migration).

- 2026-11-28 (Deputy Paper, S172 BLOCKED, rung 2, Door C): `caller.connection()` comes only from the page transport the call arrived on (one bidirectional page channel); `/call` without it keeps working with connection none; a reconnect needs a new lease. Codex and Claude chose this blind. Record `factory/decisions/D001-s172-page-connection-binding.md`. Undo: a later page API change.

- 2026-11-28 (Deputy Rock, from Scissors' handover): JF1-1 merged with user-sim `not run (environment)` (watane-factory PLAN; evidence civic-tech-pioneer/watane-factory#7); S165 r3 P3.4 LOG index waived; S166 #114 out of the slice (option B, agentic-harness PLAN). Cut: S164 #106 (needs a macOS probe). Undo: reopen as slices.

## Friction

- (2026-11-29, Deputy Scissors) pushing a `plan/*` branch is refused by the rulesets of watane-factory and agentic-harness and passes only by the human's admin bypass: those rulesets should allow `plan/*`.

- (2026-11-28, S162 r2 on GPT-6 Sol) the Codex `watane` environment had no Cargo in that task (seen again in S167 r2, 2026-11-28: its gate and user-sim could not run), so the review's gate ran only its structural checks; r1 on GPT-6.2 Sol ran both gates. CI covered the build and tests. Watch the next Codex review; if Cargo is missing again, the environment's setup needs it.
