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

### S209: watane upkeep, the last LOG.md lines and the open polish (upkeep lane)

Sketched 2026-11-30 by Deputy Paper. Builder codex by rule 3 (last two handed out: watane-factory S208 claude, agentic-harness S207 codex). Reviewer claude. Exempt from size (upkeep). No other watane slice in flight. spec-check not run: wording and known-limit lines only, each from a decision already taken. Gate scan: no human gate for this slice; the judge is Jev (Human answers).

Issues: #62 (the 9 lines left in `factory/decisions/LOG.md`: write each into the spec that owns it with spec-change, or propose a process rule to the deputy skill; then delete LOG.md), #167 (its items still open), #234 (install 3.4.2 cites review ids as the rule), #238 (S206 polish), #65 (dev's `Judge` plays in System One's shape, a `noul` per question; the judge is Jev).

Outcomes: LOG.md is gone and each of its decisions is findable in the spec that owns it; no contract cites a review id (R1.1, R2.2 ...) as the rule; dev's scripted judge speaks the checked provider's wire shape and its tests no longer script `Raw` for it; each #167 and #238 item done, or closed with why it is not worth doing; the PR body lists `Fixes #<n>`; CI green on all three OSes.

Touches: `dev/`, `host/` (tests and TECHNICAL wording), `install/` (TECHNICAL 3.4.2 wording, tests), `app/` (one test rename from #238; CI checks it, since the Codex cloud cannot build `app/`), the specs LOG.md's lines name, `factory/decisions/LOG.md`. Constraints: no interface, format or flag change; no weaker check; a known limit keeps its meaning when moved. Protects: *polish*, #62 *core*. Boundary: none moves, so no adversary.

### S210: Alice signs in with ChatGPT on her own machine, with no registration by anyone (main line)

Sketched 2026-11-30 by Deputy Scissors on the human's "Yes, sketch it" (relayed from the sync session): it unblocks JF1-3's real review run in watane-factory. Builder claude by rule 4 (`app/`: the Codex cloud cannot build it), reviewer codex (GPT-6 Sol). Beside S209: no shared file (S209 edits `app/tests/it/manage.rs`, `host/TECHNICAL.md`, `host/tests/it/streams.rs`; this slice edits none of them). spec-check not run: one section (app 19.1) and app Q12, both rewritten by this slice's first task with spec-change.

Story: Alice, on Plus or Pro, opens Settings > ChatGPT and clicks Sign in with ChatGPT. Her browser asks her to name and allow watane; she does, and Settings shows `Signed in with ChatGPT` with her plan. A mod with the `openai` account then streams a reply on her plan. Nobody registered a client for watane: OpenAI's self-serve flow for locally run open-source apps issues one to her own install (developers.openai.com/siwc, token-sharing-open-source).

Facts (checked 2026-11-30 against main and OpenAI's pages): `app/src/chatgpt.rs` has `CLIENT_ID = ""` and Settings says the sign-in needs Watane's registration; app TECHNICAL Q12 calls the registration the human's and says nothing waits on it (wrong: JF1-3 waits). The flow: first sign-in sends `client_id=dynamic_agent_client`, `agent_name_hint` and a persisted opaque `ext_agent_host_id` (`urn:uuid:<v4>`, one per install); the callback returns an issued `oaiapp_...` client id, kept per ChatGPT account and used for exchange, refresh and later sign-ins (a later callback with another client id is refused). No client secret, no API key. Redirect `http://127.0.0.1:<port>/auth/callback` (never `localhost`; the first registration on a fixed port, later ones any port; the path must match exactly). Scopes `openid profile email offline_access resource.invoke chatgpt.tokens.use.direct` with `resource=https://api.openai.com/v1` (also on refresh, which rotates the refresh token); the grant of `chatgpt.tokens.use.direct` is checked before the account counts as signed in. Host 19.4 already binds the `openai` account to exactly `POST https://api.openai.com/v1/responses` and `GET https://api.openai.com/v1/models`: no boundary widens.

Outcomes: (1) with the stand-in issuer (`WATANE_APP_OPENAI_ISSUER`, dev's scripted issuer taught the dynamic registration), a first sign-in registers, stores the issued client id and host id, and Settings shows the plan; a second sign-in reuses them; (2) a grant without `chatgpt.tokens.use.direct`, an `access_denied`, a callback with a different client id, or a callback with no issued id writes nothing and says why in Settings; (3) refresh sends the issued client id and `resource` and keeps the rotated refresh token; (4) app TECHNICAL 19.1 and Q12 say all this (Q12 closed: no registration by the human); (5) a Mac probe by the deputy, with the human signing in: a real sign-in and one real `openai` stream reply. CI green on all three OSes.

Touches: `app/src/chatgpt.rs`, `app/src/commands.rs`, the Settings group, `app/TECHNICAL.md` (19.1, Q12), new `app/tests/it/` files, `dev/` (scripted issuer). Constraints: no cloud test calls OpenAI (Human answers, 2026-11-25); the account file keeps mode 0600 and gains the issued client id and host id (a format version bump, read old files as signed out); the token stays out of logs, items and URLs; the PKCE, `state` and `nonce` checks stay. Boundary: sign-in (spec/TECHNICAL 6), so the adversary runs. Waits on the human: the fixed callback path (Waiting on the human, SIWC-PATH) before the build starts. Mac only: outcome 5, a deputy probe, no CI job (it needs the human's sign-in).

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

- **After release: Mac test v0.1.2 (non-blocking; Human answers 2026-11-30).** A full local Mac run with the real providers (real `claude`, Sign in with ChatGPT once S210 lands). Nothing waits on it; results become issues.

- **SIWC-PATH (needed by S210, now; weakens a check).** App 19.1 puts the callback on a path of 16 random bytes that only the attempt knows. OpenAI's self-serve sign-in requires the exact path `/auth/callback`, and a fixed port for the first registration. Options: (a) take `/auth/callback`, keep PKCE (S256), `state` and `nonce`; a local process that wins the port race may see the code but cannot exchange it without the verifier (rec); (b) keep the random path and give up self-serve (back to a registration by the human, which OpenAI offers only by an interest form for apps not run locally). Undo: (a) one constant.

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

- **2026-11-30, the human (via the sync session): after each release, a full local Mac test with the real providers**, "but it shouldn't block anything from making further progress". It goes on the list as a non-blocking item; its results are collected whenever it has run. No slice, merge or release waits for it. First one: v0.1.2.

- 2026-11-25, the human (to deputy-5), repeated 2026-11-30 ("I already told this. Please prevent this from popping up again"): **the judge is Jev.** Its key is `TYPESAFE_API_KEY` on the Mac only (never read into a context or log, never a GitHub or cloud secret); spending limits are set at Jev. Every check against the real judge is a deputy probe on the Mac; cloud teams use the scripted judge. Source: agentic-harness PLAN, Human answers. Never ask again.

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
- 2026-11-30 (Deputy Paper, S200 #64, rung 2, Door C, for veto): in a preview home (mode from `home.json`), a successful install enables every mod in its `folders` (new, updated or unchanged), state kept, the enable persisted with `Host::enable`'s effects; mods outside the set keep their state; a failed install enables nothing; participant homes and manager `request-enable` unchanged. Accepted cost: a re-serve ends a disable of a supplied mod, providers included. Claude and Codex agreed blind; [D002](decisions/D002-preview-reenable.md). Undo: drop the preview rule and its tests. Built by S205.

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