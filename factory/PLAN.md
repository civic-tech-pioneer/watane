# Plan

The deputy's state, and only the present (deputy skill, section 0): CI fails this file past 500
lines. History is in `factory/DONE.md`. Upkeep work is in GitHub issues labelled `upkeep` (with
`guard`, `core` or `polish`) and `flaky`. Deputy decisions past their veto window are written into
the spec that owns them; those from before 2026-11-27 wait in `factory/decisions/LOG.md` for that
(issue linked there).

## Slices

The main line: step 11, the agent layer; its next slice, JF1-1, is in flight in civic-tech-pioneer/watane-factory (its PLAN.md; routine `trig_0115fFChXSGujUeQtnujmzEk` 07:35 UTC, builder claude).
The human chose (2026-11-21, "the bridge") to build the agent layer next, driven by the collection's
product owner (watane-mods `/po`, `factory/config.toml` here; watane keeps its own foreman, agents,
check.sh and CI). The design lives in `watane-mods/agentic-harness/design/` (VISION, FUNCTIONAL,
TECHNICAL; N1 to N11 and R1 are the human's answers there). Its TECHNICAL 15 is the checklist of
watane changes the human accepted (N3); TECHNICAL 17 gives each stage its watane part and its
agentic-harness part. A stage's watane slice goes first; the agentic-harness slice that uses it
names the same interface in its sketch and fakes it until this one merges.

### S202: watane upkeep, app gate, app polish and app's old decisions (second upkeep lane)

Sketched 2026-11-29 by Deputy Scissors. Builder claude by rule 4 (Codex's cloud cannot build `app/`; Claude's runs its GUI tests under `xvfb-run -a`); rule 3 would pick codex (last two handed out: S201 codex, S200 claude). Reviewer codex. Exempt from size (upkeep). Runs beside S198 (`dev/`, `host/`) and S201 (`pkg/`, `install/`, `log/`, `dist/`); the folders are disjoint. spec-check not run: the decision lines are already decided; this only moves them. Gate scan: no human gate.

Issues, guard first: #219 (guard: `factory/check.sh` runs no `--features driver` tests for `app/`, so a red unit test passed S197's gate; add the step, under `xvfb-run -a` where GUI tests need it, or say in factory/README why it is CI-only), #218 (polish: S197's close-race regression can pass without a lost callback), #62 for `app/` only (each decision line in `factory/decisions/LOG.md` whose fact `app/`'s VISION, FUNCTIONAL or TECHNICAL owns: write it there with the spec-change skill, or delete the line when the spec already holds it; leave every other subsystem's lines in place).

Outcomes: a red `driver.rs` unit test fails `factory/check.sh` (show it once, then revert); #218's test fails when no callback is lost, or states its limit; LOG.md holds no line that `app/` owns, and each moved fact is in `app/`'s spec; the PR body lists `Fixes #219` and `Fixes #218`, and says how many #62 lines moved, were deleted and remain; CI is green on all three OSes.

Touches: `app/` (tests, and its VISION, FUNCTIONAL and TECHNICAL for the moved lines), `factory/check.sh`, `factory/README.md`, `factory/decisions/LOG.md`. Constraints: no product-code change in `app/` beyond what #218's test needs; no interface or format change; no edit in `dev/`, `host/`, `pkg/`, `install/`, `log/` or `dist/`. Protects: *guard* (#219), *core* (#62), *polish* (#218). Boundary: none touched, so no adversary.

### S198: watane upkeep, dev and host polish (upkeep lane)

Sketched 2026-11-29 by Deputy Paper. Builder codex by rule 3 (last two handed out: S197 claude, S196 codex). Reviewer claude. Exempt from size (upkeep). Runs beside S197 (`app/` only); folders disjoint. spec-check not run: no rule changes, only wording and tests reviews already proposed. Gate scan: no human gate (upkeep). Out: #99, #104, #64, #65, #77 (designs or interfaces); #192, #87, #135, #136 (wait for a recurrence with the new diagnostics); #86 (factory TECHNICAL, next).

Issues: #211 (S196 r2 polish P2.2 to P2.7: the publish timing variable in dev TECHNICAL, stale spec sentences, the version_exists `next` ordering, a unit test for the empty preview tail), #167 (S172 polish: missed dev mutants, dev TECHNICAL restart wording, host TECHNICAL 19.7 wording, r1 leftovers), #66 (the remaining dev fix and error wording, including the cache-sibling `build.reads_outside` path).

Outcomes: each item done as its review or issue says, or closed with why it is not worth doing; each missed mutant named in #167 is caught; the PR body lists `Fixes #<n>` per closed issue; CI green on all three OSes.

Touches: `dev/`, `host/` (tests and spec wording; product code only for error and fix text). Constraints: no interface or format change beyond error and fix text; no edit in `app/` (S197). Protects: *polish*. Boundary: none touched, so no adversary.

### S201: watane upkeep, the S200 design answers for pkg, install, log and dist (upkeep lane)

Sketched 2026-11-29 by Deputy Scissors. Builder codex by rule 3 (last two handed out: S200 claude, S199 codex). Reviewer claude. Exempt from size (upkeep). It builds what S200's design spike settled ([write-up](https://github.com/civic-tech-pioneer/watane/blob/63bd7f9b53b3a518f344c234d06cb6b071ef4b00/factory/spikes/S200.md), branch `slice/S200`, never merged). Each item is Door none and decided below under Deputy decisions. Runs beside S197 (`app/`) and S198 (`dev/`, `host/`); the folders are disjoint. spec-check not run: the spec lines are the write-up's, quoted there. Gate scan: no human gate.

Issues: #77 (pkg: a hidden name that vanishes while the folder is read or packed is skipped; a `changed` under `wit/` hiding the WIT checks becomes a known limit; the write-up's #77 section gives the 4.7 and 6.4 lines and the tests), #99 (install: when the receipt was written for another home, the run says so in one line before the foreign list, `--status` says it too, with no looping `Next:`; the 3.4.2 known-limit line and an INST-S scenario for a renamed home; the foreign-file check unchanged), #104 (spec lines only: dist Q12 decided as a known limit until PEERS D5, and log decision 14 records that a later forget keeps the head entry and the fork rows; close #104 as not planned with those lines).

Outcomes: a maker whose editor writes and removes `ui/.index.html.swp` during `watane-dev check` gets no refusal, while the same vanish on a non-hidden name still says `changed ... read it again`, for both read and pack (tests with the S108 hooks); a person who renamed their home sees the line naming the receipt's home, and every path stays untouched with exit 8; the spec lines are in; the PR body lists `Fixes #77` and `Fixes #99`, and #104 is closed as not planned; CI is green on all three OSes.

Touches: `pkg/` (`src/folder.rs`, `src/package.rs`, TECHNICAL 4.7 and 6.4, tests), `install/` (`install.sh`, TECHNICAL 3.4.2 and 3.9, FUNCTIONAL scenario, tests), `dist/TECHNICAL.md` (Q12), `log/TECHNICAL.md` (decision 14). Constraints: no interface or format change; no weaker check (the foreign-file check and the link check on hidden names that exist stay as they are); no edit in `app/`, `dev/` or `host/`; #64 is not in it (Door C, after S198). Protects: *core* (#77), *polish* (#99, #104). Boundary: pkg's mod read and the installer are boundaries (spec TECHNICAL 6). The adversary runs.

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

- 2026-11-29 (via the human's sync session): **CI pin: option (b), a release.** PR #185 bumps watane to 0.1.1 (Fixes #78); once it merges, the sync session tags v0.1.1 and pushes the watane-mods template bump (branch `ci/watane-dev-v0.1.1`). No parallel release. watane-factory S176 resumes once the template is synced there. The rulesets of watane-factory and agentic-harness now allow `plan/*` pushes.

- 2026-11-28 (to Deputy Paper): **JF1-ADOPT, yes to both**: civic-tech-pioneer/watane-factory adopted into the collection (adopt.sh, c32ad56 there; a `[watane-factory]` row in the local watane-mods `projects.toml`), mod slug `factory`, signed with the human's own maker identity. watane-factory is in the Codex `watane` environment since 2026-11-28 ~07:44 UTC (Deputy Paper); its setup script does not install watane-dev (not yet asked). JF1-1 is in flight there (its own PLAN.md).

- 2026-11-28: **Codex runs on GPT-6 Sol, not GPT-6.2 Sol** ("this is the way forward"). OpenAI's Daybreak troubleshooting page: GPT-6.2 Sol and Astra stay on standard safeguards under Daybreak Blue; GPT-6 Sol and Luna get its reduced refusals. GPT-6.2 Sol withheld S162 r2 ("This content can't be shown"); the same brief on GPT-6 Sol came through (approve). Pick it in the composer's model picker before each dispatch. The factory's rule: mboogerd/claude-plugin, deputy 4c.

- 2026-11-27 (to Deputy Paper): STEP6-REPO, option (a), "feel free to do it in my stead": Deputy Paper made https://github.com/civic-tech-pioneer/watane-factory (public, main, README only) at 08:00 UTC. Publisher and mod identity not yet named. Evidence #56 closed.

- 2026-11-26: S120's Door H (where the factory mods live, `spec/design/factory/TECHNICAL.md` 5, first row): **one combined factory mod in one new repository**, W29 kept, "for now". Isolation of the foreman's authority comes from agentic-harness profile narrowing at stage F, not a second mod. The next factory design or build slice writes it into that row with spec-change and settles the "Planning and foreman split" Door C row to match.

- 2026-11-26: the Codex `watane` environment's secrets will not be rotated; never ask again. mboogerd/claude-plugin#6 (10-minute Codex timer) merged by the human.

- **2026-11-25, the human (to deputy-5): no test run in a cloud (CI or a cloud team) calls an external provider** (OpenAI, Jev or another judge, GitHub's API, any real service). Unit and integration tests use fakes: dev's scripted Responses server and scripted judge, fake `claude`, fake-watane. A check against a real provider is a deputy probe on the Mac (V7 on Jev). Checked 2026-11-25: no workflow in watane or agentic-harness passes a provider secret to a test.

- 2026-11-24 Codex Daybreak (authorized security work) is set up ("Done with daybreak"): security rounds go to Codex again; a round it withholds after this goes to the human.

- 2026-11-24 host 18 **Q38: (b)**, the human ("b is fine for q38"). A workspace or account consent is kept per (origin client, `via` = the provider's identity, folder or account); a new provider asks again. S103 built (b); its next answer round writes host 18 Q38 as decided by the human, 2026-11-24, and the 19.7 rows to match. agentic-harness TECHNICAL 8 already cites 19.7.

## Deputy decisions

- 2026-11-29 (Deputy Scissors, S198 question, rung 1): #66's cache-sibling path stays open as a known limit. There is no source provenance (S198's sketch rules out a format change), and no guessed maker path. One known-limit line goes in dev TECHNICAL, and #66 stays open for that item. Clause: deputy skill 4, rulings narrow. Undo: a slice that stores provenance.

- 2026-11-29 (Deputy Scissors, S200 design spike, rung 1, each Door none): #104 is a known limit until PEERS D5 (dist Q12; log decision 14 records that a forget keeps the head and the fork rows; the option that deletes everything would weaken "Forks are found and kept" and is H). #99 is a known limit, with a line naming the receipt's home (install 3.4.2; rebasing the receipt is H, because a copied receipt could replace a person's own file, INST-S-35). #77: a vanished hidden name is skipped in read and pack (pkg 4.7 and 6.4; hidden content is never packed, and a name that is gone holds no link). Built as S201. Undo: the spec lines, and two match arms in pkg.
- 2026-11-29 (Deputy Scissors, S200, open, Door C): #64, a preview's install re-enables each mod it installs (host preview path, dev 9.3 step 4; W5: a preview asks nothing). Rung 2 deliberation before the build, which waits for S198 (`host/`, `dev/`). Not yet decided.

- 2026-11-29 (Deputy Scissors, S197, rung 1): on agentic-harness#115, (c): the consent window keeps the exact grant first and #115 closes as not planned. A rewording built on S197 was breached twice by the adversary; the alternatives were a dist format rule or a visual-only defence, at the consent boundary (spec TECHNICAL 6), for a polish item. Clause: deputy skill 4, rulings narrow. Undo: a slice takes the dist rule and the two-element layout.
- 2026-11-29 (Deputy Paper, S196 r2, rung 1): the lead approved but user-sim REJECTED the `--push` lookup handover. The merge was held and only P2.1 went back (a merge needs user-sim ACCEPTED); P2.2 to P2.7 went to #211. Undo: none needed (fixed in 91f3d091).

- 2026-11-29 (Deputy Rock, S190 r1/r2, rung 1): accepted under one known-limit line in dev TECHNICAL 2.3: text mode does not escape Unicode format or bidi characters (R1.1), a name can wrap to look like a separate line in a terminal (R2.1), and a text rerun of a path or argument holding an escaped newline is not the same value; JSON keeps it exact (R1.2, R2.2). None adds a line, which is #201's outcome. Undo: escape Cf; `$'...'` quoting.
- 2026-11-29 (Deputy Rock, S193, rung 1): delivered as diagnostics only, from its sketch ("if the cause needs a macOS failure log, add the diagnostics"); #135 and #136 stay open, the 20-run outcome waived (no cloud runs the app tests on macOS). Undo: a cause-level fix after the next recurrence.
- 2026-11-29 (Deputy Scissors, rung 1): S185 merged with R2.1 accepted: a text-mode rerun can keep `--json` when prose before it holds an unbalanced quote; the command still runs correctly (format flag only; S185 protects polish). Recorded as #199. Undo: the red test in PR #195 r2.
- 2026-11-29 (Deputy Scissors, rung 1): #201, text output escapes control characters in mod-supplied text; JSON unchanged. Clause: dev TECHNICAL text-mode rule; the maker agent reads text output. Undo: drop the escape.

- 2026-11-29 (Deputy Rock, S185, rung 1): #89 keeps `internal` for a removal timeout; a busy-mod error code is a later interface slice (Door C), #89 stays open. S185 may touch `app/ui/app.js` for #90 only. Clause: the sketch's "no interface or error-code change". Undo: the interface slice.
- 2026-11-29 (Deputy Rock, S182 r1): accepted as out of scope (spec TECHNICAL 6, Not protected, same-user attacker): the installer's checksum "got" line can show control bytes from a locally replaced checksum tool. Undo: filter that line through show_err.
- 2026-11-29 (Deputy Scissors, S181 merge): accepted, each needing a scheduling race, two invalid inputs together, or a same-user attacker (spec TECHNICAL 6 "Not protected"): net light.rs single-flight test bounded by 3 s, not an exact signal; dev check's early return on a host-WIT link hides a second hidden-folder finding; dev check's metadata-to-open race. P1.1 filed as #182; #63 closed not planned. Undo: an exact test signal; collect both findings; open by handle.
- 2026-11-29 (Deputy Scissors, agentic-harness S180 r2, stalled): F2.2 fixed narrowly (held input dropped at every turn end); F2.1 accepted as a known limit (a Stop can leave one row "Allowed" after a short allow raced its ask; the call never runs), agentic-harness TECHNICAL 18.6. User-sim by source review (no watane-dev in the cloud). Undo: link a short decision to its ask.
- 2026-11-29 (Deputy Scissors, watane-factory S176 r3): accepted the transient transcript-read failure right after a reload (TECHNICAL 1.2); S176 held with no further rounds until the CI pin moves. Undo: retry the read.

- 2026-11-29 (Deputy Scissors, S177 merge): S177's two adversary RISK notes (raw tool stderr, unchecked SHA256SUMS field) need a checksum-matched release, outside the Install row's attacker: accepted as out of scope, hardening filed as #178. Undo: fix #178.

- 2026-11-29 (Deputy Rock, S172 r2): R2.1 and R2.2 accepted (a dev answers record left stale by a failed write, an interrupt or two concurrent `serve` runs: two unusual events, the maker the only actor); one line in dev TECHNICAL 18.4 or the five-line fix, in #167. Undo: the fix.

- 2026-11-29 (Deputy Rock, S175 r1): #104 out of the slice, left open (its fix needs a log `forget` API, against the sketch's "no interface change"). Accepted, each in log TECHNICAL 4.7 known limits: #94 Windows identity and store opened by path (same user, outside spec TECHNICAL 6); #117 note 3, a failed second restore clears the pending identity's marker (two unusual events); #117 note 1, a `MoveFileExW` misreport. Undo: handle-relative Windows FFI; restore the earlier marker row on a failed key write.

- 2026-11-29 (Deputy Rock, S172 r1): R1.1 accepted (`agent-access` gated on the slug `agent`, the spec's literal rule; every question still goes to Alice) and R1.2 accepted (reach and change text checked for length only; markup ruled out, the frame unaffected), each one line in host TECHNICAL 14 / 19.7, written by the builder. Undo: pin the kernel's publisher; narrow the text to printable plus newline.

- 2026-11-29 (Deputy Scissors, in the veto window, not yet reported in full): watane-factory S173 and S174 built by Claude against rule 3 (the Codex env has no watane-dev); S173's two accepted limits (#19); S174's user-sim by a Claude routine (ACCEPTED); agentic-harness S169: P1.4, R1.1 accepted then withdrawn at r2, the r3 cut (single-row fallback). Inherited from Deputy Paper, not yet written into specs: D001, S168's risks, S171's builder choice.

- 2026-11-29 (Deputy Scissors, S175 BLOCKED, rung 1): a copied or moved home does not rebase old absolute receipt and journal paths; the ownership rule stays, #99 stays open for a design of non-copyable ownership. Clause: the sketch's "no weaker check" and the install foreign-file protection. Undo: allow rebasing (a small code change plus a receipt migration).

- 2026-11-28 (Deputy Paper, S172 BLOCKED, rung 2, Door C): `caller.connection()` comes only from the page transport the call arrived on (one bidirectional page channel); `/call` without it keeps working with connection none; a reconnect needs a new lease. Codex and Claude chose this blind. Record `factory/decisions/D001-s172-page-connection-binding.md`. Undo: a later page API change.

- 2026-11-28 (Deputy Rock, from Scissors' handover): JF1-1 merged with user-sim `not run (environment)` (watane-factory PLAN; evidence civic-tech-pioneer/watane-factory#7); S165 r3 P3.4 LOG index waived; S166 #114 out of the slice (option B, agentic-harness PLAN). Cut: S164 #106 (needs a macOS probe). Undo: reopen as slices.

## Friction