

### S206: watane guard: the CI flakes in app, dev and host, and dev's hidden-directory churn (upkeep lane, guard)

Sketched 2026-11-30 by Deputy Paper. Builder codex by rule 3 (last two handed out: S205 claude, agentic-harness S204 codex). Reviewer claude. Exempt from size (upkeep); a second watane upkeep slice beside S201 because it guards `main`: #228 alone held a PR's CI for 75 minutes (README, "Time and value"). Runs beside S201 (`pkg/`, `install/`, `dist/`, `log/`); the folders are disjoint. spec-check not run: no rule changes. Gate scan: no human gate.

Issues: #228 (host `streams::ac3_s50` hangs on ubuntu), #87 (host `s100_fix12_ac1`), #192 (dev `publish::ac4`), #136 (app `manage::adv_s113`), #135 (app `build_on::windows::ac5_s23`), #227 (dev `check`'s `files()` pre-scan fails `internal` on hidden-directory churn, S201 r2), #230 and #231 (S205 polish).

Outcomes: each flake is found at its cause and fixed there, with a test that fails before the fix where the cause can be forced (a guard test is never ignored); a test that can hang has a bounded wait so a hang fails in seconds, not at the job's 75 min timeout; `watane-dev check` under hidden-directory churn in `ui/` exits 0 or gives `changed`, never `internal` (#227's case as a red test); #230 and #231 done; the PR body lists `Fixes #<n>` per issue; CI green on all three OSes.

Touches: `host/` (tests, `src/` only at a flake's cause), `dev/` (`src/` for #227, tests, TECHNICAL wording), `app/` (tests, `src/` only at a flake's cause). Constraints: no interface, format or flag change; no edit in `pkg/`, `install/`, `dist/` or `log/` (S201); no weaker check. Protects: *guard*. Boundary: none moves, so no adversary.

  Merged 2026-11-30 ~06:55 UTC by Deputy Paper (PR #235, rebase 9af34244). Digest: host streams::ac3_s50 now forces the two-item batch that hung it (#228) and fails a hang in 10 to 21 s; watane-dev check reports hidden-directory churn as `changed`, never `internal` (#227, 0 of ~7,000 runs vs 49 of 2,000 before); dev's publish timing test bounds only what dev 9.7 step 5 times (#192); #135, #136 and #87 were traced to cause fixes already on main (52cfa5e3, f02b67a8) and closed; #230, #231 done. Builder codex, reviewer claude: r1 0/3 approve, user-sim ACCEPTED, adversary not run (no boundary). Polish: #238.
