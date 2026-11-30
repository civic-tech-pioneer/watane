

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
