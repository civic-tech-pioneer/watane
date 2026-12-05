

### S244: upkeep: S242 follow-ups, the macOS egress self-test time, the macOS sandbox TLS cut

Sketched 2026-12-01 13:30 UTC by Deputy Rock. Builder claude (rotation: S242 and S243 were codex), reviewer codex. Upkeep lane; exempt from size. Its outcomes are each issue's check. spec-check: not run (upkeep; its one spec edit is the wording #309 gives).
Issues, guards first: #262 (core: HTTPS to a listed domain inside the macOS shell-grant sandbox fails certificate verification; find the cause on `probe (macos-26)`; if the fix needs a host change outside the shell grant, say so in the PR and leave the issue open with the finding), then #308 (pin the per-case arrival check and the exact request target), #310 (the removed-machine test must not pass on a slow runner), #294 (the macOS egress self-test time: bring it back near the 77 s it took at S235 r1, or record why not on the issue), #309 (PEERS.md:338 wording). The PR body lists `Fixes #n` for each it fixes.
Touches: `.github/scripts/`, `.github/workflows/` (the probe job), `net/tests/it/sync.rs`, `spec/PEERS.md`, the shell grant's sandbox settings in `host/` only if #262 needs them. Not `app/`, `pkg/`, `dev/` (S241). #302-#304 wait for S241 (`app/TECHNICAL.md`).
Mac-only checks: #262 and #294 run in CI's `probe (macos-26)`.

Digest: upkeep: the macOS egress self-test back from 441 s to 16 s (#294, no reverse DNS), the S242 probe and test pins (#308, #310), PEERS wording (#309); #262 (TLS inside the macOS sandbox) diagnosed and left open for the human (loosening trustd access). Builder claude, reviewer codex; 1 round (r1 0/1). Polish and R1.2 in the issue filed at merge. Merged #316 2026-12-01 ~15:50 UTC (squash 14725682).

### S247: upkeep: app follow-ups from S238 and S241, the judge mark's narrowed meaning, the probe's exit label

Sketched 2026-12-01 ~15:55 UTC by Deputy Rock. Builder claude (rule 3: S245 and S246 were codex), reviewer codex. Upkeep lane; exempt from size. Its outcomes are each issue's check. spec-check: not run (upkeep; the spec edits are the wording #304 and #314 give).
Issues: #314 (spec: the `judge = true` mark is for the one mod that keeps a judge key, the human's D005 narrowing; pkg 4.2, app 19.4 and 16 Q13; `watane-dev check` JSON reports the mark; the AGENTS.md that `watane-dev new` writes says it is for the key holder only), #313 (judge key section tests and words for a non-Claude mod), #302, #303 (the plan diagnostic and `{plan:null}` asserts), #304 (app 19.1 step 5 records the accepted claim-name diagnostic), #317 (the probe's curl exit label; record the listener race in host 19.3). The PR body lists `Fixes #n` for each it fixes.
Touches: `app/` (judge section, chatgpt sign-in tests), `pkg/TECHNICAL.md` 4.2, `app/TECHNICAL.md` 19.1, 19.4 and 16, `dev/` (check JSON and the `new` template's AGENTS.md), `.github/scripts/s220-claude-probe.py`, `host/TECHNICAL.md` 19.3. #262 is S266.
Done 2026-12-01 ~20:20 UTC, PR #320 (rebase). Makers read that `judge = true` is for the one mod that keeps the judge key, and the app judge and ChatGPT sign-in paths are tested at their commands. Builder claude, reviewer codex; r1 0/3 (deputy ruled 3 blocking on user-sim REJECTED), r2 0/0 approve, user-sim ACCEPTED. ~4.5 h in flight (macOS runner cancels).

### S266: fix #262: a sandboxed command on macOS reaches a listed HTTPS domain

Sketched 2026-12-01 ~20:25 UTC by Deputy Rock, on the human's answer (option 1, Human answers). Builder codex (rule 3: S249 codex, S265 claude), reviewer claude. Small on purpose: a guard fix the human chose that unblocks web access for agents with a shell grant. spec-check: not run (the spec edits are the answer's corrections to host 19.3).
Root cause (the sync session, reproduced on the Mac with sandbox-exec): Apple's curl checks `/etc/ssl/cert.pem` (123 roots, lacks e.g. "SSL.com TLS ECC Root CA 2022", example.com's root), then falls back to the system trust store through the mach service `com.apple.TrustEvaluationAgent` (not trustd), which the Claude Code Seatbelt profile does not allow. Allowing only that service gives 200; trustd, trustd.agent, SecurityServer, securityd.xpc or ocspd do not.
Outcomes:
1. On macOS, a sandboxed `Bash` command in a shell grant with a non-empty `allowedDomains` completes `curl https://example.com/` (verification on) with 200: the S220 probe's `listed curl` over https, unchanged (CI `probe (macos-26)`; Fixes #262).
2. The keychain, outside-read and unlisted-fetch refusals of the same probe still hold.
3. With `allowedDomains` empty the sandbox settings carry no extra mach lookup.
4. Adversary case: a trust evaluation (AIA or OCSP fetch) makes no request to a host outside the list; if it does, host 19.3 records it as a known residual the user granted (the human: "we can always narrow down the security later on").
Change: the host adds `sandbox.network.allowMachLookup: ["com.apple.TrustEvaluationAgent"]` to the sandbox settings it writes only when `allowedDomains` is non-empty (`host/src/agent/claude/launch.rs:286`, `run.rs:232`). Correct host TECHNICAL 19.3 and the #316 wording, which name trustd as the cause. Undo: remove that one line.
Touches: `host/src/agent/claude/`, `host/TECHNICAL.md` 19.3, `.github/scripts/s220-claude-probe.py`. (S247 merged.)
Mac-only: outcomes 1, 2, 4 run in CI `probe (macos-26)`.
Done 2026-12-02 ~00:05 UTC, PR #326 (rebase, 7925a140). On macOS a sandboxed command with a listed domain reaches it over HTTPS (curl 200); the keychain, outside-read and unlisted refusals still hold. Builder codex, reviewer claude; r1 1/0, r2 1/2 (stalled: the egress probe was vacuous), r3 0/0 approve. Outcome 4 by its fallback: AIA/OCSP fetches by com.apple.TrustEvaluationAgent to any host a certificate names are an unmeasured accepted risk (host 19.3, spec 6; deputy ruling, human may veto). ~3.5 h in flight.

### S267: watane's release ships a Linux build of its command-line programs, so mod gates run on Linux

Sketched 2026-12-01 ~20:25 UTC by Deputy Rock, on the human's answer (Human answers, 2026-12-01 ~20:20). Builder codex (rule 3: S265 claude, S266 codex; Codex builds two in three), reviewer claude. Small on purpose: a fix that unblocks every mod slice in flight, whose macOS gates GitHub cancels unrun (no arm64 runner acquired after ~15 min, "capacity constraints"; system-one S246 and attitudes#32 three times each on 2026-12-01).
Outcomes:
1. A release tag publishes, beside the unchanged `aarch64-apple-darwin` archive, an `x86_64-unknown-linux-gnu` archive with `watane`, `watane-dev` and `watane-node` (no app bundle) and its line in `SHA256SUMS`; built on `ubuntu-latest`.
2. On a fresh `ubuntu-latest`, that archive's `watane-dev` runs a mod's gate as the mod repos' `factory-ci` does: `watane-dev doctor`, then a mod's contract tests (`watane-dev test`), on one of the collection's mods (attitudes) checked out at main.
3. The macOS release and `install.sh` behave as before (the smoke install in a fresh home still runs on macOS); `install.sh` stays macOS only unless supporting Linux is free.
4. A tag v0.1.3 is cut once merged (needs the human's approval in the `release` environment, Waiting on the human).
Touches: `.github/workflows/release.yml`, `install/package.sh` (target handling), `install/TECHNICAL.md` (the release's contents). Not `host/`, not the probe (S266).
After it: the factory-ci template in watane-mods `factory/` moves the code gate to `ubuntu-latest` with the Linux archive (a factory change the human approved), copied to each mod repo.
Done 2026-12-02 ~02:40 UTC, PR #327 (rebase, 15457116). A release now also ships an x86_64 Linux archive of watane, watane-dev and watane-node, so mod gates can run on ubuntu-latest; the macOS release and install.sh are unchanged. Builder codex, reviewer claude; r1 1/3, r2 1/2 (stalled), r3 0/2 approve but the adversary breached (a lone CR hid a job, a regression), r4 0/0 approve (lone CR, NEL, LS, PS refused). Deliberate YAML text hiding is a recorded limit (install TECHNICAL 10). Outcome 4: release PR #336 (0.1.3), then the tag waits on the human's approval in env 'release'. ~6 h in flight.

### S270: a mod re-emits another mod's event to its own page, pinned by a contract test; plus host upkeep (Initiative part: collective-stack / P10: done)

Sketched 2026-12-02 ~02:15 UTC by Deputy Rock. Builder codex (rule 3: S268 Claude, S269 Codex; Codex builds two in three), reviewer claude. P10 alone is small, so the watane upkeep that touches none of S267's files rides with it.
Ledger: https://github.com/civic-tech-pioneer/watane-mods/blob/main/initiatives/collective-stack.md (c68eed6). Part P10, verbatim:
| ST1 | watane | P10: a contract test provider event -> importer subscription -> importer's own event -> importer page, on two fixture mods; a note in host TECHNICAL 16 (Provides) naming the re-emit pattern. No host code. | owns "a runtime that connects mods through typed interfaces" | none | no | agreed, ready | |
Story ST1 (its other parts P1, P2, P9, P12 are done: attitudes, rating S248, agentic-harness): this is ST1's last part.

Outcomes:
1. A contract test with two fixture mods: the provider emits an event, the importer's subscription receives it, the importer emits its own event, and the importer's page receives that; the importer's page never subscribes to the provider directly. It runs in the host's integration tests and with `watane-dev test`.
2. host TECHNICAL 16 (Provides) names the re-emit pattern for mod makers, citing the test. No host code changes for P10.
3. #319: host TECHNICAL states whether calls into one mod instance are serialized (from the code as it is), and a test pins it; if calls can interleave, the section says so for mod makers.
4. Flakes #315, #323, #329, #330, #331, #332, #333: each fixed at its cause, or closed with the commit that fixed it on main; `Fixes #<n>` for each in the PR body.

Touches: `host/tests/` and its fixture mods, `host/TECHNICAL.md` (16 and the section on calls into a mod), the flaky tests' own files (`net/` causes, `app/` manager, `dev/` fake claude, `claude_bin`). Not `install/` or `.github/workflows/release.yml` (S267).
Interfaces: none new; the host's event and subscription contract as it is.
Constraints: no host behaviour change for P10; a flake fix that needs one names the guard it protects.
Done 2026-12-02 ~02:58 UTC, PR #335 (rebase, 12ddd934). A mod re-emits another mod's event to its own page: the host integration test pins the full beacon -> follow -> page path, a single-mod watane-dev contract pins the importer's delivery and re-emission, and host TECHNICAL 16 names the re-emit pattern; host upkeep #315, #319, #323, #329-#333 rode along. Builder codex, reviewer claude; one BLOCKED (composite coverage, deputy ruling), r1 0/4 approve. Polish #337-#340. ~2.5 h in flight.

### S275: the app in Drift, the house style (F-LOOK-1, F-LOOK-4 for the app)

Sketched 2026-12-01, renumbered and handed out 2026-12-02 after #322 merged (cb28f194), by the deputy session the Drift session started. Builder claude (cloud), reviewer codex. Main line paused for one design slice; the human chose Drift on 2026-12-01 (`spec/LOG.md`), and PR #322 put it in the mod template only. The four UI mods restyle in their own repos (agentic-harness S261, attitudes S262, watane-factory S263, blog-based S264).
Story: Alice opens watane in light and in dark. Library, details, Find, Updates, Settings and the first start look like the mods she makes (Drift: aurora ground, glass cards with a lit top edge and a 15% glow, Geist and Space Mono, 12 px cards, 8 px controls). When a mod asks for a grant, the consent view looks unlike anything a mod can draw.
Outcomes:
1. `app/TECHNICAL.md` 5.3 designs it: 5.3.1's token table becomes Drift's tokens and values (the source is `dev/template/ui/drift.css`, dev TECHNICAL 4.2; app 5.3.1 cites it and names only what the app adds), type, shapes and parts of each view in Drift; the CSP stays `style-src 'self'` with no `@import` and no other-origin URL. The app copies the template's fonts (`dev/template/ui/fonts/`: `Geist.woff2`, `SpaceMono-Regular.woff2`, `SpaceMono-Bold.woff2` and both OFL texts) under `app/ui/fonts/` and mirrors the same-origin `@font-face` rules at the top of `drift.css`; the UX and accessibility rules are that file's header comment. The app's entry in `spec/TECHNICAL.md` 9 goes in the same change.
2. `app/ui/style.css` restyles every view: Library tiles as glass cards with glow, details panel, Find, Updates, Settings, first start, the header mark. Reduced motion stops the aurora; reduced transparency makes every surface solid (F-LOOK-3). 32 px targets, visible focus, no state by colour alone (F-LOOK-2).
3. The consent view (`consent.html`, 5.2) gets the reserved treatment: solid surface (no glass, no aurora), an ink double ring, the consent mark in the mono face. No class that a mod's `drift.css` offers reproduces it, and the app's sheet keeps its consent rules under selectors only `consent.html` uses.
4. `app/tests/it/static_style.rs` checks the new token table, and a contrast check like `dev/tests/it/drift.rs` (text 4.5:1, control edges and focus 3:1, secondary text on glass over each aurora colour) runs on the app's tokens in both themes.
5. Screenshots of each view, light and dark, in `spec/design/manager/screens/` as `<view>-app-{light,dark}.png`, replacing S84's app shots (the design boards stay as they are): rendered with a headless Chromium on `app/ui/index.html` and `consent.html` with a stub `window.__TAURI_INTERNALS__.invoke` that returns sample data (a scratch harness, not committed). The deputy compares them with the Drift design page itself before merging.
Touches: `app/ui/fonts/` (new), `app/TECHNICAL.md` 5.2, 5.3, `app/ui/style.css`, `app/ui/consent.html`, `app/ui/index.html` (markup only if a class is missing), `app/tests/it/static_style.rs` and a new `app/tests/it/<contrast>.rs`, `spec/TECHNICAL.md` 9, `spec/design/manager/screens/`. `app/ui/app.js` only if a class must be added. S274 touches other `app/` tests; `app/tests/it/main.rs` only gains a line at its end.
Leaves out: mod windows; the menu (stage I) beyond its tokens.
Done 2026-12-02 ~08:45 UTC, PR #345 (rebase). Every view of the app is in Drift in light and dark (Geist and Space Mono shipped under `app/ui/fonts/`); the consent view keeps its own solid look under `html.consent-view` with an ink double ring and the mark in mono. Builder claude (cloud), user-sim ACCEPTED after 2 rounds, adversary HELD. The deputy's screenshot check sent back three gaps (Settings cards misaligned, uneven headings, see-through drop view), fixed in S275-fix3. Decisions: the app adds only `--accent-weak`, `--warn-bg`, `--danger-bg` to Drift's tokens; app 5.2 says the consent look is a cue and the mark is the proof. Adversary RISK for the human: the consent mark is 2 words of 64 (4096 values), and F-APP-4's anti-imitation now rests on it alone. Friction: a cold cloud build took over 2 h; the S84 screenshot harness was not kept. ~2 h in flight.

### S274: upkeep: the S270 polish (#337 to #340)
Sketched 2026-12-02 ~06:00 UTC by Deputy Scissors. Upkeep lane (watane has no slice in flight); exempt from the size rule. Builder codex (rule 3: S272 codex, S273 claude), reviewer claude. spec-check: spec-lint 0 errors on the diff since 12ddd934 (S270), no spec item changed since, 0 pairs judged.
Outcomes (each issue's check; the PR body lists `Fixes #<n>`, or the team closes an issue already fixed on main with its commit):
1. #338 (core, first): the fake_claude unknown request_id test fails within a bounded time instead of hanging.
2. #337: the app manager test uses `support::manage::no_window` instead of a duplicate.
3. #339: host TECHNICAL 6.6 step 2 says only what the code serializes; the lock wait counts against wall time, as the code does.
4. #340: host TECHNICAL 16's re-emit note names the pattern without planning prose.
Touches: `host/` (TECHNICAL 6.6 and 16, the fake_claude test), `app/` tests, `tests/` support. No interface change.
Digest: upkeep after S270 (#337-#340): the fake-claude regression fails instead of hanging, the manager test uses the shared helper, host TECHNICAL 6.6 and 16 match the code. Builder codex, reviewer claude; r0 rustfmt fix, r1 0/1 approve; merged 2026-12-02 ~06:45 UTC (PR #342), ~40 min in flight. Polish -> issue.

### S295: upkeep: the gui_shell timer flake (#346) and the S274 leftover (#344)
Upkeep, builder Codex (cloud), reviewer Claude. Small by design: a guard on `main` (upkeep lane, exempt from the size rule).
- **#346 (guard, flaky):** `app/tests/it/gui_shell.rs` `ac1_hidden_screen_loads_evaluates_and_runs_timers` failed once and passed on a rerun of the same commit on macOS (run 46836081730). Outcome: the cause is named in the PR from the failing log and the test's code (a timer deadline, a hidden-window throttle, a race with the evaluation), and fixed at its cause; the test passes 20 times in a row on the macOS CI job by a `workflow_dispatch` repeat that is not part of normal CI.
- **#344 (polish):** `host/TECHNICAL.md` section 16's paragraph near line 2458 is rewrapped whole, wording unchanged.
Touches: `app/tests/it/gui_shell.rs`, the app's hidden-screen or timer code only if the cause sits there, `.github/workflows/` (the dispatch repeat), `host/TECHNICAL.md` 16. No interface changes.
Constraints: the macOS outcome is CI's (the macOS job); the builder works from the run's log on Linux. A fix in the app's timer code names its TECHNICAL section in the PR. Fixes #346, Fixes #344.

Done 2026-12-03 (PR #350, rebase e77590e1): the hidden-screen GUI guard no longer flakes on macOS: the failing log showed a throttled timer in the hidden consent window just past the 2000 ms ceiling (gui_shell.rs:479, 2103 ms), which app TECHNICAL 5 allows; the 800 ms probe now runs in hidden main (throttling disabled), consent checks unchanged; 20 runs in a row passed in the macos-26 gui-timer-repeat job (run 46997301057). host TECHNICAL 16 rewrapped (#344). Builder codex, reviewer claude, 1 round (0/4, approve). In flight ~1.1 h (PR 23:44 to merge 00:52). Follow-ups #351 (refill), #352 (repeat loop matches 0 tests), #353 (mod-window throttle risk).

### S302: watane upkeep, hidden-window timing guards (S295 follow-ups)

Sketched 2026-12-03 02:22 UTC by Deputy Rock. Upkeep lane, exempt from the size rule. Builder claude (rule 3: S300 and S301 are Codex), reviewer codex. spec-check: not rerun (guards and a doc refill; no spec rule changes).
Issues, guards first: #353 (guard: the hostile-page isolation tests that time a timer in a hidden mod window carry #346's throttling risk; move each timing bound to the hidden main window or widen it, as S295 did), #352 (guard: the gui-timer-repeat CI loop passes when `--exact` matches 0 tests; every iteration must show `1 passed`), #351 (polish: refill host/TECHNICAL.md 2456-2469 and app/TECHNICAL.md 1940-1943, words unchanged). Not #89 (a removal-timeout error code is an interface change; it waits for a spec decision).
Outcomes:
1. No isolation test bounds a timer's time in a hidden mod window more tightly than the throttled case allows; each one the build finds is moved or widened, with its name in the PR body (#353; guard).
2. Renaming the repeated gui_shell test makes the CI loop fail, not pass: shown by a run or a dry-run of the loop's check on a 0-test filter (#352; guard).
3. The two paragraphs are refilled with their words unchanged (#351). The PR body lists `Fixes #n` per issue closed.
Touches: `app/tests/` (or wherever the isolation tests live), `.github/workflows/ci.yml`, `host/TECHNICAL.md`, `app/TECHNICAL.md`, `factory/tasks/`. Interfaces: none. Mac-only: the hidden-window timing runs in CI's macOS job; the review reads that job.

Done 2026-12-03 (PR #355, rebase 2684ce44): hidden-mod-window isolation timing bounds moved or widened for the throttled case (#353), the gui-timer-repeat loop now fails when its filter matches 0 tests (#352), host and app TECHNICAL paragraphs refilled (#351). Builder claude, reviewer codex (GPT-6 Sol), 1 round (0/0, approve); gui-timer-repeat run 47028010327 green at 9c6d4ce. In flight ~1.5 h (sketch 02:22 to merge 04:22 UTC).

### S312: design of the general host capabilities (P16)

Initiative part: collective-stack / P16 ([ledger](https://github.com/civic-tech-pioneer/watane-mods/blob/main/initiatives/collective-stack.md), ST5). Verbatim: "P16: general host capabilities for any mod, nothing statement-specific: a grant for a participant-picked folder a mod may read and write (shown in the plan, withdrawable, per mod; a preview gets a fake folder); whether a granted network host may also be written to, shown in the grant; a per-mod granted read of the keys of channels the person follows (links and invitations keep W31's key plus location)". Builds on: none. Contract C9 (watane provides, attitudes P18 consumes), verbatim: "Need-level only, the watane deputy designs it: P16 (granted folder read/write, granted network write, granted read of followed channels' keys) and P17 (sign bytes after an in-app confirmation, purpose-labelled; read own public key). No statement format in the host". Its contract tests, verbatim: "watane contract tests on two fixture mods: a mod without the grant is refused; the folder and keys a granted mod reads are the ones the person chose; a signature is made only after the confirmation and verifies against the read public key" (the signature half is P17's, which waits on the human).

Sketched 2026-12-03 08:30 UTC by Deputy Scissors. Main line (ST5, ranked first by the human's "Yes" of 2026-12-03). A **design slice**: three new grant kinds are Door C (a format in `mod.toml` and the release, a WIT interface, rows of the security section), so the design is settled and reviewed before code depends on it, as the vault was (`spec/design/vault/PROPOSAL.md`). Builder codex, reviewer claude. Size: a design slice, no code; the build slice follows from it.

Why: the human, 2026-12-03: watane "is really only the minimal shell with integration points to expose OS capabilities to mods ... with fine-grained grants to use particular capabilities". Attitudes' stage 5 (P18) needs to publish files where followers fetch them, fetch from followed members, and learn their keys, with the host reading no statement format.

Outcomes (each checked by reading the PR):
1. `spec/design/grants/PROPOSAL.md` (a record, like the vault's) designs three grants, each explicit, minimal, visible in the install plan and the manager, per mod and withdrawable (F-INST-1, F-INST-2, F-INST-5, F-APP-5): (a) read and write one folder the participant picks (the mod never names a path; a preview gets a fake folder, F-MAKE-4); (b) write (`POST`/`PUT`) to a granted network host, shown in the grant, beside today's read; (c) read the public keys of the channels the participant follows (links and invitations keep W31's key plus location). For each: the `mod.toml` form, the WIT import, what the plan and the manager show, what a withdrawal does to a running mod, and what a mod without it gets.
2. The proposal answers the security test (deputy skill questions.md) for each grant against `spec/TECHNICAL.md` 6 and host TECHNICAL: the assets each makes reachable to a granted mod, the attackers named there, and what stays protected (other mods' state, the identity key, files outside the picked folder, symlinks and `..` out of it). Each "yes" is named, not argued away.
3. The spec edits that would make it the rule, written as a diff in the same PR but kept as a proposal: F-RUN-7 and new F- ids, `spec/TECHNICAL.md` 6 rows and the 5 grant table, and the owning subsystems' TECHNICAL sections (host, pkg, app, dev for the preview). The C9 contract tests for P16 are listed by name with their two fixture mods.
4. Options not taken, each with why (e.g. a path grant chosen by the maker; a general `wasi:filesystem` preopen; keys through `dist` instead of the host), and how each choice is undone.

Touches: `spec/design/grants/` (new), `spec/FUNCTIONAL.md`, `spec/TECHNICAL.md`, `host/`, `pkg/`, `app/`, `dev/` TECHNICAL documents only. No code.
Constraints: nothing statement-specific in the host (C9); no signing (P17, waits on the human); no change to an existing check. Minimal host (vault principles, 2026-12-02): coarse capabilities in the host, policy in mods. Review: the reviewer checks consistency with the chain and the security section; the deputy then classifies each grant (Door C, or Door H if the security test says yes) and reports it before the build slice.
spec-check: not run before this sketch (the slice's own output is the spec diff; the reviewer checks it against the chain).

Done 2026-12-03 (PR #360): the design of two general host grants is settled as a proposal with its spec diff: `Http` says it can send data, and `FollowedKeys` is a per-mod, withdrawable read of followed keys, locations and compromised flags supplied by app. The folder grant was cut by round 3 (R3.1) to `spec/design/grants/FOLDER-DRAFT.md`, where it waits on R2.2 (Door H). Accepted limits AR1 (Http half), AR3 and AR4 are in spec 6. Builder Codex, reviewer Claude, 4 rounds (10/4, 6/6, 4/6, 1/6) + deputy check. Build-slice gaps: #372. ~5 h in flight.

### S317 watane upkeep: one flaky guard, net, node and log ids pinned (upkeep lane)

Sketched 2026-12-03 12:45 UTC by Deputy Scissors. Upkeep lane; exempt from the size rule. Builder codex, reviewer claude.
Outcomes (each issue's check):
1. #358 (guard): `reach::ac1_twenty_rebuilds_in_a_row_succeed_and_the_node_still_answers` is fixed at its cause, which the PR names, and passes 20 runs in a row on Linux CI; or, after one diagnosis, it is ignored with the cause and the date, as `factory/README.md` "Time and value" allows. Fixes #358.
2. #367: each NET-F id that has behaviour is named by the test that checks it (an existing test gets the id, or a new test); each with no behaviour behind it is listed in the PR body with why. Fixes #367.
3. #368: the same for each NODE-F id. Fixes #368.
4. #366: the same for each LOG-F id. Fixes #366.
Touches: `net/`, `node/`, `log/` (tests; source only for #358's cause). No interface changes. S312 touches only `spec/design/grants/`, so there is no overlap.
Constraints: no behaviour change except #358's fix; a test is renamed only to name its id, never weakened. The ids the PR reports as not built come back to the deputy, who places them (sketch at their rank, or propose `Later`).
spec-check: not run (no spec text changes).

Done 2026-12-03 (PR #375, 363eaf04): log, net and node ids pinned, and the #358 flaky guard ignored with its real cause (a stale known address answered by another node ends the dial). The fallback dial that fixed it was cut at round 3: #380, with #381 found on the way. Builder Codex, reviewer Claude, 3 rounds (4/3, 2/3, 1/3) + cut. About 6 h in flight.

### S319: a mod reads the keys of the channels you follow, with your grant (P16 build)

Initiative part: collective-stack / P16 ([ledger](https://github.com/civic-tech-pioneer/watane-mods/blob/main/initiatives/collective-stack.md), ST5), its build half after the S312 design (`spec/design/grants/`). Contract C9 (watane provides, attitudes P18 consumes), verbatim: "Need-level only, the watane deputy designs it: P16 (granted folder read/write, granted network write, granted read of followed channels' keys) and P17 (sign bytes after an in-app confirmation, purpose-labelled; read own public key). No statement format in the host". Its contract tests, verbatim: "watane contract tests on two fixture mods: a mod without the grant is refused; the folder and keys a granted mod reads are the ones the person chose; a signature is made only after the confirmation and verifies against the read public key". This slice carries the keys half of the second test and the first test; the folder half waits on R2.2, the signature on P17.

Sketched 2026-12-03 13:20 UTC by Deputy Scissors. Main line (ST5). Builder codex (rule 3 override: weekly usage 94% until 00:00 UTC), reviewer claude. Adversary: yes (a new grant, spec 6 rows).
Story: Alice installs a mod that asks to read whom she follows. Her install plan says what it will learn; she grants it; the mod lists her followed channels' keys and locations; she withdraws it in the manager and the next read is refused. A network grant now says truthfully that it can send her data.
Outcomes (a user-sim checks each on the real programs, with two fixture mods):
1. The spec is the rule: `spec/design/grants/SPEC.diff` is applied to the contracts it names (F-RUN-7, F-RUN-10, F-RUN-11, F-MAKE-4, spec 6 rows and "Not protected" lines AR1 Http, AR3, AR4, the host, pkg, app and dev TECHNICAL sections), and #372's gaps are written into host and dev TECHNICAL first (the `FollowedKeySource` signature and its delivery, the linker row, the second-check outcome, test rows, the `host.wit` fixture and plan-hash note, the fake's JSON shape, the preview reuse match and error row). Fixes #372.
2. A mod that imports `watane:host/followed-keys` shows the FollowedKeys line in the install plan and the manager in the proposal's words; granted, it reads exactly the followed channels of `Dist::followed()` (keys, optional locations, compromised flags; never the own identity or merely listed channels); without the grant, or after a withdrawal, the call is refused (F-RUN-7, F-RUN-11, F-INST-1, F-INST-2, F-INST-5, F-APP-5).
3. The `Http` grant's words in the plan and manager say it can send data and receive; every existing mod and release behaves as before (`legacy_http_grant_post_still_allowed`) (F-RUN-10).
4. In a preview the mod gets only the fixture given to `watane-dev serve --followed-keys-fixture`, empty by default, and never the participant's follows; a bad fixture fails with `preview.followed_keys_fixture`; `Harness` fakes the import (F-MAKE-4).
5. The C9 contract tests run on two fixture mods: one without the grant is refused; one with it reads the keys the person follows.
Touches: `spec/` (FUNCTIONAL, TECHNICAL), `host/`, `pkg/`, `app/`, `dev/` and their TECHNICAL documents, WIT. S317 touches only `net/`, `node/`, `log/`: no overlap.
Constraints: nothing statement-specific in the host (C9); no folder grant (FOLDER-DRAFT.md, waits on R2.2); no signing (P17); no change to an existing check; the host interprets no statement format and does not depend on dist (the app supplies the snapshot).
spec-check: not run before this sketch; the S312 review checked SPEC.diff against the chain over four rounds.

Done 2026-12-03 (PR #376, 31cf57a1): with its grant, a mod reads the keys of the channels the person follows (FollowedKeys); Http consent uses short words; the #372 spec gaps are written into the sections that own them; the preview fixture has error rows and fixes. Builder Codex, reviewer Claude + adversary (held), 2 rounds (4/7, 1/5) + deputy check. Accepted: R1.1, R1.2, R2.2. About 6 h in flight.

### S322 watane upkeep: a dial that survives a stale address, machines that meet at a shared relay, three flakes (upkeep lane)
Sketched 2026-12-04 00:10 UTC by Deputy Scissors. Upkeep slice (exempt from the size rule). Builder Claude (rule 3: the last five were Codex), reviewer Codex. Issues: #380, #381 (guard), #379, #378, #377 (flaky).
1. #380: when another node answers at a machine's old known address, the dial goes on to that machine's other paths and reaches it; `reach::a_stale_address_taken_by_another_node_does_not_stop_the_dial` runs again (no `#[ignore]`) and passes on mac, linux and windows. NET-F-27. Read the lessons in #380 first: S317 failed review three times on per-path fallback dials in net/src/client.rs; prefer one endpoint. Fixes #380.
2. #381: two machines that know no address of each other but share a relay meet there (net 5.10), with or without a reused old address; the relay machine's own "choose a relay" advice is checked and true. Fixes #381.
3. #379, #378, #377: each flake's cause is named in the PR body; a guard test is fixed at its cause, a polish one may get `#[ignore = "flaky: <cause>, accepted <date>"]` after one diagnosis (factory/README.md, "Time and value"). Fixes #379, #378, #377.
- Touches: net/ (src/client.rs and its tests), node/ where the relay advice lives, dev/ (preview lock test), host/ (gui_shell test). Interfaces: none change on the wire or on disk; net's public API stays as it is.
- Leaves out: the first-trace pin issues (#361-#365, #369, #370), #89 (spec polish). Main line P17-P19 waits on the human's ST5 signing answer.
- Security boundary (spec/TECHNICAL.md 6, peer identity): the dial still accepts only the machine it meant to reach; a stale address answered by another node is never trusted. The foreman runs the adversary.

Done 2026-12-04 (PR #383, f0eb4591): two machines that know no working address of each other meet at a relay they share (#381), and the relay machine's advice is true; three flakes fixed at their cause (#377 timer test, #378 flock shared across spawn, #379 fixed sleep replaced by PeerUp). #380 cut (see Deputy decisions). Builder Claude, reviewer Codex, 2 rounds (1/1, 0/0), adversary HELD. About 4.5 h in flight.

### S350 watane upkeep: install, pkg and dev ids pinned (upkeep lane)

Sketched 2026-12-04 12:30 UTC by Deputy Rock. Upkeep lane; exempt from the size rule. Builder codex, reviewer claude.
Outcomes (each issue's check):
1. #365: each INSTALL-F id that has behaviour is named by the test that checks it (an existing test gets the id, or a new test); each with no behaviour behind it is listed in the PR body with why.
2. #369: the same for each PKG-F id.
3. #362: the same for each DEV-F id.
Touches: `install/`, `pkg/`, `dev/` (tests only). No interface changes; nothing else in flight in watane.
Constraints: no behaviour change; a test is renamed only to name its id, never weakened. An issue closes with `Fixes #<n>` only when every one of its ids is pinned; when the PR reports ids as not built, it says `Refs #<n>` and the deputy places those ids (sketch at their rank, or propose `Later`). The other pin issues (#361 app, #363 dist, #364 host, #370 spec) go to the next watane upkeep slice.
spec-check: not run (no spec text changes).

Done 2026-12-04 (PR #385, 61a46b85): pkg, install and dev tests name the requirement ids they check; ids with only part pinned are marked `part` with what is missing, and the PR lists those with no behaviour. Fixes none in full (Refs #365 #369 #362). Builder Codex, reviewer Claude; 2 rounds (5/7, 0/3). Polish #386. About 1 h 45 min in flight.

### S357 watane upkeep: app, dist, host and spec ids pinned (upkeep lane)

Sketched 2026-12-04 14:12 UTC by Deputy Paper. Upkeep lane; exempt from the size rule. Builder codex (rule 3: S355 codex, S356 claude), reviewer claude.
Outcomes (each issue's check):
1. #361: each APP-F id that has behaviour is named by the test that checks it (an existing test gets the id, or a new test); each with no behaviour behind it is listed in the PR body with why.
2. #363: the same for each DIST-F id.
3. #364: the same for each HOST-F id.
4. #370: the same for each id of spec/FUNCTIONAL.
5. #386: the S350 review r2 polish: each `part` clause it lists names its gap, DEV-F-52's doctor half is pinned, and dev/TECHNICAL.md cites a test that exists.
Touches: `app/`, `dist/`, `host/`, `spec/` tests; `install/` and `dev/` test clauses only for #386; `dev/TECHNICAL.md` one citation. No interface changes; nothing else in flight in watane.
Constraints: as S350: no behaviour change; a test is renamed only to name its id, never weakened; a pin that covers only part of an id is marked `part` with what is missing. An issue closes with `Fixes #<n>` only when every one of its ids is pinned, else `Refs #<n>`. Leaves out #380 (waiting on the human) and the ids S350 left partial (#362, #365, #369 stay open and carry them).
spec-check: not run (one citation fix, no requirement text changes).

Done 2026-12-04 (PR #388, rebase-merged 21:30 UTC): a maker's coding agent can trace the app, dist, host and spec ids S357 pinned to tests by name, and each (part) clause says what the test leaves out (#386 corrections). Scope cut mid-slice to this branch's pins; the rest stays in #361 #363 #364 #370. Builder Codex, reviewer Claude, 3 rounds (4/6, 2/9, 0/6). Polish #395. About 8 h in flight, part of it a 2 h GitHub outage.

### S368: design of app-confirmed signing for mods (P17)

Initiative part: collective-stack / P17 ([ledger](https://github.com/civic-tech-pioneer/watane-mods/blob/main/initiatives/collective-stack.md), ST5). Verbatim: "P17: a general way for a mod to ask the app for one signature over bytes it supplies, confirmed by the person in the app first, with a purpose label so one use cannot pass as another, the key never reaching a mod; and a read of the person's own public key. Checking signatures is not the host's (human 2026-12-01, 12-03)". Builds on: none. Contract C9 (watane provides, attitudes P18 consumes), verbatim: "Need-level only, the watane deputy designs it: P16 (granted folder read/write, granted network write, granted read of followed channels' keys) and P17 (sign bytes after an in-app confirmation, purpose-labelled; read own public key). No statement format in the host". Its contract tests, verbatim: "watane contract tests on two fixture mods: a mod without the grant is refused; the folder and keys a granted mod reads are the ones the person chose; a signature is made only after the confirmation and verifies against the read public key" (this slice designs the signature half).

Sketched 2026-12-04 20:40 UTC by Deputy Paper. Main line (ST5). A **design slice**, as S312 was for P16: a new grant and a second signing path are Door C/H (a WIT interface, a `mod.toml` grant, security row W13), so the design is settled and reviewed before code depends on it. The human decided the direction (Human answers 2026-12-04 ~18:05 CET, "A: app-confirmed signing", which changes W13). Builder Codex (rule 3: S366 Claude, S367 Codex), reviewer Claude. Size: a design slice, no code; the build slice follows from it.

Outcomes (each checked by reading the PR):
1. `spec/design/signing/PROPOSAL.md` (a record, like `spec/design/grants/`) designs one grant: a mod asks for one signature over bytes it supplies, with a purpose label; the app shows the person the mod, the purpose and what is signed (or its digest), and signs only on their yes; the key never reaches a mod; and a call that reads the person's own public key. For it: the `mod.toml` form, the WIT import, what the install plan and the manager show, what a withdrawal does to a running mod, what a mod without the grant gets, what a preview gets (F-MAKE-4), and how the purpose label is bound into the signed bytes so a signature for one purpose cannot pass as another or as a `dist` statement (F-INST-1, F-INST-2, F-INST-5, F-APP-5).
2. The proposal answers the security test (deputy skill questions.md) against `spec/TECHNICAL.md` 6 and the owning subsystems: what a granted mod can make the person sign, the attackers named there (a hostile mod, a mod that asks often to wear the person down, a lookalike purpose), what stays protected (release statements, channel and identity statements, other mods' purposes), and the domain separation from dist's statements. Each "yes" is named, not argued away.
3. The spec edits that would make it the rule, as a diff in the same PR kept as a proposal: the W13 row rewritten to name both paths, new F- ids, the 5 grant table, and the host, app and dist TECHNICAL sections that own the call, the confirmation and the key. The C9 contract test for the signature half is listed by name with its fixture mod.
4. Options not taken, each with why and how it is undone: signing through `dist` (B), a separate statement key (C), a batch confirmation for several signatures, and verifying in the host (ruled out by the human: checking is the mod's).

Touches: `spec/design/signing/` (new), `spec/FUNCTIONAL.md`, `spec/TECHNICAL.md`, `host/`, `app/`, `dist/`, `pkg/` TECHNICAL documents only. No code. Not `dev/TECHNICAL.md` (S357 edits a row there): the preview's part is named in the proposal and written by the build slice.
Constraints: nothing statement-specific in the host (C9); no verification in the host; the participant key stays with app and host (ledger 2026-12-03: not the vault); no change to an existing check; no folder grant (FOLDER-DRAFT.md follow-up is its own slice). Review: the reviewer checks consistency with the chain and the security section; the deputy then classifies the grant and reports it before the build slice.
spec-check: not run before this sketch (the slice's own output is the spec diff; the reviewer checks it against the chain, as for S312).

Done 2026-12-04 (PR #394, rebase d9b910d3): the P17 app-confirmed signing design is settled: a mod asks for one purpose-labelled signature, the app asks the person and signs; types for host 6.12, dist 3 and app 9.2 written once; a delayed yes reaches the mod. Builder Codex, reviewer Claude; 3 rounds (7/5, 5/8 stalled ruling, 0/12). Accepted AR1, AR2, AR2.1, AR3, AR3.1; F2.3 known limit. Leftovers #399 (the build slice's seam task). In flight ~2.2 h. Door H report to the human before the build slice.

### S370 watane upkeep: log, pkg and install ids pinned; S357's clauses tightened (upkeep lane)
Sketched 2026-12-04 21:35 UTC by Deputy Scissors. Upkeep slice (exempt from the size rule). Builder Codex (rule 3: S368 Codex, S369 Claude; Codex next), reviewer Claude. Issues: #395 (polish, fresh from S357), #392 (log), #369 (pkg), #365 (install), core first. The build team closes any one already fixed on main with the commit that fixed it.
1. #392: a test names LOG-F-10 (the log crate offers no signing besides the own-channel append) and LOG-F-21 (log works with networking unavailable), or the PR body reports one with no behaviour behind it. Fixes #392.
2. #369, #365: each id these issues list is named by a test beside the assertion that checks it, in the `<x>_f_<n>` form S357 used, with a `(part)` clause where the test checks less than the id; each id with no behaviour behind it is listed in the PR body with why, not built (the deputy places it). Fixes #369, #365.
3. #395: the six clauses of the S357 r3 review read true: APP-F-53's role check can fail (or the clause drops "role"), APP-F-55 names the unchecked 0-for-never expiry, HOST-F-59 points to the r7.rs tests, DIST-F-10 and DIST-F-11 name what holder.rs and own.rs do check, and the dist, host and app AGENTS.md give the `rg '<x>_f_<n>(_|:|$)'` trace form. Fixes #395.
- Touches: log/tests/, pkg/tests/, install/tests/ (and their src only for a test seam), app/, dist/, host/ tests (comment lines and one assertion), dist/, host/, app/ AGENTS.md. Interfaces: none change. Not spec/ or any TECHNICAL.md (S368), not net/ (S367).
- Leaves out: #361 #362 #363 #364 #370 (the next pin slices), #380 (S367).

Done 2026-12-04 (PR #397, rebase 11ee7ace): log, pkg and install requirement ids are pinned by tests that can fail (a source scan for LOG-F-10/21, truthful (part) clauses, INST-F-19/21 assertions), S357's six clauses read true, and each AGENTS.md gives a trace form that finds its pins. Fixes #392 #369 #365 #395. Builder Codex, reviewer Claude; 2 rounds (5/5, 0/7). Polish #402. In flight ~1.4 h.

### S374 watane guard: wasmtime past RUSTSEC-2026-0633 to 0641 (fix that guards main)
Sketched 2026-12-05 00:40 UTC by Deputy Scissors. Guard fix, exempt from the size rule: it unblocks every PR in flight. `cargo deny check` in the required `lint` job fails on main and on every PR since about 23:30 UTC 2026-12-04: nine RustSec advisories (RUSTSEC-2026-0633 to 0641, for example 0633 memory corruption on instantiating a non-exported component module, 0634 Cranelift spillslot offsets) against `wasmtime 48.0.10`, through `watane-host` and `watane-dev`. Wasmtime published 48.0.11, 50.0.4 and 51.0.1 on 2026-12-04 (the r1 review found 48.0.11, which the sketch first missed). Builder Codex (rule 3: S372 Codex, S373 Claude; Codex next), reviewer Claude. Protects: *guard*.
1. `cargo deny check` passes on the slice's head, with no advisory added to `deny.toml`'s `ignore` (that would weaken a security check, which is the human's call), and the PR's `lint` job is green.
2. wasmtime and wasmtime-wasi move together to the smallest patched release that clears all nine advisories (48.0.11, on the 48 LTS line, keeping one wasmtime and one wasm-tools version in the build, spec/TECHNICAL.md), pinned `=` as today, in `host/` and `dev/`; `workspace-hack/` is regenerated with `cargo hakari generate`, never edited by hand.
3. Every existing test passes unchanged on Linux, macOS and Windows CI: a mod built and run before the bump runs the same after it (the component and WIT interfaces mods see do not change). Where the new wasmtime changes an API, the host and dev code adapt; where it changes behaviour a mod can see (fuel, limits, epoch, WASI p2 surface), the PR body names it and the TECHNICAL section that owns it is updated.
- Touches: `Cargo.toml` files of host/ and dev/, `Cargo.lock`, `workspace-hack/`, `host/src/` (runtime/, agent/, catalog.rs, lib.rs) and `dev/src/contract.rs`, `dev/src/unit.rs` only where the API forces it; host/ or dev/ TECHNICAL only for a visible change. Interfaces: none change for mods.
- Overlap, decided: S371 (PR #405) edits `dev/src/contract.rs` too. No PR can merge before this one (lint is required), so S374 merges first and S371 merges main after it, keeping S374's change. S374 edits no other file of S371, S373 or S372.
- Leaves out: any other dependency bump that `cargo deny` does not require.
Done 2026-12-05 01:52 UTC, merged as e88cd271 (#408). Wasmtime and wasmtime-wasi pinned at 48.0.11 on the 48 LTS line; the required lint job is green again on main and every PR. Builder Codex, reviewer Claude, 2 rounds (r1 1/2: 48.0.11 existed, which the sketch missed; r2 0/2). About 1.3 h in flight. Polish #414. Sketch PR #407 closed unmerged (its own lint could not pass before this slice).

### S371 watane upkeep: dev ids pinned (upkeep lane)
Sketched 2026-12-04 22:50 UTC by Deputy Paper. Upkeep slice (exempt from the size rule). Builder Claude (rule 3: S369 Claude, S370 Codex; Claude next), reviewer Codex. Issue: #362 (core).
1. #362: each of DEV-F-1 to DEV-F-53 is named by a test beside the assertion that checks it, in the `dev_f_<n>` form (`rg 'dev_f_<n>(_|:|$)'` finds it); where the test checks less than the id, a `// DEV-F-<n> (part): <what is checked; what is not>` clause says so truly. Each id with no behaviour behind it is listed in the PR body with why, not built (the deputy places it). Fixes #362.
2. Lessons of S370 r1, applied from the start: a pin is a test that can fail when the id's behaviour breaks (a rename alone is no pin); a `(part)` clause claims no check the test does not make; a sibling test that covers the rest of an id names that id too. dev/AGENTS.md gives the trace form and how to run a pinned test (features, `--include-ignored` where tests are ignored).
- Touches: dev/tests/ (names, comment lines, an assertion or a small test where a pin needs one), dev/src only for a test seam, dev/AGENTS.md. Interfaces: none change. Not spec/ or any TECHNICAL.md (S368), not net/ (S367), not log/ pkg/ install/ app/ host/ dist/ tests (S370).
- Leaves out: #361 #363 #364 #370 (the next pin slices).
Done 2026-12-05 02:38 UTC, merged as b09ec1be (#405). Every DEV-F id is named by a test that can fail. Builder Claude, reviewer Codex, 1 round (r1 1/2, the only blocking finding the wasmtime lint fixed by S374); merged after a merge of main with no re-review. Polish #415. About 3.8 h in flight.

### S372: design of the folder grant on option A (P16 follow-up)
Sketched 2026-12-04 22:55 UTC by Deputy Paper. Main line (ST5, P16's folder half, deferred from S312). A **design slice**, as S312 and S368 were: a new grant is Door C/H, so the design is settled and reviewed before code. The human decided A (Human answers 2026-12-04 ~17:45 CET: the picker makes a new, empty folder for the mod; B or C may come later, off by default). Builder Codex (rule 3: S370 Codex, S371 Claude; but S370 and S371 are upkeep, so the main line goes to Codex), reviewer Claude. Start from `spec/design/grants/FOLDER-DRAFT.md` and its open findings F3.1 to F3.4.
1. `spec/design/grants/FOLDER.md` (a record) designs the grant on A: the host makes each mod's folder itself under one fixed parent and keeps the path, no page or picker supplies a path; the `mod.toml` form or none, the WIT import, what the install plan and the manager show, what an update keeps (an existing binding survives a confirmed update unless withheld, F3.3), what withdrawal and removal do to the folder and its files, what a mod without the grant and a preview get.
2. The security test against `spec/TECHNICAL.md` 6: the folder can never resolve to or under a project, configuration, home-protected or another mod's location (F3.1, F3.2), with the rule that makes that hold (a fixed parent, not a deny list), links and renames inside the folder, and each "yes" named.
3. The spec edits as a diff in the same PR kept as a proposal: the grant table row, new F- ids, host, app and pkg TECHNICAL sections that own the call, the plan words and the folder's lifecycle; the C9 contract test for the folder half ("the folder a granted mod reads is the one the person chose") by name with its fixture mod. The accepted limits AR1 (folder half), AR2, AR5, AR6 of the draft are kept or retired, each with why.
4. Options not taken, each with why and how it is undone: B and C (a chosen existing folder) as a later off-by-default option, and a page-supplied path.
- Touches: `spec/design/grants/` (new FOLDER.md; the draft may be retired), `spec/FUNCTIONAL.md`, `spec/TECHNICAL.md`, `host/`, `app/`, `pkg/` TECHNICAL documents only, as a proposal diff. No code. Not AGENTS.md files (S370), not `dev/` (S371).
- Constraints: no network or followed-keys change (S312 settled them); no signing (P17); no change to an existing check. After review the deputy classifies it and reports to the human before a build slice.
- spec-check: not run before this sketch (the slice's output is the spec diff; the reviewer checks it against the chain, as for S312 and S368).
Done 2026-12-05 02:38 UTC, merged as 41e91328 (#401). The folder grant on option A is designed (spec/design/grants/FOLDER.md and its proposal diff). Builder Codex, reviewer Claude, 3 rounds (r1 8/7, r2 5/13 stalled, r3 2/8 stalled): cut by the deputy; F3.1 and P3.1 to P3.8 are the build slice's first task (#409); A3.1 and A3.2 accepted. About 3.7 h in flight. Next: the deputy classifies the grant (Door C/H) and reports before a build slice.

### S373 watane upkeep: dist ids pinned; S370's polish (upkeep lane)
Sketched 2026-12-04 23:05 UTC by Deputy Paper. Upkeep slice (exempt from the size rule). Builder Claude (rule 3: S371 Claude, S372 Codex; Claude next), reviewer Codex. Issues: #363 (core), #402 (polish).
1. #363: each DIST-F id the issue lists is named by a test beside the assertion that checks it, in the `dist_f_<n>` form (`rg 'dist_f_<n>(_|:|$)'` finds it); where the test checks less than the id, a `// DIST-F-<n> (part): <what is checked; what is not>` clause says so truly; a sibling test that covers the rest names the id too. Each id with no behaviour behind it is listed in the PR body with why, not built (the deputy places it). Fixes #363.
2. The pin bar of S370 r1 holds: a pin is a test that can fail when the id's behaviour breaks (a rename alone is no pin), and no clause claims a check the test does not make.
3. #402: the seven wording points of S370's round-2 review are fixed. Fixes #402.
- Touches: dist/tests/ (names, comment lines, an assertion or a small test where a pin needs one), dist/src only for a test seam, and the test comment lines and AGENTS.md lines #402 names (log/, pkg/, install/, app/, host/). Interfaces: none change. Not dev/ (S371), not spec/ or TECHNICAL.md files (S372).
- Leaves out: #361 #364 #370 (the next pin slices).
Done 2026-12-05 03:12 UTC, merged as ed07511b (#406). Every DIST-F id #363 listed is named by a test that can fail; S370's wording polish fixed. Builder Claude, reviewer Codex, 2 rounds (r1 2/0: eight sibling pins and the wasmtime lint; r2 0/0). No polish. About 3.3 h in flight.

### S375 watane upkeep: app ids pinned (upkeep lane)
Sketched 2026-12-05 02:00 UTC by Deputy Scissors. Upkeep slice (exempt from the size rule). Builder Claude (rule 3: S373 Claude, S374 Codex; but S372 and S374 were Codex, so Claude), reviewer Codex. Issue: #361 (core).
1. #361: each APP-F id the issue lists is named by a test beside the assertion that checks it, in the `app_f_<n>` form, and the line above that test carries the id in the spec's own form (`// APP-F-<n>`, or `// APP-F-<n> (part): <what is checked; what is not>`), because `spec-trace.sh` reads only that form; a sibling test that covers the rest of a part id names it too. Each id with no behaviour behind it is listed in the PR body with why, not built (the deputy places it). Fixes #361.
2. The pin bar of S370 r1 holds: a pin is a test that can fail when the id's behaviour breaks (a rename alone is no pin), and no clause claims a check the test does not make. `spec-trace.sh --open` on the slice's head lists no APP-F id.
- Touches: app/tests/ (names, comment lines, an assertion or a small test where a pin needs one), app/src only for a test seam, app/AGENTS.md (the trace form). Interfaces: none change. Not dist/ host/ install/ log/ pkg/ tests or AGENTS.md files (S373), not spec/ (S372).
- Leaves out: #364 #370 (the next pin slices).
Done 2026-12-05 05:12 UTC, merged as ae1ce6f6 (#417). Every APP-F id is named by a pin with an // APP-F-n trace line. Builder Claude, reviewer Codex, 1 round (r1 0/1, approve). Accepted coverage limits APP-F-1/11/53 (partial pins) and polish P1.1 in #418. About 3.1 h in flight.

### S385 watane upkeep: the Windows `causes` flakes (upkeep lane)
Sketched 2026-12-05 06:40 UTC by Deputy Rock. Upkeep slice (exempt from the size rule). Builder Claude (rule 3: S383 Claude, S384 Codex), reviewer Codex. Issues: #410, #411, #412, #413 (flaky; all four failed together on Windows in run 47459940533 and passed on rerun). Guard first: a flake hides a real failure on main.
1. Each of #410 to #413 is fixed at its cause, named in the PR body with the evidence (the failing lines of that run, and what in the test or in net/ let it race on Windows). A test is marked `#[ignore = "flaky: <cause>, accepted <date>"]` only if it guards polish and the cause is outside watane; say which. Fixes #410, #411, #412, #413.
2. The four tests pass 20 runs in a row on the Windows CI job of the PR (a loop step or a matrix rerun; the PR shows the runs), and the Linux and macOS jobs stay green.
- Touches: net/tests/it (the `causes` tests and their rig, not reach.rs), net/src only where the cause is in the code. Interfaces: none change. Not host/ (S383), not net/tests/it/reach.rs (S367 held).
- Leaves out: #404 (reach.rs, after S367), #380.


Done 2026-12-05 (PR #421, rebase 63081027): the four Windows causes flakes (#410-#413) had one cause, a TCP bind probe on a UDP-only port; it is gone, and 20 Windows runs passed. Builder Claude, reviewer Codex, 1 round (r1 0/0 approve). In flight 06:35 to 08:15 UTC (~1.7 h).

### S367 watane net: a stale address that a wrong key answered is forgotten (#380, the human's narrowing)
Sketched 2026-12-04 17:10 UTC by Deputy Rock. Builder Codex (rule 3: S365 Codex, S366 Claude), reviewer Claude. Small on purpose: it is the narrowing the human chose for #380 ("It seems you took the right path here", Human answers 2026-12-04). It also guards main, because the gap behind it caused the #358 flake. No spec-check: the slice changes no interface or format. Touches: net/ only.
1. When a dial to a machine meets another node at one of its known addresses (the identity check fails), that address is dropped from the machine's `addrs` and from `book.json`. The next direct dial to the machine no longer meets the squatter. NET-F-27, the narrowing part.
2. `reach::a_stale_address_taken_by_another_node_does_not_stop_the_dial` is no longer ignored for the second dial: a second dial after the first one failed reaches the machine through its remaining paths. If the first dial still fails (iroh 1.4.1 sends to every known address), the test says so and names the limit.
3. An all-fail gives the cause and advice of net TECHNICAL 5.10, not TLS text. The early hello's cause text no longer says "or through the relay; turn on the DHT" when the relay was never tried.
- Leaves out: patching iroh (c), a second endpoint (d), and making the first dial succeed. Per the human, return to them only if the narrowing does not cure the flake.
- Constraints from #380's review history: no extra endpoint or connection, nothing registered at a relay under the node's key, and the bind IP unchanged.
Parked 2026-12-05 (not built), the human's answer D: the gap stays as on main and is a known limit; #391 closed with that. The ask for a per-remote forget-address API goes to n0-computer/iroh (linked on #380).

### S383 watane upkeep: host ids pinned (upkeep lane)
Sketched 2026-12-05 05:45 UTC by Deputy Scissors. Upkeep slice (exempt from the size rule). Builder Claude (rule 3: S381 Claude, S382 Codex), reviewer Codex. Issue: #364 (core).
1. #364: each HOST-F id the issue lists is named by a test beside the assertion that checks it, in the `host_f_<n>` form, and the line above that test carries the id in the spec's own form (`// HOST-F-<n>`, or `// HOST-F-<n> (part): <what is checked; what is not>`), because `spec-trace.sh` reads only that form; a sibling test that covers the rest of a part id names it too. Each id with no behaviour behind it is listed in the PR body with why, not built (the deputy places it). Fixes #364.
2. The pin bar of S370 r1 holds: a pin is a test that can fail when the id's behaviour breaks (a rename alone is no pin), and no clause claims a check the test does not make. `spec-trace.sh --open` on the slice's head lists no HOST-F id.
- Touches: host/tests/ (names, comment lines, an assertion or a small test where a pin needs one), host/src only for a test seam, host/AGENTS.md (the trace form). Interfaces: none change. Not net/ (S367 held), not spec/ or any TECHNICAL.md beyond a test-plan citation.
- Leaves out: #370 (spec ids, the next pin slice), #418 (S375 polish).
Done 2026-12-05 (PR #423, rebase): every HOST-F id #364 listed is pinned by a test that can fail, with its // HOST-F trace line. Builder Claude, reviewer Codex, 2 rounds (r1 2/0, r2 0/0 approve; rollback clause accepted as (part) per host TECHNICAL 6.6/9.4). In flight 05:45-09:25 UTC.

### S388 watane upkeep: DEV-F-24 warning, dev pins, lock and prose leftovers (upkeep lane)
Sketched 2026-12-05 08:20 UTC by Deputy Paper. Builder Claude, reviewer Codex. Upkeep: exempt from the size rule; no spec-check (upkeep). Protects: core (1, 2), polish (3, 4).
1. #422: when a mod exports a logic function that no contract step calls, `watane-dev`'s contract run warns and names the function; a test `..._dev_f_24` with `// DEV-F-24` above it fails when the warning is removed. DEV-F-24.
2. #415: the DEV-F-26 clause in `dev/tests/it/serve.rs` says only what the assertion checks (or the assertion checks every byte); the DEV-F-17 pin checks component import refusal at fixture level instead of a cold build, and still fails when refusal is removed. DEV-F-26, DEV-F-17.
3. #414: `Cargo.lock` and `workspace-hack/` re-resolved to the minimal set Wasmtime 48.0.11 needs (`cargo hakari generate`, never by hand); `pkg/TECHNICAL.md` names 48.0.11 and the lock's `wit-parser`/`wasmparser` version.
4. #418 P1.1 only: the app/TECHNICAL.md test-plan prose S375 changed reads right. The partial pins APP-F-1/11/53 stay as recorded limits.
- Touches: dev/src, dev/tests/it, Cargo.lock, workspace-hack/, pkg/TECHNICAL.md, app/TECHNICAL.md. Not host/ (S383) or net/ (S367). Interfaces: none change.
- PR body: Fixes #422, #415, #414; "Refs #418" unless the issue's other items are closed by a recorded limit.

Done 2026-12-05 11:32 UTC (watane#426, rebase, b06638bc). Digest: a maker whose mod exports a function that no contract step calls gets a warning naming it from watane-dev; the dev pins check what they say; the lock holds only what Wasmtime 48.0.11 needs. Builder Claude, reviewer Codex; 3 rounds (1/2, 1/0 stalled -> deputy ruling, 0/1). Accepted: F2.1 (a failed serve/install run drops the warning until the contract passes; dev/TECHNICAL known limit; carry-through #428, with P3.1). P1.1 hand-restored lock edges left as is. About 3 h in flight.
