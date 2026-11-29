# Deputy decisions before 2026-11-27

Moved out of `PLAN.md` on 2026-11-27. Each one is past the human's veto window. Each still has to
be written into the spec that owns its fact (an accepted risk under that spec's "Not protected"
or known limits; a rule in its section) and then deleted from here: https://github.com/civic-tech-pioneer/watane/issues/62. Review
leads treat these as precedent, as they did under `Deputy decisions` in `PLAN.md`.

- 2026-11-26 (deputy-7) S129 R1.1 to R1.3 accepted: R1.1 is host 19.9's stated intent (a fixture key, preview only); R1.2 the ready line's writer is the maker's own binary (spec/TECHNICAL 6 out of scope); R1.3 outcome (2) is checked in watane only as serve's `judge_origin`, the provider page is agentic-harness S127's. undo: a test slice for (2) on the app.
- 2026-11-25 (deputy-6, S126 r1) accepted: R1.1 a failed `timers_removed` inside a running host (a redb write fault, no crash) leaves timer rows a same-identity reinstall inherits until the next open sweeps them (no named attacker can fail the write); R1.2 `remove` can be starved by a mod that keeps its call lock busy (availability only; `disable` first lets it through). Undo: sweep or refuse an identity with rows before an install commits; a busy error kind.
- 2026-11-25 (deputy-6, S125 R1.4) accepted, rung 1: a judge origin with an unspecified, loopback or private literal (`https://0.0.0.0`, `https://0x`) is not refused; the participant types it and the provider needs a matching consented Http grant, and a self-hosted judge on the LAN stays possible (host 19.4 judge binding; dist 5.9 guards reads, not this). S126 writes it under host 19.4 "Not protected". Undo: refuse those literals in `judge_origin`.
- 2026-11-25 (S125 r1) accepted: R1.1 two Windows host timing flakes outside the slice (rerun green; Leftovers guard); R1.2 run threads may outlive the home lock at drop (unchanged behaviour; a live run caught at drop); R1.3 the explicit unlock assumes no fork without exec (no such path); R1.4 a judge origin of `0.0.0.0` or `0x` (needs the participant's own Http grant for it; predates S125; Leftovers spec call). Undo: the Leftovers items.
- 2026-11-25 (S122 r1) accepted: R1.1 a kept judge key stays in use, its section hidden, after `claude-code` is withdrawn (W39 holds: it still goes only to its judge; the section fix in Leftovers); R1.2 local folders with one slug share one identity and so one key (host 4.1, by design, confirmed at install); R1.3 a judge folder with too-wide modes, or a prune I/O error, starts the app failed (fails closed; only a local program can cause it); R1.4 a caller holding a key learns which granted host is its judge origin (low value). Undo: the Leftovers item; a host refusal of `judge` without the grant.
- 2026-11-25 (S118 r1) accepted: the existing unsigned `local/<slug>` identity rule stands; a different local package with the same slug can recover retained records after Alice approves Storage.
- 2026-11-25 (S116 r1) accepted: R1.1 every `HostError::Refused` on the interactive app install path reads as a decline (the host can refuse there only because Alice declined); R1.2 a manager install with a New or Update entry follows the publisher with no follow line in its consent (app TECHNICAL by design, same class as S113 R2.1, now limited to changed releases).

- 2026-11-24 (S114 r2) accepted: R2.1 the home lock may close just before the database if a thread holds the database past the host at process exit and a restart follows at once; R2.2 a dangling `scripted-responses.json` symlink reads as no script; R2.3 by design (host 19.9) a request without `account: "openai"` to api.openai.com still goes to the real host, with no token.

- 2026-11-24 (S113 r2) accepted: R2.1 a no-op managed install (a hostile mod holding Manage, a deliberate unfollow, an approved read prompt) re-follows the channel Alice unfollowed; already on main; nothing installed, no grant or given base. 'After host.install succeeds' does not yet require a plan entry to change. Undo: follow only fetched items whose entry is not `Change::Unchanged` (Leftovers).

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
- S83 (2026-11-16): the app learns of an install over POST /api/install through host
  `Confirm::installed(&Installed{requester,new,updated})`, a default no-op method called once after each
  install that wrote the catalog (host 12.1); the app applies the main-mod rule there for every requester.
  Additive: undo is removing one default method. Not (b) app memory (lost if the app quits, decides before
  success) or (c) an exception for programs. Built in S84.
- The human (2026-11-16) answered step 10's questions (host/TECHNICAL 18): Q28 (a) every removal is a
  request; Q29 (a) enable is a request; Q30 (b) a manager may ask to install from any link, after a
  first consent "<mod> asks to read <link>"; Q31 (b) a direct `open-page(local)` that opens no window
  while a consent is open; Q32 (b) "Deny and stop asks from <mod>" in the consent view, which
  withdraws `Manage`; Q33 (a) as for every grant. Q30, Q31, Q32 are built in S82.
- S53 (2026-11-15): with the publish-under-an-org question open, S53 ran J5 up to Carol's publish and
  left the fork to fake-gh (option b), so no public flag was added before the human answers.
- S43: `share::fork` takes the ReleaseRef (a `Package` has none; dev TECHNICAL 12 corrected); the
  clone gets the `http.lowSpeed` limits; `publish.fork_unavailable` names `<uo>/<un>`; a rerun
  after a declined first push reports `created: false, forked: false`, because `mod.toml` already
  names the fork.
- S48: dist `NothingToUnfollow { channel }` (unfollow only); DD-34: a provider base ends the reads
  only when its stored view then holds the wanted release; host messages show `<fp>/<slug>` (the
  JSON `missing` keeps the full key); candidates sort by natural order.
- S45: `HostError::AmbiguousProvider { consumer, provider, candidates }`; `DistError::NotFollowed
  { channel, local_only }`; dist DD-31 to 33 (hint bases in trust order, stop at the first Current
  or Behind; the no-record cache-hit link is the first base in trust order).
- S40: `new --from` runs no gh; the fork uses the forks REST API (`gh repo fork` refuses `--remote`
  with a repository argument and silently renames an existing fork); an unfinished fork of the
  right parent is adopted; tags are the ReleaseRef; `--push` always needs gh (W30); a failed push
  is finished with the commands in `publish.push_failed`, not a rerun.
- S40 (the human, 2026-11-13): step 6 uses real GitHub forks. `new --from` clones and verifies
  (no gh); the derived mod's first `publish --push` runs `gh repo fork`, pushes to its own default
  branch; S40's own-repository path stays as the fallback (fork exists, upstream gone, no upstream).
- S39: app 503 `unavailable` -> `env.host_not_running` (exit 3); other app 5xx -> new `host.failed`
  (Refused, exit 4); 4xx stays `host.refused`. Every 10.1 answer check -> `host.refused [bad_answer]`
  with an "update the watane app" fix. dev maps pkg's "defined in two locations" for its own
  package to the own-package violation (no pkg change). All in dev TECHNICAL.
- S36: dev reads only the key and slug of a link text (dev cannot depend on dist's Link); the app
  validates the link (dev 10.1). fake.json `fetch` is keyed by link text or ReleaseRef, values
  {release, package path}; an unknown key gets 409 `fetch_refused`; fake.json `providers` goes into
  the publish answer (dev 15.3). `ac10_endless_test` split: the default suite asserts code and
  message with a 60 s guard, the timing test keeps 7 s. S33's spec debt fixed (pkg 4.7, dev 2.4).
- S34: new `HostError::BadRequest` (`bad_request`, 400) for an invalid bind. 4.5: a bind's `to` must
  be installed or in the same plan; at most one bind per consumer and provider; remove never fails
  on a link (the provider stays unbound), a plan still refuses ambiguity.
- S33: the 30 s publish was the cold Rust build and test pipeline, not dev (a warm one takes 4 to 6
  s). `search` accepts `--dir`, ignores it, and hides it from its help. Generic app-error fix: "The
  watane app could not complete this command; ask the person to check the watane app".
- S31: pkg owns two fixed messages, the pkg/dev interface: `deps.json lists mods:<slug> but
  wit/world.wit imports none of its interfaces` and `deps.json lists this mod itself as
  mods:<slug>` (own wins, one violation); dev's WIT reader is gone. `fake-watane` answers
  `/api/search` with fake.json `"search"`, default `{"indexes":0,"results":[]}`.
- S30: `publish.version_exists` keeps its code and exit 1; the release and link go into `result`
  (2.3 allows a result on a failure). `local_dependency` does not query the app (DEV-S-30: the host
  receives no request). `link: none yet` applies to publish's link only; the global `null ->
  missing` rule stays.
- S27: a busy port shows "Port P is in use, maybe by another watane app. Start this one with
  --port <n> or WATANE_PORT=<n> ..." in the window and once on stderr; the app does not fall back to
  another port itself. A decline is recognised by host's `refused` code, kept in memory only;
  `ModView.offerGrants` lists the offered release's grants that the installed mod lacks. dist's
  BadReason maps to `bad_input` with app words. `app/ui/words.js` holds UI text helpers.
- S24: new route `GET /api/releases` (`{"releases":[{slug,version,release,seq,link|null}]}`); a
  duplicate publish answers 409 `version_exists` (was `publish_refused`); both additive (app
  TECHNICAL 8.1.1, dev TECHNICAL 14). dev checks the release list after the status check and before
  the build (`publish.version_exists`, class 1, with the existing link). A late approval is handled
  by the rerun reporting the release; host is untouched. Builder progress is one `building <slug>`
  line; text mode prints object lists with indexed keys (`pages.0.slug`).
- S1: the host installs a folder by copy with a temporary package digest until pkg `pack` lands
  (host §15, Q12); only throwaway preview homes store it.
- S1: host recovery restores a committed `.old` mod before deleting leftovers (Q13); the home lock
  is held before the marker is created (Q14).
- S1: `run.json` means "listening"; only the ready line means "initial mods installed".
- S1: `serve --stop` finds the preview by the mod path's hash alone, so it works on a broken or
  deleted mod folder.
- S2: `Host::open(home, Limits)` until home mode; `Caller` is only `Page`; no depth or hop limits yet.
- S2: event imports are linked as no-ops until S3; the storage grant check inside state waits for
  `revoke`.
- S2: install copies `logic.wasm` with the folder, then `check_component` and compile; mods with
  calls or subscriptions to other mods are refused until links land.
- S2: the engine turns Wasm threads off and refuses shared memory (host Q15 to Q17).
- S2: `serve` runs check and build only; the outside-read check and reproducible bytes wait
  (`ponytail`).
- S3: events reach only the emitter's own pages (`changed` and the events); subscribers wait for
  links. The page bus lives in `Host` (broadcast, 1024). host adds `tokio-stream` 0.1 for SSE.
- S3: the outbox holds JSON, not WIT values with hops (host Q18; revisit with subscribers).
- S3: ending streams on disable or remove, and hop and delivery limits, wait (host §15 S3 cut).
- S3: pages reload only when the package id changes.
- S4: `serve` runs the whole `test` pipeline first; failing tests start no preview and leave a
  running one alone.
- S4: unit tests keep typed WASI instances linked (wasmtime 48's `define_unknown_imports_as_traps`
  breaks resource identities); non-WASI imports trap; TCP, UDP and name lookup are off.
- S4: `Harness` has only `call`; `deliver` joins with links (step 2), `functions()` with S5.
- S4: the outside-read check on unit-test builds stays deferred with DEV-S-10 (S8).
- S5: `Host` gains only `functions`, `set_toolset`, `issue_token`, `end_token`, `Served::mcp_url`;
  `remove_toolset`, `toolsets`, `tokens` wait for the app. `set_toolset("preview")` is `bad_name`
  in every home. `/mcp/<toolset>` is on the API host names with a 1 MiB body limit.
- S5: `Host::functions` is the listing; `Harness::functions` waits for `test.uncovered`.
  wit-parser is pinned `=0.254.2` (the version in `Cargo.lock`).
- S5: `serve`'s `next` is `watane-dev test --json` only when the test pipeline fails.
- S6: `fake-watane` moves to step 2; only the home-host scenarios (S-25 to 31) need it.
- S8: dev scans and clears both `<crate>.d` and `<crate>-*.d`, and touches the copied crate root
  so cargo writes fresh dep-info; only the mod crate rebuilds.
- S8: the host unpacks into a new `staging/<hex>/mod/`; the link refusal still runs before pack.
- S9: the program runs participant homes (`--home`, `Mode { Home, Preview }`); until the app's
  Confirm lands, a home acts as "no app": installs that need confirmation are 403 `refused`.
  No-arg `watane` opens the default home on port 47341 (host 15 "S9 cut", Q22).
- S9: repeated `Host` headers are 421; a missing page file is 404 on any method; the connection
  closes after a body-size refusal (host 8.1 to 8.3, Q21).
- S6: doctor's `next` is `watane-dev new <slug> --json` with no gaps, else `watane-dev doctor --json`;
  a missing vendor folder's fix is `<abs dev>/scripts/vendor.sh` in doctor, `test` and `serve`.
- S6: a refused `serve` warns `preview.previous` when a preview of that folder still answers.
- S10: `Info.plist` has an ATS exception for `localhost` and its subdomains (insecure HTTP only, no
  arbitrary loads); without it macOS loads no mod page. host Q10 verified for WKWebView (`::1`
  works); WebKitGTK still open (stage F).
- S11: host fixture `list` renamed `shelf` (`list` is a WIT keyword, refused as a slug).
- S11: host links, missing providers, cycles and order are built on the preview `install_folders`
  path only; `Host::plan`, `Source` and confirmation stay with app stage B (S12).
- S11: no global call lock: per-mod call locks plus per-emitter ordered delivery.
- S11: `Harness::deliver(function, args)` takes `<short iface>.<fn>` of a subscription export,
  caller `mod:<provider slug>`. `changed` goes only to mods whose state bytes changed.
- S11: serve `next`: success gives the served mod's own page (the last entry, providers come
  first), null when it has no page; an `env.*` refusal gives `watane-dev doctor --json`; a
  provider's failure gives `watane-dev test --json --dir <provider>`.
- S13: dev tests share one warm cache folder per test binary (a copy at a new path builds cold:
  the path is in the rustflags). A command test may be removed once a unit test proves its rule;
  5 were, each named in TECHNICAL 15.2's replacement table. DEV-S-27 to 31 are marked planned.
- S23: `add` reads a relative provider from the current folder; when it is not a mod, `usage.provider`
  names the canonical path and this rule. The declined-install text says `--wait <seconds>`. The
  build progress line goes to stderr before every mod build (release and unit).
- S21b: host recovery repacks a release-installed folder with `pack(dir, true)` (source kept); local
  mods still `pack(dir, false)` (host Q26). The app's API router takes a dist-only handle (no
  server/Core cycle). Restoring the same key again is idempotent; a different key into a home that
  has published is refused.
- S21c: dist error texts use `escape_debug()` with no Debug quotes, and a variant never prints its
  own `source()` (`Io` shows only its path; `Log`, `Package`, `Release` transparent; dist TECHNICAL
  3.1). The app's `cause_chain` appends a cause unless the text so far equals it or ends with ": "
  plus it (app TECHNICAL 13). dev `publish` checks local providers, host status, the pipeline,
  pack, then posts. DEV-S-31 for a logic mod is `slow:`; the default suite proves `--no-source`
  with a page-only package. The template guide does not mention publish (cap; `--help` covers it).
- S47: a mod with `logic.wasm` and no `logic/Cargo.toml` is prebuilt (dev TECHNICAL 7.1, 10.2
  step 5): `test`, `serve` and `publish` skip the build and unit tests, keep the wasm and run the
  contract tests against it; `result.build` and `result.unit` are null. This reverses S11's
  stale-wasm rule (`contract::ac5_s11_test_rejects_stale_wasm_without_manifest` became
  `ac5_s47_test_accepts_prebuilt_wasm_without_manifest`). Deriving under a new slug keeps the wasm
  and warns `new.prebuilt_renamed` rather than refusing the rename, which would break J5.
- S42: the GitHub fork (the forks API, branch `watane`, `publish.fork_unavailable`) stays in dev
  stage 11 (S43), as the build plan and DEV-S-50/51 have it, against the S42 sketch: its tests need
  S43's clone folder. In S42 a derived mod gets a plain new repository (`forked: false`, no warning).
- S42: a prebuilt mod (a `logic.wasm`, no `logic/Cargo.toml`) commits its `logic.wasm`; a built one
  does not (dev 10.4.1 step 6, section 11). This answers S47's watch item.
- S42: the `publish.push_failed` fix is the failed command and the rest of its list, with no
  "Fix the cause" prefix; the message reads `<command> failed: <stderr>` (dev 2.2, 10.4.1).
