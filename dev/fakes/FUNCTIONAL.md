# dev fakes: functional specification

What the fakes capability of `dev` does: it stands in for the agent layer's outside parties, a fake
`claude` and a scripted Responses endpoint with a judge origin, for tests of every subsystem and for
a maker's preview.
Ids keep their `DEV-F-<n>` and `DEV-S-<n>` form, unchanged by the split; requirements that span capabilities are in
[the index](../FUNCTIONAL.md). Each `Traces:` line cites ids of `spec/FUNCTIONAL.md`.

## Terms

None beyond those of the index and `spec/FUNCTIONAL.md`.

## Requirements

### 5d. The agent layer fakes (serves V3)

- **DEV-F-50** dev must provide a fake `claude`, a program that the host starts in place of `claude`, that speaks the stream-json and control protocol of Claude Code from a script of the maker or the test: its `initialize` answer and `init` line, streamed text, finished messages, permission asks, tool checks and their failures, an exit or a crash. It must refuse a flag that the host never passes and record everything the host writes to it. Traces: F-MAKE-3, F-MAKE-4, F-AGENT-5.
- **DEV-F-51** dev must provide a scripted server for tests, as a Rust API and as a program that other subsystems start, that plays an OpenAI Responses endpoint from a script (text, usage limits, retryable errors, tool calls, models), checks and records every request, and also serves a judge origin that counts every request it receives and answers a scripted `noul` score per question in TypeSafe System One's shape, is down, slow or unreadable, or answers a redirect. It must listen on the loopback only. Traces: F-MAKE-3, F-AGENT-6, F-AGENT-9.
- **DEV-F-52** When the maker runs `serve`, dev must offer the fake `claude` to the preview in place of the real Claude Code grants and the participant's accounts, with the maker's script or a default one, and must warn, in `serve` and in `doctor`, when the fake is missing. Traces: F-MAKE-4, W5.
- **DEV-F-53** When the maker previews an OpenAI-backed mod, dev must offer a scripted stream using the maker's script or a built-in reply. If automatic setup is unavailable, dev must warn and serve the ordinary preview. A supplied script requires a working scripted preview and must be valid before the build starts. Traces: F-MAKE-4, W5.
- **DEV-F-63** A preview may answer skill store and skill remove questions independently with explicit `allow` or `deny` flags. Without a flag it refuses that question. Traces: F-AGENT-10.

## Offer

When a preview or a test asks, fakes give a program that speaks for `claude`, and a scripted server for the Responses endpoint and the judge, both from a script.

## Scenarios

Each scenario is an acceptance test; TECHNICAL 15.2 names its oracle.

| Id | Given | When | Then |
|---|---|---|---|
| DEV-S-54 | `fake-claude` with the script `{"steps":[{"do":"delta","text":"hi"},{"do":"message","text":"hi"},{"do":"idle"}]}` beside it | started with the fixed arguments of host 19.3 and sent a valid `initialize` | it writes the `initialize` answer, the `system/init` line, the stream events of `hi`, the finished message and the idle line, in this order; the log holds the arguments, the environment and the one stdin line. |
| DEV-S-55 | `fake-claude` | started with `--safe-mode` or without `--restricted` | exit 64; standard error names the argument. |
| DEV-S-56 | `fake-claude` with an `ask` step with `await: true`, then `expect-user` | the test writes a `control_response` allow, then `{"type":"apply_flag_settings"}` | the first is logged; the second exits 70 and is logged. |
| DEV-S-57 | `fake-claude` with a `check` step with `timeout: true`, and with `crash` | each is run | the first writes no more for that check; the second ends by `SIGKILL` with nothing flushed. |
| DEV-S-66 | `fake-claude` with `long-turn {entries: 1000, every-ms: 5}` then `expect-user`; and with `ask {await: true}`, `message after`, `expect-user`; the launch has `--permission-prompts=host --permission-prompt-tool=stdio` | the test writes an `interrupt` after the first entry, then a `user` message; in the second script a deny `{"behavior":"deny","message":"no"}`, or an `interrupt` instead of an answer | the first answers the interrupt, writes fewer than 1000 entries, `result` `error_during_execution` and idle, and accepts the `user` message; the deny writes `denied: no`, `result` and idle and not `after`; an interrupt in place of the answer is answered and ends the turn the same way; no exit 70. Traces: `fake_claude::s100_ac2_*`, `s100_ac4_*`. |
| DEV-S-58 | `ScriptedResponses` with the script `[Sse([Delta("a"), Completed{3,1}])]` | an https client that trusts `ca_pem()` posts to `/v1/responses` | the answer is `text/event-stream` with the two events as lines; `requests()` holds the post whole. |
| DEV-S-59 | the same with `[UsageLimit{3600}, Status{500}, Sse([Cut])]` | three posts | the first is 429 with the usage-limit body, the second 500, the third ends with no `response.completed`; a fourth repeats the third. |
| DEV-S-60 | the same with `models(["gpt-x"])` | `GET /v1/models`, then `GET /v1/other` | the first lists `gpt-x`; the second is 404 and recorded. |
| DEV-S-61 | the same | a client that trusts only the system roots connects | the TLS handshake is refused; the server's address is `127.0.0.1`. |
| DEV-S-62 | the judge with `[Answers([("unsafe", 0.0), ("off_task", 0.0)]), Answers([("unsafe", 0.9), ("off_task", 0.8)]), Answers([("unsafe", 0.5), ("off_task", 0.1)]), Down, Unreadable, Redirect("https://127.0.0.1/x")]` | six posts with the right key | each answer body has the scripted `noul` scores; the reset, the unreadable 200 and the 307 are as scripted; `count()` is 6. |
| DEV-S-63 | the judge with `expect_key("k")` | a post with a wrong key, then a post that is never sent | the first is 401 and counted, so `count()` is 1; nothing else was received. |
| DEV-S-64 | a mod with a page, `fake-claude` beside `watane-dev`, and no `<P>/claude/fake-claude.json`; then the same with no `fake-claude` found; then `doctor` with none | `serve --json`, `serve --json` and `doctor --json` | exit 0; the preview was started with `--fake-claude <P>/claude/fake-claude`, and the default script was written; in the second the preview has no such flag and `warnings` holds `preview.fake_claude_missing`; a maker's script that exists is never overwritten; `doctor` has `fake_claude: null`, the same warning and no error. |
| DEV-S-65 | the program `scripted-responses` with `--log d` | started, then one `POST /v1/responses` and one judge post over TLS that trusts its `ca_pem` | one JSON line on standard output with both addresses, `judge_origin` (`https://judge.test`) and `ca_pem`; `d/responses/1.json` and `d/judge/1.json` hold the requests; SIGTERM ends it. |
| DEV-S-67 | a mod using OpenAI with a compatible host and scripted server, then a host or installation without scripted preview support | `serve --json` with the built-in reply, a folder script, or `--script` | the mod receives scripted events and keeps its state across a restart. When automatic setup is unavailable, `preview.scripted_openai_missing` accompanies an ordinary preview. A supplied script fails when setup is unavailable. An invalid script names the original file and its error. |
