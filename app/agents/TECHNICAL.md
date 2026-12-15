# app agents: technical specification

How the agents capability of `app` works today: Sign in with ChatGPT, the agent consents, the `claude` program and the judge key. It realises the requirements of
[FUNCTIONAL.md](FUNCTIONAL.md). Its sections keep their numbers in `app` (19), so a `TECHNICAL n.m`
citation anywhere in `app` resolves without naming this file; [the index](../TECHNICAL.md) maps each
number to its capability.

## 19. The agent layer

Realises: APP-F-80, APP-F-81, APP-F-82, APP-F-83, APP-F-84, APP-F-85, APP-F-86, APP-F-87

It builds on host 19 and on the agentic-harness project's technical
specification, sections 4.4, 5, 8, 10, 12, 14, 15 and 17. The agent layer is a set of mods
on the host (the kernel `mods:agent` and the providers `mods:claude-code`
live in their own repositories). The app's part is what only the
participant's app can hold or ask: the ChatGPT sign-in, the words of the
agent consents and the grants to start Claude Code, the `claude` program
setting, and the key of a checked provider's judge. The app adds no local
API route. It adds Tauri commands for `main` only (19.5), and implements
host's in-process trait `AccountSource` (host 19.4), the one way the host
reaches a token, a key or the `claude` path (APP-F-87).

Requirements: APP-F-80 to APP-F-87, `FUNCTIONAL.md`, Agent layer.

> For a mod on `watane:host@0.1.0` the code does what this section says in
> 0.1.0 words. Under `watane:host@0.2.0` (`spec/design/S434.md` 1.1, 1.3) the
> host streams, `stream-sink`, `stream-producer`, `https-stream` and the
> chain rule of host 19.6 are gone. A start returns at once with a `progress`
> stream and a future of its result; the stream tells `consent-pending(what)`
> at most once. An account-bound request, the ChatGPT plan and the judge key
> alike, goes through `accounts.send`, and the host (host 19.7, 19.4)
> checks the account before the request leaves. The app's part does not
> change: it answers the consent future and implements `AccountSource`. The
> passages below keep their 0.1.0 text, because the code and its tests still
> cite them; this note covers all of them, and the main ones carry their own.

New files: `src/accounts.rs` (the account files, 0600 and atomic writes, the
`AccountSource` implementation), `src/chatgpt.rs` (the sign-in, 19.1),
`src/claude_bin.rs` (19.3), `ui/settings-agents.js` (the Settings group and the
judge section of the details). `words.rs` holds the words of this section;
`ui/words.js` repeats none of them (the page shows what the commands return).

Libraries used by Sign in with ChatGPT (section 2 holds the others):
`ureq` 3 with `json` for discovery, token exchange and JWKS, using the
workspace's Rustls HTTP client configuration; `ring` 0.17 for RS256
signature verification and PKCE's SHA-256; `base64` 0.23 for URL-safe
encoding; `subtle` 2 without default features for constant-time state
and nonce comparison; and `open` 5 to open the participant's browser
from Rust (section 14). The app deliberately parses the compact token
and enforces the narrow claim and JWKS rules of 19.1 itself, with the
RSA signature check delegated to `ring`. This keeps the verifier confined
to the specified algorithm and reuses the workspace's existing crypto
and HTTP dependency set. `reqwest` 0.12 remains a test dependency.

### 19.1 Sign in with ChatGPT

Settings gets a group `ChatGPT` (5.3). It shows `Not signed in` and a button
`Sign in with ChatGPT`, or `Signed in with ChatGPT` with the plan (` · <plan>`,
only when the verified claims carry one; a missing plan is no failure) and a button
`Sign out`. While an attempt runs the status reads `Finish signing in in your
browser.` and no earlier error shows; an attempt that ends in an error shows the
error with the status from before the attempt (a failed attempt changes no account),
never beside the waiting line, and the view model's error does not replace it until
the next attempt. The sign-in is the OpenID Connect code flow, for a native app, of a
client that OpenAI issues to this install on its first sign-in: OpenAI's
self-serve registration for locally run open-source apps (developers.openai.com,
"Sign in with ChatGPT", token sharing for open-source apps). Nobody registers
watane in advance and watane holds no client secret and no API key (Q12).

**Registration.** One install has one host id, `urn:uuid:<v4>` (random, made for
a registration and kept in the account file below with its result; never
changed after).
While the account file holds no issued client id, a sign-in is a *registration*:
it sends `client_id=dynamic_agent_client` (`DYNAMIC_CLIENT` in `chatgpt.rs`),
`agent_name_hint=watane` and `ext_agent_host_id=<host id>`, and listens on the
fixed port `REGISTRATION_PORT` (1455); a busy port ends the attempt `unavailable`
with `Port 1455 is in use; close the program that uses it and sign in again.`.
The callback carries the issued client id as `client_id`; it must start with
`oaiapp_`, else the attempt ends `ChatGPT issued no client for watane.` and writes
nothing. Once an issued client id is kept, every later sign-in, the exchange and
every refresh send it as `client_id` (no `agent_name_hint`, no
`ext_agent_host_id`), and listen on any free port. A later callback that carries
another `client_id` ends the attempt `ChatGPT answered for another client.` and
writes nothing; one with none uses the kept id. The issued id belongs to the
ChatGPT account that registered it (`sub`): an ID token for another `sub` ends
the attempt `the ID token did not check: another ChatGPT account` (one ChatGPT
account per install, a known limit). On a registration the callback's `client_id` is
only a claim: when the token endpoint answers the exchange 400 or 401 with the JSON
`error` `invalid_client` (RFC 6749 5.2; no other field of the body is read), the attempt ends
`ChatGPT answered for another client.` too, and the file stays as it was (absent, or
byte for byte): no issued id is kept. Any other refusal of the exchange keeps its generic
cause, also on a registration.

1. **Start** (`chatgpt_sign_in`, one attempt at a time; a second call while one
   runs is `unavailable`). The app reads OpenAI's discovery document (the
   issuer, authorization, token and JWKS endpoints, from one issuer constant)
   and listens on `127.0.0.1` (never `localhost`), for one request, on the port
   above. The redirect URI is `http://127.0.0.1:<port>/auth/callback`
   (`CALLBACK_PATH`, the exact path OpenAI requires); the listener answers nothing else (404) and closes after the
   first matching request or after 5 minutes. `state`, `nonce` and PKCE, not
   the path, make the answer this attempt's own.
2. **Request.** The authorization URL carries `response_type=code`, the client
   id and, for a registration, the two fields above, the redirect URI, the
   scopes of `SCOPES` in `chatgpt.rs` (`openid profile email offline_access
   resource.invoke chatgpt.tokens.use.direct`; a scope outside that constant is
   never sent), `resource=https://api.openai.com/v1` (`RESOURCE`),
   `code_challenge` (the SHA-256 of a 32-byte random `code_verifier`),
   `code_challenge_method=S256`, and a random `state` and `nonce` of 16 bytes
   each. The app opens it in the participant's browser with `open::that`, from
   Rust.
3. **Answer.** The listener takes the query of the one matching request,
   closes, and answers it with a plain page once the outcome of the whole
   attempt is known (after steps 4 to 6; the page waits at most as long as
   the attempt, whose exchange and JWKS requests have their own timeouts, and
   a browser that has gone away does not fail the attempt). It accepts the
   answer only when `state` equals the random value (compared in constant
   time), `code` is present and the `client_id` rule above holds. The page
   says `You can return to watane.` only when the attempt succeeded through
   step 6; for any other end (`error`, another `state`, another client, no
   code, and also a failure of step 4, 5 or 6) it says `Sign-in did not
   finish. Return to watane to see why.`, never a cause. Settings shows the
   cause. `error` ends the attempt
   `sign-in refused: <error>` (`access_denied` when the participant does not
   allow watane). It does not log the query.
   Known limit: a client that half-closes immediately after sending the
   callback can leave sign-in waiting until its timeout (`hyper` HTTP/1 has
   `half_close=false`).
4. **Exchange.** The app posts `grant_type=authorization_code`, the code, the
   redirect URI, the client id (issued, or the one of this callback),
   `resource` and the `code_verifier` to the token endpoint (`https`, no
   redirects, 15 s). The answer must hold `access_token`, `refresh_token`,
   `id_token` and `scope`; a `scope` without `chatgpt.tokens.use.direct` ends
   the attempt `ChatGPT did not allow watane to use your plan.` and writes
   nothing (the account is not signed in). Discovery, token and JWKS response
   bodies each have a 1 MiB limit after content decoding. An oversized
   body is `bad_input`.
5. **Check.** The ID token is checked against the JWKS of the issuer: the
   signature (RS256, the key named by `kid`; the JWKS is fetched again once
   when the `kid` is unknown), `iss` equal to the issuer, `aud` equal to the
   client id of step 4, `exp` ahead (60 s of leeway), `nonce` equal to the
   random value, and `sub` non-empty and as in Registration. Any failure ends
   the attempt `the ID token did not check: <cause>` and writes nothing; the
   causes include `the subject was empty`. The plan comes from the verified
   claims only: `chatgpt_plan_type` of the claim object
   `https://api.openai.com/auth`. It is display only and optional: a token
   with no auth object, no `chatgpt_plan_type` or an empty one signs in with
   no plan (`plan` `null` in the view model and in `chatgpt_sign_in`). Then,
   after every check passed, the app prints one stderr line (the local log,
   section 1) naming the keys of the claims and of the auth object, sorted,
   never a value; a failed attempt prints none. Accepted risk :
   the claim names come from the issuer's signed token, so a compromised
   issuer could put sensitive text in a claim name and it would reach this
   local log; no attacker of the Agent layer boundary short of the issuer
   controls those names.
6. **Keep.** `<home>/app/accounts/openai.json`, mode 0600, written to
   `openai.json.tmp` with that mode, `sync_all`, renamed over, the folder
   synced, as `<home>/app/main` and host's `installed.json` are
   (host 3.3). `<home>/app/accounts/` is 0700. The registration fields and
   the tokens are written together, once, after steps 3 to 5 all passed.

```json
{ "version": 2, "host_id": "urn:uuid:...", "client_id": "oaiapp_...", "sub": "...",
  "tokens": { "access_token": "...", "refresh_token": "...",
              "expires_at": 1795305600000, "plan": "plus" } }
```

`plan` is left out of `tokens` when the ID token carried none.

After a refused refresh the file reads
`{ "version": 2, "host_id": "...", "client_id": "...", "sub": "...", "tokens": null,
"signed_out": "refused" }`.

`expires_at` is ms since the Unix epoch, from the token answer. `tokens` is
`null` when signed out; `signed_out` is optional, `"refused"` only, written with
`tokens: null` by a refresh the issuer refused and by nothing else (a sign-out
and a sign-in write none; a file without it reads as before). The registration (`host_id`, `client_id`, `sub`) outlives
a sign-out. A file with an unknown `version` (also a version 1 file of an
earlier watane, which has no registration), bad JSON or a mode wider than 0600
is not used: the account reads `Not signed in` and the cause shows in Settings
once (the file is never read by any other part); the next sign-in is a
registration and replaces it.

**Refresh.** `AccountSource::openai_token` returns the access token when
`expires_at` is more than 60 s ahead. Otherwise one refresh runs under one
`tokio::sync::Mutex` of the app: after taking it, the call reads the file
again, and when another call already refreshed, it returns that token; else
it reads the discovery document and posts `grant_type=refresh_token`, the
refresh token, the issued client id and `resource` to its token endpoint,
checks nothing more than the answer's shape (a refresh answer has no ID token
to check), writes the new file as above before it returns the token, and keeps
the old refresh token when the answer holds none (OpenAI rotates it: the new one
replaces the old). So two calls never refresh twice and never use a refresh
token twice. A refresh the issuer refuses (`invalid_grant`) sets `tokens` to
`null` and `signed_out` to `"refused"`, and the account reads `Signed out: OpenAI no
longer accepts this sign-in. Sign in again.` until the next sign-in or sign-out, also
after the app restarts; the call returns `AccountError::NoAccount`. A network error
keeps the file and fails that call only, with the error `unavailable` (never
`no-account`, which means no sign-in): the call returns host's `AccountError::Unavailable(<cause>)`, and the host ends that stream `failed("account unavailable: <m>")` (host 19.4).
A mod reads `<cause>` (it is in the stream's outcome), so it names only the kind of failure (a
fixed text such as `network error`, `timeout` or `issuer status 503`): never a token, a response
body or a header of the token endpoint (RISK).

> For a mod on `watane:host@0.1.0` the code ends the stream as this section says.
> Under `watane:host@0.2.0`, a refresh that fails ends the pending `accounts.send` of the `openai` account
> with its error (`failed("account unavailable: <m>")` or `no-account`, as host 19.4 and 19.8 map it); the future of that send
> resolves with the error, and no stream remains (`spec/design/S434.md` 1.3).

**Sign out** (`chatgpt_sign_out`): the app writes the file with `tokens: null`
(and deletes `openai.json.tmp`), then tells the host that the account changed with
`Host::account_changed(&Account::OpenAi)` (host 19.4), and the host ends every
live request that used it. The refresh token is not revoked at OpenAI (no endpoint
is called). A sign-in over a signed-in account replaces the file after the
checks of steps 3 to 5.

**`AccountSource`.** `openai_token()` as above (`no-app` is the host's own
answer when `Confirm::accounts` gives none; `AccountError::NoAccount`, which the host
turns into `no-account`, when there is no file or `tokens` is `null`). The app hands out a token only to the host in process. No
command returns it, no `Status` field holds it, and `status.chatgpt` is
`{signedIn, plan, error}` (strings only, no token, no client or host id). The
token reaches OpenAI only through host 19.4's `openai` account, which is bound
to `POST https://api.openai.com/v1/responses` and `GET
https://api.openai.com/v1/models`; this section widens nothing there.

### 19.2 Consent words and where consents live

The ephemeral profile questions of agentic-harness TECHNICAL 2.1, 8 and 15
use the same consent window. `AgentWhat` has
`ProfileManager { code }`, `ProfileAccess { client, profile, reach }` and
`ProfileChange { profile, text: Option<String> }`; `None` is removal.
The host supplies the code from the bound page connection, resolves the
installed client, and supplies the profile and plain text. The app names the
kernel and client from the installed mods (`page` is "the agent console") and
sets all question text through `textContent`. Their questions are:

| Kind | Question |
|---|---|
| Manager | `Open {kernel}'s profile manager with the code {code}? Grant it only if your manager window shows {code}. It shows your agent profiles and which mods may use them. Each change asks you here.` |
| Access | `Let {client} start agents with {kernel}'s profile "{profile}"? It can: {reach}` |
| Store | `Save {kernel}'s profile "{profile}"? It can: {text}` |
| Remove | `Delete {kernel}'s profile "{profile}"?` |

The host keeps no profile consent in `installed.json`. A granted manager
question leaves a lease open until the participant chooses **End**, the page
connection closes, or 30 minutes pass. The app's End action asks the host to
close that lease, never writes a profile or a permission itself.

The three persistent workspace, account and toolset consents of
agentic-harness 8 are asked by the host and kept by the host, with the grants
of the origin client (host 19.7, `Consent`,
`installed.json`, host 3.3). The app owns their words and the consent view, nothing else: it
stores no consent.

`Request::Agent { what: AgentWhat, origin: Asker }` (6.2) covers the three
persistent consent kinds and the ephemeral profile questions above.
For persistent consents, `AgentWhat` is `Workspace { folder, profile, provider }`,
`Account` (always `openai`) or `Toolset { name, functions }`; `origin` is the origin client (the
page's mod, or the mod of the handle), named as an asker is (17.4), never from
a mod's arguments. The app fills it from host's `ConsentRequest` (host 19.7):
`origin` is `<origin>`; `via` is `<provider>`; `Consent::Workspace { folder, .. }`
gives `<folder>`; `profile` gives `<profile>`; `functions` gives `<functions>`;
`Consent::Account { account, .. }` is `openai`; `Consent::Toolset { toolset, .. }`
is the toolset `name`. The words, `words::agent_consent`, exactly:

| `what` | Title | Question |
|---|---|---|
| `Workspace` | `Agents in a folder` | `Let <origin> have agents work in <folder> (<profile>, through <provider>)?` |
| `Account` | `Your ChatGPT plan` | `Let <origin> use your ChatGPT plan?` |
| `Toolset` | `Tools for agents` | `Let <origin>'s agents call: <functions>?` |

`<provider>` is the mod named by `via`, written as a provider is (section 4).
`<profile>` is `ConsentRequest.profile`, the launch's `profile` (host 19.3);
when it is absent (`None`) the words are `Let <origin> have agents work in
<folder> (through <provider>)?`, with no profile and no comma. `<origin>` is `<name> (local)` for a local mod and `<name> by <party>` for a
published one (section 4). `<folder>` is the folder as the host resolved it.
`<functions>` is the toolset's calls by their MCP tool names (the names of
`tools_list`, 7), separated by `, `, in the order of the toolset, every one of
them: the host stores every name the question covers, so the participant sees
every name before `Approve` (V5, HOST-F-75). Each name is
set with `textContent`; a long list wraps or scrolls in the view, it is never cut. The page shows
the question first, then `Approve` and `Deny` as for any request (6.3): the
800 ms gate, the focus on `Deny`, no form. The request takes only `Approve`
with no `withheld` and no choice, or `Deny` (`WrongAnswer` otherwise), as
`Manage` does (17.4); it has no stop button, because the asker is not a
manager.

`Request::Agent` is JSON `{"kind":"agent","what":AgentWhat,"origin":Asker}`.
For persistent consents `AgentWhat` serializes as `{"kind":"workspace","folder":..,"profile":..|null,"provider":..}`,
`{"kind":"account"}` or `{"kind":"toolset","name":..,"functions":[..]}`.
Profile questions serialize as `{"kind":"profile_manager","code":..}`,
`{"kind":"profile_access","client":..,"profile":..,"reach":..}` or
`{"kind":"profile_change","profile":..,"text":..|null}`.
`consent_get` adds `title` and `question` (the words above, written once in Rust)
to the view of an `agent` request, and the page sets both with `textContent`.

> For a mod on `watane:host@0.1.0` the code does what the paragraph before says.
> Under `watane:host@0.2.0`, a start that needs a consent returns at once, as every start does
> (`spec/design/S434.md` 1.3): its `progress` stream tells `consent-pending(what)`
> once, and its future resolves with the start's result when the person
> answers, or with `consent-refused(what)` after a `Deny`. `HostConfirm::consent`
> is unchanged: it posts the request and answers the future the host holds. A
> consent wait has no 10-second limit and no call deadline; the 600 s of the
> consent view is the only bound (APP-F-18). HOST-F-68 holds: when the consent
> is withdrawn, the host's fences (`spec/design/S434.md`, The model, item 2)
> end the wait, drop the future the app holds, and no item reaches a consumer
> after the withdrawal.

**No call waits.** The host asks through `Confirm::consent` (host 12.1,
19.7; one method for the three persistent consents and the ephemeral profile
questions), and the call that needed it has already returned (host 7: a request is applied after
its call commits). The app therefore only answers the future the host holds:
`HostConfirm::consent` posts the request to the broker and awaits the answer on
the app runtime, as `manage` does (17.3), and drops it when the host drops the
future (the consent was withdrawn, or the stream ended). The consent view is
the same one-at-a-time queue (APP-F-17); a request with no answer in 600 s,
a closed view or a quit is `Deny` (APP-F-18). A `Deny` is `ConsentAnswer::Refused` and keeps nothing, an `Approve` is
`ConsentAnswer::Granted`, so the same ask after a `Deny` comes again next time (the requester sees `consent-refused {what}`).
While a request waits, the host has told its requester `consent-pending
{what}` once (host 19.7; in 0.2.0 on the `progress` stream of the start, at
most once); the app does not tell it.

**Persistent consents shown and withdrawn.** `ModView` gains `consents: [ConsentLine]`, where
`ConsentLine { key, kind, text }`; `kind` is `workspace`, `account` or
`toolset`, `text` is the question above for the mod itself (`Let <mod> ...`
with the mod's own name as the host lists it), and `key` is the `what` text of host's `Consent`
(`workspace:<via>:<folder>`, `account:<via>:openai`, `toolset:<name>`, host 19.7; `<via>` the
provider's identity, so two providers in one folder are two lines, each naming its provider). The details of 5.3.4 show them in a group
`Agents` after the grants, each with the same switch as a grant, without the
give-back: a withdrawn consent is not given back, because a consent exists only
as an answer; the row disappears and the next ask goes to the consent view.
`consent_withdraw({local, key})` parses `key` with `Consent::parse` and calls
`Host::withdraw_consent(&LocalName, &Consent)` (host 19.7), which
ends the streams and closes the handles that depend on it
(agentic-harness 8). The consent view of 6 keeps no copy.

> For a mod on `watane:host@0.1.0` the code ends streams. Under
> `watane:host@0.2.0`, the host's fences end
> what depends on the consent: a start waiting for it, a `session` or
> `toolset` resource, and a pipe (`spec/design/S434.md`, The model, item 2).
> No item reaches a consumer after the withdrawal (HOST-F-68).

**Plan line.** `PlanMod` gains `agents_via: Vec<String>`: the providers (as
section 4 names them) that a mod's call links reach when that provider holds
`Grant::ClaudeCode` or `Grant::ClaudeCodeShell`, set by the app from the
plan's links (host 4.5, 4.6). When it is not empty, the install block of 6.3
adds one line per provider, after the `uses` lines: `Uses Claude Code through
<provider>.` The line holds for every requester.

**Grant words.** The two rows of section 4, in this order after `manage`.
`GrantKind` gains `ClaudeCode` and `ClaudeCodeShell`; `GrantLine.key` is
`claude-code` and `claude-code-shell` (pkg 5.1). `short` is `text` itself for
both (no interface name or provider in them). The details switch withdraws and
gives them back like any grant (`grant_withdraw`, `grant_give`); a withdrawal
ends the mod's agent streams (host 19.3).

> For a mod on `watane:host@0.1.0` the code ends the mod's agent streams.
> Under `watane:host@0.2.0`, a withdrawal ends the mod's `session` resources and pending starts by fences.

### 19.3 The `claude` binary setting

Settings gets a group `Claude Code` (5.3) with the path of the program, or
`No program chosen`, the buttons `Choose…` and `Clear`, and one status line.

- **Picking.** `claude_binary_pick` opens the native file dialog from Rust
  (`tauri-plugin-dialog`, as for folders; no plugin permission, section 14),
  for a file. The path is made absolute and canonical (symlinks followed once,
  so the stored path names the file that was checked).
- **Checks** before anything is stored, on the app's blocking runtime: the path
  is a regular file with an execute bit; then the app runs `<path> --version`
  (arguments exactly that; stdin null; environment of agentic-harness 4.4:
  `HOME`, `USER`, `LOGNAME`, `LANG`, `LC_*`, `TMPDIR`, `SHELL`, a fixed `PATH`;
  5 s, then the process group is killed) and reads the first dotted version
  `X.Y.Z` of its first output line. The minimum is `MIN_CLAUDE = 2.1.295`
  (agentic-harness 4.4: the first version with `hook_on_failure_supported` and
  the protected-path symlink fixes), a constant that follows that section.
  Versions compare by numbers, not text; a pre-release suffix is ignored.
  Failures, in words (`words::claude_binary`):
  `<path> is not a program you can run.`;
  `<path> did not answer --version.` (also on timeout);
  `Claude Code <found> is too old; watane needs <need> or later.`
  Nothing is stored after a failure and an earlier choice stays.
- **Storing.** `<home>/app/claude.json`, `{"version":1,"path":"<abs path>"}`,
  0600, atomic as in 19.1. `claude_binary_clear` deletes it.
  `status.claude` is `{path, version}` or `null`; the line reads `Claude Code
  <version>` beside the path. The app checks the version once per app process
  when it first reads a saved choice. If the program cannot be checked,
  Settings keeps its path and makes Clear available. `version` is then null
  and `error` gives the cause.
- **What the host gets.** `AccountSource::claude_binary()` returns the stored
  path, or `AccountError::NoAccount` when none is stored (the host's `no-binary` outcome,
  agentic-harness 12, follows). The app does not recheck the version at each
  call; the host's `initialize` answer decides at each run (agentic-harness
  4.4) and a mismatch is its `version {found, need}`. A stored path whose file
  is gone is returned as it is: the host's spawn fails `no-binary`.
- A mod never reaches the setting: `claude_binary_pick` and `_clear` are
  commands of `main` only (19.5), and the path is in no `ModView`.

### 19.4 The judge key on a manager page

The key of a checked provider's judge is entered on the page that the manager
shows for that provider, never in the provider's own page (agentic-harness 5;
N10).

- **Which mods.** One eligibility rule (D005), with `granted_http`
  (the mod holds at least one `Http` grant), `declared_judge` (its installed
  `mod.toml` has `judge = true`, pkg 4.2, read with `Mod::judge`),
  `granted_claude` (it holds `Grant::ClaudeCode` or `Grant::ClaudeCodeShell`)
  and `kept_key` (a key file exists for it). The mark is
  for the one mod that keeps the judge key (pkg 4.2, D005); a mod that uses a judge calls that mod's interface with a
  `Call` grant and gets no section of its own:
  `can_enter_or_replace = granted_http && (declared_judge || granted_claude)`;
  `show_section = kept_key || can_enter_or_replace`. `judge_set` checks the
  same `can_enter_or_replace` before it stores a key; when it fails, the
  error is `bad_input` `This mod cannot use a judge key: it needs <missing>.`,
  with `<missing>` the list of Showing below. A `judge` key that is
  absent or `false` is no declaration; it revokes nothing: an update that
  drops the mark deletes no kept key, and the section stays while the key is
  kept. `ModView.judge` is `null` when `show_section` is false. Otherwise it
  is `{kept: bool, origin: string | null, hosts: [string], declared: bool}`:
  whether a key is kept, its origin when it is, the granted `Http` hosts when
  `can_enter_or_replace` holds (else empty), and `declared_judge`. An empty
  `hosts` list means the page offers removal only.
  Reader compatibility: an app or a `watane-dev` that does not know the
  `judge` key refuses a `mod.toml` with it (unknown key, pkg 4.2).
  The section sits in the details of 5.3.4, after `Agents`, headed `Judge key`.
- **Entering.** Two fields, `Judge origin` (text, `https://host[:port]`) and
  `Key` (password type, `autocomplete=off`), and the button `Save key`. The
  origin field starts empty: it is never filled from the provider's state,
  its page, its plan or its `Http` grants. The editor shows
  `Enter a judge origin.` when the origin is empty and
  `Checking origin…` while an entered origin is parsed. A valid, permitted
  origin shows `The key will go only to <origin>.` (`words::judge_origin`).
  An empty key with a valid, permitted origin shows `Enter a judge key.`
  An invalid origin shows `Enter an HTTPS origin such as https://judge.example.
  Leave out the username, any trailing dot in the host, and any path, query
  or fragment.` If the check itself fails without a message, the editor
  shows `Could not check the judge origin.`
  The list of granted addresses is shown as
  `This mod can reach: <hosts>.` An origin whose address does not match
  that list shows `This mod cannot reach <origin>. Choose one of the
  addresses this mod can reach (<hosts>). The port must match too.` (The
  section's words say "this mod", since a judge mod need not be a
  Claude Code provider.)
  `Save key` is disabled until the origin and key are both ready.
- **Origin parse.** One parse, the one host 19.4 uses for the same check:
  scheme `https`, no userinfo, no path other than a lone trailing `/` (any other path, a query or a
  fragment is refused), a lower-cased host, and a port of 443 omitted from the
  text. A trailing dot in the host is refused. The stored origin is the
  canonical text (agentic-harness 5).
  The app applies no rule of its own: for the
  page's line and for `judge_set` it calls `watane_host::judge_origin(text)`
  (host 19.4). The editor displays the host's error message or shows the
  canonical origin with `words::judge_origin`. The host parses the stored origin again at
  each binding check (host 19.4), so the app's parse decides only what is
  shown and stored, never where a key goes.
- **Storing.** `judge_set({local, key, origin})` stores
  `<home>/app/accounts/judge/<provider mod id>.json`, 0600 (the folder 0700),
  atomic as in 19.1:

  ```json
  { "version": 1, "key": "...", "origin": "https://judge.example" }
  ```

  `<provider mod id>` is the provider's identity as host's `caller.identity()`
  gives it (`<publisher>/<slug>`, `local/<slug>` for a local mod), written as the
  host writes it, and made a file name by replacing `/` with `__` (the
  publisher fingerprint and the slug hold no `_`). The key is never trimmed
  inside, only at its ends, at most 4 KiB; an empty key is `bad_input`. A second
  `Save key` replaces the file. Entering the key is the participant's consent for
  that provider and origin: no consent request is asked (agentic-harness 8).
- **Showing.** The page shows `A key is kept for <origin>.` and `Remove key`
  even after a grant is withdrawn. It also shows `Replace key` when
  `can_enter_or_replace` holds. Otherwise the page
  shows `To replace the key, this mod needs <missing>.` It
  lists only what the eligibility rule misses, joined with ` and `: `a judge
  mark (judge = true in its mod.toml) or permission to use Claude Code` when
  both `declared` and `granted_claude` are false, then `permission to
  connect to a judge` when `granted_http` is false. For a mod with
  `declared` true, only `permission to connect to a judge` can be missing.
  `ModView.judge` holds `kept`, `origin`, `hosts` and `declared`. When
  `can_enter_or_replace` holds but `hosts` is empty, it shows `No judge
  address is available for this mod.`
  Commands and views keep the key private.
- **Removing.** `judge_remove({local})` deletes the file, then tells the host
  that the account changed with `Host::account_changed(&Account::Judge {
  provider })` (host 19.4). The host ends the provider's live judge requests.
  The notice is sent also when no file existed. A replacement sends the same
  notice after publishing the new key.

  > For a mod on `watane:host@0.1.0` the code ends judge streams. Under
  > `watane:host@0.2.0` the judge's request leaves through `accounts.send`
  > with the account `judge` (`spec/design/S434.md` 1.3, section 5); the notice ends the
  > pending sends of that account by a fence, and the host adds the key only
  > for the entered origin as today.
- **Uninstalling.** `mod_remove` of a mod that has a key file deletes it before
  it calls `host.remove` (the order of APP-F-11), with the same notice; a
  later mod with the same identity starts with no key. Startup also cleans up
  orphaned files. The next start deletes each file of
  `<home>/app/accounts/judge/` whose identity no installed mod has
  (startup step 6.1). The cleanup
  fails closed: a `judge` folder with a mode wider than 0700, or an I/O error
  in the cleanup, fails step 6.1 and the app starts failed (APP-F-2). Only a
  local program of the same user can cause it.
- **`AccountSource::judge(provider)`** returns the stored `{key, origin}` for
  that exact identity, or `AccountError::NoAccount`; it never matches by prefix or
  case-folding. A file whose `origin` field does not parse again by `watane_host::judge_origin`, or a mode wider than 0600, is `AccountError::NoAccount`.

### 19.5 Commands

In section 7, window `main`. Each records no secret in the driver
log (the arguments `key` of `judge_set` are logged as `<redacted>`).

| Command | Arguments | Result |
|---|---|---|
| `chatgpt_sign_in` | none | `{plan}` (`null` when the ID token carried none) after the whole flow (the call stays open until it ends, at most 5 minutes) |
| `chatgpt_sign_out` | none | `null` |
| `claude_binary_pick` | none | `{path, version}`, or `null` when the dialog is cancelled |
| `claude_binary_clear` | none | `null` |
| `judge_origin` | `origin` | `{origin, text}` for the manager input, or `bad_request` |
| `judge_set` | `local`, `key`, `origin` | `null` |
| `judge_remove` | `local` | `null` |
| `consent_withdraw` | `local`, `key` | `null` |

`Status` gains `chatgpt: {signedIn, plan, error}` and `claude: {path, version, error?} |
null` (19.3). The shared origin parse returns `bad_request`. Other failed input
checks use `bad_input`, an unreachable OpenAI is `unavailable`, and an I/O
error is `io`. `build.rs` and
`capabilities/main.json` list these commands (section 14).

### 19.6 Tests

Stand-ins, all on loopback and built in `tests/support/`: an **issuer** (a tiny
OIDC server with a discovery document, an authorization endpoint that redirects
at once with `code`, the request's `state` and, for `dynamic_agent_client`, an
issued `oaiapp_...` client id, a token endpoint that answers `scope` and serves
refreshes with a rotated refresh token, and a JWKS with one RSA test key it
signs ID tokens with; it logs each request's form and query, and can be told to
leave out `chatgpt.tokens.use.direct`, answer `access_denied`, issue another or
no client id, or refuse a refresh with `invalid_grant`) whose URL the app reads from
`WATANE_APP_OPENAI_ISSUER`, honoured only with feature `driver` (a release has
the constant, section 10); the browser is replaced by the driver op
`open_url` (the app's `open::that` call goes to the driver's log and the test
follows the URL with `reqwest`), also only with `driver`; a **fake `claude`**
for `--version` only (a shell script that prints a version; dev's `fake-claude`
of dev 18 is used from the real run); and dev's `ScriptedResponses` with its
judge origin for the judge key (dev 18), for APP-S-65.

| Test | Checks | Oracle |
|---|---|---|
| `accounts::tests` | the three file writes are atomic (a killed `.tmp` leaves the old file) and 0600/0700; an unknown `version`, bad JSON or a wide mode is not used; `judge` matches the identity exactly (`local/x` is not `x`; case and prefix differ); the file name of an identity | the files read with `std::fs` |
| `chatgpt::tests` | the authorization URL holds the SHA-256 challenge of the verifier, `state`, `nonce`, `resource`, only the scopes of `SCOPES`, and the registration fields exactly when no client id is kept; the redirect is `http://127.0.0.1:<port>/auth/callback`; the listener refuses another path, a wrong `state` and a second request; a tampered ID token, a wrong `iss`, `aud` or `nonce`, an expired one and an `alg` other than RS256 each fail the check and write nothing; a refresh holds the lock: two concurrent calls make one refresh request | the issuer stand-in's request log, the file |
| `claude_bin::tests` | the version parse and comparison (`2.1.295` ok, `2.1.9` too old, `2.2.0` ok, `10.0.0` ok, a suffix ignored); a timeout kills the process group; each failure's words | literal strings |
| `words::tests` | `words::agent_consent` for each `what`; the two grant rows; `grant_short` of both; the map of `watane_host::judge_origin`'s result to the page line: accepted (a lone trailing `/`, upper case, port 443) and refused (another path, a query, a fragment, userinfo, `http`, trailing dot) origins | literal strings |
| `consent::tests` | `Agent` takes `Approve` with no withheld and no choice, or `Deny`; `stop` is `WrongAnswer` | the answers submitted |
| `tests/it/gui_shell.rs` | through the driver's `ask`: an `agent` request of each `what` shows its title and question, hostile folder, origin and function names as text, and no stop button; an install with `agents_via` shows `Uses Claude Code through <provider>.` | `eval` of the consent DOM text |
| `tests/it/agent.rs` | APP-S-54 to APP-S-68 | below; APP-S-58 and APP-S-60 run on the real host with host's fixtures `claude` (copied with a page added) and `claude-front` and host's shell script `fake-claude`, chosen through `claude_binary_pick` |

Scenarios of `tests/it/agent.rs`:

- **APP-S-54 Sign in** (APP-F-80). With the issuer stand-in, a first
  `chatgpt_sign_in` is a registration (the stand-in saw `dynamic_agent_client`,
  `agent_name_hint` and a `urn:uuid:` host id) and ends with the plan of the ID
  token; `openai.json` exists, mode 0600, version 2, holds the tokens, the
  issued client id and the host id; `status.chatgpt.signedIn` is true and no
  field of `status` holds a token, the client id or the host id. A second
  sign-in sends the issued client id, no registration fields, and keeps the
  host id.
- **APP-S-56 Refresh serialised** (APP-F-80). With an `expires_at` 30 s ahead, eight
  concurrent `openai_token()` calls return the new token and the token endpoint
  saw one refresh request, with the issued client id and `resource`; the file
  holds the rotated refresh token; with the issuer answering `invalid_grant`,
  `tokens` is `null`, the status reads the signed-out line and the call is
  `no-account`.
- **APP-S-57 Sign out** (APP-F-81). After APP-S-54, `chatgpt_sign_out` leaves a file
  with `tokens: null` that keeps the client id and host id; `openai_token()`
  is `no-account`; the host was told once with `Account::OpenAi` (a host test
  double of `Host::account_changed`, host 19.4).
- **APP-S-58 A consent for an agent** (APP-F-82). The words of 19.2 for a workspace,
  the account and a toolset, through the host's `Confirm::consent` double with
  the call returning before the view is answered; deny, a closed view and a
  quit answer `Deny` and keep nothing; the same ask shows the view again.
- **APP-S-60 Consents in the details** (APP-F-83, APP-F-84). After APP-S-58 approved, the
  details of the mod show the consent line and its switch, and the grant rows
  of section 4 for a mod holding both grants; `consent_withdraw` removes the line,
  the host's list agrees, and the next ask shows the view; the plan of a
  consumer of a Claude Code provider shows `Uses Claude Code through
  <provider>.`.
- **APP-S-61 Too old** (APP-F-85). A stand-in `claude` printing `2.1.294` is refused
  with the words of 19.3 and nothing is stored; one printing `2.1.295` is
  stored; `AccountSource::claude_binary()` returns its canonical path.
- **APP-S-62 Not a program** (APP-F-85). A non-executable file, a script that exits
  at once, and a script that sleeps past 5 s each give their words; the
  stored choice does not change.
- **APP-S-63 Judge key** (APP-F-86). The checked provider fixture's details show the
  `Judge key` section with empty fields; the parsed origin line shows under
  the key before saving; a typed `https://Judge.example:443/` and `https://Judge.example:443` each show
  `https://judge.example`, and `https://judge.example/v1` is refused for its path;
  after `Save key` the file exists, 0600, and `judge(<id>)` returns it. After
  withdrawing Claude Code, the page still shows the origin and `Remove key`.
  Removing the key then deletes the file and the section disappears.
- **APP-S-63b Judge key for a declared judge** (APP-F-86). A fixture mod
  that imports `https-stream` (`watane:host@0.1.0`; under 0.2.0 it
  sends with `accounts.send`) but no Claude Code interface, with
  `judge = true` and `[http] hosts = ["judge.test"]`, shows the `Judge key`
  section with empty fields. Two states without `Http` differ: with a kept
  key and `Http` withdrawn, the section stays, shows the origin and `Remove
  key`, and names only `permission to connect to a judge` as missing; with
  no `Http` grant and no key, there is no section. The same fixture without
  the mark, with `Http` and no key, shows no section, and `judge_set` on it
  is refused with no file written. The judged request is checked in process
  (the app's window build cannot route `judge.test`): after `save_judge`
  against dev's `ScriptedResponses` judge origin (19.9 of host), one `POST`
  with `account: "judge"` from the same component reaches the scripted judge
  with `Authorization: Bearer <key>`, added by the host; the mod's views
  never hold the key.
- **APP-S-64 Never prefilled** (APP-F-86). A provider whose state and `Http`
  grants name `https://judge.example` still shows an empty origin field; the
  fixture's page cannot change it (it has no command, section 14).
- **APP-S-65 Removed** (APP-F-86). With a live judge stream against dev's
  `ScriptedResponses` judge origin, `judge_remove` deletes the file, the host is
  told, the stream ends, and the stand-in counts no further request.
- **APP-S-66 Uninstall** (APP-F-86). `mod_remove` of the provider deletes its key
  file before the host call; a reinstall shows `kept` false; a stray file of
  no installed mod is deleted at the next start.
- **APP-S-67 No mod sees it** (APP-F-87). The page of the `claude` fixture of APP-S-58
  calls `status` and each command of 19.5 through the invoke bridge it can
  reach: each is refused and the driver log records no command under the mod
  window. The hostile fixture's report (section 11) does not call the commands
  of 19.5. That `Status` holds no token is `accounts::tests` and APP-S-54; that no
  `ModView` holds a judge key is APP-S-63 and APP-S-63b, and that no driver log entry
  does is APP-S-63. No test checks events, or that the account folder is served at
  no mod origin or `/api/` route.
- **APP-S-68 Wrong sign-in** (APP-F-80). The issuer stand-in answers with a wrong
  `state`, then with an ID token for another `aud`, then another `nonce`, then
  a grant without `chatgpt.tokens.use.direct`, then `access_denied`, then a
  registration callback with no issued client id, and (after a good sign-in)
  a callback with another client id: each attempt fails with its words, shown
  in Settings, and the file is unchanged (none written on the first sign-in).
- An account file of version 1 reads `Not signed in` with its cause, and the
  next sign-in is a registration that replaces it.

### 19.8 Security properties

| Property | Enforced by | Test |
|---|---|---|
| No mod sees a credential | the sign-in, the key and the path are in app files and reach the host only through `AccountSource`, in process; no command returns a token or a key; `Status` and `ModView` hold none; the driver log redacts `key` | APP-S-67, `accounts::tests` |
| A sign-in is the participant's own | `state`, `nonce`, PKCE; a `127.0.0.1` listener on `/auth/callback` that closes after one request; the issued client id is kept per install and a callback for another is refused; the grant of `chatgpt.tokens.use.direct` and the ID token are checked before any file is written | APP-S-54, APP-S-68, `chatgpt::tests` |
| A refresh token is used once | one `Mutex` and a re-read of the file after taking it | APP-S-56 |
| A judge key is for one provider and one origin | the file is named by the provider's identity, compared exactly; the origin is entered by the participant, parsed once, never prefilled, and the host adds the key only to it (host 19.4) | APP-S-63, APP-S-64, `accounts::tests` |
| A removed key or provider leaves no key | `judge_remove` and `mod_remove` delete the file, tell the host and end 0.1.0 judge streams and 0.2.0 pending `accounts.send` requests; start deletes strays | APP-S-65, APP-S-66 |
| The app asks, the mod does not wait | the agent consents are answered on the future the host holds; denial keeps nothing; no answer in 600 s is `Deny` (under 0.2.0 the start returns at once with `progress` and a future, and no 10 s limit applies to the wait) | APP-S-58 |
| Files are private | accounts 0700/0600, atomic writes, mode checked at read | `accounts::tests` |

## Not designed yet

None: every requirement of FUNCTIONAL has a design above.
