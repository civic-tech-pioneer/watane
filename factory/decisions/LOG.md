# Deputy decisions before 2026-11-27

Moved out of `PLAN.md` on 2026-11-27. Each one is past the human's veto window. Each still has to
be written into the spec that owns its fact (an accepted risk under that spec's "Not protected"
or known limits; a rule in its section) and then deleted from here: https://github.com/civic-tech-pioneer/watane/issues/62. Review
leads treat these as precedent, as they did under `Deputy decisions` in `PLAN.md`.

- 2026-11-26 (deputy-7) S129 R1.1 to R1.3 accepted: R1.1 is host 19.9's stated intent (a fixture key, preview only); R1.2 the ready line's writer is the maker's own binary (spec/TECHNICAL 6 out of scope); R1.3 outcome (2) is checked in watane only as serve's `judge_origin`, the provider page is agentic-harness S127's. undo: a test slice for (2) on the app.
- 2026-11-25 (deputy-6, S126 r1) accepted: R1.1 a failed `timers_removed` inside a running host (a redb write fault, no crash) leaves timer rows a same-identity reinstall inherits until the next open sweeps them (no named attacker can fail the write); R1.2 `remove` can be starved by a mod that keeps its call lock busy (availability only; `disable` first lets it through). Undo: sweep or refuse an identity with rows before an install commits; a busy error kind.
- 2026-11-25 (deputy-6, S125 R1.4) accepted, rung 1: a judge origin with an unspecified, loopback or private literal (`https://0.0.0.0`, `https://0x`) is not refused; the participant types it and the provider needs a matching consented Http grant, and a self-hosted judge on the LAN stays possible (host 19.4 judge binding; dist 5.9 guards reads, not this). S126 writes it under host 19.4 "Not protected". Undo: refuse those literals in `judge_origin`.
- 2026-11-25 (S125 r1) accepted: R1.1 two Windows host timing flakes outside the slice (rerun green; Leftovers guard); R1.2 run threads may outlive the home lock at drop (unchanged behaviour; a live run caught at drop); R1.3 the explicit unlock assumes no fork without exec (no such path); R1.4 a judge origin of `0.0.0.0` or `0x` (needs the participant's own Http grant for it; predates S125; Leftovers spec call). Undo: the Leftovers items.
- 2026-11-25 (S122 r1) accepted: R1.1 a kept judge key stays in use after `claude-code` is withdrawn (W39 holds: it still goes only to its judge); R1.2 local folders with one slug share one identity and so one key (host 4.1, by design, confirmed at install); R1.4 a caller holding a key learns which granted host is its judge origin (low value). Undo: a host refusal of `judge` without the grant.
- 2026-11-25 (S118 r1) accepted: the existing unsigned `local/<slug>` identity rule stands; a different local package with the same slug can recover retained records after Alice approves Storage.
- 2026-11-24 (S114 r2) accepted: R2.1 the home lock may close just before the database if a thread holds the database past the host at process exit and a restart follows at once; R2.2 a dangling `scripted-responses.json` symlink reads as no script; R2.3 by design (host 19.9) a request without `account: "openai"` to api.openai.com still goes to the real host, with no token.

- 2026-11-24 (S111 r1) accepted: R2 api.openai.com response headers (openai-organization, openai-project, set-cookie) reach the mod: account identifiers, not credentials, and a mod cannot send Authorization or Cookie (one sentence in 19.4; the fix, if ever: drop them in `head_item`); R3 extra request headers on POST /v1/responses (the host sends only the checked route; the fix, if ever: an allow list); R5 the request body can start OpenAI work that outlives the stream (plan usage, section 6 Not protected); R6 underscore header names (no proxy in the host's client).

- 2026-11-24 (S103 r2) borrowed authority (a tool running as its handle's origin client) may only do work that ends with the call: `agent-tools.open`, timers and streams are refused under it (host 19.5). Clause: W39 (a mod in the middle gains no authority), HOST-F-68. Rulings narrow: no binding of deferred work to consents. Undo: lift the refusal once deferred work is bound to its source consent. Accepted: F2.3, a mod update racing a queued tool dispatch gives a generic error instead of `unknown-tool` / -32602 (still refused).

- 2026-11-24 (S110 r2) accepted: the workspace's `unsafe_code` is `deny`, not `forbid`, so that `watane-log-windows-fs` can allow it; that it stays the one such crate (spec/TECHNICAL 2) is kept by review, not by the build. Undo: back to `forbid`, with windows-fs listing its lints itself.

- 2026-11-24 (S103 r1) accepted: a picked path changed by another same-user program after the last canonical check while a consent waits (host 14, Not protected); the pre-initialize Stop gap (an interrupt during a consent wait leaves the question open) goes to agentic-harness's console (its Upkeep: Stop maps to cancel before `initialized`).

- 2026-11-24 (S103) host 18 Q49 (a) and Q50 (a) accepted: each was open with (a) recommended, the stricter option, cheap to undo (deny lines; one table and one check); S103's foreman built them. Q38 stays the human's (Waiting on the human); S103 built (b), which keeps (a) open. Undo: as host 18 states for each.

- 2026-11-23 (S100, ninth adversary pass) Not accepted: `clean_runs` killing a recorded pgid at open without checking it is still this home's run, and `probe()` killing its group after the reap. Same class as the stop() pgid reuse the human vetoed; added to S100's last answer round as item 5.
- 2026-11-23 (the human's answers, through the monitor) S100-CAP: "One more round": one answer round for F5.1 and F5.2,
  then a sixth Codex review limited to them and their tests. S105-CHURN: "(a) Fail closed", built in S105's r2 answers.
  S100 risks: two vetoed and folded into S100's last answer round, off host 14 'Not protected': stop() killing a process
  that reused the pgid (clear the group at reap), and kept ask input counted by JSON length while held parsed (count what
  is held, or keep the raw bytes). Accepted and dropped from reports: the detached grandchild holding stdout, the symlink
  swap before claude's open, one stream filling its client's budget.
- 2026-11-23 (the human's answer, S101 accepted risk: root adding `::1` after bind, host 8.1 and 14 'Not protected'): "Let's park this one as a non-security risk, not something that I want to regularly revisit, so no need for it to be confronting me with this every report. I will revisit it myself at some point; it's good to keep in general certain decisions in logs that are known limitations or risks." Stays logged where it is; not in reports or status lists. The same holds for every accepted risk or limit: log it once where it belongs, never re-surface it in reports.
- 2026-11-23 (S100, H2 wire form, cross-project): a file-tool `ask`/`check` item carries a top-level `"path"` with the absolute path, symlinks resolved; `input` stays as `claude` sent it; absent when unresolvable or refused. This is the form agentic-harness TECHNICAL 9.6 left to stage B's first slice; the kernel (agentic-harness S36) reads it. A `can_use_tool`/`hook_callback` before `system/init` passed is denied at once, pushing nothing. Approved by the human 2026-11-23: "Sounds good. Approved." No longer a pending veto.
- S96 (2026-11-22): Q46 confirmed: a mod stream depends on the consumer's `Call` grant and the link `open`
  ran through; a side disabled and enabled again while an `open` is in flight keeps the stream (host
  19.2). Q47 and Q48 are fixes, not questions: they go to Leftovers for the next upkeep slice.
- S83 (2026-11-16): host `Confirm::installed(&Installed{requester,new,updated})` is a default no-op
  method called once after each install that wrote the catalog (host 12.1). Additive: undo is removing
  one default method. Built in S84.
- The human (2026-11-16) answered step 10's questions (host/TECHNICAL 18): Q28 (a) every removal is a
  request; Q29 (a) enable is a request; Q33 (a) as for every grant.
- S48: dist `NothingToUnfollow { channel }` (unfollow only); DD-34: a provider base ends the reads
  only when its stored view then holds the wanted release; host messages show `<fp>/<slug>` (the
  JSON `missing` keeps the full key); candidates sort by natural order.
- S45: `HostError::AmbiguousProvider { consumer, provider, candidates }`; `DistError::NotFollowed
  { channel, local_only }`; dist DD-31 to 33 (hint bases in trust order, stop at the first Current
  or Behind; the no-record cache-hit link is the first base in trust order).
- S34: new `HostError::BadRequest` (`bad_request`, 400) for an invalid bind. 4.5: a bind's `to` must
  be installed or in the same plan; at most one bind per consumer and provider; remove never fails
  on a link (the provider stays unbound), a plan still refuses ambiguity.
- S1: the host installs a folder by copy with a temporary package digest until pkg `pack` lands
  (host §15, Q12); only throwaway preview homes store it.
- S1: host recovery restores a committed `.old` mod before deleting leftovers (Q13); the home lock
  is held before the marker is created (Q14).
- S2: `Host::open(home, Limits)` until home mode; `Caller` is only `Page`; no depth or hop limits yet.
- S2: event imports are linked as no-ops until S3; the storage grant check inside state waits for
  `revoke`.
- S2: install copies `logic.wasm` with the folder, then `check_component` and compile; mods with
  calls or subscriptions to other mods are refused until links land.
- S2: the engine turns Wasm threads off and refuses shared memory (host Q15 to Q17).
- S3: events reach only the emitter's own pages (`changed` and the events); subscribers wait for
  links. The page bus lives in `Host` (broadcast, 1024). host adds `tokio-stream` 0.1 for SSE.
- S3: the outbox holds JSON, not WIT values with hops (host Q18; revisit with subscribers).
- S3: ending streams on disable or remove, and hop and delivery limits, wait (host §15 S3 cut).
- S3: pages reload only when the package id changes.
- S5: `Host` gains only `functions`, `set_toolset`, `issue_token`, `end_token`, `Served::mcp_url`;
  `remove_toolset`, `toolsets`, `tokens` wait for the app. `set_toolset("preview")` is `bad_name`
  in every home. `/mcp/<toolset>` is on the API host names with a 1 MiB body limit.
- S5: `Host::functions` is the listing; `Harness::functions` waits for `test.uncovered`.
  wit-parser is pinned `=0.254.2` (the version in `Cargo.lock`).
- S8: the host unpacks into a new `staging/<hex>/mod/`; the link refusal still runs before pack.
- S9: the program runs participant homes (`--home`, `Mode { Home, Preview }`); until the app's
  Confirm lands, a home acts as "no app": installs that need confirmation are 403 `refused`.
  No-arg `watane` opens the default home on port 47341 (host 15 "S9 cut", Q22).
- S9: repeated `Host` headers are 421; a missing page file is 404 on any method; the connection
  closes after a body-size refusal (host 8.1 to 8.3, Q21).
- S10: host Q10 verified for WKWebView (`::1`
  works); WebKitGTK still open (stage F).
- S11: host fixture `list` renamed `shelf` (`list` is a WIT keyword, refused as a slug).
- S11: host links, missing providers, cycles and order are built on the preview `install_folders`
  path only; `Host::plan`, `Source` and confirmation stay with app stage B (S12).
- S11: no global call lock: per-mod call locks plus per-emitter ordered delivery.
- S21b: host recovery repacks a release-installed folder with `pack(dir, true)` (source kept); local
  mods still `pack(dir, false)` (host Q26). Restoring the same key again is idempotent; a different key into a home that
  has published is refused.
