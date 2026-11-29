# Plan

The deputy's state, and only the present (deputy skill, section 0): CI fails this file past 500
lines. History is in `factory/DONE.md`. Upkeep work is in GitHub issues labelled `upkeep` (with
`guard`, `core` or `polish`) and `flaky`. Deputy decisions past their veto window are written into
the spec that owns them; those from before 2026-11-27 wait in `factory/decisions/LOG.md` for that
(issue linked there).

## Deputy handover

From Deputy Scissors to Deputy Rock, 2026-11-29 ~01:10 UTC, at 3 merges (watane-factory S173, S174; agentic-harness S169). One watcher over all three repositories: `watane-mods/factory/scripts/watch-all.sh <state> <600 while a Codex task runs, else 1800> civic-tech-pioneer/watane civic-tech-pioneer/agentic-harness civic-tech-pioneer/watane-factory`; stopped. Codex: each new task resets the model chip to GPT-6.2 Sol; click the chip (664,560 on an 800x600 frame), then the model name (612,494), type "GPT-6 Sol", pick it by its `find` ref, Escape, check the chip, then type in "Do anything". Review briefs: the header plus `review-lead.md` verbatim (typed with `computer type`; newlines do not submit).

- **watane S172** (F-P2; builder codex, task https://chatgpt.com/local/6b0b3077-1438-83eb-8288-6a8bba68207d; reviewer claude; PR #145). CI went red on macOS (app journey, F0.ci), fixed at a804e56e, all green. **Claude review r1** routine `trig_01BcHgKbCEYdo8gR1paCdZ4X` 23:52 UTC (adversary runs: consent boundary; judged against D001). Next: on its verdict, answer or merge; its merge unblocks S170.
- **watane S175** (upkeep; builder codex, task https://chatgpt.com/local/6b0b6d5e-9f7c-83ed-961f-1b7ee7d7a07e; reviewer claude; PR #153). DELIVERED 90112637; CI was running at handover. Next: CI all done and green, then Claude review r1 (routine, as S172's). Watch: #94 (guard) is closed by recording the Windows half as a known limit in log TECHNICAL 4.7, not by a fix; the review weighs that. #99 out of the slice by a deputy decision (below).
- **agentic-harness S170** (F-P3; builder claude, routine `trig_01S7VrSyiU9t6yQ8VpkZ6kGQ`; reviewer codex; PR #158). r1 `VERDICT: approve` 0/3, user-sim REJECTED only because AGT-J7's real-host run waits on S172. Held, no more rounds. After S172 merges: a Claude routine (one writer: check the old routine's session is idle) merges main into slice/S170 and runs AGT-J7 on the real host; then merge, P1.1 to P1.3 as `upkeep` `polish` issues, and accept the race risk (manager.ts:123) into TECHNICAL 14 Not protected.
- **Lanes (3 of 4): watane-factory is free.** JF1-2b (the implementer session) waits on stage F's merge (S170, S172) and on checking JF1's implementer path (watane-factory TECHNICAL 6: the Claude shell path needs the shell provider and grant and the V27 disposition; N5 = (a)): treat "waits on V27" as a claim, check it before parking. Candidates now: agentic-harness upkeep (#162 guard, kernel/src only; #112; #102 is console/, S170's) or watane-factory #24 (polish only).
- **Report to the human: sent in chat** turn by turn. Deputy decisions in the veto window: watane-factory S173 and S174 builder claude against rule 3 (Codex env has no watane-dev); S173's two accepted limits (#19, written by S174); S174's user-sim run by a Claude cloud routine (`trig_01UdgtctPvoeNaGddmDuFVvn`, ACCEPTED) after Codex's could not run; agentic-harness S169: P1.4 (#112, #102 out), R1.1 accepted then withdrawn at r2 (its bound was false), the r3 cut (single-row fallback); watane S175: #99 kept (no rebase of a copied home). Inherited from Deputy Paper, not yet written into specs: D001, S168's risks, S167's limits (#142, now written by S175), S171's builder choice.
- **Friction:** pushing a `plan/*` branch is refused by the rulesets of watane-factory and agentic-harness and passes only by the human's admin bypass ("Bypassed rule violations"): the rulesets should allow `plan/*`. The Codex `watane` environment has no watane-dev for watane-factory: its user-sims cannot run (S174 needed a Claude routine); an account setting.

## Slices

The main line: step 11, the agent layer; its next slice, JF1-1, is in flight in civic-tech-pioneer/watane-factory (its PLAN.md; routine `trig_0115fFChXSGujUeQtnujmzEk` 07:35 UTC, builder claude).
The human chose (2026-11-21, "the bridge") to build the agent layer next, driven by the collection's
product owner (watane-mods `/po`, `factory/config.toml` here; watane keeps its own foreman, agents,
check.sh and CI). The design lives in `watane-mods/agentic-harness/design/` (VISION, FUNCTIONAL,
TECHNICAL; N1 to N11 and R1 are the human's answers there). Its TECHNICAL 15 is the checklist of
watane changes the human accepted (N3); TECHNICAL 17 gives each stage its watane part and its
agentic-harness part. A stage's watane slice goes first; the agentic-harness slice that uses it
names the same interface in its sketch and fakes it until this one merges.

### S172: stage F, watane's half: a client mod asks for a profile (F-P2, main line)

Sketched 2026-11-28 by Deputy Paper. Builder codex by rule 3 (last two handed out: S171 claude, S170 claude); reviewer claude. In flight (cloud, builder codex, Codex task https://chatgpt.com/local/6b0b3077-1438-83eb-8288-6a8bba68207d on GPT-6 Sol, 19:55 UTC). BLOCKED 19:57 UTC (page connection binding), answered 21:35 UTC at rung 2 (D001) as a follow-up on the same task. DELIVERED 30c4b622 (PR #145 out of draft); CI red on test (macos-26) only: app `manage::ac1_manage_calls_settle_across_grant_notification` times out waiting for the mod-manager page (the builder could not run the app suite); sent to the same Codex task as F0.ci 23:20 UTC. Review r1 (Claude) after its green push.

Story: a client mod asks to use one of Alice's agent profiles; watane asks Alice in its own consent window, with the app's words for each of the three kinds, and she allows or denies; the manager's lease shows "End". This is agentic-harness TECHNICAL 17 row F-P2, the accepted S151-H contract of its section 15: `agent-access`, `caller.connection`, the three kinds of `Confirm::consent`, the app's words and the lease's "End", dev's fake answers.

Outcomes: agentic-harness case 85 (the refusal with no access set) on the real host; Alice sees each of the three questions in the app and her answer reaches the caller; `watane-dev` answers the questions with fakes for a mod's tests; a mod that did not import `agent-access` cannot ask; `factory/check.sh` and CI green.

Touches: `host/`, `app/`, `dev/`, `pkg/`, their `TECHNICAL.md`. Interfaces: `agent-access` and `caller.connection` exactly as agentic-harness TECHNICAL 15 writes them (agentic-harness S170 builds against them beside this slice); a change goes back to the deputy as `BLOCKED`. Constraints: leave `host/src/agent/claude/` and `dev/src/bin/fake-claude.rs` alone (another session has uncommitted work there on the Mac). Boundary: consent, so the adversary runs. spec-check not run: S151's reviewed design and the human's S151-H answer.

### S175: watane upkeep outside S172's folders (upkeep lane)

Sketched 2026-11-29 by Deputy Scissors. Builder codex by rule 3 (last two handed out: watane-factory S174 claude, S173 claude); reviewer claude. In flight (cloud, builder codex, Codex task https://chatgpt.com/local/6b0b6d5e-9f7c-83ed-961f-1b7ee7d7a07e on GPT-6 Sol, 00:20 UTC). BLOCKED 00:40 UTC on #99 (rebase a copied home's absolute paths?); answered: keep the ownership rule, #99 out of the slice and left open (Deputy decisions). Exempt from size (upkeep). spec-check not run: the spec edits only record limits reviews already accepted.

Issues, guards first: #117 and #94 (log, Windows: decide each of #117's three notes, fix or one line in log TECHNICAL 4.7's known limits; #94's Windows half by handle, or a known limit with why), then #104 (log), #99 (install: the copied or renamed home; check first, close with evidence if it already holds), #118 (dist TECHNICAL 5.5), #142 (net TECHNICAL 5.9). Outcomes: each issue's check (its test red before the fix, or for a spec item the line it names); a Windows behaviour is checked by CI's windows job; `factory/check.sh` and CI green; the PR body lists `Fixes #n` per issue it closes.

Touches: `log/`, `install/`, `dist/` (TECHNICAL only), `net/` (TECHNICAL only). Constraints: no file S172 edits (`host/`, `app/`, `dev/`, `pkg/`); no interface change; no weaker check (a guard that turns out to need one is `BLOCKED`). Protects: *guard* (#117, #94), *polish*. The host and app flakes (#136, #135, #87, #85) wait until S172 merges.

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

- 2026-11-29 (Deputy Scissors, S175 BLOCKED, rung 1): a copied or moved home does not rebase old absolute receipt and journal paths; the ownership rule stays, #99 stays open for a design of non-copyable ownership. Clause: the sketch's "no weaker check" and the install foreign-file protection. Undo: allow rebasing (a small code change plus a receipt migration).

- 2026-11-28 (Deputy Paper, S172 BLOCKED, rung 2, Door C): `caller.connection()` comes only from the page transport the call arrived on (one bidirectional page channel); `/call` without it keeps working with connection none; a reconnect needs a new lease. Codex and Claude chose this blind. Record `factory/decisions/D001-s172-page-connection-binding.md`. Undo: a later page API change.

- 2026-11-28 (Deputy Rock, from Scissors' handover): JF1-1 merged with user-sim `not run (environment)` (watane-factory PLAN; evidence civic-tech-pioneer/watane-factory#7); S165 r3 P3.4 LOG index waived; S166 #114 out of the slice (option B, agentic-harness PLAN). Cut: S164 #106 (needs a macOS probe). Undo: reopen as slices.

## Friction

- (2026-11-28, S162 r2 on GPT-6 Sol) the Codex `watane` environment had no Cargo in that task (seen again in S167 r2, 2026-11-28: its gate and user-sim could not run), so the review's gate ran only its structural checks; r1 on GPT-6.2 Sol ran both gates. CI covered the build and tests. Watch the next Codex review; if Cargo is missing again, the environment's setup needs it.
