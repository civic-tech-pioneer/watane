# dev release: technical specification

How the release capability of `dev` works today: release-managed projects: the lock of pinned inputs, the keyless helper, the stage, `deps`, and the unattended `release`. It realises the requirements of
[FUNCTIONAL.md](FUNCTIONAL.md). Its sections keep their numbers in `dev` (10.3.1, 10.4.3), so a `TECHNICAL n.m`
citation anywhere in `dev` resolves without naming this file; [the index](../TECHNICAL.md) maps each
number to its capability.

## 10.3.1 Release-managed projects

Realises: DEV-F-56

`watane.lock` opts in to release-managed preparation. Its first format is a
JSON object of at most 128 KiB with `format` (integer `1`), `watane`,
`direct` (the sorted set of direct `ReleaseRef` strings) and `providers`
(records sorted by `release`). `watane` has `version` (an exact distribution
version, in semver grammar: any other text is refused when the lock is read, since a fix pastes it into a shell command) and `host_wit_sha256` (64 lowercase hexadecimal characters from
SHA-256 of the exact host WIT bytes). Each
provider record contains `release`, `base` (a dist channel link with no
slug whose key equals the publisher in `release`), `entry` (`EntryId` text)
and `package` (`PackageId` text). Reject unknown or
duplicate fields, duplicate references and inconsistent slot ownership. The
closure is limited to 32 packages, as in 10.1. Edges come from the verified
packages' provider requirements. Newly discovered bases come from the
maker's explicit link or the signed provider hints of dist 5.11.

`deps init [--offline] [--provider <ReleaseRef> <channel-link>]...` (a sketch, under Not designed yet: the helper needs the entry and package pins, so it cannot discover them) verifies
the given direct releases, resolves their closure, and writes the running
dev version and its host WIT digest to the initial lock. It reports legacy copies to remove
after comparing them to the staged WIT, before the maker commits the
migration.

`deps sync [--offline]` resolves the locked graph through dist 5.7.1 and
materializes a replaceable project view for the existing tools. `check`,
`test`, `serve`, `install` and release packaging use the same offline
preparation for managed projects. `install` passes the staged files to the
9.6 test and pack path, then requests installation and its usual app
confirmation. Providers still need to be installed in the home as in 9.6.
Call `watane-fetch`, outside the builder sandbox, with `<cache>/release-inputs/`
as its cache root (dist 5.7.1). The helper is `WATANE_FETCH` when set (a missing file is `env.deps_platform`), else
`watane-fetch` (`.exe` on Windows) beside the running executable: no `PATH` search, because the helper
belongs to the pinned distribution. A missing one is `env.deps_platform` naming the path looked at. The helper owns that store's internal layout
and its protocol. Map a busy store to `env.deps_cache_locked` (2.2).
The cache is separate from a participant home. An unpacked directory
alone never satisfies a pin.
Missing or invalid inputs stop the build and name the pin and remedy.

### What dev builds

`src/pins.rs` holds the lock and the preparation. `Lock` is read by `read_lock(dir)` (`None` when
the project has no `watane.lock`): every refusal of the format above is `deps.lock_invalid`,
`cannot use <lock path>: <cause>`, the cause naming the field or the pin. Beyond the format:
`format` is `1`; `direct` and `providers` are strictly sorted by the `Display` text of the
release; every `direct` has a record; two records never share a slug; at most 32 records; `base`
is `watane:<key>@<location>` with the key of its release's publisher and no `#slug`; `entry` and
`package` are 64 lowercase hex characters. `write_lock` writes it sorted, as indented JSON with a
final newline, through a temporary file and a rename.

`prepare(dir, lock, env, offline)` runs these steps, and a failure of one stops the rest:

1. The platform pin, before any helper call and with a warm cache too: `watane.version` against
   `CARGO_PKG_VERSION`, then `host_wit_sha256` against the SHA-256 of the host WIT selected for the project's world. Either
   is `env.deps_platform` (2.2) with the setup block below for the required version, ending in
   the command that was run.
2. Offline only: a locked package absent from `<cache>/release-inputs/dist/packages/<package id>` is
   `mod.release_provider_missing` for the first such record, without a helper call.
3. For each record in order, one helper call with `--cache <cache>/release-inputs`, the record's
   `--reference`, `--link <base>`, `--entry`, `--package`, and `--offline` when `offline`. An
   unpacked folder never satisfies a pin: the helper is always called. Exit 0 gives the JSON of dist
   5.7.1; exit 4 is `env.deps_cache_locked`; exit 3 is `deps.verification_refused` with the helper's
   stderr as the cause (the helper does not tell an unreachable site from an invalid input, so
   `deps.unavailable` stays unused until dist separates them); any other exit is `internal`. Dev
   rechecks the result: `reference`, `entry` and `package` are the pin's, and the bytes of the
   returned `path` read as a package whose id is the locked `package`; else
   `deps.verification_refused`. The package is stored by `build_on::store` (legacy
   10.1 folders, never read back for a pin) and, with the stage lock held, unpacked into
   `<cache>/stages/<h16>.providers/<id>/`; that folder is removed and recreated from the verified
   bytes on every preparation, so an edited or planted file there never reaches a stage. Its mod
   must have the record's slug and version.
4. The closure is checked against the verified packages: for each provider and each provider its
   `deps.json` names, the `<ReleaseRef>` its `wit/deps/<slug>/` declares must be a record, and that
   record's `wit/*.wit` must equal the snapshot; a record not reachable from `direct` is refused.
   Each refusal is `deps.lock_invalid` naming the pin.

`stage(dir, lock, prepared, env)` makes `<cache>/stages/<h16>/` (3), under its lock, new on every
run: a copy of the maker's mod (every file but `.git`, `logic/target`, `watane.lock` and
`.watane-dev.json`; a symbolic link is `mod.symlink`) except the generated slots, which are
never taken from the project: `deps.json`, `wit/deps/watane-host` and `wit/deps/<slug>` for each locked slug. A
stage writes nothing in the project; it refuses (`deps.lock_invalid` naming the entry) a generated
folder that holds a subfolder not on the way to a generated file, a link or a non-regular file. A
`wit/deps/<E>` that equals a generated slot name ignoring ASCII case but not exactly (`Reading-List`
for `reading-list`) is `deps.lock_invalid` naming it, in `deps sync` and in a stage, since a
case-insensitive file system would merge the two. `deps sync` also refuses a maker folder of
`wit/deps` whose WIT does not parse as one package; it never removes one. Every other
project-owned `wit/deps/*` is copied. The lock file `<cache>/stages/<h16>.lock` is created when
absent, never truncated, and a link at that path is `internal` naming it: it is never followed. Dev then writes the stage's `.watane-dev.json` (`release_providers` for
every locked provider, each with `folder` set to its unpacked `<h16>.providers/<id>/`, so `deps::local_order` and the preview find the verified folders) and calls
`watane_pkg::materialize_inputs(stage, direct, closure, ASYNC_HOST_WIT)`. A refusal of pkg is reported as
`mod.invalid` with its file. Last, when the stage reads as a mod, the `mods:*` interfaces its world
calls, collects or subscribes to must be exactly `direct` by slug and version, else
`deps.lock_invalid`.

Limit: during a run, the per-stage provider folders are protected only by the stage lock against
cooperating dev processes. A program of the same user that ignores the lock can change them while a
build or preview reads them; spec/TECHNICAL.md section 6 does not protect against another program
of the same user.

`check`, `test`, `serve`, `install` and `publish` of a project with a `mod.toml` and a
`watane.lock` run `prepare` with `offline: true`, then the existing command on the stage. The
outcome then names the maker's folder: `dir` is the canonical mod folder, a relative `file` is
joined to it and a stage path in a message, fix or `next` is replaced by it. `serve --stop` and
the preview key use the stage path, which is the same for every run. A project with no
`watane.lock` never calls the helper and never creates `<cache>/release-inputs/`.
`publish --push` of a managed project is `usage.args` (it needs the maker's git folder). `install` and `publish` pack the stage and keep the consent and home checks of 9.6 and 9.7.

`deps sync [--offline]` runs `prepare` with the given `offline` (no `--offline` argument to the
helper otherwise), makes the stage, and writes the project view: `deps.json` and each file of
`wit/deps/watane-host/` and `wit/deps/<slug>/` (`<slug>` each locked slug), and records each in
`.watane-dev.json` as `generated_view` (a sorted map of relative path to the lowercase SHA-256 hex
of the bytes written). Dev removes or replaces in the project only what it can prove it wrote,
never by guessing from content: before any write, for every path of the new view and every path of
the old record, a file present is replaced or removed only when its bytes hash to the recorded
digest or equal the bytes about to be written. Any other entry (an unrecorded or changed file, a
subfolder, a link, a non-regular file) inside a folder the view writes is `deps.lock_invalid`
naming `wit/deps/<E> holds <entry>`, nothing is removed, and the fix says to move it (a maker
migrating from tracked copies removes them first). With no record (a first sync, or the record
cleared) the same rule applies, so existing files must equal the bytes to be written. A folder is
removed only when it is empty after the recorded files are removed. A file in no generated folder
is never touched, including a `wit/deps/<E>` declaring `mods:<E>` that is not locked. `deps.json`
is dev's whole file: it is replaced without comparison (in a managed project it is dev's own
generated file; a tracked copy from before the migration is in git). A recorded path is used only when every `/`-separated part matches `[a-z0-9._-]+` and is not `.` or `..`
(so `\`, `:`, absolute or drive paths, uppercase and non-ASCII are dropped on every OS); any other names
nothing dev wrote and is ignored. In `deps sync` and every stage, an entry on the way to a generated path
is refused with `deps.lock_invalid` naming it when a case-insensitive or Unicode-folding file system could
merge it with a generated name: under `wit/` and `wit/deps/` any non-ASCII name, and a name equal to
`deps` (under `wit/`) or to `watane-host` or a locked slug (under `wit/deps/`) only ignoring ASCII case;
at the top, a `wit`, `deps.json` or `.gitignore` spelled with other case. `wit` and `wit/deps` must be
spelled exactly in lowercase. An existing `deps.json` is replaced only when its bytes hash to its record in
`.watane-dev.json` or equal the bytes to be written; any other `deps.json` (a maker's, or one edited since) is
refused with `deps.lock_invalid` before any write. `deps.json`,
`.watane-dev.json` and `.gitignore` are written by a temp file of the process's own name, created
new (an existing file is never removed for it), and a rename, never through an existing link or
hard link. A `.gitignore` dev cannot read is refused before any write, never replaced. It adds `/deps.json`, `/.watane-dev.json`, `/wit/deps/watane-host/` and `/wit/deps/<slug>/` for each written
slot to `.gitignore` when a line is absent. Its result is 2.4's, with `changes: null` and
`channels[].freshness` from the helper's `freshness` (`current` is `current`, `cached` is
`unavailable`, `offline` is `offline`) and `head` from its `head`. A project with no `watane.lock`
is `usage.args`.

The running dev version must equal `watane.version`. Hash the exact host
WIT bytes that dev will stage against `host_wit_sha256`, including when
using a restored cache or generated view. The distribution still uses
install 5 checks. Dev needs no copy of its archive. A release-managed checkout keeps
its own WIT, any project-owned non-mod WIT, and the lock in source
control. Dev produces stage-local
`wit/deps/` and `deps.json` for pkg, bindgen and the preview. Outside the
staging area, generated views for repository tests are ignored. Legacy
local `add` and the existing app-dependent forms of `add --release` and
`new --from` continue to work on their existing inputs.

`deps update <ReleaseRef> [--channel <link>] [--offline]` (a sketch, as `deps init`) and
`deps update --watane <version> [--offline]` verify the candidate inputs
before committing changes. With `--offline`, provider reads use only the
verified cache. Provider updates report old and new pins, changed WIT
paths and declarations, grant changes and changes to the transitive closure.

Run the Watane update with the chosen version of `watane-dev`. It hashes
the WIT that binary stages and reports the old and new version and digest.
A `--watane` version other than the running one is `env.deps_platform` with the setup block
for that version ending in `deps update --watane <version> [--offline] [--json] --dir <canonical mod folder>` (as given), and
no write. The setup block of `deps sync` ends with that command as given (`--offline`, `--json`,
`--dir <canonical mod folder>`). `--offline` is accepted: the platform pin never reads the network.
Dev keeps each host WIT it stages (every `prepare` and every update) at
`<cache>/host-wit/<sha256>.wit`, through a temporary file and a rename.
Recheck that file against the old digest before showing a declaration diff.
When old WIT is absent or invalid, report its digest and show the new
host declarations. This still updates the pin on a fresh machine. At the
same version a different WIT digest is a refusal, with no pin rewrite.
Update the lock and affected WIT imports as a single recoverable operation.
Report any unresolved import or graph conflict before writing, leaving the
old project inputs usable.

### Platform setup and retry

Use the existing pinned installer on an Apple silicon (aarch64) Mac, or the Linux CLI
archive of install 4.1 and 5 on a fresh CI runner. For an upgrade, choose
`WATANE_VERSION` and run the matching block from the mod folder. The
final command is the one lock update. For an `env.deps_platform` fix, dev
prints the matching block with the required version assigned instead of
reading `WATANE_VERSION`, and substitutes the original command and
arguments at the end, using the installed binary and canonical mod path
(quoted for the shell as `next` quotes it, without Windows' verbatim
`\\?\` prefix). The Mac block is for macOS aarch64, the Linux block for x86_64
Linux. A release ships no archive for any other platform (install 4), so
there the fix prints no block: `No watane <version> release archive exists
for <os> <arch>: a release ships macOS (aarch64) and Linux (x86_64)
archives only. Build watane-dev <version> from its tagged source for this
machine, then run:`, a newline, and `"watane-dev" <original command and
arguments>`.

Desktop Mac (aarch64):

```sh
v=${WATANE_VERSION:?set WATANE_VERSION to the version without v}
curl -fsSL "https://github.com/civic-tech-pioneer/watane/releases/download/v$v/install.sh" |
  sh -s -- --release "$v" --no-toolchain &&
  "$HOME/.local/bin/watane-dev" deps update --watane "$v"
```

Fresh Linux CI:

```sh
v=${WATANE_VERSION:?set WATANE_VERSION to the version without v}
archive="watane-$v-x86_64-unknown-linux-gnu.tar.gz"
base="https://github.com/civic-tech-pioneer/watane/releases/download/v$v"
stage=$(mktemp -d) && (
  cd "$stage" &&
  curl -fsSLO "$base/SHA256SUMS" &&
  curl -fsSLO "$base/$archive" &&
  awk -v file="$archive" '$2 == file { print; n++ } END { if (n != 1) exit 1 }' \
    SHA256SUMS > archive.sha256 &&
  sha256sum --strict --check archive.sha256 &&
  tar -xzf "$archive"
) && "$stage/watane-$v-x86_64-unknown-linux-gnu/bin/watane-dev" deps update --watane "$v"
```

Use a trusted exact version under install 3.2 and its release checks.
Fresh CI can discard the staging archive once extracted. A normal CI
build of an unchanged lock uses the version in the lock and runs
`deps sync`, then `test`, in place of `deps update --watane`.

## 10.4.3 Unattended release and resume

Realises: DEV-F-55

`release --dir <mod> [--resume <request-id>]` dispatches the enrolled
channel's protected controller workflow using the caller's `gh`
authorization. A new request identifies the configured source repo, exact
commit and mod path, and the version from `wit/world.wit`. A resumed
request names the existing immutable release intent. Dev holds no key.
The source checkout's `watane.release.toml` names `controller_repo`,
`workflow` and `ref_name`; the protected controller validates them again.
The controller's keyless preparation job uses the internal
`release --dir <mod> --package-output <file>` form to run the test pipeline
and write a package with `create_new`; `--no-source` is available for a
multi-mod source repository. This form does not dispatch or read an identity.
Report the request id and run URL promptly, then report completed stages
and the exact release and link when available. A dispatch denial names
the caller or repo configuration to correct. `publish` continues to use
the app, including for participants who use their own static host.

The controller accepts enrolled repo and mod paths from protected source
branches after the required check runs from the configured named apps on
that exact commit. A read-only preparation job tests and packs the
selected revision. It passes an immutable package artifact to the signer.
The signer uses dist 5.2.1 to recheck the package, its canonical release
body, source provenance, exact provider availability and live foreign
provider listings before signing.
The deployment job pushes the signed files to the configured GitHub
Pages destination, verifies them online via dist 5.7.1 and coordinates
source tags under W29. A missing provider or listing, changed content for
an existing version, withdrawn release or conflicting tag or site stops
with the cause. Resume from the authoritative release record without
changing the entry or signing it again after commit.

## Not designed yet

- DEV-F-56: `deps init` and `deps update <ReleaseRef>` are not offered by the program; 10.3.1 sketches them, and the slice that builds them designs them.
