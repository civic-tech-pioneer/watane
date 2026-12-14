# dev share: technical specification

How the share capability of `dev` works today: sharing on GitHub: `publish --push` and the fork of `new --from`. It realises the requirements of
[FUNCTIONAL.md](FUNCTIONAL.md). Its sections keep their numbers in `dev` (10.4, 10.4.1, 10.4.2, 15.4), so a `TECHNICAL n.m`
citation anywhere in `dev` resolves without naming this file; [the index](../TECHNICAL.md) maps each
number to its capability.

## 10.4 Share on GitHub (W29, W30)

Realises: DEV-F-43, DEV-F-44, DEV-F-45, DEV-F-46, DEV-F-47

dev itself opens no connection except HTTP to `localhost`. `publish --push`
runs the maker's own `git` and `gh` as child processes (`src/share.rs`),
found on `PATH`, with the maker's own login. dev holds no token and
reads none.

**Child processes.** Unlike cargo (6.4), git and gh keep the maker's
environment: they need `HOME`, the credential helper and the SSH agent.
dev adds `GIT_TERMINAL_PROMPT=0`, `GH_PROMPT_DISABLED=1` and
`GIT_LFS_SKIP_SMUDGE=1`, so nothing waits for a person and no filter
fetches from elsewhere, and passes `-c http.lowSpeedLimit=1000 -c
http.lowSpeedTime=60` to every git command that uses the network, so a
stalled transfer ends. Each command is one argument vector, never a shell
line; a URL or path argument comes after `--` where git accepts one.
Standard output is read only where stated below. A failure keeps the last
5 non-empty lines of standard error for the message (a repeated leading
`remote: ` collapsed to one, trailing whitespace trimmed); the fix shows
the commands without the `-c http.lowSpeed*` flags. dev never runs `push --force`,
never rewrites a pushed commit and never deletes a pushed tag.

A remote's URL is always read with `git config --get remote.origin.url`
(the URL as stored), never `git remote get-url`, which applies the
maker's `insteadOf` rewrites. Two URLs are equal when they are equal
after removing one trailing `/` and one trailing `.git`.

**The `gh` calls** (all that dev uses, and all that `fake-gh` answers, 15.4):

| Call | Use | Result |
|---|---|---|
| `gh api user --jq .login` | the login (default owner) | stdout: the login. Not found: `env.gh_missing`. Non-zero with `HTTP 401` or `gh auth login` in stderr: `env.gh_auth`. Other non-zero (no network): `publish.push_failed`. |
| `gh api repos/<owner>/<name> --jq .parent.full_name` | does the repository exist, and what is it a fork of | exit 0: yes; stdout (trimmed) the parent's `<o>/<n>`, or empty or `null` when it is no fork. Non-zero with `HTTP 404` in stderr: no. Else `publish.push_failed`. |
| `gh repo create <owner>/<name> --public` | create it | exit 0, else `publish.push_failed`. |
| `gh api -X POST repos/<uo>/<un>/forks -f name=<slug> [-f organization=<owner>] -F default_branch_only=true --jq .full_name` | fork the origin's repository `<uo>/<un>` (10.4.1 step 3) | accepted only with exit 0 and stdout `<owner>/<slug>`. GitHub answers an account's existing fork of that repository with that fork's name and renames nothing, so another name means "already forked". Anything else is `publish.fork_unavailable`, a warning. Not `gh repo fork`: it refuses `--remote` with a repository argument and renames an existing fork to `--fork-name`. |
| `gh repo edit <owner>/<slug> --default-branch watane` | make the derived mod's branch the fork's default (idempotent) | exit 0, else `publish.push_failed` |

dev builds a GitHub repository URL itself as `https://github.com/<owner>/<name>`;
it parses no URL from gh's output. git rewrites such a URL with the
maker's own `url.<base>.insteadOf` setting, which is how the tests point it
at a local remote (15.4).

`--push` is the GitHub path (W30): it needs gh even when both repositories
exist, because dev cannot know before the app answers whether the site
folder has its repository. A maker on another host publishes without
`--push` and pushes the site folder and the mod with their own git.

**Joining a repository** (the site in step 5, the mod in step 3). When the
folder has no `.git`: `git init -q -b main` and write `.*` to
`.git/info/exclude` (dist's and dev's temporary files and other dot files
never enter a commit). When it has no remote `origin`: `git remote add
origin -- <repository>`. Only when `.git` was just made, and `git
ls-remote -- <repository>` lists any ref: `git fetch -q origin`, and when
`git rev-parse -q --verify origin/main` succeeds, `git reset -q
origin/main` (mixed: the index takes the pushed tree, the files stay), so
the next commit follows the pushed history and keeps the other files of
the repository. A folder that had `.git` (also a derived mod's clone)
keeps its own history and branch.

### 10.4.1 `publish --push`

`publish [--push] [--owner <account>] [--no-source] [--home <path>] [--wait <seconds>]`.
Without `--push`, publish is 9.7, unchanged.
`--owner <account>` chooses the account or organisation for repositories dev
names itself: `<owner>/<slug>` and `<owner>/watane-channel`. The default is
the gh login. Existing repository URLs remain authoritative. `--owner`
without `--push` is `usage.args` (status 2) naming `--push`. An account
outside 1..=39 ASCII letters, digits and single inner hyphens (no leading
or trailing hyphen) is `usage.args` naming the value. Every publish rerun,
fix and provider `next` with `--push` retains an explicit `--owner <account>`.

1. 9.7 steps 1, 2 and 2b, with a linked release's `next` set to
   `Give the person this link to share: <link>`. Without a link, keep 9.7's
   site-URL rerun. `publish.version_exists` stops before anything below;
   it pushes nothing. (A failed push is finished
   with the commands of `publish.push_failed`, not with a new publish.)
2. Preflight, before the test pipeline and before any file changes:
   `git --version` (not found: `env.git_missing`); `git var
   GIT_COMMITTER_IDENT` in the mod folder (non-zero: `env.git_identity`);
   then `gh api user` (table above), giving the login. `<owner>` is the
   explicit `--owner` or that login; a case-insensitive match uses the login.
3. The mod repository, unless `--no-source`. The folder's origin is
   `remote.origin.url` when `<dir>/.git` exists, else none.
   - `mod.toml` names a `repository`: an origin that is not equal to it
     is `publish.origin_differs`. Else use it, on any host
     (`created: false`, `forked: false`): so does a rerun after a declined
     first push, because `mod.toml` already names the fork.
   - Else, with an origin: `publish.origin_differs` (dev does not guess
     which repository the mod has).
   - Else the repository is `https://github.com/<owner>/<slug>`. The mod
     is derived when `mod.toml` has `[origin]`; its upstream is
     `<uo>/<un>` when `remote.upstream.url` (10.4.2), with one trailing
     `/` and one `.git` removed, is `https://github.com/<uo>/<un>`.
     Then the `.parent.full_name` call on `<owner>/<slug>`:
     - It exists and its parent is the upstream: a fork made by an earlier
       run that did not finish (or whose fork appeared late). Use it
       (`created: false`, `forked: true`).
     - It exists otherwise: when `git ls-remote` lists any ref, dev did not
       make it for this mod: `publish.repository_exists`. An empty one
       (left by a run that the person declined or whose tests failed) is
       reused.
     - It does not exist, and the mod is derived with an upstream: fork it
       (the POST of the table). Accepted: `created: true`, `forked: true`;
       then repeat the `.parent.full_name` call once a second for up to
       10 s, until it answers (GitHub makes a fork asynchronously). Not
       accepted (the account already has a fork of it, the upstream is gone
       or private): warn `publish.fork_unavailable` and create, as below.
     - It does not exist otherwise: create it (`created: true`, `forked:
       false`). A derived mod without an upstream on GitHub (made from the
       package, or from a repository on another host) also warns
       `publish.fork_unavailable`. A derived mod's history then joins
       `upstream`'s as before, without GitHub's fork link. If the create
       fails because the name exists (a late fork), repeat the
       `.parent.full_name` call once and use the fork as above.
     - With a fork (`forked: true`), when the current branch is not
       `watane`: `git branch -m watane`. The derived mod's commits go to a
       branch of their own, so no push meets the fork's `main`. Write `repository = "<that URL>"` into `mod.toml`
     (a `toml::Table` edit, as `[origin]` in 10.2; comments in `mod.toml`
     are lost).
   - Join the repository (above).
   This runs before the pipeline, so `check` sees the new `mod.toml` and
   the package names the repository (W29). Any stop above changes no
   file and creates nothing. When the pipeline then fails or the person
   declines, the empty repository and the `repository` line stay; the
   next run reuses both.
4. 9.7 steps 3 to 5: test, pack, POST, unchanged. Any failure here
   reports as 9.7 and pushes nothing.
5. The site, with `<site>` from the publish answer. When `<site>/.git`
   is absent, the repository is `https://github.com/<owner>/watane-channel`:
   create it when `gh api` says it does not exist (`created: true`), then
   join it (above). dist writes only `head`, `entries/` and `packages/`
   and leaves other entries of the folder alone (dist 4.3). Then
   `git add -A -- head entries packages` (omit paths that neither exist nor are tracked); when `git diff --cached --quiet`
   fails, `git commit -q -m <ReleaseRef>`; then `git push -q origin HEAD`.
6. The mod, unless `--no-source`: `git rm -r -q --cached --ignore-unmatch .`,
   then `git add -f -- <each path of the package except logic.wasm>`
   (a prebuilt mod, with no `logic/Cargo.toml`, keeps `logic.wasm`: it is
   that mod's only logic), so
   the commit holds exactly the source that the person agreed to publish
   (F-PUB-4) and no other file of the folder. When `git diff --cached
   --quiet` fails, `git commit -q -m "<slug> <version>"`. Then `git tag
   <ReleaseRef>` (the answer's release, `<key>/<slug>@<version>`, a valid
   tag name) and `git push -q origin HEAD refs/tags/<ReleaseRef>`. When
   the current branch is `watane`, `gh repo edit <owner>/<slug>
   --default-branch watane` ends the list on every run (it is idempotent,
   so a fork whose first run stopped early still gets it). Files that are not committed stay in the folder,
   untracked.

   The tag is the ReleaseRef, not `v<version>`: a fork shares the tags of
   its upstream, and a derived mod keeps its origin's version (10.2), so a
   same-slug derivative would collide on `v<version>`. A ReleaseRef is
   unique for each release of each publisher.

Steps 5 and 6 run as lists of commands: git with `-C <folder>`, and the
gh call of step 6 as written. The
first command that fails stops its list and gives one
`publish.push_failed`; the other list still runs. Its fix is the failed
command and the rest of its list, joined with ` && ` and shell-quoted as in
2.4, so the agent or the person finishes the push without publishing again.

Result (2.4 `publish` plus `push`):

```json
"push": {
  "site": {"repository": "https://github.com/alice/watane-channel", "created": true,
           "pushed": true, "raw": "https://raw.githubusercontent.com/alice/watane-channel/main/",
           "pages": "https://alice.github.io/watane-channel/"},
  "mod": {"repository": "https://github.com/alice/reading-list", "created": true,
          "forked": false, "tag": "<Alice key>/reading-list@0.1.0", "pushed": true}
}
```

- `repository`: the URL of step 3 or 5; for an existing `<site>/.git`, its
  `remote.origin.url`.
- `forked`: this run made the repository as a GitHub fork of `upstream`.
- `pushed`: the push command succeeded.
- `raw`: when the site's repository is `https://github.com/<o>/<r>` (an
  optional `.git` removed), `https://raw.githubusercontent.com/<o>/<r>/<branch>/`
  with `<branch>` from `git branch --show-current`; else null.
- `pages`: where GitHub Pages would serve the same repository, for the same
  `https://github.com/<o>/<r>` (an optional `.git` removed):
  `https://<o>.github.io/<r>/`, or `https://<o>.github.io/` when `<r>` is
  `<o>.github.io` (compared case-insensitively); null exactly when `raw` is
  null. `raw` stays the default (spec W30): `pages` only names the other choice.
- `mod` is null with `--no-source`. `push` holds the parts that ran, also
  in a failed result; it is absent without `--push`.

`next` on success: with a link, `Give the person this link to share:
<link>`; without a link and with `raw`, `Ask the person to set the site
URL in the watane app to <raw> (or to <pages> if GitHub Pages serves this
repository), then look up the published release link with: <rerun>` (the parenthesis only when `pages` is not null);
without either, the 2.4 text. With `publish.push_failed`, the commands of
each `push_failed` fix, joined with ` && `. The raw URL can serve an older
file for a few minutes after a push; the link stays valid because each
reader verifies what it reads.

### 10.4.2 The fork of `new --from`

At the first `publish --push`, `--owner <account>` selects the fork's
account (default: gh login). If it differs from the login, compared
case-insensitively, add `-f organization=<owner>` between `-f name=<slug>`
and `-F default_branch_only=true` in the forks POST. When they match,
omit the organization field: GitHub refuses it for the login. The existing
fork check and `publish.fork_unavailable` fallback both use the owner account.
`--owner` usage errors are specified in 10.4.1.

10.2 steps 1 to 4 are unchanged. Then:

1. `store(package)` (10.1) and `Mod::read(<cache>/providers/<id>)`:
   `repository()` (pkg 4.2, already checked by pkg) gives the URL, or
   none. With none, go on with 10.2 step 5 (unpack); no warning.
2. `git -c advice.detachedHead=false -c core.symlinks=false -c
   http.lowSpeedLimit=1000 -c http.lowSpeedTime=60 clone -q
   --branch <ReleaseRef> -- <repository> <folder>` (a link in the
   repository checks out as a plain file, so the check of step 3 sees it). git not found, or a non-zero exit (no network,
   no such repository or tag): remove `<folder>`, warn
   `new.fork_unavailable`, and go on with 10.2 step 5.
3. Check the checkout against the verified package: write the package's
   `logic.wasm` into `<folder>` when it has one, then
   `watane_pkg::pack(<folder>, true)`. Its id must equal the package's id.
   On a difference, or a pack error, remove `<folder>`, warn
   `new.fork_differs` with the first path, in byte order, that is missing,
   extra or different (or the pack error), and go on with 10.2 step 5.
4. Remove from `<folder>` every file and folder that the package does not
   hold, except `.git/`, reading each entry with `symlink_metadata` and
   never following a link: a README, `.github/`, `.claude/`, `.vscode/` and the
   publisher's `AGENTS.md` never reach the new mod. `git -C <folder>
   checkout -q -B main`, `git -C <folder> remote rename origin upstream`.
5. 10.2 steps 5 (without the unpack: guides, `.gitignore`, no
   `logic.wasm`) to 8. Step 6 also removes `repository` from `mod.toml`:
   the new mod gets its own repository at its first `publish --push`:
   a GitHub fork of `upstream` where it can (10.4.1 step 3), and it pushes
   this history, Alice's commits up to the tag included.
   That history is Alice's public history, unchecked except for the tree
   at the tag (section 11, not protected); the pushed tip holds only the
   derived mod's consented source (10.4.1 step 6).

The new folder is a git fork of the mod repository: the tagged history
plus the derived mod's changes, with the publisher's repository as
`upstream`. `new --from` runs no gh and needs no login, so nothing
unverified is ever created on GitHub; the GitHub fork waits for the first
`publish --push`, after the person agreed to publish. The signed
`[origin]` stays the only origin that watane shows (W24).

`new --from` result (2.4) adds `"fork": {"repository": "<URL>", "tag": "<ReleaseRef>"}`,
or null when the folder came from the package. `files` leaves out `.git/`.

Warnings (they never change `ok`):

| Code | Message | Fix |
|---|---|---|
| `new.fork_unavailable` | `could not clone <repository> at <ReleaseRef> (<git not found, or git's last stderr line>); the mod was made from the verified package, with no git history` | `To keep the publisher's history, check that git can reach <repository>, delete <folder>, then run new --from again` |
| `new.fork_differs` | `<repository> at <ReleaseRef> differs from the verified package (<path>: missing, extra or different); the mod was made from the verified package` | `Tell the person: the repository of <slug> does not hold the published source of <ReleaseRef>` |

`publish --push` warning (10.4.1 step 3):

| Code | Message | Fix |
|---|---|---|
| `publish.fork_unavailable` | `could not fork <upstream, or "no upstream repository"> as <owner>/<slug> (<gh's last stderr line, or "the account already has a fork of it">); https://github.com/<owner>/<slug> was created without GitHub's fork link` | — (the release and the push are complete; the signed `[origin]` still names the origin) |

## 15.4 GitHub in tests

Realises: – (the fake GitHub of the tests of 10.4)

No dev test reaches GitHub (only app's opt-in `real-github` journeys do,
app 11). Each step-6 test makes, in its temp folder:

- `remotes/`: the bare repositories. fake-gh creates `remotes/<owner>/<name>`
  (no `.git` suffix) with `git init -q --bare -b main`.
- `gitconfig`, passed as `GIT_CONFIG_GLOBAL` (and `GIT_CONFIG_NOSYSTEM=1`):
  `user.name`, `user.email`, and `[url "file://<temp>/remotes/"]
  insteadOf = https://github.com/`. So dev's `https://github.com/alice/x`
  reaches `remotes/alice/x` through git's own rewrite: no seam in dev.
- `bin/gh`: a link to the built `fake-gh`, first on `PATH`. The real `git`
  stays on `PATH` (a link in `bin/`).

Only the `_e2e_` tests of `tests/it/share.rs` (the first push, the second
version, `new --from` then a fork) and fake-gh's own test run git and
`fake-gh` like this: each command is a process start, slow on a guarded
machine. The other step-6 tests run dev in-process (2.5) under
`share::with_runner` (feature `fake-host`): a `Runner` closure gets each
git and gh argument vector (git's folder is its `-C`) instead of a child
process and answers with a scripted exit status, stdout and stderr, or
"not found". They assert the exact command list of 10.4.1 and 10.4.2 and
the result, warnings, errors, fixes and `next` built from the answers.

Stage 10 implements the user, repository lookup and create calls below;
stage 11 implements fork and edit.

`fake-gh` (`src/bin/fake-gh.rs`) reads `FAKE_GH_ROOT` (the `remotes/`
folder) and `FAKE_GH_USER` (unset: not logged in), and answers exactly
the five calls of 10.4. Tests check what was created on `remotes/`:

| Call | Answer |
|---|---|
| `api user --jq .login` | user set: stdout `<user>\n`, exit 0; unset: stderr `To get started with GitHub CLI, please run:  gh auth login`, exit 4 |
| `api repos/<o>/<n> --jq .parent.full_name` | `<root>/<o>/<n>` exists: stdout the content of its file `fake-gh-parent` and a newline, or `null\n` without that file, exit 0; else stderr `gh: Not Found (HTTP 404)`, exit 1 |
| `api -X POST repos/<uo>/<un>/forks -f name=<n> [-f organization=<org>] -F default_branch_only=true --jq .full_name` | `<root>/<uo>/<un>` missing: stderr `gh: Not Found (HTTP 404)`, exit 1. A repository under `<root>/<user>/` whose `fake-gh-parent` is `<uo>/<un>` exists already: stdout `<user>/<its name>`, exit 0, nothing made or renamed (GitHub's one fork per account). Else `git clone -q --bare` it to `<root>/<user>/<n>` (all tags, as a GitHub fork shares them), delete every branch except its default, write `<uo>/<un>` to `fake-gh-parent`, stdout `<user>/<n>`, exit 0 |
| `repo edit <o>/<n> --default-branch <b>` | `git symbolic-ref HEAD refs/heads/<b>` in `<root>/<o>/<n>`, exit 0; no such branch: exit 1 |
| `repo create <o>/<n> --public` | creates the bare repository, stdout `https://github.com/<o>/<n>\n`, exit 0; exists: stderr `GraphQL: Name already exists on this account (createRepository)`, exit 1 |

The optional `organization=<org>` selects `<org>` instead of `<user>` for
the fork folder, existing-fork scan and printed full name. Equal to
`FAKE_GH_USER` (case-insensitively), it is refused with exit 1 and stderr
naming `organization=`. Without it, the fork uses `<user>` as before.

Anything else: stderr `fake-gh: unsupported: <args>`, exit 2.

The test environment of each step-6 command, dev's and the app tests'
`dev_run` alike: `PATH=<temp>/bin:<PATH>`, `GIT_CONFIG_GLOBAL`,
`GIT_CONFIG_NOSYSTEM=1`, `FAKE_GH_ROOT`, `FAKE_GH_USER`. The app tests
build fake-gh with `cargo build -p watane-dev --features fake-host --bin
fake-gh` beside `watane-dev`.

`fake-watane` (15.3) for `publish --push`: an approved publish also writes
`<dir>/site/packages/<id>` (the posted bytes) and `<dir>/site/head` (the
release text and a newline), so the site folder changes with each publish
as dist's does.

The journeys (spec/TECHNICAL.md 8, 9): `app/tests/it/j3.rs::ac2_j3_github`
and `app/tests/it/j5.rs::ac2_j5_github` use the same `remotes/`, `gitconfig`
and `bin/gh`, with the real app. Alice runs `watane-dev publish --push`;
the test then serves a fresh `git clone` of `remotes/alice/watane-channel`
(branch `main`) with the static server of J3, sets that server's URL as
Alice's site URL, and Bob installs from the link. J5: Carol's `new --from`
clones `remotes/alice/reading-list` at the tag (`result.fork` set), and
Carol's `publish --push` forks it as `remotes/carol/ratings`
(`forked: true`), whose default branch `watane` holds Alice's commits and
Carol's. The raw URL itself appears only as text (`raw`,
`next`): the local server stands in for raw.githubusercontent.com.

## Not designed yet

None: every requirement of FUNCTIONAL has a design above.
