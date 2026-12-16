# dev home: functional specification

What the home capability of `dev` does: it runs a mod in a preview home of its own, and sends a
mod to the participant's running home: `serve`, `add`, `install`, `publish`, `search`, `new --from`
and `add --release`. It offers the other capabilities a publish to the home and the verified
package of a release.
Ids keep their `DEV-F-<n>` and `DEV-S-<n>` form, unchanged by the split; requirements that span capabilities are in
[the index](../FUNCTIONAL.md). Each `Traces:` line cites ids of `spec/FUNCTIONAL.md`.

## Terms

None beyond those of the index and `spec/FUNCTIONAL.md`.

## Requirements

### 2.5 Preview (serves V3, V5)

- **DEV-F-25** When the maker runs `serve`, dev must test the mod and its local providers, start the program `watane` (a host of `watane:host@0.2.0` that also serves mods of `0.1.0`) on a preview home of its own, install them there, and report the page address of each mod, the address of the toolset and its token. Traces: F-MAKE-4, F-AGENT-1, F-AGENT-2, J1.
- **DEV-F-26** The preview must give each mod exactly the grants that the mod declares, and must hold no identity and no data of the participant. Traces: F-MAKE-4.
- **DEV-F-27** When the maker runs `serve` while a preview of the same folder runs, dev must install the new revision in that preview and keep the data of the preview. Traces: J1.
- **DEV-F-28** When the maker runs `serve --stop`, dev must stop the preview and delete its home. Traces: F-MAKE-4.
- **DEV-F-29** If the program `watane` is missing or the preview does not start, then dev must report the cause, with the end of the preview log. Traces: F-MAKE-5, F-QUAL-3.

### 3. Run together (serves V2, V3)

- **DEV-F-31** When the maker runs `add <mod folder>`, dev must copy the WIT of that provider into the mod, record the provider in `deps.json` and its folder in a file of dev, and report the import and subscription lines that the mod can use. dev must not change `wit/world.wit`. Traces: F-RUN-5, F-RUN-6, J2.
- **DEV-F-32** If the provider is the mod itself, or the dependency makes a cycle, then dev must refuse it. Traces: F-INST-4.
- **DEV-F-33** When the maker runs `install`, dev must test the mod and its local providers, ask the running home host to install them, wait for the answer of the participant, and report it. Traces: F-INST-1, F-INST-2, F-INST-3, F-INST-4, F-AGENT-4, J2.
- **DEV-F-34** If no home host runs, then `install` and `publish` must fail and tell the maker to start the app. Traces: F-AGENT-4, F-QUAL-3.

### 4. Publish (serves V2, V3)

- **DEV-F-35** When the maker runs `publish`, dev must test the mod, pack it with its source unless the maker gives `--no-source`, send it to the running home host, and report the release or the refusal. Traces: F-PUB-2, F-PUB-4, F-AGENT-4, J3.
- **DEV-F-54** When the mod depends on a local provider with no release, `publish` must publish that provider first, and each of its own local providers before it, in one request, confirmed as F-PUB-9 says. If a provider with no release has no folder that dev knows, then `publish` must fail before it sends anything, and name the provider. Traces: F-PUB-2.

### 5. Find and build on (serves V2, V3)

- **DEV-F-37** When the maker runs `search` with words, a publisher or an interface, dev must ask the running app of the home and report its verified results, with the indexes that list each one and its freshness marks. dev must never install a result. Traces: F-FIND-3, F-FIND-4, F-AGENT-4.
- **DEV-F-38** When the maker runs `new [<slug>] --from <link>`, dev must get the release through the running app, make a mod folder from its source with dev's own agent instructions, record the release as its origin, set the slug in the package line, and report each line that still names the old slug. Traces: F-BUILD-1, J5.
- **DEV-F-39** When the maker runs `add --release <link or ReleaseRef>`, dev must get the release through the running app, add a dependency on its interface as for a local provider, with its publisher, and keep the packages of it and its released providers for previews. Traces: F-BUILD-2, J5.
- **DEV-F-40** If the release of `new --from` holds no source, then dev must refuse it and write nothing. Traces: F-BUILD-1, F-PUB-4.
- **DEV-F-41** When a mod depends on a published provider, `test` must need no network, and `serve` must install the kept package of that provider in the preview. Traces: F-BUILD-2, F-MAKE-4, J5.
- **DEV-F-42** When `publish` succeeds and the app could not list a provider of another publisher in the own index, dev must warn and say why it matters. Traces: F-BUILD-2, W25.

## Offer

When another capability asks, home publishes a tested mod to the participant's running home and reports the release or the refusal; and it gets a release through the running app, verified, with its package.

## Scenarios

Each scenario is an acceptance test; TECHNICAL 15.2 names its oracle.

| Id | Given | When | Then |
|---|---|---|---|
| DEV-S-21 | a tested template mod | `serve --json` | exit 0; a GET of `result.pages[0].url` returns the bytes of `ui/index.html`; an MCP `tools/list` with `result.mcp.token` lists the calls of the mod. |
| DEV-S-22 | a running preview where `api.add` was called once | change `ui/index.html`, `serve --json` again | the page returns the new bytes; `api.get` returns 1; `result.reused` is true. |
| DEV-S-68 | a running preview whose mod was disabled through a manager mod after `api.add` was called once | `serve --json` again | the page answers and `api.get` returns 1. |
| DEV-S-23 | a running preview | `serve --stop --json` | exit 0; the API address refuses connections; the preview home is gone. |
| DEV-S-24 | `WATANE_BIN` names a missing file | `serve --json` | exit 3; error `env.watane_missing`. |
| DEV-S-25 | two template mods `a` and `b` | in `b`: `add ../a --json` | `wit/deps/a/world.wit` equals `a/wit/world.wit`; `deps.json` is `{"mods:a": null}`; `result.imports` holds `import mods:a/api@0.1.0;`; `result.subscriptions` holds `export mods:a/changes@0.1.0;`. |
| DEV-S-26 | `a` depends on `b` | in `b`: `add ../a --json` | exit 1; error `mod.dependency_cycle`. |
| DEV-S-27 | no home host runs | `install --json` | exit 3; error `env.host_not_running`; the fix says to start the app. |
| DEV-S-28 | a home host that the participant answers with "no" | `install --json` | exit 4; error `host.declined`. |
| DEV-S-29 | `b` depends on local `a`, a home host that approves | in `b`: `install --json` | exit 0; the host received the folders of `a` and `b`, `a` first; `result.installed` lists both. |
| DEV-S-30 | a mod with a local provider that has no release and whose folder dev does not know | `publish --json` | exit 1; error `mod.provider_missing` names the provider; the host received no request. |
| DEV-S-69 | `c` depends on local `b`, `b` on local `a`, none released, a home app that approves | in `c`: `publish --json` | exit 0; the app received one request with the packages of `a`, `b`, `c` in that order; the packages of `b` and `c` name the own key for their providers; `result.published_first` lists `a` then `b`. |
| DEV-S-70 | as DEV-S-69, an app whose participant declines `b` | in `c`: `publish --json` | exit 4; error `host.declined` names `b`; `result.published` lists `a`'s release; `result.not_published` lists `b` and `c`. |
| DEV-S-31 | a mod with no local provider, a home host that approves | `publish --no-source --json` | exit 0; `result.release` is set; the sent package holds no `logic/src/`. |
| DEV-S-33 | a home app whose search answers one result | `search reading --json` | exit 0; `result.results` equals the app's results; the app received `{"text":"reading","publisher":null,"interface":null}`; `next` is null. |
| DEV-S-34 | a home app with no chosen index | `search reading --json` | exit 0; `result.results` is empty; `next` says to ask the person to add an index in the app. |
| DEV-S-35 | a home app whose `/api/fetch` answers a package of `reading-list` with source | `new ratings --from <link> --json` | exit 0; the folder holds the package files plus dev's `AGENTS.md`, `CLAUDE.md`, `.gitignore`; `mod.toml` has `[origin] release` = the release; `wit/world.wit` starts with `package mods:ratings@<the release's version>;`; `result.mentions` names the line of `logic/src/lib.rs` with `reading_list`. |
| DEV-S-36 | the same with a package with no source | `new ratings --from <link> --json` | exit 2; error `usage.no_source`; no folder. |
| DEV-S-37 | a folder `ratings` exists | `new ratings --from <link> --json` | exit 2; error `usage.exists`; the app received no fetch request. |
| DEV-S-38 | a template mod `stats`, a home app whose `/api/fetch` answers Carol's `ratings` | in `stats`: `add --release <link> --json` | exit 0; `deps.json` is `{"mods:ratings": "<Carol key>"}`; `wit/deps/ratings/` equals the package's `wit/` files; `.watane-dev.json` names the package in `release_providers`; `result.imports` holds `import mods:ratings/api@0.1.0;`. |
| DEV-S-39 | DEV-S-38 with the import line pasted and a contract test that fakes `ratings` | `test --json` with no app running | exit 0. Then `serve --json`: the preview installed `ratings` and `stats`, `ratings` first. |
| DEV-S-40 | DEV-S-39, an app whose publish answer has `providers: [{"provider": "<Carol key>/ratings", "listed": false}]` | `publish --json` | exit 0; warning `publish.provider_unlisted` names `<Carol key>/ratings`. |
