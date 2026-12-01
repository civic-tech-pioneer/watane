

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
