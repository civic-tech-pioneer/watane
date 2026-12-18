# dev home: technical specification

How the home capability of `dev` works today: the preview home and the participant's home: finding programs and hosts, `serve`, `add`, `install`, `publish`, `search`, `new --from` and `add --release`. It realises the requirements of
[FUNCTIONAL.md](FUNCTIONAL.md). Its sections keep their numbers in `dev` (9, 10, 10.1 to 10.3), so a `TECHNICAL n.m`
citation anywhere in `dev` resolves without naming this file; [the index](../TECHNICAL.md) maps each
number to its capability.

## 9. Preview and the home host

Realises: DEV-F-25, DEV-F-26, DEV-F-27, DEV-F-28, DEV-F-29, DEV-F-31, DEV-F-32, DEV-F-33, DEV-F-34, DEV-F-35, DEV-F-54

`serve` starts a preview of the 0.2.0 host. A mod built for
`watane:host@0.2.0` runs in it, async exports and all.

The fixture and `--stop` are mutually exclusive. In home mode `--followed-keys` is `bad_request`; a missing, invalid or duplicate-key file makes `Host::set_followed_keys_fixture` return `HostError::BadRequest`. A contract fake for `list` is `{"ok":[...]}` or `{"err":"no-app"}` / `{"err":"unavailable"}`. The serve fixture itself remains a bare array. Preview reuse compares the fixture's absolute path and content hash, or the absence of one. A content change restarts the preview.

P21: `serve --followed-read-fixture <file>` takes a JSON array of `{key,base,explicit_followed,compromised,files:{path:base64}}` rows for preview only; omitted means none. Non-explicit and compromised rows exist only to test refusal; they never serve files. Invalid or duplicate keys fail before serving. It passes `--followed-read <file>` to preview; the host answers from decoded bytes without opening a socket; a missing path is 404 with an empty body. There are no preview trust roots or loopback exemptions in a normal build. Home never uses this fixture. Contract fake `watane:host/followed-read.get` supplies `{"ok":{"status":200,"body":[...]}}` or a 6.14 error; absent fake gives `not-eligible`. `tests/it/scripted_preview.rs::followed_read_fixture` proves no home graph or real member host is used.
P16: `serve --followed-keys-fixture <file>` takes a local UTF-8 JSON file, passes its absolute path as `--followed-keys <file>` to `watane --preview`, and starts a fixture-only `FollowedKeySource` through `Host::set_followed_keys_fixture`. The array contains `{key, location?, compromised}`; absent fixture means `[]`, not `no-app`. Bad JSON, duplicate keys or a missing file is `preview.followed_keys_fixture` before serving. The fixture file is read again on a preview restart; it is not copied into the preview home. Network grants still make real requests to declared hosts.

P22: `serve --env-fixture <file>` takes a local UTF-8 JSON object mapping valid environment names to string values. It rejects duplicate or invalid names before starting a preview (`preview.env_fixture`), then passes a mode-0600 snapshot of the exact validated bytes to `watane --preview --env-fixture`; the source path stays in the result and reuse record. With no file, the preview has an empty environment fixture; it never reads the `watane-dev` process environment for mod variables. Reuse compares the file's absolute path and content hash; changing either restarts the preview. The `serve --json` result names the absolute path or `null` as `env_fixture`. The `watane:host/env` fake returns one value for every `get` name, so present and absent keys need `serve --env-fixture`. Without that fake the Harness environment is empty.

P24a: A contract call step may carry `caller` and optional `scope`; dev passes them to `Harness::call_as`, which supplies caller identity and approved scope for that call only. `serve --caller-scope-fixture <file>` takes a local JSON object mapping provider local names to `{"caller":"<mod slug>","scope":"<text>"}`; `scope` may be absent. Dev validates it with the host's fixture validator before starting, keeps a private mode-0600 snapshot, and passes `--caller-scope-fixture` only to `watane --preview`. The source path and content hash control reuse; the result names the source path or null. A real home refuses the option and does not read the file. With no fixture, preview page calls keep their page caller and no scope. Ordinary local consumer-to-provider calls continue to use their installed Call grant and approved scope.

P17: a mod that imports `watane:host/identity-sign` reaches no real identity in a preview, in `test` or in `serve`: with no fake both functions give `no-identity`, even when `WATANE_HOME` holds one, and only a fake of the contract file (`own-public-key`, `sign`; host 2.6) gives a signature. The fixture `tests/fixtures/signer-holder` is a copy of the host fixture of that name; `tests/it/p17.rs` pins both cases.

### 9.1 Finding programs and hosts

- **The program `watane`**: `WATANE_BIN` (if set and missing:
  `env.watane_missing`); else `watane` beside the running executable; else
  `watane` on `PATH`; else `env.watane_missing`.
- **A running host**: `watane_host::RunInfo::read(home)` gives the port;
  the API base is `http://localhost:<port>/api/`. The host runs when
  `GET <base>status` answers 200 within 2 s, with `home` equal to the
  canonical home. dev never connects to a host other than `localhost`.
- **The HTTP client**: one `ureq::Agent` with `proxy(None)` and a global
  timeout (2 s for `status` and `releases`, `--wait` for install and publish, 60 s in a
  preview). dev sends no `Origin` header. An error answer is
  `{"error": {"code": "...", "message": "..."}}`: code `refused` is
  `host.declined`; any other code is `host.refused`; a timeout is
  `host.no_answer`. Release-list errors are always `host.refused`; a publish
  409 `version_exists` uses 9.7.

- **The program `fake-claude`**: `WATANE_FAKE_CLAUDE` (if set and
  missing: the warning `preview.fake_claude_missing`); else `fake-claude`
  beside the running executable; else on `PATH`; else the same warning. A
  missing fake is never an error: only a mod that starts Claude Code needs it.

### 9.2 Local providers and order

`deps::local_order(dir)` reads `watane_pkg::Deps::read(dir)` and follows each provider with no
publisher, through the folder that `.watane-dev.json` names for its slug
(`mod.provider_missing` when there is none or it has no `mod.toml`), depth
first, and returns the folders with providers before their users and `dir`
last. A folder seen twice on one path is `mod.dependency_cycle`. Step 5:
a provider with a publisher is the folder `<cache>/providers/<id>/` of its
`release_providers` entry, or its `folder` when that is exactly
`<cache>/stages/<name>.providers/<id>/` (any other `folder` is refused), whose ReleaseRef must equal
`<publisher>/<slug>@<version in wit/deps/<slug>/>`; else
`mod.release_provider_missing`. Its own providers follow the same rule,
and it runs no test pipeline (it is a built package). Each
folder runs the `test` pipeline (sections 5 to 8). Traversal reads dependency
metadata without validating the world, so a pending edit after `add` does
not hide a cycle or a provider's test failure. The first folder that
fails stops the command. Each Problem of a provider gets the prefix
`<provider slug>: ` in its message, its `file` is absolute, and its `fix`
and the command's `next` are
`watane-dev test --json --dir <absolute provider folder>`.

### 9.3 `serve`

1. Read and validate any scripted Responses file (18.4). Resolve
   `deps::local_order(dir)` (9.2), then run the whole `test` pipeline
   (check, build, unit, contract) for each folder, providers first.
   On any error return the test errors without starting or updating a
   preview. Look for an answering preview using the canonical-path hash
   (as in 9.4), its cached ready line and `Client::for_home`. If one answers,
   add `preview.previous` with the served mod's page URL, or the API URL
   when it has no page. Construct URLs from the validated ready port and
   cached installed local name as in step 5; do not follow cached URLs.
   After installation, refresh the cached Ready mods in install order,
   retaining page presence so later source edits cannot hide the old page.
   Failure to find or verify a preview
   adds no warning and leaves the test errors unchanged. This applies only
   to `serve`, never `serve --stop`.
2. Preview folder `P = <cache>/previews/<slug>-<h8>/`, home `P/home`.
   If the host of `P/home` runs (9.1) and `P/ready.json` exists: reuse it
   (`reused` true) when the scripted Responses selection and the three
   profile answers, including absent answers, and the followed-keys, followed-read and env fixtures'
   absolute paths and content hashes (or their absence) still match (18.4, P16).
   If the ready line is missing, the selection changed, a profile answer
   changed, or any fixture's path or hash changed, stop the
   running host (9.4 steps 1 to 3), then start it. Before the restart,
   remove `P/profile-answers.json`, `P/followed-keys-fixture.json`, `P/followed-read-fixture.json`, `P/env-fixture.json`, and `P/caller-scope-fixture.json`.
   `P/profile-answers.json` records the answers;
   `P/followed-keys-fixture.json`, `P/followed-read-fixture.json`, `P/env-fixture.json`, and `P/caller-scope-fixture.json` record each fixture path and hash.
   Find `fake-claude` (9.1). If found, link it as
   `<P>/claude/fake-claude` (a symbolic link, replaced at each `serve`) and, if
   `<P>/claude/fake-claude.json` does not exist, write the default script of
   18.4; the maker's own script is never overwritten. If not found, add the
   warning `preview.fake_claude_missing` and go on.
3. Start: spawn `<watane> --preview <P/home>` (with `--fake-claude
   <P>/claude/fake-claude` when step 2 linked it; host 12.2, 19.9) with stdin null, stdout
   piped, stderr appended to `P/watane.log`, and on Unix
   `process_group(0)`, so the preview outlives dev and the agent's shell.
   For an environment fixture, pass `--env-fixture <absolute file>`; when omitted, the host preview starts with an empty fixture. For a caller-and-scope fixture, pass `--caller-scope-fixture <absolute snapshot>`; when omitted, page calls have no mod caller scope.
   For scripted Responses, pass `--scripted-openai <program>` and, when a
   script was supplied, `--openai-script <snapshot>` (18.4). A
   thread reads one line of stdout and ends. dev waits up to 30 s:
   - a line that parses as `watane_host::Ready`: write it to
     `P/ready.json` with mode 0600;
   - a line `{"watane":1,"error":...}`, an exit of the child, or 30 s:
     `env.preview_start` with the host error or the last 20 log lines.
   The host writes nothing more to stdout after the ready line, so closing
   the pipe is safe.
4. `POST <api>install` with `{"folders": [<absolute folders of 9.2>]}`.
   The preview grants what each mod declares and asks nothing (W5). A
   released provider installs from its cache folder as a local mod; the
   preview links it by slug (W27). A
   folder with the slug of an installed local mod updates it; its state
   stays, because the host keys state by identity (`local/<slug>`).
   In a preview, a successful install enables every mod of `folders` (new,
   updated or unchanged) with its state kept (host 4.3, D002); mods outside the
   set keep their state. Accepted cost: a re-serve ends a disable of a supplied
   mod, providers included.
5. Report `pages` from the `installed` answer (`slug`, `local`, `page`),
   build `api` and `mcp.url` from the port in `P/ready.json`, using
   `http://localhost:<port>/api/` and `http://localhost:<port>/mcp/preview`.
   Set `mcp.toolset` to `preview` and take `mcp.token` from the cached ready
   token; without a token, report `mcp: null`. Never follow ready-line URLs.

### 9.4 `serve --stop`

On Windows, `serve` and `serve --stop` return `env.preview_start` before
opening the cache, building the mod or starting and stopping any process.
The preview lifecycle requires Unix process groups.


Stopping never runs `check` or reads the mod's manifest or world. Canonicalize
its folder, compute h8 as in section 3, and find `<cache>/previews/*-<h8>`.
Apply the steps below to every matching preview folder `P`, so stopping also
works after broken edits or a slug change. Report `stopped` true if any host
was stopped; `home` is the first matching home in sorted path order, or null
when no preview folder matches.

1. `RunInfo::read(P/home)`; if none, or the host does not answer with
   `home` = `P/home` in `/api/status`, go to step 4 with `stopped` false.
2. Run `kill -TERM <pid>`.
3. Poll every 100 ms until the host no longer answers `/api/status` for `P/home` (an exited host may stay a zombie until reaped), `kill -0 <pid>` fails, or `run.json` is gone.
   Then wait for the host to release the home lock before deleting the
   folder or restarting the preview. Host TECHNICAL §3 guarantees that the
   lock outlives the state database. The two waits share a 10 s limit.
4. Delete `P`.

### 9.5 `add <mod folder>`

Resolve a relative provider folder against the current working folder, independently of `--dir`.
From a provider folder, `add . --dir <consumer>` works with a relative or
absolute consumer folder and records the same relative provider path as
`add <absolute provider> --dir <consumer>`. The command regression
`add::ac4_add_dot_from_provider_with_relative_and_absolute_consumer` proves both forms.
Run elsewhere (the consumer's parent, a subfolder of the provider), `.` is
`usage.provider` naming the canonical folder and the current-folder rule (2.2);
`add::regress_s12b_add_dot_outside_provider_names_folder_and_cwd_rule` proves it.

1. Canonicalize the folders; a missing provider or one without `mod.toml`
   is `usage.provider`. The same canonical folder as this mod is
   `mod.self_dependency`. Repair the provider folder's dev-owned
   `wit/deps/watane-host/host.wit` as in 5.1 before resolving its WIT: a
   copied provider package may import the host even when this provider's
   own world does not. Symlinks at that host WIT path are refused.
   Traverse the proposed provider edge before
   `Mod::read(provider)`: a path back to this folder is
   `mod.dependency_cycle`, even if the provider has not yet pasted its
   import lines after `add`. Otherwise a failed provider read is
   `check::mod_problems` of its `ModError` (class 1), as in step 2.
2. `watane_pkg::add_provider(dir, &provider, None)`: it copies the WIT into
   `wit/deps/<slug>/` and sets `"mods:<slug>": null` in `deps.json`. Its
   errors are `mod.invalid`.
3. Set `local_providers.<slug>` in `.watane-dev.json` to the path of the
   provider relative to this folder.
4. Report an `import <iface>;` line for each interface of
   `provider.world().exports` and an `export <iface>;` line for each of
   `provider.world().events` (full names with version).

### 9.6 `install`

Before any mod traversal or test pipeline, resolve home: `--home`, else
`watane_host::default_home()`; use the canonical existing ancestor plus any
missing suffix (section 3). Read its `RunInfo`. Missing-app retry paths
in `next` use the canonical mod folder, and this resolved home only when the command was given `--home`.
`GET /api/status` must match the home, port and protocol version and
say `mode: "home"` and `app: true`; else `env.host_not_running` with the
cause ("the host of <home> is a preview" / "the host of <home> runs
without the app"). Run 9.2, then one `POST /api/install` with
`{"folders": [...]}`. The host packs the folders, plans, and waits for the
participant in the app. `--wait <seconds>` (default 600) bounds this request.
No answer is `host.no_answer`: `no answer from the home host in <n> s`,
fix `Run again with a longer --wait: <rerun with --wait doubled>` (2.2). A `refused` answer is
`host.declined`: say the person declined installing the requested consumer
slug (or its mod folder) in their watane app. The fix is 2.2's `The person declined in
the app. Ask them, then run: <rerun>`. `api::tests::regress_s12b_declined_fix_does_not_ask_to_correct_and_retry`
proves the message and fix; the fix must not say "correct". App 5xx errors
follow 2.2: 503 `unavailable` is `env.host_not_running`, message
`the watane app of <home> runs but could not open its data: <app message>`,
fix `Ask the person to restart the watane app, then run: <rerun>`.
Other 5xx answers from install, publish, search and releases are `host.failed`
with `[<code>] <message>` and the app-log fix of 2.2. 4xx keeps
`host.refused` and its current fixes (or `host.declined` for consent).
A `missing_providers` answer that names
a provider with a publisher gets the fix `Install <ReleaseRef> in the
watane app (from its link), then run: <rerun>`. When
`.watane-dev.json` `release_providers.<slug>.link` is present, use
`Install <ReleaseRef> in the watane app from its link <link>, then run: <rerun>`.
A home installs a release only through the app. dev reports the `installed` answer.
Pipeline failures send no install request and retain the provider-specific
next command and fixes of `serve`.
A project with `watane.lock` runs all of this on its stage (10.3.1).

### 9.7 `publish`

A project with `watane.lock` runs steps 1 to 4 on its stage and packs the stage (10.3.1).

1. Before validating the mod or contacting a host, read `Deps::read(dir)`. If a
   provider has no publisher, walk the local providers as 9.2 does (folders from
   `.watane-dev.json`, depth first) without running a pipeline yet: a provider with no
   known folder or no `mod.toml` is `mod.provider_missing`, a cycle
   `mod.dependency_cycle`, and the command stops before any request (DEV-F-54). The
   publish order of 9.7.1 starts from this walk. Check the local provider copy
   versions of 9.7.1 step 2 before contacting the app, so a busy app cannot
   hide a folder error with `host.no_answer`.
2. Resolve the home and check app status through the same path as `install`
   (9.6), before the pipeline. Missing-app `next` repeats `publish` with
   the canonical mod folder, home and any explicit `--wait` (shell quoted).
2b. `Client::releases()` sends `GET /api/releases` with the status timeout
   (2 s). Match the mod's slug and version from `wit/world.wit`, using pkg's
   `Mod` identity. Invalid mods retain the test pipeline's diagnostics. On a
   match, return one `publish.version_exists` (2.2), with the existing release
   and its current link (or the missing-site-URL message), file `wit/world.wit`,
   `result` containing `home`, `release` and `link`, and `next` handing over
   the link when present (with `--push`, `Give the person this link to share: <link>`) or asking for the site URL and the complete canonical
   rerun below when absent. The error fix offers a version change for new code. Run no
   test pipeline, pack or POST. Another slug or version does not block publishing. Error answers are `host.refused`.
3. Test the mod (sections 5 to 8). Failures send no publish request and
   retain the test pipeline's errors and `next`, as `install` does.
4. `watane_pkg::pack(dir, !no_source)`: include source unless `--no-source`.
5. `Client::publish_with_links(&package, wait, &links)` posts to `/api/publish` with
   `Content-Type: application/octet-stream` and `Package::as_bytes()` as
   the body, using the proxy-free localhost transport of `install`.
   `--wait` defaults to 600 seconds and counts only this request: the test
   pipeline of step 4 runs before it (measured against `fake-watane`, warm
   cache: about 1.1 s to the request and in all; a cold cache about 31 s, all of
   it before the request). The app asks the participant, who sees
   whether source is included; consent is the agreement to include it
   (F-PUB-4). The header `Watane-Provider-Links` carries the
   non-null `link` of each `release_providers` entry whose slug is a
   provider in `deps.json` (app 8.1), and the request timeout is `--wait`
   times (1 + the number of providers with another publisher's key), since
   the app asks for the release and then for each listing. The own key is
   inferred from `/api/releases` when it has a release; before the first
   publication, count every published provider as potentially foreign, giving
   enough time for every listing. `dist` signs and writes the site folder. dev reports only
   `home`, the answer's `release`, `site`, `link`, `package` (`Package::id()`)
   and `source` (`Package::has_source()`), as in 2.4, and the `providers` of 10.1.

A `refused` answer is `host.declined`: `The person declined publishing
<slug> from their watane app`, with 2.2's fix `The person declined in the
app. Ask them, then run: <rerun>`.
The CLI supplies the slug; the fixed `Client::publish` interface carries
only a package and duration. A timeout uses the message and fix of 9.6;
a 409 `version_exists` answer (a race after step 2b) is
`publish.version_exists`, with the app's message unchanged and the same
version-bump fix and file as the preflight refusal. The 409 race path uses
`Raise the version in wit/world.wit, then run: <rerun>` for `next`;
`host.no_answer` uses `Run again with a longer --wait: <rerun with --wait doubled>`.
The rerun is `watane-dev publish --json --dir <canonical mod> [--home <canonical home>]`
(`--home` only when the command was given `--home`),
with `--no-source`, `--push` and an explicit `--owner <account>`, and explicit `--wait <n>` retained, paths shell quoted.
This includes default homes and timeouts while listing releases, and does
not change error fix texts.
Other errors are `host.refused` with `[<code>] <message>` and `next` equal
to the fix. Success chooses the link-dependent instruction of 2.4.

### 9.7.1 Publishing local providers first (DEV-F-54, F-PUB-9)

When `deps.json` of the mod names a local provider, publish sends one
publish order instead of the single package of step 5.

1. The own key: `GET /api/releases` also answers `key`, the own publisher
   key (app 8.1.1). A keyless home answers 409 `no_identity` there, which step 2b
   makes `host.refused` with `[no_identity] <message>`, fix `Ask the person to create
   or restore their identity in the watane app, then run: <rerun>`; nothing is sent.
2. The order is `deps::local_order(dir)` (9.2) restricted to the mod folder and the
   folders reached through providers with no publisher, providers before their
   users, `dir` last. Each folder runs the test pipeline as 9.2 says, before anything
   is sent. A provider folder whose slug and version (from its `wit/world.wit`) the
   own channel already lists in `/api/releases` is **reused**: it is not sent, and
   its release is `<own key>/<slug>@<version>`. Every other folder is **sent**. Step 2b
   still applies to `dir` alone after the local copy check: a released `dir` is
   `publish.version_exists` and nothing is sent.
   Before the app status request, for each user of a local provider in the order, the
   version of `wit/deps/<slug>/` (its parsed `package` declaration,
   `watane_pkg::provider_copy_version`, pkg 4.8; never a text line) must equal the version in the provider folder's
   `wit/world.wit`; else `publish.provider_version`, exit 1, message `<user slug>
   depends on <slug> <deps version>, and the folder <absolute provider folder> holds
   <slug> <folder version>`, fix `Run: watane-dev add <provider folder> --dir <user
   folder>, then run: <rerun>`. Reuse compares slug and version only:
   a provider changed since its release at the same version, or a withdrawn release,
   is reused as it is (a limit; `/api/releases` carries no package id or withdrawal).
3. Each sent folder is packed (`--no-source` applies to every one) from a staging
   copy in a uniquely named folder created under `<cache>/publish/` for this run
   alone (a temporary folder, removed after packing, so two publishes of one folder
   never share it): the files
   that `pack` reads from that folder, with `deps.json` rewritten by `Deps::write`
   so that each provider with no publisher names the own key. The maker's folders
   are never changed. The package's provider identity is then
   `<own key>/<slug>@<version in wit/deps/<slug>/>`, which the earlier part of the
   order (or a reused release) provides.
4. `Client::publish_order(&packages, wait, &links)` posts the packages, in order, to
   `POST /api/publish-all` (app 8.1.2) with the framing of app 8.1.2 and one
   `Watane-Provider-Links` header holding the distinct non-null links of the
   `release_providers` of every sent folder (at most 32; more is `host.refused`
   before sending, message `more than 32 provider links`). The request timeout is
   `--wait` times (the number of sent packages + the providers with another
   publisher's key across them).
5. The app answers `published`, one 8.1 answer per release in order, and `stopped`.
   With `stopped` null, the result is that of step 5 for the last answer (the
   mod's own), its `providers` the concatenation of every answer's `providers`,
   plus `published_first`: `[{"release", "package", "site", "link"}]` for each
   sent provider in order, and `reused`: `[<ReleaseRef>]` for each reused one. With
   `stopped` set, the command fails with the error of the stopped package mapped
   as for a single publish (403 `refused` is `host.declined` naming that package's
   slug, 409 `version_exists` is `publish.version_exists`, other codes
   `host.refused` with `[<code>] <message>`), and `result` is `{"home",
   "published": [<ReleaseRef>], "not_published": ["<slug>@<version>"]}`: the
   releases signed before the stop, and the stopped package with every one after
   it (F-PUB-9). A rerun reuses the published ones.
6. `--push` pushes the mod's own repository and the site, as today; the
   providers published first get no repository push. That is a limit: their
   releases carry no repository tag until each provider is published with `--push`
   on its own, which reuses nothing and reports `publish.version_exists`.

## 10. Build on releases: `search`, `new --from`, `add --release`

Realises: DEV-F-37, DEV-F-38, DEV-F-39, DEV-F-40, DEV-F-41, DEV-F-42

`search` needs no mod folder (`dir` is null). It resolves the home and
checks the app status as `install` does (9.6, step 1: `env.host_not_running`
with the same causes). On a missing app, `next` repeats
`watane-dev search --json <same words> [--publisher <key>] [--interface <name>] [--home <absolute home>]` (`--home` only when given; a filter value that starts with `-` is written `--publisher=<value>`);
quote each word and option value for the shell as in 2.4 (including empty words).
No mod folder is read, even with `--dir`. Then send one `POST /api/search` with
`{"text": <the words joined with one space, or "">, "publisher", "interface"}`
over the proxy-free localhost transport, with a 30 s timeout (a search
makes no network request in the app). dev checks nothing of the query
itself: a `400` answer is `host.refused` with `[bad_request] <message>`,
whose fix is `Check --publisher (a 52-character key) and --interface (for
example mods:reading-list/books or mods:reading-list/books@0.1.0)`. A
search gives no authority and asks the participant nothing. Other error
answers are `host.refused` with `[<code>] <message>`, including `refused`.
For every search request error, `next` is the error's fix. dev never
installs a result: the person does that in the app (F-AGENT-4).

### 10.1 Released packages

`Client::fetch(target)` sends `POST /api/fetch` with `{"link": <text>}` or
`{"release": <ReleaseRef text>}` (app 8.3) over the proxy-free localhost
transport, with a 330 s timeout (dist's package timeout plus 30 s). It
reads at most `MAX_PACKAGE_BYTES` + 1 bytes (more is `host.refused`
`[too_large]`). `Package::from_bytes` must accept the body and
`PackageId::of(body)` must equal the `Watane-Package` header; else
`host.refused` `[bad_answer] <detail>`. The package's WIT slug and version
must also match `Watane-Release`.
The `Watane-Release` header parses as a `ReleaseRef` and must
match the request: equal to the asked ReleaseRef, or with the key and
slug of the asked link. Missing or unparseable `Watane-Release` or
`Watane-Package`, a non-package body, a mismatched package id, or a WIT
slug/version mismatch are all `host.refused` `[bad_answer] <detail>`;
nothing is stored. Each uses the fix `The watane app answered with a package
that does not match the request; ask the person to update the watane app,
then run: <rerun>`. `Link` belongs to dist, which dev does
not depend on: dev reads only the key between `watane:` and the first `@`,
and the slug after the last `#`, to match `Watane-Release`; the app validates
the link and answers 400 when it is invalid. dev trusts
the app of its own home for the signature check (dist 5.7); it checks the
bytes again because they cross a socket. Error answers are `host.refused`
`[<code>] <message>`; a 400 gets the fix `Pass a mod link
watane:<key>@<url>#<slug> or a release <key>/<slug>@<version>`.
409 `fetch_refused` keeps `host.refused` `[fetch_refused] <message>`,
fix `Check the link or release with the person who shared it: the watane
app found no release to fetch for it`. 502 `fetch_failed` also stays
`host.refused`, fix `Check the link and that its publisher's site is
reachable, then run: <rerun>`. Other 5xx follow 9.6
(503 `unavailable` → `env.host_not_running`; others → `host.failed`).
No fetch refusal fix asks the agent to check the app.

`store(package)`: first remove any other process's
`<cache>/providers/<id>.<pid>.tmp` (any `<id>` that parses as a `PackageId`, a decimal `<pid>`) whose modification time is over
one hour old, a killed run's leftover (dev has no cross-platform liveness
check; a live unpack takes seconds); a younger one is kept, and a failed
removal never fails the store. Then remove any `<cache>/providers/<id>.<pid>.tmp`
left by this process id. When `<cache>/providers/<id>` is absent, unpack into
that temporary folder and rename it to `<cache>/providers/<id>`.
When the destination already exists, keep it and remove the temporary folder;
a concurrent store winning the rename is handled the same way. Last, write
`<cache>/packages/<id>` (temp file, rename).
No `<id>.<other>.tmp` is ever read or blocks a store.
The paths come only from the id dev computed.

`fetch_providers(dir)`: for each provider of `Deps::read(dir)` with a
publisher, the ReleaseRef `<publisher>/<slug>@<version of
wit/deps/<slug>/>`. If `release_providers.<slug>` names it and its cache
folder `<cache>/providers/<id>` exists, use it (never a `.tmp` folder);
else `Client::fetch({"release"})` and `store`. Then
the same for the providers of that cached folder. At most 32 packages per
command; more is `host.refused` with `too many released providers`.
Record each one in `release_providers` (sorted keys). Return the list.

### 10.2 `new [<slug>] --from <link>`

1. `<slug>`, when given, must parse (`usage.slug`). With `--dir` that path
   is the folder, else `./<slug>`; it must not exist (`usage.exists`).
2. Resolve the home and check the app status as `install` (9.6 step 1).
3. `Client::fetch({"link"})`. `!package.has_source()`: `usage.no_source`,
   and nothing is written. The fix's new mod is the given slug, or
   `my-<release slug>` (cut to 40 bytes, no trailing `-`; when that still
   equals the release's slug, its last character becomes `a`, or `b` if it
   is already `a`) when none was given or it equals the release's: it cannot share the release's slug
   (`mod.self_dependency`); its folder is the destination `new --from` used:
   `--dir`, else `./<given slug>` when a slug was given, else `./my-<release slug>`.
4. With no `<slug>`, the slug is the release's, and the folder check of
   step 1 runs now.
5. `package.unpack(folder)` (pkg 6.4: a new folder only; it refuses an
   existing one). Write dev's own `AGENTS.md`, `CLAUDE.md` and
   `.gitignore` of the template (section 4): a package never holds them
   (pkg 6.1), so the instructions that the agent reads come only from
   `watane-dev`, never from the publisher. Remove `logic.wasm` if present
   when the package has `logic/Cargo.toml`: the source rebuilds it, and it
   is absent from `result.files`. A package without logic source keeps its
   built `logic.wasm`, the only logic the new mod has.
6. Set `[origin] release = "<ReleaseRef>"` in `mod.toml` (a `toml::Table`
   edit that replaces an existing `[origin]`; W24: the direct parent).
   Set `name` to the template title for the new slug, exactly as `new <slug>`
   does (section 4). With no explicit slug, use the release's slug for this
   title as well. Keep the publisher's summary and other metadata.
7. When the slug differs, replace the slug in the package line of
   `wit/world.wit` and keep the version, so a same-slug derivative can fit
   in place of its origin (W26). Collect `mentions` (2.4). dev changes no
   other source file: the coding agent edits the code.
   After this rename, if `logic.wasm` is kept and there is no
   `logic/Cargo.toml`, add warning `new.prebuilt_renamed`: message
   `logic.wasm was built for <origin slug>, not <new slug>: it will fail the contract tests until the mod has logic source`,
   fix `Write the logic source under logic/ (logic/Cargo.toml and logic/src) for <new slug>, or run new --from again with the slug <origin slug>`.
   Same-slug derivatives and packages with `logic/Cargo.toml` get no such warning.
8. `fetch_providers(folder)`, then `Mod::read(folder)`: a failure here is
   reported (`mod.invalid`) with the folder kept, because the agent fixes
   it from `mentions`. Any failure before step 5 writes nothing; a failure
   in steps 5 to 7 removes the folder.

### 10.3 `add --release <link or release>`

1. Resolve the home and check the app status as `install` (9.6 step 1).
2. `Client::fetch`: a text that starts with `watane:` is a link, else a
   ReleaseRef (`usage.args` when it parses as neither). `store` it.
3. The provider is the cached folder's `Mod`. Its slug equal to this
   mod's: `mod.self_dependency`.
4. `watane_pkg::add_provider(dir, &provider, Some(publisher))` (pkg 4.8):
   its WIT and its own `wit/deps/` entries; `deps.json` gets the key.
   Remove `local_providers.<slug>` from `.watane-dev.json`; set
   `release_providers.<slug>` with the link when one was given.
5. `fetch_providers(dir)` for the providers of the provider.
6. Report as `add` (9.5 step 4), with the fields of 2.4.

No consent: the app fetches and follows, and installs nothing (app 8.3).
Contract tests fake the provider (section 8), so `test` needs no network
and no app. `serve` installs the cached folders in the preview (9.2, 9.3).
`install` in a home needs the provider installed from the app (9.6).

## Not designed yet

None: every requirement of FUNCTIONAL has a design above.
