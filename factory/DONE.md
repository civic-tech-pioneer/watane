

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
