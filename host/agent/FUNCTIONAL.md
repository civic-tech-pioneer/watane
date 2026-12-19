# host agent: functional specification

What the agent capability of `host` does: the agent layer apart from Claude Code: component streams, requests and timers, callers and consents, HTTPS and accounts, agent tools. It offers timers, consents and toolsets for mods and for the claude capability.
Ids keep their `HOST-F-<n>` form, unchanged by the split; requirements that span capabilities are in
[the index](../FUNCTIONAL.md). Fixtures are in TECHNICAL 13.1.

## 1. Terms

| Term | Meaning here |
|---|---|
| stream | The component model's `stream<T>`, read by its holder with backpressure. |
| consent | A participant's answer, kept with the grants per origin client: a workspace, the account `openai`, a toolset. |
| host request | An outside effect happens when the call makes it. |

## 2. Requirements

### 2.1 Streams (serves V2)

- **HOST-F-57** Component streams carry items in order. A page reader or pipe holds one item while awaiting its consumer (host 6.6). Numbered host batches are gone. Removed in S574 (0.1.0 only). Traces: F-AGENT-5.
- **HOST-F-58** A consumer trap drops its stream end; the producer's write returns `Dropped`. Host batch retries are gone. Removed in S574 (0.1.0 only). Traces: F-AGENT-5.
- **HOST-F-59** A consumer that is not ready does not read; this provides backpressure. Batch `defer` and `resume` are gone. Removed in S574 (0.1.0 only). Traces: F-AGENT-5.
- **HOST-F-60** An awaited write completes or returns `Dropped`. The 256-item host queue and lag clock are gone. Removed in S574 (0.1.0 only). Traces: F-AGENT-5.
- **HOST-F-61** Each pipe and page reader holds one item. Aggregate host stream byte budgets are gone. Removed in S574 (0.1.0 only). Traces: F-AGENT-5.
- **HOST-F-62** A page must be the consumer of a stream only through the host-owned connection id of its own bidirectional `/channel`; a message cannot name another connection. The host must keep one lossless queue for each connection and end its streams `gone` when it closes. Ordinary `/call` carries no connection id. Traces: F-AGENT-5, W8.
  > For a 0.2.0 mod: A page reads a future or stream of a call through a page handle of its own connection, one read at a time; closing the connection closes its handles, and the host signals cancellation to the work that served them (host 6.6 step 7).

### 2.2 Requests and timers (serves V2, V5)

- **HOST-F-63** An outside effect happens when the call makes it. A timer commits with the writes of the task that made it, also when a caller fails later; a failed task drops its uncommitted writes and timers. Deferred top-level request chains are gone. Removed in S574 (0.1.0 only). Traces: F-AGENT-6.
- **HOST-F-64** The host must keep timers for each mod in its state: ids of at most 128 bytes, at most 256 live, delays up to 30 days; a timer must survive a restart, one due during downtime must fire soon after start, and `after` with a live id must replace it. Traces: F-AGENT-6.
  > For a 0.2.0 mod: a timer is written in the transaction of the task that made it (HOST-F-63); `timer-sink.fired` is `async`.
- **HOST-F-73** The host must run an event delivery and a collect answer with the subscriber as origin client, never the emitter or the collector, and must check at apply and at each timer firing that the origin client is still installed and enabled with the identity it carried; removing a mod must leave no timer carrying it, so a later install with the same identity gains no authority from one. Traces: F-RUN-6, F-AGENT-7.

### 2.3 Callers and consents (serves V5)

- **HOST-F-65** The host must tell a mod the identity of its caller (`<publisher>/<slug>`, `local/<slug>`, `page`, `agent:<handle-name>`, or `host`), taken from the transport and never from a request field. A session-bound tool call shows its host-minted `agent:h<30 hex>` identity only to the directly called tool mod; every nested callee sees the calling mod. A plain `toolset.call` shows `agent:<handle-name>`. Traces: F-AGENT-7.
- **HOST-F-68** The host must keep the consents of workspace, account `openai` and toolset per origin client with the grants, must tell the requester `consent-pending {what}` once while one waits, and must end the dependent streams and close the dependent handles when one is withdrawn. Traces: F-AGENT-9, F-INST-5.
  > For a 0.2.0 mod: `consent-pending {what}` is sent once on the `progress` stream of a start, `accounts.send` or `agent-tools.open`, and a withdrawn consent ends the dependent work and closes the dependent resources (`session`, `toolset`) through the fences.
- **HOST-F-75** A toolset consent must cover only the functions its words named; a function the toolset gains later, a function of a mod that has since gained `Manage`, and a function of a different mod installed under a removed mod's local name must reach no agent until the participant consents again. Traces: F-AGENT-1, F-AGENT-4, F-AGENT-7.
- **HOST-F-79** Only a `mods:agent` mod must call `agent-access.ask`; its answer is a component stream of byte lists, and a `manage` lease must end when that stream ends or is dropped. Traces: F-AGENT-4.
- **HOST-F-86** A direct question from an agent's own page may ask to store or remove a skill. The host checks the name and summary bounds, asks the participant through the app, and sends a distinct skill refusal on denial. Traces: F-AGENT-10.

### 2.4 HTTPS and accounts (serves V5)

- **HOST-F-69** The host must send `wasi:http@0.3` requests under the HTTPS, no-redirect, size, partial-read and early-stop checks, to exact named `Http` hosts or, under `HttpAny`, public addresses of any HTTPS host (6.8). Account requests use `accounts.send`, which adds the credential itself and confines `openai` and `judge` to their approved destinations. Legacy HTTPS stream imports are gone. Removed in S574 (0.1.0 only). Traces: F-AGENT-9, W9.
- **HOST-F-72** When the app reports that an account changed (a sign-out, a judge key removed), the host must end every live request that used that account `gone`. Traces: F-AGENT-9.
  > For a 0.2.0 mod: The host must end every live `accounts.send` request and its response of that account at once, with `gone` as the cancellation error.

### 2.5 Agent tools (serves V3, V5)

- **HOST-F-70** The host must give a `toolset` resource only the tools named by its consent, with the annotations `@parallel` and `@idempotent` of the tool mod, and refuse management functions unless the participant named them. `toolset.call` returns its result directly and checks the owner on each call. Keyed job streams are gone. Removed in S574 (0.1.0 only). Traces: F-AGENT-1, F-AGENT-4.
- **HOST-F-76** A session tool call must show the tool's mod an opaque identity made by the host for that session, stable across its calls and different for another session, while the toolset's original handle continues to decide authority. The starter must learn the same identity when a Claude session starts or an OpenAI session tool resource opens. The identity itself must reach no session or toolset. Traces: W38, W39, C-session.
- **HOST-F-77** A Claude Code or shell session started with a held toolset must receive that toolset's consented tools through `/mcp/agent`. A function outside the grant stays refused and the session token must end with the session. Traces: W38, W39.

## 3. Scenarios

The legacy relay stream fixtures are gone. Removed in S574 (0.1.0 only). Current
component stream and page-reader scenarios use the 0.2.0 fixtures of TECHNICAL 13.1.

- **HOST-S-48** Removed in S574 (0.1.0 only). Component stream behavior is covered by host 6.6 and 19.2.
- **HOST-S-49** Removed in S574 (0.1.0 only). Component stream behavior is covered by host 6.6 and 19.2.
- **HOST-S-50** Removed in S574 (0.1.0 only). Component stream behavior is covered by host 6.6 and 19.2.
- **HOST-S-51** Removed in S574 (0.1.0 only). Component stream behavior is covered by host 6.6 and 19.2.
- **HOST-S-52 Page connection** (HOST-F-62). A page reads a call's future or stream
  through a handle belonging to its own `/channel` connection, one item at a time.
  Closing that connection closes the handle and cancels its serving work. A call
  cannot supply another connection's handle (host 6.6).
- **HOST-S-53 Rollback** (HOST-F-63). A failed task leaves no uncommitted timer
  or state write. A nested callee's committed timer remains committed if its
  caller later fails. Deferred top-level request rollback is gone. Removed in S574 (0.1.0 only).
- **HOST-S-54 Timers** (HOST-F-64). When `api.after("t", 50)` runs, `fired` is `["t"]`
  after 100 ms, once. `api.after("t", 5000)` then `api.after("t", 50)` fires
  once, at 50 ms. `api.after("t", 5000)` then `api.cancel-timer("t")` fires
  never. After `after("t", 5000)`, closing the host, waiting past the due time
  and opening it again, `fired` is `["t"]` soon after open.
- **HOST-S-55 Timer limits** (HOST-F-64). The 257th live id fails `too-many`; an id
  of 129 bytes fails `bad-id`; a delay of 2 592 000 001 ms fails `bad-delay`
  and 2 592 000 000 ms succeeds.
- **HOST-S-56 Identity** (HOST-F-65). `api.who` of `relay`, called by a page, reports
  the identity `page`; through `relay-front`'s `who`, published by K,
  `<K>/relay-front`; by a local `relay-front`, `local/relay-front`; by an agent of handle `h1`,
  `agent:h1`. A `/call` body with a field `caller` is
  400 (HOST-S-12 unchanged).
- **HOST-S-58 Consent** (HOST-F-68). Given a launch with `"profile":"coder"` and a
  workspace new for the origin client, and a fake app that holds the answer,
  the fake app's `ConsentRequest` names the origin client, `via` the provider,
  the folder and `profile` `"coder"`; the start's `progress` stream carries
  `consent-pending("workspace:<via>:<folder>")`, once, and
  `fake-claude` is not started; after `Granted`, `initialized` follows, a second
  start in the folder asks nothing and pushes no `consent-pending`, and
  `installed.json` holds `{"kind":"workspace","via":"<provider identity>","folder":"<folder>"}` for the
  origin client; after `withdraw_consent`, a live session in the folder (also one with it
  in `extra-workspaces`) ends `gone` within 1 s, also mid-turn, and a session in another
  folder goes on. `Refused`, a dropped answer or 600 s resolve the `session` future to
  `consent-refused("workspace:<via>:<folder>")` and the next start asks again.
- **HOST-S-59 Accounts** (HOST-F-69, 71, 72). A request with `account: "judge"` ends
  `no-account` without a key for the executing mod's exact identity or in a
  preview. A bound request by `GET`, to another origin, or to an origin not
  in `[http]` fails `destination`, as does an `account` of `"other"`. The
  scripted judge server (dev 18) counts no request in these cases. A URL
  `https://JUDGE.example:443/v` for the entered origin `https://judge.example`
  is sent, a redirect is not followed, and `account_changed(Judge)` ends a
  live judge request `gone`. `judge_origin("https://Judge.Example:443/")` is
  `"https://judge.example"`, and with `/v1` or `?q` it fails `bad_request`. In
  a preview with `--fake-claude`, a `claude-code` start runs that program; with
  none it ends `no-binary`; `account: "openai"` ends `no-account`.
- **HOST-S-60 Tools** (HOST-F-70). `agent-tools.open` returns a `toolset` resource after consent. `describe` lists `parallel: true` for a tool whose WIT doc comment holds `@parallel`; `toolset.call` is async and returns the result directly. A plain call shows the handle through `caller.identity()`; `session-tools.call` shows the session identity only to the tool's own frame. A toolset names a `manage` function only when the consent named it. Keyed job streams are gone. Removed in S574 (0.1.0 only).
- **HOST-S-61 Subscriber is its own origin** (HOST-F-73). Given `notes` holding a
  workspace consent for folder `F` and the account consent `openai`, and a
  mod `z` with `claude-code` granted, `Http` `api.openai.com` granted, and a
  granted subscription to an event of `notes` whose export calls
  `claude-code.start` with workspace `F` and `accounts.send` with
  `account: "openai"`. When `notes` emits the event, then the fake app's
  `ConsentRequest`s name `origin` `z` (not `notes`), `fake-claude` is not
  started before `Granted`, and with `Refused` both progress streams report
  `consent-refused("workspace:<z identity>:F")` and `consent-refused("account:<z identity>:openai")`.
  The same holds when `notes` collects from `z` (9.4).
- **HOST-S-62 Origin gone** (HOST-F-73). Given `z`, called by `notes`, that sets
  `timers.after("t", 50)` and opens a `claude-code` start in `notes`'s
  consented folder `F`. When the participant disables `notes`, then the
  start's stream ends `gone` and `fake-claude` is not running; when `t`
  fires, its start for `F` asks a consent with `origin` `z`. The firing
  reads `some(<z identity>)` from `timers.firing-origin()`. A nested call
  under the firing reads `none`. When `notes` is
  removed and a local mod is installed under the local name `notes` and given
  a consent for `F`, then `z`'s fired timer still asks with `origin` `z`.
- **HOST-S-65 Toolset grows** (HOST-F-75). Given `notes` with a granted consent
  for toolset `t` = `["tool:api"]` while `api` has `a`, and a `toolset` resource for `t`.
  When `tool` is updated so `api` also has `b`, then `describe` lists only
  `tool_api_a` and `call(.., "tool_api_b", ..)` fails `unknown-tool`; `installed.json` holds
  `{"kind":"toolset","toolset":"t","functions":["tool_api_a"]}`. A new
  `open(["t"])` asks with `functions` `["tool_api_a","tool_api_b"]`; after
  `Granted` both are listed.
- **HOST-S-66 Origin gone, same identity** (HOST-F-73). Given a local mod `notes`
  (slug `notes`, identity `local/notes`) holding a workspace consent for
  folder `F`, and a local mod `z`, called by `notes`, that sets `timers.after("t",
  60000)` whose firing starts `claude-code` in `F`. When `notes` is removed,
  then the `timers` row of `z`'s `t` holds `"origin":"local/z"`
  (not `"local/notes"`). When another folder with slug `notes` is installed
  as a local mod (identity `local/notes`, local name `notes`) and given a
  consent for `F`, and `t` fires, then the fake app's `ConsentRequest` names
  `origin` `z`, and with `Refused` the start ends `consent-refused("workspace:local/z:F")`.
  The firing reads `some("local/z")` from `timers.firing-origin()`.
- **HOST-S-68 Toolset name reused** (HOST-F-75). Given `notes` with a granted
  consent for toolset `t` = `["tool:api"]` storing `["tool_api_a"]`. When
  `tool` is removed and another mod (another slug, local name `tool`, export
  `api` with `a`) is installed, then `installed.json` holds
  `{"kind":"toolset","toolset":"t","functions":[]}`, a `toolset` resource for `t` lists no
  tool in `describe`, `call(.., "tool_api_a", ..)` fails `unknown-tool`, and a
  new `open(["t"])` asks with `functions` `["tool_api_a"]`. Likewise, with the
  first `tool` installed, when the participant grants it `Manage` (no update), the stored list
  becomes `[]` and `tool_api_a` is `unknown-tool` until a new consent.
- **HOST-S-69** Removed in S574 (0.1.0 only). Component stream behavior is covered by host 6.6 and 19.2.
