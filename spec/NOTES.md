# spec: notes

A record: how the project documents got here. Never cite it as a rule; `VISION.md`,
`FUNCTIONAL.md` and `TECHNICAL.md` hold the rules.

## Build order (moved from TECHNICAL section 8)

The order in which the steps of the first version and after were built. The plan (`factory/PLAN.md`) holds what is next.

| Step | Build | Done when |
|---|---|---|
| 1 Make | `pkg` (mod folder, world, grants, pack); `host` (run a mod, state, pages, toolset, preview); `dev` | J1 passes |
| 2 Run together | `host` (plan, install, links, grants, events, removal); `app` | J2 passes |
| 3 Publish | `log`; `dist` (own channel, publish folder, follow); the confirmation in `app`; `watane-dev publish` | J3 passes |
| 4 Find | `dist` (index, search, updates, withdrawals); the views in `app` | J4 passes |
| 5 Build on | `dev` (derive, depend on a release); `host` (binds); `dist` (provider bases, derived search); `app` (fetch, pick, derived view) | J5 passes |
| 6 Share on GitHub | `pkg` (`repository`); `dev` (`publish --push`, `new --from` forks the repository) | J3 and J5 pass with GitHub as the host (in tests, local git remotes and `fake-gh`, dev 15.4) |
| 7 The real world | `install` (a person can get watane: J7); then nothing new: each fake of the journeys gives way to the real thing (`factory/PLAN.md`) | J7 passes on a clean Mac; the journeys pass on real hosts and machines |
| 8 Own machines | `log` and `dist` (a keyless open; the holder methods); `net` (stage D1 of `PEERS.md`); `node` (`watane-node`); `app` (turn on, pair, devices, relay, DHT switch) | J8 passes |
| 9 Extension points | `pkg` (the event or collect rule of an outlet function); `host` (collect in the linker and the call algorithm; collect edges in the cycle check; fakes for collects in `Harness`); `dev` (collect fakes and answers in contract tests, the template text); `app` (the words of a subscription) | J9 passes |
| 10 Own manager | `pkg` (the `Manage` grant, stage 11); `host` (`watane:host/manage`, its requests to the confirmation, manage fakes in `Harness`; stage 11); `dev` (the manage fake and `manages` in contract tests; stage 13); `app` (the words of the grant and of each request, the windows a reduction closes; stage J, after stage I) | J10 passes |
| 11 Agent layer | `pkg` (two grants); `host` (interfaces of host 19, stages A1 to A5); `dev` (`fake-claude`, `ScriptedResponses`; dev 18); `app` (accounts, consents, the `claude` setting, the judge key; stage L) | the watane parts of stages A to E of agentic-harness 17 pass; J11 passes (on the real `claude` with the consent steps at stage C) |

Factory (VISION step 6) follows the agent layer. See the [draft build order](design/factory/TECHNICAL.md#6-build-order-after-this-design).

A journey test drives the real programs. A step is not done on the tests of
one subsystem alone. J1 lives in `dev/tests/`; J2, J3 and J4 live in
`app/tests/`, because they drive the app. J5 lives in `app/tests/` too.
J7 lives in `install/tests/clean_mac.sh`, because it needs a clean Mac.

## Design status per step (moved from TECHNICAL section 9)

Where each step was designed, and by which slice. The rules these paragraphs carried are in TECHNICAL section 7 (W35, W38, W44) and in the subsystem documents.

- F-RUN-17, F-RUN-18, F-INST-17 (objects between mods): designed in section 4 (objects across links); the host, pkg and app documents and the code follow in one slice, and until it merges they still describe the old rule (host 6.6 step 4). Not designed yet: the consent before a `session` is handed on, which mod's settings govern a moved `wasi:http` request (its size limits and timeouts), a `toolset` that moves, and typed streams between mods, which wait for a Wasmtime version with a generic reader (about 53 or 54; wasmtime#11161).
- F-MAKE-7 (the design guide): not designed yet. F-MAKE-8 (the agent check before install and before publishing): not designed yet; it comes after packaging and distribution work well.
- F-INST-12, F-INST-13, F-INST-16: designed in S403 (`pkg` 4.2 and 7, `host` 4.2 and 4.3, `app` 6.2 and 9.4.1); S404 builds them.
- F-INST-14: not designed yet (update settings and auditor statements); F-INST-15: startup check designed in `app` 9.5 and `dist` 4.1.1, built in S405.
- F-CONF-1 to F-CONF-5: designed in S403 (`log` 4.4, `host` 12.1, `app` 9.4.1, `dist` 4.1.1; design rationale in `spec/design/S403.md`); S405 builds them. Local entries are reserved in version 1 and built later.
- F-RUN-16: the library `watane-durable` that each workflow mod links keeps its journal in that mod's own state and resumes through its timers; every durable workflow offers the shared interface `watane:workflow@0.1.0` (`spec/design/S434.md` 4). A mod that runs other mods' workflows, for handing a running workflow between mods, comes later on the same interface.
- F-LOOK-1 and F-LOOK-4 for the app are designed (`app/TECHNICAL.md` 5.3.1 and 5.2). Not designed yet: the menu of stage I beyond its tokens, and mod windows.

Steps 1 to 3 are designed in the documents of the subsystems: the builder
allowlist and the contract test form in `dev`, the grant words in `app`,
the local name in `host`, the published folder, the link and the statement
bodies in `dist`, the backup format in `log`. These wait for their step:

Step 4 is designed (S26 draft, W20 to W23): the statements of an index,
the read set and the search in `dist/TECHNICAL.md` 4.1, 5.9 and 5.10; the
find view and `/api/search` in `app/TECHNICAL.md` 7, 8.2 and 9.6;
`watane-dev search` in `dev/TECHNICAL.md` 10.

Step 5 is designed (S32, W24 to W28): `new --from` and `add --release` in
`dev/TECHNICAL.md` 10; binds and the preview rule in `host/TECHNICAL.md`
4.2 and 4.5; provider bases, `Fetched.link` and the origin filter in
`dist/TECHNICAL.md` 5.7, 5.10 and 5.11; `/api/fetch`, the pick request, the
provider listings of a publish and the derived view in `app/TECHNICAL.md`
6, 8.1, 8.3 and 9.7.

Step 6 is designed (S40, W29, W30): the `repository` key and its grammar
in `pkg/TECHNICAL.md` 4.2 (pkg stage 8); `publish --push`, the fork of
`new --from`, their results, errors and warnings in `dev/TECHNICAL.md`
10.4 (dev stages 10 and 11). In the default suite, a local bare
repository per GitHub repository, git's own `insteadOf` rewrite of
`https://github.com/`, and `fake-gh` on `PATH` stand in (dev 15.4); J3 and
J5 each gain a journey on that stand-in (`app/tests/it/j3.rs::ac2_j3_github`,
`app/tests/it/j5.rs::ac2_j5_github`), served from a clone of the pushed site
repository. Only the opt-in `real-github` journeys reach GitHub, in
throwaway repositories they create and delete (app 11).

Step 7's first slice, installing, is designed (S50a): `install/` holds the
script, the release archive, the checksums, the Gatekeeper step, the release
workflow, upgrade and uninstall, and the clean-Mac test (`install/TECHNICAL.md`
1 to 12; build plan in 11). Linux is stated out of scope there (9).

Step 8 is designed (`PEERS.md`, `net/VISION.md`, `net/FUNCTIONAL.md`,
`net/TECHNICAL.md`; W31 to W33; S59): `node/` (the holder over `dist`, the
calls to `net`, `watane-node`; node stages 1 to 3), the keyless open in
`log/TECHNICAL.md` 5.5 (stage L6), the keyless open and the holder methods
in `dist/TECHNICAL.md` 5.12 (stage S8), and the views in
`app/TECHNICAL.md` 9.8 (stage G). W31 changes the link parser
now, before any second scheme is published.

Step 9 is designed (W34): the outlet rule in `pkg/TECHNICAL.md` 4.5; the
collect in `host/TECHNICAL.md` 4.2, 6.4, 6.6 and 9.4; fakes and answers in
`dev/TECHNICAL.md` 8.1; the grant words in `app/TECHNICAL.md` 4. It needs
nothing of steps 7 and 8, so it can be built beside them. J9 lives in
`app/tests/`.

Step 10 is designed (W35; S73): `watane:host/manage` in
`host/TECHNICAL.md` 6.4 and 6.10 (reads, reductions, requests, when they
take effect, the request table, the `catalog` page message, `Confirm::
{manage, reduced}`, `Requester::Mod`; host stage 11); the grant `Manage`
and its release encoding in `pkg/TECHNICAL.md` 4.5, 5.1 and 7.2 (pkg stage
11); the manage fake and `manages` in `dev/TECHNICAL.md` 8.1 (dev stage
13); the words, the consent requests and J10's tests in `app/TECHNICAL.md`
17 (app stage J). J10 lives in `app/tests/it/j10.rs`. The human answered
the six choices on 2026-11-16 (`host/TECHNICAL.md` 18, Q28 to Q33): a
removal that keeps the data, and an enable, are requests; a manager may
install from a channel the home does not read, after a first consent to
read its link; a manager may open or focus a page (`open-page`), never
while a consent is open; the consent view offers "Deny and stop asks
from <mod>", which withdraws `Manage`; and every party that may call a
manager uses its grant, like every grant (S82 builds Q30 to Q32).

Step 11 is designed (W38, W39; S95): the interfaces, streams, the launch of
`claude`, the accounts, the tools, the consents and the errors in
`host/TECHNICAL.md` 19 (host stages A1 to A5); the grants in
`pkg/TECHNICAL.md` 4.5, 5.1 and 7.2; the fakes in `dev/TECHNICAL.md` 18; Sign
in with ChatGPT, the consent words, the `claude` setting and the judge key in
`app/TECHNICAL.md` 19 (app stage L). Answered by the human on 2026-11-21 (host
18, Q34 to Q36): restart detection is the interface `host-info` with
`generation()` (host 19.1), `ask-resolved {by: answered}` carries `outcome`, and
the host-item rules of agentic-harness 4.5 (`ask-resolved`, `wrapped`) are in
host 19.3. The kernel and the providers are
specified and built in agentic-harness. J11 lives in `app/tests/`. It comes
before the factory (step 6) in the order of work, and numbers 11 only
because steps 7 to 10 were named first.

- F-VAULT-4 and F-VAULT-5: designed in S430 (`spec/design/S430.md`; pkg 4.2, 5.1, 7.1, 7.2; host 4.2, 6.15; app 4; dev 9); S431 builds them. F-VAULT-1 and F-VAULT-2 remain for the vault and gateway mods.

The human fixed these on 2026-12-02 (`spec/design/vault/PROPOSAL.md`, a
record): the host stays minimal, and the vault and the gateway are mods,
not watane subsystems (inferred: their own repositories). watane does not
recognise a vault or a gateway: a call to one is a `Call` grant like any
other. A gateway is a provider of an interface, so the participant picks
which one serves a mod (F-BUILD-3). A request scope is an opaque block in
the caller's `mod.toml` for an interface that it imports, carried in the
release (a new field of the release body, pkg 5.1 and 7.2), shown in the
install consent and read by that provider for its caller; pkg and the
host check only its size and form (inferred). A mod may set its own
`Authorization`, `Cookie` and `Proxy-*` headers except `Proxy-Connection` on direct `wasi:http`
requests to its granted `Http` or `HttpAny` hosts, under the same header
restriction and the `HttpAny` public-address check; the host still refuses
them on an account-bound request (the human; host 19.4). Legacy
`https-stream` retains its 0.1.0 header policy. S430 resolves the provider read as `caller.request-scope()`, an unversioned Call key, exact scope-byte consent, a 4096-byte limit and inert escaped consent text (F-APP-4). `Env { prefix }` uses a WIT import and `[env]` table; the WASI context of host 6.5 remains empty. The environment is that of the
app's process: an app started from the Finder does not see variables set
in a shell profile. A gateway with only named-host grants reaches only the hosts of its own `[http] hosts`
(pkg 4.2, at most 16), so its configuration cannot add a destination. A gateway separately approved for the S481 any-host grant can reach an HTTPS host its caller names, subject to the public-address check (host 6.8).
Once a gateway mod serves the Jev mod, a slice retires the account
`judge` (host 19.4, app 19.4) and the mark `judge = true` (pkg 4.2, app 16
Q13, dev 2.2); the account `openai` stays.

The main mod (W36) and the manager of the app are not a step: they are
app stage I (`app/TECHNICAL.md` 5.3, 5.4), with the `main` key in
`pkg/TECHNICAL.md` 4.2 (pkg stage 10).

## O-2, settled (moved from TECHNICAL section 11)

No question is open. O-2 is settled:

- O-2, settled (the human accepted `spec/design/S434.md` on 2026-12-08, C1 to C11 and H1).
  Which of watane's own mechanisms give way to the component model's async forms under TC-8:
  host streams, their ids, owner checks on streams, batches and deferral **moved** into the
  component model (futures, streams, `async func`) and into the mods' own code, with the page
  adapter and the kernel's own numbering; the byte budgets and the chain rule of requests were
  **removed** (C3, C9).
  Three mechanisms **stay** in watane, each with its requirement named under TC-8 (section 1):
  linking across mods (pipes), fences, and durable wake-up (`timers`). Durable workflows go into
  an optional **library**, `watane-durable`, with the shared interface `watane:workflow@0.1.0`,
  not into the host (section 9, F-RUN-16). System-one's start, poll and expiry become one async
  function and a durable run (`spec/design/S434.md` 5). Three host parts also stay, and are not
  among the three: the accounts, the owner checks of sessions and toolsets, and the `claude`
  launcher. Each part is built in A3 to A6 and released in R
  (`spec/design/S434.md` 6).

## What PEERS.md changed in the rest of spec/ (moved from PEERS section 11)

| Where | Change |
|---|---|
| `VISION.md` | Step 8, own machines. Nothing else: V4 holds (no endpoint on by default), V7 holds (no mod-defined kinds). |
| `FUNCTIONAL.md` | Terms, F-OWN requirements and J8 for step 8; F-QUAL-1 and F-APP-6 name own machines. |
| `TECHNICAL.md` | Subsystems `net` and `node`; W10, W13; W31 (links name a location URI read by a resolver); W32 (`net` off by default, no endpoint on); W33 (a replica holds no participant key); build order row 8; security rows. |
| `log` | A keyless open (step 8). `Log::forget` at D5. No format change. |
| `dist` | The link location is a URI with resolvers (now, W31). The holder methods and a keyless open (step 8). No new kind. |
| `host` | Reserves `<home>/net/`. |
| `app` | The views of D1: turn `net` on, pair, devices, relay, the DHT switch. |
