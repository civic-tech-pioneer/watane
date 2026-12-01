

### S206: watane guard: the CI flakes in app, dev and host, and dev's hidden-directory churn (upkeep lane, guard)

Sketched 2026-11-30 by Deputy Paper. Builder codex by rule 3 (last two handed out: S205 claude, agentic-harness S204 codex). Reviewer claude. Exempt from size (upkeep); a second watane upkeep slice beside S201 because it guards `main`: #228 alone held a PR's CI for 75 minutes (README, "Time and value"). Runs beside S201 (`pkg/`, `install/`, `dist/`, `log/`); the folders are disjoint. spec-check not run: no rule changes. Gate scan: no human gate.

Issues: #228 (host `streams::ac3_s50` hangs on ubuntu), #87 (host `s100_fix12_ac1`), #192 (dev `publish::ac4`), #136 (app `manage::adv_s113`), #135 (app `build_on::windows::ac5_s23`), #227 (dev `check`'s `files()` pre-scan fails `internal` on hidden-directory churn, S201 r2), #230 and #231 (S205 polish).

Outcomes: each flake is found at its cause and fixed there, with a test that fails before the fix where the cause can be forced (a guard test is never ignored); a test that can hang has a bounded wait so a hang fails in seconds, not at the job's 75 min timeout; `watane-dev check` under hidden-directory churn in `ui/` exits 0 or gives `changed`, never `internal` (#227's case as a red test); #230 and #231 done; the PR body lists `Fixes #<n>` per issue; CI green on all three OSes.

Touches: `host/` (tests, `src/` only at a flake's cause), `dev/` (`src/` for #227, tests, TECHNICAL wording), `app/` (tests, `src/` only at a flake's cause). Constraints: no interface, format or flag change; no edit in `pkg/`, `install/`, `dist/` or `log/` (S201); no weaker check. Protects: *guard*. Boundary: none moves, so no adversary.

  Merged 2026-11-30 ~06:55 UTC by Deputy Paper (PR #235, rebase 9af34244). Digest: host streams::ac3_s50 now forces the two-item batch that hung it (#228) and fails a hang in 10 to 21 s; watane-dev check reports hidden-directory churn as `changed`, never `internal` (#227, 0 of ~7,000 runs vs 49 of 2,000 before); dev's publish timing test bounds only what dev 9.7 step 5 times (#192); #135, #136 and #87 were traced to cause fixes already on main (52cfa5e3, f02b67a8) and closed; #230, #231 done. Builder codex, reviewer claude: r1 0/3 approve, user-sim ACCEPTED, adversary not run (no boundary). Polish: #238.

### S209: watane upkeep, the last LOG.md lines and the open polish (upkeep lane)

Sketched 2026-11-30 by Deputy Paper. Builder codex by rule 3 (last two handed out: watane-factory S208 claude, agentic-harness S207 codex). Reviewer claude. Exempt from size (upkeep). No other watane slice in flight. spec-check not run: wording and known-limit lines only, each from a decision already taken. Gate scan: no human gate for this slice; the judge is Jev (Human answers).

Issues: #62 (the 9 lines left in `factory/decisions/LOG.md`: write each into the spec that owns it with spec-change, or propose a process rule to the deputy skill; then delete LOG.md), #167 (its items still open), #234 (install 3.4.2 cites review ids as the rule), #238 (S206 polish), #65 (dev's `Judge` plays in System One's shape, a `noul` per question; the judge is Jev).

Outcomes: LOG.md is gone and each of its decisions is findable in the spec that owns it; no contract cites a review id (R1.1, R2.2 ...) as the rule; dev's scripted judge speaks the checked provider's wire shape and its tests no longer script `Raw` for it; each #167 and #238 item done, or closed with why it is not worth doing; the PR body lists `Fixes #<n>`; CI green on all three OSes.

Touches: `dev/`, `host/` (tests and TECHNICAL wording), `install/` (TECHNICAL 3.4.2 wording, tests), `app/` (one test rename from #238; CI checks it, since the Codex cloud cannot build `app/`), the specs LOG.md's lines name, `factory/decisions/LOG.md`. Constraints: no interface, format or flag change; no weaker check; a known limit keeps its meaning when moved. Protects: *polish*, #62 *core*. Boundary: none moves, so no adversary.

  Merged 2026-11-30 08:43 UTC by Deputy Scissors (PR #240, rebase 21f532d6). Digest: factory/decisions/LOG.md is gone, each decision now in the spec that owns it; no contract cites a review id as the rule; dev's scripted judge speaks System One's noul shape; a failed preview restart no longer reuses an old answer record. Builder codex (GPT-6 Sol), reviewer claude; r1 5/9 (F1.ci: an app test the Codex cloud could not compile), r2 0/4 approve; adversary not run (no boundary), user-sim ACCEPTED. Polish #243. In flight ~1.7 h.

### S211: watane upkeep, two flakes and S209's polish (upkeep lane)

Sketched 2026-11-30 by Deputy Scissors. Builder codex by rule 3 (last two handed out: watane S209 codex, watane-factory S208 claude; the cloud cannot build `app/`, and this slice touches none). Reviewer claude. Exempt from size (upkeep). Beside S210 (waits on SIWC-PATH): S210 must not edit `dev/src/check*` or `host/tests/it/requests*`/`streams.rs`. spec-check not run: wording from a review, no new rule. Gate scan: no human gate.

Issues, flakes first: #236 (`check::ac1_s206_check_under_hidden_directory_churn_never_reports_internal`, Windows), #233 (`requests::ac7_s54_a_cancelled_timer_never_fires_and_a_replaced_one_fires_at_the_new_time`, Linux), then #243 (S209 polish P2.1 to P2.4).

Outcomes: each flake's cause named in the PR and fixed at its cause (a guard test is never ignored); #243's four items done; the PR body lists `Fixes #<n>`; CI green on all three OSes.

Touches: `dev/` (check, scripted judge test, TECHNICAL 18.3), `host/` (tests, TECHNICAL wording), `spec/TECHNICAL.md` (the `unsafe` line), `app/TECHNICAL.md` 10 (one line, no code), `install/TECHNICAL.md` (rewrap). Constraints: no interface, format or flag change; no weaker check. Protects: #236 and #233 *guard* (their tests guard S206 and S54), #243 *polish*. Boundary: none moves, so no adversary.

  Merged 2026-11-30 12:33 UTC by Deputy Rock (PR #245, rebase 6b8c7798). Digest: #233 and #243 fixed; #236 fixed in pkg at all three sites of the read walk, left open for dev's Windows retry (R3.1). Builder codex (GPT-6 Sol), reviewer claude; r1 3/2, r2 2/0 (ruled: fix the rule, r3 the cut line), F2.ci (Windows test compile), r3 0/1 approve; accepted at the cut: R3.1 (dev's Windows hidden retry, on #236) and R3.2 (timer guard under sustained load, on #233). Adversary HELD, user-sim ACCEPTED. In flight ~5.5 h.

### S214: upkeep, the Windows hidden-folder scan flake (#236)

Sketched 2026-11-30 by Deputy Paper: the upkeep lane (only open `upkeep`/`flaky` issue). Guard: a flake on `main`'s Windows CI. Small by the upkeep exemption. Builder claude (rule 4: Windows-only path, CI checks it), reviewer codex (GPT-6 Sol). Beside S210: no shared file (S210 edits `dev/` only in the scripted issuer). spec-check not run: no spec changes.

Outcomes: (1) #236's fix as its last comment states it: in `dev/src/check.rs`'s scan, a hidden dir that reads denied is retried with `read_dir` itself, up to 20 x 1 ms; `Ok` lists the new folder, `NotFound` skips it, anything else is `internal`; the `symlink_metadata` confirm goes; (2) `check::ac1_s206_check_under_hidden_directory_churn_never_reports_internal` passes on Windows CI on three runs of the PR's head (rerun the job); (3) the PR says `Fixes #236`.

Touches: `dev/src/check.rs`, its tests. Constraints: no new mechanism; the S211 cut's accepted limit (R3.1) is what this removes, nothing more.

  Merged 2026-11-30 ~17:35 UTC by Deputy Scissors (PR #249, rebase 20eda5bd; builder claude, reviewer codex GPT-6 Sol; r1 1/1, r2 0/0 approve; ~2 h in flight). Digest: the Windows hidden-folder scan no longer flakes; Windows passed three runs in a row at the head (#236 closed). User-sim ACCEPTED (Linux CLI); adversary not run (no section 6 file).

### S210: Alice signs in with ChatGPT on her own machine, with no registration by anyone (main line)

Sketched 2026-11-30 by Deputy Scissors on the human's "Yes, sketch it" (relayed from the sync session): it unblocks JF1-3's real review run in watane-factory. Builder claude by rule 4 (`app/`: the Codex cloud cannot build it), reviewer codex (GPT-6 Sol). Beside S209: no shared file (S209 edits `app/tests/it/manage.rs`, `host/TECHNICAL.md`, `host/tests/it/streams.rs`; this slice edits none of them). spec-check not run: one section (app 19.1) and app Q12, both rewritten by this slice's first task with spec-change.

Story: Alice, on Plus or Pro, opens Settings > ChatGPT and clicks Sign in with ChatGPT. Her browser asks her to name and allow watane; she does, and Settings shows `Signed in with ChatGPT` with her plan. A mod with the `openai` account then streams a reply on her plan. Nobody registered a client for watane: OpenAI's self-serve flow for locally run open-source apps issues one to her own install (developers.openai.com/siwc, token-sharing-open-source).

Facts (checked 2026-11-30 against main and OpenAI's pages): `app/src/chatgpt.rs` has `CLIENT_ID = ""` and Settings says the sign-in needs Watane's registration; app TECHNICAL Q12 calls the registration the human's and says nothing waits on it (wrong: JF1-3 waits). The flow: first sign-in sends `client_id=dynamic_agent_client`, `agent_name_hint` and a persisted opaque `ext_agent_host_id` (`urn:uuid:<v4>`, one per install); the callback returns an issued `oaiapp_...` client id, kept per ChatGPT account and used for exchange, refresh and later sign-ins (a later callback with another client id is refused). No client secret, no API key. Redirect `http://127.0.0.1:<port>/auth/callback` (never `localhost`; the first registration on a fixed port, later ones any port; the path must match exactly). Scopes `openid profile email offline_access resource.invoke chatgpt.tokens.use.direct` with `resource=https://api.openai.com/v1` (also on refresh, which rotates the refresh token); the grant of `chatgpt.tokens.use.direct` is checked before the account counts as signed in. Host 19.4 already binds the `openai` account to exactly `POST https://api.openai.com/v1/responses` and `GET https://api.openai.com/v1/models`: no boundary widens.

Outcomes: (1) with the stand-in issuer (`WATANE_APP_OPENAI_ISSUER`, dev's scripted issuer taught the dynamic registration), a first sign-in registers, stores the issued client id and host id, and Settings shows the plan; a second sign-in reuses them; (2) a grant without `chatgpt.tokens.use.direct`, an `access_denied`, a callback with a different client id, or a callback with no issued id writes nothing and says why in Settings; (3) refresh sends the issued client id and `resource` and keeps the rotated refresh token; (4) app TECHNICAL 19.1 and Q12 say all this (Q12 closed: no registration by the human); (5) a Mac probe by the deputy, with the human signing in: a real sign-in and one real `openai` stream reply. CI green on all three OSes.

Touches: `app/src/chatgpt.rs`, `app/src/commands.rs`, the Settings group, `app/TECHNICAL.md` (19.1, Q12), new `app/tests/it/` files, `dev/` (scripted issuer). Constraints: no cloud test calls OpenAI (Human answers, 2026-11-25); the account file keeps mode 0600 and gains the issued client id and host id (a format version bump, read old files as signed out); the token stays out of logs, items and URLs; the PKCE, `state` and `nonce` checks stay. Boundary: sign-in (spec/TECHNICAL 6), so the adversary runs. The callback is `http://127.0.0.1:<port>/auth/callback` (SIWC-PATH, Human answers 2026-11-30); PKCE, `state` and `nonce` stay. Mac only: outcome 5, a deputy probe, no CI job (it needs the human's sign-in).

  Merged 2026-11-30 ~17:50 UTC by Deputy Scissors (PR #248, rebase 6d469bd4; builder claude, reviewer codex GPT-6 Sol, user-sim Claude routine; r1 2/2, r2 0/1 approve + user-sim ACCEPTED; ~5 h in flight). Digest: Alice signs in with ChatGPT with no registration by anyone: the first sign-in registers this install, later ones reuse the issued client id; refused grants write nothing and say why; refresh sends the issued id and resource and keeps the rotated token. Accepted: three issuer-side risks of r1 (app TECHNICAL 19.1). Polish #255. Sketch slip: outcome 1's 'dev's scripted issuer' is app test support. Left: outcome 5, the Mac probe (a real sign-in and one real openai stream reply) by the deputy with the human.

### S218: upkeep, the Windows flakes seen on S214's runs (#250, #251, #252, #253)

Sketched 2026-11-30 by Deputy Scissors. Builder codex by rule 3 (last two: S217 claude, S216 claude), reviewer claude. Exempt from size (upkeep). Beside S210: no shared file.

Issues (guards first): #250, #251, #252 (`node/tests/it/causes.rs`, `net/tests/it/regress_s80.rs`), #253 (`host/tests/it/program/hostile.rs`); all failed once on Windows at 03514c19 and passed on a rerun.

Outcomes: each flake's cause named in the PR and fixed at its cause (a guard test is never ignored); the Windows job passes three runs in a row at the head; the PR body lists `Fixes #<n>`; CI green on all three OSes.

Touches: `node/`, `net/`, `host/tests/it/program/` and what each cause needs. Protects: *guard*.

  Merged 2026-11-30 ~21:50 UTC by Deputy Paper (PR #258, rebase; builder codex, reviewer claude; r1 2/1, r2 1/3 (F2.ci: macOS never ran), r3 0/3 approve; ~6 h in flight, most of it macOS runner capacity). Digest: the Windows causes/hostile flakes are fixed at their cause (port race: UDP+TCP free-port check, one retry on iroh bind failure; ConnectionAborted in hostile.rs); Windows green 3/3 at the head. User-sim ACCEPTED; adversary not run (tests only). Polish #259.

### S223: upkeep, the macOS look flake and S218's polish (#257, #259)

Sketched 2026-11-30 by Deputy Paper. Builder codex by rule 3 (last two: S221 claude, S222 claude), reviewer claude. Exempt from size (upkeep). Beside S220: no shared file (#255 waits for S220, since its wording likely lives in `app/src/words.rs`).

Issues (guards first): #257 (`look::windows::ac3_ac4_ac6_ac8_library_details_confirm_install_and_badges`, failed once on macOS at 6d469bd4 on main and passed on a rerun), #259 (`node/tests/it/causes.rs` P2.1 to P2.3).

Outcomes: #257's cause is named in the PR and fixed at its cause, or, if it protects polish only, ignored with its cause after one diagnosis (factory/README.md, "Time and value"); #259's three items done; the PR body lists `Fixes #257` and `Fixes #259`; CI green on all three OSes.

Touches: the `look` test and what its cause needs (outside `host/src/agent/`, `app/src/words.rs` and `app/tests/it/agent.rs`), `node/tests/it/causes.rs`. Protects: *guard* (#257), *polish* (#259).

  Merged 2026-11-30 23:17 UTC by Deputy Scissors (PR #261, rebase 4c9a35b7; builder codex (GPT-6 Sol), reviewer claude; r1 1/2, r2 0/2 approve; ~1 h 20 min in flight). Digest: the macOS look test no longer fails at random (the 2 s self-refresh removed the element a later eval read), and node test diagnostics show stderr cleanly (#257, #259 closed). User-sim ACCEPTED; adversary not run (tests and briefs only). r1: the builder had rewritten the brief's acceptance to fit its diagnosis; restored. Polish #264.

### S220: Alice's coding agent runs programs in her workspace under the shell grant (main line, step 11, provider half)

Sketched 2026-11-30 by Deputy Scissors on the human's Q39 and Q42 answers (Human answers) and V27 (agentic-harness Human answers). Builder by rule 3 at dispatch; the other vendor reviews. The consumer half (agentic-harness: the provider mod's `claude-code-shell` grant and a shell profile) is sketched there beside it and builds against this interface as written (host 19.3), on dev's fake `claude`.

Story: Alice gives a mod the shell grant. A Claude session it starts can run `Bash`, `WebFetch` and `WebSearch` inside Claude's sandbox: it reads and writes in its workspace folders, reaches only the domains of its allowlist, and cannot read her other files or her Claude login.

Outcomes (user-sim on the real host with dev's fake `claude`; the real `claude` sandbox is a probe in CI on macOS and Linux):
1. `claude-code-shell.start` starts a session (no more `failed("the shell grant waits on section 18, Q39 and Q42")`); `Bash` runs in the workspace.
2. Reads are an allowlist: by default the workspace folders (plus the system and toolchain paths a command needs), so a read of a file elsewhere in her home (`~/.npmrc`, shell history) is refused; a probe in CI shows it on the real `claude` sandbox, or the PR names what the sandbox cannot enforce and the slice comes back `BLOCKED`.
3. No `CLAUDE_CODE_OAUTH_TOKEN` reaches a shell-grant start (Q39 b); a `Bash` child cannot print a Claude login.
4. Network: the domain allowlist as written; a name that resolves to a local address is the participant's to block, and host 19.3 and spec 6 say so in "Not protected" (V27).
5. host TECHNICAL 19.3, Q39 and Q42 (closed) and the shell grant's words say all this.

Touches: `host/src/agent/`, `host/TECHNICAL.md` (19.3, 18 Q39/Q42), `dev/` (fake `claude`), `spec/TECHNICAL.md` 6 if a row changes, host tests. Interfaces: `watane:host/claude-code-shell` as host 19.3 writes it (the WIT stays); the grant's settings, which the consumer half relies on. Constraints: no host egress component (V27); no cloud test calls a real provider; a probe that needs the real `claude` runs in CI. Protects: *core*. Boundary: spec TECHNICAL 6 (a mod's authority, the participant's files): the adversary runs.

  Merged 2026-11-30 23:47 UTC by Deputy Rock (PR #256, rebase 4b9a31ca; builder codex (GPT-6 Sol), reviewer claude; r1 5/9, r2 2/5, r3 0/4 approve after the r3 cut (#262); ~10 h in flight). Digest: a mod with the shell grant can now start a Claude session that runs Bash, WebFetch and WebSearch inside Claude's sandbox. Its reads stay in the workspace, no Claude login reaches it, and network access is limited to the allowlist. All of this was probed on the real `claude` on Linux and macOS. User-sim ACCEPTED; adversary HELD (4 risks accepted, Deputy decisions). Known limit: macOS listed HTTPS fails certificate verification (#262). Follow-ups #267 (probe first), #268.

### S225: upkeep, the consent clock flake and S223's polish (#263, #264)

Sketched 2026-11-30 23:20 UTC by Deputy Scissors. Builder codex by rule 3 (last two: S224 claude, S223 codex), reviewer claude. Exempt from size (upkeep). Beside S220: no shared file (#255 and #262 wait for S220: `app/src/words.rs`, `host/src/agent/`).

Issues, guards first: #263 (`consent::ac4_no_answer_in_600_s_on_the_test_clock_ends_consent_refused` failed once on macOS at 93af1f2c and passed on a rerun), #264 (drop the S223 regression test that pins nothing).

Outcomes: #263's cause is named in the PR and fixed at its cause, or, if the test protects polish only, ignored with its cause after one diagnosis (factory/README.md, "Time and value"); #264 done; the PR body lists `Fixes #263` and `Fixes #264`; CI green on all three OSes.

Touches: `host/tests/it/consent.rs` and what its cause needs (outside `host/src/agent/`, `app/src/words.rs` and `app/tests/it/agent.rs`), `app/tests/it/look.rs`, `factory/tasks/S223-2.md`. Protects: *guard* (#263), *polish* (#264).

  Merged 2026-12-01 ~01:35 UTC by Deputy Rock (PR #266, rebase 0c7c889f; builder codex (GPT-6 Sol), reviewer claude; r1 1/1, r2 0/1 approve; ~2 h in flight). Digest: the 600 s consent refusal test no longer fails at random. It waits for the host's own clock checks instead of the wall clock, and both of its halves are now checked by mutants (#263, #264 closed). User-sim ACCEPTED; adversary not run (tests and briefs only). Polish #271.

### S226: guard, the shell grant's open sandbox probes and S220's polish (#267, #268, #255)

Sketched 2026-11-30 23:58 UTC by Deputy Rock. Builder claude by rule 3 (last two: S225 codex, S224 claude), reviewer codex. Exempt from size: a probe of a possible secret leak (outcome 2 of S220, spec 6) does not wait for the next upkeep slice. It runs beside S225 and shares no file with it.

Issues, guards first: #267 (A3.3, macOS hard link out of the workspace; A3.4, unlisted curl; the A3.1 and A3.2 wording in spec 6 "Not protected" and host 19.3), #268 (S220 r3 polish P3.1 to P3.4), #255 (S210 sign-in error and status wording).

Outcomes:
1. In CI on macOS and Linux, a sandboxed `sh -c 'ln <private>/secret.txt ./hl && cat ./hl'` fails without printing the secret. If it prints the secret, the PR says so and the slice comes back `BLOCKED`: that goes to the human (spec 6).
2. In CI, a sandboxed `curl` to an unlisted host fails without TLS reaching that host, on both OSes.
3. Spec 6 "Not protected" and host 19.3 name A3.1, A3.2 and A3.4, as the S220 Deputy decision words them.
4. The work of #268 and #255 is done. The PR body lists `Fixes #267`, `Fixes #268` and `Fixes #255`, and CI is green on all three OSes.

Touches: `.github/scripts/s220-claude-probe.py` and the probe jobs, `spec/TECHNICAL.md` 6, `host/TECHNICAL.md` 19.3, `host/src/agent/claude/` (tests), `app/src/words.rs`, `app/FUNCTIONAL.md`, `app/TECHNICAL.md`, `app/tests/it/agent.rs` (outside `host/tests/it/consent.rs` and `app/tests/it/look.rs`, which S225 edits). Protects: *guard* (#267), *polish* (#268, #255). Boundary: spec TECHNICAL 6. The adversary runs on outcomes 1 and 2.

  Merged 2026-12-01 03:43 UTC by Deputy Paper (PR #270, rebase; builder claude, reviewer codex (GPT-6 Sol); r1 0/0 approve; ~4 h in flight). Digest: the shell grant's sandbox is now probed in CI on macOS and Linux against a hard link out of the workspace and a curl to an unlisted host, and both are refused; the S220 limits are named in spec 6 and host 19.3, and the sign-in wording is fixed (#267, #268, #255). User-sim ACCEPTED (after CI); adversary HELD. Follow-up #275 (RISK 4 egress variants, probe first).

### S229: upkeep, the pair trust flake and the consent clock check (#272, #271)

Sketched 2026-12-01 03:45 UTC by Deputy Paper. Builder codex by rule 3 (last two: S226 claude, S228 claude), reviewer claude. Exempt from size: upkeep lane. Runs beside S226 and shares no file with it; #273 (`app/src` chatgpt test) waits, since S226 edits `app/src`. No spec text changes, so no spec-check.

Issues, guards first: #272 (flaky `pair::s10_removed_or_expired_machines_lose_trust`, Windows), #271 (S225 P2.1, the consent 599 s check waits n + 3 polls).

Outcomes:
1. #272's cause is found and named in the PR. If a removed or expired machine can keep trust for any window, that is fixed at its cause (guard); if only the test races, the test is fixed. The test passes 50 runs in a row on Windows, Linux and macOS in CI.
2. `host/tests/it/consent.rs` waits for `n + 3` polls with the review's comment, and a widened-window mutant (WAIT=598 s) fails it.
3. The PR body lists `Fixes #272` and `Fixes #271`; CI green on all three OSes.

Touches: `net/tests/it/pair.rs`, `net/src/` only where #272's cause lives, `host/tests/it/consent.rs`. Protects: *guard* (#272, trust of a removed machine), *polish* (#271). Boundary: spec TECHNICAL 6 only if #272's cause is in the trust path; then the adversary runs on outcome 1.

  Merged 2026-12-01 06:03 UTC by Deputy Scissors (PR #278, rebase; builder codex (GPT-6 Sol), reviewer claude; r1 1/5, r2 0/3 approve; ~2.3 h in flight). Digest: a machine that is removed or expires loses trust without a window (#272: the test shared the unknown-peer budget with the removed peer's keeper; fixed at the test's limits, trust path held by the adversary), and the consent clock check waits n + 3 polls (#271). User-sim ACCEPTED; adversary HELD. Follow-ups #281 (guard), #282, #283 (polish).

### S230: guard, the shell grant's unlisted egress variants and the ChatGPT browser flake (#275, #273)

Sketched 2026-12-01 03:50 UTC by Deputy Paper. Builder codex by rule 3 (last two: S228 claude, S229 codex), reviewer claude. Exempt from size: a probe of a possible egress bypass (spec 6) does not wait for the next upkeep slice. Runs beside S229 and shares no file with it. Spec text changes only on a bypass, which goes to the human first, so no spec-check now.

Issues, guards first: #275 (S226 RISK 4: no_proxy, SOCKS, plain http, IP literal, other SNI, other port), #273 (flaky `chatgpt::tests::ac3_a_browser_gone_before_its_page_does_not_fail_or_hold_the_attempt`, Linux).

Outcomes:
1. In CI on macOS and Linux, a sandboxed command under the shell grant tries an unlisted host by each of the six variants, and each fails without reaching that host (a listener the job controls proves no connection arrived). A variant that reaches it: the PR says so and the slice comes back `BLOCKED` (spec 6; the human decides).
2. #273's cause is named in the PR and fixed at its cause, or, if it protects polish only, ignored with its cause after one diagnosis (factory/README.md, "Time and value").
3. The PR body lists `Fixes #275` and `Fixes #273`; CI green on all three OSes.

Touches: `.github/scripts/s220-claude-probe.py`, `.github/workflows/s220-claude-probe.yml`, `app/src/chatgpt.rs` (its tests, and the cause if it lives there). Not `net/`, `host/tests/it/consent.rs` (S229). Protects: *guard* (#275), *polish* or *core* (#273, by its cause). Boundary: spec TECHNICAL 6: the adversary runs on outcome 1.

  Merged 2026-12-01 06:19 UTC by Deputy Scissors (PR #277, rebase; builder codex (GPT-6 Sol), reviewer claude; r0 2/0 CI, r1 2/4, r2 0/4 approve; ~2.5 h in flight). Digest: CI now probes the shell grant's sandbox with six unlisted-egress variants (no_proxy, SOCKS, plain http, IP literal, other SNI, other port) on Linux and macOS, each with an unsandboxed control, and all are refused (#275); the ChatGPT browser-gone test is green on all three OSes again (#273). User-sim ACCEPTED; adversary BREACHED on the probe's own late-arrival check only (no sandbox breach) -> guard #285. R1.1, R1.2 accepted -> #286.

### S235: guard, the egress probe counts late arrivals; R1.1 and R1.2 written down (#285, #286)

Sketched 2026-12-01 06:22 UTC by Deputy Scissors. Builder codex by rule 3 (last two: S233 codex, S234 claude), reviewer claude. Exempt from size: #285 guards the CI probe of a security boundary (spec 6). Runs beside S233 and shares no file with it (S233: `net/`, `host/tests/it/program/hostile.rs`). The spec edits are the two lines #286 names, already decided (Deputy decisions, 06:19), so no spec-check.

Issues, guards first: #285 (the probe misses a sandboxed connection that arrives after the tool returns; riders P2.2 and P2.4 from the S230 r2 review), #286 (record R1.1 and R1.2).

Outcomes:
1. The adversary's late-arrival red test from the S230 r2 review (PR #277) is in and passes: a sandboxed connection that reaches the listener after the tool returns fails the probe. The probe jobs stay green on Linux and macOS.
2. Plain-http and ip-literal are sent through the sandbox's proxy explicitly, and their results show the proxy's refusal, on both OSes.
3. `spec/TECHNICAL.md` 6 and `host/TECHNICAL.md` 19.3 say, under Not protected, that the allowlist names a host, not a port, SNI or Host; `app/TECHNICAL.md` 19.1 records the half-close limit.
4. The PR body lists `Fixes #285` and `Fixes #286`; CI green on all three OSes.

Touches: `.github/scripts/s220-claude-probe.py`, `.github/scripts/test-s230-egress.py`, the probe workflow, `spec/TECHNICAL.md` 6, `host/TECHNICAL.md` 19.3, `app/TECHNICAL.md` 19.1. Protects: *guard* (#285), *polish* (#286). Boundary: spec TECHNICAL 6 (the adversary runs on outcome 1).

  Merged 2026-12-01 ~08:35 UTC by Deputy Rock (PR #288, rebase; builder codex GPT-6 Sol, reviewer claude; r1 1/2, r2 0/5 approve; ~1.8 h in flight). Digest: the CI egress probe catches late arrivals per case and fails closed without proxy variables; fixes #285 #286. Polish: #293, #294.

### S237: a mod's page follows another mod's event through its own re-emitted event (Initiative part: collective-stack / P10)

Sketched 2026-12-01 07:25 UTC by Deputy Scissors. Builder claude by rule 3 (last two: S235 codex, S236 codex in attitudes), reviewer codex. Main line: collective-stack's watane part for ST1. Waits for S235 to merge (both edit `host/TECHNICAL.md`). Exempt from size: a contract test the whole initiative's capabilities rely on (C6), with no host code. spec-check not run: one note in host TECHNICAL 16, worded by the ledger.

Initiative part: collective-stack / P10 done, ledger https://github.com/civic-tech-pioneer/watane-mods/blob/main/initiatives/collective-stack.md (dfa65fc). Copied verbatim from the ledger:

Story:
| 1 | ST1: Alice rates her backlog with two agent raters and sees where they split | rating showcase page: one-click demo, lens switch people/agents/both, split and divergence marked, worklist | attitudes core (D1, demand 4), rating (3), watane interface test (D11) | agreed |

Part:
| ST1 | watane | P10: a contract test provider event -> importer subscription -> importer's own event -> importer page, on two fixture mods; a note in host TECHNICAL 16 (Provides) naming the re-emit pattern. No host code. | owns "a runtime that connects mods through typed interfaces" | none | no | agreed, ready | |

Demand:
| D11 | every capability | watane | ST1+: a mod provides a typed interface other mods import, and an event its importers' pages can follow | C6 |

Contract it owns:
| C6 | watane | every capability | Mod-to-mod typed interfaces as built (spec TECHNICAL 3, 4; host 4.5, 6.4, 9.1 to 9.3). An event reaches the subscribing mod's export only; its pages get it when that mod re-emits its own event (host 8.5: watane.js "reaches only its own mod"). | owned by watane: P10's two-fixture-mod test | agreed |

Outcomes:
1. Two fixture mods: a provider exports a typed interface and an event; an importer subscribes, re-emits its own event, and its page receives it. A host integration test runs this on the real host, and fails when the importer's re-emit is removed.
2. The test also shows the provider's event does not reach the importer's page directly (host 8.5: watane.js reaches only its own mod).
3. host TECHNICAL 16 (Provides) names the re-emit pattern in one note.
4. No host code changes; CI green on all three OSes.

Touches: `host/tests/it/` (one new module), fixture mods under the host's test fixtures, `host/TECHNICAL.md` 16. Interfaces: none new (C6 as built).

Digest: a mod's page now follows another mod's event through its own re-emitted event, proven on the real host by two fixture mods (C6, P10 done). Builder claude, reviewer codex; 1 round (r1 0/0, approve). Merged #295 2026-12-01 ~10:00 UTC; in flight 08:38-10:00 (1.4 h).

### S233: guard, a removed machine stops getting gossip; trusted bytes leave the unknown bucket; the hostile-body flake (#281, #282, #283, #280, #279)

Sketched 2026-12-01 06:05 UTC by Deputy Scissors. Builder codex by rule 3 (last two: S231 claude, S232 codex), reviewer claude. Exempt from size: #281 is a guard on a boundary (net TECHNICAL 6) and does not wait. Runs beside S230 and shares no file with it (S230: `.github/scripts/`, `app/src/`). No spec text change planned, so no spec-check; a limit that must be written into net TECHNICAL 6 instead of fixed comes to the deputy first.

Issues, guards first: #281 (guard: a removed iroh-gossip neighbour keeps receiving own-machine hints), #282 (core: a connection admitted as unknown keeps charging trusted sync bytes to the unknown pool), #283 (polish: no test for the final-second refusal in `Gate::accept`), #280 and #279 (one flake: `program::hostile::ac4_chunked_and_declared_oversized_bodies_never_change_state`, Windows, `hostile.rs:194` unwrap on None).

Outcomes:
1. Once the server applies a removal, the removed machine receives no further own-machine hint over gossip (channel key, seq, entry id); a test with a removed gossip neighbour shows it, and fails on main.
2. After a peer becomes trusted, its sync bytes on an earlier unknown-admitted connection are no longer charged to the unknown pool; a test shows it.
3. #283's test from the S229 r2 review is in, and the two mutants it names are caught.
4. #280's cause is named in the PR and fixed at its cause; the test passes 20 runs in a row on Windows in CI. Both #280 and #279 close.
5. The PR body lists `Fixes` for #281, #282, #283, #280, #279; CI green on all three OSes.

Touches: `net/src/` (gossip, allow), `net/tests/it/`, `host/tests/it/program/hostile.rs` and, only if the flake's cause is there, the host code it names. Protects: *guard* (#281), *core* (#282), *polish* (#283), flake (#280). Boundary: net TECHNICAL 6; the adversary runs on outcomes 1 and 2.

Digest: a removed machine stops getting gossip hints: topic ids carry the list seq and removed peers' gossip links close on the list change (guard #281-#283, flakes #279 #280). Builder codex, reviewer claude; 2 rounds (r1 1/6, r2 0/4); R1.2 R1.3 R2.1 accepted. Merged #289 2026-12-01 ~10:25 UTC; in flight 06:10-10:25 (4.3 h). Polish #297-#301.

### S238: fix, a real ChatGPT sign-in fails because the ID token carries no plan (S210 outcome 5)

Sketched 2026-12-01 07:40 UTC by Deputy Scissors, from the human's real sign-in on the Mac: "the ID token did not check: the subject or plan was empty" (app/src/chatgpt.rs:685). Signature, issuer, audience, nonce and the `chatgpt.tokens.use.direct` grant all passed; the plan is display only. Builder claude (rule 4: `app/`, which the Codex cloud cannot build), reviewer codex. Exempt from size: it unblocks S210 outcome 5 and watane-factory JF1-3. Waits for S235 to merge (both edit `app/TECHNICAL.md` 19.1). Deputy decision (rung 1, cheap to undo, no check weakened): the plan is optional.

Outcomes:
1. With the scripted issuer, an ID token whose `https://api.openai.com/auth` object lacks `chatgpt_plan_type`, or which has no such object, signs in: the account is kept and Settings shows ChatGPT signed in with no plan line. An empty `sub` still fails the check, as do every other check of step 5.
2. When the plan is missing, the app's local log names the keys present in the verified claims and in the auth object, names only, never a value; no token or claim value reaches a log, item or page (a test shows it).
3. app TECHNICAL 19.1 step 5 and the Settings words say the plan is shown when the verified claims carry it.
4. CI green on all three OSes. The deputy then asks the human for a second real sign-in.

Touches: `app/src/chatgpt.rs`, `app/src/words.rs`, the Settings group, `app/tests/it/` (the sign-in tests), `dev/` scripted issuer if it cannot leave out the plan, `app/TECHNICAL.md` 19.1. Protects: *core* (the main line's real sign-in).

Digest: a real ChatGPT sign-in no longer fails when the ID token carries no plan; the plan is optional and a diagnostic names the claim keys. Builder claude, reviewer codex; 1 round (r1 0/2); user-sim by Claude (Codex env lacks glib). Merged #296 2026-12-01 ~10:25 UTC; in flight 08:38-10:25 (1.8 h). Polish #302-#304. Waiting on the human: one real ChatGPT sign-in on the Mac (S210 outcome 5).

### S242: upkeep: guard and flake first, then net polish from S233

Sketched 2026-12-01 10:35 UTC by Deputy Paper. Builder codex, reviewer claude. Upkeep lane; exempt from size. Its outcomes are each issue's check.
Issues, guards and flakes first: #291 (flaky, Windows: find the cause), #297, #298, #299 (net core), then #300, #301 (spec line), #293, #294 (S235 egress probe and its macOS time). The PR body lists `Fixes #n` for each.
Touches: `net/`, `.github/scripts/`, the flaky test's module, net TECHNICAL 6. Not `app/` (S241).

Digest: guard and flake upkeep: the Windows 413 flake (#291) fixed in the test with one-byte-over checks that also pin the limits; the removed-peer gossip test (#300) now fails without the close; egress probe controls pinned (#293); net polish #297-#299, #301. Builder codex, reviewer claude; 2 rounds (r1 3/5, r2 0/4); R2.1 accepted (precedent S233, net TECHNICAL 6). Polish #308-#310; #294 stays open. Merged #306 2026-12-01 ~13:20 UTC.
