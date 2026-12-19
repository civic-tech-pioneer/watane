# host catalog: technical specification

How the catalog capability of `host` works today: the homes, the catalog of installed mods, their plans, installs, grants, binds and releases, and the requests of a manager. It realises the requirements of
[FUNCTIONAL.md](FUNCTIONAL.md). Its sections keep their numbers in `host` (2.4, 3, 4, 5, 6.10), so a `TECHNICAL n.m`
citation anywhere in `host` resolves without naming this file; [the index](../TECHNICAL.md) maps each
number to its capability.

## 2.4 Catalog types

Realises: HOST-F-22, HOST-F-39

Types of `pkg` and `log` keep their own serde forms (section 17). A release
is named by its `ReleaseRef` text `<publisher key>/<slug>@<version>`; the
host does not store a log entry id in its installed catalog. A configuration codec in dist uses entry ids only while checking exact pins; `Source::Release` carries the verified entry during a plan. An identity is pkg's `Provider` text (4.1).

```rust
pub enum Source {
    Folder(PathBuf),                                  // a built mod folder; local, unsigned
    Release { package: Package, entry: Entry },       // a package and its signed release entry (section 5.2)
}

pub struct Plan { /* private: entries, missing, staging dirs, catalog generation, digest */ }
impl Plan {
    pub fn entries(&self) -> &[PlanEntry];             // install order: providers first
    pub fn missing(&self) -> &[MissingProvider];
    pub fn digest(&self) -> [u8; 32];   // BLAKE3 of canonical plan content below
    pub fn initial_digest(&self, withhold: &[(LocalName, Grant)]) -> [u8; 32]; // 4.2, 12.1
    pub fn needs_confirmation(&self) -> bool;          // section 12.1
}
// Serialize as {"entries":[PlanEntry], "missing":[MissingProvider]}. Drop removes the staging dirs.

pub struct PlanEntry {
    pub local: LocalName, pub identity: String, pub slug: Slug, pub name: String,
    pub summary: String, pub version: Version, pub publisher: Option<PublisherKey>, // None: local
    pub package: PackageId, pub release: Option<ReleaseRef>, // None: local
    pub origin: Option<ReleaseRef>,                          // mod.toml [origin] release
    pub change: Change, pub grants: Vec<Grant>, pub new_grants: Vec<Grant>,
    pub object_methods_without_gone: Vec<String>, // pkg 4.7; consent warning for makers and holders
    pub request_scopes: BTreeMap<String, String>, // proposed signed release or local checked package
    pub installed_request_scopes: BTreeMap<String, String>, // Update: installed release/package; else empty
    pub providers: Vec<LocalName>,
    pub edges: Vec<PlanEdge>, // exact requiring interface and selected provider
    pub binds: Vec<Bind>,                                    // the binds in force for this entry (4.5)
    pub optional_grants: Vec<String>,                  // verified pkg mark keys, empty for an old release
    pub affected_by_withheld: BTreeMap<String, Vec<LocalName>>, // Grant::optional_mark() key (pkg 4.2) to affected dependents
    pub kept_state: bool,                                    // 4.2 a `New` entry whose identity's state was kept
    pub kept_folder: bool,                                   // P16: identity has a kept root; consent must name existing files
}
pub enum Change { New, Update { from_version: Version }, Unchanged }
// JSON: {"kind":"new"} | {"kind":"update","from_version":"0.1.0"} | {"kind":"unchanged"}

// Clone, Debug, PartialEq, Eq, Serialize, Deserialize; re-exported at the crate root.
pub struct Bind {                 // 4.5; also Deserialize
    pub consumer: String,         // identity of the consumer: "<key>/<slug>" or "local/<slug>"
    pub provider: Provider,       // the provider that deps.json names; pkg's serde form {"slug","publisher"}
    pub to: String,               // identity of the picked mod, same slug
}

pub struct PlanEdge { pub consumer: LocalName, pub interface: InterfaceName,
    pub required: Provider, pub selected: LocalName }

pub struct MissingProvider {      // also Deserialize
    pub provider: Provider, pub version: Version,   // what a Call or Subscribe grant needs
    pub release: Option<ReleaseRef>,                // `<publisher>/<slug>@<version>`; None for a local provider
    pub needed_by: String,                          // identity
}

pub struct InstalledMod {         // also Deserialize; fields as in PlanEntry
    pub local: LocalName, pub identity: String, pub slug: Slug, pub name: String,
    pub summary: String, pub version: Version, pub publisher: Option<PublisherKey>,
    #[serde(default)]
    pub object_methods_without_gone: Vec<String>, // pkg 4.7, retained for binds-only plans
    pub package: PackageId, pub release: Option<ReleaseRef>, pub origin: Option<ReleaseRef>,
    pub enabled: bool, pub has_logic: bool, pub page: Option<String>, // URL once served and has ui/
    pub grants: Vec<GrantState>, pub links: Vec<LinkView>, pub error: Option<String>,
    pub request_scopes: BTreeMap<String, String>, // P22: checked installed release/package; authority only with granted Call
    #[serde(default)]
    pub binds: Vec<Bind>,         // 4.5; [] when none
    #[serde(default)]
    pub picked_folder: Option<PathBuf>, // P16: native view, even when access is withdrawn
}
pub struct GrantState { pub grant: Grant, pub granted: bool }
pub struct LinkView {
    pub kind: LinkKind /* "call" | "subscribe" */, pub interface: InterfaceName,
    pub provider: Option<LocalName>, pub provider_interface: Option<InterfaceName>,
}
```

## 3. Home

Realises: HOST-F-1, HOST-F-2, HOST-F-3, HOST-F-29, HOST-F-37

### 3.1 Layout

```text
<home>/
  home.json        {"watane_home":1,"mode":"home"} or {"watane_home":1,"mode":"preview"}
  lock             empty file; held with File::try_lock while a host has the home open
  run.json         {"watane":1,"pid":4242,"port":47341,"mode":"home"}; exists only while serving
  installed.json   legacy catalog, migrated once into active generation (section 3.3)
  toolsets.json    {"<toolset>":["<entry>", ...]}  (section 10.1)
  mods/<local>/    legacy package tree, migrated once into active generation
  state/state.redb the private state of every mod (section 7)
  folders/        P16: owner-only fixed parent for host-created per-identity roots (6.13)
  staging/         plan scratch; interrupted uncommitted generations removed at open
  generations/<id>/  immutable package tree and its current installed.json catalog
  catalog.current   decimal active package-tree id; install swaps this pointer atomically
  configurations/  reserved for app-owned signed snapshots; host never reads file bodies
  runs/            one folder per `claude` run and `runs/pids`; emptied at open (19.3)
  runs.*.gone/     a former `runs/` moved aside at open, then removed (3.1 step 3)
  scratch/         scratch workspaces of sessions (19.3)
  log/ dist/ app/  reserved for `log` (opened only by `dist`), `dist` and `app`
  net/             reserved for `net` (../net/TECHNICAL.md 4.5)
```

P21 preview: `--followed-read <file>` supplies fixture rows `{key,base,explicit_followed,compromised,files:{path:base64}}`; omitted means no eligible keys. The host answers from those bytes without a socket; a missing file is 404 with an empty body. No test trust root or loopback exemption is in a normal build.
P22 preview: `--env-fixture <file>` supplies only fixture JSON to `Host::set_env_fixture`; omitted means an empty fixture. Home mode and malformed files fail `HostError::BadRequest`. The environment source is selected once at start and never falls back to process variables.
P16 preview: `home.json` retains its existing shape. `--followed-keys <file>` supplies only fixture JSON to `Host::set_followed_keys_fixture`, empty by default; no fixture is written to the preview home.

`host` never reads or writes `log/`, `dist/`, `app/` or `configurations/`. P16 adds only `folders/` as a host-owned name; it is created at open for existing and new homes, with 0700 on Unix or an owner-only ACL on Windows. Open checks `folders/` itself without following links: it must be a directory owned by the participant with 0700 on Unix or an owner-only ACL on Windows; otherwise open fails closed. It retries only recorded `{path,root_identity}` orphans by the no-follow deletion rule of 6.13. A failed cleanup is logged and skipped, never aborts `Host::open` or other mods, and is retried later. The host never sweeps unrecorded roots, even empty ones; a crash between creation and catalog commit can leave an inaccessible root for the person to remove. Every fixture copy of `host.wit` gains the new interface and manager variant; any plan hash that includes `host.wit` must be recalculated. A preview home has none of them (W5); it does have `state/`,
which `Host::open` creates (3.1 step 6). On shutdown, the host releases
`lock` after all other home resources, including the state database, close.
The run marker can disappear earlier (12.2). Closing asks live run threads to
stop. Their process cleanup may finish after the lock is released. On Unix,
the host explicitly unlocks the file because a child between fork and exec
can still hold the same open file description. Children exec or exit and
do not continue doing host work in a forked copy of the process.

`default_home()`: `$WATANE_HOME` if set and not empty, else
`$HOME/.watane`. It does not create the directory.

`Host::open(home, mode, limits)`:
1. Create the directory if absent. Hold `File::try_lock` on `lock` (std,
   Rust 1.89+) before reading or creating the marker; a held lock is `busy`.
2. If no entry other than `lock` exists, create `home.json` for `mode`.
   Else read `home.json`; a missing or unknown file is `bad_home`; another
   mode is `mode_mismatch`.
3. No pointer and no legacy `installed.json`: discard every `generations/` tree (an uncommitted first install); the catalog is empty at revision 0. For a home created before the whole-plan build, migrate `installed.json` and its
   `mods/` tree once into `generations/<tree-id>/`, then write and sync
   `catalog.current`. On every open read only the generation named by the
   pointer, validate its `installed.json` and package files, discard any
   unreferenced `staging/` or `generations/` tree, and rebuild the runtime
   registry from that complete generation. A missing or malformed active
   generation is `bad_home`, never a fallback to an older generation. The
   pointer rename plus parent sync is the commit boundary (4.3). kill the process groups recorded in
   `runs/pids` that are still this home's runs, then delete `runs/` (19.3).
   A record is a pgid with the boot id and the process's start time (Linux:
   `/proc/sys/kernel/random/boot_id` and field 22 of `/proc/<pid>/stat`;
   macOS: `sysctl -n kern.boottime` and `ps -o lstart= -p <pid>`, both run in
   the C locale, since `kp_proc.p_starttime` needs `unsafe`; `lstart` has a
   one-second resolution, so a pid reused within the same second as the
   recorded start is the limit of the check there).
   A group is killed only when the boot id matches and its leader still has
   that start time; a record without them, or with no live leader, is
   dropped unkilled (item 5). A record is validated before any process
   handle is opened: a pgid of at least 2 and a start time and boot id that parse
   (Linux: a boot id of the form of `/proc/sys/kernel/random/boot_id`, a UUID;
   macOS: a non-empty token); anything else is discarded and logged, and the
   cleanup goes on. `runs/pids` is read as bytes and split
   into lines; each line is parsed into a full record on its own, so a line that
   is not UTF-8 or fails to parse is logged and skipped and the next line is
   still handled; `runs/` is removed only after every line was handled (review
   r8, F8.1 and F8.2; the deputy's ruling). `runs` is opened as a directory
   without following a link (`O_DIRECTORY|O_NOFOLLOW`), and `pids` is opened
   through `openat` on that descriptor, without following a link and without
   blocking (`O_NOFOLLOW|O_NONBLOCK`); a `runs` that is a link, or not a
   directory, is moved aside unread. `pids` is read only
   when it is a regular file, at most 64 KiB; anything else, or the part past
   64 KiB, is dropped with one log line. A bad line is logged as at most its
   first 64 bytes, and at most 16 bad lines are logged at one open; one more
   line gives the count of the rest. The 16 lines are
   shared by every log line of the cleanup (bad lines, leftovers, a read error),
   and a repeated record (the same parsed pgid, boot id and start time) is
   handled once. After the records, `runs` (whatever it is) is renamed to
   `runs.<random>.gone`, so `runs/` is free at once whatever it holds, and each
   `runs.*.gone` in the home is removed: a directory with
   `std::fs::remove_dir_all`, which does not follow a link inside the tree,
   anything else with `remove_file`. The time this takes is in step with what the
   same user put in the private home; a
   removal that fails is logged once and tried again at the next open
  A leader is
   verified as a leader: on Linux, with the pidfd open, field 5 (`pgrp`) of
   `/proc/<pid>/stat` must equal the pid, read with the start time. The check and the signal are one step
  : on Linux the host opens a pidfd of
   the leader, checks the start time and boot id with it open, and sends
   SIGKILL to that exact process through the pidfd (`pidfd_send_signal`), so
   the signal can reach no other process. An open pidfd does not keep the pid
   number from being reused once the process is reaped, so the host does not
   signal the group by its number at open: other members of a crashed run's
   group are left and logged. Where no pidfd exists (macOS, where `lstart`
   also resolves to a second), nothing is signalled at open: the record is
   dropped and the leftover is logged. A leftover process is a lesser harm than
   a signal to an unrelated group. A record is
   identified by its whole line (pgid, boot id, start time); a run removes
   only its own line.
4. Read each installed mod from the active generation with `Mod::read`, compile its `logic.wasm` when
   `logic()` is `Some`, and build the registry (section 6.4). A mod that fails to
   load keeps its record and gets `error`; the host still opens.
5. Recover any timer rows left by an interrupted removal (19.6). Raise
   `run_generation` in the `host` table of state by one (19.1, 7). This creates
   `state/state.redb` at every open, a preview's too.
6. Start the stream worker (19.2) and the timer worker
   (19.6).

### 3.2 Local name grammar

```abnf
local-name = lower *(lower / digit) *("-" 1*(lower / digit))   ; 1 to 24 bytes
lower      = %x61-7A
digit      = %x30-39
```

A local name is a DNS label and contains no `_`, so a tool name
`<local>_<interface>_<function>` splits without doubt. 24 bytes keeps tool
names within the 64-byte tool-name limit of common agent clients.

Derivation for a new mod: a pkg `Slug` already fits this grammar, so take
the slug, truncate it to 21 bytes and trim a trailing `-`. Use it if no
installed mod and no other plan entry has it; else append `-2`, `-3`, ...
and take the first free name.
An update keeps the local name of the installed mod.

### 3.3 Active generation `installed.json`

```json
{
  "watane_installed": 1,
  "generation": 7,
  "mods": [
    {
      "local": "recs",
      "identity": "local/recs",
      "package": "<64 hex chars>",
      "release": null,
      "enabled": true,
      "grants": [{"grant": <Grant>, "granted": true}],
      "folder_binding": {"name":"<32 random hex characters>","device":1,"inode":2},
      "consents": [{"kind": "workspace", "folder": "/Users/a/code"}],
      "links": [{"kind": "call", "interface": "mods:shelf/items@0.1.0",
                 "provider": "shelf", "provider_interface": "mods:shelf/items@0.1.0"}],
      "binds": [{"consumer": "local/recs", "provider": {"slug": "shelf", "publisher": "<key>"},
                 "to": "<other key>/shelf"}]
    }
  ]
}
```

P16: `folder_binding` defaults to null in older rows. It stores a generated name below `<home>/folders`, never a full path, plus `device` and `inode` (the volume serial and file id on Windows). The host resolves the native-only `InstalledMod.picked_folder` path from this binding. It is keyed by installed identity, not merely local name, and remains bound if the import is dropped or the grant withdrawn. A top-level `kept_folders` map (serde default empty) holds `identity -> {name,device,inode}` for roots retained by a keep-data removal; only one root per identity is allowed. An `orphan_folders` top-level list (serde default empty) holds `{identity,binding:{name,device,inode}}` for cleanup retry, never a local name or full path. A new install of the same identity reports `PlanEntry.kept_folder = true` when a kept root exists. It reattaches the identity-checked root only after the new grant is approved. A withheld reinstall retains the root in `kept_folders`, unreachable to the mod; the native installed view still shows its path and delete-data words. An identity mismatch fails closed; no different root is silently substituted.

`generation` is the durable catalog revision in the active `installed.json`. It starts at the initial value 0 and increases on every committed install or lifecycle write. `catalog.current` names the active package-tree id; only an install changes that pointer. A legacy migration commits a noninitial revision even when it imports an empty catalog. The initial-import guard checks this existing revision, not the mod count.
The state table's `generation` raised at each `Host::open` (3.1 step 5) is
`run_generation`; it fences live agent work and is independent of the catalog
number. `optional_grants` on each mod row is a bytewise sorted list of the
verified pkg 4.2 mark keys, default `[]` for old rows. A change only to marks
does not add authority and follows F-INST-7's existing update rule; a new
consent view uses the new verified marks.

`object_methods_without_gone` is the checked pkg 4.7 list kept with each
installed mod. A binds-only plan uses this saved list instead of re-reading the
mod. A catalog without the field reads it as `[]`, so a binds-only plan for
such a row shows no object-method warning; such a catalog holds no mod-defined
objects.

The active catalog file is `generations/<id>/installed.json`; legacy
`<home>/installed.json` is read only during the one-time 3.1 migration.
The existing catalog revision is the new-home guard even when the mods array
later becomes empty; no second import marker is kept.

`release` is the `ReleaseRef` text, or `null` for a local mod; the
publisher is the release's. `binds` (serde default `[]`, so an older
file reads unchanged and `watane_installed` stays 1) lists the mod's binds
in the JSON form of `Bind` (2.4), the same in `/api/plan` and `/api/mods`. Recovery checks that its publisher and slug
form the saved identity. It repacks release folders with source included,
so a package that shipped source keeps the same hash. Local folders
still use `pack(dir, false)`. `consents` (serde default `[]`, so an older file reads unchanged
and `watane_installed` stays 1) lists the consents the mod holds as an
origin client (19.7; omitted from the file while empty): `{"kind":"workspace","via":"<identity>","folder":"<canonical path>"}`,
`{"kind":"account","via":"<identity>","account":"openai"}`, `{"kind":"toolset","toolset":"<name>","functions":["<local>_<interface>_<function>", ...]}` (the functions the participant consented to, 19.5).
They follow the record's life like grants: kept across an update, deleted by
`remove`. Slug, version, name, summary and origin are
read from `generations/<active-id>/mods/<local>/` at open; they are not repeated here. A lifecycle write (enable, disable, grant, revoke, consent, bind or remove) rewrites the active `generations/<id>/installed.json` in place: serialize with `generation + 1`, write `installed.json.tmp`, sync it, rename over `installed.json`, then sync the generation directory. Only package trees are immutable. An install instead writes the new catalog and package tree under a new generation directory and swaps `catalog.current` (4.3); it also increments the catalog revision once. The active tree id and catalog revision are distinct values.

## 4. Catalog

Realises: HOST-F-5, HOST-F-22, HOST-F-23, HOST-F-24, HOST-F-25, HOST-F-26, HOST-F-27, HOST-F-28, HOST-F-30, HOST-F-35, HOST-F-36, HOST-F-39, HOST-F-42, HOST-F-43, HOST-F-44, HOST-F-45, HOST-F-76, HOST-F-77, HOST-F-78

### 4.1 Identity

A mod's identity is the text of pkg's `Provider` for it:
`<publisher key>/<slug>`, or `local/<slug>` for a mod from a folder. A home holds
at most one mod per identity. Two folders with the same slug are one local
identity: the second is an update of the first.

### 4.2 Plan

Realises: F-INST-1, F-INST-13, F-INST-16

`Host::plan(sources)` runs these steps and returns the first error:

1. For each source, get a package: `Folder(dir)` gives `pack(dir, false)`;
   `Release` runs the checks `kind`, `release_body` and `package_hash` of
   section 5.2. A `ModError` or `PackageError` is `invalid_mod`.
2. Create a random parent under `staging/`; unpack into its absent `mod/`
   child. `package.unpack(staging/<16 random hex>/mod/)` gives the `Mod`.
   Remove the parent and its contents when staging ends, including on error. For a
   release, run the check `mismatch` (5.2). Run the import check (5.3).
3. Two identical sources with one identity: `invalid_mod` ("twice in one plan").
   Two different packages for one identity: `plan_conflict`, naming that identity.
4. `change`: no installed mod with the identity gives `New`; the same
   package id gives `Unchanged`; else `Update { from_version }`.
5. `local`: kept for an update; derived for a new mod (section 3.2).
6. `grants` = `mod.grants()` and `optional_grants` = the checked pkg 4.2 marks. `PlanEntry.request_scopes` comes from the proposed signed release or checked local `mod.toml`; `installed_request_scopes` comes from the installed release or package on Update. `new_grants` = the declared grants with no `pkg::same_consent` match among installed grants and their approved scopes (all for `New`). An unchanged Call with a changed scope is new for consent. `Plan::needs_confirmation()` (12.1) and the app offer list use this `new_grants` set; a scope-only update asks. `kept_state` is true when the change is `New`
   and the state database holds the table `s/<id>` of the identity (7) with
   at least one record: data that a `remove` without `delete_data` kept
   (4.4), which reattaches when this install commits. Otherwise it is false.
   A plan never sees a `remove` half done: the removal deletes the data
   before it releases the catalog mutex (4.4), so a plan made against the
   new catalog generation reads the state that remains. It changes no grant:
   `Storage` stays in `new_grants`, and the app says that the data is kept
   (app 6.3).
   `PlanEntry.object_methods_without_gone` takes the checked pkg 4.7 list for
   each supplied maker or holder. For an installed mod included only because
   its binds change, the entry uses its saved `InstalledMod` list (3.3).
7. Links, computed over the catalog as it would be after the install
   (installed mods, with plan entries replacing their identities). A grant
   `Call { interface, provider }` or `Subscribe { interface, provider }`
   carries the publisher that `deps.json` pins (`None` for local). The
   candidates are the mods with slug `provider.slug` and publisher
   `provider.publisher` that have an interface `I` with
   `interface.satisfied_by(I)`: `I` in `world().exports` for `Call`, in
   `world().events` (an outlet) for `Subscribe`. when a bind of
   this consumer names `provider` and its `to` is installed or in the plan,
   the candidates are only the mod with identity `to` (4.5). In a preview
   the publisher is not compared: every mod with that slug and interface
   is a candidate (W27).
   - No candidate: add a `MissingProvider` (one per provider and version;
     `release` = `<publisher>/<slug>@<version of interface>` when the
     publisher is set). Two or more: `ambiguous_provider`. One: a link.
8. Refuse a cycle of call links across the whole catalog (`cycle`, with
   the path, first name repeated at the end). a subscription link
   to an outlet in the provider's `world().collects` is an edge from the
   provider (the collector) to the subscriber, because a collect calls
   into the subscriber while the collector's lock is held (6.6). Other
   subscription links are no edges.
9. Order the entries topologically by their links (providers first); break
   ties by local name. `providers` lists the linked providers of each
   entry.
10. Record the catalog `generation`.

A plan with `missing` entries is valid for app 9.4 provider resolution, but cannot be shown for final consent or installed. The app closes the graph by fetching `Source`s through dist; host never fetches a channel or package. If the final plan still has `missing`, `install` refuses `missing_providers`. A conflicting bind or two requirements for one identity that cannot both fit returns `plan_conflict` with the consumer and reason.

The digest is BLAKE3 of deterministic CBOR `[catalog_generation, entries, edges]`: entries sorted by local name contain identity, exact package id and release reference, change, every requested grant, its default approval and optional mark; edges sorted by consumer, interface and provider contain the selected binding. For a normal answer the digest excludes withheld choices, which arrive in `Answer::Approve`. For initial configuration import, `Plan::initial_digest(withhold)` is BLAKE3 of the plan digest followed by deterministic CBOR of each withheld pair `[local: tstr, grant: pkg 7.2 grant]`, sorted bytewise by the encoded pair; it binds the exact signed approved set. `Plan::digest()` and `InstallRequest.digest` carry the same 32 bytes. `Approve` returns this digest with the withheld set. The host checks both digest and catalog generation after the answer; a mismatch is `stale_plan` and the app replans. `affected_by_withheld` uses each grant's `Grant::optional_mark()` key (pkg 4.2) and is the transitive reverse dependency set of a grant's provider edge (including its holder), sorted by local name.

Accepted risk: the app echoes the host's digest, so this check adds no independent guarantee beyond the generation check while host forms the view and plan from one `Plan`. The one-shot configuration import must derive its digest in app from the verified signed configuration rather than echoing a host-supplied value. A local program of the same OS user that deletes `catalog.current` can make open re-migrate legacy files; this is within spec/TECHNICAL 6's local-home-control limit.

The P22 Call consent carry-over rule is pkg 5.1 `same_consent`, comparing `same_authority` and exact approved scope bytes or both absent. Plan and commit use the same rule; commit applies the participant's `withhold` answer before carrying any old `granted` bit. An updated Call whose scope changed and was withheld stays ungranted, even if its interface version alone would match. Manager requests and the initial configuration import use the same check. The scope is derived from the pinned release, so saved configuration has no new field (12.1; dist 4.1.1).

### 4.3 Install

Realises: F-INST-2, F-INST-4, F-INST-7, F-INST-12

`Host::install(plan, requester)`:

1. Take the install mutex (one install at a time). If the generation
   changed since the plan: `stale_plan`. If `missing` is not empty:
   `missing_providers`.
2. Confirmation (section 12.1) gives the withheld grants. The initial-configuration path takes `withhold` from the exact signed configuration: for each release, its declared grants minus the signed approved grants. It checks every pair belongs to that entry, and the one-shot app answer binds the plan and withheld set. A changed or substituted entry cannot use this path: the entire plan goes through `Confirm::install`.
3. Granted set of each entry: `New`: `grants` minus withheld. `Update`: apply `withhold` first; carry an old granted grant only when `pkg::same_consent` matches both authority and exact scope, then add newly approved grants. A changed scope withheld by the participant stays ungranted, even if its Call authority matches.
   P16 folder: the existing grant formula carries a held `PickedFolder` binding through confirmed and automatic updates alike. Withholding applies only to a newly imported grant. If an update drops the import, the root remains bound to the identity but is unreachable; a later re-import, once approved, reattaches that same identity-checked root. A first grant with no kept root creates one at commit. A withheld reinstall retains the kept root without access; its `InstalledMod.picked_folder` still shows the kept path. A denied or failed install grants no access; a crash root is an accepted limit (spec 6 R1.3).
4. Materialize all changed packages under a new `generations/<id>/`, copy or hard-link unchanged packages from the active generation, and write its complete `installed.json` with newly calculated links. No mod starts during this work. Package verification is already complete in `plan`; a failed stage returns `stage_failure` naming its mod and leaves the old pointer active.
5. Sync every new file and directory on Unix. On Windows, flush each new file with a writable handle; `File::open` cannot flush a directory, so publish the flushed pointer with a write-through rename. Create the temporary pointer under `staging/` with no-follow exclusive create, sync it, rename it to `catalog.current`, then sync the home directory on Unix. This is the one commit point: a crash exposes the old or the complete new generation, never a partial plan. A pointer sync failure is reported; reopen reads the durable pointer and recovers deterministically.
6. Build and swap the runtime registry from the committed generation, then send reloads and call `Confirm::installed`; return the `InstalledMod` of each plan entry. On restart, 3.1 performs the same registry build. Delete orphan generations after the swap; their cleanup failure cannot undo the install. Dist's follow records stay outside this generation: app 9.4 step 5 follows only after success, and a failed follow does not undo an install.

**Preview install (D002).** When the mode of `home.json` is `preview` (3.1),
step 4 also sets `enabled = true` on every mod the install was supplied (new,
updated or unchanged), in the same `installed.json` write; the write happens when any
`enabled` flag changes even if every package is unchanged. Step 6 then sends
`reload` to the pages of each mod that became enabled and reloads the timers,
as `enable` does (4.4, 19.6). The state of the mod is untouched. A mod outside
the supplied set keeps its flag, one in the plan only through a changed bind
included. A failed plan or install enables nothing: the catalog
is not written. The rule is keyed on the home's mode alone: in a participant
home every install, whoever the requester (`App`, `LocalApi`, a manager), keeps
its consent path and each flag as it was. In a preview a manager's
`request-install` and `request-enable` still fail `refused` ("a preview has no
consent view", 6.10). Accepted cost: a re-serve ends the disable of every mod it
supplies, providers included.

### 4.4 Enable, disable, remove, grant, revoke

Realises: F-INST-5

Each serializes its catalog write and registry swap under the catalog
mutex. Install serializes confirmation requests separately. A lifecycle
write invalidates an outstanding plan, including while consent is pending.
Install checks the generation again before committing.

- `disable`: `enabled = false`. The mod gets no call, no tool and no
  delivery; a consumer's call into it fails with `not_granted` ("provider
  <local> is disabled"); its `/events` streams end; its page answers 404.
- `enable`: `enabled = true`; send `reload` to its pages.
- `remove(local, delete_data)` interrupts the mod's active calls, waits for
  their call lock, and only then takes the global removes gate (6.3). After
  getting the call lock, removal drops the mod from
  the registry; the unreferenced package stays in the active immutable tree until the next install builds a new tree. If `delete_data`, it deletes its state
  (section 7) while it still holds the catalog mutex, so that no plan sees
  the new catalog without the deletion (4.2 step 6). The lock order is the
  write transaction first, then the catalog mutex, as in a timer commit
  (19.6). Links to it become unbound; toolset entries stay and give no
  tool; kept state reattaches when the identity is installed again.
- P16 folder API: `Host::grant_folder(&self, local: &LocalName) -> Result<(), HostError>` is app-only after the participant acts in native mod details; it checks declaration (`not_declared`), returns `bad_request` if already granted, and returns `internal` (`HostError::Internal`) for a missing or uncreatable parent. Under the catalog write lock, it rechecks the installed identity, import declaration and grant state against concurrent update or revoke, reattaches an identity-checked kept root or exclusively creates a new one, then grants access; it never replaces a bound root. `Host::grant(local, &PickedFolder)` refuses with `HostError::BadRequest` (`bad_request`). `InstalledMod.picked_folder: Option<PathBuf>` (serde default null) exposes the resolved path to the native app even while withdrawn or absent from the current import; `manage.mods()` omits it. The catalog stores the generated root name and file identity (3.3).
- P16 folder: `revoke(PickedFolder)` cuts off new operations but keeps the root and files bound to the installed identity. `remove(delete_data=false)` keeps them with that identity for reinstall; `remove(delete_data=true)` cuts off access and deletes the folder bound to the installed row by the checked rule of 6.13. A failed deletion leaves an inaccessible orphan keyed by binding and identity for retry at open, never a reusable grant. `grant(PickedFolder)` refuses with `bad_request`; only app-only `grant_folder` reattaches the kept root or creates a root for an identity with none. A manager may withdraw but cannot request this grant.
- `grant` and `revoke`: only for a grant in `mod.grants()`, else
  `not_declared`; they set `granted`. The app calls them in process after
  the participant acted, so the host asks nothing.
- `disable`, `remove`, an update and a `revoke` of `ClaudeCode`
  or `ClaudeCodeShell` end the streams and close the handles that depended on
  the mod or the grant, also those whose origin client it is (`gone`; 19,
  Terms; 19.2, 19.5). A disabled mod's own timers wait and a removed mod's are
  deleted (19.6); another mod's timer that carries it as origin client fires
  with its own mod as origin client. After saving the catalog, `remove` rewrites
  the origin of every other mod's timer that carries the removed mod's identity
  to that timer's own mod: a local mod's identity is `local/<slug>`,
  so a later local mod with the same slug has the same identity and must not
  find the removed mod's authority waiting in a timer (HOST-S-62). `remove`, a
  `grant` of `Manage` and an update whose approval grants `Manage`, drop the names `<local>_…` of that mod (3.2: no `_` in
  a local name) from the `functions` of every stored toolset consent (19.5,
  19.7), in the same write, so that a later mod under that local name, or a
  mod that became a manager, reaches no agent until a new consent (HOST-S-65).
  `remove` runs in this order: the catalog change, then everything that
  protects authority (the streams end, the timers are rewritten, the state is
  deleted), then the folder; a failure of a later step is reported and undoes
  none of the earlier. An install waits for a `remove` in progress (one lock
  held for the whole removal), so no install sees the name free while a row or
  a stream still carries the removed install.
  `withdraw_consent(local,
  consent)` removes one consent, like `revoke` for a grant, and ends its
  dependent streams and closes its dependent handles (19.7). A consent is
  given only through `Confirm::consent`; the app never writes it.
- a manager's `disable` and `withdraw` (6.10) call `disable` and
  `revoke` here, so the same rules hold; it reaches `enable`, `grant` and
  `remove` only through a request that the app decides.

### 4.5 Binds

A bind is the participant's pick of a provider (F-BUILD-3, W26). Only the
app makes one: it calls `plan_with` in process after the participant
answered a pick request in the consent view (app 9.7). The local API has no
bind field (section 11), so `/api/install` can never pass one.

`plan_with(sources, binds)` runs 4.2 with these rules:

1. Each bind must name a consumer that is a source of the plan or an
   installed mod, a `provider` that is in that consumer's `deps.json`, and a
   `to` whose slug is `provider.slug`, whose identity differs from the
   pinned identity of `provider`, and that is installed or a source of the
   plan (so a pick always takes effect in the install that confirms it); at
   most one given bind per consumer and `provider`; duplicate or invalid binds
   return `bad_request` naming the bind. Different
   consumers may pick different providers for the same pinned `Provider`.
2. The binds of an entry are the given binds for its identity, then the
   binds of the installed mod with that identity (an update keeps its
   picks), one per `provider`, given ones first. A bind whose `provider` is
   no longer in `deps.json` is dropped.
3. Step 7 of 4.2 uses the bind while `to` is installed or in the plan.
   The usual check holds: `to` must offer each interface that the consumer
   needs (`satisfied_by`), or the provider stays missing. A bind never
   widens a grant: the consumer's grant keeps the pinned `Provider` as its
   key, and `revoke` and `grant` act on it as before. `caller.request-scope()` resolves that grant for the bound `to` when it serves the call; it never exposes the scope to the pinned provider while `to` is chosen. The pick and bind consent show the exact scope text beside the Call, and choosing a different `to` asks again.
4. `remove(to)` deletes every bind whose `to` it is, in the same catalog
   write; the links recompute (4.3 step 5) with the pinned rule, so the
   named provider binds if it is installed. A later install of `to` brings
   no bind back: only a new pick does. `remove` never fails on a link: a
   consumer whose provider now has no candidate or two or more (possible in
   a preview, W27) keeps that link unbound. If the selected provider's actual
   export is incompatible with an async caller's import, the link is also left
   unbound.

`PlanEntry.binds` and `InstalledMod.binds` list the binds in force, so the
consent view shows each one (app 6.2). An entry with the installed package
whose binds differ from the installed ones is `Update { from_version }`
with `from_version` equal to its version (a **bind-only** change), not
`Unchanged`: install step 4 renames nothing for it, and step 6 writes its
new binds. `needs_confirmation` (12.1) is also true for an entry whose
binds differ from the installed ones, so every new bind is confirmed.

## 5. Verification

Realises: HOST-F-21, HOST-F-28, HOST-F-40, HOST-F-41

### 5.1 Folder

`pack` and `unpack` apply every rule of a mod (pkg), with
`check_component`. Rule `parts` gives F-RUN-1: at least one part, at most
one page and one logic part.

### 5.2 Release

`Source::Release { package, entry }` takes a `Package` and an `Entry`. Their
only constructors are the checked decoders of `pkg` and `log`, so the
package bytes parse and the entry's signature verifies before the host sees
them. The host then checks, in this order; the first failure is `verify`
with its check:

| Check | Fails when |
|---|---|
| `kind` | `entry.kind()` is not `RELEASE_KIND` |
| `release_body` | `Release::decode(entry.body())` (the `body`) fails |
| `package_hash` | `body.package` differs from `package.id()` |
| `mismatch` | after unpack, `body.check(&mod, &package)` fails; the message names the field |

The release is `ReleaseRef { publisher: PublisherKey::from_bytes(*entry.author().as_bytes()), slug: body.slug, version: body.version }`.
`mismatch` makes sure the unpacked mod has that slug and version, so the
ref names this package. The plan entry gets this `release` and its
publisher. Withdrawals and forks are checked by `dist`.

### 5.3 Import check

The host checks the component itself, also when pkg did, because it is the
security core. It reads the import and export names of the compiled
component against `mod.world()`. Allowed imports:

- `wasi:cli`, `wasi:io`, `wasi:clocks`, `wasi:random`, `wasi:filesystem`,
  `wasi:sockets` interfaces at `0.2.x`;
- `wasi:http/*@0.2.x` is not linked; pkg refuses the import at `Mod::read`;
- `watane:host/state@0.2.0` only if `world().storage`; `watane:host/caller@0.2.0`;
  `watane:host/manage@0.2.0` only if `world().manage`;
  `watane:host/followed-keys@0.2.0` only if `world()` holds `Grant::FollowedKeys` (6.11);
  `watane:host/followed-read@0.2.0` only if `world()` holds `Grant::FollowedRead` (6.14);
  `watane:host/env@0.2.0` only if `world()` holds `Grant::Env` (6.15);
  `watane:host/identity-sign@0.2.0` only if `world()` holds `Grant::IdentitySign` (6.12);
- an interface in `world().events` whose functions return a `result<_, code>` (event) or
  `result<list<T>, code>` (collect) (pkg 4.5, 4.7).
  Here `code` is `watane:host/refusal@0.2.0.code`; the host checks the
  compiled result shape and refusal code again at load, also when pkg
  admitted the folder: pkg compares only the async flag;
- an interface in `world().calls`;
- for 0.2.0, each function of a `mods:*` Call import is `async`, and the matching
  provider export is `async`. A world with a `mods:*` Call import has no
  synchronous callable export: component metadata cannot prove that a sync
  export never reaches the import. Pkg refuses any other shape at `Mod::read`
  or `check_component`, including a binary that disagrees with its WIT. The
  host repeats the caller shape check at load and compares each imported
  function's async flag, parameter types and result types with the installed
  provider's actual export when the link is computed. A mismatched export,
  including a different named host resource, fails link computation with
  `no_function` (404); an unbound link remains `not_granted` at call time
  (6.6, 6.7);
- `watane:host/claude-types`, `claude-session`,
  `agent-tools`, `timers`, `reader-stream`, `host-info` and `refusal` always; `accounts` only with an `Http` grant; `agent-access` only for
  the `mods:agent` package; `claude-code` only if
  `world()` holds `Grant::ClaudeCode`, `claude-code-shell` only if it holds
  `Grant::ClaudeCodeShell`; `watane:host/caller` includes `identity` and
  `connection` (the host-owned id for a call on its own page channel).

The allowed imports include the base WASI 0.3 interfaces that a `wasm32-wasip3` guest imports, `wasi:http@0.3` only with an `Http` grant, and `watane:workflow@0.1.0` under a provider-specific Call grant. Every `watane:host` import must be at 0.2.0.

For each callable 0.2.0 host-owned import, host load checks that its compiled
result has the canonical error shape and all `refusal.code` cases of 19.1.
A local WIT copy that cannot encode a refusal is `invalid_mod` before a
linker callback can run; pkg's component check also compares the decoded
async ABI with the declared WIT (pkg 4.9).

Allowed exports: the interfaces in `world().exports` (its calls),
`world().subscriptions`, and the host-only `watane:host/timer-sink@0.2.0` (19.1). Anything else is `invalid_mod` with the name. A
world-level function (not in an interface) is never a call.

## 6.10 Manage

Realises: HOST-F-49, HOST-F-50, HOST-F-51, HOST-F-52, HOST-F-53, HOST-F-54, HOST-F-55

The interface `watane:host/manage` (6.4) is the grant `Manage` (W35,
pkg 5.1). A mod that imports it is a **manager**. Its functions follow the
direction of authority: reads and reductions act at once, because a
hostile manager can then only make things do less; every addition is a
**request** that the app decides in the consent view (F-INST-9 to 11).

**Grant check.** Each function first checks, from the current catalog,
that the calling mod holds `Manage` granted and is enabled; else the call
traps with `not_granted` ("<local> has no grant for
watane:host/manage"), as `state` does (6.4). A manager has a logic part:
a page cannot import anything (pkg 4.6).

**Names.** A function names a mod by its local name (3.2) and a grant by
the WIT `grant` variant, which maps one to one to pkg's `Grant`
(`provider` is the identity text of pkg's `Provider`, 4.1). A name that
does not parse is the failure `bad_request`.
P16 folder: `picked-folder` maps to `Grant::PickedFolder` in `mods` and `withdraw`. `request-grant(picked-folder)` fails `not_declared` for this request kind, even when its import is declared; only the native app give-back may grant it. Older managers whose WIT lacks this variant can fail to decode `mods()` once a holder exists; a later versioned manager WIT is needed to remove that compatibility limit.
P21: `followed-read` maps one to one to `Grant::FollowedRead` in `mods`, `withdraw` and `request-grant`; a give request uses ordinary app consent.
P22: `env(prefix)` maps one to one to `Grant::Env { prefix }` in `mods`, `withdraw` and `request-grant`; a give request uses ordinary app consent and shows filtered matching names. An older manager whose WIT lacks this variant has the same decode limit as the P21 variant.
The no-payload `http-any` case of `manage.grant` WIT maps to `Grant::HttpAny` in `mods`, `withdraw` and `request-grant`. Its manager JSON is `"http-any"`. A give request uses the app's stronger words. An older manager missing this case has the same decode limit while any installed mod holds `HttpAny`. The case is in the 0.2.0 WIT.
P16: `followed-keys` maps one to one to `Grant::FollowedKeys` in `mods`, `withdraw` and `request-grant`. Its request uses the app's normal grant consent. `Http` keeps its existing mapping and authority; only its app words change.

| Function | Kind | Does | Failures (`failure.code`) |
|---|---|---|---|
| `mods` | read | the `mod-info` of every installed mod, in local-name order, from `Host::mods` (2.1); the manager itself included | none |
| `disable(local)` | reduction | `Host::disable` (4.4), after `Confirm::reduced` (12.1); a disabled mod stays disabled (ok), outside a preview install of its folder (4.3) | `no_mod` |
| `withdraw(local, grant)` | reduction | `Host::revoke` (4.4), after `Confirm::reduced`; an ungranted grant stays ungranted (ok) | `no_mod`, `not_declared` |
| `close-page(local)` | reduction | `Confirm::reduced` with `ClosePage`: the app closes the mod's window, if one is open; the host itself has nothing to close | `no_mod` |
| `open-page(local)` | direct | `Confirm::reduced` with `Reduction::OpenPage`: the app opens or focuses the window `mod-<local>`, and opens none while a consent request is open; the call gives no authority | `no_mod`, `bad_request` (the mod is off or has no page) |
| `request-install(release, link)` | request | asks the app to install the release (`Ask::Install`); a `link` of a channel the home does not read gets a first consent to read it (app 17.3) | `bad_request`, `request_open`, `refused` |
| `request-update(local)` | request | asks the app to install the update that it offers for the mod (`Ask::Update`) | `no_mod`, `request_open`, `refused` |
| `request-enable(local)` | request | asks to enable a disabled mod (`Ask::Enable`) | `no_mod`, `bad_request` (enabled), `request_open`, `refused` |
| `request-grant(local, grant)` | request | asks to give a declared, ungranted grant (`Ask::Grant`); `picked-folder` is refused even when declared, because only native app details can reattach it | `no_mod`, `not_declared` (also `picked-folder` request), `bad_request` (granted), `request_open`, `refused` |
| `request-remove(local, delete-data)` | request | asks to remove the mod, and with `delete-data` its state (`Ask::Remove`) | `no_mod`, `request_open`, `refused` |
| `request(id)` | read | the state of a request of this manager; `none` for an id it never got, or that a failed call made | none |

`mod-info` is `InstalledMod` (2.4) field by field except `picked_folder`, which is deliberately omitted: `identity` as is;
`slug`, `version`, `publisher`, `release`, `origin` and the interface
names of `grants` and `links` as their `Display` texts; `has-page` is
true when the mod has `ui/` (`page` may still be `None` before
`serve`); `grant` as in Names above.

`release` is a `ReleaseRef` text; `link` is the link text of the
channel or index that lists it, or `none`. A removal is a request with or
without `delete-data`, and so is `enable`: host/NOTES.md (Q28, Q29) holds the
human's choice, and both answers keep this interface.

**When effects happen.** A reduction, `open-page` or a request is not applied
inside the call. Like an event (9.1), it goes to the store's outbox in order,
and joins the chain effects only when the manager's invoke succeeds. A failed
call reduces nothing, opens no page and asks nothing. After the invoke that
started the chain returns (a top-level call, a tool call, or one delivery of
9.2), and
before the chain's events are delivered, the host applies the chain's
manage effects in order. Before each one it checks again that the manager
holds `Manage` and is enabled, and drops the effect if not.
A detached task that commits after its root invoke has returned applies its
manage effects after that commit, in commit order, on a host worker so a
reduction can safely disable the committing mod. The detached commit's events
use a separate drainer and can arrive before or after its manage effects; the
before-events order above applies to effects of the root invoke. Manage effects
are keyed by the manager's local
name: if it is removed and a new manager with `Manage` takes that name between
commit and apply, the old effect can run as the new manager. This short race
predates detached delivery and is not protected.
If the host cannot spawn the detached manage worker, the chain's queued
manages remain unapplied until another detached commit starts a worker; this
requires an OS thread-spawn failure and is an accepted availability limit
(S592 R2.2).
An effect whose host function fails then (its mod was removed meanwhile)
is dropped and logged; a dropped request ends `denied`.
A read inside the call sees the catalog as it is at that moment, not the
effects queued before it. A `request(id)` for an id that this call queued
returns `pending`.

**Requests.** A request id is 32 lowercase hex characters from 16 random
bytes; the host returns it at once and the request starts when its effect
is applied. In a preview, or a participant home without an app, every
`request-*` fails with `refused` ("a preview has no consent view" or "no
app is attached to decide the request") and queues nothing. Then:

1. At most one request of a manager is pending. A second fails with
   `request_open` ("<local> already has a request open: <id>"), checked
   at the call against pending and queued requests.
2. The host builds `ManageRequest { id, by, ask }`, calls
   `Confirm::manage` when the effect is applied, and polls the future on
   its own thread with a small tokio runtime, so a request needs no
   served host. The future resolves to `ManageOutcome`; the request becomes `approved`, `denied`
   or `failed(<message>)`.
3. When the manager loses `Manage` (withdraw, disable or remove of the
   manager, by anyone), the host drops the futures of its pending
   requests, which removes their consent requests (app 6.1: a dropped
   `ask` leaves the queue); each becomes `denied`.
4. The host keeps the 32 newest finished requests of each manager, in
   memory only. A restart forgets them; a pending request ends `denied`
   with the app (W19).

For an install or an update that the app runs for a request, it calls
`Host::install(plan, Requester::Mod(by))`. With that requester the host
checks at step 1 of 4.3, and again before the commit, that `by` holds
`Manage` and is enabled (else `refused`), and calls `Confirm::install` for
every plan, also one that needs no confirmation (12.1). So an update with
no new grant still reaches the consent view when a manager asked for it.

**The catalog message.** After each catalog write (install, update,
enable, disable, remove, grant, revoke, bind) and each change of a request
state, the host sends `{"type":"catalog"}` (8.4) to the pages of every
enabled mod that holds `Manage` granted. A manager page re-reads through
its own logic.

**Who reaches a manager.** The grant is the manager's, whoever calls it:
its page, an agent with a toolset that names its functions, a mod with a
call grant to it, or a delivery. The host does not narrow this; a manager
reads `watane:host/caller` when it cares (dev's template says so). A
request still needs the participant in the consent view (F-AGENT-4).

The refusal of a preview or of a home without an app comes before every
other check of a `request-*`, so a preview answers `refused` even for an
enabled mod.

**In a harness** (2.6), the manage import is linked to fakes:
`mods` and `request` return the file's fake for
`watane:host/manage`, else `[]` and `pending`; every reduction returns
`ok` (`open-page` too) and every request `ok("r1")`, `ok("r2")`, ... in call order across
the calls of one harness (a failed call takes no number), unless
the file fakes it. Each reduction, `open-page` and request is recorded in
`Outcome.manages` as a `ManageRecord`, in call order; reads are not
recorded. A failed call records none.

## Not designed yet

Nothing beyond the entries of the sections above.
