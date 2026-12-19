# host agent: technical specification

How the agent capability of `host` works today: the agent layer apart from Claude Code: streams, requests and timers, callers and consents, HTTPS and accounts, agent tools. It realises the requirements of
[FUNCTIONAL.md](FUNCTIONAL.md). Its sections keep their numbers in `host` (19), so a `TECHNICAL n.m`
citation anywhere in `host` resolves without naming this file; [the index](../TECHNICAL.md) maps each
number to its capability.

## 19. The agent layer

Realises: HOST-F-57, HOST-F-58, HOST-F-59, HOST-F-60, HOST-F-61, HOST-F-62, HOST-F-63, HOST-F-64, HOST-F-65, HOST-F-68, HOST-F-69, HOST-F-70, HOST-F-72, HOST-F-73, HOST-F-75, HOST-F-79

W38 (spec §7): a layer of mods runs on the host. The kernel `mods:agent` and
the two providers `mods:claude-code` live in the repository agentic-harness,
not here. The host gives them the interfaces below; pkg 5.1 gives the two
grants, app 19 the accounts and consents, dev 18 the fakes. Rules are ported
from agentic-harness `design/TECHNICAL.md` and cited "(agentic-harness
TECHNICAL n)". The human's answers there are cited `(N<n>)`. Where the request rule of 19.6
parts from the source's, it is because the host commits each invoke on its own.

**The agent surface** (C3 to C5, C9) uses the
component model's own forms. Sessions and
toolsets are host resources, with the owner checks of today (19.1). A granted
host is reached with `wasi:http@0.3`, an account with `accounts.send` (19.4).
Outside effects happen when a call makes them, as in any program. The
consents, the origin client rules, the grants and the claude launcher limits
(19.3, 19.5, 19.7) stay. What the spec says here is the target; each marker
says which part builds it.

**Terms.** A component-model stream has one producer and one consumer.
The *origin client* is the mod whose authority a chain carries: for a page
call, the mod of the page; for an agent call (a `toolset.call` of 19.5, or a `tools/call` on `/mcp/agent`), the toolset's origin client with the install generation it had when the toolset opened, never the tool's mod,
and only for work that ends with the call (19.5, Borrowed authority); for a timer call, the origin client of the
call that set the timer; for an event delivery (9.2), and
for a collect answer (9.4) and every call nested in it, the subscriber
itself, never the emitter or the collector: the participant, not the
emitter, chooses the subscribers (F-RUN-6), so authority does not travel
along a subscription (HOST-S-61). The host carries it with the chain, by the
mod's identity (pkg 4.1), not its local name. A *request* is a function with
an outside effect (19.6).

**The origin client must still be there.** At apply (19.6), and at each
firing of a timer, the host checks that the origin client is installed and
enabled with the identity it carried and the install generation it had (19.6,
At apply); a timer row stores the identity only (7), and its firing checks that. Else a request ends its stream `gone`,
and a timer fires with its own mod as origin client. The host checks when a
call starts, after the mod's call lock is taken, not before the wait: a call of
the host's own (a timer firing) whose origin
client is gone runs with the called mod's own identity as origin client. An
identity alone does
not tell two installs apart (a local mod's is `local/<slug>`), so `remove`
rewrites the timers that carry the removed mod to their own mod (4.4), and a
later install with the same identity finds no timer that carries it. Each
request records the origin client of the call that made it, at that call:
inside a collect (9.4) that is the subscriber, and the collector's own later
requests keep the collector's origin client. Disabling or removing a
mod ends every stream and closes every handle whose origin client it is
(`gone`), whoever the producer and consumer are (HOST-S-62).

### 19.1 Interfaces

The host interfaces are `watane:host/<name>@0.2.0` in `wit/v0.2.0/host.wit`.
The WIT of the agent interfaces and the async `identity-sign.sign` are at the end of this section; the async `timer-sink.fired`, `state.commit` and explicit refusal errors are in 6.4, 6.7 and 7.

**Provider reader streams.** The additive `watane:host/reader-stream@0.2.0`
interface has no grant. Its WIT in `host/wit/v0.2.0/host.wit` is:

```wit
interface reader-stream {
  use refusal.{code};
  variant error { bad-key, unknown, not-page, too-large, timed-out,
                  reader-gone, replaced, refused(code) }
  enum end { reader-gone, replaced }
  record attachment { reader: u64, body: stream<list<u8>> }
  open: func(key: string) -> result<_, error>;
  attach: func(key: string) -> result<attachment, error>;
  write: async func(key: string, reader: u64, bytes: list<u8>, timeout-ms: u32) -> result<_, error>;
  reader-ended: async func(key: string, reader: u64) -> result<end, error>;
  close: func(key: string) -> result<_, error>;
}
```

A key is 1 to 128 ASCII bytes from letters, digits, `.`, `_`, `/` and `-`.
`open` is idempotent and each installed mod may have 32 channels; a 33rd
returns `too-large`. The host scopes a key to the executing mod, not an
identity in a call argument. `attach` requires that mod's live authenticated
page connection. Each attach takes the next generation for that owner;
closing or reopening a channel does not reset its count. A second attach
ends the first with `replaced`. The page adapter marks a reader present only
after it accepts the returned `attachment` (6.6 step 9).

A write item is at most 64 KiB. Each reader holds at most one queued item
and one waiting writer; any further write waiting for room returns
`timed-out` immediately. `timeout-ms` is wall-clock milliseconds for the
wait for room; zero makes one nonblocking attempt. The host imposes no
session time limit. `reader-ended` waits on a notification, with no polling,
and resolves to `reader-gone` or `replaced`. Closing the page connection,
dropping the stream, closing the channel, disabling, removing or updating
the mod ends the reader. Replacement, close and end clear a reader's queued
item even if the mod keeps its old stream handle. All readers of one mod
together hold at most 32 queued and 32 waiting write items, or 4 MiB.
`spec/design/S460.md` records why this host-owned channel was added.

The 0.2.0 WIT in `host/wit/v0.2.0/host.wit` adds a type-only `refusal`
interface. Its closed code covers every current `CallCode` and each `Limit`
name, so a host-owned import can return the same refusal the host sends to
its task's caller (6.7):

```wit
interface refusal {
  enum code {
    bad-request, no-mod, no-function, disabled, not-granted, conflict,
    cancelled, trap, internal,
    limit-memory, limit-handles, limit-inbound, limit-depth,
    limit-state-size, limit-state-quota, limit-call-buffer, limit-tool-calls,
  }
}
interface state {
  use refusal.{code};
  variant state-error { conflict, refused(code) }
  get: func(key: string) -> result<option<list<u8>>, state-error>;
  put: func(key: string, value: list<u8>) -> result<_, state-error>;
  delete: func(key: string) -> result<_, state-error>;
  commit: func() -> result<_, state-error>;
}
interface caller {
  use refusal.{code};
  who: func() -> result<string, code>;
  identity: func() -> result<string, code>;
  connection: func() -> result<option<string>, code>;
  request-scope: func() -> result<option<string>, code>;
  cancelled: func() -> bool;
  on-cancel: async func();
}
```

`timers.after` keeps its domain cases and adds `refused(code)`;
`timers.cancel` and `firing-origin` return `result<_, code>` and
`result<option<string>, code>`. `env` and `host-info` reads, and `manage.mods`
and `manage.request`, return `result<T, code>`. Existing error variants of
`followed-keys`, `followed-read`, `picked-folder` and `identity-sign` gain a
case with `code`; `identity-sign` calls it `host-refused` to keep its existing
`refused` case. `manage` wraps its existing `failure` in `manage-error` beside
`refused(code)`. The full signatures are in the canonical 0.2.0 WIT.

**0.2.0 interfaces** (6.4). All are `watane:host/<name>@0.2.0`, in
`watane:host@0.2.0`. The WIT below is the target; the types of `wasi:http@0.3`
come from its package. `spec/design/S434.md` 1.3 fixes the functions, records and
resources; the cases of `progress`, `end`, `start-error`, `session-error`,
`accounts.error`, `tools-error` and `access-error` are defined by the current WIT.

```wit
interface claude-types {                       // types only, no grant
  use refusal.{code};
  record bad-launch { field: string, reason: string }
  record version-need { found: string, need: string }
  variant decision { allow(option<string>), deny(string), none }
  variant progress { consent-pending(string) }          // at most once, 19.7
  /// How a session's events ended; the cases of 19.2's `outcome` that still exist.
  variant end { closed, cancelled, gone, mismatch(string), no-binary,
                version(version-need), consent-refused(string), failed(string) }
  variant start-error {
    bad-launch(bad-launch), destination, forbidden-header(string), too-large,
    not-owner, not-direct, gone,                         // `gone`: the cancellation error (6.6 step 7)
    mismatch(string), no-binary, version(version-need), consent-refused(string), failed(string), refused(code),
  }
  variant session-error { not-yours, slash-command, unknown-ask, not-allowed-here,
                          not-owner, not-direct, cancelled, refused(code) }
}
interface claude-session {                     // no grant; the owner is the calling instance
  use claude-types.{decision, session-error, end};
  resource session {
    events: func() -> result<tuple<stream<list<u8>>, future<result<_, end>>>, session-error>;
    say: async func(content: string) -> result<_, session-error>;
    answer: async func(ask: string, d: decision) -> result<_, session-error>;
    interrupt: async func() -> result<_, session-error>;
    compact: async func() -> result<_, session-error>;
  }
}
interface claude-code {                        // grant: ClaudeCode
  use claude-types.{start-error, progress};  use claude-session.{session}; use agent-tools.{toolset};
  record starting { progress: stream<progress>, session: future<result<session, start-error>> }
  record identified-session { session: session, identity: string }
  record identified-starting { progress: stream<progress>, session: future<result<identified-session, start-error>> }
  start: func(launch: string) -> result<starting, start-error>;
  start-with-tools: func(launch: string, tools: borrow<toolset>) -> result<identified-starting, start-error>;
}
interface claude-code-shell { /* the same, grant: ClaudeCodeShell */ }
interface accounts {                           // one Http grant per [http] host (pkg 4.5); the account's own rules (19.4) apply too
  use claude-types.{progress};
  use wasi:http/types@0.3.0.{request, response, error-code};
  variant error { destination, forbidden-header(string), too-large, no-app, no-account,
                  consent-refused(string), gone, failed(string), http(error-code), refused(code) }
  record sending { progress: stream<progress>, response: future<result<response, error>> }
  send: func(account: string, request: request) -> result<sending, error>;
}
interface agent-tools {                        // no grant; a toolset needs consent (19.7)
  use refusal.{code};
  use claude-types.{progress};
  record tool { name: string, description: string, input-schema: string, parallel: bool, idempotent: bool }
  variant tools-error { not-granted, unknown-tool, not-yours, consent-refused(string), cancelled, refused(code) }
  resource toolset {
    describe: func() -> result<list<tool>, tools-error>;
    call: async func(key: string, tool: string, args: string) -> result<string, tools-error>;
    open-session: func() -> result<session-tools, tools-error>;
  }
  resource session-tools {
    identity: func() -> result<string, tools-error>;
    call: async func(key: string, tool: string, args: string) -> result<string, tools-error>;
  }
  record opening { progress: stream<progress>, toolset: future<result<toolset, tools-error>> }
  open: func(toolsets: list<string>) -> result<opening, tools-error>;
}
interface agent-access {                       // only mods:agent (pkg 4.5)
  use refusal.{code};
  variant access-error { not-page, no-mod, too-large, too-many, cancelled, refused(code) }
  variant question { manage, allow(tuple<string, string, string>),
                     store(tuple<string, string>), remove(string),
                     skill-store(tuple<string, string>), skill-remove(string) }
  ask: async func(q: question) -> result<stream<list<u8>>, access-error>;   // the `manage` lease lasts as long as the stream
}
interface state { /* get, put, delete as 6.4 */  use refusal.{code};
                  variant state-error { conflict, refused(code) }
                  commit: func() -> result<_, state-error>; }   // 7
interface timer-sink { fired: async func(id: string); }
interface caller { /* who, identity, connection, request-scope; see 6.6 */   // 6.6 step 7
  self-identity: func() -> result<string, code>; // executing mod, not caller or origin
  cancelled: func() -> bool;               // a pure read: the current call's signal is set
  on-cancel: async func();                 // resolves when it is set; never fails
}
// identity-sign.sign (6.12) is `async func`
```

`timers` (19.6), `host-info`, the rest of `caller` and the `claude-types` types not
shown are as in the canonical host WIT. A task that honours its call's cancellation (6.6 step 7) checks
`caller.cancelled()` between steps, or races its work with `caller.on-cancel()`, and ends
its turn. The owner checks of today are kept for the host's own resources:

- A **`session`** records its owner mod and origin client. Each method checks that the
  calling instance belongs to the owner, else `not-yours`. It moves once, as the
  hand-off of 19.2 does today: from its owner to the caller of the current call, which
  must be a mod (`not-direct` otherwise). A provider returns its `session` to the
  kernel this way. `events` returns its pair at most once for a session; a second call
  fails `not-yours` as its WIT error value (6.7, rule 1); this is why `events` returns a
  `result`, which `spec/design/S434.md` 1.3 does not show. A session whose `events` was
  taken does not move (`not-direct`).
  A second or otherwise refused hand-off may occur after the callee has
  returned and committed its own writes. The hand-off refusal does not roll
  those callee writes back (accepted risk 1).
- A **`toolset`** belongs to the origin client and the mod that opened it, and never
  moves. Pkg and the host refuse a linked function whose arguments or results
  contain it at admission (pkg 4.7, 19.5).
- A direct result that would carry a `session` or `toolset` forbidden by these
  rules refuses the callee's task before its commit (6.7, 6.6 step 3). A linked
  result's hand-off is checked in the caller's import after the callee returns;
  a refused second hand-off leaves the callee's committed writes in place.

When a poisoned async store is dropped or its actor stops, the actor closes v2
sessions and toolsets still owned by its mod identity. During an update, the
old actor's teardown can run after the new actor has started a 0.2.0 session
of that same identity and end that new session. This availability race gains
no authority and is accepted. Install already ends
that mod's hub entries on update (accepted limit).

Host resources cross only in the session shape below. A resource a mod defines
crosses as a dynamic stand-in under 6.6 steps 4 to 6. `progress` carries `consent-pending(what)` at most once
while a consent waits (19.7). Checks that need nothing outside (`bad-launch`, a
forbidden header) are the immediate `result` of the start, as today.
The host and pkg refuse a linked function with a host resource at any shape
other than a provider's top-level `result<session,E>` with an owned `session`
in Ok, or `result<identified-session,E>` where `identified-session` has exactly
`{session: session, identity: string}` in that order. Neither E may hold a host
resource. At the second hand-off the host checks the identity against the
session bridge before transferring the resource. They refuse every other
wrapped result and all resource parameters before the function runs. A dropped pending `session` future or
starting progress stream closes its session and Claude process.

### 19.2 Page connection transport

The host keeps a private connection queue for page `/channel` messages (8.4). Mod code does not import host streams or export stream sinks; its streams and futures use component-model resources and the fences of 6.6.

### 19.4 HTTP and accounts

A granted host is reached with `wasi:http@0.3` `send`, linked through wasmtime-wasi-http's `p3` hook with these checks (`spec/design/A1.md`, hook row; `spec/design/S481.md`): the URL is HTTPS; its host is exactly one of the mod's `Http` grants (same reading, port and trailing-dot rules), or it holds a separately approved `HttpAny` grant and the public-address check of 6.8 passes at the actual dial; no redirect is followed; request and response bodies are each bounded to 2 MiB, also when streamed with no declared size (`HttpRequestBodySize`, `HttpResponseBodySize`); the body is read in parts, and a reader that stops early stops the transfer. A moved body is also bounded at handoff by the receiving store. The mod that sends a moved request supplies the network grant. Options from the constructing mod are discarded; the receiver may build a new request with its own options or send the moved request under default timeouts. On direct `wasi:http` requests to either granted path, a mod may set its own `Authorization`, `Cookie` and `Proxy-*` headers except `Proxy-Connection`, which remains forbidden as a hop-by-hop header. All `OpenAI-*` names, `ChatGPT-Account-Id`, `Host`, framing names and non-token names remain forbidden. SSE parsing and the idle timeout are the consumer's and the `wasi:http` request options' responsibility. An account-bound request uses `accounts.send(account, request)` (19.1): the host refuses every mod-supplied `Authorization`, `Cookie` and `Proxy-*` field in both request headers and request trailers before adding the credential or sending any request bytes, checks the account's destination rules below, and returns `sending` with `progress` and a `future` of the response, so no mod sees a credential that the host holds. For an account-bound request, the host reads and buffers its bounded body and trailers before attaching the credential or sending bytes, then replays the body at send. Ordinary account request trailers do not cause refusal, but the current HTTP transport does not send them to the peer. A forbidden request header returns `forbidden-header` from `accounts.send`; a forbidden request trailer returns it from `sending.response`, after the body is read. Before handing an account response to the mod, the host strips `Authorization`, `Cookie` and `Proxy-*` from its headers and trailers; direct responses keep them. `wasi:http` is behind `p3`, which is experimental; the host follows its advisories.

`HttpAny` widens only `wasi:http` direct send. It gives no account destination. The broad path keeps the direct-request header rule and streaming bounds here, refuses mixed public/local DNS answers and never connects through a proxy or second resolver; TLS still verifies the original URL hostname. A preview holding `HttpAny` needs a scoped fake for every `wasi:http` send, including a URL also covered by a named-host grant; a missing fake refuses without a real request. Outside preview, a named-host request keeps its existing policy even when the broad grant is also held. In debug test routing only, the impossible route name `*broad-test-socket` names the one local TLS fixture socket exempt from the address guard; no such marker exists in a normal build.

For `accounts.send`, sign-out, key removal or withdrawn consent resolves a pending response future with `gone`. Once that future has delivered a `wasi:http` response, cancellation ends its body with `ConnectionTerminated` from `wasi:http`; the completed future cannot change its result.

A lost `Http` grant or a disabled, removed or updated sending mod or origin client cancels a live account request. A pending request is fenced before send. Started I/O or a delivered response body may still finish after `Http` revocation; bytes already sent cannot be undone.

**Account binding.** `accounts.send` uses an in-process `AccountSource`; no mod sees a token or key. An OpenAI request may use only `POST https://api.openai.com/v1/responses` or `GET https://api.openai.com/v1/models`, with no query or nondefault port. The host asks for a fresh access token per request and sets `Authorization: Bearer <token>` after refusing the mod's credential headers. Missing app or account returns the corresponding WIT error. A sign-out calls `Host::account_changed(&Account::OpenAi)` and ends pending account requests with `gone`. A request already sent may finish after withdrawal; bytes cannot be recalled.

The judge key is bound to the identity of the executing provider (`<publisher>/<slug>`), never to an argument chosen by the mod. A different publisher or local mod cannot use it. The participant enters an HTTPS origin on that checked provider's manager page. `judge_origin` accepts `https://host[:port]` and a lone trailing slash; it refuses userinfo, any other path, query, fragment, trailing host dot and non-HTTPS schemes. The host checks a judge request's provider identity, `POST` method, exact normalized origin and the provider's live named `Http` grant before adding `Authorization: Bearer <key>`. It checks again at the actual send, so a removed key or changed origin ends the pending request without sending. The OpenAI origin cannot be used for a judge key. The key never appears in an item, error or log. Removing the key, uninstalling the provider or changing its account calls `Host::account_changed(&Account::Judge { provider })`, which ends pending requests for that provider with `gone`. Entering the key is the participant's consent for that provider; there is no separate per-origin-client consent. A participant may choose a private or loopback judge origin, but the provider still needs its matching consented `Http` grant.

In a participant home, the host reaches tokens, keys and the `claude` path
only through this in-process trait, which the app implements and hands over through
`Confirm::accounts` (12.1), on the `Confirm` it gives to `Host::open`
(`Mode::Home { app }`); `Host::open` takes nothing new. No mod sees a
credential.

```rust
pub trait AccountSource: Send + Sync + 'static {
    /// A fresh access token for the account `openai`, refreshed when needed (app 19.1).
    fn openai_token(&self) -> Pin<Box<dyn Future<Output = Result<String, AccountError>> + Send>>;
    /// The key and origin entered for the provider with this identity (`<publisher>/<slug>`).
    fn judge(&self, provider: &str) -> Result<JudgeAccount, AccountError>;
    /// The path of the `claude` program the participant picked (app 19.3).
    fn claude_binary(&self) -> Result<PathBuf, AccountError>;
}
pub struct JudgeAccount { pub key: String, pub origin: String }   // Debug prints no key
/// NoAccount: no sign-in, no key, no program chosen. Unavailable: the entry is there but cannot
/// be used now (a token refresh failed on the network); never read as "not signed in".
pub enum AccountError { NoAccount, Unavailable(String) }          // Debug, Clone, PartialEq
/// An account whose entry changed (app 19.1 sign-out, 19.4 key removed or replaced, uninstall).
pub enum Account { OpenAi, Judge { provider: String } }           // Debug, Clone, PartialEq, Eq; provider: its identity
/// The judge-origin parse (above): the origin text, e.g. "https://judge.example" or "https://j.example:8443".
pub fn judge_origin(text: &str) -> Result<String, HostError>;
// Confirm (12.1) gains, default `None` (a home with no app, a preview, or an app with no accounts):
//   fn accounts(&self) -> Option<Arc<dyn AccountSource>> { None }
// Host gains:
//   pub fn account_changed(&self, account: &Account);   // ends pending account sends with `gone`
```

Without an app (`accounts()` is `None`) each use fails `no-app`; an entry that
is absent is `AccountError::NoAccount`, which the host turns into `no-account`;
`Unavailable(m)` returns an unavailable account error, so a mod may retry. `claude_binary` failing `NoAccount` ends a start `no-binary`.
A preview has no participant accounts (19.7). Its fake Claude Code and
development-only scripted OpenAI are in 19.9.

### 19.5 Agent tools

`agent-tools.open(toolsets)` returns `opening { progress, toolset }`. The future resolves to an owned `toolset` resource after the origin client's consent. `consent-pending(what)` appears once on `progress`. A refusal, timeout, dropped future or dropped progress stream closes the opening so a later open asks again. The resource is bound to the opening mod and origin client; a linked function cannot carry it (4.7). Dropping it closes it.

The toolset exposes `describe` and an async `call` that returns a result directly. There is no string handle, keyed job or host stream. Removed in S574 (0.1.0 only). The host checks ownership, the origin client's current install and consent, the tool's current install and grant, and the consented function list at each call. A function added later, a function of a removed or replaced tool mod, or a manager function not named by consent remains unavailable. `@parallel` and `@idempotent` annotations come from the tool mod's WIT comments and affect ordering and retry policy, never authority.

At most 32 calls may be in flight on one toolset resource; another is `refused(limit-tool-calls)`. An agent tool runs with the toolset's origin-client authority. A plain `toolset.call` shows `agent:<handle-name>` through `caller.identity()`; a session-bound call shows `agent:h<30 hex>` only to the directly called tool mod. Every nested callee sees the calling mod's identity. Both values have the same shape and confer no authority; a mod cannot infer from the value alone whether a session exists. The borrowed-authority fence above prevents the tool mod from starting work that outlives that call. A withdrawn consent or the end of either owning mod closes the resource and stops dependent work.

Each `toolset.call` is a separate invoke of the tool mod (6.2), with that
invoke's state-write and outbox limits and transaction. The toolset caller
does not spend those limits. The tool mod's calls share its instance memory,
handles and stored-state quota; 6.3 sets no guest fuel or wall-time limit.

**Limits** (host-internal, cheap to undo). At most 32 live toolsets per (origin client, opening mod); an `open` past it fails `not-granted` (no new WIT case). At most one consent question waits per (origin client, toolset): a later `open` that needs the same toolset waits on that answer instead of asking again, so a looping mod can neither spawn questions nor waiting threads without bound.

**Known limit** (accepted by the product owner). A normal update of the tool's mod that lands after a `toolset.call` looked the tool up and before the call resolves the export can make that call fail with a generic refusal (`refused(no-mod)`, `refused(no-function)`, or `refused(bad-request)` for arguments that no longer decode) before the host's authority check at the call decides (above): the tool still does not run, but the caller gets that refusal instead of `unknown-tool`.

**Session tools.** `toolset.open-session()` returns an owned `session-tools` resource with a fresh opaque identity. At most 32 may be live per parent toolset; another open refuses `limit-handles`. `session-tools.identity()` returns `agent:h<30 lowercase hex>`. Its async `call(key, tool, args)` has the same checks and 32-call bound as `toolset.call`; the host supplies the identity to the directly called tool mod through `caller.identity()`. A nested callee sees the tool mod's identity. Two resources never reuse an identity. The value is data only: no route, resource method or host function accepts it to name or reach a session or toolset. The authority is still the opening toolset's handle, origin, consented functions and grants. `caller.who()` remains `agent:<authority handle>`. Neither read changes a grant or a consent. Dropping the parent toolset makes its session tools unusable; its `identity` and `call` methods answer `cancelled`. A borrowed-authority call cannot open one.

**Claude Code.** `claude-code.start-with-tools(launch, borrow<toolset>)` and its shell twin accept a toolset the calling mod holds. The toolset's entries use `mod:interface`. Their `identified-starting.session` future returns `identified-session {session, identity}` after the same checks as `start`. The host creates the identity for that start, makes a distinct memory-only `/mcp/agent` token for that session and passes its config to `claude` on fd 3. The token uses the held toolset handle for every authority check and supplies the identity only to the directly called tool mod, never its nested callees. A provider may start a session under its own toolset and consent, then hand the session to the kernel; that provider's consent deliberately travels with the session for this use and grants nothing new. The host revokes the token when the session stops or fails. A request admitted before revocation may finish; a request admitted afterward gets 401. The launch text cannot name a toolset or assert an identity. The existing `start` and `toolset.call` retain their signatures and behavior for existing 0.2.0 mods. The OpenAI kernel path uses `toolset.open-session`, then its `session-tools` calls; the kernel keeps the identity returned at session creation.

### 19.6 Requests and timers

(agentic-harness TECHNICAL 7.)

The rules below apply to the accepted 0.2.0 host ABI.

**0.2.0 rule** (C3, C11). An outside effect happens when the call makes it,
as in any program: an awaited `say` reaches `claude` when it returns. Nothing gives
back "an effect happens only if its whole chain commits"; a maker who needs an
effect once gives it a key that the receiver deduplicates. A request is then an
ordinary host import (19.1), not an entry in an outbox. The checks that a catalog
change can falsify stay, as the fences of 6.6 step 6, made where the effect lands.
**Not protected:** a shared workflow owner checks `id-reused` before verifying
the timer origin. A different origin through the same middle mod can test input
guesses for an id or occupy that id; the maker must scope ids when sharing an owner.

**Not protected:** a nested provider trap during durable
replay can leave the caller's refused import parked, so a later call to the same
instance may wait without a bound: after `answer_or_park` parks the import,
`AsyncInstances::answer_blocking` waits at `blocking_recv` with no deadline.
The host keeps that instance and its other work under 6.7 and 19.8. A fix
waits for Wasmtime per-task cancellation; dropping the store would also stop
unrelated work on that instance.

**Not protected:** `watane-durable` assumes one live `run`
future per key. A mod that starts two can drop one and clear the other's
in-memory active marker. The host driver runs one firing per due row.

**Timers** commit with the writes of the invoke that made them: a `timers.after` or
`timers.cancel` is written in the same redb transaction as the writes of the
task that made it, at its commit or at `state.commit` (7), also when a caller
fails later. So a workflow's head and its wake-up timer commit together. The 128-byte timer id, the 256 live timers, the 30 days,
the origin client of a row, `timer-sink.fired` (now `async`, so a firing may return
and keep working) and `timers.firing-origin` with the origin checks of HOST-F-73 all
stay as the text below says.

**Requests.** `claude-code.start`, `claude-code-shell.start`, `accounts.send`, `agent-tools.open`, `toolset.call`, `agent-access.ask` and `wasi:http` send have their 0.2.0 async results and progress streams (19.1). They begin after local validation. The host checks grants, consents, ownership and install generations at the effect boundary and again at subsequent resource use. If the starting task traps, is refused or fails its commit, its immediate session, toolset or access resource is closed before the failure is reported. A successful task leaves the resource live until its owner drops it or a lifecycle or consent fence closes it. A nested callee's committed writes and timers remain committed if its caller later fails (6.6, 7).

`timers.after` and `timers.cancel` stage timer operations in the current task's transaction. They commit with its state writes, including at `state.commit`; a failed task leaves no uncommitted timer. The deferred top-level request chain, guest stream effects and the "durable first" effect log of requests are removed. Removed in S574 (0.1.0 only). The `effect_entries` and `effect_bytes` caps stay on the chain's effect log; 6.2 says what that log holds now. The host still fences an admitted task when a grant, owner, or origin install is lost.

**Timers.** Per mod: ids of at most 128 bytes (else `bad-id`), at most 256
live (`too-many`), delays up to 30 days (else `bad-delay`), kept in host
state (7: `timers/<mod>/<id>` → due time and the origin client's identity,
never its local name, so a later mod given the same local name inherits no
timer's authority; and `remove` rewrites each timer that carries the removed
mod to the timer's own mod, so a later mod with the same identity, such as a
local mod with the same slug, inherits none either; 19, Terms; 4.4). `after(id,
delay-ms)` with a live id replaces it; `cancel(id)` removes it (an unknown id
is ignored). When `remove` finds a timer whose owner is not installed, so that its identity is not known, it sets that timer's origin client to the empty text, which no mod has (the timer then fires with its own mod as origin client). The checks (`bad-id`, `bad-delay`, `too-many` counted with the
timers staged by the current task) are made at the call. `after` and `cancel`
are written to the `timers` table in that task's write transaction (7),
together with its state writes; a rolled-back task's timers are never written.
A due timer fires as a
top-level call of the mod's `timer-sink.fired(id)` with caller `host`, fresh
budget, and the stored origin client; one due during downtime fires soon after
the host starts (within the first second). A firing reads its row again
after the mod's call lock is taken: a firing for an id cancelled or replaced
meanwhile (other due time) is ignored, and the origin client comes from that
row. Firings run on one worker per mod with due timers, in due order, and a
firing in progress is never armed again (`enable` reloads the rows; one firing
per row due), and a row that a reload skipped for that reason is armed when the
firing ends. A firing that finds its mod disabled or updated while it waited
keeps its row, and `enable`, an update or the next load arms it; it is no
failure. An async firing consumes its starting row at its first committed
segment. If that segment also commits an immediate replacement for the same
id, the later success or trap of the export leaves the replacement row armed,
even when its due millisecond equals the starting row's. The origin client of
the rows a chain writes is checked again at the depth-0 commit, by identity
and install generation, inside the write
transaction of the rows (after `begin_write`, reading the catalog for a
moment; the catalog lock is not held across the commit or its fsync).
`remove` changes the catalog before it opens the write transaction of its
rewrite, and redb runs one write transaction at a time, so either the commit
runs first and `remove`'s rewrite rewrites its row, or it runs after the
catalog change and sees the origin gone, and writes the timer's own mod. The
`timers` table keeps the identity only. A firing keeps its row when its own
mod is disabled, removed or updated; a nested call of the firing that fails
`disabled` or `no-mod` for another mod is a failure like any other (the row
is deleted). A mod in the `error` state gets no firing; its timers wait, and
the reload after every catalog commit arms them when the error
clears (a removal clears no other mod's error). Timers survive a restart; a kill after the
commit of `after` and before the host arms it loses nothing: the timer is
armed from state at start, and its firing happens once. If a removal was
interrupted after the catalog save, startup deletes rows whose owner is
absent and rewrites a missing origin client to the installed owner. It does
this before arming the rows. A mod that is disabled gets no firing and its
timers wait. A mod that does not export
`timer-sink` gets no firing: at its due time the row is deleted and the host
logs `watane: timer <id> of <local> dropped: no timer-sink`. Removal of the mod deletes its
timers (the no-`timer-sink` delete checks, in its own write transaction,
that the install it read is still current and still lacks the export; an
unchanged reinstall of a mod in the error state loads its component like an
update). Component streams and in-flight async operations are memory only
(19.2): after a restart they are gone, and the mod that wants them again
starts them from a fired timer or a call.

`timers.firing-origin()` (19.1) is a pure read of the result of the origin
check of HOST-F-73. It returns `some(identity)` in the top-level
`timer-sink.fired(id)` invocation of the mod that owns the timer. The
identity is the mod identity defined in `spec/TECHNICAL.md` 3, already
resolved for this firing's chain. The host takes it from the same resolution
that sets the chain's origin client, after taking the mod's call lock and
rechecking the timer row and origin client. The read is stable within that
invocation. Calls through a call link and timers armed during the firing
carry the same origin through the existing checks, including at the
depth-0 commit. The read gives no live status or guarantee that the origin still
passes the checks when a request lands. A firing ignored because the timer
was cancelled or replaced never enters `fired`.

If the stored origin is installed and enabled at resolution, the read
returns that origin's identity. If the stored origin is missing or disabled,
the existing fallback makes the timer's own mod the origin and the read
returns that mod's identity. A removal rewrite, including one completed
at startup, likewise yields the timer owner's identity. The read gives no
previous origin, local name, generation or reason for fallback. It returns
`none` in every other invocation, including calls nested under the firing,
even a re-entry into the timer's own mod. It takes no timer id and reads no
other timer. The firing's caller stays `host`.
For example, if X calls M and M calls Z, Z sees M as its immediate
caller. A timer that Z arms in that chain can reveal X's identity when it
fires. The returned text is data.
The host accepts no origin override and still checks grants, consents and
the origin client at apply.

A mod's own page calls that mod with immediate caller identity `page` and the
mod's installed identity as the origin client. A timer it arms keeps that
origin across restart. If the mod itself is removed, its timers are deleted;
if disabled, its timers wait. Thus a firing of its own timer cannot use the
missing-origin fallback to impersonate a page-owned run. A page
of another mod has no route to this mod's page channel; through a Call link
the immediate caller is a mod, whose origin can still fall back.

The host adds no startup callback. A durable timer set during a call
carrying the intended origin client can deliver work after restart through
the same `fired` export and resolution. This path gives no startup delivery
for work without an armed timer.

For owner-scoped recovery, a mod can tie the timer id to the expected owner
in its own state when it arms the timer. It starts owner-scoped work only
when the resolved origin matches that owner and its own checks allow the
work. With a mismatch or no firing origin, it can do
local cleanup or wait for an ordinary call carrying that owner's authority.
A startup pass running for another owner cannot use the stored identity to
choose the origin of a new timer or request.

### 19.7 Consents

(agentic-harness TECHNICAL 8.) A consent is the participant's answer in the
app. Workspace, account and toolset answers are kept by the host with the
grants. Profile answers are ephemeral and the kernel records their effect.

| Consent | Asked when | Kept for |
|---|---|---|
| Workspace | a launch names a folder new for the origin client and the mod whose request waits | (origin client, via, folder) |
| Account | an `accounts.send` request by the origin client and the mod whose request waits (`judge` asks none: entering its key is the consent) | (origin client, via, account) |
| Toolset | `agent-tools.open` with a toolset new for the origin client, or whose current functions are not all in the stored list (19.5) | (origin client, toolset), with the functions named |
| Profile manager, access, change; skill store and remove | `agent-access.ask` from the calling mod's own page channel (19.1) | Nothing in the host; a granted `manage` stream is a live lease |

> For a 0.2.0 mod: `consent-pending(what)` is sent once, on the `progress` stream of the start, of `accounts.send` or of `agent-tools.open` (19.1), while a consent waits (HOST-F-68). After a `Deny` the future resolves with `consent-refused(what)`. A consent withdrawn ends the dependent work through the fences (6.6 step 6) and closes the dependent resources. The account consent is asked by `accounts.send` with `account: "openai"`.

`agent-access.ask` accepts `manage`, `allow(client, profile, reach)`,
`store(profile, text)`, `remove(profile)`, `skill-store(local-name, summary)`
and `skill-remove(local-name)`. The 0.2.0 import accepts these extra input
cases without changing the existing cases or exports; components built against
the earlier 0.2.0 question continue to pass their existing cases. `client` is `page` for the
caller's own page or the installed identity of another mod. An absent,
disabled or self client is `no-mod`. A call other than a direct top-level
call from the calling mod's own page is `not-page`. The question is bound to
the host-owned channel connection (8.4). `profile` matches
`[A-Za-z0-9._-]{1,64}`; a skill local name matches `[a-z0-9-]{1,64}`.
`reach`, `text` and
`summary` are any string of at most 4096 bytes. The kernel builds the summary;
the host checks its byte length and does not interpret it.
The host filters no characters, so newlines, control and bidirectional characters
can affect the layout of a consent question. Invalid names or overlong text give
`too-large`. Four open questions per calling mod
include granted `manage` leases; a fifth is `too-many`.

The request applies after a durable commit. It opens a host-produced stream
consumed by the caller. Grant pushes one `{"type":"granted"}` item then ends
`closed` for `allow`, `store` and `remove`. `manage` stays open until the
participant chooses End in the app, its page channel closes, or 30 minutes
after grant, then ends `closed`. At the 30-minute deadline, the stream closes, though its access entry may remain listed until the guest drops the stream. Refusal or 600 seconds without an answer
ends `consent-refused("manage")`, `("profile:<client>:<profile>")`,
`("store:<profile>")`, `("remove:<profile>")`, `("skill-store:<local-name>")`
or `("skill-remove:<local-name>")`. A refused skill question's direct item
contains `{"type":"consent-refused","what":"skill-store:<local-name>"}` or
`{"type":"consent-refused","what":"skill-remove:<local-name>"}`; the
profile question's existing item has no `what`. Closing the page channel
or changing an installation named by an open `allow` question refuses it.
Dropping the returned stream withdraws the question or lease. A preview or a home with
no app refuses immediately unless dev configured a fake answer for that
kind. The host stores no profile or skill answer in `installed.json`.

The app uses `Host::profile_manager_leases(&self) -> Vec<(String, String)>`
to list live `(connection, pairing code)` leases and
`Host::end_profile_manager(&self, connection: &str)` to end them. Dev uses
`Host::set_fake_agent_access(&self, kind: &'static str, answer: ConsentAnswer)`
for preview questions. It ignores an unknown kind and a non-preview home.
The fake kinds include `skill-store` and `skill-remove` separately.

`caller.connection()` is a pure read with no grant. It returns the ID of
the current page channel only when the immediate caller is `page`; all
other callers get `none`. The host creates 128 random bits for each channel
and never accepts an ID from a call message. The manager's pairing code is
the first six RFC 4648 base32 characters (upper case, no padding) of the
SHA-256 of that connection ID.

- **Storage.** The first three kinds only: in `installed.json` on the record of the origin client (3.3,
  `consents`), shown and withdrawn like grants (4.4). A workspace and an account
  consent name `via`, the identity (pkg 4.1) of the mod whose request waits (the
  provider), so a consent given through one provider is not reused by another, nor
  by a mod in the middle that holds its own grant. A toolset consent names no `via`: its handle is the
  origin client's own (19.5). The words, the consent view and the choice belong to
  the app (app 19.2).
- **Asking.** When a request needs a consent not held, the host calls
  `Confirm::consent` (12.1), the one method for the persistent consents and
  the ephemeral profile and skill question kinds, when it
  applies the request. `Granted` is stored and the request goes on; `Refused`,
  or no answer in 600 s, ends the request `consent-refused(what)`. The host
  drops the future when the request's stream ends or its handle closes first
  (a withdrawal, a cancel, the mod's end); the app reads a dropped future as
  a withdrawn question. A preview and a home with no app refuse at once.
  `ConsentRequest` carries what the app's words need (agentic-harness
  TECHNICAL 8; app 19.2): `origin` is {origin client}, `via` is {provider}
  (the mod whose request waits), the consent's `folder` is {folder},
  `profile` is the launch's `profile` (19.3) or none, and `functions` are
  {functions}. For profile questions, the `Consent` variant carries the
  manager code, the client's installed identity with profile and reach, or
  the profile with proposed change text (`None` for removal).
- **Origin client.** As in the terms above: carried by the host with the
  chain, never read from a request field.
- **While a consent waits,** a request's requester gets `consent-pending(what)`
  once on the request's `progress` stream (19.1); `agent-access.ask` has no
  `progress`, so its stream's first item is
  `{"type":"consent-pending","what":"<what>"}`; `what` is `workspace:<via>:<folder>`,
  `account:<via>:openai` or `toolset:<name>`, the same in `consent-refused(what)`
  (`<via>` the identity, which holds no `:`; the folder is the rest of the text).
- **Withdrawal** (`Host::withdraw_consent`, errors: `no_mod` for an unknown mod, `bad_request`
  for a consent the mod does not hold, matched by the `what` key) ends the dependent streams (outcome `gone`) and closes the
  dependent handles (19.5), at once, also inside a running chain.
- **Previews** refuse both grants and both accounts, and dev's fakes stand in
  (W5; agentic-harness FUNCTIONAL AGT-F-31): a preview never runs the
  participant's `claude`. It links `claude-code` and `claude-code-shell` as it
  grants any declared grant, but a start there runs only the program given by
  `Host::set_fake_claude` (19.9; dev's `fake-claude`), else ends `no-binary`;
  every participant `account` use ends `no-account` (19.9 supplies a development fake);
  every consent is refused (Asking), so
  a preview's `fake-claude` runs only in a scratch workspace (19.3).

```rust
// Debug, Clone, PartialEq, Eq, Serialize, Deserialize; JSON {"kind":"workspace","via":"…","folder":"…"} etc.
// Display and parse(&str) -> Result<Consent, HostError> use the `what` text: "workspace:<via>:<folder>",
// "account:<via>:openai", "toolset:<name>" (the key by which the app lists and withdraws a consent;
// `functions` is not part of the key). Toolset.functions: the `<local>_<interface>_<function>` names
// of the ConsentRequest that was Granted, sorted, less those that `remove` or a `grant` of `Manage`
// dropped since (4.4); a handle reaches no other (19.5).
pub enum Consent { Workspace { via: String, folder: String }, Account { via: String, account: String }, Toolset { toolset: String, functions: Vec<String> } }
pub struct ConsentRequest {            // Debug, Clone, PartialEq
    pub origin: LocalName,             // the origin client: {origin client}
    pub via: LocalName,                // the mod whose request waits (a provider, the kernel): {provider}
    pub consent: Consent,              // Workspace: {folder}, canonical
    pub profile: Option<String>,       // Workspace only: the launch's `profile` (19.3): {profile}
    pub functions: Vec<String>,        // Toolset only: the `<local>_<interface>_<function>` names it opens: {functions}
}
pub enum ConsentAnswer { Granted, Refused }
// Confirm (12.1) gains, default `Refused`:
//   fn consent(&self, request: ConsentRequest) -> Pin<Box<dyn Future<Output = ConsentAnswer> + Send>> { .. }
// Host gains:
//   pub fn withdraw_consent(&self, local: &LocalName, consent: &Consent) -> Result<(), HostError>;
//   (matches the stored consent by its `what` key, never by `==`: `Consent::parse("toolset:t")`
//   has no functions, and it withdraws the stored toolset consent `t` whatever its functions)
// InstalledMod gains: #[serde(default)] pub consents: Vec<Consent>;
```

### 19.8 Errors

The codes the host returns in this layer (agentic-harness TECHNICAL 12).
Every error carries a message that names the cause.

| Code | Where | Meaning |
|---|---|---|
| `not-yours`, `too-large` | `claude-session`, `agent-tools`, starts | 19.1 |
| `closed`, `cancelled`, `gone` | a session's `end` | 19.1, 19.3 |
| `bad-launch {field, reason}` | `claude-code`, `claude-code-shell` | a value outside its grammar (19.3) |
| `no-binary`, `version {found, need}`, `mismatch {field}` | a start's `session` future, a session's `end` | 19.3 |
| `slash-command`, `unknown-ask`, `not-allowed-here` | `claude-session` | 19.3 |
| `consent-refused {what}`, item `consent-pending {what}` | any request | 19.7 |
| `destination`, `forbidden-header`, `too-large`, `no-app`, `no-account` | `accounts.send`; a forbidden request trailer returns `forbidden-header` from `sending.response` | 19.4 |
| `not-granted`, `unknown-tool`, `not-yours` | `agent-tools` | 19.5 |
| `too-many`, `bad-id`, `bad-delay` | `timers` | 19.6 |
| `not-page`, `no-mod`, `too-large`, `too-many` | `agent-access` | 19.7 |
| `not-owner`, `not-direct` | the providers' answers, carried by `start-error` and `session-error` of `claude-types` | the host never returns them itself; `not-owner`: the caller is not the kernel; `not-direct`: the session is not handed to the caller (agentic-harness TECHNICAL 2.2, 10) |

> For a 0.2.0 mod: Each interface has a cancellation error that a task gets when the host cancels its work (6.6 step 7): `cancelled` in `session-error`, `tools-error` and `access-error`, and `gone` in a start's error and in `accounts`' `error`. `not-yours` answers a resource used outside its owner; a linked function carrying `toolset` is refused at admission (19.1). The other refusals are `refused(code)` (6.7); `limit`/`handles` is in 6.7.

`bad-delay` is the host's own: agentic-harness TECHNICAL 12 names no code for
a delay past 30 days (7 sets the limit), so the host refuses it at the call
rather than clamp it.

### 19.9 Fakes and test hooks for tests and previews

dev's fakes (dev 18; dev 17, question 16) stand in for `claude`, OpenAI and a
judge. The settings below keep the fakes out of a participant home's
production path. `test-streams` serves only host's own stream
tests (last item); it also holds `Host::hold_agent_runs`: every run of an agent's tool (a job or
a `tools/call`) waits, just before the host reads its authority (19.5, Authority at the run) and
before it takes the tool mod's call lock, until the hold is released; `AgentHold::waiting()` counts
the runs that wait and `finished()` the runs that ended, denied or not. It gives the agent tool tests a gate in place of a sleep.

- **Harness reader fakes.** An offline Harness call that configures
  `watane:host/reader-stream` may attach to a synthetic page connection.
  The synthetic reader ends before the Harness drains the returned stream;
  the attachment has an empty finite `body` stream. An unfaked later
  `write` returns `reader-gone`, and `reader-ended` returns `reader-gone`.
  `write` and `reader-ended` use their configured exact WIT result JSON,
  for example `{"write":{"err":"timed-out"},"reader-ended":{"ok":"reader-gone"}}`.
  Invalid result JSON fails the contract call. This synthetic connection
  exists only when the Harness provides fakes; the production page path
  checks the host's live connection table.

- **Profile answer fakes.** `Host::set_fake_agent_access(kind, answer)` accepts
  `profile-manager`, `profile-access` and `profile-change` in a preview.
  It ignores an unknown kind or a non-preview host. The matching
  `--fake-profile-*-answer allow|deny` flags require `--preview`.

- **The preview's `claude`.** `Host::set_fake_claude(program)` names the
  program that a preview runs for every `claude-code` and
  `claude-code-shell` start, under all the rules of 19.3 (arguments, stdin,
  `initialize`, `init`). Outside a preview it fails `bad_request` and
  changes nothing. With none set, a preview's start ends `no-binary`. The
  program `watane` takes it as `--fake-claude <path>` after `--preview`
  (12.2); `watane-dev serve` passes the `fake-claude` it linked into
  `<P>/claude/` (dev 18.4). Tests in a participant home give the path through
  their fake `AccountSource::claude_binary` instead.
- **Scripted OpenAI in a development preview.** In Unix development builds with debug
  assertions, `watane --preview <dir> --scripted-openai <program> [--openai-script <file>]`
  starts the `scripted-responses` program after the preview home opens
  and before the ready line. Both flags require preview mode. The script is
  optional and requires the program flag. The host starts the program with
  a cleared environment and stops it on shutdown or startup failure.
  The program's ready line (dev 18.3) supplies a nonzero IPv4 localhost
  socket address and the TLS root. The host binds the fake account only to
  the OpenAI requests already checked by 19.4. It connects to that socket
  using only the fake root and still verifies the TLS name. It uses a
  fixture token from the script, or `watane-preview` by default. It neither
  asks for consent nor consults an account source for those requests.
  A fake failure ends the stream without retrying a public address.
  The setting lives in memory and real homes refuse it, including a home
  named with `--preview` (3). Release builds compile out the flags and the
  setting, including when debug assertions are enabled in the release
  profile. The app has no entry point to configure it. The CLI reports
  errors from configuring or starting the fake with the prefix
  `scripted OpenAI:`.

  A script with at least one play also configures a preview judge account.
  The host takes the judge's nonzero IPv4 localhost socket and its origin
  `https://judge.test` from the same program's ready line. It takes the
  fixture key from `judge_key` or uses `watane-preview-judge`. Both fixture
  credentials must be nonempty and contain only printable ASCII without
  spaces. The installed
  mod still needs a matching granted `Http` host and its request passes
  19.4 at the call and at apply. Only the account lookup uses the fixture
  instead of an app account. The request retains the checked host for
  TLS and HTTP and uses only the program's TLS root and loopback socket.
  A failure never falls back to a public address. The host's startup ready
  JSON exposes `judge_origin` when this binding exists. It omits the field
  when there are no plays and never includes the fixture key.

```rust
#[cfg(all(unix, watane_dev_profile, debug_assertions))]
impl Host {
    pub fn set_scripted_responses(
        &self,
        address: std::net::SocketAddrV4,
        root_pem: &str,
        token: String,
        judge: Option<(std::net::SocketAddrV4, JudgeAccount)>,
    ) -> Result<Option<String>, HostError>; // the canonical judge origin, when configured
}
```

- **Test routes** (debug builds only; host 1). `Host::set_test_net(TestNet)` makes account HTTP connect a
  request whose host equals a route's name to the route's local address,
  with TLS for that name, and trust `root_pem` besides the webpki roots.
  The route changes only where the TCP connection goes: the TLS name, the `Host` header and every
  check of 19.4 stay those of the URL. Every check of 19.4 runs on the URL as the mod wrote it,
  unchanged: the `Http` grants, the `openai` endpoints, the judge binding and its parse. With no
  `set_test_net` a name connects to the real name, by the
  system's resolver. The route validation tests live in `http.rs`. `set_test_net` again replaces
  the routes. A route belongs to the streams that start after it.
  `ScriptedResponses` gives the addresses (`responses_addr`, `judge_addr`)
  and the root (`ca_pem`). `dev/tests/it/scripted_host.rs` is the example: a home with a `Confirm` whose
  `accounts()` is a fake `AccountSource`, `set_test_net` with both addresses, and the `https`
  fixture installed from `host/tests/fixtures/mods/https`; the first account request of an origin
  client also records a `consent-pending` item (19.7) before the head. Other test crates use a
  debug build of the host. Release builds do not compile these hooks; the
  `watane_dev_profile` and `debug_assertions` cfgs must both be true.

```rust
impl Host {
    /// A preview only (else `bad_request`): the program run in place of `claude` (dev's `fake-claude`).
    pub fn set_fake_claude(&self, program: &Path) -> Result<(), HostError>;
    #[cfg(all(watane_dev_profile, debug_assertions))]
    pub fn set_test_net(&self, net: TestNet);
}
#[cfg(all(watane_dev_profile, debug_assertions))]
/// Debug, Clone. `routes`: ("api.openai.com", 127.0.0.1:port) and the judge host; `root_pem`: one PEM certificate.
pub struct TestNet { pub routes: Vec<(String, SocketAddr)>, pub root_pem: String }
```

- **Test hooks** (feature `test-streams`, off by default; host 1). Host tests enable this feature through a dev-dependency on `watane-host`. The hooks are unavailable to a guest mod and are excluded from normal release builds. `TestClock` advances the host's stream lag and deferral clock; timer firings use real time. `TestStats` reports state writer commits, host commits, and call state bytes. `AgentHold` pauses agent tool runs at the authority check and reports waiting and completed runs. These hooks support the host's quota and lifecycle tests; the removed `TestStream` and `TestConsumer` guest-sink fixtures are not part of the 0.2.0 contract.

```rust
#[cfg(feature = "test-streams")]
impl Host {
    pub fn set_test_clock(&self, clock: TestClock);
    pub fn test_stats(&self) -> TestStats;
    pub fn hold_agent_runs(&self) -> AgentHold;
}
#[cfg(feature = "test-streams")]
pub struct TestClock { /* private */ }
#[cfg(feature = "test-streams")]
impl TestClock { pub fn new() -> TestClock; pub fn advance(&self, by: Duration); }
#[cfg(feature = "test-streams")]
pub struct TestStats { /* writer counters */ }
#[cfg(feature = "test-streams")]
impl AgentHold { pub fn waiting(&self) -> usize; pub fn finished(&self) -> usize; pub fn release(&self); }
```

## Not designed yet

Nothing beyond the entries of the sections above.
