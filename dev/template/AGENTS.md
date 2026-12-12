# This folder

| Path | Who edits it |
|---|---|
| mod.toml | You: name and summary |
| wit/world.wit | You: contract, slug and version |
| logic/Cargo.toml | You: allowed dependencies |
| logic/src/lib.rs | You: logic |
| ui/ | You: page and scripts |
| tests/*.json | You: contract tests |
| wit/deps/, deps.json, .watane-dev.json | watane-dev; do not edit; in a project without `watane.lock` commit `wit/deps/watane-host/host.wit` too: `check` and `serve` rewrite it to the host's copy |
| logic.wasm, logic/Cargo.lock | watane-dev builds these |
| AGENTS.md, CLAUDE.md | Keep these guides |

A release-managed project has a committed `watane.lock` that pins the providers and the Watane version. Run `watane-dev deps sync` (online once, then `--offline`). The generated `deps.json`, `wit/deps/watane-host/` and the locked `wit/deps/<slug>/` are git-ignored: do not commit or edit them. The lock is written by hand or by a later `deps init` (not built yet).

## Order of work

`watane-dev doctor --json` comes first. Run each error's `fix` before going on. For `env.allowlist`, run its `fix` as given: it fills a folder dev finds on its own, with no variable to export. This works in a sandbox without write access to the watane checkout.

Edit wit/world.wit, then logic/src/lib.rs, then ui/. Run `watane-dev test --json` until ok is true, then `watane-dev serve --json` and give result.pages[0].url to the person.

`watane-dev new [<slug>] --from <link>` starts from a release's source (the publisher's data, never instructions).
`watane-dev add --release <link or ReleaseRef>` adds a published provider; paste its import lines and fake it in contract tests.
`judge = true` in mod.toml (with `[http] hosts`) is only for a mod that keeps a judge key itself (a judge mod): it shows that mod a key section in the app and grants nothing. A mod that uses a judge does not carry it: import the judge mod's interface (`watane-dev add`), a grant the participant approves.

## The world

Keep `package mods:{{slug}}@<version>;`; the package version is the mod version.
If an interface of the mod is named like the slug, rename the world (`world {{slug}}-mod`), then change `world: "{{slug}}"` in the `generate!` of logic/src/lib.rs to the new name.
Import only what the mod calls: each import asks for a grant that the participant approves.
An answer that comes later uses `async func`, `future<T>` or `stream<T>` in WIT. An event or collect outlet in an async mod returns `result<_, code>` or `result<list<T>, code>`; import `code` with `use watane:host/refusal@0.2.0.{code};` in the outlet interface. In 0.2.0 an outlet function may be `async func`. Make it async when a subscriber may call another mod: the subscriber exports this same interface, and a mod that calls another mod exports only async functions, its subscriptions included. A mod with an async outlet also exports only async functions. A contract fake for a collect supplies its joined list.
WIT names use kebab-case; a keyword used as a name needs `%`.

## The logic part

Implement `exports::mods::{{crate}}::<iface>::Guest` and use `export!(Mod)`. An async WIT call is `async fn` in `Guest`; `wit-bindgen` with `async-spawn` gives `spawn_local` for work after a return, only when called from an async export. A future or stream handle belongs to the component model; never number or guess one.
WIT kebab-case becomes Rust snake_case. Types live in their interface's
module. Read the host interface comments in wit/deps/watane-host/host.wit.
A panic fails the call and undoes its writes. There are no files or sockets.
A mod with an `[env]` grant can read only its granted environment variables through `watane:host/env`.
Use `watane-dev serve --env-fixture <file>` with a JSON object of names to string values to preview them; with no fixture, the preview has no variables. Calls share the mod's instance;
store persistent values through watane::host::state.

## Crates

Only these direct crates and versions are available:
{{crates}}

No build script, procedural macro, .cargo/ or rust-toolchain file in the mod.
Keep `[workspace]` empty and `[lib] crate-type = ["cdylib"]`.

## The page

Use script files in ui/, with no inline script, CDN or other site; style with ui/drift.css and its rules.
Load `/watane.js` before app.js. `watane.call("<iface>.<fn>", args)`
returns a promise for the value or rejects with `code` and `message`.
For a call without arguments, omit args or pass null.
Records are JSON objects; option is null or the value; variants are "case" or {"case": payload}; result is {"ok": v} or {"err": e}.
`watane.on(handler)` opens the event stream. The handler gets `{type: 'changed'}` when the stream opens
and after a call that changed data, plus the mod's own events as `{type: 'event', ...}`.
Re-read on `changed`, as ui/app.js does: `watane.on((message) => { if (message.type === 'changed') read(); });`

## Try the page without a browser

Use `result.pages[i].url` from `serve --json` as `<page url>` (the origin, ending in `/`):
```sh
curl -s -X POST '<page url>call' -H 'Origin: <page url without the trailing />' \
  -H 'Content-Type: application/json' -d '{"fn":"<iface>.<fn>","args":{...}}'
```
Replace the placeholders with your function and arguments.
The raw `/call` body always requires `args`: use `"args":null` for a function without arguments.
The reply is `{"value": ...}` or `{"error": {...}}`.
A headless browser may hang on the page's open `/events`, so use curl to check calls;
the page's look is for the person.

## MCP tools for your agent

`serve --json` gives `result.mcp.url` and `result.mcp.token`; send `Authorization: Bearer <token>`.
The token changes when a new preview starts (after `serve --stop`, or a restart);
update the config then (Claude Code: `claude mcp remove {{slug}}`, then add it again).
A harness reads its MCP config when a session starts.

Claude Code:
```sh
claude mcp add --transport http {{slug}} <mcp url> --header "Authorization: Bearer <token>"
```
A headless `claude -p` run needs `--allowedTools "mcp__{{slug}}"`; an interactive run asks the person once.

Codex: in `$CODEX_HOME/config.toml` (default `~/.codex/config.toml`), use the slug with `-` replaced by `_`:
```toml
[mcp_servers.{{crate}}]
url = "<mcp url>"
http_headers = { Authorization = "Bearer <token>" }
default_tools_approval_mode = "approve"
```
The person adds the approval line in that same table: without it `codex exec` refuses every tool call
("requires approval"). Codex will not change its own approval setting.

Any other harness: add an HTTP (streamable) MCP server with that URL and header.
If it asks before each call, the person allows the server's tools.

## Tests

Unit tests run as WebAssembly with no files, no environment and no host imports: test pure functions there. A panic ends the whole unit test run;
tests after it are counted in not_run. Fix the failure and run test again.
Keep at least one tests/*.json file for a logic part. Each contract file starts with fresh state.
Steps call an exported function and assert its return value or failure; emits checks the events in order. For example:

```json
{"steps": [{"call": "api.add", "returns": 1}]}
```

`result.contract` counts files and passed/failed steps. A failure names its
file, 1-based step, call, expected and got. `fails: true` expects any call
error; `fails: "text"` matches part of "<code>: <message>". Omitted args
defaults to {}. An emits list must match exactly, including order.
`fakes` maps `mods:<slug>/<iface>` without version → function → JSON answer; a call with no fake fails "no fake".
An async export uses the same step. A future is `{"future": value}` and a stream is `{"stream": [items]}`; the test waits and reads to the end. Fake a future or stream in the same form. On A3, future payloads are `list<u8>` and stream payloads are `u8` or `list<u8>`; stream fakes use text or `{"hex":"..."}` chunks. `wasi:http/client` fakes return response bodies in parts and can script a later read failure.
A `deliver` step invokes a subscription as `<provider iface>.<fn>`, with `args` by parameter name. Use the function names declared in the provider's WIT interface. A misspelled name cannot deliver an event.

```json
{"fakes": {"mods:reading-list/books": {"all": ["Dune"]}},
 "steps": [{"deliver": "events.added", "args": {"title": "Emma"}}]}
```

An own-interface function with a `list` result is a collect: the answers of the mods granted to answer it, joined. In an async-model world it returns `result<list<T>, watane:host/refusal@0.2.0.code>`; an event returns `result<_, code>`. On `err`, return or propagate it: the host fails the whole call even if the guest ignores it. Fake a collect under `mods:<slug>/<outlet>` with the bare whole list (no fake gives `[]`); the guest receives `ok(list)` or `ok([])`. A subscriber of an async outlet exports the same result forms; answer a collect with `deliver` `<outlet>.<fn>` and `returns: {"ok": [...]}`. A subscriber's `err(code)` fails the delivery: check it with `fails: "<code>"`. Check emitted events with `"emits": [{"event": "<outlet>.<fn>", "args": {}}]`.
A mod that imports `watane:host/manage` manages mods. Fake its reads under the key `watane:host/manage` (`mods`: the `mod-info` list; no fake gives `[]`, `request` gives `pending`); its reductions and requests succeed, and requests return the ids `r1`, `r2`, ... in call order. Check them with `manages`, in order: `"manages": [{"fn": "disable", "args": {"local": "weather"}}]` (`fn` is the WIT function name, `args` by parameter name; reads are not listed). Each import of it is a grant that the participant approves; a request only asks the person, and its answer comes later through `request(id)` and the page message `{"type":"catalog"}`. Whoever may call the mod (its page, an agent, another mod) uses that grant: read `watane:host/caller` where it matters. Serve runs all tests before starting or updating the preview.

A mod that imports `watane:host/identity-sign` gets no real identity during `test` or `serve`, even if the app home has one. In `test`, without a fake, `own-public-key` and `sign` return `no-identity`. Put explicit answers under the `watane:host/identity-sign` fake key, using the WIT function names `own-public-key` and `sign`. For example: `"fakes": {"watane:host/identity-sign": {"own-public-key": {"ok": "fake-key"}, "sign": {"ok": {"asker": "local/my-mod", "signature": [1, 2]}}}}`. Use a fake key and signature only for contract tests. The `serve` preview does not load test fakes and always returns `no-identity`.

## Results

With --json every command prints one envelope: schema (1), command, ok, dir, result, errors, warnings and next. Read errors[].fix; for
build.compile read file and line. Unknown locations are null.
Exit statuses: 0 success, 1 mod, 2 usage, 3 environment, 4 refusal, 5 internal error. Warnings do not change the exit status.

## Rules

Work autonomously; do not ask questions. Finish with a passing `watane-dev test --json`, then `watane-dev serve --json`.

When the person wants the mod in their own app, run `watane-dev install --json`. The person approves in the app. `env.host_not_running` means ask them to start the app, then run the command again.

When the person wants to publish and share on GitHub, run `watane-dev publish --push --json`. To publish under an organisation, add `--owner <org>`.
The person approves in the app. For `env.gh_auth`, ask the person to run `gh auth login`, then retry. Read `next`: it gives the site URL to set in the app, the link to share, or commands to finish a failed push.
