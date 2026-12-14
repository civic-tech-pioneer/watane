# host edge: technical specification

How the edge capability of `host` works today: what reaches the host from outside the mods: the HTTP server, pages and their events, tools over MCP, the local API, the confirmation the app answers, and the program `watane`. It realises the requirements of
[FUNCTIONAL.md](FUNCTIONAL.md). Its sections keep their numbers in `host` (8, 9.3, 10, 11, 12), so a `TECHNICAL n.m`
citation anywhere in `host` resolves without naming this file; [the index](../TECHNICAL.md) maps each
number to its capability.

## 8. Server and pages

Realises: HOST-F-11, HOST-F-12, HOST-F-13, HOST-F-16

### 8.1 Binding and routing

`serve(port, extra_api)` binds `127.0.0.1:<port>` and `[::1]:<port>`, and
serves both with one router (macOS resolves `<x>.localhost` to `::1`
first), and no other address. Port 0: `[::1]` takes the port that
`127.0.0.1:0` got; on a clash, try again, at most 8 times. A failed bind is
`port_in_use`, with one exception: when `[::1]` fails because the machine has
no `::1` (`AddrNotAvailable`, or the OS error `EAFNOSUPPORT`: a kernel
without IPv6, as in a Linux container), `serve` serves `127.0.0.1:<port>`
alone and prints one line on stderr, `watane: no IPv6 loopback (::1); serving
127.0.0.1 only`. Every other `[::1]` failure stays `port_in_use`, and the
`Ready` line does not change. The choice is made once, at bind time: if a
privileged change adds `::1` later, the running host does not bind it
(section 14, not protected). Then it writes `run.json`. A second `serve` is
`already_serving`.

Every request must have exactly one `Host` header. Repeated headers get
421, `text/plain; charset=utf-8`, "unknown host". The value is matched
byte for byte, with no case folding or normalization:

| Host header | Service |
|---|---|
| `localhost:<port>`, `127.0.0.1:<port>`, `[::1]:<port>` | API host: `/api/...` (section 11), `/mcp/...` (section 10) |
| `<label>.localhost:<port>` with `<label>` a valid local name | the mod origin of `<label>` |
| anything else, or a missing header | 421, `text/plain; charset=utf-8`, "unknown host" |

The exact host check stops DNS rebinding: a page of another site that
resolves its name to 127.0.0.1 sends its own name in `Host`.

No response carries an `Access-Control-Allow-Origin` header. Preflight
requests receive no `Access-Control-Allow-*` headers.

On the API host, a request with an `Origin` header gets 403 `forbidden`.
Any other path outside `/api/` and `/mcp/`, and any unknown path under
`/api/`, gets 404 `not_found` ("unknown API route").
A transport refusal (a wrong `Origin`, method, route, type or size) answers
`{"error":{"code":"forbidden"|"not_found"|"bad_request","message":"..."}}`
with its status, before any handler runs.
A built-in route refuses a declared length above its limit before reading any
body bytes. A 413 refusal sends the response and closes the connection without
waiting for unread body bytes. A client that is still writing may
see a reset before it reads the 413; the status is enough for the client to
know that the body was too large, and no unread byte is ever read as a
request (S91 adversary: a request hidden in the overflow is not served).
On an uninstalled mod origin, every path answers 404 `text/plain; charset=utf-8`.
A disabled mod answers 409 `disabled` on a valid `/call`; its pages and
events answer 404. A missing page file of an installed mod answers 404 on any
method.

`extra_api` is merged into the API host's router. Its routes must be under
`/api/` and must not use the paths of section 11 (axum panics on an
overlap, at `serve`). They get the host check and the `Origin` refusal.
The 64 KiB body limit applies only to the routes of section 11; an
`extra_api` route sets its own `DefaultBodyLimit` (app's publish takes a
package of up to 64 MiB). A mod origin never reaches them.
An `extra_api` route keeps axum's own refusal when its limit is passed,
with no early 413 and no added `Connection: close`.
HTTP/2 without TLS (h2c) is accepted by `axum::serve`. The host check reads
only the `Host` header, never `:authority`, so an h2c request without a
usable `Host` header (one that sends `:authority` alone) is answered 421.
An h2c request that also sends a `Host` header gets the same routing checks
as HTTP/1.1. Reading `:authority` is a later spec call.

### 8.2 `POST /call`

| Check | Failure |
|---|---|
| method is `POST` | 405, `Allow: POST` |
| `Origin` is exactly `http://<local>.localhost:<port>` | 403 `forbidden` |
| `Content-Type` is `application/json` (parameters allowed) | 415 `bad_request` |
| body at most 1 MiB | 413 `bad_request` |
| body is `{"fn": "<interface>.<function>", "args": <object, array or null>}`; no other field | 400 `bad_request` |

A missing `Origin` gets the message "the Origin header is missing; it must
be http://<local>.localhost:<port>". A wrong, malformed, empty or repeated
`Origin` keeps "Origin must match the mod origin". Both use 403 `forbidden`.

A body-size refusal closes the HTTP/1 connection, so an unread body
cannot affect a later request on that connection.

An ordinary `/call` has no page connection in its chain, even if its body
names one. The host rejects that field. A call that needs a page connection
uses the bidirectional `/channel` of 8.4; the host takes its connection id
from that channel, never from a message field. A call on one channel cannot
carry another channel's id. A call sent before a channel is ready can use
ordinary `/call` and gets no connection id.

The call runs as `Caller::Page` on a 16 MiB thread. Success: 200
`{"value": <json>}`. Failure: the status of section 2.2 and
`{"error": <CallError JSON>}`.

### 8.3 Page files and headers

`GET` and `HEAD` of any other path serve a file of `generations/<active-id>/mods/<local>/ui/`:
- Percent-decode the path (it must be UTF-8). `/` is `index.html`.
- Refuse (404) a path with an empty segment other than the leading `/`, a
  segment that starts with `.`, a `\` or a NUL byte, or a path whose
  canonical form is outside the canonical `ui/`.
- `/watane.js`, `/call`, `/channel` and `/events` are the host's, also when `ui/` has
  such a file.

Content types: `.html` `text/html; charset=utf-8`; `.js` `.mjs`
`text/javascript; charset=utf-8`; `.css` `text/css; charset=utf-8`; `.json`
`.map` `application/json`; `.wasm` `application/wasm`; `.svg`
`image/svg+xml`; `.png` `image/png`; `.jpg` `.jpeg` `image/jpeg`; `.gif`
`image/gif`; `.webp` `image/webp`; `.ico` `image/x-icon`; `.woff2`
`font/woff2`; `.woff` `font/woff`; `.txt` `.md` `text/plain; charset=utf-8`;
others `application/octet-stream`. A 404 has `text/plain; charset=utf-8`.
A missing or refused file path returns 404 for every method. An existing
file, including `/watane.js`, returns 405 with `Allow: GET, HEAD` for
methods other than GET and HEAD.

Every response of a mod origin carries these headers:

```text
Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; media-src 'self' blob:; connect-src 'self' ws://<local>.localhost:<port>; worker-src 'self'; manifest-src 'self'; form-action 'self'; base-uri 'none'; frame-src 'none'; frame-ancestors 'none'; object-src 'none'
X-Content-Type-Options: nosniff
Referrer-Policy: no-referrer
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Resource-Policy: same-origin
Cache-Control: no-store
```

The policy allows no inline script and no network outside the origin. Its
WebSocket source names exactly the page's own mod origin and port. A
page runs as a top-level view, never in a frame.

### 8.4 Page channel and `GET /events`

`GET /channel` upgrades to a WebSocket only from the exact mod origin. The
host opens one page connection for that socket, chooses its 128-bit random
id, and sends `{"type":"connection","id":"<32 hex>"}` first. It accepts
call messages `{"id":"<page sequence>","fn":"<interface>.<function>",
"args":<object, array or null>}` and replies on the same socket with
`{"id":"<page sequence>","value":<json>}` or `{"id":"<page sequence>",
"error":<CallError JSON>}`. The `id` correlates a reply only; it carries
no authority. A call's chain carries only this socket's host-owned
connection id. Closing the socket ends its page connection and its streams;
a reconnect gets a new id. The event messages below are sent as JSON text
frames on this same socket. `watane.call` and `watane.on` keep their public
signatures. Incoming messages are limited to 1 MiB and 32 calls in flight
per channel; more in-flight calls receive `full`.
For a malformed call with a readable string `id` (including unknown fields,
invalid `args`, or an overlong `id`), the host replies with that `id` and
`bad_request`. If no string `id` can be read, it closes the channel so
pending `watane.call` promises reject. Ping, Pong and binary frames are ignored;
a binary frame is not a page call and receives no reply.

The legacy `GET /events` is read-only and cannot confer a connection id on
any call. It remains available for event consumers that do not need a page
connection. The bus announces a legacy connection id to track and close its
subscriber. Its SSE framing is:

- If an `Origin` header is present and is not the exact mod origin: 403.
  A same-origin `EventSource` sends none (section 14, not protected).
- Response: `Content-Type: text/event-stream`, the headers of 8.3. Each
  message is `data: <json>\n\n`. Every 15 s without a message, the server
  sends `: ping\n\n`.
- Messages: `{"type":"changed"}`, `{"type":"reload"}`, from step 10
  `{"type":"catalog"}` to the pages of a manager (6.10), and
  `{"type":"event","from":"<emitter local>","interface":"<full outlet name>","function":"<name>","args":{...}}`
  with `args` by parameter name in the encoding of 6.9. A page gets only
  events emitted by its own mod, never events received from another mod.
- Step 11: the first message of each connection is
  `{"type":"connection","id":"<128 random bits as 32 hex chars>"}`, the id
  that the host binds to that transport. An `/events` id cannot become a
  caller's connection id. A stream whose consumer is the
  connection delivers `{"type":"stream","stream":"<id>","items":[{"seq":<n>,"body":"<text>"}]}`
  (the item bytes as a string, invalid UTF-8 as U+FFFD) and, at its end,
  `{"type":"stream-end","stream":"<id>","outcome":<outcome in the encoding of 6.9>}`.
  These come through the connection's own lossless queue (9.3), never the bus.
- A receiver that lags on the bus (section 9.3) gets one
  `{"type":"changed"}` in place of the lost messages.
- The stream ends when the mod is disabled or removed, or the server stops;
  its streams then end `gone` (19.2). The same holds for one connection: when
  it closes, the streams whose consumer it is end `gone` (19.2, Ends), and
  they are not carried over to a later connection; a page that opens a new
  connection opens its streams again (8.5, Connection replaced).

### 8.5 `watane.js`

Served at `/watane.js` on each mod origin, `text/javascript; charset=utf-8`.
A page loads it with `<script src="/watane.js"></script>`. Exact source:

```js
// watane.js: the page side of a watane mod. It reaches only its own mod.
(() => {
  const handlers = new Set();
  const pending = new Map();
  let socket = null;
  let opening = null;
  let connection = null;
  let sequence = 0;
  let retry = null;
  class WataneError extends Error {
    constructor(code, message, limit) {
      super(message);
      this.name = 'WataneError';
      this.code = code;
      this.limit = limit;
    }
  }
  const disconnected = () => new WataneError('connection', 'The page connection closed');
  const dispatch = (message) => {
    if (message.type === 'connection') {
      const previous = connection;
      connection = message.id;
      if (previous === null) return;
      message = { type: 'connection', id: message.id, previous };
    }
    if (message.type === 'reload') { location.reload(); return; }
    for (const handler of handlers) {
      try { handler(message); } catch (error) { console.error(error); }
    }
  };
  const open = () => {
    if (socket && socket.readyState === WebSocket.OPEN) return Promise.resolve(socket);
    if (opening) return opening;
    if (retry !== null) { clearTimeout(retry); retry = null; }
    const url = new URL('/channel', location.href);
    url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:';
    let channel;
    try { channel = new WebSocket(url); } catch (error) { return Promise.reject(error); }
    socket = channel;
    opening = new Promise((resolve, reject) => {
      channel.onopen = () => {
        opening = null;
        dispatch({ type: 'changed' });
        resolve(channel);
      };
      channel.onerror = () => {
        if (opening) { opening = null; reject(disconnected()); }
        channel.close();
      };
      channel.onclose = () => {
        if (opening) { opening = null; reject(disconnected()); }
        if (socket === channel) socket = null;
        for (const [id, call] of pending) {
          if (call.channel === channel) { pending.delete(id); call.reject(disconnected()); }
        }
        if (handlers.size && retry === null) {
          retry = setTimeout(() => { retry = null; open().catch(() => {}); }, 1000);
        }
      };
      channel.onmessage = (event) => {
        let message;
        try { message = JSON.parse(event.data); } catch (error) { console.error(error); return; }
        if (message && Object.hasOwn(message, 'id') &&
            (Object.hasOwn(message, 'value') || Object.hasOwn(message, 'error'))) {
          const call = pending.get(String(message.id));
          if (!call || call.channel !== channel) return;
          pending.delete(String(message.id));
          if (Object.hasOwn(message, 'value')) call.resolve(message.value);
          else {
            const error = message.error || { code: 'internal', message: 'Call failed' };
            call.reject(new WataneError(error.code, error.message, error.limit));
          }
        } else dispatch(message);
      };
    });
    return opening;
  };
  const ordinaryCall = async (fn, args) => {
    const response = await fetch('/call', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ fn, args }),
    });
    const body = await response.json().catch(() => null);
    if (response.ok && body && Object.hasOwn(body, 'value')) return body.value;
    const error = (body && body.error) || { code: 'internal', message: 'HTTP ' + response.status };
    throw new WataneError(error.code, error.message, error.limit);
  };
  window.watane = Object.freeze({
    WataneError,
    async call(fn, args) {
      const values = args ?? null;
      let channel;
      try { channel = await open(); } catch (_) { return ordinaryCall(fn, values); }
      const id = String(++sequence);
      return new Promise((resolve, reject) => {
        pending.set(id, { channel, resolve, reject });
        try { channel.send(JSON.stringify({ id, fn, args: values })); }
        catch (_) { pending.delete(id); reject(disconnected()); }
      });
    },
    on(handler) {
      handlers.add(handler);
      open().catch(() => {});
      return () => handlers.delete(handler);
    },
  });
})();
```

The channel opens on the first `watane.on` or `watane.call`. The host binds
the id to that channel; JavaScript sends no connection id. A call that falls
back to ordinary `/call` has none.

**Connection replaced** (stage A2, S99). A WebSocket reconnect opens a
new `/channel` connection (8.4) with a new id, and the streams of the old
connection ended `gone` when it closed. The first `connection` message of a
page stays private, as above. A later one also goes to every `watane.on`
handler, after `connection` is set, as `{"type":"connection","id":"<new
id>","previous":"<old id>"}`, so a call made in the handler already carries
the new id, and a page that sees it opens its streams again. `tests/it/program/pages.rs`
compares the block with `src/watane.js`, and `tests/it/program/connection.rs`
runs the source under `node` (when it is installed) with a stand-in
`WebSocket`.

## 9.3 Page bus

Realises: HOST-F-13

One `tokio::sync::broadcast` channel per host, capacity 1024, of
`(LocalName, Arc<str>)` messages. Each `/events` stream subscribes and
filters by its local name.

Step 11: stream items for a page do not use the bus, which loses messages
for a lagging receiver. Each `/events` connection has its own lossless
queue (19.2), written to the same response in order with the bus messages;
a batch counts as taken when its write completes. The queue holds at most
16 MiB of items; past it the connection's streams end `lagging` and the
connection ends. A closed connection ends its streams `gone`.

> 0.1.0, removed in A4 (S434 1.1): the page queue and its 16 MiB limit go. 0.2.0: the page adapter (6.6 step 9) serves futures and streams one read at a time; a closed connection closes its page handles (6.6 step 7). The bus of this section stays.

## 10. Tools and MCP

Realises: HOST-F-14, HOST-F-15, HOST-F-16, HOST-F-17, HOST-F-18

### 10.1 Toolsets

`toolsets.json` maps a toolset name to entries. An entry is
`<local>:<interface>` (every function of that own-package export) or
`<local>:<interface>.<function>`. `set_toolset` checks the grammar only
(`bad_toolset_entry`). The name `preview` is reserved: `set_toolset("preview")`
is `bad_name` in every home. In a preview it is the implicit toolset of
every function of every enabled mod.

At each request, the host resolves the toolset against the current
registry: entries that name no installed, enabled mod or function give no
tool; tools are deduplicated by name and sorted by name.

Tool name: `<local>_<interface>_<function>`, with the short interface name.
A name longer than 64 bytes gives no tool. Step 11: a tool mod may mark a
function `@parallel` or `@idempotent` (19.5); `agent-tools.describe` carries
both. The name `agent` is reserved as `preview` is (`bad_name` at
`set_toolset`): `/mcp/agent` is the route of handle tokens (19.5). A home whose
`toolsets.json` already holds a toolset `agent` (saved before S103) still opens
and keeps it: it is listed and can be removed, but no token reaches it, since
`/mcp/agent` takes handle tokens only (`issue_token` fails `no_toolset`, 10.2), and no
handle can open it (`agent-tools.open` fails `not-granted`; review r1 of S103, F1.3). Description: the WIT doc comment
of the function (`Resolve::push_dir` on `generations/<active-id>/mods/<local>/wit/`, then
`Function::docs.contents`; both exist in wit-parser 0.254), else its
signature `<function>: func(<p>: <type>, ...) -> <type>`. Input schema:
`{"type":"object","properties":{<param>: <schema>},"required":[non-option
params],"additionalProperties":false}`.

### 10.2 Tokens

`issue_token(toolset, handle)`: 32 bytes from `getrandom::fill`, encoded
base64url without padding, with the prefix `wt_` (46 chars). The host
keeps only `blake3(token)` in memory, mapped to (toolset, handle).
`TokenId` is the hex of the first 8 bytes of that hash. A token lives until
`end_token` or until the host stops; tokens are never written to disk. In a
participant home, only the app issues toolset tokens, in its process (W6);
the host also issues a token for each handle that `agent-tools.open` opens,
when it opens; `/mcp/agent` answers it 401 until the toolset consents are held (19.5, 19.7;
W6 as changed in spec §7). `issue_token` for the name `agent` fails `no_toolset`, also when
a legacy toolset of that name is held (10.1): the only tokens bound to `agent` are handle tokens. In a
preview, the program `watane` issues one token for `preview` with handle
`preview` at start.

### 10.3 Protocol

MCP over the Streamable HTTP transport, stateless, with JSON responses
only (no SSE stream, no `Mcp-Session-Id`).

| Check on `/mcp/<toolset>` | Failure |
|---|---|
| `Origin` header absent | 403 |
| method `POST` | 405, `Allow: POST` (also for `GET` and `DELETE`) |
| `Authorization: Bearer <token>` names a live token | 401, `WWW-Authenticate: Bearer` |
| the token's toolset equals `<toolset>` (a handle token, 19.5, is accepted only on `/mcp/agent` and lists the union of the handle's toolsets) | 403 |
| `Content-Type: application/json`, body at most 1 MiB | 415 / 413 |
| body is one JSON-RPC 2.0 object (no batch) | 200 with error `-32600` |

A notification (no `id`) gets 202 with no body. A request gets 200 with one
JSON-RPC response:

| Method | Result |
|---|---|
| `initialize` | `{"protocolVersion": v, "capabilities": {"tools": {"listChanged": false}}, "serverInfo": {"name": "watane", "version": "<crate version>"}}`; `v` is the client's version if it is one of `2025-11-25`, `2025-06-18`, `2025-03-26`, `2024-11-05`, else `2025-06-18` |
| `ping` | `{}` |
| `tools/list` | `{"tools": [{"name", "description", "inputSchema"}]}`, all in one page |
| `tools/call` | below |
| other | error `-32601` |

`tools/call` with `{"name", "arguments"}`: a name not in the toolset is
error `-32602` "unknown tool <name>". Past the calls-in-flight bound below, the
`CallError` `limit` with name `tool_calls`. Else a top-level call with
`Caller::Agent(<token's handle>)` (missing `arguments` is `{}`). Result
`{"content": [{"type": "text", "text": T}], "isError": E}`:
- a `CallError`: `T` = `<code>: <message>`, `E` = true;
- a function that returns `result<A, B>`: `ok` gives the text of `A`,
  `err` gives the text of `B` with `E` = true;
- the text of a JSON string is the string; of any other value its compact
  JSON; of `null` the empty string.

**Tool calls in flight** (`tool_calls`, 6.2). At most 32 `tools/call` requests are in
flight per token, beside the 32 calls in flight per `/channel` connection (8.4); one more
gets the `CallError` result above with code `limit`, name `tool_calls`, and runs nothing.
In 0.2.0 a `toolset.call` past 32 in flight on one `toolset` resource is refused the same
way, under 6.7 rule 1 where a host-owned import is refused. Tool calls are not charged to the `inbound` allowance (6.2).

> 0.2.0: built in A4; until then the code has no `tool_calls` limit.

## 11. Local API

Realises: HOST-F-16, HOST-F-38

On the API host only. Every request: no `Origin` header (403), body at most
64 KiB (these routes only, 8.1), JSON in and out, `Cache-Control: no-store`. Errors:
`{"error": <HostError JSON>}` with the status of section 2.2.

| Method, path | Request | Response 200 |
|---|---|---|
| `GET /api/status` | none | `{"watane":1,"mode":"home"\|"preview","home":"<abs>","port":47341,"app":true}` |
| `GET /api/mods` | none | `{"mods":[InstalledMod, ...]}` |
| `POST /api/plan` | `{"folders":["<abs dir>", ...]}` | the `Plan` JSON (2.4); staging is removed after the answer |
| `POST /api/install` | `{"folders":["<abs dir>", ...]}` | `{"installed":[InstalledMod, ...]}` |

`app` is true when the host has a `Confirm`. A relative folder path is
`bad_request`. `/api/install` runs plan and install under the install mutex
with `Requester::LocalApi`; it waits for the confirmation (at most 600 s).
In a preview, a successful install leaves every mod of `folders` enabled, its
state kept (4.3, Preview install).
Released packages do not come over the local API: the app hands them to
`Host::plan` in process. Destructive operations and tokens have no route
(Q7).

## 12. Confirmation and the program `watane`

Realises: HOST-F-4, HOST-F-17, HOST-F-25, HOST-F-26, HOST-F-51, HOST-F-52

### 12.1 Confirmation

```rust
pub trait Confirm: Send + Sync + 'static {
    fn install(&self, request: InstallRequest) -> Pin<Box<dyn Future<Output = Answer> + Send>>;
    /// App returns true only for its pending main-window initial import after dist verification; default false.
    fn initial_configuration(&self, digest: [u8; 32]) -> bool { false }
    /// Step 10 (6.10): a request of a manager. The app decides it in the consent view and acts.
    /// Default: `Failed("this app takes no requests of mods")`.
    fn manage(&self, request: ManageRequest) -> Pin<Box<dyn Future<Output = ManageOutcome> + Send>> { .. }
    /// Step 10 (6.10): a manager reduces authority or opens a page; called before the host acts. Must not block.
    /// Default: nothing.
    fn reduced(&self, by: &LocalName, reduction: &Reduction) {}
    /// After an install has written the catalog, before `Host::install` returns; every requester
    /// (`App`, `LocalApi`, `Mod`) and every home. Must not block. Default: nothing. (W37: the app
    /// makes a `main = true` mod main however it was installed, app 5.4.)
    fn installed(&self, report: &Installed) {}
    /// Step 11 (19.4, 19.7): `accounts` hands over the in-process account source; `consent` asks
    /// the participant one of the three agent consents; the host may drop the future (the request
    /// ended first). Defaults: no accounts, `Refused`.
    fn accounts(&self) -> Option<Arc<dyn AccountSource>> { None }
    fn consent(&self, request: ConsentRequest) -> Pin<Box<dyn Future<Output = ConsentAnswer> + Send>> { .. }
}
/// Debug, Clone, PartialEq. `new`: the local names of the plan entries that were `New`, in install
/// order; `updated`: those that were `Update`. `Unchanged` entries are in neither.
pub struct Installed { pub requester: Requester, pub new: Vec<LocalName>, pub updated: Vec<LocalName> }
pub struct InstallRequest { pub entries: Vec<PlanEntry>, pub requester: Requester, pub digest: [u8; 32] }
pub enum Requester { App, LocalApi, Mod(LocalName) /* step 10: the manager that asked (6.10) */ }
pub enum Answer {
    /// Install; leave these grants ungranted (by plan entry local name).
    Approve { digest: [u8; 32], withhold: Vec<(LocalName, Grant)> },
    Deny,
}

// Step 10 (6.10). Debug, Clone, PartialEq.
pub struct ManageRequest { pub id: RequestId, pub by: LocalName, pub ask: Ask }
pub struct RequestId(String);   // 32 lowercase hex; Display, as_str()
pub enum Ask {
    Install { release: ReleaseRef, link: Option<String> },
    Update(LocalName),
    Enable(LocalName),
    Grant { local: LocalName, grant: Grant },
    Remove { local: LocalName, delete_data: bool },
}
pub enum ManageOutcome { Approved, Denied, Failed(String) }
pub enum Reduction { Disable(LocalName), Withdraw { local: LocalName, grant: Grant }, ClosePage(LocalName), OpenPage(LocalName) }   // OpenPage: S82, Q31
```

The default bodies keep an earlier `Confirm` compiling; a host whose app
uses them refuses nothing it did before and answers every request
`failed`.

`installed` (W37) is called exactly once per `Host::install` that wrote
the catalog (10 of 4.2 done), after the registry swap and before the
call returns, with the same `Requester`. It is not called on `refused`, on
any error, or for a plan whose entries are all `Unchanged`. It is how the
app learns of an install over `POST /api/install` (11), whose answer it
does not see; the host gives no other meaning to it.

`install_initial_configuration` uses the initial path only while the durable catalog revision in 3.3 is 0: no install, import or legacy migration has ever committed. An empty catalog after remove-all is continuing. The method asks the attached `Confirm::initial_configuration(plan.initial_digest(&withhold))`
to answer true for the app's pending main-window import after dist verified
the signature, identity, exact pins and approved grant subset. `initial_digest` covers `Plan::digest()` and the sorted `withhold` set as specified in 4.2. This one-shot answer is consumed
before commit; the host checks only what its plan exposes: every entry is `New` from a verified `Source::Release`, every withheld pair names a grant of that entry, and the digest still matches. The app compares the plan with the signed pins and bindings (app 9.4.1). A nonzero revision or a false one-shot answer falls back to `Confirm::install` with `Requester::App` on the whole plan, exactly as `install_existing_configuration` does. A public caller cannot construct a bypass token. It grants exactly the signed approved grants and reports `Installed.requester = Requester::App`. It skips `Confirm::install` only for those exact entries; a replacement chosen in the app sends the entire plan through ordinary `Confirm::install`. A direct
`install` by `Requester::App`, `LocalApi` or `Mod` never consults a saved
configuration for consent, even when its plan happens to match. Every import into a continuing home uses `install_existing_configuration`,
which always calls `Confirm::install` with `Requester::App` and the complete
plan, even if every entry is unchanged. The view shows existing mods absent
from the file as differences; import never removes them implicitly. It
also shows withheld grants. There is no sequence floor.

`Plan::needs_confirmation()` is true in a participant home when an entry
is `New`, or is an `Update` with a non-empty `new_grants` (4.2 step 6 uses `same_consent`, so a scope-only change is new), or (step 5) has
binds that differ from the installed ones (4.5). Step 10: `install` with
`Requester::Mod(_)` asks the app for every plan that has an entry other
than `Unchanged`, whatever `needs_confirmation` says (6.10). Then:

| Home | Behaviour |
|---|---|
| preview | never asks; withholds nothing (W5) |
| participant home, no app | `refused` ("no app is attached to confirm the install") |
| participant home, app | calls `install` once with every plan entry, including unchanged supplied providers; `Deny` or no answer in 600 s is `refused` |

A withheld grant in an ordinary `Answer::Approve` that the entry does not declare is ignored. The initial-configuration path instead refuses an undeclared withheld pair before applying any entry. The host asks
nothing for a plan that needs no confirmation.

### 12.2 The program

```text
watane [--home <dir>] [--port <n>]
watane --preview <dir> [--port <n>] [--install <folder>]... [--fake-claude <path>] [--followed-keys <file>] [--followed-read <file>] [--env-fixture <file>]
    [--fake-profile-manager-answer allow|deny] [--fake-profile-access-answer allow|deny]
    [--fake-profile-change-answer allow|deny]
    [--scripted-openai <program> [--openai-script <file>]]
watane --version
```

The second line of preview options is available in Unix development builds
with debug assertions (19.9).

- `--home`: a participant home with no app (`Mode::Home { app: None }`):
  it runs and serves the installed mods; every install that needs a
  confirmation is refused. Default dir `default_home()`, default port
  `DEFAULT_PORT` (47341).
- `--preview`: a preview home; default port 0. Each `--install` folder
  joins one plan, installed before the ready line. Then the host issues the
  preview token. Step 11: `--fake-claude` calls `Host::set_fake_claude`
  before the ready line (19.9); it is a `usage` error without `--preview`.
  Development previews also accept `--fake-profile-*-answer` for manager, access
  and change (19.9), plus `--scripted-openai` and `--openai-script`
  (19.9).
- `--version` prints `watane <crate version>` and exits 0. A bad argument
  prints an error line with code `usage` and exits 2.

After it listens, the program prints exactly one line on stdout and then
writes only to stderr:

```json
{"watane":1,"mode":"preview","home":"/abs/dir","port":53122,"api":"http://localhost:53122/api/","mcp":"http://localhost:53122/mcp/preview","token":"wt_...","mods":[{"local":"counter","page":"http://counter.localhost:53122/"}]}
```

In a participant home, `mcp` and `token` are `null`. `page` is `null` for a
mod without a page. A scripted judge preview also gives its `judge_origin`
(19.9). A failure before the ready line prints
`{"watane":1,"error":<HostError JSON>}` and exits 1. `watane_host::Ready`
(Serialize, Deserialize) is the ready line for `dev`. It omits `judge_origin`
when absent and reads older lines without that field.

SIGINT or SIGTERM: stop accepting, let running requests end for up to 5 s
(routers 4 s, then connections and blocking work until 5 s in all), remove
`run.json`, exit 0. Log lines on stderr start with `watane: `.

## Not designed yet

Nothing beyond the entries of the sections above.
