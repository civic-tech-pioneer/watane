# app channels: technical specification

How the channels capability of `app` works today: the local API routes that need dist, the identity, publishing, following, finding and building on releases, and saved configurations. It realises the requirements of
[FUNCTIONAL.md](FUNCTIONAL.md). Its sections keep their numbers in `app` (8, 9, 9.1 to 9.7), so a `TECHNICAL n.m`
citation anywhere in `app` resolves without naming this file; [the index](../TECHNICAL.md) maps each
number to its capability.

## 8. Local API routes that need dist

Realises: F-PUB-9, APP-F-13, APP-F-32, APP-F-47, APP-F-48, APP-F-61

The host owns the local API, its guards (host 8.1: the API host names
only; no `Origin` header) and its discovery by `watane-dev` (`run.json`).
The app hands `api::router(Some(dist))` to `host.serve`, which merges it on the
same port behind the same guards (HOST-F-38).

```rust
pub fn router(dist: Option<Arc<watane_dist::Dist>>) -> axum::Router;   // full paths: /api/publish, /api/releases, ...
```

At startup the app serves the same routes over a node handle,
`router_node(node: Option<Arc<watane_node::Node>>, parties)`: `/api/publish` calls
`node.publish` (and `node.list` for its providers), `/api/search`
`node.search`, `/api/fetch` `node.read_link`, so that own machines learn
of a new release and a light machine reads through a full one (node 5).
dist's `NoIdentity` maps to 409 `no_identity` on every route (APP-F-50).
No route reaches `node.net()` (APP-F-61).

The router owns only a dist handle, not `Core`: host is not served until
startup succeeds, and this avoids a server/router/Core ownership cycle.
`None` gives the route's 503 response in isolation; failed startup serves
nothing (APP-F-2). Publish-specific errors are mapped by the table;
all other dist errors use its generic 409 row, including new variants.

An error body is `{"error": {"code": "<code>", "message": "<cause chain>"}}`,
the same shape as host's.

### 8.1 `POST /api/publish`

Request: `Content-Type: application/octet-stream`; the body is the package
bytes. The route sets `DefaultBodyLimit::max(67_108_864)` (dist's package
limit); host's 64 KiB limit must not apply to it (section 15).

In `spawn_blocking`: `dist.publish(bytes)`. dist decodes, checks, asks
`DistConfirm` (the participant sees the `release` request), signs, appends
and writes the site folder.

| Result | Status | Body or code |
|---|---|---|
| published | 200 | `{"release": "<ReleaseRef>", "site": "<site dir>", "link": "<link text>" \| null, "providers": [{"provider": "<key>/<slug>", "listed": bool}]}` (`providers`: below) |
| wrong content type, empty body, invalid provider link or one without a slug, more than 32 provider links | 400 | `bad_request` |
| body over the limit | 413 | `too_large` |
| `DistError::Refused` | 403 | `refused` |
| `DistError::Package` | 422 | `invalid_package` |
| `DistError::SiteNotWritten` | 500 | `site_not_written`; the release is signed and stored; the message says so |
| `DistError::VersionExists` | 409 | `version_exists`; `release <ref> already exists` (no sequence number) |
| any other `DistError` (an unreleased provider, an unconfirmed own head, ...) | 409 | `publish_refused` |
| dist did not open (APP-F-2) | 503 | `unavailable` |

`link` is `dist.own_link(Some(slug))`; it is `null` while no site URL is
set (`NoSiteUrl`). The route never answers a confirmation: only
`consent_answer` and the `Destroyed` handler call `Broker::answer`
(APP-F-13).

**Providers of another publisher (W25).** The request may carry
one header `Watane-Provider-Links`: link texts with a slug, separated by
one space, at most 32 (dev sends the links it fetched with, dev 9.7). A
link that does not parse or has no slug, more than 32 links, or repeated
header fields is 400 `bad_request`, before anything is signed. After the release is
signed, for each distinct `(key, slug)` of a `Call` or `Subscribe` grant of
the release whose key is not the own key, in grant order:

1. The own channel has a live `list` of it: `listed: true`.
2. Else the base comes from the header's link with that key and slug, or
   else from a **followed** channel record of that key (never from a
   listed record: its base came from a third party). With a base:
   `dist.list(&Link::new(key, base, Some(slug)), "used by <slug of the
   release>")`. The participant sees the `list` request with its location
   (6.2). `Ok` gives `listed: true`; `Refused` or any other error gives
   `listed: false`.
3. Else `listed: false`.

A header link whose key and slug match no such provider is ignored.
Provider listing preflight uses the listed-read policy (dist 5.9), including
when the provider link comes from a mod request header.

A `false` never fails the publish: the release is signed. It means that a
person who installs it needs a followed channel or an index that names the
provider's base (dist 5.11). dev warns about it (dev 9.7).

For `ModError::Invalid`, the 422 message drops a violation text's leading
file name, which the location already gives, so the file is named once:
`the mod breaks 1 rule(s): [component] logic.wasm: is not a WebAssembly component`.

### 8.1.1 `GET /api/releases`

In `spawn_blocking`: read `dist.own().releases` in seq order. Answer 200
`{"key":string,"releases":[{"slug":string,"version":string,"release":string,"seq":number,"link":string|null}]}`,
`key` being the own publisher key (dev packs a local provider's users
against it, dev 9.7.1); a keyless home answers 409 `no_identity` with dist's
message, so `key` is never null;
one object per own release, including withdrawn releases, with no withdrawal
field yet. An empty channel answers `{"key":"<key>","releases":[]}`. Each link comes from
`dist.own_link(Some(&slug))` using the current site URL; `NoSiteUrl` means
`null`. No confirmation is needed. This lets an agent discover a completed
publish before building or after its publish wait expired.

No dist handle gives 503 `unavailable`, with message `dist did not open`.
Other read failures give 500 `unavailable` with the cause. Other methods
return 405, `Allow: GET`, and `method_not_allowed` with message `use GET`, in the common
built-in API routes do (HEAD has no response body).

### 8.1.2 `POST /api/publish-all` (F-PUB-9, APP-F-32)

One request that publishes a mod together with the local providers that it needs
first (dev 9.7.1). Request: `Content-Type: application/vnd.watane.publish-order`;
the body is 1 to 33 entries, each an 8-byte big-endian length `n` (1 to
`MAX_PACKAGE_BYTES`) followed by `n` bytes of one package; the whole body is at most
67,108,864 bytes (the same `DefaultBodyLimit` as 8.1). The optional
`Watane-Provider-Links` header follows 8.1, once for the whole order.

The route checks the framing and the header before anything is published: a wrong
content type, an empty body, a length of 0, past the end or over the limit, more
than 33 entries, trailing bytes, or a header 8.1 refuses is 400 `bad_request`; an
oversized body is 413 `too_large`; no dist is 503 `unavailable`. The route does not
check that the order is a dependency order: each release gets its own
confirmation, and dist refuses what it would refuse alone.

Then, in one `spawn_blocking`, for each package in order, exactly what 8.1 does
for one: `dist.publish(bytes)` (one `release` confirmation each, F-AGENT-4), the
link, and the provider listing of 8.1 with the shared header. The first package
whose publish fails stops the order: nothing after it is published or asked
(F-PUB-9). A provider listing that is refused never stops it (8.1). The answer is
200
`{"published":[<8.1 published body>, ...],"stopped":null|{"index":<0-based>,"error":{"code","message"}}}`,
`published` in order, `stopped.error` the code and message that 8.1's table gives
that failure (`refused`, `invalid_package`, `version_exists`, `site_not_written`,
`no_identity`, `publish_refused`). `site_not_written` stops the order though its
release is signed; it is in `stopped`, not in `published`.

A second machine that follows the channel installs the last release and gets its
providers from the same channel, since each names the own key (dist 5.11).

### 8.1.3 App publication on an enrolled channel

Realises: F-PUB-10, F-AGENT-4.

The configuration stores the controller repository, protected state ref,
designated app holder and a read-only GitHub credential in the app home under
`handoff/` with owner-only permissions. The app never accepts a caller's copy
of a controller state as authority. Its guarded GitHub reader reads the exact
ref tip and record through the authenticated API with redirects disabled. The configuration is
bound to the own publisher key; a changed key or controller fails closed.
The credential is used only for state reads and is never passed to a mod or
included in a handoff export. A controller response is checked for repository,
ref, publisher, slot holder, generation and granted head against the local
fence, and for a signed continuation at the exact recorded head. The app
checks before prompting and again inside the own append mutex immediately
before signing; a read failure or mismatch refuses the append.
Only the main Settings webview can call the four native handoff commands:
configure, enroll, take and return. The token input is masked and cleared
immediately after configure. The Settings result shows the export path and
attestation for the participant to submit through the controller's protected
control ref. Neither the consent window nor a mod webview has these commands.

The app's handoff key is a separate 32-byte Ed25519 seed in an owner-only
file. Proof bytes begin `watane/channel-handoff/1\0`, then length-prefixed
fields. `enroll` binds controller, channel, the exact protected state revision
or an explicit absent-state marker, and the exported own head. `return`
binds controller, channel, holder, generation, granted head and final head.
The proof never grants a slot by itself. Dist's persisted fence is set before
the enrollment export. Closing a slot durably fences app publication before
the return proof is given to the participant; a restart may re-export the same
proof but never reopens a closed generation.
Taking a slot reads and verifies the own channel at the configured public site
through the granted head, including every live release package needed for the
app's later export, before the local slot is granted. A site that is behind or
ahead of that exact head refuses the take. Returning first exports the signed
continuation and required packages under the append mutex, then durably closes
the slot; a failed export leaves the live slot intact for repair and retry.
After a Closed slot, this home cannot enroll again until the authenticated
return is reconciled and a later explicit reset or rotation flow exists.

Enrollment and handoff are native participant actions. The app generates
and keeps a local handoff key for the fixed `watane/channel-handoff/1`
control domain, separate from the publisher seed. Only these native
participant actions request a handoff attestation. To enroll, persist a
fence under the own append mutex to disable app channel writes across
restart. Export the actual own head and a scoped attestation marked
`enroll` for the configured controller, channel and current state
revision, or the absent-state value for initial enrollment. Give the export and
attestation to the participant for submission to the control ref
(dist 5.2.1).

Read the current protected state ref through the authenticated GitHub API
using the configured controller repository id, ref and a read-only
credential. Fetch the record from the exact tip commit returned by that
read. Redirects to another origin, an unavailable or stale record, a
controller or publisher mismatch and an older state revision fail closed.
Match app mode, holder, generation and granted head against the enrolled
key and persisted slot. Refuse any previously closed generation. Verify
the signed channel through that head and import it before appending. The app's local history must extend that
head. Check the current record before prompting and again under the own
mutex before append. Each app statement uses its usual consent.

On return, under the same mutex, durably close the slot before emitting a
handoff-key attestation marked `return`. Bind its controller, channel,
app holder, exact generation, granted head and final head to the signed
continuation, including an unchanged head. Give the proof and continuation
to the participant for submission through the control ref. A restart can re-export the same proof but
cannot reopen a closed generation. Configuration and P17 signatures
still use their own app paths.

### 8.2 `POST /api/search`

Request: `Content-Type: application/json`,
`{"text": string, "publisher": string|null, "interface": string|null}`
(`text` may be `""`; its limit is dist's `Query`). In `spawn_blocking`:
`dist.search(&Query)`. No consent: a search reads only what the
participant chose to read, and gives no authority. It makes no network
request (dist 5.10), so it never waits on a web host.

| Result | Status | Body or code |
|---|---|---|
| searched | 200 | `{"indexes": <number of chosen indexes, own excluded>, "results": [Result]}` |
| bad JSON, a `publisher` that is no key, an `interface` that is no interface name, `text` over dist's limit | 400 | `bad_request` |
| dist did not open (APP-F-2) | 503 | `unavailable` |
| any other read failure | 500 | `unavailable` with the cause (as 8.1.1) |

```text
Result {release (ReleaseRef), name, summary, link (link text) | null,
        publisher: {key, name: null | string, fingerprint},
        status: "ok" | "compromised", checked_at: null | number, unchecked_since: null | number,
        via: [{kind: "own" | "followed" | "index", index: null | key, through: null | key, note}],
        offers: [string], events: [string], uses: [string],
        origin: null | string}                     // ReleaseRef text
```

Derived from `dist::Hit` as `HitView` (section 7) is, in snake case, with
these differences: `publisher` always has its `key`; `via.index` and
`via.through` are key texts, not `Party`; no `slug`, `version`, `verified`
or `installed` (the `release` text holds slug and version). `uses` holds
the interfaces of the call and subscribe grants. The route exists for
`watane-dev search` (dev 10).

### 8.3 `POST /api/fetch`

Request: `Content-Type: application/json`, either `{"link": "<link
text>"}`, a link **with** a slug, or `{"release": "<ReleaseRef>"}`; not
both. In `spawn_blocking`: for a link, `Link::from_str`, then
`dist.read_link(&link)` (dist 5.11: no follow, no record; a link on a local
address is refused as a listed base is). For a release,
`ReleaseRef::from_str`, then `dist.fetch(&release)` (dist 5.7 and 5.11: a
channel with a record, or one that a stored listing names; no follow). dev
uses the second form for the providers of a provider.
The answer is the package itself, so no file is written and none is left
behind:

| Result | Status | Body or code |
|---|---|---|
| fetched | 200 | `Content-Type: application/octet-stream`; the package bytes; headers `Watane-Release: <ReleaseRef>` and `Watane-Package: <package id>` |
| bad JSON, both or neither field (including both null), a link or release that does not parse, a link with no slug | 400 | `bad_request` for non-JSON or wrong shape: non-object reads `give link or release: the body must be a JSON object`; a non-text sole `link` or `release` reads `give link or release: link must be text` or `give link or release: release must be text`; a repeated key reads `give link or release: duplicate field <key>` and never reaches dist; an unknown key reads `give link or release: unknown field <key>`; both/neither fields keep exactly `give link or release`; non-JSON reads `give link or release: <serde_json syntax cause>`. A link or release that does not parse, or a link with no slug, keeps `bad_request` and its plain cause |
| `NoRelease`, `Withdrawn`, `Compromised` | 409 | `fetch_refused` with dist's cause |
| `NotFollowed` (no base known for a release), `BadUrl` (a local address) and any other `DistError` (a read, a hash or a package check failed) | 502 | `fetch_failed` with dist's cause |
| dist did not open (APP-F-2) | 503 | `unavailable` |

A wrong method on any app `/api/*` route answers 405 with
`{"error":{"code":"method_not_allowed","message":"use POST"}}`
(`use GET` for releases), and an `Allow` header. HEAD has no response body,
as HTTP requires.

No consent: a fetch installs nothing, grants nothing, signs nothing and
follows nothing; its only lasting effect is a verified package in dist's
cache and the read entries in `<home>/log/` (dist DD-29). The route sets
`DefaultBodyLimit::max(65_536)` to match host's 64 KiB API limit; the answer is at
most dist's package limit. `watane-dev new --from` and `add --release`
use it (dev 10). The route never answers a confirmation.

## 9. Identity, publish and follow

Realises: F-CONF-2, F-INST-4, F-INST-7, F-INST-8, F-INST-12, F-INST-15, APP-F-28, APP-F-29, APP-F-30, APP-F-31, APP-F-34, APP-F-35, APP-F-36, APP-F-37, APP-F-38, APP-F-39, APP-F-40, APP-F-41, APP-F-42, APP-F-43, APP-F-44, APP-F-45, APP-F-46, APP-F-49, APP-F-89

### 9.1 Identity and site

- `Dist::open` creates the identity at the first start, offline.
- `status.identity` comes from `dist.identity()`, `dist.fingerprint()`,
  `dist.own()?.name` and `dist.own_confirmed()`.
- `identity_set_name` calls `dist.set_name(name)`; the participant sees the
  `profile` request.
- `site_set_url(url)` calls `dist.set_site_url(url)`. `status.site` is
  `dist.site_dir()`, the URL and `dist.own_link(None)`. The participant
  puts the site folder at that URL and shares the link (J3).
- After a restore, `ownConfirmed` is false. The identity view then asks:
  "Link to your published channel" or the checkbox "This identity never
  published". The answer goes to `identity_confirm_own`, which calls
  `dist.confirm_own(Some(&link))` or `dist.confirm_own(None)`. The view
  says that a wrong "never published" forks the channel.

### 9.2 HostConfirm, DistConfirm and the parties cache

P16: app implements host `FollowedKeySource` in process. It maps `Dist::followed()` records to `(ChannelView.channel.to_string(), ChannelView.base, matches!(ChannelView.status, Status::Compromised { .. }))` when `followed` is true, including derived follows. `base: None` remains `location: none`. Exclude own identity and non-followed indexes; never fetch for this read. A missing dist is `unavailable`.

```rust
pub(crate) struct Parties { names: RwLock<BTreeMap<String, String>>, own: RwLock<Option<String>> }
pub(crate) struct HostConfirm { pub broker: Arc<Broker>, pub parties: Arc<Parties>, pub host: OnceLock<Weak<Host>> } // impl watane_host::Confirm
pub(crate) struct DistConfirm { pub broker: Arc<Broker>, pub parties: Arc<Parties>, pub dist: OnceLock<Weak<Dist>> } // impl watane_dist::Confirm
```

- The parties cache remembers profile names and the own key (`you`). Core fills
  it at startup and after changes, and before rendering every channel it shows:
  followed/chosen/listed/included/skipped channels, search and pick publishers,
  fetched releases, installed and planned publishers, origins, grant providers
  and bind targets. The API fetch route uses the same cache, so a later
  HostConfirm can name fetched channels without any dist call. `dist.channel(key)` reads the local log only, including for
  channels that are not followed. New reads augment the cache rather than
  dropping an unfollowed fetched channel. HostConfirm only reads this cache;
  it never calls or waits on dist. DistConfirm holds a weak dist reference and
  fills the parties named by its sign request from local channel views before
  asking the broker; no network read or reference cycle is introduced. A
  failed profile read is shown in the sign details with its full cause.
- The parties cache also memoizes each local `ChannelView` by dist home and
  channel key. Reuse requires the same `dist.heads(Some(&[key]))` state
  (entry identity, sequence and fork mark) and the same mtime, length and inode of
  `<home>/dist/follows.json` and `site.json` (the own channel's base; dist
  rewrites both by rename). The stamps are read before the view is built, so
  a concurrent write can only cause one extra rebuild, never a stale reuse.
  Missing files have their own stamp; other metadata failures retain their cause.
  The key does not cover `listed_by`, which depends on index channels' logs:
  the app never reads `listed_by` from a memoized view.
  `cache_channels`, followed views and installed origins share this memo.
  The followed key list comes from dist again whenever the follow stamp changes.
  Party lookups during the manager poll reuse the same followed, own and related channel views.
  On each poll, `party_views` still reads index views through `dist.indexes()` outside the memo.
  The installed-mod snapshot also shares its followed views with the related-channel walk
  and looks up origins in that snapshot when rendering the rows.
  Every render still traverses the related channels and remembers their profiles,
  using memoized views where valid. `Core::mods()` reads `host.mods()` once and
  shares that snapshot's names across all rows.
- HostConfirm receives a weak host reference immediately after `Host::open`,
  avoiding a host/confirmation reference cycle while resolving installed providers.
- `HostConfirm::install(InstallRequest { entries, requester })` (also an
  update with new grants) gives `Request::Install` (`by_program` for
  `Requester::LocalApi`), one `PlanMod` per `PlanEntry` in order:
  `replaces` from `Change::Update`, `new` for each of `new_grants` (but
  `kept` in its place for `Storage` when `kept_state`, 6.3), `uses`
  from `providers` (looked up in `entries`, else `host.get`). It awaits
  `broker.ask`, and maps each `{local, key}` to the `(LocalName, Grant)` of
  `Answer::Approve { withhold }`.
- `DistConfirm` maps dist `SignRequest::ConfigSave` to `Request::ConfigSave` (6.3) and refuses it when no `configuration_save` is in progress. It maps `SignRequest::Statement` (dist 3) to `Request::Sign` with the details of section 6.2 and `signer` from its channel and fingerprint. It maps `SignRequest::ModSign` to the app-owned `Request::ModSign` of 6.2, field by field. It asks the broker for both and maps only Approve and Deny to dist `Decision`; for these and for `Statement`, a request nobody answered also leaves its cause on the asking thread (`consent::note_unanswered`) for the caller's message (APP-F-18). WIT `refused` carries no cause, so `AppIdentitySigner` writes it to the app's log. It never calls `set_name`, `publish` or `withdraw` (dist holds its own lock during the call). P17 `AppIdentitySigner` (over a `Weak<Dist>`) implements host 6.12 `IdentitySigner`, and `HostConfirm::identity_signer` returns it from its own `dist: OnceLock<Weak<Dist>>`, set when the node opens (before that it returns `None`, host `no-app`): `public_key` reads `Dist::identity`, and `sign` maps the host-owned ask field by field to dist 3 `ModSignRequest` and calls `Dist::sign_mod_bytes` on the host's calling thread with the live-grant callback. It returns the host-owned `IdentitySignResult` or maps dist 3.1 errors, and their log equivalents, by the table of host 6.12. In 0.2.0 (A4) `identity-sign.sign` is async (`spec/design/S434.md` 1.3) and the host runs this call off its store's thread, so the wait for the person holds no guard; the 600 s bound of 6.3.1 stays.

### 9.3 Follow

`channel_follow(link)`: `Link::from_str`, then `dist.follow(&link)`;
`channel_unfollow(key)`: `dist.unfollow`. `channels_list` maps
`dist.followed()` to `ChannelRow`. The status is `compromised` for
`Status::Compromised`, `failed` with the cause of the last
`Outcome::Failed`, else `ok`.

The row shows `partyLabel(channel)`, then `Read <ago>` from `readAt`
(the serialized `read_at`) for `ok` (nothing while `readAt` is null: only
`refresh` sets it, not `channel_follow`), `Couldn't read: <readProblem>` for `failed`,
or `Compromised` for `compromised`. For a failure, the row uses the
`readProblem` words in place of the technical cause:
- Network error: `Could not connect to the publisher's site`.
- Timeout: `The publisher's site took too long to respond`.
- Not found: `The publisher's site did not have the channel`.
- Other HTTP status: `The publisher's site returned an error (HTTP <status>)`.
- Other failure: `Could not read the channel data`.

A compromised row also gives the explanation and advice from Find
(APP-F-44). Updates keeps the complete cause in its failed-channel card
(5.3.6). The base URL
may be the row's `title`; the visible row text uses the party and status words.

### 9.4 Install from a link

`install_link(link)`:

1. `Link::from_str(link)`; a link with no slug: `dist.follow` it and answer
   `bad_input` "the channel is followed; the link names no mod".
2. `dist.open_link(&link)` gives `Fetched { package, entry, .. }`, as
   `Source::Release { package, entry }` (host 2.4: the typed values, both
   already checked by their decoders).
3. Loop: `host.plan_with(sources, binds)` (`binds` starts empty). For
   each `MissingProvider` of `plan.missing()` with `release: Some(r)`:
   `dist.fetch_for(&r, <key of m.needed_by, None when local>)` (dist
   5.11), and add it to `sources` as in step 2. When that fetch
   fails, run the pick of 9.7 with its cause; it adds a source and binds,
   or ends the install. One without a `release` (a local
   provider): `missing_providers`. Stop when nothing is missing. If a
   round adds no source and no bind, or after 32 rounds:
   `missing_providers`.
4. `host.install(plan, Requester::App).await` (the consent view through
   HostConfirm).
5. For each `Fetched` of this install (the hit of a pick too) whose `link` is set and whose
   channel is not followed, `node.follow_derived(&link)` (dist 5.11, DD-29), so
   that a provider's updates and withdrawals keep coming. A failed follow
   does not undo the install; it shows as that channel's failure
   (APP-F-37).

6. Return `{installed: [local], followed: [label]}`. `followed` contains the
   `words::party_label` of each channel followed after the command that was
   not followed before it started, including providers. It is empty for an
   already followed publisher; a failed follow adds no label.

dist and host verify. The app passes their cause through (APP-F-37).

### 9.4.1 Complete plan and saved configuration

The app, not host, repeats the `plan_with`/`dist.fetch_for` loop of 9.4
until no provider is missing. A failed fetch invokes the existing 9.7
pick; no source is silently substituted after approval. `host.install`
refuses an incomplete final plan. After one successful whole-plan install,
9.4 step 5 follows provider channels; a follow failure leaves the complete
install in place and is shown as a refresh failure.

`configuration_save` first requires an identity and a confirmed own head (`dist.own_confirmed()`; after a restore the participant confirms it, 9.1, else dist and log refuse and the app names it). It reads the installed published mods, their exact
verified releases, approved grants and bindings through `Dist::pin_for`; it refuses and names any mod whose provider binding cannot be pinned, including a local bind; dist encodes the body,
computes its digest and asks `Confirm::confirm(SignRequest::ConfigSave)`
through the Broker under dist's own signing mutex. Dist signs only the
approved body. The app
writes the canonical signed file under `<home>/configurations/` through
a private temporary file, file sync, rename and parent sync. It does not
expose a save or import route in the local API, host manager, page API or
agent toolset.

`configuration_import` is a main-window action explicitly started by the
participant. In a newly created home, the participant first uses `identity_restore`
to replace the first-open identity with the matching backed-up identity
(9.8). If the file names another identity, import gives a foreign-key
error and prompts for restore; a configuration file alone contains no
seed. Dist verifies the file against that identity and resolves exact
pins using signed bases. For an exact verified file, the app calls `Host::install_initial_configuration` (host 3.3, 12.1) with the completed `Plan` and sorted
withheld set (each pinned release's grants minus its signed `approved`); host falls back to whole-plan `Confirm::install` if the catalog revision is not 0 or the one-shot answer is false. The app derives its pending one-shot
digest only from dist's `VerifiedConfiguration`, and arms it only from the
main-window `configuration_import` command. The digest is `plan.initial_digest(&withhold)`. The initial path requires a one-to-one match between the completed plan entries and verified file pins (identity, entry id, package id), and between every plan edge and signed binding; any extra entry or different edge, including a 9.7 replacement, sends the whole plan through normal `Confirm::install`. After `BadSignature` or a foreign identity, the app calls `decode_configuration` and shows the body as an unverified plan (beside the restore prompt for a foreign file); it goes only through `install_existing_configuration` or `Confirm::install`. In a continuing home every import, even an exact valid one, builds a normal whole plan, shows
additions, existing mods absent from the file, grants and bindings, and
calls `Host::install_existing_configuration` (the app asks for the initial path only while it holds no installed mod; host also checks catalog revision 0 and falls back to `Confirm::install`); an unchanged plan is still
shown and explicitly accepted. Import never removes an existing mod
implicitly. A changed,
foreign or unsigned file has no consent authority anywhere. Missing or
withdrawn pins are shown as disabled differences; the participant may
cancel or, for a provider pin, pick a verified replacement through 9.7 and
confirm the rebuilt whole plan. The 9.7 pick replaces a pin that another
plan entry needs as its provider; a top-level pin (one nothing needs) has
no pick and is shown with its cause and a cancel choice only. Replacing a
withdrawn top-level release is not built yet (watane#477). A file
whose every pin is unavailable still opens whole-plan consent, with no
mod and each disabled difference; Deny changes nothing. Only a file that
lists no mods gives the `configuration` error. After success, the app calls `dist.follow_derived` for every
pinned channel using its signed link. Its failures are shown and retried
by refresh. The view shows creation time, not an unprovable "older" label; an exact new-home import, which asks nothing, returns a `notice` naming the file's creation time (as the save consent words it) and each pinned release as `<name> <version> by <publisher>`.
No offer, update or install writes a saved configuration file.

Built as: `src/configuration.rs` holds the one-shot slots in `Parties.config` (the save in progress for `DistConfirm`, the `ImportView` that `HostConfirm::install` attaches to a `Requester::App` install, and the armed initial digest that `Confirm::initial_configuration` takes once). Only `Core::configuration_import` arms the digest, and clears all three slots when the host call returns. Limit (accepted): the slots are shared, so a second import started while the first waits for consent overwrites them; the first install then carries the second file's view, and its initial path finds a digest that does not match and falls back to normal `Confirm::install`. No import skips a question this way. The `configuration_save` file is `<home>/configurations/configuration-<created_ms>-<id hex>.watane-config`, 0600 in a 0700 folder. A file that fails verification with `BadSignature` or `ForeignIdentity` and still decodes gives the named `notice` and a whole plan with no withheld defaults; a file that does not decode (malformed, not canonical, a local entry) gives the `configuration` error code with the named reason and no plan. Named differences: a pin not fetched (`missing`), a release not in the file, a version change, a grant the file allowed that is withdrawn here (or the reverse), a binding that differs, and installed mods absent from the file (`absent`).

### 9.5 Refresh loop

A tokio task with `interval(600 s)`; the first tick is at once. Each tick
and each `channels_refresh` run `Core::refresh` in `spawn_blocking`, keep
each `Outcome::Failed` cause, map `dist.followed()` to `[ChannelRow]`, and
refill the parties cache. Core also returns one update ReleaseRef per
installed mod whose publisher report contains a `Change::Release` of its
slug above its installed version and whose newest live version is higher
than the installed version.
Compromised channels produce no automatic updates.

Both callers spawn one independent task per update and return without
waiting for installs or consent. Each task fetches the release in
`spawn_blocking`, shares `install_link`'s provider resolution without the
pick of 9.7 (a failed provider fetch is that update's error), and calls
`host.install(plan, Requester::App)`. Host decides whether confirmation is
needed. Errors, including refusal, are retained by local name with the
target version until a successful app install of that mod clears them.
`channels_refresh` still returns `[ChannelRow]`.

For followed published mods, the offer is the highest version of the slug
with no withdrawal, unless already installed; it can be a downgrade.
Notice priority is compromised channel, installed release withdrawal with
reason, then the last update result, then the channel refresh failure as
`Could not read <channel name, else fingerprint>: <cause>` through
`words::index_read`. Host code `refused` becomes
`You declined the update to <version>.`; every other failure remains
`Update to <version> failed: <cause>` with the whole cause. Local mods
and unfollowed publishers have neither notice nor offer. Text comes from
`words.rs`; the launcher renders it through `textContent` and offers
`Install <version>` via `release_install` (bad ReleaseRef: `bad_input`).
`ModView.offerGrants` contains the offered release's `ReleaseInfo.release.grants`
from the followed `ChannelView`, excluding every grant with a `pkg::same_consent` match among `InstalledMod.grants` (granted or withheld) and their installed scopes: the same set as host `new_grants`. A Call with changed scope is included even when its Grant value is unchanged. Each uses
`words::grant_line(grant, parties, false, true)`. No offer gives `[]`.
A nonempty list adds ` — asks for: <text>, <text>` to the offer button
(in the details; from W37 the Updates card shows the grants as chips and
labels the same button `Review…`, 5.3.6).
`ui/words.js` owns the pure `offerLabel(release, grants)` and
`ownWithdrawal(reason)` functions; `app.js` uses them for the offer button
and own withdrawn release row. Default window tests import that module
for the wording and install a real fixture for the version sibling.
This is derived on every read and survives restart; decline notices remain
in memory only. Each launcher entry keeps its name in `h2` and shows
`mod.version` in a sibling with class `version`, outside Details.

`Status.identity.releases` lists `dist.own().releases`. Live releases have a
reason input and `Withdraw` button. A withdrawn own release reads
`Withdrawn: <reason>`; another publisher's installed release remains
`Withdrawn by the publisher: <reason>`. `release_withdraw` parses the reference
(`bad_input` on failure), calls `dist.withdraw` in `spawn_blocking`, and
does no reason validation itself. It maps dist `BadReason { cause }` to
`bad_input` with `words::bad_reason(cause)`: `invalid character count` gives
`Give a reason of 1 to 280 characters.`; every other cause gives
`This reason cannot be used: <cause>.`. Other dist failures and their
causes pass through. DistConfirm handles signing
consent, including the release and withdrawal reason.

### 9.6 Indexes and search

The main window gets a view **find**: the single search box, chosen-index
chips and results of 5.3.5. The page reads publisher and interface words
from that box; the command still takes the three separate fields. With no
chosen index it says: "Add an index from a link that someone shared with you."
When the own channel is the only index and has no live listings or includes,
its row is hidden and the hint shows alone. Any live own listing or include,
or another chosen index, makes the own row visible again.
watane adds no index by itself (W23). A row of the channels view gets the
buttons "Use as index", "Include in my index", and for each of its mods
"List in my index". "Use as index" sets `derived: true` on `index_choose`.
Row listing buttons use the listed preflight rules and give no base.

The page gets a followed channel's mods with `search` filtered by that
channel's publisher key. The channels row builds its channel and mod links
from `channel`, `base` and the returned slugs; `ChannelRow` needs no extra
fields. `ui/words.js` holds pure party, count, provenance, freshness and
sign-title wording functions, shared by the pages and their wording tests.

- `indexes_list`: `dist.indexes()` mapped to `IndexRow`, the own channel
  first (`own: true`, with its live listings); the own row's `mods` counts
  its live `list` listings. `status` and `cause` as for
  `ChannelRow` (9.3), except an index failure reads `Could not read <index>: <cause>`
  with its profile name, else its key fingerprint. The own row has `you: true`.
- `index_choose(link, derived?)`: parse the link. In `spawn_blocking`, call
  `node.choose_index_derived(&link)` for a row link, or `node.choose_index(&link)`
  for a pasted link. Keep each `Outcome::Failed` cause; refill the parties
  cache; answer `indexes_list`. A failed first read is a command error with
  `Could not read <index>: <cause>` with its stored name, else the link's
  fingerprint (APP-F-37).
  Choosing the own link is `bad_input` "Your own channel is always your
  index." (`words.rs`), not dist's follow text.
- `index_drop(channel)`: `dist.drop_index`.
- Parties: `Via::Index` carries only keys; `HitView.via.index`, `through`
  and `IndexRow.included`/`skipped` take name and fingerprint from the
  parties cache, which Core also fills from `dist.indexes()` and the
  `channel(key)` of each listed channel.
- A search with no hits reads `No mods found`. When the same index lists a hit
  directly and through an include, show the combined provenance once:
  `listed by Ivy through Alice` (with fingerprints beside names); own-index
  provenance reads `listed by you`.
- `search`: as 8.2, mapped to `HitView`. `verified` is `status == ok`
  (every hit comes from a verified channel; a compromised one is not
  shown as verified); `installed` from `host.list()` by `ReleaseRef`
  publisher and slug. The page shows `checkedAt` as `read <ago>`, and
  `uncheckedSince` as `not read since <ago>`, as in 5.3.5. A compromised
  hit shows the compromised tag and explanation, with no install button.
- `install_release(release, link)`: `ReleaseRef::from_str`,
  `Link::from_str`; follow dist 5.10 “Install a hit”. A link naming the release's publisher and slug is read
  with `node.read_link`; if the latest release differs, fetch the exact
  reference with `node.fetch`. Without a matching link, fetch the exact
  reference through the locations already known to dist. Then run steps
  3 to 5 of 9.4, with the fetched release as the first source and derived
  follows only after install succeeds. Return the same `installed` and newly
  `followed` labels as 9.4.
  In interactive install consent, each linked channel the app expects to
  start following is named as `Approving also follows <party> for updates.`
  Follow only fetched releases with a matching plan entry whose change is
  New or Update. The labels use those same releases, excluding channels
  already followed and the own channel. Program, manager and background
  installs show no follow line. A typed HostError::Refused from an interactive
  app install means the participant declined the install. In that case,
  the manager shows `You declined installing <mod name>.` in its normal
  status notice and stays in the current view. The next action clears
  the notice. The command returns `{declined: message}` for this case.
  Other install failures still show their cause in the error line.
- `index_list`, `index_include`, `index_unlist`: `dist.list`,
  `dist.include`, `dist.unlist` in `spawn_blocking`; the participant sees
  the `Sign` request (6.2). dist's refusals before the consent view
  (`OwnListing`, `AlreadyListed`, `NoRelease`, `BadNote`) are command
  errors with dist's cause. `BadNote { cause }` reads as
  `words::bad_note(cause)`: `invalid character count` gives `Give a note of
  at most 280 characters.`; every other cause gives `This note cannot be
  used: <cause>.` (as `bad_reason`, 9.5). `AlreadyListed` reads `already listed`
  for list and `This channel is already in the index.` for include, without a seq.
- The refresh loop (9.5) needs no change: `dist.refresh()` reads the
  read sets too.

Each new command goes into `build.rs`, the `main` capability and the
literal lists of `tests/it/static_config.rs`.

### 9.7 Build on

**Pick** (F-BUILD-3, APP-F-41). For a `MissingProvider` `m` whose fetch
failed with cause `c`, needed by the plan entry `e`:

1. Needed interfaces: each `Call` or `Subscribe` grant of `e.grants` whose
   provider is `m.provider`.
2. Candidates: `dist.search(&Query { interface: Some(<first needed
   interface without its @version>), .. })`, keeping each hit with status `Ok`, the slug of
   `m.provider`, a publisher other than `m.provider`'s, and, for every
   needed interface `n`, an interface `i` with `n.satisfied_by(i)` in
   `release.offers` (for a call) or `release.events` (for a subscription).
   Hits of installed released mods come through the same search (their
   channels are followed). Local mods are no candidates. At most 20, in
   search order. This is a pre-filter; host checks the fit again (host 4.5).
3. No candidate: `missing_providers` with the message `<provider> is not
   available (<c>), and no mod in your indexes fits in its place`.
4. Else `broker.ask(Request::Pick { consumer: e.name, provider: <{provider}
   of section 4>, cause: c, candidates })`. `Deny` or no answer:
   `refused`. `Pick { choice }`: the candidate's hit. If it is not
   installed, `dist.fetch(&hit.info.reference)` (its channel has a record)
   and add it to `sources`. Add `Bind { consumer, provider: m.provider,
   to: "<choice key>/<slug>" }` to `binds` for **every** plan entry whose
   `deps.json` pins `m.provider`, so one pick serves all its consumers;
   each one shows in the install consent.
5. The plan that follows shows each bind in the install consent
   (`PlanMod.binds`), so the participant confirms the pick with the grants.

The pick and the install are two consent views in a row: the pick says
which mod, the install says what it may do. A background update (9.5)
never opens a pick: the installed binds carry over (host 4.5), and a
provider that is still missing is that update's error.

**Origin** (F-BUILD-1, APP-F-42). `ModView.derivedFrom` is the installed
mod's origin. The details show it as `Made from <name or slug> <version> by
<party> (the publisher says so)`, with the name and party from the
parties cache and dist's view of the origin's channel when stored, else
the ReleaseRef text. The install consent and the `release` sign request
show it too (6.2, 6.3). The confirmation adapter retains the origin
reference at the end after ` — `. It starts with
`<name> <version> by <party label>` when the real host has that release;
otherwise it uses the slug, version and cached party label.
`PlanMod.origin` remains nullable text; no consent command or field is added.

**Derived mods** (F-BUILD-4, APP-F-42). For an installed mod with a
`release`, the details call `search` with `origin` `<publisher>/<slug>`
(`dist.search(&Query { origin: Some((publisher, slug)), .. })`); a local
mod makes no call. A bad `origin` text is `bad_input`. The details
list them as `Made from this: <name> <version> by <party>`, each with the
install button of a hit (`install_release`), or `Installed` with no install
button when already installed. The page says `as far as your
indexes list them` above the list.

## Not designed yet

None: every requirement of FUNCTIONAL has a design above.
