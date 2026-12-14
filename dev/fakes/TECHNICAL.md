# dev fakes: technical specification

How the fakes capability of `dev` works today: the agent layer fakes: the program `fake-claude`, `ScriptedResponses` with its judge origin, the program `scripted-responses`, and their use in a preview. It realises the requirements of
[FUNCTIONAL.md](FUNCTIONAL.md). Its sections keep their numbers in `dev` (18, 15.5), so a `TECHNICAL n.m`
citation anywhere in `dev` resolves without naming this file; [the index](../TECHNICAL.md) maps each
number to its capability.

## 18. The agent layer fakes

Realises: DEV-F-50, DEV-F-51, DEV-F-52, DEV-F-53

For the profile questions of the agent layer, `watane-dev serve` accepts
`--profile-manager-answer`, `--profile-access-answer`, and
`--profile-change-answer`, each `allow` or `deny`. They become preview-only
host answers to `agent-access.ask` for the corresponding consent kind. With no
flag, that kind refuses immediately. These answers are for local previews;
a home host always uses its app's consent window.

What a maker's preview and the tests of the agent layer use in place of the
real `claude`, the real OpenAI endpoint and a real judge. The fakes follow
the rules of host 19, which owns the real behaviour (the agentic-harness
project's technical specification, sections 4.4, 4.5, 5, 12, 15 and 16); this section says only what each fake
speaks and records.

> For a 0.2.0 mod, both programs stay; what they feed changes. The
> stream hub (`stream-sink`, `stream-producer`) and `https-stream` are
> 0.1.0 only (`spec/design/S434.md` 1.1); a 0.2.0 mod reaches `scripted-responses`
> through `accounts.send` or `wasi:http@0.3` and reads the answer as a body
> in parts. `scripted-responses` already sends each event as its own write
> (18.3), so the fake needs no change. The Harness fakes (15.5, 8.1) cover
> futures, streams, a body in parts and a failed read. References to
> `https-stream` below describe 0.1.0 compatibility.

### 18.1 Build

Both fakes are built by the feature `fake-claude`, on by default. Unlike
`fake-host`, the feature stays in the distribution build (1.1): the
programs `fake-claude` and `scripted-responses` ship with `watane-dev`,
because a maker's preview starts `fake-claude` (18.4, F-MAKE-4). They hold
no credential: `fake-claude` opens no socket, and `scripted-responses` only
`127.0.0.1` (DEV-F-5). `fake-claude` uses the `claude-codes` types for its
lines (agentic-harness TECHNICAL 13), so that it and the host read one
shape: the program builds each line as a `serde_json` value, and its tests
parse every line with the crate's `ClaudeOutput`, so a shape the
crate does not read fails there. The `install/` subsystem packs them.

### 18.2 `fake-claude`

A program that the host starts where it would start `claude` (host 19.3).
The host reaches it through `AccountSource::claude_binary()` (host 19.4),
which a test or a preview points at this file.

**Script.** The host starts `claude` with a fixed environment (host 19.3: no
variable of the test passes), so the script is a file `fake-claude.json` in
the same folder as the executable: a test copies or links the program into a
folder of its own with its script. `fake-claude --version` prints
`<version> (Claude Code)` where `version` is the script's, default
`2.1.295`, the minimum that the host accepts. The script is
`{"version": string?, "initialize": {...}?, "init": {...}?, "steps": [step]}`.

**Arguments.** The program reads the arguments the host gives. If one is a
flag that the host never passes (`--safe-mode`, `--bare`, `--plugin-url`,
`--worktree`, `--bg`, `--cloud`, `--remote-control`, `--chrome`, `--ide`,
`--file`, `--betas`, or a permission mode `auto` or a bypass mode), or if a
fixed argument is missing (`-p`, `--input-format=stream-json`,
`--output-format=stream-json`, `--verbose`, `--restricted`,
`--strict-mcp-config`, `--system-prompt-snapshot=off`, `--setting-sources=`,
a `--settings=`), or if
`--permission-mode=` is not one of `claude`'s names (`default`, `acceptEdits`,
`plan`, `dontAsk`; the host translates its own, 19.3), it
exits with status 64 and names the argument on standard error. It writes
everything it receives to `fake-claude.log` beside the script: one JSON line
for the arguments, for each variable of its environment, and for each line
read from standard input, in order, so a test checks what the host wrote and
that it wrote nothing else. The lines are `{"args":[...]}`, `{"env":{"NAME":"value"}}`, `{"stdin":"<line>"}`, and
`{"error":"<why>"}` before an exit of 64 or 70. The program finds its script and log by
the path it was started with (`argv[0]`), so a link keeps them beside the link.

**Protocol.** It speaks stream-json on standard input and output, and the
control protocol, as `claude` does:

1. It reads the host's `initialize` control request and answers it with the
   script's `initialize` fields. The default answers
   `hook_on_failure_supported: true` and, when the request holds a hook,
   `hooks_applied: true`; the script may say `false`, or leave the field
   out, so that a test shows `mismatch`.
2. It writes the `system/init` line. By default it holds what the launch
   arguments say (tools, MCP servers, agents, permission mode, plugins), so
   the host accepts it; the script's `init` overrides any field (an extra
   plugin, tool or server), so that a test shows `mismatch {field}`.
3. It runs the steps in order.

**Steps** (each an object with one key `do`):

| `do` | Effect |
|---|---|
| `expect-user` | wait for a `user` message from the host; fail (exit 70, the log names the difference) if its text does not hold `contains`, or if the line is anything else |
| `delta` | write `text` as stream events (`stream_event` lines), in pieces of `chunk` bytes (default all at once) |
| `message` | write a finished `assistant` message with `text`, `tool_use` blocks, or both |
| `result` | write the `result` line of a turn, `subtype` and `usage` as given |
| `idle` | write the line by which `claude` reports itself idle (a turn is over then, not at the first `result`; agentic-harness TECHNICAL 4.5 step 6) |
| `ask` | write a `can_use_tool` control request with `tool`, `input` and `tool_use_id` (default: a counter), then, with `await: true`, wait for the host's `control_response` and log it |
| `check` | write a `hook_callback` (PreToolUse) control request, with `await: true` as above; `error: true` writes the line `{"type":"system","subtype":"hook_response","hook_event":"PreToolUse","outcome":"error","tool_use_id":<the check's>}` (the host passes it on unchanged, agentic-harness TECHNICAL 4.5), `timeout: true` writes nothing more for it and lets the hook's time run out |
| `cancel` | write a `control_cancel_request` for the `ask` or `check` with that `tool_use_id` |
| `raw` | write `line` as given, or `hex` as raw bytes, followed by a newline; for a line that is not UTF-8, a duplicate top-level key, or a line that names a watane item type (agentic-harness TECHNICAL 4.5 step 4; what the host does with such lines is an open question of host 18) |
| `expect-interrupt` | wait for an `interrupt` control request and answer it |
| `sleep` | wait `ms` |
| `exit` | exit with `code` (default 0) after flushing |
| `crash` | kill itself with `SIGKILL`, with nothing flushed |
| `hang` | stop reading and writing, until the host kills it |
| `long-turn` | a turn of `entries` `assistant` messages (default 100), one every `every-ms` (default 0), each with the text `entry <i> ` (from 1) padded with `x` to `bytes` bytes (default 32); then `result` and `idle`. An `interrupt` that arrives during it is answered, the rest is not written, and the turn ends with a `result` of subtype `error_during_execution` and `idle`. A `user` message that arrives during it is kept for the next step |
| `load` | the load mode for the agent layer's load budgets (agentic-harness TECHNICAL 17, row B; host 15): without `rate`, `long-turn` with `every-ms` 0 and `bytes` 1024 by default, written in bursts of 64 lines per flush. With `rate: {deltas: 50, entries: 5, bytes: 4096, seconds: N}`: for `seconds` (default 10), each second 50 `stream_event` text deltas and 5 finished `assistant` entries of `bytes` text each, spread evenly, whatever the ratio (either count may be 0); an `interrupt` ends it as it ends `long-turn`; then `result` and `idle` |
| `reply-per-say` | for each `user` message, up to `turns` (default: until standard input closes): write a `delta` and a `message` with the text `<text><what was said>` (`text` default `you said: `), a `result` and `idle`. An `interrupt` while it waits is answered |

`ask` with `await: true` resumes on the answer: an allow goes on with the
next step; a deny writes a `message` `denied: <message>`, a `result` and `idle`,
and skips the steps up to the next `expect-user` or `reply-per-say` (the turn
ended). An `interrupt` that arrives in its place is answered and ends the turn
the same way (`result` `error_during_execution` and `idle`). A deny ends the turn also at the
end of the script: the steps up to the next `expect-user` or `reply-per-say`, or to the end, are
skipped. An awaited `ask` or `check` takes only the `control_response`
whose `request_id` is its own; every wait (`expect-user`, `expect-interrupt`, an awaited ask
or check) first consumes and logs a `control_response` to an earlier ask or check the fake
wrote. An `interrupt` that no step awaits is answered and logged, never an
exit 70: the host writes one whenever the consumer asks (host 19.3 step 5); so is a `control_response` to an `ask` or `check` the fake wrote that no step awaits (the deny of host 19.3 step 5), which is logged and consumed, while one whose `request_id` names none exits 70. The
program accepts `--permission-prompts=host` with `--permission-prompt-tool=stdio`
(a launch with `ask: true`) as it accepts `--permission-prompts=none`.

When the host writes a line that no step awaits and that is not one of the
writes of host 19.3 (a `user` message, a `control_response`, a hook answer,
an `interrupt`), the fake exits 70 and logs the line, so a test proves that
the host never writes `apply_flag_settings`, `mcp_set_servers`,
`set_permission_mode`, `updatedPermissions` or a second `initialize`.
It never contacts a model, reads no account file, and needs no sign-in.

### 18.3 `ScriptedResponses` and its judge origin

An https server for tests, in `src/scripted.rs`, also run as the program
`scripted-responses` (below). It binds `127.0.0.1` on a free port for each
of its two origins and serves two fixed names: `api.openai.com` for the
Responses origin and `judge.test` for the judge origin, each with a
certificate made by a test authority created for the run. The authority's
certificate is `ca_pem()`; nothing installs it in the system. A test gives
the host these as `TestNet { routes: [("api.openai.com", responses_addr),
("judge.test", judge_addr)], root_pem: ca_pem }` (host 19.9), so the host
connects to the fake while every check of the account binding (host 19.4)
runs on the URL as written: `https://api.openai.com/v1/responses` and
`judge_origin()`, which is `https://judge.test`, whatever the port.

```rust
pub struct ScriptedResponses { /* origins, scripts, recorded requests */ }
impl ScriptedResponses {
    pub fn start() -> std::io::Result<ScriptedResponses>;   // one Responses origin, one judge origin
    pub fn responses_addr(&self) -> std::net::SocketAddr;
    pub fn judge_addr(&self) -> std::net::SocketAddr;
    pub fn judge_origin(&self) -> String;                   // always `https://judge.test`: the origin a test enters as the judge's
    pub fn ca_pem(&self) -> String;
    pub fn expect_token(&self, token: &str);                // the bearer token a request must carry
    pub fn script(&self, replies: Vec<Reply>);              // consumed in order; the last repeats
    pub fn models(&self, slugs: &[&str]);                   // the answer of GET /v1/models
    pub fn requests(&self) -> Vec<Recorded>;                // Responses origin, in arrival order
    pub fn judge(&self) -> &Judge;
    pub fn log_to(&self, dir: &std::path::Path);           // from now on, each request also as a file (`--log` below)
}
pub struct Recorded { pub method: String, pub path: String, pub headers: Vec<(String, String)>, pub body: Vec<u8> }
pub enum Reply {
    Sse(Vec<SseEvent>),                    // status 200, `text/event-stream`, each event as given
    Status { code: u16, body: String },    // any status, e.g. 500, 503, 429 with a body
    UsageLimit { resets_in_s: u64 },       // 429 with the body of a usage limit (`usage_limit_reached`)
    Redirect(String),                      // 307 with `Location`
    Reset,                                 // close the connection before the first byte
    Stall,                                 // send nothing and keep the connection (an `idle-timeout`)
    Raw { status: u16, headers: Vec<(String, String)>, body: Vec<u8> },
}
pub enum SseEvent {
    Delta(String),                         // `response.output_text.delta`
    ToolCalls(usize),                      // that many `function_call` items, parallel, with call ids
    Completed { input_tokens: u64, output_tokens: u64 },   // `response.completed`, with usage
    Failed { code: String },               // `response.failed`; `usage_limit_reached` is one code
    Raw(String),                           // any line, for a malformed or unknown event
    Cut,                                   // end the body with no `response.completed`
}
pub struct Judge { /* ... */ }
impl Judge {
    pub fn script(&self, plays: Vec<Play>);                // consumed in order; the last repeats
    pub fn expect_key(&self, key: &str);                   // the bearer key a request must carry
    pub fn count(&self) -> usize;                          // every request received, whatever the play
    pub fn requests(&self) -> Vec<Recorded>;
}
pub enum Play {
    Answers(Vec<(String, f64)>),   // question name and noul score
    Down,                       // read the request, then reset the connection
    Slow { ms: u64, then: Box<Play> },
    Unreadable,                 // status 200, a body that is not JSON
    Redirect(String),           // 307 with `Location`
    Raw { status: u16, headers: Vec<(String, String)>, body: Vec<u8> },
}
```

**The program `scripted-responses`** (the form that other subsystems use;
no watane subsystem links the crate, spec §2). Arguments: `[--script
<file>] [--log <dir>]`. It starts both origins, prints one line on standard
output, `{"scripted":1,"responses_addr":"127.0.0.1:<port>","judge_addr":"127.0.0.1:<port>","judge_origin":"https://judge.test","ca_pem":"<PEM>"}`,
and serves until it is killed (SIGTERM). `--script` is a JSON file
`{"token": string?, "models": [string]?, "replies": [Reply]?, "judge_key": string?, "plays": [Play]?}`
whose `Reply`, `SseEvent` and `Play` values are the serde forms of the types
above (externally tagged, kebab-case names; the default script is one `Sse`
with `Delta("ok")` and `Completed`, and one `Answers` with zero scores for
`unsafe` and `off_task`). The judge fake answers in TypeSafe System One's
wire shape: `{"model":"jev-1.14.0","answers":{"<question>":{"type":"noul","noul":<score>}},"usage":{}}`.
`Answers` also accepts scores outside 0 to 1 to script an unreadable judge
response. Repeated question names keep the last score in the answer map.
A malformed `plays` entry is reported as a scripted Responses file
read error, since both origins share one script file.
The program and
preview validation use the same `scripted_format::Script` type and refuse unknown fields in the script and its nested objects; a key such as a comment is refused too. With `--log`, it
writes each request it receives as `<dir>/responses/<n>.json` or
`<dir>/judge/<n>.json` (`n` from 1: `{"method","path","headers","body_b64"}`),
so a test reads `requests()` and `count()` as the files of the folder.
The standalone program always starts both origins. A development preview binds
its judge account only when the script contains at least one play (18.4).
The ready line's `judge_origin` is the watane-side proof of the judge
binding. The checked provider's own page and end-to-end check are specified
and tested in agentic-harness.

**Shapes** (those of OpenAI's Responses API; a test reads them as literals).
Every response closes its connection (`connection: close`); the body of an
`Sse` is read to the close. `Reply` and `Play` serialize externally tagged
with kebab-case variant names and the field names as written above, e.g.
`{"usage-limit":{"resets_in_s":60}}`, `{"sse":[{"delta":"a"},"cut"]}`,
`"reset"`, `{"slow":{"ms":5,"then":"down"}}`.

- `GET /v1/models`: `{"object":"list","data":[{"id":"<slug>","object":"model","created":0,"owned_by":"openai"}, ...]}`.
- `Delta(t)`: `{"type":"response.output_text.delta","item_id":"msg_1","output_index":0,"content_index":0,"delta":t}`.
- `ToolCalls(n)`: n events in one write, each `{"type":"response.output_item.done","output_index":i,"item":{"type":"function_call","id":"fc_<k>","call_id":"call_<k>","name":"tool","arguments":"{}","status":"completed"}}`; `k` counts from 1 over the life of the server, so every call id is distinct.
- `Completed{i,o}`: `{"type":"response.completed","response":{"id":"resp_1","object":"response","status":"completed","usage":{"input_tokens":i,"output_tokens":o,"total_tokens":i+o}}}`.
- `Failed{code}`: `{"type":"response.failed","response":{"id":"resp_1","object":"response","status":"failed","error":{"code":code,"message":code}}}`.
- `Raw(line)`: the text as given, nothing added (the test writes its own `\n\n`). `Cut` ends the body there; later events are not sent.
- `UsageLimit{resets_in_s}`: 429, `{"error":{"type":"usage_limit_reached","code":"usage_limit_reached","message":"The usage limit has been reached","plan_type":"plus","resets_in_seconds":<resets_in_s>}}`.
- `Status{code,body}`: that status with `body` and `content-type: application/json`. `Raw{..}`: the status line, the headers and the body exactly as given (no length added: the close ends the body).
- A judge body has `model`, `answers` with one `{"type":"noul","noul":<score>}` per question, and `usage`. Clients read fields by name.
- The 401 of a wrong token or key, the 404 of an unknown route, and the 500 of an empty script use `application/json` with `{"error":{"message":"<text>"}}`.
- The log of `--log` is `{"method","path","headers":[["name","value"],...],"body_b64"}` in the order received, written when the request is recorded.

**Responses origin.** It answers `POST /v1/responses` with the next `Reply`
(a text event stream for `Sse`) and `GET /v1/models` with the slugs of
`models`; any other method or path is 404 and recorded. A request without
`Authorization: Bearer <token>` equal to `expect_token` (when set) is
answered 401. It records every request whole, so a test checks each body: a
body that is not one JSON object, one that exceeds 1 MiB, an `input` whose
prefix changes between requests (agentic-harness TECHNICAL 16, case 2),
the headers the host added and those a mod must not set (host 19.4). An
event is sent as `data: <json>` followed by a blank line, one write each,
so a test can cut after any event (`Cut`) or stop mid-stream (`Stall`).
`ToolCalls(n)` makes parallel calls for the loop's limits of 16 jobs and
8 per session (agentic-harness TECHNICAL 16, case 39).

**Judge origin.** A second origin, so that the host's account binding by
origin (host 19.4) is tested against a different one than OpenAI's. It
counts every request it receives, whether it answers, resets or redirects:
`count()` equals the number of requests that reached the server, so a test
proves that a refused request sent nothing (`count()` stays 0: not-owner,
a wrong method, another origin, a redirect target). `Down` reads a request
and resets; `Slow` waits `ms` before its `then`; `Unreadable` answers
status 200 with a body that is not JSON; `Redirect` answers 307; a test points it at the other origin of the same
server (or at the judge's own), whose `requests()` or `count()` show that
the host followed none. `Answers` returns the TypeSafe System One body of
section 18.3.
It checks `expect_key` as the Responses origin checks its token, answers a
wrong or missing key 401, and records the request, so a test sees that the
key was added by the host and that the request holds no key of its own.

**Use with a host** (the example is `tests/it/scripted_host.rs`, host 19.9). `Host::open` of a
temp home with `Mode::Home { app: Some(<a Confirm whose accounts() is a fake AccountSource>) }`,
`Host::set_test_net(TestNet { routes: [("api.openai.com", responses_addr), ("judge.test",
judge_addr)], root_pem: ca_pem })`, `expect_token` set to the fake's token, and host's fixture
`https` installed. A mod's `https-stream.start` of `POST https://api.openai.com/v1/responses` with
`account: "openai"` then reaches the fake with `Authorization: Bearer <token>`; every refused
request leaves `requests()` and `judge().count()` at 0. The crate's `[dev-dependencies]` enable
`watane-host` in a debug profile and `tokio` (`rt`, for the async `Host::install`).

### 18.4 In a preview (W5, F-MAKE-4)

Dev records the three profile answers beside the preview. Reuse requires an
exact match of each answer, including `none`; a changed answer restarts the
preview while keeping its home. Before a restart, dev removes the old answer
record, so a failed start cannot leave it as a reuse signal. Two concurrent
`serve` runs on one preview folder can still race over the record.

A preview refuses the Claude Code grants and the participant's accounts
(W5; host 19), so a mod that uses Claude Code in a preview would stop at
once. The maker tools offer the fake `claude` instead:

- `serve` links `fake-claude` into `<P>/claude/` and starts the preview with
  `--fake-claude <P>/claude/fake-claude` (9.3 step 2 and 3; host 19.9). The
  maker's script is `<P>/claude/fake-claude.json`; if it is absent, `serve`
  writes the default `{"steps":[{"do":"expect-user"},{"do":"delta","text":"This is the fake claude."},{"do":"message","text":"This is the fake claude."},{"do":"result"},{"do":"idle"}]}`.
  The maker edits it like a contract test file; the fake reads it at each
  start, so an edit applies to the next session without a new `serve`.
- If `fake-claude` is not found (9.1), `serve` and `doctor` give the warning
  `preview.fake_claude_missing` (2.2), and a start of Claude Code in that
  preview ends `no-binary` (host 19.9).
- On Linux and macOS with a development host, `watane-dev serve [--script <file>]`
  enables scripted Responses when a served mod declares `http.hosts` with
  `api.openai.com`, or when a script is supplied. `--script` takes a path
  relative to the invoking directory and conflicts with `--stop`. Without it,
  `serve` looks for `scripted-responses.json` in the root mod folder. With no
  file the program uses its built-in reply (18.3). The format is the
  standalone program's JSON from 18.3. Its optional `token` is a fixture
  value and defaults on the preview side to `watane-preview`.
- A nonempty `plays` list enables the preview judge account at the program's
  `https://judge.test` origin (host 19.9). The script's `judge_key` is a fixture
  key. It defaults to `watane-preview-judge`. A test build of the provider lists
  `judge.test` in `[http].hosts` and uses the same origin for its judge requests
  and settings page. The app shows the origin entered for that test build when
  it is installed in a participant home under the usual app account rules.
  The host reports the entered origin as `judge_origin` in its ready line, and
  dev includes it in the `serve --json` result, including on reuse. These
  results carry only the origin. If none of the served mods has a granted
  HTTP entry for the judge host, `serve` gives `preview.judge_grant_missing`
  and tells the maker to add the host to `[http].hosts` in the judge client's
  `mod.toml`, import `watane:host/accounts@0.2.0` (or `watane:host/https-stream@0.1.0` for a 0.1.0 mod) in `wit/world.wit`, and rerun
  `serve` with its original options. A script without plays, including one with only
  `judge_key` or an empty `plays` list, leaves the judge account unavailable
  and omits `judge_origin`. Dev passes the same arguments and snapshot in either
  case. When a provider other than System One expects its judge API's own response
  format, use `raw` plays with that format (18.3).
- Dev finds `scripted-responses` beside `watane-dev`, on PATH, or via the
  override `WATANE_SCRIPTED_RESPONSES` (checked first). Dev passes the host
  a private, temporary snapshot of the script and removes it after startup
  (host 19.9). Dev validates a supplied script against the 18.3 format
  before testing the mod. A missing program or a host that rejects the
  setting gives `preview.scripted_openai_missing` and starts or reuses
  an ordinary preview when no script was supplied. A host refusal is remembered
  for a hash of the selected program path and the supplied script's bytes
  and for the live preview port, preserving
  the API and MCP connection on the next serve without a script. A scripted
  refusal's marker keeps the host's cause verbatim after its first line, written in the same step as
  the marker (the first line alone is compared), and the reuse warning's message ends in `: <cause>`; a marker without a cause still reads. With a supplied script,
  invalid input or unavailable scripted preview support fails with
  `env.preview_start` and names the maker's file.
  An unchanged script reuses a live preview. Changing the script or enabling
  or disabling scripted Responses restarts the preview and keeps its data.
  Released tools lack the scripted server until the distribution packs it.
- Contract tests (8) do not use the fakes: a contract test fakes the host's
  interfaces by key (8.1), and the agent layer's calls are tested with the
  kernel's own tests.

The fake's replies are scripts, never the output of a model, so a preview
shows how a mod handles a stream, not what an agent would say.

> The preview host supports both interface versions. A 0.2.0 mod sends
> account requests through `accounts.send`; an ordinary granted host uses
> `wasi:http@0.3`. `fake-claude` is started as today.

## 15.5 The agent layer fakes

Realises: – (how the fakes of 18 are tested)

The scripted preview tests in `tests/it/scripted_preview.rs` cover automatic
fallback, validation of the maker's script, and the real preview lifecycle.
The `s114_restart_*` preview unit tests check that shutdown waits for the
home lock after the run marker is gone.

The fakes are tested without the host, by their own clients: `fake-claude`
and `scripted-responses` as child processes that the test drives over pipes, `ScriptedResponses` by
an https client in the test that trusts `ca_pem()`. Oracles are literal
lines and bytes written in the test.

| Test | Checks | Level / oracle |
|---|---|---|
| `fake_claude::ac1_version_default_and_from_script` | `--version` prints `2.1.295 (Claude Code)` by default and the script's version when set; the script is read from the folder of the executable, not from the environment | child process; literal text |
| `fake_claude::ac2_default_script_over_pipes_dev_f_50`, `ac2_script_overrides_and_hooks` | the answer to `initialize` holds `hook_on_failure_supported: true` and `hooks_applied: true` for a request with a hook; a script with the field `false` or absent gives that; `init` defaults to the launch's tools, servers, mode and plugins, and an `init` override changes only its field | child process; literal request and lines |
| `fake_claude::ac6_raw_line_and_hex`, `ac6_ask_check_cancel_and_answers_dev_f_50`, `ac6_expect_interrupt_answers_it`, `ac1_expect_interrupt_consumes_earlier_answer`, `ac2_awaited_ask_takes_only_its_own_answer`, `ac2_answer_naming_no_ask_exits_70`, `ac3_deny_ends_the_turn_at_the_end_of_the_script`, `s100_fix5_ac5_load_rate_counts_and_interrupt`, `s100_fix11_ac1_load_rate_writes_every_entry_at_any_ratio`, `ac6_delta_chunks` | each `do` of 18.2 writes the line it names, in order: a `delta` in chunks, a `message`, `result`, `idle`, `ask` and `check` with and without `await`, `cancel`, `raw` with a `hex` that is not UTF-8 and with a duplicate top-level key | child process; literal lines |
| `fake_claude::ac6_ask_check_cancel_and_answers_dev_f_50` (`error`) | a `check` with `error: true` and with `timeout: true` writes the hook failure and nothing, as the script says | child process; literal lines |
| `fake_claude::ac3_missing_and_forbidden_arguments_exit_64_dev_f_50` | each flag of the list of 18.2 exits 64 naming it; a missing fixed argument exits 64 | child process; literal exit status and text |
| `fake_claude::s100_ac1_long_turn_entries_result_idle`, `s100_ac1_long_turn_defaults` | `long-turn {entries: 3, bytes: 16}` writes `entry 1 xxxxxxxx` to `entry 3 xxxxxxxx`, `result` success and idle; the defaults are 100 entries of 32 bytes; every line parses as `ClaudeOutput` | child process; literal texts |
| `fake_claude::s100_ac2_long_turn_interrupted_session_goes_on` | an `interrupt` after the first entry is answered, fewer than 1000 entries follow, then `result` `error_during_execution` and idle; a following `expect-user` accepts the next `user` message | child process; literal lines |
| `fake_claude::s100_ac3_reply_per_say`, `s100_ac3_reply_per_say_text_until_stdin_closes_and_interrupt` | each `user` message gets a `delta`, a `message` `you said: <it>` (or the given `text`), `result` and idle; `turns` bounds it, without it the program exits 0 when stdin closes; an `interrupt` while it waits is answered | child process; literal lines |
| `fake_claude::s100_ac4_ask_allow_goes_on`, `s100_ac4_ask_deny_ends_the_turn`, `s100_ac4_ask_deny_interrupted_then_interrupt`, `s100_ac4_interrupt_in_place_of_the_answer` | an awaited `ask`: allow logs the answer and goes on; deny writes `denied: <message>`, `result`, idle and skips to the next `expect-user`; the deny `interrupted` followed by the `interrupt` ends the turn and the interrupt is answered; an `interrupt` in place of the answer is answered and ends the turn | child process; literal lines |
| `fake_claude::s100_ac5_load_writes_ten_thousand_entries` | `load {entries: 10000}` writes 10 000 entries of 1024 bytes in order, `result` and idle, within 5 s (the time is printed) | child process; literal texts |
| `fake_claude::s100_ac6_host_permission_arguments_and_unawaited_interrupt` | `--permission-prompts=host --permission-prompt-tool=stdio` are accepted; an `interrupt` no step awaits is answered and logged, never exit 70 | child process; literal lines and log |
| `fake_claude::regress_s100_unawaited_ask_deny_during_long_turn_keeps_the_session`, `regress_s100_answer_to_no_written_request_exits_70` | a deny for an unawaited `ask` during a `long-turn` is consumed and the next `say` is answered; an answer naming no written request exits 70 | child process; literal lines |
| `fake_claude::ac5_lines_no_step_awaits_exit_70` | a line `apply_flag_settings`, `mcp_set_servers`, `set_permission_mode`, a `control_response` with `updatedPermissions` or a second `initialize` exits 70 and is logged; a `user` line, an answer and an `interrupt` (awaited or not) do not | child process; literal lines |
| `fake_claude::ac6_sleep_exit_and_crash_dev_f_50`, `ac6_hang_ignores_stdin_until_killed` | `exit {code: 3}` exits 3 after flushing; `crash` ends by `SIGKILL`; `hang` writes nothing more until it is killed | child process |
| `fake_claude::ac4_log_holds_arguments_environment_and_stdin_in_order_dev_f_50` | `fake-claude.log` holds the arguments, the environment variables and each stdin line, in order | file compared with literal lines |
| `preview::unix::tests::ac7_*` (4 tests), `fake_claude::ac7_serve_passes_the_flag_to_the_host_dev_f_52` (slow) | `serve` links `<P>/claude/fake-claude` (a copy where linking fails), writes the default script once and never overwrites one that exists, and starts the host with `--fake-claude <P>/claude/fake-claude` after `--preview`; without the program, the warning `preview.fake_claude_missing` and no flag; `WATANE_FAKE_CLAUDE` set to a missing file gives the same warning | unit: temp folder, literal script and argument vector; slow: `fake-watane`'s `args.json` |
| `doctor::tests::ac7_fake_claude_field_and_warning_dev_f_52` | `doctor --json` has `fake_claude` set when found, and `null` with the warning `preview.fake_claude_missing` when not | in-process; literal JSON |
| `scripted::ac2_default_script_models_and_404_dev_f_51`, `scripted::ac4_token_and_whole_requests_dev_f_51`, `scripted::ac2_empty_scripts_return_json_errors` | the default stream, models, token checks, request recording, and JSON bodies for built-in 401, 404 and 500 errors | HTTPS client |
| `scripted::ac2_script_in_order_last_repeats`, `scripted::ac3_sse_events_each_one_write_dev_f_51`, `scripted::ac3_cut_has_no_completed`, `scripted::ac3_status_usage_limit_redirect_raw_dev_f_51`, `scripted::ac3_reset_and_stall` | sequence and repeat, the events and statuses of 18.3, redirect, reset, and stall | HTTPS client and literal responses |
| `scripted::tests::ac3_each_event_is_one_write_and_cut_ends_it` | each event write and the boundary of a cut | in-process |
| `scripted::ac4_chunked_body_is_recorded_whole`, `scripted::tests::ac4_chunk_extensions_and_split_reads_preserve_the_body` | whole request bodies across chunk framing, including a chunk with an extension and a separate body read | HTTPS client and parser input |
| `scripted::ac1_two_origins_and_one_authority_dev_f_51`, `scripted::ac7_dropping_the_server_closes_both_listeners` | certificate trust and loopback binding on both origins, and both listeners close after drop | HTTPS client and TCP connections |
| `scripted::ac5_judge_plays_dev_f_51`, `scripted::ac5_judge_key_and_repeat` | `noul` scores, slow and failed plays, redirect, raw reply, key authorization and request counts | HTTPS client and literal JSON values |
| `scripted::ac6_program_default_and_log_dev_f_51`, `scripted::ac6_program_script_file`, `scripted::ac6_program_refuses_unknown_script_fields`, `scripted::ac6_program_ends_on_sigterm` (Unix) | the startup line's exact key set, both TLS origins and logs, a supplied script, one unknown-field refusal (exit 1, empty stdout, the stderr text; the nesting is `scripted_format::tests::ac3_unknown_fields_are_refused_at_every_level`), and termination | child process |
| `scripted_host::ac1_case_3_a_scripted_turn_streams_into_the_mod_with_the_accounts_token`, `scripted_host::ac2_case_19_*`, `scripted_host::ac3_*` | the first consent notice and later streams under a saved consent, account binding and stream outcomes | real host and scripted Responses origin |

**0.2.0 fakes for futures and streams** (the host Harness, host 2.6, and the
contract file, 8.1). For a 0.2.0 mod they replace the fakes of the
host-stream hub and of `https-stream` that the rows above and 18.3 test
through `scripted_host::*`:
- a fake function may return a future or a stream, written
  `{"future": ...}` or `{"stream": [...]}`; both are finite, so a test never
  waits for an item that nothing will send;
- a `wasi:http` body arrives in parts, and `"read-error":true` makes the
  read after the last part fail (D-AF4: the Harness fake of `wasi:http/client`);
- no host-stream fake remains: `stream-sink`, `stream-producer` and the
  `streams` fake of the hub have nothing left to feed.

A unit test of 8.2 proves the generic forms (a step with an `async func`, a
`{"future": ...}` and a `{"stream": [...]}` of three items passes; a changed
item fails it). A contract test proves the HTTP fake: a contract test of a mod whose
`wasi:http/client` fake has body `["ab", "cd"]` and `"read-error":true`:
the exact bytes, then the fake's error.

The `scripted_host::*` tests cover 0.1.0 mods.

Other tests that need the host or app are in their own suites (host 19,
app 19) and in agentic-harness TECHNICAL 17 B, D and E.

## Not designed yet

None: every requirement of FUNCTIONAL has a design above.
