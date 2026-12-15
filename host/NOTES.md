# S84 — Installed hook

`Confirm::installed` receives one report after `Host::install` commits the
catalog and swaps the registry. The report keeps the requester and lists
new and updated local names in install order. Unchanged entries do not
appear. An unchanged-only plan, a denial, or a failed install sends no report.
The callback runs synchronously on the host thread and must not block.
Its default body does nothing, so earlier Confirm implementations still work.

The tests in `tests/api.rs` cover the public type and default method,
the W37 local API path, app and manager updates, unchanged entries,
missing providers, stale plans, and rollback when the catalog write fails.
The recording callback checks the durable catalog and current registry.

No dependency or spec change was needed. The existing section 12.1,
stage 12, and W37 test-plan row already describe this interface.

Validation uses the shared `$CARGO_TARGET_DIR`. The fixture build passed;
seven rebuilt collect fixtures differed in bytes, so their committed
artifacts were restored. The default host suite passed (181 tests, four
ignored timing tests). Build, clippy with warnings denied, and fmt passed.
The serial run with `--include-ignored` passed all 185 tests.

## Moved from TECHNICAL.md by the capability split (2026-12-14)

The build plan (section 15) and the questions for spec/ (section 18) were records inside the
contract. They moved here whole; the rules they state hold where the capability documents say so.

### 15. Build plan

#### S1 page-only cut

The first slice builds only preview homes, folder installation, static pages,
the status and install routes, and the program. Logic parts are refused with
`invalid_mod` and "logic parts arrive in a later step". There is no state,
toolset, token, MCP or home mode. The ready line has null `mcp` and `token`.
Until runtime limits and modes join, `Host::open(home: &Path)` opens a preview,
and `Host::serve(port: u16)` serves it. The full signatures in 2.1 join with
their stages. The fixed view types in 2.1 and 2.4 already keep their full fields.
`Host::install_folders(&[PathBuf], port: u16)` is the page-only catalog
transaction used by the program and install route. `Served::ready()` builds
the fixed Ready value from the running server and catalog.
The program accepts `--preview`, `--port`, repeated `--install`, and
`--version`; other arguments, including no arguments, are `usage` errors.

Install uses `pack(dir, false)` and `package.unpack(staging)` as in 4.2.
The package id is the canonical `package.id()`. Recovery compares installed
folders with `pack(dir, false)?.id()` before restoring committed `.old` bytes.
Grants and links are empty. Equal package ids do not write
the catalog. The only dependencies are pkg, axum, tokio (including signals),
serde, serde_json, thiserror, getrandom, and dev reqwest and tempfile.
S1 fixtures are plain page folders. The Wasm fixture build script of 13.1
joins with runtime fixtures; S1 requires build, test, clippy and fmt checks.

Startup holds the lock before reading or creating the home marker. `run.json`
is written atomically once the server listens; the `--install` folders are
installed after that, and the ready line follows them. So `run.json` signals a
listening server, and only the ready line signals that the initial mods are in. On recovery, restore a `.old` directory when it matches the
committed catalog package and the current directory does not; then remove
uncommitted directories. This preserves the commit point of 4.3.

#### S2 cut

`Host::open(home: &Path, limits: Limits)` still opens only a preview.
Runtime core runs top-level calls with `Caller::Page`. Install stages
`logic.wasm` through pkg pack/unpack, checks the staged
component with pkg, and compiles it before the catalog commit. Open compiles
installed components again. S11 extends this path with preview links and
keeps the unpacked world check before compilation.
Preview grants each declared grant. The state import's Storage grant check
joins with revoke; FUNCTIONAL S5 waits for that step. Undeclared imports
fail installation.
The engine also sets `wasm_threads(false)`: Wasmtime's resource limiter
cannot bound shared memories. No accepted linear memory bypasses the limiter.
The added runtime dependencies are wasmtime and wasmtime-wasi 48.0.11,
redb 4.5 for state, and blake3 1.8 for state identity keys.
State opens lazily on the first logic call, or at open when its database
already exists, so an empty page-only home needs no state directory.

#### S3 cut

Outlets queue named JSON arguments in the call's outbox. A successful state
commit publishes the events to the emitter's pages, then `changed` if bytes
changed. Each mod queues its publication before releasing its call mutex.
Publication keeps that mod's commit order; unrelated mods run independently.
The host owns one broadcast channel with capacity 1024. `/events` filters by local
name, recovers from lag with `changed`, pings after 15 idle seconds, and ends
on server shutdown. Updates with a different package id keep identity and
local name, and send `reload` after the catalog commit and registry swap.
The SSE adapter uses `tokio-stream` 0.1 with `sync`: Axum requires a Stream
and does not re-export the trait; the wrappers supply it and channel polling.
S11 adds subscribers, links and hop and delivery counting. Lifecycle
operations still wait for participant catalog stages.

#### S4 cut

Stage 5's Harness part uses the existing preview open and folder install
path, runs page calls without a server, and returns their values and emitted
events. S11 links fakes and adds `Harness::deliver` for subscriptions.
`FunctionInfo` joins with toolsets in S5; `Harness::functions` stays deferred.
Harness homes use `getrandom`;
`tempfile` stays a dev-dependency. Missing Origin errors name the absent header.

#### S5 cut

Stage 4 adds `functions`, `set_toolset`, `issue_token`, `end_token`, and MCP
on the API host at `/mcp/<toolset>`. MCP has its own 1 MiB body limit;
the local API's 64 KiB limit does not apply. The preview program issues
one token with handle `preview` after installation and prints its MCP URL
and token in the existing Ready fields. Tokens stay in memory as hashes.
`remove_toolset`, `toolsets`, and `tokens` are available in the app agents view (S58 completes host stage 4).
`Harness::functions` remains deferred. The existing preview-only open and
serve signatures stay until participant homes arrive. `wit-parser` 0.254.2
reads only doc comments; compiled types supply function metadata and schemas.

#### S9 cut

`Mode` is `pub enum Mode { Home, Preview }`. `Host::open(home, mode, limits)`
opens either kind of home and checks its fixed marker before recovery.
`Mode::Home` has no `app` field until confirmation joins in step 2. It always
behaves as no app: status reports `app: false`, and an install that needs
confirmation returns `Refused("no app is attached to confirm the install")`.
The program defaults to `default_home()` and `DEFAULT_PORT` (47341) in home
mode. Preview still defaults to port 0 and alone accepts `--install` and
prints an MCP address and token. Home ready lines have null MCP and token.

#### S11 cut

Stage 2 now runs on preview folder installs. Preview links every declared
call and subscription to a compatible local provider, rejects missing
providers and call cycles, and persists links in provider-first order.
Subscription cycles are allowed; their order breaks ties by local name.
Nested providers have their own memory limit. Event delivery runs
without mod locks, with shared hop and delivery limits. Each emitter queues committed events before releasing its call
mutex. A queue head becomes ready after its invoking chain releases its
mod locks. Callers drain their own ready events, one at a time per emitter.
They release queue locks before invoking a subscriber and hold no emitter
lock. Subscriber invokes take their normal per-mod call locks. A caller
waits when another call has an earlier event of the same emitter.
Each original call waits for its own deliveries. Page batches retain each
mod's commit order and become publishable when that call's event chain
finishes. Each changed mod gets one `changed` message at its last page
batch of that chain. Only changed state bytes add this message. Queue locks
only protect enqueue, dequeue and publication; they never cover a call.
This keeps nested calls and event cycles free of publication lock waits.
This ends the S2 link refusal, S3 subscriber deferral and S4 fake/deliver cuts.
Harness imports use fakes and subscriptions use `deliver`; Harness functions,
participant confirmation and revoke remain deferred.

#### S12a cut

Stage 5 adds participant folder plans, scripted app confirmation, persisted
grants and lifecycle operations. `Mode::Home { app }` attaches `Confirm`;
`serve(port, extra_api)` accepts the app router. `install_folders` stays a
synchronous preview and quiet-update wrapper. Participant installs that
need consent use async `install`. Plan staging ends on drop or install.
Toolsets and live token metadata complete stage 4. Release sources, network
grants and Harness functions remain deferred. Axum middleware applies the
common host and Origin guards before the merged API router. No dependency
is added.

| Stage | Build | Needs | Until it exists | Done when |
|---|---|---|---|---|
| 1 Runtime core | engine, limits, `Ctx`, state store, `watane:host` interfaces, JSON encoding, top-level call; fixtures `counter`, `echo`, `hog` | none | load a mod through a crate-private `RawMod { local, identity, package, component bytes, grants, links }` built by the test | `tests/it/json.rs`, S4 to S9 pass |
| 2 Links and events | nested calls, stubs, outlets, delivery, hops, page bus; fixtures `shelf`, `recs`, `loop-*` | none | `RawMod` with hand-written links | S10 (through `recs`), S24 to S26 pass on `RawMod` |
| 3 Server and pages | routing, `/call`, `/events`, files, CSP, `watane.js` | none | `RawMod` | `tests/it/program/pages.rs`, page rows of `tests/it/program/hostile.rs` pass |
| 4 Tools | toolsets, tokens, MCP | none | `RawMod` | `tests/it/mcp.rs` passes |
| 5 Catalog and home | home layout, lock, `installed.json`, plan, install, update, remove, grants, confirmation, import check, local API, `Harness` | `pkg`: section 17 without `Release` | write the catalog logic against `RawMod` first; do not write a second `mod.toml` or WIT reader; wire `Mod::read` in when pkg lands | S16 to S23, S25, S28 to S30 pass |
| 6 Program | `watane` binary, ready line, `run.json`, signals | stage 5 | none | S1 to S3 pass; `dev`'s `serve` drives a preview (J1 with `dev`) |
| 7 Network grant | wasi:http hooks; fixture `net` | stage 5 | none | `tests/net.rs` passes |
| 8 Releases | `Source::Release`, section 5.2 | `log`: `Entry`, `Log` (tests); `pkg`: `Release` | none; the stage waits | S31, S32 pass; J3 with `dist` and `app` |
| 9 Binds (step 5) | `Bind`, `plan_with`, 4.5, `binds` in `installed.json`; the preview rule of 4.2 step 7 | stage 8 | none | S33 to S35 pass (`tests/it/binds.rs`); J5 with `dev`, `dist` and `app` |
| 10 Collect (step 9) | 9.4; the outlet row of 6.4; collect edges in 4.2 step 8; the 5.3 rule; collect fakes in `Harness` (2.6); fixtures `menu`, `item-*` | stage 5; `pkg` stage 9 (`World::collects`) | none; the stage waits for pkg | S36 to S39 pass (`tests/it/collect.rs`); J9 with `dev` and `app` |
| 11 Manage (step 10) | `manage` in `wit/host.wit`; the linker row and 6.10 (reads, reductions, the request table, effects after the chain, the grant checks); `Confirm::{manage, reduced}`, `Requester::Mod`, `ManageRequest`, `Ask`, `ManageOutcome`, `Reduction`; the 12.1 rule for `Requester::Mod`; the `catalog` page message; the 5.3 rule; manage fakes and `Outcome.manages` in `Harness`; fixture `manager` | stage 5; `pkg` stage 11 (`Grant::Manage`, `World::manage`) | none; the stage waits for pkg | S40 to S47 pass (`tests/it/manage.rs`); J10 with `dev` and `app` |
| 12 Installed hook (W37) | `Confirm::installed` and `Installed` (12.1), called from `install` | stage 5 | none | the W37 row of `tests/it/program/api.rs` passes; every earlier test passes unchanged (the default body) |
| P16 Folder | `tests/it/folder.rs::p16_folder_two_fixture_contract` with `folder-holder` and `folder-bystander`: holder reads the host-made root, bystander fails; `folder_no_supplied_path`, `folder_withdraw_keep_return_and_delete`, `failed_delete_becomes_inaccessible_orphan_and_does_not_block_open`, `folder_manager_withdraw_keeps_files_and_cannot_request_grant`, `tests/it/folder_store.rs::host_created_root_rejects_replacement_and_confines_read_write`; `tests/it/claude.rs::settings_deny_folders` | pkg PickedFolder; fixed parent | `std::fs` and literal `<home>/folders/` prefix, never host path report; F-RUN-7, F-RUN-13, F-INST-5, spec 6 |
| P21 Followed read | `tests/it/followed_read.rs`: `followed_read_two_fixture_contract` (preview eligibility, path, withdrawal and bystander), `followed_read_real_https_connection_count` (granted holder, refusal before a connection, no new read after withdrawal), `followed_read_absent_grant_has_no_connection`, `followed_read_missing_and_unavailable_source`, `followed_read_harness_fake`, `followed_read_fixture_is_preview_only`; `src/followed_read.rs` tests: `paths_and_addresses`, `checked_https_get_uses_one_resolution_and_stays_beneath_base`, `redirect_head_body_and_timeout_are_bounded`; fixture mods `followed-reader-holder` and `followed-reader-bystand` | pkg FollowedRead; app source; preview fixture | literal HTTPS server connection count and request paths; F-RUN-14/15 |
| P22 Env and scope | `tests/it/env.rs::env_prefix_exact_and_host_owned`, `preview_env_fixture_only`; `tests/it/scope.rs::scope_current_caller_only`, `scope_only_update_asks` | pkg Env, request scopes; app consent; fixture process | granted and withheld reads, caller frames, literal values; F-VAULT-4/5 |
| P16 Followed keys | `tests/it/followed_keys.rs`: fixture scope, missing location, compromised flag, withdrawal, home refusal and Harness fake result shape; `https_stream` keeps legacy POST | pkg FollowedKeys | fixture mod and hand-written JSON | F-RUN-7, F-RUN-10, F-RUN-11 |
| A1 Streams, requests, timers (step 11) | `streams`, `timers`, `caller.identity`, the host-only exports in `wit/host.wit` (19.1); H1 (19.2) with the page connection id (8.2, 8.4, 8.5, 9.3); H5 (19.6, the chain rule of requests and stream effects, 6.6 step 4) and H7 timers with the `timers` table (7); the linker rows and fakes (6.4, 19.1); fixtures `latch`, `relay`, `relay-front`; `Outcome.requests`; the feature `test-streams` (19.9) | stage 5; `pkg` stage 12 (the step 11 rows of 4.5, `World::host_exports`, 4.6) | `RawMod` and the test streams of 19.9 for host streams | agentic-harness cases 7, 20, 21; 36 and 51 (host parts); 58 (host part); S48 to S56 of FUNCTIONAL; the budgets of stage A; V8 recorded (`tests/it/streams.rs`, `requests.rs`, `agent_load.rs`) |
| A2 Claude Code (step 11) | H2 (19.3): launch, run, control protocol, folders, the `ask-resolved` and `wrapped` items (19.3; Q35, Q36); `host-info` (19.1, Q34 decided: the interface in `wit/host.wit`, its linker row, the `host` table of 7, the fake); the doc comment of `caller` in `wit/host.wit` lists `host` among `who()`'s values (19.1; S96's user-sim; with it every fixture copy of `host.wit` and the plan hashes that include one); the connection-replaced message of `watane.js` (8.5); R7: a stream that ends from the producer side while its consumer holds a deferred batch delivers the held and queued items after `resume`, then `ended` (19.2, Deferred batch; S69); `claude-code`, `claude-code-shell`, `claude-session`; `claude-types`; `AccountSource::claude_binary` (19.4); the grant checks and stubs; dev's `fake-claude`; `set_fake_claude` and `watane --fake-claude` (19.9) | A1; `pkg` stage 12 (`Grant::ClaudeCode`, `ClaudeCodeShell`; the `host-info` row of pkg 4.5, added in the same slice); dev 18 | `Mode::Home` with no app: `no-app` | agentic-harness cases 10 to 18 (host parts) and the host parts of the other stage B cases; no workspace consent yet (scratch workspace only); `host-info` and the restart rule: `generation()` is raised by one at each `Host::open` and is the same between; S63, S64 (`say` part), S67, S69 |
| A3 Consents and tools (step 11) | 19.7 (`Confirm::consent`, `consents` in `installed.json`, withdrawal); H4 (19.5); `consent-pending` | A2; app 19.2 | a fake `Confirm` | the workspace consent held before `initialized`; withdrawal ends dependent streams and closes handles; case 31 `consent` part at the host; the budgets of stage C; S61, S62, S65, S66, S68 |
| A4 HTTPS streams, `openai` (step 11) | H3 (19.4) with the account `openai`; `AccountSource::openai_token`, `AccountError::Unavailable`; `Account`, `account_changed(&Account::OpenAi)`; debug-only `set_test_net` (19.9); the SSE parser of `https_stream.rs`; dev's `ScriptedResponses` | A3; app 19.1; dev 18 | a fake `AccountSource` | agentic-harness cases 3, 19 (`openai`); the budgets of stage D; S64 (header part) |
| A5 Judge (step 11) | the account `judge` (19.4): binding, `no-account`, `judge_origin`, `account_changed(&Account::Judge { .. })` | A4; app 19.4; dev 18 judge origin | the same fakes | agentic-harness cases 19 (`judge`), 32, 33 (host parts); the budgets of stage E |

Step 10 is done when J10 passes with `dev` and `app` (app 17).

Step 11 (W38): A1 to A5 map to stages A to E of agentic-harness TECHNICAL
17 (A1 is its stage A; A2 its B; A3 its C; A4 its D; A5 its E). Each is done
only when its tests pass; the agentic-harness slice that uses a stage names
the same interface and fakes it until the watane stage merges.

**A1 (S96), sized.** One slice builds: the WIT of 19.1 for `streams`,
`timers`, the three host-only exports and `caller.identity`; the table, FIFO
delivery, batches, `taken`/`defer`, `resume`, the lag clock, the deferral
backstop, the byte budgets and the ends of 19.2; page connection ids and their
lossless queues (8.2, 8.4, 8.5, 9.3); request effects after a durable commit
and timers (19.6, 7); the fixtures `latch`, `relay`, `relay-front`;
`Outcome.requests`; the feature `test-streams` (19.9). No `claude`,
HTTPS, handle or consent code. Its tests: agentic-harness case 7 (a failed
batch is redelivered once, same numbers, duplicates dropped), 20 (a timer due
during downtime fires after start; a firing for a cancelled id is ignored), 21
(kill after the commit of a request and before its effect: the effect happens
once after restart; the effect tested is a timer, the only request that
outlives a restart, 19.6), 36 (host part: `defer` gives the same batch after
`resume` and nothing before; two defers never end the stream `consumer-failed`;
a deferred call's pushes and writes are gone; a deferred host stream stops
reading its source), 51 (host part: a page that stops reading ends `lagging`
after 10 s; a page that takes a few items and stops: the same; a consumer that
never resumes ends `consumer-failed` after 5 minutes, with a clock the test
controls), 58 (host part: producers past an origin client's 128 MiB or the
host's 512 MiB get `full`; a page connection past 16 MiB ends and its streams
end `lagging`).

**A2 in two slices (S99's foreman, 2026-11-22).** S99 (agentic-harness S35,
one turn) builds: `host-info` (19.1, 7); the doc comment of `caller`; the
connection-replaced message of `watane.js` (8.5); R7 (19.2); the WIT linking of
`claude-types`, `claude-code`, `claude-code-shell` and `claude-session`; the
launch document of 19.3 with every field parsed and checked; the scratch
workspaces (Folders); the run (binary, version, process group, `runs/pids`,
the fixed environment, the host's `--settings=` with the protected paths, the
protected reads and `sandbox.allowUnsandboxedCommands: false` for every start);
steps 1 to 4 of the control protocol for lines (`initialize`, the `init`
match, `initialized`, `wrapped`, lines unchanged); `say`, `interrupt` and
`compact`; `AccountSource` (19.4, `claude_binary` the only method the host
calls yet), `Confirm::accounts`, `set_fake_claude` and `watane --fake-claude`;
dev's `fake-claude`. S99 left the asks and checks cut: `ask: true`, a
`pre-tool-check`, an `agent-handle` (A3) and a non-empty `skills` were
`bad-launch {field, reason}` naming the stage, `answer` was `unknown-ask`, and a
`can_use_tool` or `hook_callback` was answered deny at once. `claude-code-shell.start`
checks its grant and its launch, then its stream ends `failed("the shell grant waits
on section 18, Q39 and Q42")`.
**S100 (agentic-harness S36, 2026-11-22) lifts that cut for asks and checks.** It
builds: `ask: true` (`--permission-prompts=host --permission-prompt-tool=stdio`) and
`pre-tool-check {timeout-s: 5..120}` (the PreToolUse hook of `initialize`, and the
step 2 check of its answer: otherwise the stream ends `mismatch(hooks)`); the `ask` and
`check` items, their `expires-at` on the host clock and the one `ask-resolved` that
closes each (`answered`, `expired`, `cancelled`); `claude-session.answer` with the
checks of 19.3 step 5 made at the call, the third rule of the protected reads (a path
resolved with symlinks, `src/agent/claude/paths.rs`), `control_cancel_request`, and
`interrupt` closing the open asks and checks. A request that the launch did not ask for
(a `can_use_tool` without `ask`, a `hook_callback` without `pre-tool-check`) or that
is malformed is still answered deny at once and pushes nothing; `answer` to an id that
is not open is `unknown-ask`. Still cut: `agent-handle` (A3), a non-empty `skills`,
the shell grant's sandbox; each still names its stage. A `hook_callback` is taken
for the host's whatever its `callback_id`: the host registers one callback.

**A3 in two tasks (S103).** S103's first task (host) builds the workspace half of A3:
`Consent`, `ConsentRequest`, `ConsentAnswer` (19.7) for all three kinds, `Confirm::consent`
(default `Refused`), `InstalledMod.consents` (3.3), `Host::withdraw_consent`; picked folders in
`workspace` and `extra-workspaces` (19.3, Folders: resolved at the call, the consent asked at
apply before the process, `consent-pending`, `consent-refused`); the protected paths once per
workspace root (Q49); the `sessions` table and the session rule (Q50, 7); `via` in the workspace
key (Q38). The account consent is only a type until A4. The second task (agent tools) builds
the toolset consent and the handles of 19.5, and fills `agent::consent::withdrawn` for them.
**Built (S103, second task):** `agent-tools` (`open`, `describe`, `call`, `close`) in
`src/agent/tools.rs`: the handle table, the toolset consent asked on a thread of its own, one
token per handle (`Host::issue_agent_token`, bound to the toolset name `agent`), the jobs with
their keys, and the annotations `@parallel` and `@idempotent` read from the doc comment;
`/mcp/agent` (10.3); `agent-handle` in a launch with the MCP config on fd 3 (19.3, The run);
the toolset rows of withdrawal (`withdrawn` closes the handles and ends their jobs `gone`);
`remove` and a `grant` of `Manage` drop a mod's names from the stored lists (4.4); the
reserved toolset name `agent` (10.1). `agent-handle` is no longer cut.

**Budgets of stage A** (the "Load" kind; all p95; a slow test on a stage's
fakes, recorded with the date and the machine below; a stage is done only
within them). Load: 8 host streams × 100 items/s of 1 KiB from a test source
in the host's own tests, through a mod consumer (`relay`) to a page
connection. Item delay, source to page: at most 50 ms. `cancel` to `ended`:
at most 250 ms. Writer busy share (the share of wall time the host's state
writer spends in commits, fsync included, over the run): at most 10%. State
bytes written per item: none (the forwarding `relay` reads its two routing keys
per batch, about 100 bytes, which `Host::test_stats` also counts and the load
test records apart).

**V8 record.** V8 (the probe of agentic-harness TECHNICAL 16) runs the A1
prototype through three layers (host stream, a mod consumer, a page consumer)
and measures order, delay and the cost of one fsync per commit (N4, 19.6). The
numbers, the date and the machine go here; whether to change 19.6 "Durable
first" is the human's. The run is the load of `tests/it/agent_load.rs`
twice: `relay` forwarding with no write, then with one state write per batch
(`forward(.., true)`: one commit, so one fsync, per `items` call). Record for
each: p50 and p95 item delay source to page, items out of order or missing
(must be 0), commits, and the mean time per commit (`commit_time / commits`
of `Host::test_stats`). agentic-harness keeps its own copy of the record (its
TECHNICAL 16); its slice copies these numbers.

Run of 2026-11-21 (`cargo test --release --test it -- --ignored ac13`; 60 s per
run, 8 streams × 100 items/s of 1 KiB, 48 000 items each; 4 cores,
`Linux 6.18.44-fc-v726 #1 SMP PREEMPT_DYNAMIC x86_64`, a virtual machine, real
fsync on its disk):

| Run | p50 delay | p95 delay | out of order or missing | commits | mean per commit |
|---|---|---|---|---|---|
| `relay` forwarding, no write | 1.72 ms | 3.25 ms | 0 | 0 | none |
| one state write per batch | 3.39 ms | 6.36 ms | 0 | 47 483 | 0.31 ms |

With one write per batch the writer was busy 24.5% of the wall time (one
fsync per commit, N4): over the 10% of the stage A budget, which only the run
with no write must meet. The human decides whether 19.6 "Durable first" changes.
The first runs of the test showed a 45 ms p95: Nagle's delay on the server's
sockets (small SSE writes). The server now sets `TCP_NODELAY` (`src/server.rs`).

**Budget record (stage A).** The numbers of the stage A budgets above, from the
run of 2026-11-21 on the machine of the V8 record (4 cores, a virtual machine),
the run with no write: item delay source to page p95 3.25 ms (budget 50 ms);
`cancel` to `stream-end` 0.5 ms (budget 250 ms; one measurement, not a
percentile); writer busy share 0.0% (budget 10%); state bytes written per item
0, read per item 103 (the routing keys, see above). All within the budgets.

**A4 (S111, s111-2), built.** `https-stream.start` (19.4) in `src/agent/https_stream.rs`: the
checks at the call, the apply under the catalog lock with the grants and the origin client,
one HTTPS connection per stream (hyper over rustls, section 1), the first item and the SSE or
64 KiB items, `idle-s`, the account `openai` with its consent (19.7) and token, and the table of
live streams that ends them `gone` on a withdrawal, a sign-out (`Host::account_changed`), a
revoked `Http` grant, a disabled, removed or updated side, and the host closing. The feature
debug-only `Host::set_test_net` (19.9); `Account` and its re-export; the fixture `https`
(`tests/fixtures/src/https`). Tests: `tests/it/https_stream.rs` with a TLS server of its own
(rcgen certificates for `api.openai.com` and `second.test`, on 127.0.0.1) and a fake
`AccountSource` and `Confirm`; the release cfg check is its slow test
`ac8_...` (`cargo tree -e features -i watane-host --workspace --edges normal`). The tests run on
Windows too, but the `tools/call` half of AC6, which needs the token that only a `claude` process
reads on fd 3 (19.3), runs on Unix only. dev's `ScriptedResponses` meets the host in s111-3.

**Budget record (stage D).** The stage D budget is decided here: **p95 delay from the server's
write of an event to the `items` call of the consumer mod at most 50 ms, over 1 000 events**, one
event every 3 ms of about 200 bytes through the real connection (TLS, hyper, the hub) to the
`https` fixture, which writes its tally in one state commit per batch (one fsync, 19.6). The slow
test `https_stream::ac7_stage_d_budget_...` prints the numbers. Run of 2026-11-24 (debug build,
`cargo test --test it -- --ignored https_stream::ac7 --nocapture`; 4 cores, `Linux 6.18.44-fc-v819`,
a virtual machine with a real fsync): p50 0.96 ms, p95 39.8 ms, max 198 ms. The p50 is the connection's own cost; the tail waits for the consumer's durable commit (one
fsync per batch, 19.6), which this run did not separate out.
Backpressure is not a budget but a rule, tested: a consumer that defers stops the reading (400
events of 128 KiB: the server's writes block after fewer than 300), and `resume` delivers every
event once, in order.

**Budgets of stage B, the host part** (deputy's ruling on review r1 of S100,
2026-11-23, after agentic-harness TECHNICAL 17's stage B row: 8 fake `claude`
sessions, 2 owners, each 50 deltas/s and 5 finished entries/s of 4 KiB; item delay
source to page at most 100 ms, `interrupt` to `idle {interrupted}` at the page at most
1 s, writer busy share at most 50%, state bytes per finished entry at most 2 MiB within
10% between transcripts of 10 and 10 000 entries). That row is a kernel-plus-host
budget, measured end to end in agentic-harness S36; source to page, interrupt to idle
at the page and the state bytes per entry are S36's. The host's share, a slow test
`tests/it/agent_load.rs::stage_b`, at that load (8 streams on host's fixture fake, 4
started and consumed by each of 2 consumer mods, each line stamped with its write time
on the host's clock): item delay host to consumer at most 100 ms; an `ask` taken at
most 100 ms; `answer` to the `control_response` on stdin at most 50 ms; `interrupt` to
its `ask-resolved` and to the turn's `result` taken at most 1 s; `cancel` to `ended` at
most 250 ms; writer busy share at most 50% (the host's own share recorded apart from
the consumers'). Every line arrives once and in order. dev's `fake-claude` `load` step
produces the same load for S36 (dev 18.2).

**Stage B host record** (S100, 2026-11-23; `Linux vm 6.18.44-fc-v726 #1 SMP PREEMPT_DYNAMIC
x86_64`, `nproc` 4, a virtual machine with a real fsync; nothing else running, load average
0.5 to 0.7; `cd host && cargo test --test it agent_load::stage_b:: -- --include-ignored` three
passes in a row, every budget met in each; re-run by the foreman 2026-11-23 after review r3
and s100-fix14, nothing else running, load average 0.8 to 0.9). The load of
`tests/it/agent_load.rs::stage_b::ac1_stage_b_load`: 8 sessions, 4 on each of the consumer mods
`claude` and `claude-b`, on the fixture fake `claude` in its rate mode (50 deltas and 5 entries
of 4 096 bytes a second, each line stamped with its write time; 10.6 s before the interrupt,
about 4 660 lines, none out of order or missing, every one once). The test asserts, per stream,
the delta rate and the entry rate (counts of each kind over one window, the turn's first to last item of either kind on
the fake's clock, within 10% of 50 and 5 a second; measured 50.1 and 5.00 over 10.6 s), the size of every entry (the
length of its `message.content[0].text`, which the fake pads to 4 096 bytes, read by the consumer), that the turn's
`result` is the interrupted one (subtype `error_during_execution`, written by the fake after it
read the interrupt) and that `ended` came after the `cancel` that it times; the workload
`55 0 4096 10.2` fails it, and so does one whose first entry comes late. The counters (`before`) are read
only after every stream's `initialized` reached its consumer, so the scratch row commits of the starts
are outside the window; the host counter counts every host-owned commit (scratch add, delete,
remove, the generation, timers), and the figures cover the window from that reading to the last `cancel`. One `ask` answered and one left open for the `interrupt`; the turn's
`result`, then `cancel`. Figures, pass 1 / 2 / 3 (the p95 over the 8 sessions is the worst,
one value per kind): item delay host to consumer, the worst session's p95, 3 / 6 / 4 ms (budget
100; the histogram's ms upper edge, each session's p95 over its own 580 lines); `ask` taken 3.8 /
2.6 / 3.3 ms (100); `answer` to the fake's stdin 13.9 / 5.0 / 7.4 ms (50); `interrupt` to
`ask-resolved` 10.7 / 18.3 / 14.9 ms and to the turn's `result` 14.6 / 18.3 / 15.8 ms (1 000);
`cancel` to `ended` 9.0 / 8.3 / 7.9 ms (250); writer busy 20.2 / 20.3 / 19.1% (50), measured by
owner on the commit path (`TestStats.host_commits`, `host_commit_time`): the host's own commits
(timer and scratch writes) 0 of about 4 240, so 0.0% of the share, and the mods' (the consumers' one small
tally write per batch, mean commit 0.48 to 0.51 ms) all of it. Three busy loops beside it (load
average 2) left every figure within budget (interrupt and cancel up to 24 ms). With another build
running (load average 5 to 9 on the 4 cores) the same load took the writer to 53 to 59% (a commit
took 1.4 ms, not 0.6), and a build beside it once took the first `ask` to 260 ms: the budgets need
a quiet machine.

Step 2 is done when J2 passes with `app`. Steps 4 and 5 need only
HOST-F-42 and HOST-F-43, which stages 5 and 8 meet.

### 18. Questions for spec/

Each answer below is used in this file.

- **Q1** spec §2 says "`host` never fetches". A network grant makes the
  host carry a mod's HTTPS requests. Proposal: the rule means that the host
  never fetches channels or packages; a mod's granted request is the mod's
  authority.
- **Q2** spec §3 says the private state uses the local name. The host keys
  state by identity, so that kept data reattaches on a reinstall and never
  reaches a new mod that reuses a local name.
- **Q3** spec §4 "the writes of a call commit only when the call
  succeeds" is unclear for nested calls. Proposal: each mod's writes commit
  when its own call succeeds; a provider's write stays if its consumer
  fails later. Commit of a whole chain needs locks held to the end, which
  can deadlock.
- **Q4** spec §4 `watane:host/state` has no delete, so a mod cannot free
  its quota. Proposal: add `delete: func(key: string)` (section 6.4).
- **Q5** W9 and J2 ("the recommendations mod reports the missing grant").
  An ungranted call traps; the page reports `not_granted`. Catching it
  would need a result type on every imported function.
- **Q6** spec §6 "a token for each run". Proposal: a token lives until
  the app ends it or the host stops; it is kept in memory only.
- **Q7** spec §5 lists install, publish, search and fetch for the local
  API. The host adds status, mods, plan and install; app adds the others
  (`extra_api`). Remove, disable, grant and tokens stay in-process.
- **Q8** F-INST-7 is marked step 4, but J1 (a change in the preview) and a
  second `watane-dev install` need it now. Proposal: the rule holds from
  step 1 for every update.
- **Q9** (decided: D-A1, D-A2) Identity is pkg's `Provider` text; a local
  mod is `local/<slug>`, so a second folder with one slug is an update. A
  release is named by its `ReleaseRef`, never by a log entry id.
- **Q10** W8 needs the app's web view to resolve `<local>.localhost` to
  the loopback address. macOS resolves it to `::1` first, so the server
  listens on both (8.1). Verified for WKWebView at app stage A (it loads
  over `::1`, given the ATS exception of app 12); WebKitGTK not yet.
- **Q11** Two mods that use each other need each other's WIT in
  `wit/deps/`. If `wit-parser` refuses that cycle, the cycle check (4.2
  step 8) and the hop limit stay as defence. Confirm at pkg stage 3.
- **Q12 (host, dev, pkg)** S8 replaces S1/S2 folder copying and the temporary
  digest with `pack(dir, false)`, `Package::id` and `Package::unpack`.
  Host and dev use the same canonical package id. Recovery also uses pack.
  The preview has no token; dev consumes the fixed Ready and RunInfo types.
- **Q13 (host)** Recovery in 3.1 must restore committed `.old` bytes before
  deleting leftovers; otherwise an interrupted update can lose the old mod.
- **Q14 (host)** Hold the home lock before marker initialization, so two
  simultaneous starts cannot race to create `home.json`.

- **Q15 (host, dev)** S2 adds the runtime cut above. Page-only homes create state only when logic first runs; S3 adds outlet delivery to pages.

- **Q16 (host)** Wasmtime 48 runs canonical post-return inside `Func::call`; its deprecated `post_return` method has no effect. S2 relies on the automatic cleanup.

- **Q17 (host)** Disable Wasm threads in the S2 engine. Wasmtime 48 does not invoke `ResourceLimiter` for shared memories, so accepting them would bypass the memory bound of section 14.

- **Q18 (host)** S3 uses a call-local JSON outbox and a shared page bus; subscribers and catalog lifecycle operations wait for links. State commit returns whether stored bytes changed, and bus publication preserves commit order.

- **Q19 (host, dev)** S4 fixes the Harness API to open/call with recorded events and temporary-home cleanup. Fakes stay unlinked, deliver waits for links, and functions joins S5; section 2.6 and the S4 cut define the available API. Missing `/call` Origin errors name the missing header without changing the origin check.

- **Q20 (host, dev)** S5 serves stateless MCP on the API host, reserves preview in every home, and defers app toolset management and Harness functions. The lockfile resolves wit-parser to 0.254.2.

- **Q23 (host, dev)** S11 renames the invalid keyword fixture `list` to
  `shelf` throughout its calls, subscriptions and fakes. Mutual fixture
  dependency WIT includes only the provider's offered interfaces and outlets,
  with no back-reference in the copied world. Subscription cycles do not
  constrain install order; call links do. Short subscription names that
  match multiple providers are `no_function` in the harness. The harness
  uses the preview staging and compile path with unbound providers and
  fake imports.

- **Q23 correction (host)** Validator round 1 removes global call serialization.
  Per-emitter queues preserve event order; queued page batches preserve each
  mod's commit order. Invocations never wait for publication while holding
  a mod lock. Unrelated mods can execute concurrently.

- **Q24 (host, app, dev)** S12a fixes the Home app field and two-argument
  serve interface. A valid disabled-mod call returns 409; its page and
  events return 404. Calls keep compiled snapshots but read current grants
  at host imports and delivery. Lifecycle writes invalidate pending plans;
  an install checks generation again after consent and refuses stale plans.
  The synchronous folder helper cannot request app consent; async install
  owns that path. Provider uses pkg's object serde form, not its Display text.

- **Q25 (host)** S12b limits page event messages to events emitted by the
  page's own mod. Delivering a provider event invokes the subscriber but
  does not forward the raw event to its pages. State changes still send
  `changed`, once per changed mod in the completed chain.

- **Q26 (host)** Release packages may include source. Recovery uses
  `pack(dir, true)` for a release record when comparing current and `.old`
  folders with the committed package id. Files absent from a package remain
  absent after unpack, so this also matches a release without source.
  Recovery derives the publisher from the saved release and checks that
  its publisher and slug form the saved identity.
- S45: `HostError::AmbiguousProvider` has `consumer`, `provider` and `candidates` (distinct, from 2 mods up); 2.2 now shows this shape.
- S48: messages name a publisher by its 10-character fingerprint, not the full key; `candidates` are in natural order; the `ac5_extra_api...` test sends 403/421/404 with a small body and checks 413 over a raw socket (the guards still do not drain a refused body).

- **Q27 (S73, step 10)** Decided here: the manage functions name a mod
  by local name and a grant by a WIT variant that maps to pkg's `Grant`;
  reductions and requests apply when the manager's call succeeds, as
  events do; requests live in memory; one pending request per manager;
  the app, not the host, acts on an approved `enable`, `grant` and
  `remove`, as for its own buttons; a manager-started install asks
  whenever its plan has an entry other than `Unchanged` (12.1); a plan of
  only `Unchanged` entries asks nothing and follows nothing (S116).
  A standalone pick of a provider is not a function: a pick arises inside
  an install request, through the app's pick view (app 9.7) with the
  manager named. A separate `request-pick` can join later as an added
  function.

Open for the human (S73). Each one is built so that either answer keeps
the interface of 6.10; the answer changes only which consent the app shows
or whether one is shown.

- **Q28** A removal that keeps the data. W35 lists "a removal that
  deletes data" as a request and does not list removal among the direct
  reductions. (a) Every removal is a request (built). (b) A removal that
  keeps the data is a direct reduction. Recommended: (a); a removal
  drops the package and its grants, which only a new consent brings back.
  Cost to undo (a) to (b): the app skips one consent; no interface or
  format changes. (b) to (a) later breaks managers that rely on it.
- **Q29** Enable. Turning a disabled mod back on makes things do more,
  so it is a request (built: `request-enable`). (b) Direct for a mod that
  this manager disabled itself, which needs a record of who disabled it.
  (c) Direct always. Recommended: (a); revisit if shells find it heavy.
  Cost to undo: (b) adds an in-memory or `installed.json` field; (c)
  drops a consent. Neither changes the WIT.
- **Q30** Answered (b) by the human, 2026-11-16; built in S82 (app 17.3, 17.4). Install from a channel that the home does not read yet. A link
  would make the app fetch a URL that the manager chose, which is a path
  to a host that no grant names. (a) Only a release that the home can
  fetch through the channels and bases it already reads (built; the app
  refuses others, app 17.3). (b) Any link, after a first consent "Desk
  asks to read <link>". Recommended: (a). Cost to undo: (b) adds one
  consent kind in the app; `request-install` keeps its arguments.
- **Q31** Answered (b) by the human, 2026-11-16; built in S82 as `open-page` (6.4, 6.10), carried by `Reduction::OpenPage` through `Confirm::reduced`. Open a page. A shell launches mods, but W35 does not list it.
  (a) Not in this step (built). (b) A direct `open-page(local)`: the app
  opens or focuses the mod window, and never while a consent request is
  open (app 5.1). Recommended: (b), in the slice that builds app stage J,
  if the human agrees: it gives no authority, only a window of a mod the
  participant installed. Cost: one added function in `manage` and one
  `Reduction`-like hook; existing managers are unaffected.
- **Q32** Answered (b) by the human, 2026-11-16; built in S82 (app 17.4). Asking again after a deny. One request is open at a time, but a
  manager may ask again at once; only withdrawing `Manage` stops it, the
  same bound that a local program has over `/api/install`. (a) No more
  (built). (b) The consent view offers "Deny and stop asks from <mod>",
  which withdraws `Manage`. (c) A pause of 60 s after a deny. Recommended:
  (b), in app stage J; it reuses `revoke`. Cost: one button and words in
  the app; the interface of 6.10 does not change.
- **Q33** Who uses a manager's grant. Any party that may call the manager
  (its page, an agent whose toolset names its functions, a mod with a call
  grant to it, a delivery) acts with its grant, as for every grant of a
  provider (6.10). (a) The host does not narrow it (built); the manager
  reads `watane:host/caller`, and the toolset view lists its functions.
  (b) The host allows manage functions only in a chain started by the
  manager's own page. Recommended: (a) for now, with the toolset view
  naming a manager's functions as such. Cost to undo: (b) is one check at
  each function in 6.10, but breaks a manager that an agent drives.

Answered by the human on 2026-11-21 (S95, agentic-harness `factory/PLAN.md`,
"Waiting on the human"; written into 19 by S97). Each was left out of 19 until
then; the questions stay here as the record, and the rule is in 19.1 (Q34) and
19.3 (Q35, Q36), built by stage A2.

- **Q34** Answered (a) by the human, 2026-11-21; but as a new interface
  `host-info` with `generation()`, not a function of `caller` (19.1); built in
  stage A2. `caller.boot()` (source row: "`caller.boot()`, a new watane host
  import", S17). The kernel cannot tell a restart from its own state, so it
  needs the host's start number. (a) `caller.boot() -> u64`: raised once each
  time the host starts, kept in host state, the same for every call until the
  next start; a pure read, no grant, not a request. (b) A host export
  `started()` called once per start into each mod. Recommended: (a); no new
  call into mods at start. Cost to undo: one line of 19.1, one row of 15, and
  the kernel's restart rule. Blocks only A2.
- **Q35** Answered (a) by the human, 2026-11-21 (19.3 step 4); built in stage
  A2. `outcome` on `ask-resolved {by: answered}` (source row: "`answered`
  carries `outcome`", S18). Without it the kernel cannot record what a checked
  provider decided (`allow`, `deny` or `none`). (a) The item carries
  `"outcome":"allow"|"deny"|"none"`, the answer the host sent to `claude`
  (`none` only for a check). (b) No field; the kernel learns the outcome
  another way at stage E. Recommended: (a). Cost to undo: one field. Blocks
  only A2.
- **Q36** Answered (option 1) by the human, 2026-11-21, with the `ask-resolved`
  and `expired` rules as the source writes them (19.3 steps 4 and 5); built in
  stage A2. The host-item rules of 19.3 step 4 and 5 (source row: "4.5 host
  items", S8, S22). Undecided until then: the item `ask-resolved` and its `by` values
  (`answered`, `expired` for an ask the host denied at its `expires-at`,
  `cancelled` for a `control_cancel_request`); whether the host also closes a
  check with `ask-resolved {by: expired}` at its `expires-at` and writes
  nothing to stdin for it; and what goes on the stream in place of a `claude`
  line typed like a watane item (`ask`, `check`, `ask-resolved`, `initialized`,
  `wrapped`, `consent-pending`, `verdict`, `checking`): option 1, the item
  `{"type":"wrapped","line":"<the line as a JSON string>"}`, also for a line
  that is not UTF-8, not one JSON object, or has a duplicate top-level key; 2,
  leave it to A2's slice; 3, a source marker on host items (a wire change in
  both repositories). Recommended: option 1 with the `ask-resolved` and
  `expired` rules as the source writes them. Cost to undo: a few lines here
  and one adapter field in the kernel. Blocks only A2.

Raised by S95 itself (not one of the three above):

- **Q37** > 0.2.0: replaced by the timer commit rule (19.6; `spec/design/S434.md` 1.2, C3): a timer commits with the writes of the invoke that made them, and requests no longer ride with a chain (built in A3 for timers and A4 for requests). The question below stays as the record of the 0.1.0 rule that the code still runs. Requests ride with the chain, writes do not (19.6; source:
  agentic-harness TECHNICAL 7, "applied only after the whole call chain
  commits", and its "A call commits whole", which assume that a chain commits
  as one). The host commits each invoke on its own success (Q3), so a nested
  call P that succeeds keeps its writes when its caller C later fails or
  defers, but (19.6, built) loses its requests and stream effects. A mod whose
  state records that it made a request (an `answer` sent, a session started)
  can then hold a record of an effect that never happened, and on redelivery
  must not trust it. (a) Built: requests and stream effects ride up the chain
  and are dropped with any rolled-back call above them; writes stay per invoke
  (Q3). A mod reached through a call link makes each request again on
  redelivery, or keeps its record of a request in the caller's chain. Keeps the
  boundary: a rolled-back call's `claude-session` request never reaches
  `claude`. (b) Requests per invoke like events (9.1): P's requests stay with
  P's writes. Consistent per mod, but a deferred `items` call whose nested
  provider call succeeded sends that provider's `say` or `answer` to
  `claude`, and the redelivery sends it again. (c) Chain commit for writes too
  (the source's model): one transaction held to the end of the chain, which
  Q3 refused for its locks and deadlocks. Recommended: (a), because it keeps
  the boundary of 19.3 and 14; its cost falls on the agent layer: a mod
  reached through a call link (the kernel under a client's `say`, a provider
  under the kernel) counts a request as made only when its effect shows (an
  item, an `ended`, a fired timer), never from its own state, or a client
  that fails after the kernel's `say` succeeded leaves an input recorded and
  never sent. Cost to undo: (b) is one line in 6.6 step 4 and 19.6, and a
  weaker 14 row; (c) rewrites 6.6 and 7. Does not block A1, which builds (a).

Raised by S95's adversary step (none blocks A1):

- **Q38** The key of a workspace or account consent names no provider and no
  grant (19.7; source row: agentic-harness TECHNICAL 8, "Kept for (origin
  client, folder)" and "(origin client, account)"). The words say "through
  {provider}", but the consent is kept without it. So a consent Alice gave
  for Notes through the checked provider, which has no shell, is reused
  without a question by the unchecked provider, by any mod with
  `ClaudeCodeShell` that Notes calls, or by a tool mod that Notes' agents
  call, as long as its chain carries Notes as origin client. Options:
  (a) as built, (origin client, folder) and (origin client, account): one
  question per folder, whatever runs there. (b) Add `via`, the identity of
  the mod whose request waits: (origin client, via, folder) and (origin
  client, via, account); a new provider asks again. (c) Add the grant kind
  only, `ClaudeCode` or `ClaudeCodeShell` (a shell consent covers a no-shell
  start, not the reverse); a checked and an unchecked provider still share a
  consent. Recommended: (b). The words already name the provider, and it
  also stops a mod in the middle that holds its own grant. It costs one more
  question each time the kernel's profile changes provider. Cost to undo:
  (b) to (a) drops a field of `Consent` and of the `what` text
  (`workspace:<via>:<folder>`), and every consent already given stays valid,
  since it is a subset of (a); (a) to (b) later would void every consent given
  under (a). The source row changes in agentic-harness too. Blocks A3; A2
  starts only in scratch workspaces and needs no answer.
  **Answered (b) by the human (2026-11-24, factory/PLAN.md ae4b9b9)**, as S103's foreman
  had built it: the recommended option, the stronger one, and the one that keeps (a)
  open at no cost (every consent given under (b) stays valid under (a)). 19.7 states it.
- **Q39 (closed by S220, human 2026-11-30):** The Claude login and loopback under the shell grant (19.3, The
  run; source row: agentic-harness TECHNICAL 4.4, the environment, and 4.2,
  the shell grant). `CLAUDE_CODE_OAUTH_TOKEN` is in `claude`'s environment
  when the participant set it. If a sandboxed `Bash` child inherits it, an
  allowed word (`cat /proc/self/environ`, `printenv`) prints it to the
  consuming mod. `WebFetch` runs in `claude`'s own process, not in the Bash
  sandbox, so the rule "loopback denied" may not hold for it: it may reach
  watane's server on `127.0.0.1`, or a name that resolves to loopback. Neither can be
  shown on paper. Probe **V28**, named for the first A2 slice: (1) does a
  `Bash` child under the sandbox of 19.3 see `CLAUDE_CODE_OAUTH_TOKEN`, and
  can it read `/proc/<claude pid>/environ`; (2) does `WebFetch` reach
  `http://127.0.0.1:<port>/`, `http://[::1]:<port>/` and a name that
  resolves to `127.0.0.1`. Options: (a) as written, plus a deny of `Read`
  on `//proc/**` in `--settings=`, if V28 (1) shows only `/proc` reads. (b) Never
  pass `CLAUDE_CODE_OAUTH_TOKEN` to a start under the shell grant; `claude`
  then uses its own stored login, which the protected reads of 19.3 deny to
  its tools. (c) Drop `WebFetch` from the shell grant (or deny it on
  `localhost`, `127.0.0.1` and `[::1]` in `--settings=`) until V28 (2) shows that
  it honours the sandbox's network rules. Recommended: (b) and (c) until V28
  is recorded, then reopen. Cost to undo: (b) is one line of the
  environment rule; (c) is one row of the grants table. Blocks the shell
  grant in A2; the `ClaudeCode` grant does not wait. The human chose (b): the
  host omits `CLAUDE_CODE_OAUTH_TOKEN` from a shell start, including its version
  probe. Network allowlisted names that resolve to local addresses are the
  participant's responsibility (V27); no host egress component is added.
- **Q40** Privacy of scratch and run folders between sessions (19.3,
  Folders; source row: agentic-harness TECHNICAL 4.6, "scratch folders per
  session", and the run folder of the same section). Every session's scratch workspace is
  under `<home>/scratch/` and every run folder under `<home>/runs/`. A deny
  rule cannot carve out the session's own folder, because in Claude Code a deny wins over
  an allow. So a `Glob` with a `path`, or a `ls` under the shell grant, can
  list and read another client's scratch work. The "allow outside the
  workspaces" refusal of 19.3 (Protected reads) covers only asks: not a
  read that `claude` makes without asking, nor the sandbox. Options: (a) a
  per-session parent outside the shared tree (for example
  `<home>/scratch/<random>/<random>/`, with the parent made 0711 so it cannot be
  listed). That hides the names, not the files. (b) Deny the whole of
  `scratch/` and `runs/` and run each session with its scratch folder
  outside the watane home (an OS temporary folder, created 0700 for that
  session); the run folder too. (c) Accept it, and add it to Not protected
  (spec §6). Recommended: (b), which keeps a deny rule simple. It is decided
  with the first A2 slice's scratch design (19.3, Folders). Cost to undo:
  the paths of 3.1 and 19.3, and the open-time cleanup of 3.1 step 3. Blocks
  A2's scratch slice. S448 review r1 records the remaining privacy limit:
  `<home>/scratch` and `<home>/runs` are 0755;
  their per-session folders are 0700, which does not isolate processes running
  as the same OS user. The Read deny list includes neither parent directory;
  Claude may still list or read another session's folder.
- **Q41** Symlinks and the protected paths (19.3, Protected reads; source
  row: agentic-harness TECHNICAL 4.3). A cloned repository, or `ln -s` under
  the shell grant, can plant `F/k -> ~/.ssh/id_rsa` inside a workspace;
  `claude`'s `Read` of `F/k` is inside the workspace and asks nothing.
  Whether `claude` matches deny rules against the resolved target, or the
  path as given, is not probed; nor is the case where the home is reached
  through a symlink (macOS `/tmp`, `/var`). Options: (a) probe V29 in the
  first A2 slice and write each deny rule in both spellings if `claude`
  matches the path as given; (b) accept it under Not protected (spec §6).
  Recommended: (a). Cost to undo: deny lines only. Blocks A2.
  S100 (2026-11-22): the third rule of 19.3 (an `allow` to an ask of a file tool) resolves
  symlinks itself, also in a path that does not exist yet under a linked folder and in the
  working folder's own path, and refuses a link that cannot be followed; a path with `..`
  must stay inside both as the kernel reads it (from the link's target) and as Node's
  `path.resolve` reads it (the name before `..` dropped); so an ask for `F/k` is refused
  whatever `claude` matches. What stays open: a `Read` that `claude` makes without asking
  (an `allow` rule such as `Read(**)`) and the sandbox are held only by the deny rules,
  which is probe V29 (the two spellings); and a `Grep` or `Glob` of a folder inside, whose
  tree holds a link out, is allowed: whether `claude`'s search follows links is not
  probed (validator of S100).
  S100-fix1 closes the adversary's lookalike paths: the rule refuses a path with white space at an
  end or not in NFC, a `Glob` or `Grep` pattern with `{`, `}`, `,` or white space, and an
  `Edit`, `Write` or `NotebookEdit` into the run folder (19.3, "Read as `claude` reads it").
  Still open after S100's second adversary pass (for V29 or A3): a `Glob` pattern with `\`, `[`
  or `]` (`\.\./x`, `[/]etc/*`) passes the rule; whether Claude Code's glob engine reads such a
  pattern as leaving its base is not probed (refusing those characters is the fail-closed
  choice). On a case-insensitive file system, the run-folder write check compares bytes, so a
  workspace that holds the run folder could reach it by another case (picked folders refuse the
  watane home and its ancestors, so not reachable before A3). A picked folder whose canonical
  name is NFD (macOS) refuses every read in it (fail-closed; a usability gap for A3). Brace
  globs such as `**/*.{ts,tsx}` cannot be allowed.
- **Q42 (closed by S220, human 2026-11-30):** Login files the closed deny list misses (19.3, Protected reads;
  HOST-F-74). Under the shell grant, a sandboxed runner word can read
  `~/.npmrc`, `~/.cargo/credentials.toml`, `~/.config/gcloud/**`, shell
  history and browser profiles: a deny cannot carve the workspaces out of
  `~`, because a deny wins over an allow (as Q40). Options: (a) deny the
  whole home and keep workspaces and scratch outside it (refuses picked
  folders under `~`, which most are); (b) keep the closed list and add the
  rest to Not protected for the shell grant, with HOST-F-74 narrowed to the
  listed files; (c) a longer closed list. Recommended: (b) with (c), since
  the shell grant's words already say "Not checked by watane". Cost to undo:
  the list and one FUNCTIONAL line. The human chose a read allowlist instead:
  shell starts set `permissions.blockReadsOutsideWorkingDirectories: true`.
  Claude denies its file tools outside the working folders, and its sandbox
  denies shell reads under the roots that hold user files (`/Users`, `/home`,
  `/root`, `/Volumes`, `/mnt`, `/media`, `/run/media`, `/srv`), while re-opening
  the working folder, `--add-dir` workspaces, the session temp folder, and
  system and toolchain paths. The host writes no broad `denyRead` of its own:
  it breaks sandboxed command stdout on macOS (S220 CI probe).
  A shell launch refuses a picked workspace path containing `*`, `?`, `[` or
  `]`, because Claude does not re-open a project path with a glob character
  under its read block. A watane home path containing a glob character is an
  accepted limit: its scratch workspace can have such a path and fails closed.
  The host narrowly denies global git configuration, Claude's login file,
  shell snapshots, `~/.claude/session-env` and `~/.claude/plugins/data`, which
  Claude otherwise re-opens. Other re-opened `~/.claude` folders, including
  `skills`, `rules`, `agents` and `commands`, are an accepted limit: a
  participant hook or plugin may put a secret there.
- **Q43** `say` content shape and normalisation (19.3, the `/` rule;
  source row: agentic-harness TECHNICAL 4.5). `say` takes a string, so "the
  first text block" is the whole string; if the host ever passes content
  blocks, a leading empty block before `/skill` escapes the rule. Whether
  `claude` applies NFKC before its `/` check is not probed. Options: (a)
  the rule applies to the first non-empty text block after the trim of
  19.3, and probe V30 checks NFKC lookalikes; (b) keep `say` a plain
  string forever. Recommended: (a). Blocks A2. S448 review r1 chooses a
  fail-closed check: after the whitespace/invisible prefix is skipped, a
  `say` is refused if the first character's NFKC form starts with `/`.
  ASCII `/` and fullwidth `／` (also after U+200B) are refused; division
  slash `∕` and fraction slash `⁄` are accepted by this check because
  their NFKC forms do not begin with `/`. Real Claude's interpretation of
  those accepted characters has not been probed.

S448 fake-backed probe record (2026-12-10): the host checks the session's
chosen workspace and owns its scratch/run folder setup (Q40; the fake launch
and scratch ownership tests), resolves a file tool's requested path through
symlinks before allowing an ask (Q41; `claude::paths` tests), and rejects a
`say` line whose first significant character is `/` (Q43; `claude::control`
and fake session tests). These host-owned checks passed. They do not establish
whether real Claude can list another session's scratch or run folder, how its
deny rules and searches treat symlinks, or whether it normalises a lookalike
slash before interpreting a command. Q41 and the real-Claude behavior remain
unprobed; the host's Q43 refusal does not depend on Claude's normalization.

Decided by S95's user-sim step (a foreman writing A1's briefs from these
documents alone found each unwritten; each is inside the host and cheap to
undo, and none changes a WIT signature):

- **Q44** (decided) Who may act on a stream, and the sides that lack an
  export (19.2, Consumer of a mod stream, Acting side, Producer signals;
  19.6). A mod stream's consumer comes only from a call link, a top-level
  `Host::call` or the mod's own page, as agentic-harness TECHNICAL 3 says;
  an event delivery, a collect answer or an item call cannot make the emitter,
  collector or producer a consumer (`not-yours`), so a subscriber cannot fill
  the emitter's 32 streams. A consumer mod must export `stream-sink`
  (`open` and `hand-off` fail `not-yours`); a producer without
  `stream-producer` gets no signals; a mod without `timer-sink` gets no
  firing and its due row is deleted. `close` and `cancel`, which return
  nothing, ignore a wrong side or an unknown id. `ready` follows a `full`
  push only, and after a budget's `full` waits for that budget's room too.
  Cost to undo: a row each.
- **Q45** (decided) How the A1 tests reach a host stream source, a consumer
  that never takes, a clock and the writer's numbers: the feature
  `test-streams` (19.9), and the fixtures `latch` and
  `relay` of 13.1 (a `trap-once` mode needs a memory that survives a
  rolled-back call, which only a nested call's committed write gives, Q3).
  Deliveries and timer firings run on host workers started by `Host::open`
  (19.2, Driver). Cost to undo: test code only.
- **Q46** (decided by the foreman in S96-fix1, for the product owner to
  confirm) Which grant a mod stream depends on (19.2, Ends: "lost grant").
  The consumer's `Call` grant of the link through which `open` ran: when it is
  revoked, withdrawn or unbound, or its provider changes, the stream ends
  `gone` for both sides. A top-level `Host::call` of a mod has no link, so
  its streams depend on none; a page or a host stream depends on none until
  A2. Cost to undo: a field of the stream.

Raised by S96's adversary (fifth pass) and resolved in S126.

- **Q47** (4.4) The wait for the mod's call lock delayed every install and could
  continue indefinitely while new calls acquired the lock. The removal now interrupts that mod's calls before waiting for its lock and takes the global removes gate only after the lock is free (6.3).
- **Q48** (3.1, 19.6) A crash between the catalog save and the timer rewrite
  left timer rows for the removed identity. Startup now compares timer owners
  and origins with the committed catalog before arming them.


Raised by S99's adversary (open; none blocks S99, which runs only in scratch
workspaces; each blocks A3's picked folders):

- **Q49** (decided (a) by S103's foreman, 19.3 Protected paths) The protected paths of 19.3 are relative rules, so Claude
  Code anchors them at the working folder only: an `--add-dir` workspace gets
  none, and `.git/**`, `.claude/**`, `.agents/**`, `.codex/**`, `.husky/**`
  match only at the top (`sub/.git/hooks/x` can be written). Harmless in a
  scratch workspace (`--restricted` loads nothing from it). Options: (a) one
  rule set per workspace root, as absolute `//<root>/...` rules, and `**/`
  forms for the folder patterns; (b) keep, and add nested folders to Not
  protected. Recommended: (a). Cost to undo: deny lines only.
- **Q50** (decided (a) by S103's foreman, 19.3 Folders) `session {resume | fork}` accepts any uuid; privacy rests on
  Claude Code keeping transcripts per working folder. Two origin clients that
  hold the same picked folder could resume each other's sessions. Options:
  (a) the host keeps the session ids each origin client started (a table like
  `scratch`) and refuses others `bad-launch {field: "session"}`; (b) accept it
  with the folder consent's words. Recommended: (a). Cost to undo: one table
  and one check.
- **Q51** (open) The protected reads name each root by its canonical spelling
  only; if `HOME` or the watane home is reached through a symlink, the
  spelled path is not denied. Safe only if Claude Code matches the resolved
  path (its rule matcher has an `asSpelledOnly` option, which suggests it
  matches both). Folded into probe V29 (Q41). Cost to undo: deny lines only.
