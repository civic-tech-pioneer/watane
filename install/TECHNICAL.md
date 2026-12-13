# install: technical specification

How `install` does what `FUNCTIONAL.md` says. Requirements are cited as
`INST-F-<n>`, scenarios as `INST-S-<n>`; a sibling's sections as `dev 6.1`,
`app 12`. Section 15 lists the decisions made here, section 14 the
questions left open. Names that this document fixes (the script, the
archives, the paths, the flags, the variables, the exit codes, the texts)
are cited elsewhere and defined only here.

Stage 1 of section 11 is built (S50b-1: `install.sh` and `tests/it/script.rs`); `NOTES.md` records where the build differed from the first draft.

A saved configuration belongs to the home, app and dist contracts; the OS
installer does not read it or grant consent (F-CONF-2; app 9.4.1).

## 1. What `install` owns

| Item | Value |
|---|---|
| A script | `install/install.sh`: POSIX `sh`, the one file that a person runs (section 3). |
| A packer | `install/package.sh`: assembles one archive from built programs (section 4); the workflow and a person on a Mac run it. |
| A workflow | `.github/workflows/release.yml` (section 7). |
| Documents | this folder's `VISION.md`, `FUNCTIONAL.md`, `TECHNICAL.md`, `AGENTS.md`. |
| A crate | `watane-install` at `install/`: **tests only**, no library code beyond a `//!` line. It exists because the script's tests must run in `cargo test` with `tiny_http` and the repository's gate (`factory/check.sh`, AGENTS.md), and a folder of shell tests would not. It adds no dependency to any other crate and nothing depends on it. |

```text
install/
  VISION.md  FUNCTIONAL.md  TECHNICAL.md  AGENTS.md
  Cargo.toml          package watane-install; [dev-dependencies] tempfile, tiny_http
  src/lib.rs          one `//!` line; no code
  install.sh          the script served to people (section 3)
  package.sh          the packer (section 4)
  tests/
    it/main.rs        the one test binary: each file of it/ is a module
    it/script.rs      INST-S-1 to INST-S-22, INST-S-26 to 28, 30 to 35: runs install.sh against a fake release, one whole run per behaviour (section 12)
    it/unit.rs        the shell unit level: the rules a function of install.sh decides (check_version, allowed, read_journal, check_folders, home_deletable, verify_archive, extract_archive, check_foreign, take_lock, ...), many cases in one sh (12.1)
    it/workflow.rs    INST-S-29: the rules of 7.1 and 7.2 read from .github/workflows/release.yml
    it/package.rs     the tree package.sh gives (section 4.2), with fake programs
    support/mod.rs    the fake release, the fake tools
    support/pty.rs    runs a command on a real pseudo-terminal and types an answer; and runs one with no controlling terminal (12.1)
    support/unit.rs   `Fx::units`: loads the functions of install.sh into one sh and runs cases of one rule in subshells (12.1)
    clean_mac.sh      INST-S-23 to INST-S-25 and the clean-machine proof (12.3); only on a Mac, inside the VM
    vm_mac.sh         drives the Tart VM of 12.3 from the host: clone, run, ssh clean_mac.sh, delete
    it/clean_mac.rs   offline preflight, syntax/lint and fake VM lifecycle; ignored release smoke and PTY fixture
    fakes/            the fake tools that script.rs puts first on PATH (12.1)
.github/workflows/release.yml
```

`install` depends on no other subsystem's code. It packs the programs of
`host` (`watane`), `dev` (`watane-dev`, its allowlist vendor folder),
`node` (`watane-node`), `app` (the app) and, from S425, `dist` (`watane-fetch`).

## 2. Where things are

Realises: F-BUILD-5, INST-F-2.

The paths are fixed (the human's decision, 2026-11-18); a test moves them by moving `HOME`. `~` is `$HOME`.

| What | Path | Why there |
|---|---|---|
| the original CLI programs | `~/.local/bin/watane`, `watane-dev`, `watane-node` | per-user, no root; `watane-dev` finds `watane` beside itself (`dev/src/preview.rs` `find_watane`: `current_exe().with_file_name("watane")`) |
| the S425 fetch helper | `~/.local/bin/watane-fetch` | dist 5.7.1. Dev finds it beside its verified executable (dev 10.3.1). Uses the same path, ownership, staging and upgrade checks as the other programs. |
| the crate allowlist | `~/.local/share/watane-dev/vendor/` | `dev/src/allowlist.rs` `vendor_dir`: `<folder of executable>/../share/watane-dev/vendor`; this is why `bin/` and `share/` are siblings |
| the script, version and receipt | `~/.local/share/watane/install.sh`, `VERSION`, `receipt` | so a person uninstalls and asks the status without the network |
| the app | `~/Applications/watane.app` | per-user Applications folder, which Launchpad and Spotlight read; no root |
| the home | `$WATANE_HOME`, else `~/.watane` | `watane_host::default_home()`; never touched by an install |
| the maker cache | `~/Library/Caches/watane-dev` | `dev/TECHNICAL.md` env; rebuildable; kept by an uninstall |
| the toolchain | `~/.rustup`, `~/.cargo` (`$CARGO_HOME`, `$RUSTUP_HOME`) | rustup's own; `watane-dev` finds `rustup` in `~/.cargo/bin` with no `PATH` entry (`dev 6.1` step 2) |

The prefix is `~/.local`; `bin/` and `share/` are under it.

Run-time needs of each program, from the code: `watane` needs nothing
beside it. `watane-dev` needs the vendor folder (above), `watane` beside
it or on `PATH` or `WATANE_BIN`, and the toolchain (`dev 6.1`); its
template is compiled in (`include_str!`). `watane-node` needs nothing.
`watane.app` runs the host in process (it depends on `watane-host`), and
needs nothing beside it. Of the system, the programs use only what macOS
ships (`otool -L` lists only `/usr/lib` and `/System`, asserted in 12.4).
`git` is needed by `publish` and `new --from`, and the allowlist's build
needs a host linker (`cc`): both come with the macOS command line tools.
The script checks only whether they are installed (`xcode-select -p`) and
prints the command that installs them (3.9); it never runs it (IN-30, Q10).

## 3. The script `install.sh`

### 3.1 Where it is served

Each release holds `install.sh` as an asset, with the release's version
written into it by `package.sh` in the workflow (the line `DEFAULT_RELEASE="@RELEASE@"`
becomes `DEFAULT_RELEASE="0.1.0"`). Two URLs:

```text
latest   https://github.com/civic-tech-pioneer/watane/releases/latest/download/install.sh
pinned   https://github.com/civic-tech-pioneer/watane/releases/download/v0.1.0/install.sh
```

The one-line command, which the README and the app's first screen show
and which the release notes repeat:

```sh
curl -fsSL https://github.com/civic-tech-pioneer/watane/releases/latest/download/install.sh | sh
```

With a flag: `... | sh -s -- --no-toolchain`. The pinned script installs its
own version; the latest script installs the latest published release
(GitHub redirects `latest`, so the script needs no API call and parses no
JSON). A script that still holds `@RELEASE@` (a checkout) refuses to run
without `--release` or `WATANE_RELEASE`: `@RELEASE@` fails the version check of
3.2 (exit 1, `not a version: @RELEASE@`).

The script file is the same file as the copy in the archive
(`share/watane/install.sh`), so `sh ~/.local/share/watane/install.sh
--uninstall` works offline.

### 3.2 Flags and environment

```text
install.sh [--release <version>] [--no-toolchain]
install.sh --uninstall
install.sh --status
install.sh --help | -h
```

| Flag | Meaning |
|---|---|
| `--release <v>` | install version `<v>` (`0.1.0`, no `v`) instead of the script's own |
| `--no-toolchain` | answer no without asking; still prints the commands. There is no flag that answers yes (IN-24) |
| `--uninstall` | remove what the receipt lists (8.4) |
| `--status` | print the receipt's version, target and paths (8.1); with no receipt, exit 7 and `watane install: not installed: no receipt at ~/.local/share/watane/receipt` |
| `--help`, `-h` | print the usage above on stdout, exit 0 |

`--uninstall` and `--status` run steps 2 and 3 of 3.4 and the `HOME` checks of
step 4 (not the folder check of 3.4.1: an uninstall must still work when a folder
became a link, and 8.5 rule 3 keeps it from removing through one: the receipt, the
journals and their `.new`/`.old` names too, which 3.6 step 0 leaves alone when the
receipt's folder resolves outside the home), then 8.4 or 8.1; they check no version and no platform, and download
nothing.

`--no-toolchain` with `--uninstall` or `--status`, and any unknown flag
(`--toolchain` among them), exit 1 with `watane install: unknown or conflicting
flag <flag>` and the usage on stderr. A flag beats its variable.

**The version is checked before it is used.** The version, from
`--release`, `WATANE_RELEASE` or the baked value, goes into a URL path
(`.../download/v<v>/...`), file names and the receipt, and curl collapses
`..` segments of a URL path; so a value such as
`1/../../../../../other/repo/releases/download/v1` would fetch another
repository's archive and its own `SHA256SUMS`, and print `checked`. In step
1 the version must match the extended regular expression
`^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z]+(\.[0-9A-Za-z]+)*)?$` (checked with
shell builtins and `case` patterns, without a pipeline); otherwise exit
1 with `watane install: not a version: <v>` and, on the next line, `a
version looks like 0.1.0`, before any download (INST-S-26). A failure first
lets a pending signal end the run without a cause line (3.8).

| Variable | Meaning | Default |
|---|---|---|
| `WATANE_RELEASE` | as `--release`; set to the empty text it counts as unset, as `WATANE_HOME` (an empty `--release ''` is refused by the version check) | the baked version |
| `WATANE_RELEASE_BASE` | the folder URL that holds the release's files, without a trailing slash; any scheme curl knows (`https://`, `http://`, `file://`) | `https://github.com/civic-tech-pioneer/watane/releases/download/v<release>` |
| `WATANE_RUSTUP_URL` | where the rustup installer script comes from | `https://sh.rustup.rs` |
| `WATANE_HOME` | the home, read only to name it in the uninstall question | `$HOME/.watane` |
| `HOME`, `PATH`, `SHELL`, `TMPDIR`, `CARGO_HOME`, `RUSTUP_HOME` | as everywhere | |

No variable answers a question: the offer of 3.7 and the question of 8.4 read the terminal (`/dev/tty`) and nothing else (IN-25).
`WATANE_RELEASE_BASE` and `WATANE_RUSTUP_URL` exist for the tests and for
a mirror. When either is set, the script prints `using <name>=<value>`
before it downloads, and does not add `--proto '=https'`.

### 3.3 Tools it may rely on

Stock macOS 14 and later, found on the default `PATH`
(`/usr/bin:/bin:/usr/sbin:/sbin`): `sh` (POSIX; macOS's `/bin/sh` is bash
in POSIX mode or dash-like; the script uses only POSIX), `curl`, `tar`,
`shasum` (else `sha256sum`), `uname`, `sw_vers`, `sysctl`, `id`, `mktemp`,
`mkdir`, `mv`, `cp`, `rm`, `rmdir`, `ls`, `cat`, `chmod`, `grep`, `sed`,
`awk`, `tr`, `head`, `tail`, `tee`, `dirname`, `readlink`, `dd`, `od`, `xattr`, `xcode-select`, `kill`, `printf`, `test`. It uses no
`python`, `perl`, `jq`, `brew`, `git`, `openssl`, `wget`, `gh` or
`codesign`, and no bash-only syntax (no `[[`, arrays, `local`, `echo -e`,
`$'..'`, process substitution, `read -p`). It starts `set -eu`, `umask
022`, and its whole body is one function `main` called on the last line
(`main "$@"`), so that a download cut off half way starts no install. A
builtin-only INT and EXIT traps are set before the function definitions (3.8). Step 3 checks each tool with `command -v`; a missing one
is exit 2 (INST-S-21). `sw_vers`, `sysctl`, `xattr` and `xcode-select` exist only on macOS, so step 3
leaves them out and step 4 checks them once `uname -s` printed `Darwin`: on Linux the
person reads `unsupported platform: Linux <arch>` (9), not that `sw_vers` is missing.

### 3.4 The steps of an install

In this order. Each step either succeeds or ends the script as the last
column says; a step after step 5 that fails runs the cleanup first (3.8).
Signals end the run at once at every step, including recovery; each failure
path lets a pending signal end the run before it prints a cause (3.8).
In steps 1 to 4, external checks (including `id -u` and home resolution)
pass their failed status to `check_signal "$?"` in the caller before `die`;
version validation uses builtins only.

| # | Step | On failure |
|---|---|---|
| 1 | Set the traps (3.8), parse flags and variables (3.2); check the version (3.2). Print `watane <v>: installing for <target>` once the target and folders have been checked (step 4). | exit 1 |
| 2 | Refuse root: `id -u` is 0. | exit 1 |
| 3 | The tools of 3.3. | exit 2 |
| 4 | Platform: `uname -s` is `Darwin`; `uname -m` is `arm64`, or `x86_64` while `sysctl -n hw.optional.arm64` prints `1` (a shell under Rosetta); `sw_vers -productVersion` is 14.0 or later; `HOME` is absolute, is not `/`, and holds no newline and no `.` or `..` component (8.5). The target is `aarch64-apple-darwin`. Take the lock (3.6.2) after checking the home and before checking that each install folder resolves inside it (3.4.1). | exit 2, exit 5 (the lock) |
| 5 | Make `$TMPDIR/watane-install.XXXXXX` (`mktemp -d`; `/tmp` when `TMPDIR` is unset). | exit 1 |
| 6 | Read the receipt, if any: the installed version, for the `upgrading` message. Then the foreign-file check (3.4.2). | exit 5 (a live journal), exit 8 |
| 7 | Download `SHA256SUMS` into the temporary folder. Print `downloading watane-<v>-<target>.tar.gz`, then download the archive (3.5). | exit 3 |
| 8 | Verify (5): print `checked: sha256 matches SHA256SUMS of release v<v>`. | exit 4 |
| 9 | Extract: refuse a member name that is absolute or holds `..`, and any member that is a symbolic or hard link (a `tar -tvzf` line that starts with `l` or `h`; IN-34); `tar -xzf` into the temporary folder; the top folder must be `watane-<v>-<target>` and hold `VERSION` with the text `<v>` and the executables required by 4.2. | exit 5 |
| 10 | Replace the paths and the receipt in one swap (3.6 steps 0 to 4); the receipt is its last entry and the commit point. | exit 5 |
| 11 | Remove the quarantine mark (6.1). | ignored |
| 12 | Clean up after the commit (3.6 step 5): the `.old.<pid>` names, the journal, the paths that only the old receipt held. | a warning, ignored |
| 13 | The toolchain (3.7). | exit 6 |
| 14 | Print `watane <v> is installed.`, then the next-step block (3.9). | |

#### 3.4.1 Install folders stay inside the home

Step 4 resolves, with `pwd -P` (symbolic links followed), the home and each
folder that holds an entry of 3.6 or the receipt: `$HOME/.local/bin`,
`$HOME/.local/share/watane`, `$HOME/.local/share/watane-dev`,
`$HOME/Applications` (checking only `$HOME/.local/share` would let a link at
`share/watane-dev` lead out). A folder that does not exist yet is resolved
through its nearest existing parent (`<target>` is that parent's resolved path followed by the missing part); a symbolic link counts as existing even
when its target is missing, so a broken link is never stepped over (`d=$folder;
while [ ! -d "$d" ] && [ ! -L "$d" ]; do d=$(dirname "$d"); done; (cd "$d" &&
pwd -P)`): a link that `cd` cannot enter (broken, or to a file) is exit 2 with
the same text and `<target>` as `readlink` gives it. Otherwise a broken link
to `/Volumes/Off/bin` would pass as its parent and be written through once the
volume, or a folder another user creates under `/tmp`, appears. The resolved
home must not be `/`. Each must start with the resolved home followed by `/` (strictly below it: a folder
that resolves to the home itself is refused too); otherwise exit 2 with

```text
watane install: ~/.local/bin resolves to /Volumes/Data/bin, outside your home folder
watane writes only under your home folder. Make it a real folder there, then run this again.
```

before any download (INST-S-31); for a folder that resolves to the home itself
the first line reads `watane install: ~/.local/bin resolves to your home folder itself`
and the next line reads `Use a real subfolder of your home folder, then run this again.`
A person whose folders live on another disk
makes the link point inside the home, or installs by hand; the script does not
follow a link out, because a link can be put there by another program of the
same user and the script would then write, as the person, where the person did
not look.

A folder made a link inside the home after an install (`~/.local/share/watane-dev -> ~/Documents`)
passes the check above, yet an upgrade writes nothing through it: every install folder holds
an entry of the old receipt, whose `resolved` line no longer matches, so the run ends with exit 8
before any download (3.4.2, 8.5 rule 4). A link made during the run is caught by 3.6 step 3.

#### 3.4.2 Files that watane did not install

The paths to install are the entries of 3.6. Step 6 reads the receipt, if
there is one and it is a regular file whose first line is `watane-receipt 1`,
as the set of paths that watane installed: its `path` lines that the rule of
8.5 allows (a refused line is ignored here, so the INST-S-27 receipt still
upgrades), rule 4 included: a path whose install folder now resolves
elsewhere than the receipt's `resolved` line (or has none) is not in the
set, so an existing file there is foreign (exit 8) and an upgrade never
swaps out what a link made after the install now points at (IN-42); a missing, unreadable or unrecognised receipt is the empty set. A path of a journal left by a dead process (3.6) is added to the set only when the journal's rules of 3.6.1 say the swap moved it in: a valid `new <path>` line, a valid `moved <path>` line, and no `<path>.new.<n>`. A `new` line alone is not enough: it says that the path did not exist when the killed run began, not that watane put it there, and a file that the person put at that path afterwards (a `watane.app` dragged from a browser) must stay foreign (INST-S-35). If the staged receipt is readable, it must also name the path. When only the published receipt is readable, check its paths instead.
The receipt's own path counts as a foreign file when it exists (`-e` or `-L`)
and is not a recognised receipt, since step 10's `mv` onto a folder would put
the receipt inside it. For each entry that is not in that set, if `[ -e <path> ] || [ -L <path> ]`
(a file, a folder or a link, even a broken one) the script collects it. If any
was found it prints, to stderr, and exits 8 before it downloads anything:

```text
watane install: found files that watane did not install:
  ~/.local/bin/watane
  ~/Applications/watane.app
Move them aside, then run this again, for example:
  mv ~/.local/bin/watane ~/.local/bin/watane.mine
  mv ~/Applications/watane.app ~/Applications/watane.app.mine
```

One `  <path>` and one `  mv <path> <path>.mine` line for each (INST-S-30).
A moved or copied home whose recognised receipt consistently names another home is a
known limit (#99). Before the foreign list, the run prints this line on stderr:

```text
watane install: the receipt was written for <old>, not for your home folder; this home was moved or copied
```

`<old>` is the absolute logical home from the receipt's `path` lines. The
`resolved` lines may name that home or one consistent physical root, as when
a parent is a link. If the recorded home's physical folder is the current
home, the run does not call the home moved or copied. For a moved or
copied home, `--status` prints the same line on stderr and no looping `Next:`
line. Status also gives no looping `Next:` when the receipt names the same
physical home by another path. With a moved home, or one the receipt names
by another path, and a stale lock or leftover, status also omits the lock or
leftover `Next:` advice.
This is an accepted limit. The person moves the files aside. Rebasing a copied
receipt could replace a person's file (INST-S-35); ownership bound to content
is the design if this is seen in use (S200 option C). Terminal control text in
a receipt's `path` lines is not protected against another program of the same
user, which can write that receipt (spec/TECHNICAL 6, Not protected).
A path that is foreign only by 8.5 rule 4 (the receipt lists it, but its
install folder now resolves elsewhere than the receipt's `resolved` line)
is not in that list, since its `mv` would move the person's own file through
the link; for each such folder the script prints instead, to stderr, and
exits 8 the same way:

```text
watane install: ~/.local/share/watane-dev resolves to ~/Documents, not to ~/.local/share/watane-dev as at install
Make ~/.local/share/watane-dev a real folder again (or point it where it was), then run this again.
```

(`an unrecorded path` in place of the recorded one when the receipt has no
`resolved` line for it.) It
overwrites nothing and there is no flag that forces it (IN-26). An upgrade
(INST-F-19) is unaffected: its paths are in the receipt. A person who
deleted the receipt must move the files aside, or uninstall by hand first.

A line `upgrading watane <old> to <new>` or `reinstalling watane <v>` is
printed at step 6 when a receipt exists; the paths of the old receipt
that the new archive no longer holds are removed in step 12, after the
new receipt is in place. Nothing outside the temporary folder is touched
before step 10.

### 3.5 Downloads

`curl -fsSL --proto '=https' --tlsv1.2 --retry 2 --connect-timeout 15
-o <file> <url>` (without `--proto` when 3.2 says so). `-f` makes a 404 an
error. No progress bar: curl's stderr goes to a file (below). URL of a file: `<base>/<name>`; names:
`SHA256SUMS`, `watane-<v>-<target>.tar.gz`. A curl error is exit 3 with
`watane install: cannot download <url>` and curl's own reason on the next
line: curl's stderr goes to a file of the temporary folder and is printed
after that first line, so the first line of stderr is the script's. Curl's reason, like every tool's error text the script shows (3.8), is shown as printable ASCII, tab and newline, and any other byte becomes `?`.

### 3.6 Replacing the paths

The paths are the entries of 8.1: `<prefix>/bin/watane`, `watane-dev`,
`watane-node` and, for S425 archives, `watane-fetch`;
`<prefix>/share/watane-dev/vendor`;
`<prefix>/share/watane/install.sh`, `VERSION`; `~/Applications/watane.app`;
and, as the last entry, the receipt `<prefix>/share/watane/receipt`. The swap
is one transaction: the receipt moves into place with the files, last, and
that move is the commit point. Before it, the old version and the old
receipt can be put back whole; after it, the new ones are in place and only
cleanup is left. So a failure or a kill at any step before the commit leaves
a state that the next run takes for the old install, never for foreign
files (INST-F-20, INST-S-14, 32, 33).

0. **Recover and clean.** This is the first step of the replacement phase,
   after download, checksum verification and the foreign-file check. A failure
   before this phase does not claim the installed version still works: an
   earlier interrupted run may still need recovery. For each file
   `<prefix>/share/watane/journal.<n>`
   (`<n>` digits only, a regular file) whose process is dead (`kill -0 <n>`
   fails) or is this script's own pid: if `receipt.new.<n>` still exists,
   undo it as in step 4 (below), with `<n>` in place of `<pid>`; if not, the
   commit happened, so do step 5 with `<n>` in place of `<pid>` and the old
   receipt at `receipt.old.<n>` (its paths that the receipt does not hold, if
   it still exists, then its `.old.<n>` names); then remove the journal. Then remove the stale names of 3.8.
   Recovery of an earlier run checks each install folder against the
   physical location recorded in the receipt, or in `receipt.new.<n>`
   when the receipt is absent. If there is no record for a folder, use
   its literal path under the resolved home. If the receipt directory resolves
   elsewhere, leave its journals and all staging evidence alone. If another
   install directory resolves elsewhere, skip that directory's entries.
   Leave staging evidence for any journal that recovery could not retire. If recovery
   retired a journal or removed stale names and no journal was skipped, print
   `recovered interrupted watane install`.
   The live run's own undo and commit cleanup check the physical locations
   it saved before staging. If `<path>.new.<pid>` or
   `<path>.old.<pid>` (this run's own pid) still exists (`-e` or `-L`), exit
   5 before any copy: `cp -R` onto an existing folder or link copies into
   it, and `mv` onto one moves into it.
1. **Stage.** For each entry except the receipt, copy it from the extracted
   tree to `<path>.new.<pid>` (same folder, so the move is a rename; `cp -R`
   keeps links inside the app). Create parent folders with `mkdir -p`.
   `chmod 755` the executables of 4.2 and `install.sh`. Write the new receipt
   (8.1) to `<prefix>/share/watane/receipt.new.<pid>`, in the same folder
   as the receipt. This file and the journal of step 2 are created only
   when nothing (a link included) is at the name, with `set -C`
   (noclobber) around the write; if something is, the run fails as any
   failure of the swap does (undo, exit 5) and nothing is written through
   it (IN-35). Before the first `mkdir -p`, the script notes which of
   `~/.local`, `~/.local/bin`, `~/.local/share`, `~/.local/share/watane`,
   `~/.local/share/watane-dev` and `~/Applications` do not exist yet (`-e` or
   `-L`): these are the folders this run creates (IN-47).
2. **Journal.** Write `<prefix>/share/watane/journal.<pid>`, one line for
   each entry, the receipt included: `old <path>` if `<path>` exists now
   (`-e` or `-L`), else `new <path>`. It is written directly, with no
   temporary name: no entry is swapped before it is complete, and the undo
   of step 4 touches only entries the swap reached, so a journal cut short
   by a kill undoes nothing.
3. **Swap.** First resolve again, as step 4 did (3.4.1), each install
   folder, and compare it with the path step 4 resolved: if one differs (a
   link made or changed since), undo as step 4 below and exit 5 with
   `watane install: <folder> changed during the install: it now resolves to
   <now>` (`<folder>` as `~/...`, `<now>` as `~/...` inside the home, 3.9, or `your home folder itself` when it is the home, as in 3.4.1), before any entry is moved. Then, for each entry in the order of the list above, the receipt
   last: if `<path>` exists, `mv <path> <path>.old.<pid>`; then append the
   line `moved <path>` to the journal; then
   `mv <path>.new.<pid> <path>`. The receipt alone is not moved aside: it is
   copied (`cp -p receipt receipt.old.<pid>`, when it exists), and
   `mv receipt.new.<pid> receipt` replaces it in one rename. So until that
   rename, the commit point, the file `receipt` is the old receipt; had it
   been moved aside, a kill just before the commit would leave no receipt,
   and the next run's step 6, which comes before step 0, would find every
   swapped path foreign (exit 8, against INST-S-33; S50a user-sim, dry run).
4. **Undo.** Any failure in steps 1 to 3, and `HUP`, `INT`, `PIPE` or `TERM` while
   they run (the trap, 3.8), undoes the swap from the journal, or, if the
   failure came before the journal was written, from the `.new` names alone:
   for each `old <path>` line, only if `<path>.old.<pid>` exists (the swap
   reached this entry; for the receipt, only if the journal also holds
   `moved <receipt>`, since a `cp -p` that failed half way leaves a
   `receipt.old.<pid>` cut short, and the swap appends that line only after
   the copy succeeded): `rm -rf <path>` if it exists, then
   `mv <path>.old.<pid> <path>` (for the receipt, only the `mv`, which
   replaces the file in one rename, so that no moment leaves it missing); an `old` entry with no `.old.<pid>` was not
   swapped and its `<path>` is the old file, which stays. For each
   `new <path>` line, only if the journal also holds `moved <path>` and
   `<path>.new.<pid>` no longer exists (it was moved in): rename `<path>`
   back to `<path>.new.<pid>` instead of deleting it in place. If the entry
   is already absent and its parent still exists, create an empty directory
   at that staging name as evidence that undo reached it. If the parent is
   also absent, skip this entry successfully: there is no path there to guard.
   A retry sees the staging name (or the absent parent) and leaves a
   replacement at `<path>` alone. Any other failure to restore, rename,
   create a marker or remove a journal or staging name fails the undo;
   recovery must stop, never proceed with a new swap over an unknown state.
   A failed journal recovery exits 5 with
   `watane install: could not recover interrupted install (pid <n>)`;
   failed stale-name cleanup exits 5 with
   `watane install: could not recover stale install files`. Both are followed
   by `Recovery stopped; fix the filesystem error and run this again.`
   The filesystem tool's error, when present, identifies the failed operation.
   Only lines valid by 3.6.1 are used. When a receipt is readable, the
   published receipt must name an `old` path, and the staged receipt
   must name a `new` path. When only the published receipt is readable,
   use its paths for `new` lines as well. When the published receipt is
   unrecognised and the staged one readable, no `old` path is named, so no
   `old` entry is put back, and a `new` entry goes only if the staged receipt
   names it, each folder at its literal path under the resolved home (the
   unrecognised receipt records none); such a receipt is a corrupted one, which
   8.5 rule 4 leaves out of scope, and no guard is weakened for it. A new entry must match the
   folder locations both receipts record for it. The receipt itself is governed
   by the separate journal rule above. Each removal only where the rule of 8.5
   allows; then remove
   the journal **before** deleting any `.new.<pid>` (including
   `receipt.new.<pid>`). If removing the journal fails, keep all `.new` names
   and report the undo incomplete so rollback can retry. While the journal
   exists, those names remain evidence that an entry did not move in; after
   it is gone, a repeated undo only cleans staging names and never acts on
   entry paths. Thus no journal survives the last `.new` removal, avoiding
   a stale live-pid refusal after pid reuse. Then remove the `.new.<pid>`
   names and any `receipt.old.<pid>`; exit 5 (or 129, 130,
   141, 143). A running `watane` keeps its open file; the next start uses the new
   one. The old version and the old receipt are then as before the run
   (INST-S-14, 32). The exit trap then removes, with `rmdir` (which
   refuses a folder that is not empty), each folder that step 1 noted as
   created by this run, deepest first, so an install that did not commit
   leaves no `~/.local/bin`, `~/.local/share/watane-dev`, `~/.local/share/watane`,
   `~/.local/share`, `~/Applications` or `~/.local` that it made, and never one
   that existed before the run (IN-47). Just before each `rmdir` the exit trap resolves
   the folder again (`cd <folder> && pwd -P`) and removes it, by that resolved path, only when it
   is not a link and still resolves inside the resolved home (the rule of 8.5): a link swapped
   in since step 1 is never followed out of the home. Decided limit (S89-fix1): if
   another program of the same user swaps a parent that existed (`~/.local`) during the
   run for a link to another folder inside the home that already holds an empty folder of
   the same name, that empty folder is removed; section 6 of `spec/TECHNICAL.md` does not
   protect against another program of the same user, and nothing outside the home or with
   content is ever removed. The same holds for a run that
   fails with exit 3 to 5 before the commit. After the commit nothing is removed.
5. **After the commit.** Remove the paths of the old receipt that are not
   in the new list, each only if the rule of 8.5 allows it (INST-S-27); then
   `rm -rf` each `.old.<pid>` whose install folder still resolves as the new
   receipt's `resolved` line says (8.5 rule 4 against the new receipt; else
   the `skipped` line of rule 4 and the name stays), `receipt.old.<pid>` last, since step 0 reads
   it if this step is cut short; remove the journal last. A removal that fails here
   prints `watane install: could not remove <path>` on stderr and does not
   change the exit status of the installing run: the new version is installed.
   Cleanup stops at that failure, preserving the journal and old receipt
   needed by a later recovery; a failure during that recovery stops with
   exit 5 as in step 4. The next run removes leftovers of a dead pid (3.8). After an upgrade to another version (not a reinstall of the same one) the
   script prints `If watane is open, quit it and open it again.`

A process that is killed by `SIGKILL` (or loses power) between steps 2 and
3 leaves its journal, its `.old.<pid>` and its `.new.<pid>` names. The old
receipt is still in place until the commit, so the paths that the swap
already replaced are in the old receipt or in the journal's `new` lines,
and the next run's foreign-file check (3.4.2) does not count them. The
next run's step 0 undoes the journal, which puts the old version back, and
then installs as if the killed run never happened (INST-S-33). After the
commit, a kill leaves only `.old.<n>` names and the journal. Step 0 tells
the two cases apart by `receipt.new.<n>`: while it exists the commit has not
happened and the journal is undone; once it is gone the receipt is the new
one, and step 0 finishes step 5 for it (the paths only the old receipt
held, the `.old.<n>` names, the journal).

#### 3.6.1 Which journal lines count

A journal is read back by another process, maybe after a kill, a power
loss or an edit, so it is input, like the receipt (8.5). Step 0, the undo of
step 4 and the check of 3.4.2 use a journal only when it is a regular file
named `journal.<n>` with `<n>` digits only, and use a line of it only when:

1. the line ends with a newline (a line cut short by a kill is ignored);
2. it is `old <path>`, `new <path>` or `moved <path>`, nothing else; and
3. `<path>` is, as text, exactly one of the entries of 3.6 for the current
   `HOME` (the eight paths and the receipt), which the rule of 8.5 allows.

Any other line is ignored, so a journal cannot name a path outside the
entries, and `mv <path>.old.<n> <path>` and `rm -rf <path>` act on entries
only. A `new` line alone is never proof that watane moved a file in
(INST-S-35). During undo, no `.new.<n>` is deleted until the journal has
been removed, so a retry cannot reinterpret a cleaned staging file as a
completed move. An `old` line is used only while `<path>.old.<n>` exists; a `new` line
removes or counts `<path>` only with its `moved` line and no
`<path>.new.<n>` (INST-S-35). Two runs at once are not supported: a run
that finds, at step 6, a journal of a live process other than itself stops
with exit 5 and `watane install: another install is running (pid <n>)`,
followed by `If no install is running, that number now belongs to another
program; remove <home>/.local/share/watane/journal.<n> and run this again.`,
before it downloads or changes anything,
so it never treats the other run's half-swapped files as foreign or as its
own. The lock of 3.6.2 keeps a second run from getting that far; the
journal check stays, for a run of an older script that takes no lock.

#### 3.6.2 The lock

An install and an uninstall take a lock before they read the receipt
(step 4; 8.4 step 1), so two runs started at once cannot both pass the
journal check of 3.6.1, which runs long before either journal exists.
`--status` reads without taking the lock. The lock is the folder
`$HOME/.watane-install.lock`, made with `mkdir` (no `-p`: it fails when
anything, a link included, is at that name), then the file `pid` inside
it, written with `set -C`, holding the run's pid and a newline. It is the
only write outside the temporary folder before step 10, and it sits
directly in `$HOME` so that no folder needs to be made for it. The exit
trap (3.8) removes it, `pid` then the folder, on every exit of the run
that made it (a failed undo and a signal included), after the undo and before the temporary folder;
only a signal in the instant between `mkdir` and the run recording that it
owns the lock, or a first signal that arrives while the exit trap of a run
not ended by a signal is already running (as for the temporary folder),
can leave it, which fails safe: the next run prints the
`rm -rf`; a run that
did not make it never removes it. If writing `pid` fails, the run exits 5
with `watane install: could not write install lock`; the exit trap still
removes the lock it made. A signal status is preserved as in 3.8.

When `mkdir` fails, the run stops with exit 5. It prints the lock message
before the install banner or folder checks, to stderr:

```text
watane install: another install may be running (pid 4242)
If no install is running, remove its lock and run this again:
  rm -rf ~/.watane-install.lock
```

`(pid <n>)` only for a lock that is a real directory and whose `pid` is a regular file with one line of digits;
otherwise the first line ends at `running`. The script never removes a lock it did not
make, even one whose pid is dead: it cannot tell a dead pid from a reused
one, nor a lock just made from one whose `pid` was never written, and two
runs that both broke one stale lock would both proceed (IN-41). So a run
killed by `SIGKILL` or a power loss leaves the lock, and the next run
stops at it; once the person removes it as printed, that run recovers the
journal as 3.6 step 0 says (INST-S-33).

### 3.7 The toolchain

**Detect**, with the checks of `dev 6.1` steps 2 and 4, so the script and
`watane-dev doctor` agree: `rustup` is the first of `command -v rustup`,
`${CARGO_HOME:-$HOME/.cargo}/bin/rustup`, `$HOME/.cargo/bin/rustup`; then
`<rustup> which rustc` gives the compiler, and `<rustc> --print sysroot`
a folder that must hold `lib/rustlib/wasm32-wasip2/lib`. Detection and the
rustup commands of offer B run from `$HOME` (`cd "$HOME"` in a subshell) with
`RUSTUP_AUTO_INSTALL=0` exported: a `rust-toolchain.toml` in the folder the person
started in (any Rust project) would otherwise make rustup download the toolchain it names,
or run a `path` toolchain's `rustc`, to answer `which`, before any typed yes. Three states:

| State | Meaning | Offer | Question (printed on stdout, then `[y/N] `) |
|---|---|---|---|
| ok | rustc found and the target present | none | none; prints `toolchain: ok (rustup, wasm32-wasip2)` |
| no target | rustup and rustc, no target | `rustup target add wasm32-wasip2` | `watane-dev needs the wasm32-wasip2 target to build mods, and it is missing.` newline `Add the wasm32-wasip2 target with rustup? [y/N]` |
| none | no rustup, or rustup with no toolchain | A: run the rustup installer; B (rustup, no toolchain): `rustup toolchain install stable --profile minimal -t wasm32-wasip2`, then `rustup default stable` | `watane-dev needs the Rust toolchain with the wasm32-wasip2 target to build mods, and it is not installed.` newline `Install it with rustup (a few hundred MB, from https://sh.rustup.rs, into ~/.rustup and ~/.cargo)? [y/N]`; when offer A is the one and `WATANE_RUSTUP_URL` is set, `https://sh.rustup.rs` is that URL (IN-37), here and in the "install it later" command below (IN-44). Offer B omits `from <URL>` because it uses the available rustup. |

**Answer.** Read one line from `/dev/tty`, when `( : < /dev/tty ) 2>/dev/null`
succeeds; a script piped from `curl` has the pipe as stdin, so it never reads
stdin. Only the exact bytes of `y` and `yes`, in any ASCII case, count;
any extra byte, including NUL or an undecodable byte, is no. Read bytes
with POSIX `dd bs=1 count=1` into a byte file in the temporary folder,
then encode each with `od -An -v -to1`
before shell substitution (checking both programs' statuses separately): macOS `sh`'s `read` drops NUL. A NUL marks
this whole answer invalid; continue through the line's newline. Retain at
most six shell characters (the longest accepted word across both questions); longer
lines are invalid and are drained through their newline. Decode non-NUL
bytes with POSIX `printf %b`, without case folding or trimming. An empty line, end of file and no terminal
are all `N` (INST-F-9, as `node` NO-10). On end of file, finish the
prompt's line before printing the outcome. The uninstall prompt does the same.
Uninstall creates the same temporary folder lazily when it asks its question;
`mktemp` is checked for all modes. The exit trap removes that folder too.
`--no-toolchain` is `N` with no question. No flag, variable or file means `y`:
with no terminal (an agent, a pipe, a CI job) the toolchain is not installed,
and the commands are printed for the person or the agent to run (F-GET-3,
IN-24, IN-25).

**On `y`**, in the order of the table's offer:
- A: download `$WATANE_RUSTUP_URL` to `<temporary folder>/rustup-init.sh`
  (`curl -fsSL --proto '=https' --tlsv1.2`), run `sh
  <temporary folder>/rustup-init.sh -y --profile minimal --no-modify-path
  -t wasm32-wasip2 < /dev/null`. `--no-modify-path` keeps rustup from
  editing the person's shell files; it still prints its own lines, which
  the script lets through, set apart from its own (below). Then print the note `rustup put its programs in
  ~/.cargo/bin; watane-dev finds them there. To use cargo yourself, add
  that folder to your PATH.`
- no target, and B: run the rustup commands shown, in order.
- Each of these runs (the installer, `rustup target add`, each command of B) is
  framed on stdout: the line `--- rustup's own output follows ---` before it
  and the line `--- end of rustup's output ---` after it, so what rustup
  prints (on stdout and stderr, as it prints it) lies between the two and
  watane's own lines never do (IN-46). The script streams both descriptors
  through `tee` into its temporary folder and saves rustup's exit status
  separately. It adds a newline before the closing marker only when the
  last line is partial.
  The end line is also printed when
  rustup failed, before the exit 6 text; it is not printed when a signal
  ends the run. Rustup's exit status decides exit 6 and the signal mapping (3.8).
- Print `toolchain: installed` and re-run the detection once; if it is
  not `ok`, print `toolchain: still incomplete after the install` and exit
  6.
A rustup failure is exit 6 with `watane install: the toolchain step
failed: <step> (rustup exited <n>)` after the closing line. The step is
`install Rust with rustup` for offer A, or the command as printed below
for the other offers. A rustup installer download failure is exit 3 with
`watane install: cannot download the rustup installer from <URL>` and
curl's diagnostic. In either case, stderr then confirms the installed
watane version and gives the commands to install the toolchain later.

**On `N`** (or no terminal) print, for state `none` A:

```text
toolchain: not installed
To install it later, run:
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path -t wasm32-wasip2
Then `watane-dev doctor` checks it again.
```

The doctor command uses `~/.local/bin/watane-dev` when `~/.local/bin`
is off `PATH`, in this block and in the post-commit hint of 3.9.
(INST-S-3 checks line 3 with its `\|` unescaped; the pipe is part of the
command.) When `WATANE_RUSTUP_URL` is set, line 3 names that URL in place of
`https://sh.rustup.rs`, the URL the question named (IN-44). The URL is printed bare only when it starts with `https://` or `http://` and holds only letters, digits and `._/:@%+,=~-`; any other URL (a leading `~`, `=` or `-`, a `file://` URL, any odd byte) is printed in single quotes (`shell_quote`), so pasting the line runs one `curl` on that word. A leading `-` is still a `curl` option inside quotes: a decided limit, since only the person sets the variable (AGENTS rule 4). When `WATANE_RUSTUP_URL` is set the offer downloads without `--proto '=https'` (3.2), so the line omits `--proto '=https'` too and runs for the URL it names; the default line keeps it. The block names it in every case that prints
it, including `--no-toolchain` and no terminal, where no question is shown: the URL
is `WATANE_RUSTUP_URL` whenever that is set, else `https://sh.rustup.rs`. For `no target`: `  rustup target add wasm32-wasip2`; for B:
`  rustup toolchain install stable --profile minimal -t wasm32-wasip2` and
`  rustup default stable`.
With no terminal the first line is `no terminal to ask on: the toolchain
was not installed`; with `--no-toolchain` it is `toolchain: skipped
(--no-toolchain)`.

`watane-dev` itself is unchanged (INST-F-13, DEV-F-13).

### 3.8 Cleanup

An `INT`, `HUP`, `TERM` or `PIPE` ends the run at once with its code
(undoing an active swap); a failure path first lets a pending signal end
the run, so a signalled run prints no cause line. Traps are installed
before the first check and never defer a signal to a later checkpoint,
including during recovery (3.6 step 0). Before diagnosing a failure,
`check_signal` runs `( : ) || true` to give macOS `sh` (bash 3.2) a
pending-trap dispatch point. It also maps a failed child's 129/130/141/143
status to the signal code when the shell loses the parent's trap after
its child dies. This applies to `die` and the separate foreign-file,
download and toolchain failure paths. Version and checksum-line checks
use builtins so a killed pipeline cannot masquerade as invalid input.
Every program whose status the script does not otherwise act on passes it
to the signal check, so a signal the shell lost still ends the run. When
the check ends the run it first ignores further signals, as the handler does.
Undo commands preserve their own failure status through the undo subshell
and `rollback`; recovery and a failed swap pass the undo status to
`check_signal` before diagnosing exit 5. The undo subshell keeps `SIGNAL=0`
so an already handled parent signal does not stop its work. A failed undo
leaves the swap active for a safe retry. After a failed swap, `install_files`
retries a failed undo once itself, checking each failure for signals. It then
decides the second line from where the entries are after undo (its retry
included), not from undo's status. When a new entry (`new` in the journal, moved
by the run) is still at its path, it prints on a fresh install "The files could
not be removed. Run this script again: it removes them and installs watane." and on a reinstall
"The files could not be put back. Run this script again to restore the installed
version." It prints the second text also if an old entry path is missing or an
old entry other than the receipt still has its `.old.<pid>` name. Otherwise it prints
`Nothing was changed.`
On a fresh install (no entry of the receipt's list, the receipt included,
existed before the swap began, so there was no installed version) the second line is `Nothing was installed.` instead. When the
failure came after the receipt's rename (the receipt `mv` renamed the file and
returned non-zero, e.g. killed), undo finishes the commit, the new version is
installed, and the run exits 5 with `watane install: a step after the install
failed`, then `watane <v> is installed.` and `Run watane-dev doctor to check the
maker tools.` (3.9; the "interrupted" wording is for a real signal only), never
"Nothing was changed". The three diagnoses exit 5. A failure that only leaves staging names behind does
not mean the old version needs restoring; the next run cleans those names.
Staging, journal writes and cleanup helpers also preserve program statuses until the caller checks for signals.
Every site that drops or remaps a program's status must pass the original
status through `check_signal` before interpreting it: constant `exit` or
`return`, `die`, ignored failures (`|| true` or a fallback assignment),
negated program predicates, and command substitutions whose status would
otherwise be overwritten. `die` checks its incoming status as its first
command as a last dispatch point, but callers must explicitly check a failed
program status before entering `die`, so macOS `sh` losing a pending trap
under load cannot turn a signal into a diagnosis. The scan gives `|| die` no
exemption, including a
substitution assignment and a diagnostic on the following line.
A negated program predicate must instead capture the unnegated
status before checking it. Helpers may preserve and return the status to
a caller's checkpoint; undo retains `SIGNAL=0` and propagates failures to
the parent so it can finish recovery. Builtin-only predicates and formatting
substitutions have no external program status to preserve. The conservative
source scan `tests/it/status_audit.rs::ac3b_status_remapping_requires_a_signal_check`
is a regression guard for honest edits, not a security boundary: someone who
can edit the script controls its behavior. It rejects new unchecked spellings of `||`, command substitutions, and negation
in command position: after `if`, `elif`, `while`, `until`, `&&`, `||`, `;`,
`|`, `)` (a case arm), a single `&`, or at the start of a command, with any
whitespace (including two spaces or a tab after `if`). The same rules apply
to every such negation. Negation inside `$( ! ... )`
or `$(! ... )` is rejected regardless of a later checkpoint, which would see
only an inverted 0/1. Quote state carries across physical lines.
Other status-discarding forms require hand review rather than scanning:
`if prog; then` without a checking else, `until prog`, `prog && x`, a bare
pipeline, `prog; :` in the `set +e` undo subshell, and `if helper` where
that helper uses `|| return`. The line tokenizer is not a shell parser:
here-documents, backticks, escaped newlines, nested shell quoting/substitutions
(including subshell parentheses inside substitutions), inline comments with
quote characters, and compound lists spanning lines (including split fallback
or checkpoint bodies) require hand review. Text matching of inline checkpoints
and exceptions does not prove control flow; multiple commands or substitutions
on one logical line also need hand review. The scan recognizes builtin
predicates (`[`,
`read`, `command -v`), calls to the short named set of builtin-only or
internally checked helpers, and status-preserving `|| return` and
`|| exit "$?"` by rule. Helper bodies remain subject to the scan; adding a
helper to the set, or making one return a program's status unchecked,
needs the same review as an exception. Exact,
function-scoped, commented exceptions cover only signal-handler dispatch,
the saved rustup status, the two conditional substitutions whose branches
check their status, byte formatting and the builtin tty probe. Changes to
a special exception require reviewing its reason; ordinary builtin line
edits do not require an exception.

A real exit of 129/130/141/143 from any child (rustup, rustup-init, tar,
mktemp, ...) is treated as that signal, without its cause line; nothing is
installed and cleanup and rollback still run. The shell prints its own
`Terminated` line when a TERM kills the child it waits on and that child's
stderr is the person's terminal. The download (`curl`), the unpack and listing (`tar`),
the checksum program and the swap's and staging's `cp` and `mv` write their
stderr to the temporary folder, shown when they fail, and the call itself
runs under `2>/dev/null` so the shell's line cannot appear there. The text is printed as printable ASCII, tab and newline, and any other byte (a C0 or C1 control, DEL, any 8-bit byte) becomes `?`, by `LC_ALL=C tr` under `check_signal` like every other program, so a tool or a downloaded file cannot put a terminal sequence on the person's screen. A rustup step, whose output
is meant to be seen (3.7), may still show it: an accepted limit, since hiding
that stderr would hide rustup's errors. A signal during final
cleanup may leave the temporary folder and the lock (3.6.2). A signal while a question waits
is acted on when the read returns. Cleanup preserves the signal code.

**A signal after the commit** (the receipt was moved into place, 3.6 step 4's
move of `receipt.new.<pid>`, so the new version is installed and stays): the
exit trap, once the swap's cleanup is done and the temporary folder removed,
prints on stderr the two lines of 3.9 (`watane <v> is installed; the run was
interrupted before it finished.` and `Run watane-dev doctor to check the
maker tools.`) and the run exits with the signal's code. This covers every
point from the commit to the end of the success block, the toolchain
question included. A signal while either question waits or while rustup
runs starts the hint on a new line. A signal while the toolchain question waits or while
offer A downloads the rustup installer also prints,
after those two lines and on stderr, the "install it later" block of 3.7 for the
state found (the same lines as for the answer `N`, without `toolchain: not
installed`). A signal before the commit leaves no folder the run created (3.6 step 4;
IN-47). Ctrl-C before the commit prints
`watane setup was interrupted. Run the same command to try again.` on a
new line. While the shell is still reading the script, its initial INT
trap records the signal. An INT before the shell has run that trap (the
script's first commands, which only set the flag and the early EXIT trap)
kills the shell with no text: an accepted limit, since nothing was written.
When the input pipe closes, the early EXIT trap uses that flag to print
the hint and exit 130, including after a parse error from an incomplete
function. The shell may print its own parse error first.
These lines are printed once, by the exit trap, whichever way the
signal reached it (IN-45). At the uninstall home question it instead prints
the uninstall outcome (8.4) and that the watane home was kept.

"After the commit" is decided by the state undo uses: the journal exists and `receipt.new.<pid>` is gone; the exit trap reads that before undo runs, so a signal that lands between the receipt's `mv` and the next command still prints the hint (no flag set after the `mv` decides it).

The trap runs `rm -rf <temporary folder>` on `EXIT`, and on `HUP`, `INT`,
`PIPE` and `TERM` first undoes a swap in progress (3.6 step 4), then exits with 129, 130, 141 and 143. `PIPE` is what a closed reader (`curl ... | sh | head`) sends at the next write; the handler ignores further `HUP`, `INT`, `PIPE` and `TERM` so its own messages and a second signal cannot kill it. An undo removes its journal before cleaning any staging names (3.6 step 4).
The swap remains active through quarantine removal (`xattr`) and the
post-commit cleanup of 3.6 step 5; it is cleared only after that cleanup
returns. A signal after the receipt commit therefore reaches undo's
committed branch, which finishes cleanup without reverting the new version.
A kill before journal removal leaves the evidence needed to repeat the
undo; a kill afterwards leaves only staging cleanup, so recovery never
removes a replacement that the person put at an entry path. The swap counts
as undone only when its undo ended: macOS `sh` forks a subshell with a trapped signal still pending and that subshell dies of it, so an undo that did not end leaves the swap in progress for the handler that runs next. During a swap or undo, macOS `sh` can also lose an `INT` that lands just after the child it waited on died of it; the retained child status still ends the run with the signal code and no cause line. A `.new.<pid>` or `.old.<pid>`
left by a kill between 3.6 steps 2 and 3 is found and removed (after its
journal, if there is one, was undone) by the next run, at 3.6 step 0 (after the checksum matched, so nothing outside the
temporary folder changes before step 10): a name `<path>.new.<n>` or
`<path>.old.<n>` where `<path>` is an entry of 3.6 that the rule of 8.5
allows, `<n>` is one or more digits and nothing else, and `kill -0 <n>`
fails or `<n>` is the script's own pid (a name with its own pid can only be
left by an earlier process that had the same pid). Any other name (`watane.old.mine`) is left alone.

### 3.9 What it prints

After a failed swap (exit 5), stderr reports `could not put the files in
place`, then `Nothing was changed.` (`Nothing was installed.` on a
fresh install) when undo restored the previous state. The script does not
verify that the previous install works. It instead prints
`The files could not be put back. Run this script again to restore the installed version.` if an old
entry the run moved is missing or not yet back from its `.old.<pid>` name after
retrying a failed undo once without a signal (3.8). Staging cleanup
failure alone uses the first text; both cases exit 5. A swap that fails after
the receipt's rename (3.8) prints, instead, `watane install: a step after the
install failed`, `watane <v> is installed.` and `Run watane-dev doctor to check the
maker tools.`, and exits 5. A checksum or archive failure before any swap (exit 4 or 5)
ends with `Nothing was installed.` when no receipt exists, and with `Nothing was
changed.` when one does: such a failure runs before `recover` (3.6 step 0), so it cannot know whether the
installed version still works (an interrupted uninstall or killed swap may have left it incomplete). When undo, after
its retry, left a new entry at its path, the second line is `The files could not be put
back. Run this script again to restore the installed version.` (reinstall) or `The files
could not be removed. Run this script again: it removes them and installs watane.` (fresh install),
never "Nothing was".

Stdout carries the progress and the result, stderr the errors. No colour,
no cursor movement, no emoji; each line is a fact or a command, so an
agent can read it (F-MAKE-5). `$HOME` is shown as `~`; so is the resolved
home (`pwd -P`, which differs from `$HOME` when the home is reached through a
link, such as `/var` -> `/private/var` on macOS), in every path the script
prints: each `skipped <path>: ...` line and each `... resolves to <path>`
line (8.5 rule 4, 3.4.2) name a path inside the home as `~/...`, the entry
and the resolved folder alike, a resolved folder that is the home itself as `your home
folder itself` (3.4.1, 3.6 step 3), and a path outside the home stays absolute (IN-48).
A reader that closes the output early (`--status | head -1`) gets no
`write error` text from the script: the next write ends the run with `PIPE`
(exit 141, 3.8) and nothing on stderr; when the reader closes only after
the last line was written, the exit is 0. Only a signal hides printf's error text: any other
write error to stdout (a full disk, a closed stdout, an ignored `PIPE`) ends the run with exit 1
and no text of printf's, never a silent carry-on.

**The line after an interruption** (3.8). Exactly, on stderr:

```text
watane 0.1.0 is installed; the run was interrupted before it finished.
Run watane-dev doctor to check the maker tools.
```

When the installed tools are off `PATH`, the second line instead names
`~/.local/bin/watane-dev doctor`.

The success output
of INST-S-1 (answer `N`, `PATH` ok), exactly:

```text
watane 0.1.0: installing for aarch64-apple-darwin
downloading watane-0.1.0-aarch64-apple-darwin.tar.gz
checked: sha256 matches SHA256SUMS of release v0.1.0
installed:
  ~/.local/bin/watane
  ~/.local/bin/watane-dev
  ~/.local/bin/watane-node
  ~/.local/bin/watane-fetch
  ~/.local/share/watane-dev/vendor
  ~/Applications/watane.app
<the toolchain block of 3.7>
watane 0.1.0 is installed.

If macOS says "watane" cannot be opened, or could not verify that it is free of malware:
  watane.app is not signed by an Apple developer, because there is no account behind watane.
  Open System Settings, Privacy & Security, find the line about "watane" and press "Open Anyway".
  Or run this once, then open the app again:
    xattr -dr com.apple.quarantine ~/Applications/watane.app

Next:
  open ~/Applications/watane.app        the app
  watane-dev doctor                     checks the maker tools
  watane-dev new reading-list           makes a mod
```

Before `Next:` and after the Gatekeeper block, when `<prefix>/bin` is not
on `PATH` (a colon-wrapped match of `:<prefix>/bin:` in `:$PATH:`), the
block of 3.10. When the toolchain is not `ok` at the end of step 13 (state `none`
or `no target`, not installed), one more line follows the three `Next:` lines:
`  (install the toolchain first: see above)`.
`watane-dev new` is the real command (`dev/src/cli.rs`).

**Command line tools.** At the end of step 13 the script runs
`xcode-select -p >/dev/null 2>&1`. If it fails (no tools), whatever the answer
to the offer and whether or not the toolchain is `ok`, the script prints after
the `Next:` lines, on stdout:

```text
watane-dev needs the macOS command line tools (a C linker and git). Run this and follow macOS's own dialog:
  xcode-select --install
```

If it succeeds, the script prints nothing about the tools. The script never
runs `xcode-select --install` itself, since macOS opens its own dialog and
the install is the person's to start (IN-30, INST-S-34). The check says
nothing about whether `cc` works, only whether macOS has a developer
directory.

Errors: first line `watane install: <cause>`, then lines that say what to
do. Exit codes:

| Code | Meaning |
|---|---|
| 0 | done, or `--help`, or `--status` with a receipt, or uninstall done; includes the answer `N` |
| 1 | usage, root, no temporary folder, a write to stdout that failed with no signal (3.9) |
| 2 | unsupported platform, a missing tool, or an install folder that resolves outside the home or to the home itself (3.4.1) |
| 3 | a download failed |
| 4 | the checksum does not match, `SHA256SUMS` has no line for the archive, or its checksum field is not 64 lowercase hex characters |
| 5 | the archive is not a watane archive, the files could not be put in place (rolled back), interrupted-install recovery failed (3.6 step 4), or another install is running (3.6.1) |
| 6 | the toolchain step failed (watane itself is installed) |
| 7 | absent or unrecognised receipt (`--status`, `--uninstall`) |
| 8 | files that watane did not install are where it would install (3.4.2); nothing was changed |
| 129, 130, 141, 143 | `HUP`, `INT`, `PIPE` (the reader of the output went away), `TERM` |

### 3.10 `PATH`

Printed when `~/.local/bin` is not on `PATH`:

```text
~/.local/bin is not on your PATH, so a new terminal will not find watane-dev yet.
Add it, then open a new terminal:
  echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc
```

The file is `~/.zshrc` for `SHELL` ending in `/zsh`, `~/.bash_profile`
for `/bash`, and for any other shell the line `export PATH=...` alone with
`add it to your shell's startup file`. The script edits no file (INST-F-15,
Q5). In this run, the lines of `Next:` give the full path
(`~/.local/bin/watane-dev doctor`).

## 4. The archive

### 4.1 Names

One archive for each platform of a release, named
`watane-<version>-<target>.tar.gz`, `<version>` without `v`, `<target>` a
Rust target triple. The release ships `aarch64-apple-darwin` and `x86_64-unknown-linux-gnu` archives.
The release's files, all assets of the GitHub release `v<version>`:

| File | What |
|---|---|
| `watane-<version>-aarch64-apple-darwin.tar.gz` | macOS archive |
| `watane-<version>-x86_64-unknown-linux-gnu.tar.gz` | Linux command-line archive |
| `SHA256SUMS` | one line per archive: `<64 hex>␣␣<file name>`, the format of `shasum -a 256` |
| `install.sh` | the script of 3.1, version baked in |

### 4.2 The tree

`tar -czf` of one top folder, made with `COPYFILE_DISABLE=1` so that
no `._` files enter it:

```text
watane-0.1.0-aarch64-apple-darwin/
  VERSION                         "0.1.0" and a newline
  bin/
    watane                        host/src/bin/watane.rs (release build)
    watane-dev                    dev (release build)
    watane-node                   node (release build)
    watane-fetch                  dist (release build, required from S425)
    watane-release-inspect        dist (release build, required from S444; release proof only)
    watane-release-sign           dist (release build, required from S444; release proof only)
    watane-release-control        dist (release build, required from S444; release proof only)
  share/
    watane-dev/vendor/            the output of dev/scripts/vendor.sh: one folder <crate>-<version> for each crate of dev/allowlist/Cargo.lock
    watane/
      install.sh                  the script of 3.1
      VERSION                     "0.1.0"
  Applications/
    watane.app/                   the bundle of 7.3
      Contents/_CodeSignature/    CodeDirectory, CodeRequirements, CodeResources, CodeSignature (when codesign is on PATH)
```

The Linux archive has the same `VERSION`, `bin/`, and `share/` entries, but no `Applications/` directory or app bundle. `install.sh` remains macOS only. S425 adds `bin/watane-fetch` to both existing release archives. Archives before that addition and their receipts retain the three-program layout. From S444 both archives also carry `bin/watane-release-inspect`, `bin/watane-release-sign` and `bin/watane-release-control` (the release build of `dist/src/bin/`), so that the release proof can pin all its tool digests from one archive (`dist/release-proof/README.md`, "Release tools gate"). `install.sh` does not install them: they are not on a person's PATH, its `RELS` list and the receipt are unchanged, and `SHA256SUMS` stays one line per archive.

For pinned maker CI, extract the existing archive for the target into a
private staging directory and use its CLI files directly, with no app
launch or interactive installer. Verify the archive using section 5. The
maker lock checks the version and the host WIT bytes separately (dev
10.3.1).

`share/watane/VERSION` is in the tree so that the receipt can list it;
the top `VERSION` is what step 9 of 3.4 checks. `bin/` and `share/` keep
the sibling layout that `vendor_dir` needs. The vendor folder is about
26 MB and is part of the archive because the maker tools build offline
(F-QUAL-1, `dev 6.2`): a first `watane-dev test` must not fetch crates
(Q9). Each program is one executable, statically linked
Rust, linked only against system libraries.

`package.sh <target> <version> <out-dir>` assembles it from
`target/release/{watane,watane-dev,watane-node,watane-fetch}` and, from S444, the three release tools `watane-release-{inspect,sign,control}`, the bundle at
`target/release/bundle/macos/watane.app`, `dev/scripts/vendor.sh` and
`install/install.sh` (with `@RELEASE@` replaced), checks the layout
(`VERSION`, each required executable including `watane-fetch` from S425 and the three release tools from S444, the vendor folder non-empty,
`Info.plist`), runs `codesign --force --sign -` on the programs and
`codesign --force --deep --sign -` on the app, then `codesign --verify
--deep --strict` on each (ad hoc: Apple silicon will not run an unsigned
binary; this is no identity, section 6), writes the archive, the baked
`install.sh` (the third asset of 4.1, the same bytes as
`share/watane/install.sh`) and `SHA256SUMS` into `<out-dir>`. It needs no network except what
`vendor.sh` needs. It exits non-zero and writes no archive when a check
fails: the message starts `package.sh: missing part:` and names the part (a program, the
app or its `Info.plist`, `dev/scripts/vendor.sh`, or an empty vendor folder). Every input is
looked up from the checkout that holds the script (`<checkout>/target/release/...`,
`<checkout>/dev/scripts/vendor.sh`), so `tests/it/package.rs` copies `package.sh` into a
miniature checkout of fake programs and runs it there. The `codesign` and `otool` steps run
only when the tool is on `PATH`. When `codesign` runs, the bundle also holds
`Contents/_CodeSignature/` and exactly its four files `CodeDirectory`,
`CodeRequirements`, `CodeResources`, and `CodeSignature`; without it no
`_CodeSignature` entry is expected in the fake bundle.

## 5. Checksums

`SHA256SUMS` is made by `package.sh` (4.2), in the job that makes the
archive, with `cd <out-dir> && shasum -a 256 <archive file name> > SHA256SUMS`
(the bare name, and no `-b`: a path such as `dist-out/watane-...` or a
`*` before the name would leave the script's `awk` with no line, exit 4 for
every person), and uploaded in the same release. The script (step 8) takes the line whose second field is
exactly the archive name (`awk -v f=<name> '$2 == f { print $1 }'`; zero or
more than one match is exit 4), refuses a first field that is not 64 lowercase hex characters (exit 4, `SHA256SUMS has an invalid checksum for <archive>`, the field not echoed), computes `shasum -a 256 <archive>` (else
`sha256sum`) and compares the two 64-character strings as text.

**What the check protects against:** a truncated or corrupted download; a
cache or mirror that serves a different archive than the release holds; a
mismatch between the script and the archive version; a mistake in the
release (an archive replaced and `SHA256SUMS` not).

**What it does not protect against** (AC5): anyone who can change both
files of the release, which means a person with write access to the
repository's releases, a stolen maintainer token, or a malicious workflow
change; the script itself, which arrives over TLS from the same place and
is not covered by `SHA256SUMS` (a person who pipes `curl` to `sh` trusts
GitHub and the repository's owner at that moment); a certificate authority
that the person's Mac trusts and that is misused; a compromised Mac. It is
not a signature: nobody vouches for the release's author. The trust is
stated in `spec/TECHNICAL.md` 6 ("Install" row and the not-protected list).
Q2 lists the stronger options and what each costs.

## 6. Gatekeeper

### 6.1 What happens and what the script does

Facts that the design rests on (checked on a clean Mac in INST-S-23, Q1):
macOS Gatekeeper checks a file that carries the extended attribute
`com.apple.quarantine`; `curl` and `tar` do not set it, and a browser
download does. The programs are ad-hoc signed (4.2), which Apple silicon
requires to execute them at all; an ad-hoc signature is not an
identity, and Gatekeeper's notarisation check does not apply to a file with
no quarantine mark. The app is therefore expected to open with no prompt
when installed by the script. The script still runs, as the person's own
user and with no `sudo`:

```sh
xattr -dr com.apple.quarantine "$HOME/Applications/watane.app"
```

so that an app copied by a browser or AirDrop in an earlier attempt, or an
archive that was quarantined on the way (a mirror behind a browser),
opens. A failure of this command is ignored (the app carries no mark, or
`xattr` found nothing to delete).

### 6.2 The text

Printed in the next-step block (3.9), always, because it costs a few lines
and spares a person a search if macOS does prompt:

```text
If macOS says "watane" cannot be opened, or could not verify that it is free of malware:
  watane.app is not signed by an Apple developer, because there is no account behind watane.
  Open System Settings, Privacy & Security, find the line about "watane" and press "Open Anyway".
  Or run this once, then open the app again:
    xattr -dr com.apple.quarantine ~/Applications/watane.app
```

Why this and not more steps: "Open Anyway" in Privacy & Security is the
route that macOS 15 and later leaves (a control-click "Open" no longer
bypasses), and the `xattr` line is one command that does the same for the
file. Both are the person's own act on a file they chose to download. The
text says the app is unsigned and why, so no one is led to think it is
notarised. It is the human's decision (2026-11-15) and S50a's reading of
"as few and as calm steps as macOS allows".

What removing the quarantine mark gives up: macOS's check that Apple's
notary service has seen the app, which watane cannot have. What it keeps:
the SHA-256 check of 5, and the person's own decision to run the line.

## 7. The release workflow

`.github/workflows/release.yml`, implemented in S50c-2.

### 7.1 Trigger and runner

```yaml
on:
  push:
    tags: ['v[0-9]+.[0-9]+.[0-9]+*']
  workflow_dispatch: {}      # no inputs: a hand run is always a dry run
  pull_request:
    branches: [main]           # Linux archive and gate only
permissions: {}              # nothing at the top; each job names its own
```

Four jobs, so that no code that the build runs holds a token that can
write to the repository:

| Job | Runs on | Permissions | Does |
|---|---|---|---|
| `package-macos` | `macos-15` (Apple silicon) | `contents: read` | steps 1 to 7 of 7.2; uploads the archive, `SHA256SUMS` and `install.sh` as a workflow artifact |
| `package-linux` | `ubuntu-latest` | `contents: read` | builds the three CLI programs and packages the Linux archive without an app |
| `test-linux-archive` | `ubuntu-latest` | `contents: read` | downloads the Linux archive on a fresh runner for PRs and hand runs, verifies its checksum, then runs its `watane-dev doctor` and `watane-dev test` on attitudes at pinned S493 commit `acf98f0d0627de4a8dcae9f8727250c8cf8a12f0` (bumped deliberately in the job); skipped for tag pushes |
| `release` | `ubuntu-latest` | `contents: write`, environment `release` for a full version and `prerelease` for a tag with a `-` (Q16) | only on a tag push, after both packages; no checkout, no `cargo`, no script of the repository: it downloads both artifacts, combines checksums and publishes both archives |

Why: the build compiles every dependency's build script, `tauri-cli` and
the vendored crates; any of them that is hostile runs with the job's token
and, by default, the checkout's persisted credentials. With
`contents: write` there, a crate author could push to a branch, move a tag
or replace release assets. So the build job's checkout sets
`persist-credentials: false`, and its token can only read.

A `workflow_dispatch` run executes both package jobs and the Linux archive gate (a dry run: no release); it has no input that turns the release on. A pull request executes only `contents: read` jobs: `package-linux` and `test-linux-archive`; macOS packaging and the publisher are skipped. A tag push executes both package jobs and the publisher, without running attitudes code in the archive gate. Actions are pinned to full
commit SHAs, each with its release tag as a trailing comment: `actions/checkout`
v7.0.1, `actions/upload-artifact` v7.0.2 and `actions/download-artifact` v8.0.2,
all of which run on `node24` (their `action.yml` says `using: node24`), so a run
shows no forced-runtime warning. The inputs in use (`persist-credentials`,
`fetch-depth`, `name`, `path`, `if-no-files-found`) mean what they meant in v4;
hidden files are still left out of an upload (`dist-out/` has none). A
tag with a `-` (`v0.2.0-rc1`) makes a prerelease, which
`releases/latest` never serves; it publishes through the `prerelease`
environment, which has no required reviewer, so an agent can cut one
unattended and only an exact pin reaches it. A tag whose commit is not on `main` is
refused (7.2 step 2). That check guards against a mistake, not an
attacker: a tag push runs the `release.yml` of the tagged commit, so a
person who may push a `v*` tag on a commit of their own can delete the
check in that commit. What stops an unreviewed full release is Q16: the `v*`
tag ruleset and the `release` environment's required reviewer (IN-28); a
prerelease is stopped only by the tag ruleset.

### 7.2 Steps

1. Checkout (`actions/checkout` v7.0.1, node24) with
   `persist-credentials: false` and `fetch-depth: 0` (step 2 needs
   `main`'s history).
2. **Version and origin check**: the tag without `v` equals `version` in
   `host/Cargo.toml`, `dev/Cargo.toml`, `node/Cargo.toml`, `dist/Cargo.toml`, `app/Cargo.toml`
   and `app/tauri.conf.json` (on a hand run, which has no tag, the version is
   `host/Cargo.toml`'s and the six must still be equal), and on a tag run `git merge-base
   --is-ancestor "$GITHUB_SHA" refs/remotes/origin/main` succeeds (the full
   ref name: with `fetch-depth: 0` every tag is fetched, and a tag named
   `origin/main` would win the short name); otherwise the job
   fails before it builds (Q7).
3. Rust: the runner's stable toolchain (at least the `rust-version` of
   `host/Cargo.toml` and `dev/Cargo.toml`); no Wasm target, since the job
   builds and tests no mod. **No cache** (`actions/cache`,
   `Swatinem/rust-cache` or `setup-*` caching): a release restores nothing
   that another workflow run wrote, because a cache entry from another run
   (`target`, or the unpacked sources under `~/.cargo/registry/src`, which
   cargo does not re-hash) would enter the archive unchecked. A release
   build is slower; that is its price.
4. `MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --release --locked -p
   watane-host -p watane-node -p watane-dist` builds the other programs of 4.2.
   Then build `watane-dev` separately, last, with `--no-default-features --features
   fake-claude` (dev 1.1, 18.1), and run `.github/scripts/release-dev-features.py`
   immediately after it to check the resolved features. The released dev binary
   must not include `fake-host`. INST-S-29's release-workflow line check catches
   ordinary edits to these commands and build environment, not an adversarial
   workflow author. It does not parse all shell forms (conditionals, wrappers,
   quoting and substitution); a full shell parser is outside this guard.
   Not protected: `app/tauri.conf.json`'s `beforeBuildCommand` could rebuild
   `watane-dev` after the feature check. Extra Tauri build arguments, a `cargo`
   wrapper on `GITHUB_PATH`, or `.cargo/config.toml` or `CARGO_HOME` changes
   could do the same; a later slice (#682) decides how to check the built
   binary before packaging.
5. The app (7.3).
6. `install/package.sh aarch64-apple-darwin <version> dist-out/`.
7. **Smoke**: `sh install/tests/clean_mac.sh --from "$PWD/dist-out" --fresh-home`
   (12.3): the install into a temporary `HOME` with `file://` as the
   release base, the assertions of 12.4, `watane --version`,
   `watane-dev --version`, `watane-node --version`, `otool -L`. The
   runner has no terminal, so the toolchain is not installed; the runner's own rustup is hidden by the
   `PATH` of the test.
8. Linux: `package-linux` builds the other programs of 4.2 with `--release --locked`, then builds `watane-dev` last with `--no-default-features --features fake-claude` and immediately runs the same feature guard as step 4 (dev 1.1, 18.1). It packages `x86_64-unknown-linux-gnu`. On pull requests and hand runs, `test-linux-archive` downloads that artifact on a fresh Ubuntu runner, verifies its checksum, installs `wasm32-wasip2` and `wasm32-wasip3` on stable, and runs its `watane-dev doctor` and `watane-dev test` on attitudes at pinned S493 commit `acf98f0d0627de4a8dcae9f8727250c8cf8a12f0` (bumped deliberately in the job). On tag pushes this gate is skipped, so external repository code cannot affect release artifacts.
9. Release (the `release` job, tag runs only): `gh release create v<version>
   --draft --title "watane <version>" --notes-file release-notes.md
   watane-<version>-aarch64-apple-darwin.tar.gz
   watane-<version>-x86_64-unknown-linux-gnu.tar.gz SHA256SUMS install.sh`
   (`GITHUB_TOKEN`, `--repo "$GITHUB_REPOSITORY"` since there is no checkout).
   The macOS `SHA256SUMS` file receives the Linux archive's checksum line before
   publication, so it holds exactly two lines, macOS first. The notes file has
   the latest and pinned macOS install commands, the sentence that the Linux
   archive is CLI only for mod CI and has no installer, and a link to
   `install/TECHNICAL.md` 6.2 for the Gatekeeper step. Then list the newest 100 releases,
   select the one draft among them whose `tag_name` is the exact tag, and PATCH its numeric
   release ID with `draft=false` as the last step, so that `latest/download`
   never serves a release with missing files. A failure before that leaves
   a draft, which no URL serves. To recover, delete that stale draft and rerun
   the workflow for the tag.

No job writes a cache or a secret into the archive, or uses a secret but `GITHUB_TOKEN`. Pull requests trigger only read-only Linux jobs, with no secrets or publisher. The publisher runs only on tag pushes and uses artifacts from the two package jobs. INST-S-29 checks the file `release.yml` for these rules
in `cargo test`.

`tests/it/workflow.rs` (INST-S-29) uses job-scoped line rules, without a YAML
dependency. It checks the triggers, permissions, ordered build commands,
version/origin checks, artifact handoff and draft publication. In-test copies
remove each required rule or add an unsafe step/input; each must be rejected.
Shell continuations are joined, and `-- --locked` must end the Tauri build
command itself. These are regression checks of this workflow's supported
syntax, not a general YAML or shell security analyzer. The same file checks
the README's install commands and link to `FUNCTIONAL.md`.

### 7.3 Bundling `watane.app`

`app/tauri.conf.json` has `bundle.active: false`, so a plain
`cargo build` makes a binary, not a bundle. The workflow does not edit
that file; it asks the bundler for the app with a config override:

```sh
cargo install tauri-cli --version '=2.12.4' --locked   # an exact version, not cached
cd app && cargo tauri build --bundles app \
  --config '{"bundle":{"active":true,"targets":["app"],"macOS":{"minimumSystemVersion":"14.0"}}}' \
  -- --locked
```

`tauri-cli` passes what follows `--` to `cargo build`, so the app is built
with the lock like the programs of step 4; without it cargo would
resolve the dependencies of `app` anew and the release could carry crates
that nobody reviewed. INST-S-29 checks it like the rest of the
file: the command of `release.yml` that holds `cargo tauri build`, its
`\`-continued lines joined, must hold a word `--` followed by `--locked`,
and the command of step 4 must hold `--locked`.

The selected `tauri-cli` version is **2.12.4**: the CLI released with
`tauri` **2.12.5** of `Cargo.lock` (the same day, on the same `tauri-utils`
2.10.2). The two crates number their versions apart; bump them together.
The build job sets `RUSTUP_TOOLCHAIN=stable` to use the runner's toolchain
without installing the checkout's pinned toolchain or its Wasm target.

The version of `tauri-cli` is exact (a person bumps it
by hand): a range would let a new upload to crates.io run in the release
build. The command writes `target/release/bundle/macos/watane.app` (the product name
is `watane`, `tauri.conf.json`) with `Info.plist` merged from
`app/Info.plist` (the `NSAppTransportSecurity` entries without which no
mod page loads, `app 12`), the icon, and the version of
`tauri.conf.json`. `cargo tauri build` also builds the binary with
Tauri's `custom-protocol` feature, which a plain `cargo build --release`
does not. `package.sh` then re-signs ad hoc (4.2). The bundle's
executable name is whatever Tauri gives; no document or script depends on
it. If this route fails on the runner, the fallback (Q6) is to assemble
`Contents/MacOS`, `Contents/Info.plist` and `Contents/Resources` by hand
in `package.sh`; the tree of 4.2 does not change.

## 8. Version, upgrade, uninstall

### 8.1 Version and the receipt

A person learns the version with:

| Command | Prints |
|---|---|
| `watane --version` | `watane 0.1.0` (exists: `host/src/bin/watane.rs`) |
| `watane-dev --version` | `watane-dev 0.1.0` (exists: clap `version`) |
| `watane-node --version` | `watane-node 0.1.0` (stage 2 adds it) |
| the app | `Info.plist` `CFBundleShortVersionString` = `0.1.0`; Finder's Get Info shows it |
| `sh ~/.local/share/watane/install.sh --status` | the receipt, below |

When the reader of `--status` has closed the
output (`--status | head -1`) it exits 141 with nothing on stderr (3.9), or 0
if all lines were written before the reader went away. It prints, for the receipt of INST-S-1 (exit 0):

```text
watane 0.1.0 (aarch64-apple-darwin)
~/.local/bin/watane
~/.local/bin/watane-dev
~/.local/bin/watane-node
~/.local/bin/watane-fetch
~/.local/share/watane-dev/vendor
~/.local/share/watane/install.sh
~/.local/share/watane/VERSION
~/Applications/watane.app
```

Status prints only receipt paths in the current install set whose
folders pass 8.5 rules 1 to 3. Listed entries absent at their destination,
including entries moved aside during a swap, print as `missing: <path>`.
Status reports dead journals and staging names in the expected physical install
directories as `leftover: <path>`. If a staging name is skipped by a folder
check, stderr warns once for its destination that the install folder is not
where recovery expects it. That warning does not recommend a recovery command.
For a pre-commit journal it also lists the destination paths that the
staged receipt names and the swap has moved into place. These have a
`moved` line and no `.new.<n>` name remaining, with a `new` line or a
backup at `.old.<n>`. If the install lock exists, status prints
`install lock: ~/.watane-install.lock` first, with the pid when 3.6.2 allows it.
A path is listed once: a moved path that the receipt printed above is not
printed again as `leftover:`. When status reported the lock or any leftover,
its last stdout line is one next step that names the command to run, with the
lock removal first when a lock was reported:
`Next: if no install is running, run: rm -rf ~/.watane-install.lock` (lock
only), `Next: run: sh ~/.local/share/watane/install.sh (it recovers the
interrupted install first)` (leftovers only), or
`Next: if no install is running, run: rm -rf ~/.watane-install.lock, then run: sh ~/.local/share/watane/install.sh`
(both). That script is named only when `<prefix>/share/watane/install.sh` is a
regular file (not a link) that a readable receipt lists (the published one, or
the staged one of a dead run when there is none), in the physical folder that
receipt's `resolved` line records for `.local/share/watane` (a relinked folder
holds some other file at that path), so a file that watane did not
install is never named; a run killed before its entry was swapped leaves none, and then
the line says `run the install command again` in its place
(`Next: run the install command again (it recovers the interrupted install first)`,
or `..., then run the install command again` after the lock removal). A clean
status prints no next step. When the receipt path exists but is unrecognised,
status exits 7 with `watane install: not installed: unrecognised receipt at
~/.local/share/watane/receipt`. Status makes no changes. Install and uninstall
perform recovery under their lock (3.6).

The receipt, `<prefix>/share/watane/receipt`, text, staged as
`receipt.new.<pid>` in step 10 and moved into place as the last entry of the
swap (3.6), so it is never half written and never ahead of its files:

```text
watane-receipt 1
version 0.1.0
target aarch64-apple-darwin
path /Users/alice/.local/bin/watane
path /Users/alice/.local/bin/watane-dev
path /Users/alice/.local/bin/watane-node
path /Users/alice/.local/bin/watane-fetch
path /Users/alice/.local/share/watane-dev/vendor
path /Users/alice/.local/share/watane/install.sh
path /Users/alice/.local/share/watane/VERSION
path /Users/alice/Applications/watane.app
resolved .local/bin /Users/alice/.local/bin
resolved .local/share/watane /Users/alice/.local/share/watane
resolved .local/share/watane-dev /Users/alice/.local/share/watane-dev
resolved Applications /Users/alice/Applications
```

A `resolved <folder> <R>` line for each of the four install folders of
3.4.1, `<folder>` relative to `$HOME` exactly as written here and `<R>`
the folder's resolved path (`pwd -P`) when step 4 checked it; 8.5 rule 4
reads them. The format stays `watane-receipt 1`: no release had shipped
when these lines were added, and a receipt without them is still read, its
removals skipped by rule 4.

Older receipts can contain optional `created <folder> <inode>` lines.
The reader ignores them. Inode equality alone cannot authorize directory
removal.

A pre-S425 receipt omits `path <prefix>/bin/watane-fetch`; it remains valid for upgrade or removal.
Status shows that entry when present. Earlier receipts lack the path and
remain readable. The helper is installed or removed with the same receipt
transaction as the other binaries.

Absolute paths, one for each entry of 3.6; a path is the rest of its
line, so it may hold a space but not a newline (a `HOME` with a newline
is refused in step 4, exit 2). The receipt names itself
nowhere; it is removed by the uninstall as the last file.

### 8.2 Upgrade

Run the line again (`latest` gives the newest published release) or the
pinned line. Step 6 reads the receipt; step 10 replaces the paths of the
new archive, then removes the paths that only the old receipt holds; the
receipt is rewritten. Kept: the home, the toolchain, the cache, any file
the person put in `~/.local/bin`. Not checked: whether the new version
needs a newer home format; each program handles its own home (`host`,
`dist`, `log` own that), and `install` adds no migration. Downgrade
(`--release` older) is the same procedure and prints `upgrading watane
<new> to <old>` as written, with the numbers as they are.

### 8.3 Check for a new version

None. watane never checks (VISION). The release page is the notice; a
person who wants to know runs `--status` and compares. An in-app notice
is a feature of `app`, not of `install` (Q11).

### 8.4 Uninstall

`install.sh --uninstall` (INST-F-21, 22):

1. Take the lock (3.6.2). Stop, as an install does, on a journal of a live process other than
   itself (3.6.1, exit 5). Recover first, as 3.6 step 0 (a journal of a dead process is undone or
   finished), so that a killed upgrade leaves neither a missing receipt nor
   `.old.<n>` names behind. Then read the receipt; an absent or unrecognised
   receipt is exit 7 (INST-S-18). An unrecognised receipt is kept and the
   message says `watane install: nothing to uninstall: unrecognised receipt at
   ~/.local/share/watane/receipt`. When this undoes a fresh pre-commit swap with a readable
   staged receipt, also remove the two Watane-specific directories with
   `rmdir` if they are empty and their physical paths match that receipt (the
   same routine as step 2's). That run then has no receipt to read: it exits 7
   as above, and when recovery removed anything its second error line says
   `The files of the interrupted install were removed.`, only when the
   `recovered interrupted watane install` line was printed before it
   (INST-S-33) and recovery left no staging name of a dead run behind (a folder
   whose recorded location differs keeps its `.new.<n>` names, 3.6 step 4) and
   skipped no journal entry (a folder relinked outside the home is not entered, 8.5)
   and could read each dead run's journal during recovery (an unreadable
   journal changes nothing else about recovery). When any of those checks
   fail or another journal stays pending, stderr says `Some files from the
   interrupted install may remain. Check the original install folders.`
   A pending journal also suppresses the `recovered` line.
2. `rm -rf` each `path` of the receipt that the rule of 8.5 allows; a path
   it refuses is left in place, with `watane install: skipped <path>: not a
   path that watane installs` on stderr (INST-S-27). Then remove the
   receipt when 8.5 allows it (else print the same `skipped` line).
   When rule 4 accepts the receipt's location and the respective Watane
   directory, remove the empty `<prefix>/share/watane` or
   `<prefix>/share/watane-dev` with `rmdir`; an empty one that the person
   made herself goes too (an accepted limit: it holds nothing). Keep `~/.local/share`,
   `~/.local/bin`, `~/.local` and `~/Applications`, even when empty: the receipt does not record
   which of them this install made, and other programs of the person use them (IN-49).
3. Print `uninstalled watane 0.1.0`, or
   `partly uninstalled watane 0.1.0 (some entries were skipped or could not be removed)`
   when any entries or the receipt were skipped or could not be removed.
4. Print what it kept, one line each (the home's line comes after step 5,
   and only when the home exists: `deleted: <home>`, or
   `kept: ~/.watane (your home: identity, mods, channels)`, or the kept line
   of a home that may not be deleted, below):
   `kept: ~/Library/Caches/watane-dev (maker cache; safe to delete)` when
   it exists, `kept: ~/.rustup and ~/.cargo (the Rust toolchain; remove
   with rustup self uninstall)` when they exist.
5. The home question, only when the home exists, a real terminal answers
   (`/dev/tty` opens), and
   the home is a folder that may be deleted: an absolute path with no `.`
   or `..` component and no trailing `/`, not `/`, not `$HOME`, and not a
   folder that holds `$HOME` (`$HOME/` does not start with `<home>/`); and
   the same holds for its resolved path `R` (`cd <home> && pwd -P`) against
   the resolved `$HOME`, so that `WATANE_HOME=~/link` with `link` pointing
   at `~` or `/` is refused. The deletion is `rm -rf -- "$R"`, then `rm`
   of `<home>` when it is a link. When `R` is outside the resolved `$HOME` (a link to another disk), no question
   is asked and nothing is deleted: it prints `kept: <home> (not deleted: it resolves to <R>, outside your home folder)`, `To delete it yourself, run:` and `  rm -rf '<R>'` (IN-36). Otherwise no question
   is asked and the kept line reads `kept: <home> (not deleted: not a
   folder that watane can delete)` (INST-S-28), so that a `WATANE_HOME` set
   to `~` by mistake cannot turn one typed word into the loss of every file
   of the person. The question:
   `Delete the watane home <R>? It holds your identity and your mods,
   and cannot be restored without a backup. Type delete to delete it, or
   press Enter to keep it: `, where `<R>` is shown with `~` for the
   resolved `$HOME` (`~/.watane` in the usual case). Only the exact text `delete` deletes it
   (`rm -rf`); the byte reader of 3.7 is used here too, and any extra byte,
   NUL included (`de\0lete`, for example), keeps the home. Then print
   `deleted: ~/.watane` only after deletion. Anything else, an end of
   file and no terminal keep it (INST-S-15 to 17). No flag, variable or file answers this
   question (Q12). Ctrl-C at the question leaves the home intact and prints
   `watane 0.1.0 was uninstalled; the watane home was kept.` (or
   `watane 0.1.0 was partly uninstalled; the watane home was kept.`).
   Tests type the answer on a pseudo-terminal (12.1).

The home is `$WATANE_HOME` if set and not empty, else `~/.watane`, as
`watane_host::default_home()`.

### 8.5 Which paths the script may remove

A receipt is a file in the person's folders, read back by a later run; an
edit, a corruption, a receipt written under another `HOME`, or a bug of a
later version must not make the script delete more than watane installs.
So every removal (an uninstall, the paths that only an old receipt holds,
the stale names of 3.8) first checks the path as text, against the current
`HOME` (which step 4 requires to be absolute, not `/`, with no newline and
no `.` or `..` component). A path is allowed only when:

1. it holds no newline and no `//`, does not end in `/` (`rm -rf
   link/` deletes what the link points to), and no component is `.` or
   `..` (no `/./`, `/../`, and it does not end in `/.` or `/..`); and
2. it is exactly `$HOME/Applications/watane.app`; or it is
   `$HOME/.local/bin/<name>` where `<name>` starts with `watane`, holds
   no `/` and does not end in `.mine` (the name that 3.4.2 tells the person to give aside); or it lies strictly below `$HOME/.local/share/watane/` or
   `$HOME/.local/share/watane-dev/` (not the folder itself); and
3. the folder that holds it resolves inside the resolved install folder it is listed under
   (`~/.local/bin`, `~/.local/share/watane`, `~/.local/share/watane-dev`, `~/Applications`), and
   that folder strictly below the resolved home (never the home itself), as in
   3.4.1 (`--uninstall` too checks this, so a link put at
   `share/watane-dev` after the install does not make it delete `vendor`
   elsewhere); and
4. for a path read from a receipt (the uninstall's paths and the receipt
   itself, 8.4 step 2; the paths that only the old receipt holds, 3.6 step
   5), that receipt holds the line `resolved <folder> <R>` for the install
   folder the path is listed under, and the folder resolves now to exactly
   `<R>`. Otherwise the path is left in place with `watane install: skipped
   <path>: <folder> resolves to <now>, not to <R> as at install` on stderr
   (`<folder>` as `~/<folder>`; `<path>`, `<now>` and `<R>` as `~/...` when they lie
   inside the home, absolute otherwise, 3.9; `<R>` reads `an unrecorded path` when the
   line is missing). The line `skipped <path>: not a path that watane installs`
   (rules 1 to 3) names `<path>` the same way. So a link made after the install inside the home
   (`~/.local/share/watane-dev -> ~/Documents`), which rule 3 allows, does
   not make a receipt line empty the folder it now points at (IN-42).
   The Install row’s “whatever the receipt says” assumes Watane wrote the receipt
   and that `receipt.new.<n>` and the receipt folder have not been tampered with.

`<prefix>/bin/watane-fetch` qualifies as a Watane binary under rule 2.
The receipt and resolved-folder checks still apply to its removal, including
on downgrade to an earlier archive.

A prefix test alone is not the rule: `$HOME/.local/../Documents` starts
with `$HOME/.local/` and is refused by 1; `$HOME/.local/share/fish` is
under `$HOME/.local/` and is refused by 2. The rule names folders, not a
list of today's eight entries, so a later version may add an entry below
them and an older script still removes it on a downgrade. `rm -rf` of an
allowed path that is a symbolic link removes the link, not what it points
to.

## 9. Linux (TC-7, second)

The release builds the CLI-only `x86_64-unknown-linux-gnu` archive on `ubuntu-latest` to run mod gates. The installer remains macOS only. A Linux desktop installation is deferred because:
- the app on Linux is only tested in an arm64 Docker image under `xvfb`,
  with the front tests not run (`app 12` stage F, `app/NOTES.md`); a Linux
  app that nobody has seen on a desktop is not something to hand a person;
- it needs system packages (GTK 3, WebKitGTK 4.1) that the script cannot
  install without root, which it never uses;
- the desktop app and Linux installation have no clean-machine test in this slice;
- the first journey is Alice on a Mac (VISION).

The script stops on Linux with exit 2 and `unsupported platform: Linux
<arch>` and, on the next line, `watane installs on macOS 14.0 or later, on
Apple silicon.` (the same second line for every refusal of step 4's platform
check, INST-S-20). The design leaves room: a target in
4.1, a platform case in step 4, a second runner in 7.1. Stage 6 of the
build plan is the CLI-only Linux archive (`watane`, `watane-dev`,
`watane-node`, `watane-fetch` from S425, the three release tools from S444, vendor), with no app, on
`ubuntu-latest`;
Q14.

## 10. Security

| Property | Enforced by | Test |
|---|---|---|
| Nothing is written before the download is verified against the checksums of the same release | steps 7 to 10 of 3.4 | INST-S-8, 9 |
| A failed or interrupted install leaves nothing, and a failed upgrade leaves the old version | the temporary folder and trap (3.8), the replace and undo (3.6) | INST-S-8, 11, 14 |
| No root, no `sudo`, no password | step 2 refuses root; every path is under `$HOME`, links followed (3.4.1; INST-F-5, 24) | INST-S-21, 31; the test runs as a normal user and asserts no write outside `$HOME` |
| The toolchain is installed only after a typed yes (no flag says yes) | 3.7 | INST-S-2 to 5 |
| An install never overwrites a file that watane did not install | 3.4.2 | INST-S-30 |
| An install writes only inside the home, links followed | 3.4.1 | INST-S-31 |
| No account, no telemetry, no update check, no background process | the script has no other URL than 3.2 lists and starts nothing that outlives it | INST-S-1 (the fake server's request log holds exactly `SHA256SUMS` and the archive); `ps` after the run |
| The home is never deleted without a typed `delete`, and never when it is `/`, `$HOME` or a folder above it | 8.4 | INST-S-15 to 17, 28 |
| The version cannot steer the download to another path or repository | the version check of 3.2 | INST-S-26 |
| An uninstall or upgrade removes only what watane installs, whatever the receipt says | the rule of 8.5 | INST-S-27 |
| No code of the build holds a token that can write to the repository; a release restores no cache; a hand run publishes nothing; a tag off `main` publishes nothing | four jobs, `persist-credentials: false`, no cache, no dispatch input; pull requests run only read-only package and gate jobs, while the tag publisher never runs attitudes code; the ancestor check against `refs/remotes/origin/main` (7.1, 7.2) for mistakes, and Q16's tag ruleset and `release` reviewer against a person who may push a tag | INST-S-29; Q16 is a setting, not testable here |
| Not protected: a deliberate edit of `release.yml` that keeps the rule's text or hides text from a line check (YAML escapes) | INST-S-29 is a line check; Q16 reviews the workflow and controls tags and release approval | Q16; review of the workflow change |
| The programs run only what is in the person's own folders | the archive's tree (4.2) | package test; 12.4 `otool` |

**Trust in the download.** TLS to `github.com` (certificate checked by
macOS's curl against the system roots, `--proto '=https' --tlsv1.2`; a
redirect to `objects.githubusercontent.com` stays on https) delivers the
three files of one release; the SHA-256 in `SHA256SUMS` of the same
release ties the archive to the checksums file (5). The person trusts
GitHub, the owner of the repository and that release's workflow. This adds
no boundary of the running system: it is a boundary of the act of
installing, and `spec/TECHNICAL.md` 6 names it in one row and one
not-protected line. Rustup, if the person says yes, is rustup's own trust
(TLS to `sh.rustup.rs`); `install` adds none.

**Not protected:**
- the pinned attitudes SHA is not checked to be on attitudes `main`, and attitudes' own dependencies resolve when the PR gate runs; this limits reproducibility of the PR gate only and does not affect the tag publisher (7.2);
- a compromised repository, maintainer account or release workflow: it
  replaces the archive and the checksums together (5);
- the script itself, which is not covered by a checksum when it is piped
  (a person who wants to read it first runs `curl -fsSLO <url>`, reads it,
  then `sh install.sh`; the README says so);
- a misused certificate authority, or a compromised Mac;
- the executable code of the programs: they are built by the workflow from
  the repository and are not reproducible builds; nobody has audited the
  archive against the source;
- another program of the same user, which can replace the installed files
  afterwards: the same-user limit of `spec/TECHNICAL.md` 6;
- a program of the same user that swaps a link into an install folder
  while a run is under way: the folders are resolved at step 4 and again
  just before the swap (3.6 step 3), and step 5 checks rule 4 again, but
  a link made in the instant between a check and the `mv` or `rm -rf`
  that follows it is followed (the stock tools have no "no-follow" rename
  or removal); same limit;
- the rustup installer, when the person says yes (it is code from the
  network; the question names its origin).
- a program input of `package.sh` that is a symbolic link: it is followed and its target packed
  as a regular file (the archive still holds no link member, IN-34); this needs a same-user
  change to the builder's own inputs, outside the install boundary (S444 r1, accepted).

## 11. Build plan

S50b is stages 1 to 3, S50c stages 4 and 5; stages 6 and 7 are later. Sizes: S is under
a day for an agent, M is a day.

| Stage | Build | Touches (folders) | Needs | Done when |
|---|---|---|---|---|
| 1 Script | `install.sh` (3), the crate `watane-install` with `tests/it/script.rs`, `tests/support/`, `tests/fakes/`; add `install` to the root `Cargo.toml` members and run `cargo hakari generate` | `install/`, root `Cargo.toml`, `workspace-hack/` (generated) | none | INST-S-1 to INST-S-22, INST-S-26 to 28, 30 and 31 pass in `cargo test`; the swap of 3.6 is built whole. Size M |
| 2 Versions | `watane-node --version`; `--version` of each of the four programs (`watane`, `watane-dev`, `watane-node`, `watane-fetch`) in the applicable 4.2 layout prints `<name> <version>` and exits 0 (a test each); the three release tools of S444 are not held to it | `node/` (bin and its `program.rs` test), `host/` and `dev/` only if a test finds a difference | none | `watane-node --version` prints `watane-node 0.1.0`. Size S |
| 3 Packer | `package.sh` (4), `tests/it/package.rs` | `install/` | stage 1 (the script copy) | the tree of 4.2 is made from fake programs; refused when a part is missing; INST-S-32 to 35 pass in `cargo test`. Size S |
| 4 Workflow | `.github/workflows/release.yml` (7); the bundle step (7.3); README line with the one-liner; a dry run on `macos-15` | `.github/`, `install/`, `README.md`; `app/` only if the bundle needs a field of `tauri.conf.json` or `Info.plist` | stages 1 to 3 | INST-S-29 passes in `cargo test`; a `workflow_dispatch` dry run uploads an archive that stage 5's test installs. Size M |
| 5 Clean Mac | `tests/clean_mac.sh` and `tests/vm_mac.sh` (12.3, 12.4); the Tart VM (the human approves the tool and image); the first real release `v0.1.0` cut by the human | `install/`; the human | stage 4 | INST-S-1, 23, 24, 25 pass in the VM against the real release. Size M, local |
| 6 App notice | the app shows the one-liner and the Gatekeeper text where `app` shows its first start (optional) | `app/` | stage 5 | not required for S50b |
| 7 Linux | the CLI-only archive (9) | `install/`, `.github/`, `dev/` if a path differs | S50b | a Linux clean-machine run; not scheduled |

Stages 1 and 2 are independent; 3 waits for 1; 4 for 1 to 3; 5 for 4.
S50b (the script and its archive) is stages 1 to 3; S50c ("a person
installs watane on a clean Mac") is stages 4 and 5; the human is needed
for stage 5 only.

## 12. Test plan

### 12.1 In `cargo test` (stage 1 and 3)

**Levels** (factory/README.md, "Test pyramid" and "Time and value"). The cost of a test here is
process starts, not CPU: one run of `install.sh` is about 40 of them (about 55 ms each on a Mac), so
the default run starts at most 2,500 processes and the `--include-ignored` run at most 11,000
(measured with `strace -f -e trace=execve` on the test binary, summed over every module). Each rule is
proven at the lowest level that shows it:

- **Shell unit** (`tests/it/unit.rs`, support `Fx::units` in `support/unit.rs`): one `/bin/sh`
  sources a copy of `install.sh` whose last line `main "$@"` is removed (the support asserts that
  the script ends with that line, as `baked_script` asserts `@RELEASE@`; the script itself has no
  test-only branch), runs an optional prelude (`check_home; set_entries`) under `set -eu`, the
  options the script sets, and then the cases of one rule, each `(name, shell text)` in its own
  subshell that sets `set -eu` again, so that `die`'s `exit`, or a command that `set -e` ends,
  ends only the case and shows as its status, and no variable leaks into the next. The unit level
  therefore fails where the real run exits early; a call that the script makes in an `if` or
  `||` (where `set -e` is off) is made so in the case, and a case that needs `set +e` says so in
  its own text. Stdout, stderr and the exit status of each case are told apart by
  marker lines (`@@BEGIN <name>`, `@@END <status>`) that the generated program prints to both
  streams, and come back as `Unit { out, err, code }`. The environment is the cleared one of a run
  (`HOME`, the fakes first on `PATH`, `FAKE_STATE`, `ROOT` for the folder of the world), the shell
  starts in a new session as a run does (no `/dev/tty`), and a case may replace a tool by a shell
  function (`mv() { ...; }`) to make one call fail. A case that needs files makes them in a home of
  its own (`<root>/<name>`, set with `HOME=$ROOT/<name>`), or uses `Fx::installed_home`. The rules
  at this level are the version check (INST-S-26), `allowed` and `receipt_allowed` (8.5,
  INST-S-27), `read_journal` (3.6.1, INST-S-35), `check_folders`, `resolve_dir`, `in_home` and
  `below_home` (3.4.1, INST-S-31), `home_deletable` (8.4 step 5, INST-S-28), `verify_archive`
  (INST-S-8, 9), `extract_archive` (3.4 step 9), `check_foreign` (3.4.2, INST-S-30), `take_lock` and
  `check_no_live_install` (3.6.2), `recover` (3.6 step 0), `check_platform` and `check_tools`
  (INST-S-20), `read_answer` (3.7), `detect_toolchain`, `toolchain_step` without a terminal, `print_commands` and
  `final_output` (3.7, 3.9, INST-S-4 to 7, 19, 22, 34), `do_status` and the quoting helpers. The step
  2 of `main` (root, INST-S-21) is not a function: it stays a whole run.
- **Whole run** (`script.rs` and the files of regressions): one run of the script per *behaviour that
  only a whole run shows* (the order of its steps, an exit code and its stderr, what is left on disk
  after an interrupt), with several assertions on that run, and `Fx::installed()` instead of an
  install as the start of a test that needs an installed home. `installed()` copies the home of one
  real install, with the paths in the receipt rewritten for the copy, so that the start costs no process. That
  home, and the fake archives of the releases a test serves, are made once and kept between runs in
  `install-cache-<hash>` under `CARGO_TARGET_TMPDIR` (the hash covers `install.sh`, `support/mod.rs` and
  the folder of the fakes, so a stale one is never read), so that a run of one module does not make them
  again. A test run prunes cache generations at least seven days old when no test binary holds
  them open.
- **Slow** (`#[ignore = "slow: ..."]`): the runs that need many whole installs (a signal or a fault at
  each step of a swap, a kill and the recovery runs after it), the questions on a pseudo-terminal, and
  the failing steps of the two-machine driver. Every reason names what no cheaper test proves, and the
  test's `///` line names the rule it proves.

The fakes `cp`, `mv`, `rm` and `chmod` are shells that run the real tool, so each call costs two
process starts: they sit in a folder per tool (`faults-<tool>`) and are on a test's `PATH` only after
the test wrote that tool's fault file with `state_write` (`cp_fault`, `mv_fault`, `rm_fault`,
`chmod_wait`); `unfault` removes the file and the folder from the `PATH`. A test that makes its own
fake puts it in its own folder, first on the `PATH`.

The gate that lets at most four runs of the script live at once is a `Gate`; a test of the launcher
or of a helper that starts no run (`waits.rs`, the deadline tests of the two-machine drivers)
neither waits on it nor holds it (`spawn_free`, or a `Gate` of its own), and the deadline tests of
`clean_mac.rs` use `WATANE_VM_TEST_SCALE=1200` (every per-step bound is its 1 s floor, the whole script's is 3600 s / 1200 = 3 s) and wait
for their six modes at the same time, with the production limits asserted from the source. The guest
bridge of `vm_two_machines.sh` (`clean_mac::ac3_guest_bridge_...`) runs under `bash --posix` off
macOS, because the guest's `/bin/sh` is bash 3.2, where a background `{ cat; } <&0 &` keeps the stdin
it names, and dash gives every background command `/dev/null`; the lock test of S50c plants the
`pid` file in the lock to make its write fail (a folder without write permission fails nothing for
root).

INST-S-37 tests the old-only `vendor` removal with a prebuilt committed
swap and step 5 cleanup: the new receipt omits `vendor`, the old one keeps
it. The current archive contract (4.2) still requires `vendor`; this test
does not introduce an optional archive entry.

Tests run on Linux and macOS; signing is skipped when `codesign` is absent.

`clean_mac::ac1_ac2_fresh_home_real_release` (macOS, `#[ignore]`) packages the
release that the builds of 7.2 left in `target/release`. When anything that
`package.sh` needs from there is missing, with the checks `package.sh` makes
(`watane`, `watane-dev`, `watane-node`, `watane-fetch` and, from S444, the three release tools as executable files;
`bundle/macos/watane.app` as a folder with `Contents/Info.plist`), it prints
on stderr `skipped: no release build at <path>; run cargo build --release -p
watane-host -p watane-dev -p watane-node -p watane-dist` (for a program) or `skipped: no
release build at <path>; run cargo tauri build (install/TECHNICAL.md 7.3)`
(for the app), and returns, so `factory/check.sh` passes in a fresh
worktree; the check is the helper `missing_release_build`, tested on every
OS. The real run is the product owner's, on a Mac. (S55 left it failing in
that case.)

Test support uses one 600-second deadline for marker, state and request waits,
and a process-wide gate limits live plain, pseudo-terminal and package runs
to four per test binary. Deadlines start after admission. Stale-journal
fixtures use pid `99999999`, above Linux's maximum pid limit (4194304)
and macOS's pid range, so a live kernel thread cannot claim the journal.

`tests/it/s50c.rs` uses the same support for INST-S-37 to 39 and lock/status
regressions. `tests/it/script.rs` runs `sh install/install.sh` as a child with:
- a cleared environment (`env_clear`, so no `CARGO_HOME`, `RUSTUP_HOME` or
  `WATANE_*` of the developer leaks in), then `HOME` an empty temporary
  folder and `TMPDIR` another;
- `PATH` = `<test fakes>:<shared fakes>:<symlink dir>`: the test's own folder
  (empty unless the scenario adds `rustup` and `rustc`, or another fake), then the
  `faults-<tool>` folders of the tools whose fault file the test wrote, then the
  fakes of `tests/fakes/` written once per test binary under `CARGO_TARGET_TMPDIR`
  (they hold no state: every answer comes from files of the test in
  `$FAKE_STATE`) with `#!/bin/dash` where there is one, since macOS's `/bin/sh`
  starts bash in a second process and each process start is slow there
  (`install.sh` itself always runs under `/bin/sh`); the symlink dir holds links to
  only the real tools of 3.3 that the test needs (and `gzip`, which GNU tar runs and macOS's tar does not), so a tool that 3.3 does
  not list cannot be used by accident (a test that the script ran a
  tool outside 3.3 fails with `command not found`);
- fake tools in `tests/fakes/`: `uname`, `sw_vers`, `sysctl` (platform);
  `id` (root); `xattr` (records its arguments in a log); `rustup` and
  `rustc` (state of the toolchain from files of the test); `mv` (fails, or
  sleeps until killed, when an argument matches a shell glob that the file `mv_fault` of the test names, mode on line 1 and glob on line 2; the real `mv` is reached through `$FAKE_REAL`, a folder that is not on `PATH`; the globs are `*watane.app.new.*` for INST-S-14 and 33, `*receipt.new.*` for INST-S-32 and 33, so that the undo's `mv <path>.old.<pid>` is not hit);
  `mv` also has mode `wait`: it writes `mv_sleeping`, waits until `mv_fault`
  is removed, then performs the move (INST-S-38 releases the first run);
  `cp` (mode `half` and a glob in `cp_fault`: writes the first 32 bytes of
  the receipt backup, then fails; otherwise the real copy, INST-S-39);
  `rm` (same, from the file `rm_fault`; INST-S-33 names `*.old.*`);
  `xcode-select` (`-p` fails or prints a path, and records any other call:
  INST-S-34);
  `curl` is the real one;
- `WATANE_RELEASE_BASE=http://127.0.0.1:<port>/release` served by a
  `tiny_http` thread of the test that logs each request path (the oracle of
  "no request" and "exactly these two"), or `file://` for the tests that
  need no log; the fake release holds a `SHA256SUMS` made by the test (with
  `shasum -a 256` or `sha256sum`; the crate adds no hash dependency) and a fake
  archive: `tar -czf` of a tree with the layout of 4.2 whose programs are
  small shell scripts that print `<name> <version>` for `--version`;
- Fake `xattr` records arguments as usual; `xattr_fault` containing `sleep`
  makes it write `xattr_sleeping` and sleep until signalled. This pauses
  the real install after the receipt commit and before commit cleanup.
- The test launcher supplies its own pid as `FAKE_INSTALL_PID` to fake `rm`:
  its `term` mode signals both the undo subshell and the installer without
  relying on `ps`, which the agent sandbox blocks. This variable belongs
  only to the test tools; `install.sh` does not read it.
- **no terminal**: each test that expects none starts the script as
  `perl -MPOSIX -e 'POSIX::setsid(); exec @ARGV' sh install.sh ...` (`perl`
  is on stock macOS and on the Linux runners; it is a tool of the test, not
  of the script), so that there is no controlling terminal even when
  `cargo test` runs in a terminal and `/dev/tty` cannot be opened; the
  same `perl` sets `HUP`, `INT`, `QUIT`, `TERM` and `PIPE` to their defaults
  before the `exec`, since a `cargo test` started in the background inherits
  an ignored `INT` that `sh` could not trap; a run that has not ended within
  the deadline has its process group killed;
- **every question** (the offer, INST-S-2, 3, 5 (a), 7; the uninstall, INST-S-15,
  16, 28) is answered on a real pseudo-terminal by `support/pty.rs`: it starts the script under
  `script(1)` (macOS: `script -q /dev/null sh install.sh <flags>`;
  util-linux: `script -qec "sh install.sh <flags>" /dev/null`), reads
  its output until the line that ends the question (`[y/N] ` or `keep it: `) appears, then writes the answer and a newline to `script`'s
  stdin. On Linux it closes that stdin after the last answer, before waiting
  for `script` to exit: util-linux `script` can wait for input EOF after its
  command exits. On macOS it keeps stdin open until `script` exits: macOS
  `script` can forward EOF before the installer reads the queued answer from
  `/dev/tty`, losing even a typed `yes` or `delete`. The delayed-reader regression
  `waits.rs::ac1_pty_preserves_the_last_answer_until_consumed` proves the final
  answer reaches the tty reader before shutdown. It needs no `expect`.
  These tests are `#[ignore = "slow: needs a
  pseudo-terminal from script(1)"]`, so the gate runs them with the other
  slow tests of the files a task touched. A limit (#96): this reason, like the
  shared ones of the signal (3.8) and fault (3.9) tests, names the class that no
  cheaper test can reach; the test's name says what that one alone shows. If `script(1)` does not forward a
  piped stdin on macOS, the fallback is `openpty` in this test-only module
  (the crate then allows `unsafe` in `support/pty.rs` alone). The clean-Mac
  run (12.3 step 5) types the answer the same way, so the real macOS
  `script` covers the path as well;
- `WATANE_RUSTUP_URL=file://<fake installer script>` that writes
  `$HOME/.cargo/bin/rustup` (a fake that reports state `ok` afterwards) and
  records its arguments.

Also:
- the script under test is a copy of `install/install.sh` with `@RELEASE@`
  replaced by `0.1.0`, as `package.sh` does; the checkout copy itself refuses
  to run (3.1);
- each test puts on `PATH` only the fakes its scenario has: `rustup` and
  `rustc` are absent unless the scenario says they are there (INST-S-6, 7),
  since the detection of 3.7 takes any `rustup` that `command -v` finds;
- `PATH` of the child holds no `perl` or `script`, so the test starts them by
  absolute path (`/usr/bin/perl`, `/usr/bin/script`): `Command` searches the
  child's `PATH`;
- on a pseudo-terminal stdout and stderr arrive merged, each line ends in
  `\r\n`, and the typed answer is echoed after the question; the oracles of
  those scenarios match lines after removing `\r`, and an oracle that names
  stderr is checked in the no-terminal scenarios only;
- INST-S-5 (a) has no question to wait for: the test types `y` and Enter
  when the line `checked: sha256 ...` appears.

The tests run as a normal user and compare a listing of `$HOME` before and
after (INST-S-1, 2, 8, 20). They run on Linux and macOS, since the
platform is faked. `tests/it/package.rs` runs `package.sh` over fake
programs and a fake vendor folder and lists the tree against 4.2; the
`codesign` and `otool` steps are skipped when the tool is absent
(`#[cfg(target_os = "macos")]` for the signature check).

No test of this crate reaches the internet or the real GitHub.

### 12.2 What only a clean Mac can show

INST-S-23 to INST-S-25, and: a real `curl` over real TLS from the real
release; the real `shasum`, `tar` and `xattr` of macOS; ad-hoc signed
programs actually executing on Apple silicon; the app launching; and
`watane-dev new`, `doctor` and `test` with a real rustup, a real
`wasm32-wasip2` target and the vendored crates. These need a Mac, a
network and a published release.

### 12.3 Where a clean Mac comes from (S50c's test)

The clean Mac is a **macOS virtual machine on the human's Mac** (the human,
2026-11-18; S55 reuses it as its second machine). Not a second macOS user:
a second user shares the machine's command line tools, `/Applications` and
Homebrew, so it cannot show J7 on a Mac without the tools (Q10).

| Option | Is | Shows |
|---|---|---|
| **A Tart VM** (used) | `tart` (`openai/tart`, Homebrew `openai/tools/tart`) and the image `ghcr.io/cirruslabs/macos-golden-gate-vanilla` (macOS with auto-login of the user `admin`, ssh on, no command line tools, no Homebrew, no Rust); about 30 GB once | a fresh macOS per run (`tart clone` is an APFS clone, seconds), a real quarantine and Gatekeeper, a GUI session of the auto-login user for the app, a Mac with no command line tools |
| A GitHub `macos-15` runner | a clean VM per run with rustup, Homebrew and Xcode preinstalled, so **not clean** until those are hidden (12.4) | the smoke of 7.2 step 7 only; no GUI session |

Two images, made once by `tests/vm_mac.sh --prepare` (which reuses a
`watane-clean` that already exists) from the vanilla
image and never run for a test themselves:
- `watane-clean`: the vanilla image as it is (no command line tools), for
  INST-S-1, 3, 23, 25 and the `xcode-select --install` line (INST-S-34 on
  a real Mac);
- `watane-clean-clt`: the same with the command line tools installed in
  the guest by `softwareupdate --install` (the label that `softwareupdate
  --list` prints for them, after `touch
  /tmp/.com.apple.dt.CommandLineTools.installondemand.in-progress`), and
  nothing else, for INST-S-2 and 24, which build a mod and so need `cc`.

`tests/vm_mac.sh [--prepare] [--from <dir>]` runs on the human's Mac (the
host) and drives Tart; `clean_mac.sh` runs inside the guest and knows
nothing of Tart. For each of the two images, `vm_mac.sh`:
1. `tart clone <image> watane-run-<pid>`, then `tart run --no-graphics
   watane-run-<pid>` in the background (the guest still logs `admin` in to
   its GUI session);
2. waits for `tart ip watane-run-<pid>` and for ssh as `admin` (password
   `admin`, through `SSH_ASKPASS`, no key setup and no `sshpass`), with a
   deadline of 600 s;
3. copies `clean_mac.sh` (and, with `--from`, the release folder) into the
   guest with `scp`, and runs `sh clean_mac.sh --part <clean|clt>` there
   over `ssh -tt` (a terminal, so the run has a `/dev/tty`; the answers are
   still typed by `clean_mac.sh` itself);
   in the guest, INST-S-1's "no file written outside `~/.local`,
   `~/Applications`" is checked as the guest rule below, since a live macOS
   session writes its own files during the run (`~/Library/Assistant/...`,
   `~/Pictures/Photos Library.photoslibrary/...`,
   `~/Music/Music/Music Library.musiclibrary/...` in S50c's runs);
   `cargo test`'s INST-S-1 proves the whole rule in a hermetic home;
4. prints the guest's output, then `tart stop` and `tart delete` the run's
   VM on every exit (a trap), so nothing of a run survives it.
It prints `VM PASS` when both parts printed `CLEAN-MAC PASS`, else the
first failure. The VM is the guest's whole world: the host's folders are
not shared into it (no `--dir`), so no checkout, `target` or `~/.cargo` of
the host can be seen from it.

`tests/vm_lib.sh`, sourced by each driver from its own script folder, holds
the shared askpass setup, `remote`, `copy`, `boot <image>`, `stop_run`,
`delete_run` and the cleanup trap. It is sourced, never run on its own.
The caller supplies its diagnostic name and command checker.

The IP command is `tart ip <name> --wait 600`; its wait and the SSH
readiness attempts share one 600-second deadline. `SSH_ASKPASS_REQUIRE=force`
and an executable temporary `SSH_ASKPASS` supply `admin`, even when the
host has a terminal. SSH/scp disable public-key authentication and use
no persistent known-hosts file for these disposable guests. The run trap
stops and deletes only `watane-run-<pid>` and removes the temporary askpass
file on success, failure or HUP/INT/TERM. On HUP, INT or TERM it prints
`vm_mac.sh: interrupted` before cleanup and exits 1. Preparation leaves the
two named templates, then runs both test parts; the CLT template is cloned from a
stopped preparation VM, so neither template is booted by a test.
Only CLT image preparation uses passwordless `sudo` inside the disposable
guest for Apple's `softwareupdate`; neither the installer nor the guest
test uses root. Without Tart the host script exits 2 before creating any
file, with `vm_mac.sh: tart is not installed (see install/TECHNICAL.md 12.3)`.

CLI flags and the `admin` credentials were checked with `gh api` against
`openai/tart` at `a8d03d4a1ae34705e153a376437cee3b4f6c4f63`:
`docs/quick-start.md` and `Sources/tart/Commands/{Clone,Run,IP,Stop,Delete}.swift`.
The quick-start lists Tahoe, Sequoia and Sonoma images; the
golden-gate image is a public ghcr package as well (checked 2026-11-19).

`tests/clean_mac.sh [--from <dir>] [--fresh-home | --part clean | --part clt]` does the whole run
with no person at the keyboard; each answer is typed on a pseudo-terminal by the same `script(1)` method as 12.1:
1. `--fresh-home` (the runner): `H=$(cd "$(mktemp -d)" && pwd -P)` (the
   physical path: `doctor --json` reports canonical paths, `/private/var`); otherwise `H=$HOME` of
   the guest's user. `cd $H`.
2. Run every later command under `env -i HOME="$H" PATH=/usr/bin:/bin:/usr/sbin:/sbin
   TERM=dumb`.
3. The assertions of 12.4, then the install: `curl -fsSL <url> | sh`
   (or `sh <from>/install.sh` with `WATANE_RELEASE_BASE=file://<from>`).
4. `--part clean` (no command line tools): INST-S-1 and the
   `xcode-select --install` line, INST-S-23, then INST-S-3 and 25 from a
   fresh home, then INST-S-15 and 16 (uninstall, answered on a
   pseudo-terminal, 12.1).
5. `--part clt` (the tools installed): INST-S-2 (answer `y`), then
   INST-S-24.
6. Print `CLEAN-MAC PASS` or the first failed assertion with its command.

Without a mode flag it runs `--part clean`; the mode flags are mutually
exclusive. A relative `--from` path is resolved from the caller's working
folder before entering the test home. Before each install, a path listing of the home records the
guest's existing folders (including Desktop and Library). The guest rule:
a newly created path fails the run when it is directly in the home (a new
`.zshrc`, `.profile`, any new top-level name) other than `.local`,
`Applications`, and `.cargo` and `.rustup` for the CLT part's typed yes, or
when any component of it holds `watane` outside `.local`, `Applications`
and the home's own `.watane` (made by opening the app); a new path deeper in a folder that already
existed and without `watane` is macOS's own and is skipped (step 3 of
`vm_mac.sh` above).

The `--fresh-home` comparison keeps the stricter existing rule: every new path
outside `.local` and `Applications` fails, except non-watane paths under `Library`.

With `--fresh-home` (the runner's smoke, 7.2 step 7) only steps 1 to 3 run,
then INST-S-1 with no terminal, the three `--version` lines and the `otool`
assertion of 12.4; no answer is typed, no toolchain is installed and no app
is opened. It also runs `doctor --json` to assert the installed sibling
paths, `env.toolchain` and absence of a toolchain (12.4, INST-S-25).
The smoke's temporary home is removed on exit. No-terminal installs run
in a new session with stock Perl's `POSIX::setsid`, as 12.1 does; a caller's
terminal cannot accidentally answer the toolchain offer.
Without it, "a fresh home" means: `rm -rf` exactly `$H/.local`,
`$H/Applications/watane.app`, `$H/.cargo`, `$H/.rustup`, `$H/.watane` and
`$H/Library/Caches/watane-dev`, never `$H` itself, then the assertions of 12.4
again. INST-S-23 needs a GUI session of the user that runs it: in the
guest that is the auto-login session of `admin`, and `open` over ssh as
the same user reaches it. No one is at the keyboard.

The clean part tests both `n` and Enter, each from the asserted clean
home. After the keep-home uninstall it reinstalls before testing `delete`:
an uninstall without a receipt correctly exits 7. The CLT part adds only
`$H/.local/bin` to the stock PATH for INST-S-24; it never adds `.cargo/bin`.
All other commands inherit the cleared environment of step 2, except the
local installer invocation's explicit `WATANE_RELEASE_BASE` override.
The PTY helper uses stock Perl `IPC::Open3`/`IO::Select` to observe the
prompt, type one answer through `script -q /dev/null`, and keep stdin open
until the command exits. Its 1800-second deadline reports a failed command.
These test processes are foreground work and end before the test exits;
they install no service or background updater (the install vision boundary).

The script reads JSON (`doctor --json`) and plists with `plutil -extract
<key path> raw -o - <file>` (stock macOS, reads JSON too), so it needs no
`jq` or `python3`. "The app's executable" is
`Contents/MacOS/<CFBundleExecutable of Contents/Info.plist>`.

### 12.4 What proves "no cargo, no target, no checkout"

An assertion, not trust. Before the install, in the environment of 12.3
step 2, the script `tests/clean_mac.sh` runs and fails the test on the
first that does not hold:

```sh
# no cargo, no rustc, no rustup, no target: anywhere the programs look
for t in cargo rustc rustup; do ! command -v "$t" >/dev/null || fail "$t on PATH"; done
for d in "$H/.cargo" "$H/.rustup" "$H/Library/Caches/watane-dev" "$H/.watane" "$H/.local/bin/watane"; do
  [ ! -e "$d" ] || fail "$d exists"; done
[ -z "$(ls -d "$H"/.rustup/toolchains/*/lib/rustlib/wasm32-wasip2 2>/dev/null)" ] || fail "target exists"
# no checkout: nothing above the working folder is a watane checkout or any git work tree
# (`-e`, not `-d`: a git worktree's `.git` is a file)
d=$H; while [ "$d" != / ]; do
  [ ! -e "$d/Cargo.toml" ] && [ ! -e "$d/.git" ] || fail "checkout at $d"; d=$(dirname "$d"); done
# no variable that points at one
! env | grep -E '^(CARGO[A-Z_]*|RUSTUP[A-Z_]*|WATANE_[A-Z_]*)=' || fail "variable set"
```

After the install, before the answer `y`: the same loop finds no `cargo`;
after `y`, `$H/.cargo/bin/cargo` exists and `$H/.rustup` holds the target.
After the install, for each executable of 4.2 and the app's executable, the dynamic-library load commands name only paths that start
with `/usr/lib/` or `/System/`. With CLT present, `otool -L` checks this;
without CLT, `/usr/bin/otool` is only a developer-tools shim, so stock Perl
reads the thin arm64 Mach-O header and `LC_LOAD_DYLIB`, weak, re-export,
lazy and upward load commands directly, rejecting malformed headers,
command bounds or names. The path assertion is identical in both cases
(no `/opt/homebrew`, no `/usr/local`, no path under a checkout or `$H`'s `target`): the binaries do not lean on anything of the build
machine. `watane-dev doctor --json` is run with none of `WATANE_BIN`,
`WATANE_DEV_VENDOR`, `WATANE_DEV_TOOLCHAIN` set, and must report
`watane` at `$H/.local/bin/watane` and the allowlist at
`$H/.local/share/watane-dev/vendor`, which shows that the programs found
what they need beside themselves.

### 12.5 Which test runs where

| Test | Where |
|---|---|
| INST-S-1 to INST-S-22, INST-S-26 to 35; the package test | `cargo test` of `watane-install`, anywhere (Linux, macOS, cloud): the rules a function decides at the shell unit level (`unit.rs`), the behaviours of a whole run in `script.rs` and the regression files |
| the slow set: signal and fault sweeps over whole runs, the pseudo-terminal questions, the failing steps of the two-machine driver | `cargo test -p watane-install -- --include-ignored`, anywhere; at most 11,000 process starts (12.1) |
| the workflow's dry run and its smoke (12.3 `--fresh-home`, INST-S-1 and the 12.4 assertions) | GitHub `macos-15`, by `workflow_dispatch` |
| J3 between two machines (S55, 12.6) | this Mac and a fresh Tart clone, `sh tests/vm_two_machines.sh [--from <release-dir>]` |
| INST-S-23 to INST-S-25 and the full 12.4 | the clean Mac (the Tart VM of 12.3, `tests/vm_mac.sh`), against a real release |

`factory/check.sh` runs the first row for a task of `install`. The rows
that need a Mac are `#[ignore = "slow: ..."]` or a shell test and are run
by the human or the local foreman, as the `real_github` tests are.

### 12.6 Two machines (S55)

`sh tests/vm_two_machines.sh [--from <release-dir>]` runs J3 with Alice on
this Mac and Bob in a fresh clone of `watane-clean`. It uses the shared
helpers of 12.3, runs `tart run --no-graphics`, and never passes `--dir`.
Every byte sent to Bob crosses the VM network, including the release and
the debug app sent by scp; there is no host filesystem share.

In order, the host driver:
1. Builds `cargo build -p watane-app --features driver` and
   `cargo test -p watane-app --features driver --test it --no-run`.
2. Boots `watane-run-<pid>` from `watane-clean`, with the shared 600 s IP
   and SSH deadline. In the guest, `mount` must list none of `virtiofs`,
   `smbfs`, `nfs`, `afpfs` or `webdav`, and `/Volumes/My Shared Files` must
   not exist. A failed assertion stops the run before installation.
3. Installs by the one-liner of 3.1 over `ssh -T`, without a terminal, so
   no toolchain is offered. With `--from`, copies that release folder to
   `/Users/admin/watane-release` and runs its `install.sh` with
   `WATANE_RELEASE_BASE=file:///Users/admin/watane-release` (3.2).
   `~/.local/bin/watane --version` must then answer.
4. Wraps `target/debug/watane-app` in `Bob.app`: `Contents/MacOS/watane-app`
   and `Contents/Info.plist` with `CFBundleExecutable=watane-app`,
   `CFBundleIdentifier=org.watane.bob-driver`, `CFBundlePackageType=APPL`.
   At run time it takes `NSAppTransportSecurity` from `app/Info.plist` with
   `plutil -extract NSAppTransportSecurity json -o -`, then inserts the value
   with `plutil -insert NSAppTransportSecurity -json`. The bundle gets ATS;
   the bare test binary does not. This copies the release exception for
   `http://<local>.localhost:<port>/` so Bob's mod pages can load (app 12),
   without a second copy of the policy that could drift.
   Copies the bundle and `bob.sh <home_name>` to the guest. The bridge
   makes input/output FIFOs in a fresh temporary folder and launches
   `open -n -W -i <in> -o <out> --stderr <log> --env
   WATANE_DRIVER_SCREEN=hidden Bob.app --args --home "$HOME/<home_name>"
   --port 0` in the guest's logged-in GUI session. It copies stdout from
   the output FIFO and stdin to the input FIFO; at EOF it sends `quit`.
   It prints the app's stderr log on exit and removes the guest temp folder.
5. Creates an empty temporary Alice home and starts
   `/usr/bin/python3 -m http.server 0 --bind <host ip> --directory
   <alice home>/dist/site`. The bind address is the VM bridge address,
   read as the guest's default gateway with `route -n get default`.
   `PYTHONUNBUFFERED=1` lets the host read the selected port from the log.
   Stock Apple-signed Python can listen through the host firewall
   (probed 2026-11-19); the site directory is populated by Alice's test.
6. Runs `cargo test -p watane-app --features driver --test it
   two_machines:: -- --ignored` with the three variables below. It prints
   the test output and requires `two_machines::ac1_j3_two_machines` to
   pass, then prints `TWO-MACHINES PASS`; otherwise it names the first
   failing command. A zero-test Cargo success is not a journey pass.

| Variable (s55-1 interface) | Value |
|---|---|
| `WATANE_VM_BOB` | A shell command that starts `ssh -T` with the authentication and host-key options of `remote`, running `sh bob.sh <home_name>`; the test appends `.watane` or `bob-tamper`. Its stdin/stdout carry driver JSON lines (app 10). A local wrapper records each SSH PID for cleanup. |
| `WATANE_VM_ALICE_HOME` | An existing empty folder on this Mac, the temporary Alice home. |
| `WATANE_VM_SITE_BASE` | `http://<host ip>:<port>/`, serving `$WATANE_VM_ALICE_HOME/dist/site` to Bob. |

On HUP, INT or TERM, the driver prints `vm_two_machines.sh: interrupted`
before cleanup and exits 1. On success, failure or HUP/INT/TERM, the trap
kills the web host, the journey command and any recorded SSH bridge, stops and deletes only the
run's VM, and removes the host temporary folder, including Alice's home.
Cleanup runs with `set +e`; a vanished or empty bridge PID file is skipped.
Failures while reading a PID or stopping a process cannot skip `tart stop`,
`tart delete` or `rm -rf "$work"`. `vm_two_machines.sh` also bounds cleanup's
Tart commands.

`vm_two_machines.sh` opts into these bounds by setting `vm_step_limit=300`
and `vm_whole_limit=3600` before sourcing `vm_lib.sh`. `vm_mac.sh` sets
neither: its clean-Mac preparation and guest parts retain only the existing
600 s boot deadline (12.3), with no per-call or whole-script limit.

Every `remote`, `copy` and `remote_plain` call in `vm_two_machines.sh` has a
300 s hard deadline;
the one-liner install (also with `--from`) has 900 s. Each Bob driver SSH
bridge also has 300 s. The journey's `cargo test` has 1200 s. The whole
script has 3600 s, checked before each step; each command is capped by the
remaining whole-script time, including builds before `tart clone`.
The IP/SSH boot deadline remains 600 s and the HTTP listener has 30 s.
Deadlines use Perl `alarm`, report the step and `timed out after N s`, and
stop the command's process group. Cleanup still runs after a timeout.
Only the test helpers read `WATANE_VM_TEST_SCALE` (default 1): a positive
integer divisor of every bound, rounded down with a minimum of one second,
so offline fixtures can prove hung commands terminate without a long wait.
It never boots or deletes `watane-clean` itself. Without Tart it exits 2
before creating any file, with exactly:

```text
vm_two_machines.sh: tart is not installed (see install/TECHNICAL.md 12.6)
```

This proves two homes, two network stacks, no shared file system, and J3
publication, verified installation/use and refusal of tampered bytes. It
does not prove NAT across the internet or the release app's consent
window. Bob uses a debug `driver` build: the consent floor requires a
click; with SIP on and no Accessibility grant, the host cannot script a
click on the release app in the guest (probed 2026-11-19). Driver support
is absent from the release build (app 10). The real VM run by the foreman
is the AC3 check; the offline fixtures in `tests/it/clean_mac.rs` check
preflight, lifecycle, cleanup, bridge transport, syntax and lint without
starting an app window or reaching the internet.

## 13. Provides to, and needs from, other subsystems

| To | What |
|---|---|
| a person, J7 | `install.sh`, the archive, the release page (sections 3, 4) |
| `app` | nothing in code; stage 6 may show the one-liner |

| From | What |
|---|---|
| `host` | `watane --version` (exists); the program `watane` built with `--release --locked` |
| `dev` | `watane-dev --version` (exists); `scripts/vendor.sh [<out>]` and the `<exe>/../share/watane-dev/vendor` lookup (`dev 6.2`); `doctor --json` for 12.4; DEV-F-13 unchanged |
| `node` | `watane-node --version` (stage 2) |
| `dist` | from S444, the release build of `dist/src/bin/`: `target/release/watane-release-inspect`, `watane-release-sign` and `watane-release-control`, packed into `bin/` of both archives (4.2) and not installed by `install.sh` |
| `app` | the buildable bundle: `cargo tauri build --bundles app` with the config override of 7.3; `Info.plist`; the same `version` in `tauri.conf.json` and `Cargo.toml` |
| `spec` | TC-7; `factory/check.sh` for the gate |

## 14. Questions

Each has the options, a recommendation, and the cost to undo each. The
answer used in this document is the recommendation, unless the human says
otherwise.

| # | Question | Options | Recommendation and used here | Cost to undo |
|---|---|---|---|---|
| Q1 | Does a macOS prompt appear for a `curl`-installed app? Facts hold that `curl` sets no quarantine mark, but the S50b author has not seen it on the macOS that the human runs, and Apple changes Gatekeeper between versions (macOS 15 removed the control-click bypass). | (a) Keep 6: no prompt expected; remove the mark anyway; print the text always. (b) Print the text only when `xattr -p` finds a mark. (c) Ask the person to open the app once while the script waits. | (a). INST-S-23 settles it on the clean Mac; if a prompt shows, the text is already there and the one-line `xattr` fixes it. | (a) to (b): remove a few lines of `install.sh`; a text change. |
| Q2 | Trust beyond TLS and a checksum from the same release. | (a) TLS plus `SHA256SUMS` (5). (b) Also publish GitHub build attestations and, for a person who has `gh`, document `gh attestation verify`; the script does not call it. (c) Sign `SHA256SUMS` with a watane release key (an ed25519 key like `log`'s) whose public half is in `install.sh`, verified in the script with `openssl`/`ssh-keygen -Y verify`. (d) `cargo-vet`-style reproducible builds. | (a) now, (b) when a person asks (a workflow line, no script change). (c) needs a tool that stock macOS may not have (LibreSSL's `openssl` lacks ed25519 verification on some versions; `ssh-keygen -Y verify` exists) and a key that someone must hold, which `watane` otherwise has none for releases; decide with the human before building. | (a) to (b): one workflow step. (a) to (c): a key, a release process, a script change, and every installed copy of the old script stays unsigned. (d): months. |
| Q3 | Intel Macs. | (a) Unsupported: exit 2 (TC-7: aarch64 first). (b) A second archive `x86_64-apple-darwin` built on `macos-13`, or a universal binary. | (a). A person on an Intel Mac gets a clear stop. | (a) to (b): a target in 4.1, a runner in 7.1, a case in step 4, a second clean machine for the test (cannot be tested on Apple silicon except under Rosetta). |
| Q4 | The oldest macOS. **S50c: GitHub retired the `macos-14` runner on 2026-11-02, so the release builds on `macos-15` with the deployment target still 14.0: 14.0 is built for, not tested (the VM runs a newer macOS). Raise the floor to 15.0 if an untested 14 is not wanted (one number in `install.sh`, `release.yml`, the fake `sw_vers` tests).** | (a) 14.0, the runner's own, tested. (b) 13 or 12, `MACOSX_DEPLOYMENT_TARGET` lower, untested. | (a). An older number is a claim nobody tests. | Change one number in `install.sh`, `release.yml`; a lower number needs an older test machine. |
| Q5 | Should the script put `~/.local/bin` on the `PATH` itself? | (a) Print the line only (3.10). (b) Ask y/N and append to `~/.zshrc`. (c) Append silently. | (a): no silent edit of a shell file (VISION), and the app and `watane-dev` work from the full path in the printed `Next:` lines. | (a) to (b): a question and an append; a later uninstall must then know the line it added (receipt gains `edit` entries). |
| Q6 | How `watane.app` is bundled. | (a) `cargo tauri build --bundles app` with a config override (7.3). (b) Assemble the bundle by hand in `package.sh`. (c) Set `bundle.active: true` in `tauri.conf.json`. | (a); it needs `tauri-cli` on the runner (an exact version, not cached, 7.3). Fall back to (b) if the override does not behave. (c) changes `app`'s config for every `cargo tauri dev` and is not needed. | (a) to (b): a day, `package.sh` only; the tree is unchanged. |
| Q7 | Where the version comes from. Crates each say `0.1.0` today. | (a) The tag, checked equal to five places (7.2 step 2). (b) A `[workspace.package] version` that every crate inherits. (c) Computed from the tag, written into the files by the workflow. | (a) now, (b) as its own small slice if five places hurt. | (a) to (b): every `Cargo.toml` of the workspace, hakari, the lock; mechanical. |
| Q8 | Where `install.sh` is served. | (a) A release asset with the version baked in (3.1). (b) `raw.githubusercontent.com/.../main/install/install.sh`. (c) A short URL on a domain that watane owns. | (a): pinned to a release, no moving `main`, no domain. The cost is a long URL, shown once in the README. | (a) to (c): a domain and a redirect; old URLs must keep working. |
| Q9 | The 26 MB vendor folder in the archive. | (a) In the archive (4.2): the first `watane-dev test` builds offline. (b) A second asset `watane-dev-vendor-<v>.tar.gz`, fetched by the script. (c) `watane-dev` fetches it on first use. | (a). One download, one checksum, no first-use network (F-QUAL-1, DEV-F-14). | (a) to (b): a second file, a second checksum, a script step. (c) puts network and a trust step into `dev`. |
| Q10 | **Answered (S50c): (b), the Tart VM of 12.3, for every clean-Mac run, with an image without and one with the tools.** Which machine proves J7 ("`watane-dev new` straight after") on a Mac with no command line tools? The allowlist needs a host linker: `dev/allowlist/Cargo.lock` holds `proc-macro2` (a build script), `serde_derive` and `wit-bindgen-rust-macro` (proc macros), which rustc links for macOS with `cc`, and `cc` without the tools is only Apple's stub that asks to install them (`wasm32-wasip2` itself links with `rust-lld`); `publish` and `new --from` also need `git`. The design prints `xcode-select --install` when `xcode-select -p` fails and never runs it (3.9, IN-30). A second macOS user shares the machine's tools and a fresh `HOME` does not remove them, so neither shows what happens without them; GitHub's `macos-15` runner has them. Not yet seen on a Mac (S50a user-sim, from the lock). | (a) Accept: S50b runs the clean-user run (12.3) and reports that J7's `watane-dev test` after the install is proved only with the tools present; the printed line is the remedy. (b) A VM (Tart, UTM) with a fresh macOS and no command line tools, snapshot per run: proves the whole of J7 including the line and the first build. (c) A second physical Mac, or a wiped one. (d) Remove the tools on the human's Mac (`sudo rm -rf /Library/Developer/CommandLineTools`): needs root, breaks the human's own `git` and `cc`, and Xcode may supply them anyway. | (b) once, as a one-time proof for S50b (a day), then (a) for later runs; if the human has no time for a VM, (a) and S50b says so in its report. (d) is not recommended. | (a) to (b): a VM image (15 to 20 GB, macOS licence terms for VMs) and one test script; (c): a machine; (d): reinstalling the tools. |
| Q11 | Telling a person that a new version exists. | (a) Never, from `install` (VISION). (b) The app shows a link to the release page when the person asks. (c) The app checks GitHub in the background. | (a); (b) is `app`'s decision later. (c) contradicts "no auto-update behind the person's back" unless the person turns it on, as `net` is. | (b) is new `app` work; (c) a switch and a consent text. |
| Q12 | How the home is deleted on uninstall. | (a) A typed `delete` on a real terminal, no flag, variable or file (8.4). (b) A flag `--delete-home` for scripts. (c) Never: the person deletes `~/.watane` by hand. | (a): the question is one deliberate act on a terminal, and a script or an agent without a terminal cannot answer it. It is not a protection against a program of the same user, which can delete `~/.watane` itself (spec/TECHNICAL 6, not protected); the identity is not recoverable without a backup (F-APP-6), which is why the act is slow. | (a) to (b): a flag; (c): remove the question. |
| Q13 | A Homebrew tap or a `.pkg` as well. | (a) No. (b) A tap later. | (a): the human chose the one-liner; a tap is another place a version lives. | (b) is an additive stage; nothing here changes. |
| Q14 | Linux. | (a) Out of scope (9). (b) A CLI-only archive. (c) Archive and app. | (b) for mod gates in S267; Linux installation and app remain deferred. | (a) to (b): a target, a runner, a platform case, a Linux clean machine. |
| Q15 | Where the receipt and script copy live (`~/.local/share/watane/`). | (a) There (2). (b) Inside the app. (c) `~/.watane` (the home). | (a): the home holds the person's data and an uninstall must not need it. | Change the path in 3 places of this document and the script. |
| Q16 | Repository settings that the human sets before S50b's first release; nothing in the repository's files can set them. (1) Who can create a `v*` tag, since a tag push starts a release. (2) Who can run the workflow by hand and approve the publishing job. (3) Whether `main` is reviewed, since the workflow publishes only a tag on `main` (7.2 step 2). | (1) (a) a tag ruleset on `refs/tags/v*` (Settings, Rules): restrict creation, update and deletion to the maintainer role, no bypass but admin; (b) the legacy "protected tags" list; (c) nothing. (2) (a) a GitHub environment `release` (Settings, Environments) with required reviewers (the human) and deployment tags `v*` only, named by the `release` job (7.1), plus an environment `prerelease` with no reviewer and deployment tags `v*-*` only, which the job names for a tag with a `-` (added 2026-12-06 by the human, so prereleases go out unattended); the dry run publishes nothing, so `workflow_dispatch` stays with whoever has write access; (b) restrict Actions to the repository's own and pinned actions, and the default `GITHUB_TOKEN` to read-only (Settings, Actions); (c) nothing. (3) (a) a branch ruleset on `main` that requires a pull request and blocks force pushes; (b) none. | (1) (a), (2) (a) with (b)'s read-only default token and "approve runs from outside collaborators", (3) (a). Without them anyone with write access can publish a release that `latest/download` serves; the checksums do not help, as they ride in the same release (5). S50b lists them in its report and does not cut the first release until the human says they are set. | Each is a setting that can be changed at any time; the cost of a missing one is a release that is already public: delete it and the tag (a published `latest` is then served by the previous release) and tell people. |
| Q17 | **For a later `dev` slice, not S50b.** Two fix texts of `watane-dev` suit a build machine and not an installed one: the toolchain fix `Install rustup with your package manager, then run: rustup default stable` (`env.toolchain`, `dev 3`; an installed person has no package manager to ask and the installer offers rustup), and the missing-vendor fix `'<abs dev>/scripts/vendor.sh' '<path>'` (`env.allowlist`), whose `<abs dev>` is the compile-time path of the build machine's checkout (`CARGO_MANIFEST_DIR`) and does not exist on an installed Mac, where the vendor folder is `~/.local/share/watane-dev/vendor` from the archive. The installer cannot change what `watane-dev` prints (INST-F-13). | (a) Leave as is: `watane-dev doctor` tells an installed person to run a script that is not there. (b) Change `dev`'s texts to point at the installer: the toolchain fix prints the rustup command of 3.7 (still a printed command, DEV-F-13 holds), the vendor fix says `Reinstall watane: curl -fsSL <one-liner> \| sh` when the executable lives in a folder with `../share/watane-dev` (an installed layout) and keeps `vendor.sh` for a checkout. (c) Have the installer set `WATANE_DEV_VENDOR`: it cannot, it edits no shell file. | (b), as its own `dev` slice after S50b, with INST-S-25's literal fix text changed with it (INST-S-25 names dev's text today). | (a) to (b): `dev/src` text in two places, `dev/TECHNICAL.md` 3 and 6.2, and the tests that check the fix strings; a day. |

## 15. Decisions of this subsystem

| # | Decision | Reason |
|---|---|---|
| IN-1 | One archive per platform with the executables and vendor folder of 4.2 and the app on macOS, plus `SHA256SUMS` and `install.sh`, as assets of one GitHub release. | One download, one checksum, and the layout `vendor_dir` and `find_watane` need (2). |
| IN-2 | Per-user paths only: `~/.local/{bin,share}` and `~/Applications`. No root. | V5; INST-F-5. The human decided the two folders (2026-11-18). |
| IN-3 | `curl ... | sh` with the script as a release asset and the version baked in; the script is plain POSIX `sh` on stock macOS tools. | The human's decision; no dependency to install first (3.1, 3.3). |
| IN-4 | A receipt of absolute paths, written last; upgrade and uninstall touch exactly its paths. | The script never guesses what it owns (8.1). |
| IN-5 | The toolchain is offered, y/N, default N, only on an answer typed on the terminal (`/dev/tty`); with no terminal the answer is N and the commands are printed. | The human's decision (2026-11-18); DEV-F-13; F-MAKE-5. |
| IN-6 | rustup is installed with `--profile minimal --no-modify-path -t wasm32-wasip2`. | Smallest that `watane-dev` needs; no shell file edit; `watane-dev` finds rustup in `~/.cargo/bin` (`dev 6.1`). |
| IN-7 | The programs and the app are ad-hoc signed (`codesign --sign -`), and the script removes the quarantine mark and prints the Gatekeeper text. | Apple silicon needs a signature to run; there is no Apple account; the human's "few, calm steps" (6). |
| IN-8 | The checksum is the only integrity check; its limits are stated (5, 10); no signing key in this version. | No release key exists, and the stock tools cannot verify one (Q2). |
| IN-9 | Linux is out of scope for this version. | 9. |
| IN-10 | The script edits no shell file; it prints the line (3.10). | VISION: nothing behind the person's back (Q5). |
| IN-11 | The workflow runs on a tag and by hand; a release is a draft until all files are uploaded; a hand run is a dry run. | `latest/download` must never serve a half release (7). |
| IN-12 | `bundle.active` stays `false`; the workflow asks for the bundle with `--config`. | No change to `app` for a release's sake (7.3, Q6). |
| IN-13 | The version is the tag, and the workflow checks it equals the crates' and `tauri.conf.json`'s. | A release whose programs print a different number is a bug (7.2, Q7). |
| IN-14 | A crate `watane-install`, tests only. | The tests must be in `cargo test` and the gate (1). |
| IN-15 | Tests fake the platform with fake tools first on `PATH`, and the network with `WATANE_RELEASE_BASE`; every answer (the offer and the uninstall question) is typed on a pseudo-terminal, and a test with no terminal runs in a new session. | The real script runs unchanged, with no test-only branch other than the two variables `WATANE_RELEASE_BASE` and `WATANE_RUSTUP_URL` (3.2, 12.1). |
| IN-16 | "Clean Mac" is a fresh Tart VM of macOS on the human's Mac, cloned per run from a vanilla image (with and without the command line tools), plus an asserted `env -i` environment (12.3, 12.4). Changed in S50c from a second macOS user. | A second user shares the machine's tools and cannot show J7 without them (Q10); a clone per run is clean by construction and S55 reuses it; the assertion, not the machine, is still the proof. |
| IN-41 | Two runs at once are excluded by a `mkdir` lock `~/.watane-install.lock` taken before the receipt is read; the script removes only its own lock, and a lock it finds stops it (exit 5) with the `rm -rf` to run (3.6.2). | Breaking a stale lock cannot be made safe with the tools of 3.3 (pid reuse; two runs breaking one lock). After a `SIGKILL` the person removes it once. Undo: drop the lock; the journal check stays. |
| IN-42 | The receipt records each install folder's resolved path, and a removal read from a receipt is skipped when its folder now resolves elsewhere (8.5 rule 4). | A same-user link made after the install inside the home must not let a receipt line empty another folder. Added before the first release, when the receipt format cost nothing to change. |
| IN-44 | With `WATANE_RUSTUP_URL` set, the "install it later" command of offer A names that URL, as the question did. | The command and the question must name the one place the download comes from (3.7). |
| IN-45 | An interruption after the commit, or while the toolchain question waits, prints that watane is installed and what to run next, from the exit trap; a swap failure after the commit prints, after its cause, `watane <v> is installed.` and the same second line (3.9). | Alice must not think a Ctrl-C undid an install that stayed (3.8, 3.9). The trap is the one place every signal path passes. |
| IN-46 | rustup's own output is framed by `--- rustup's own output follows ---` and `--- end of rustup's output ---`. | Its text is not watane's and must not read as such (3.7). |
| IN-47 | A run that does not commit removes the folders it created, only when empty, deepest first. | An interrupted fresh install must leave the home as it found it (3.6 step 4). |
| IN-48 | Paths inside the home print as `~/...` even when the home resolves elsewhere; `--status` with a closed reader is quiet. | The person's terms, not `/private/var/...`; no `printf: write error` text (3.9). |
| IN-49 | An uninstall keeps `~/.local`, `~/.local/bin`, `~/.local/share` and `~/Applications` even when it leaves them empty. | Only a run that does not commit knows which folders it made (IN-47); the receipt format holds no such record, and a folder another program may use is not watane's to remove. A limit, not a bug. |
| IN-43 | The undo restores `receipt.old.<pid>` only with its `moved` line; step 0 does nothing when the receipt's own path is not allowed. | A `cp -p` cut short must not replace a whole receipt with a part of it; stale names are evidence while a journal may exist. |
| IN-17 | The home is deleted on uninstall only by the typed word `delete` on a real terminal; no flag, variable or file answers it. | A deliberate act, since an identity cannot be restored without a backup (F-APP-6). It does not stop a same-user program from deleting the home (spec/TECHNICAL 6). |
| IN-18 | Nothing checks for a new version and nothing runs after the script ends. | VISION; INST-F-23. |
| IN-19 | The oldest macOS is 14.0 and the platform is Apple silicon only; since S50c built on `macos-15`, so 14.0 itself is untested (Q4). | What the runner builds and tests (Q3, Q4). |
| IN-20 | The one-liner is the `latest` URL; a pinned URL exists for a person or an agent who wants one version. | 3.1. |
| IN-21 | The version is checked against a fixed pattern before it reaches a URL, a file name or the receipt. | curl collapses `..` in a URL path; a version must not choose the repository (3.2; S50a adversary). |
| IN-22 | Every removal checks the path against the rule of 8.5, not against a prefix; the home question is never asked for `/`, `$HOME` or a folder above it. | The receipt and `WATANE_HOME` are inputs, not proofs (8.4, 8.5; S50a adversary). |
| IN-23 | The release workflow builds with a read-only token, no persisted credentials and no cache, publishes from a second job that runs no repository code, only for a tag on `main`; a hand run has no input that publishes. | A hostile build dependency must not get a token that writes to the repository (7.1, 7.2; S50a adversary). |
| IN-24 | There is no `--toolchain` flag, and no variable or file says yes. With no terminal the script installs no toolchain and prints the commands. | The human decided the offer is y/N and never silent; an agent that wants the toolchain runs the printed command itself (F-GET-3, 3.7). `--no-toolchain` stays, to skip the question. |
| IN-25 | The script has no test seam for answers: the toolchain offer and the uninstall question read `/dev/tty` alone. Tests type answers on a pseudo-terminal (`script(1)`, 12.1) and run a no-terminal case in a new session. | A file or variable that answers the offer lets an agent with no terminal install rustup, against F-GET-3 and "never silent"; one that answers the deletion question would be worse. Replaces the earlier seam `WATANE_INSTALL_TTY`, which no longer exists. |
| IN-26 | A first install, or an upgrade onto a path that no receipt lists, stops with exit 8 if the path exists, and changes nothing; there is no flag that overwrites. | INST-F-19: the script replaces only what it installed (3.4.2). |
| IN-27 | `~/.local/bin`, `~/.local/share` and `~/Applications` must resolve, with links followed, inside the home; else exit 2. | INST-F-5's intent: write only under the person's home, even if a link would lead elsewhere (3.4.1). |
| IN-28 | S50b does not cut the first release before the human has set the repository settings of Q16 (tag ruleset for `v*`, environment `release` with a required reviewer, read-only default token, `main` reviewed). | The workflow's own rules (7) assume them; the repository, not the repository's files, enforces who may start a release. |
| IN-29 | The receipt is the last entry of one swap and its move is the commit point; before it the old version and receipt can be put back whole (a journal and `.old.<pid>` names, undone on failure, on `HUP`/`INT`/`TERM` and by the next run after a `SIGKILL`); what only the old receipt held and the `.old` names are removed after it. | A rollback's exit 5 must be true, and a re-run must not meet its own half-swapped files as foreign (exit 8) (3.6, INST-S-14, 32, 33). |
| IN-30 | The script checks `xcode-select -p` and, when the command line tools are missing, prints `xcode-select --install` with one line of why; it never runs it and prints nothing when the tools are present. | The maker tools need `cc` and `git`; macOS opens its own dialog, and the install is the person's to start (3.9, INST-S-34; Q10 asks the human how J7 is proved without them). |
| IN-31 | The app is built with `cargo tauri build ... -- --locked`, and INST-S-29 checks the workflow line. | A release must build the app from the reviewed lock, as the programs are (7.3). |
| IN-32 | Dev's fix texts for the toolchain and the vendor folder are not changed in this design; a later `dev` slice points them at the installer (Q17). | `install` changes no code of another subsystem and INST-F-13 keeps `watane-dev` as it is. |
| IN-33 | A live journal of another pid stops the run (exit 5); the message names the journal file to remove when that pid was reused by an unrelated program. The script never removes it itself, since it cannot tell a reused pid from a running install. | Undo: drop the line; or later add a lock with the start time. |
| IN-34 | An archive with any symbolic-link or hard-link member is refused (exit 5) before it is unpacked, and `package.sh` refuses to make an archive with such a member (a link inside the app bundle or the vendor folder); a program input that is itself a link is followed, not refused (10, Not protected). | A link to a file outside the tree would make `chmod` or a copy touch it; a watane archive has none. Undo: drop the check. |
| IN-35 | `journal.<pid>` and `receipt.new.<pid>` are created only where nothing exists, under noclobber. | A link planted at a predictable name must not be written through. Undo: drop the check and `set -C`. |
| IN-36 | A home that resolves outside the resolved `$HOME` is never deleted by the script, even on a typed `delete`; the `rm -rf` command is printed. The question names the resolved path. | One typed word must not delete another disk's folder through a link. Undo: allow it with the question. |
| IN-37 | With `WATANE_RUSTUP_URL` set, the offer-A question names that URL. | The question says where the download comes from. |
| IN-38 | 8.5 rule 3 resolves the holding folder against its install folder, and rule 2 refuses a `bin/` name ending in `.mine`. | A link inside an install folder must not lead a removal into the rest of the home. |
| IN-39 | An install folder must resolve strictly below the resolved home, in 3.4.1, in 8.5 rule 3 and for the closing `rmdir`; a link to the home itself is refused, a link to another folder below it still works. | A link `~/.local/bin -> ~` made the removal rule reach `~/watane-x` and the home's top level. |
| IN-40 | The archive tree includes the bundle’s `_CodeSignature` folder and its four files when `codesign` is on `PATH`; fake bundles have none without it. | Ad-hoc signing adds these files on macOS; the same tree test must also pass on Linux without signing tools (4.2, 12.1). |
