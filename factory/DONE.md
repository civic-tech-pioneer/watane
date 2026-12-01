

### S244: upkeep: S242 follow-ups, the macOS egress self-test time, the macOS sandbox TLS cut

Sketched 2026-12-01 13:30 UTC by Deputy Rock. Builder claude (rotation: S242 and S243 were codex), reviewer codex. Upkeep lane; exempt from size. Its outcomes are each issue's check. spec-check: not run (upkeep; its one spec edit is the wording #309 gives).
Issues, guards first: #262 (core: HTTPS to a listed domain inside the macOS shell-grant sandbox fails certificate verification; find the cause on `probe (macos-26)`; if the fix needs a host change outside the shell grant, say so in the PR and leave the issue open with the finding), then #308 (pin the per-case arrival check and the exact request target), #310 (the removed-machine test must not pass on a slow runner), #294 (the macOS egress self-test time: bring it back near the 77 s it took at S235 r1, or record why not on the issue), #309 (PEERS.md:338 wording). The PR body lists `Fixes #n` for each it fixes.
Touches: `.github/scripts/`, `.github/workflows/` (the probe job), `net/tests/it/sync.rs`, `spec/PEERS.md`, the shell grant's sandbox settings in `host/` only if #262 needs them. Not `app/`, `pkg/`, `dev/` (S241). #302-#304 wait for S241 (`app/TECHNICAL.md`).
Mac-only checks: #262 and #294 run in CI's `probe (macos-26)`.

Digest: upkeep: the macOS egress self-test back from 441 s to 16 s (#294, no reverse DNS), the S242 probe and test pins (#308, #310), PEERS wording (#309); #262 (TLS inside the macOS sandbox) diagnosed and left open for the human (loosening trustd access). Builder claude, reviewer codex; 1 round (r1 0/1). Polish and R1.2 in the issue filed at merge. Merged #316 2026-12-01 ~15:50 UTC (squash 14725682).
