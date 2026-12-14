# host agent: functional specification

What the agent capability of `host` does: the agent layer apart from Claude Code: streams, requests and timers, callers and consents, HTTPS and accounts, agent tools. It offers streams, timers, consents and toolsets for mods and for the claude capability.
Ids keep their `HOST-F-<n>` form, unchanged by the split; requirements that span capabilities are in
[the index](../FUNCTIONAL.md). Fixtures are in TECHNICAL 13.1.

## 1. Terms

| Term | Meaning here |
|---|---|
| stream | Numbered items from one producer to one consumer, in order, with backpressure. 0.2.0: the component model's `stream<T>`; the host stream goes in A4. |
| origin client | The mod whose authority a chain carries: the mod of the page, or the owner of the agent's handle. Consents are kept per origin client. |
| consent | A participant's answer, kept with the grants: a workspace, the account `openai`, a toolset. |
| host request | A call whose outside effect the host applies only after the call's chain has committed durably. 0.2.0: an outside effect happens when the call makes it (A3, A4). |

## 2. Requirements

### 2.1 Streams (serves V2)

- **HOST-F-57** The host must number the items of each stream from 1 and deliver them to the one consumer in order, in batches of at most 256 items or 1 MiB, at least one item. Traces: F-AGENT-5, J11.
  > 0.1.0, removed in A4 (S434 1.1): host streams go. In 0.2.0 a stream is the component model's `stream<T>`, read by its holder, with one item in flight between mods; a producer numbers its items when a consumer replays.
- **HOST-F-58** If a batch fails, then the host must deliver it once more with the same numbers, and must end the stream `consumer-failed` when the second delivery fails too. Traces: F-AGENT-5.
  > 0.1.0, removed in A4: a consumer that traps drops its end, and the producer's write returns `Dropped`.
- **HOST-F-59** When a consumer answers `defer` to a batch, the host must drop that call's writes, keep the batch, deliver nothing more on the stream until the consumer calls `resume`, and then deliver the same batch with the same numbers; a deferral must not count as a failure, and a stream deferred for 5 minutes without `resume` must end `consumer-failed`; and a stream that the producer side ends while a batch is deferred must deliver the held and queued items after `resume` before `ended`, while an end `gone`, a page connection's `lagging`, the consumer's own `cancel` or `consumer-failed` must drop them and end at once. Traces: F-AGENT-5.
  > 0.1.0, removed in A4: a consumer that is not ready does not read; that is the backpressure.
- **HOST-F-60** If a stream is full (256 items or 4 MiB in flight), then a `push` must fail `full`, and a stream that stays full for 10 s without its consumer deferring it must end `lagging`, both sides told. Traces: F-AGENT-5.
  > 0.1.0, removed in A4: an awaited write completes or returns `Dropped`; there is no in-flight limit and no lag clock.
- **HOST-F-61** The host must refuse a `push` that would pass 128 MiB of queued items for an origin client or 512 MiB for the host with `full`, and must end the streams of a page connection that holds more than 16 MiB `lagging`. Traces: F-AGENT-5.
  > 0.1.0, removed in A4 (S434 1.1, C9): the byte budgets go with no aggregate replacement; each pipe and page reader holds one item.
- **HOST-F-62** A page must be the consumer of a stream only through the host-owned connection id of its own bidirectional `/channel`; a message cannot name another connection. The host must keep one lossless queue for each connection and end its streams `gone` when it closes. Ordinary `/call` carries no connection id. Traces: F-AGENT-5, W8.
  > 0.2.0: the page adapter is implemented in S443 (A3); the legacy queue goes in A4. A page reads a future or stream of a call through a page handle of its own connection, one read at a time; closing the connection closes its handles, and the host signals cancellation to the work that served them (host 6.6 step 7).

### 2.2 Requests and timers (serves V2, V5)

- **HOST-F-63** The host must apply the requests of a call chain (a stream open, a timer, a start, a session function) and its stream pushes only after the chain's top-level call has succeeded and committed durably, and a call that fails or defers, together with every call nested in it, must send nothing to `claude`, push nothing, open no stream and leave no timer. Traces: F-AGENT-6.
  > 0.1.0, removed in A3 (timers) and A4 (requests): an outside effect happens when the call makes it. A timer must commit with the writes of the call that made it, also when a caller fails later; a call that fails drops its uncommitted writes and timers.
- **HOST-F-64** The host must keep timers for each mod in its state: ids of at most 128 bytes, at most 256 live, delays up to 30 days; a timer must survive a restart, one due during downtime must fire soon after start, and `after` with a live id must replace it. Traces: F-AGENT-6.
  > 0.2.0, implemented in S443 (A3): a timer is written in the transaction of the task that made it (HOST-F-63); `timer-sink.fired` is `async`.
- **HOST-F-73** The host must run an event delivery and a collect answer with the subscriber as origin client, never the emitter or the collector, and must check at apply and at each timer firing that the origin client is still installed and enabled with the identity it carried; removing a mod must leave no timer carrying it, so a later install with the same identity gains no authority from one. Traces: F-RUN-6, F-AGENT-7.

### 2.3 Callers and consents (serves V5)

- **HOST-F-65** The host must tell a mod the identity of its caller (`<publisher>/<slug>`, `local/<slug>`, `page`, `agent:<handle-name>`, or `host`), taken from the transport and never from a request field. Traces: F-AGENT-7.
- **HOST-F-68** The host must keep the consents of workspace, account `openai` and toolset per origin client with the grants, must tell the requester `consent-pending {what}` once while one waits, and must end the dependent streams and close the dependent handles when one is withdrawn. Traces: F-AGENT-9, F-INST-5.
  > 0.2.0: built in A4 (the id and the requirement stay). `consent-pending {what}` is sent once on the `progress` stream of a start, `accounts.send` or `agent-tools.open`, and a withdrawn consent ends the dependent work and closes the dependent resources (`session`, `toolset`) through the fences.
- **HOST-F-75** A toolset consent must cover only the functions its words named; a function the toolset gains later, a function of a mod that has since gained `Manage`, and a function of a different mod installed under a removed mod's local name must reach no agent until the participant consents again. Traces: F-AGENT-1, F-AGENT-4, F-AGENT-7.
- **HOST-F-79** Only a `mods:agent` mod must call `agent-access.ask`; its answer is a component stream of byte lists, and a `manage` lease must end when that stream ends or is dropped. Traces: F-AGENT-4.

### 2.4 HTTPS and accounts (serves V5)

- **HOST-F-69** The host must send a mod's HTTPS stream only to a host that the mod's `Http` grants name, never with a credential header of the mod, and without redirects; the account `openai` must go only to the two OpenAI endpoints, and the account `judge` only to the provider it was entered for, with `POST`, to its entered origin. Traces: F-AGENT-9, W9.
  > 0.2.0: built in A4. The host must send a request with `wasi:http@0.3` under the HTTPS, no-redirect, size, partial-read and early-stop checks, to exact named `Http` hosts or, under `HttpAny`, public addresses of any HTTPS host (6.8), and an account request only with `accounts.send`, which adds the credential itself; `https-stream` goes.
- **HOST-F-72** When the app reports that an account changed (a sign-out, a judge key removed), the host must end every live stream that used that account `gone`. Traces: F-AGENT-9.
  > 0.2.0: built in A4. The host must end every live `accounts.send` request and its response of that account at once, with `gone` as the cancellation error.

### 2.5 Agent tools (serves V3, V5)

- **HOST-F-70** The host must give an agent's handle only the tools of its toolsets, with the annotations `@parallel` and `@idempotent` of the tool mod, return one stream for a live job of the same handle and key, and refuse the management functions in a toolset unless the participant named them. Traces: F-AGENT-1, F-AGENT-4.

## 3. Scenarios

The fixture `relay` (TECHNICAL 13.1) is the consumer and producer, with the
test streams of TECHNICAL 19.9 (feature `test-streams`) as the producer of
host streams: a test source, a held consumer that takes nothing, a clock the
test moves, and the list of `items` calls per stream. Unless a scenario says
otherwise `relay` holds no grant beyond storage and its call of `latch`.

- **S48 Failed batch** (HOST-F-57, 58). Given a host stream from the test
  source to `relay` in mode `trap-once`. When the source pushes `"a"` and
  `"b"`, then the stream's deliveries are `[1,2]` failed, then `[1,2]` taken;
  `received` lists `["a","b"]` once. In mode `trap`, the deliveries are
  `[1,2]` failed twice and `relay`'s `ended` line is `<s> consumer-failed`.
- **S49 Defer** (HOST-F-59). Given `relay` in mode `defer`. When the source
  pushes `"a"`, the deliveries are `[1]` deferred, `received` is `[]` and the
  source is `paused`; the source pushes `"b"` and no delivery follows. When
  `relay`'s `mode("taken")` and `resume(s)` run, the next delivery is `[1,2]`
  taken, `received` is `["a","b"]`, and the stream is not ended. Two defers
  in a row do not end it. A stream left deferred for 5 minutes (the test
  clock advanced) ends `consumer-failed`.
- **S50 Full and lag** (HOST-F-60). Given a host stream to the held consumer
  (it never takes a batch and does not defer), the source's 257th push of 1
  byte gets `full`; when the test clock passes 10 s after that push, the
  source's `ended()` is `lagging`. With `relay` in mode `defer` as consumer,
  no `lagging` comes, whatever the clock (until the 5-minute backstop).
- **S51 Budgets** (HOST-F-61). Given 33 held streams of one origin client
  `o1`, the first 32 holding 4 MiB less 1 byte each, a push of 64 bytes to
  the 33rd gets `full` (the origin client's 128 MiB, not the stream's 4 MiB);
  given 4 origin clients each holding 128 MiB less 64 bytes, a push of 4 KiB
  for a fifth origin client gets `full` (the host's 512 MiB). A page connection
  that stops reading past 16 MiB ends, and each of its streams ends `lagging`.
- **S52 Page connection** (HOST-F-62). Given `relay` served with a page. When
  `/channel` opens, then its first message is `{"type":"connection","id":"<32 hex>"}`;
  a call of `api.open` on that socket, then `api.push(s, "x")`, gives the page
  `{"type":"stream","stream":"<s>","items":[{"seq":1,"body":"x"}]}`; an ordinary `/call`
  gets `not-yours` from `open`, and a supplied connection field is refused;
  when the channel closes, `relay`'s
  `ended` line for the stream is `gone`.
- **S53 Rollback** (HOST-F-63). When `api.after-then-fail("t", 10)` runs, then
  it fails with `trap`, the `timers` table has no `t`, and `fired` stays `[]`
  after 100 ms. When `relay-front`'s `after-then-fail("t", 10)` runs (its
  nested `relay.after` succeeds, then `relay-front` traps), the same holds;
  when its `push-then-fail(s, "x")` runs on a stream of `relay`, the consumer
  gets no item. In a harness, the same call records no request; `api.after`
  records `timers.after {"id":"t","delay-ms":10}`.
- **S54 Timers** (HOST-F-64). When `api.after("t", 50)` runs, `fired` is `["t"]`
  after 100 ms, once. `api.after("t", 5000)` then `api.after("t", 50)` fires
  once, at 50 ms. `api.after("t", 5000)` then `api.cancel-timer("t")` fires
  never. After `after("t", 5000)`, closing the host, waiting past the due time
  and opening it again, `fired` is `["t"]` soon after open.
- **S55 Timer limits** (HOST-F-64). The 257th live id fails `too-many`; an id
  of 129 bytes fails `bad-id`; a delay of 2 592 000 001 ms fails `bad-delay`
  and 2 592 000 000 ms succeeds.
- **S56 Identity** (HOST-F-65). `api.who` of `relay`, called by a page, reports
  the identity `page`; through `relay-front`'s `who`, published by K,
  `<K>/relay-front`; by a local `relay-front`, `local/relay-front`; by an agent of handle `h1`,
  `agent:h1`; in an item call of a host stream, `host` (the state key `who/<s>` of
  `relay`, read from `state/state.redb` after `drop(host)`). A `/call` body with a field `caller` is
  400 (S12 unchanged).
- **S58 Consent** (HOST-F-68). Given a launch with `"profile":"coder"` and a
  workspace new for the origin client, and a fake app that holds the answer,
  the fake app's `ConsentRequest` names the origin client, `via` the provider,
  the folder and `profile` `"coder"`; the stream's first item is
  `{"type":"consent-pending","what":"workspace:<via>:<folder>"}`, once, and
  `fake-claude` is not started; after `Granted`, `initialized` follows, a second
  start in the folder asks nothing and pushes no `consent-pending`, and
  `installed.json` holds `{"kind":"workspace","via":"<provider identity>","folder":"<folder>"}` for the
  origin client; after `withdraw_consent`, a live stream in the folder (also one with it
  in `extra-workspaces`) ends `gone` within 1 s, also mid-turn, and a stream in another
  folder goes on. `Refused`, a dropped answer or 600 s end the stream
  `consent-refused("workspace:<via>:<folder>")` and the next start asks again.
- **S59 Accounts** (HOST-F-69, 71, 72). A request with `account: "judge"` ends
  `no-account` without a key for the executing mod's exact identity or in a
  preview. A bound request by `GET`, to another origin, or to an origin not
  in `[http]` fails `destination`, as does an `account` of `"other"`. The
  scripted judge server (dev 18) counts no request in these cases. A URL
  `https://JUDGE.example:443/v` for the entered origin `https://judge.example`
  is sent, a redirect is not followed, and `account_changed(Judge)` ends a
  live judge stream `gone`. `judge_origin("https://Judge.Example:443/")` is
  `"https://judge.example"`, and with `/v1` or `?q` it fails `bad_request`. In
  a preview with `--fake-claude`, a `claude-code` start runs that program; with
  none it ends `no-binary`; `account: "openai"` ends `no-account`.
- **S60 Tools** (HOST-F-70). Two `agent-tools.call` of one handle with key
  `k1` while the job lives return one stream id; `describe` lists
  `parallel: true` for a tool whose WIT doc comment holds `@parallel`; the one
  item of a job's stream is `{"ok": <json>}` or `{"err": {"code", "message"}}`, and the
  tool's mod sees `caller.identity()` `agent:h<30 hex>`, not the handle; a
  handle of a toolset that names a `manage` function lists it only when the
  consent named it.
- **S61 Subscriber is its own origin** (HOST-F-73). Given `notes` holding a
  workspace consent for folder `F` and the account consent `openai`, and a
  mod `z` with `claude-code` granted, `Http` `api.openai.com` granted, and a
  granted subscription to an event of `notes` whose export calls
  `claude-code.start` with workspace `F` and `https-stream.start` with
  `account: "openai"`. When `notes` emits the event, then the fake app's
  `ConsentRequest`s name `origin` `z` (not `notes`), `fake-claude` is not
  started before `Granted`, and with `Refused` both streams end
  `consent-refused("workspace:<z identity>:F")` and `consent-refused("account:<z identity>:openai")`.
  The same holds when `notes` collects from `z` (9.4).
- **S62 Origin gone** (HOST-F-73). Given `z`, called by `notes`, that sets
  `timers.after("t", 50)` and opens a `claude-code` start in `notes`'s
  consented folder `F`. When the participant disables `notes`, then the
  start's stream ends `gone` and `fake-claude` is not running; when `t`
  fires, its start for `F` asks a consent with `origin` `z`. The firing
  reads `some(<z identity>)` from `timers.firing-origin()`. A nested call
  under the firing reads `none`. When `notes` is
  removed and a local mod is installed under the local name `notes` and given
  a consent for `F`, then `z`'s fired timer still asks with `origin` `z`.
- **S65 Toolset grows** (HOST-F-75). Given `notes` with a granted consent
  for toolset `t` = `["tool:api"]` while `api` has `a`, and a handle of `t`.
  When `tool` is updated so `api` also has `b`, then `describe` lists only
  `tool_api_a`, `call(.., "tool_api_b", ..)` fails `unknown-tool`, and
  `/mcp/agent` `tools/list` lists only `tool_api_a`; `installed.json` holds
  `{"kind":"toolset","toolset":"t","functions":["tool_api_a"]}`. A new
  `open(["t"])` asks with `functions` `["tool_api_a","tool_api_b"]`; after
  `Granted` both are listed.
- **S66 Origin gone, same identity** (HOST-F-73). Given a local mod `notes`
  (slug `notes`, identity `local/notes`) holding a workspace consent for
  folder `F`, and a local mod `z`, called by `notes`, that sets `timers.after("t",
  60000)` whose firing starts `claude-code` in `F`. When `notes` is removed,
  then the `timers` row of `z`'s `t` holds `"origin":"local/z"`
  (not `"local/notes"`). When another folder with slug `notes` is installed
  as a local mod (identity `local/notes`, local name `notes`) and given a
  consent for `F`, and `t` fires, then the fake app's `ConsentRequest` names
  `origin` `z`, and with `Refused` the start ends `consent-refused("workspace:local/z:F")`.
  The firing reads `some("local/z")` from `timers.firing-origin()`.
- **S68 Toolset name reused** (HOST-F-75). Given `notes` with a granted
  consent for toolset `t` = `["tool:api"]` storing `["tool_api_a"]`. When
  `tool` is removed and another mod (another slug, local name `tool`, export
  `api` with `a`) is installed, then `installed.json` holds
  `{"kind":"toolset","toolset":"t","functions":[]}`, a handle of `t` lists no
  tool in `describe`, `call(.., "tool_api_a", ..)` fails `unknown-tool`, and a
  new `open(["t"])` asks with `functions` `["tool_api_a"]`. Likewise, with the
  first `tool` installed, when the participant grants it `Manage` (no update), the stored list
  becomes `[]` and `tool_api_a` is `unknown-tool` until a new consent.
- **S69 A stream ends while deferred** (HOST-F-59; agentic-harness S32, R7;
  built by stage A2, no test covers it before: today only a producer's
  `close` delivers the items that are queued before `ended`). Given `relay` in
  mode `defer` and a host stream from the test source, with `"a"` held as
  deferred batch `[1]` and `"b"` queued behind it. When the producer ends the
  stream (its `close`, its `cancel`, or the source ending with an outcome such
  as `idle-timeout`; `cancelled` here is the producer's cancel), then `relay`
  gets no `ended` yet and no further `items`; when `relay`'s `mode("taken")`
  and `resume(s)` run, the deliveries are `[1,2]` taken, `received` is
  `["a","b"]`, and only then `relay`'s `ended` line is `<s> <outcome>`. When
  instead the consumer's own `cancel`, a disable of either side, a withdrawn
  consent or a closed page connection ends it (`gone`), or a page connection
  past its 16 MiB ends it (`lagging`, S51), the held items are
  dropped and `ended` comes at once (no item reaches a consumer after its
  consent is withdrawn, S58). A consumer that never calls `resume` gets its
  held items dropped and `ended` `consumer-failed` after the 5 minutes of S49
  (the test clock advanced), also when a producer end is pending; the items
  count against the budgets of S51 until delivered or dropped.
