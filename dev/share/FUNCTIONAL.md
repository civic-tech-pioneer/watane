# dev share: functional specification

What the share capability of `dev` does: it shares a published mod on GitHub with the maker's own
`git` and `gh`, and makes a derived mod from its origin's repository when that repository holds
exactly the verified source.
Ids keep their `DEV-F-<n>` and `DEV-S-<n>` form, unchanged by the split; requirements that span capabilities are in
[the index](../FUNCTIONAL.md). Each `Traces:` line cites ids of `spec/FUNCTIONAL.md`.

## Terms

None beyond those of the index and `spec/FUNCTIONAL.md`.

## Requirements

### 5a. Share on GitHub (serves V2, V4)

- **DEV-F-43** When the maker runs `publish --push`, dev must publish as `publish` does, then push the site folder to the maker's site repository and the source of the package to the mod's own repository, tagged with the release (`<key>/<slug>@<version>`), with the maker's own `git` and `gh`. `--owner <account>` selects the GitHub account or organisation for repositories dev creates; by default it uses the gh login. The first time, dev must create each repository on GitHub and name the mod repository in `mod.toml` before it packs. For a mod made with `new --from` from a repository, the mod repository must be a GitHub fork of that repository where GitHub allows it, and otherwise a new repository with a warning. Traces: F-PUB-4, F-PUB-8, W29, W30, J3.
- **DEV-F-44** dev must commit to the mod repository only the files of the package that the participant agreed to publish, must never force a push, and must never push to a repository that holds history it did not push for this mod. A derived mod's repository also carries the public history of its origin's repository up to the tag. Traces: F-PUB-4, F-PUB-8, W29.
- **DEV-F-45** If `git`, `gh` or the login of `gh` is missing, then `publish --push` must fail before it tests, changes or sends anything, and say what to install or what the person must run. Traces: F-MAKE-5, F-PUB-8.
- **DEV-F-46** If a push fails, then dev must report the release and the parts that were pushed, and give the commands that finish the push without a new publish. Traces: F-QUAL-3, F-PUB-8.
- **DEV-F-47** When the release of `new --from` names a repository, dev must clone it at the tag named by the release (`<key>/<slug>@<version>`) and use the clone only when its source equals the source of the verified package, keeping no file of it that the package does not hold. Otherwise dev must make the mod from the package and warn with the cause. Traces: F-BUILD-1, W24, W29, J5.

## Offer

share offers nothing to the other capabilities; `publish --push` and `new --from` use it.

## Scenarios

Each scenario is an acceptance test; TECHNICAL 15.2 names its oracle.

| Id | Given | When | Then |
|---|---|---|---|
| DEV-S-41 | a page-only mod with no `repository`, `gh` logged in as `alice`, an approving app | `publish --push --json` | exit 0; `alice/watane-channel` and `alice/reading-list` were created; `mod.toml` and the posted package's `mod.toml` hold `repository = "https://github.com/alice/reading-list"`; the remote's `main` of the site repository holds the site folder's files; the tag `<Alice key>/reading-list@0.1.0` of the mod repository holds exactly the package's files; `result.push.site.raw` is `https://raw.githubusercontent.com/alice/watane-channel/main/`. |
| DEV-S-42 | DEV-S-41, then the version raised to 0.2.0 | `publish --push --json` | exit 0; no repository was created (`created: false`); both remotes fast-forwarded; the mod repository has the tags `<key>/reading-list@0.1.0` and `<key>/reading-list@0.2.0`. |
| DEV-S-43 | no `git` on `PATH`; or no `gh` | `publish --push --json` | exit 3; `env.git_missing` or `env.gh_missing`; the app received no publish request; `mod.toml` is unchanged. |
| DEV-S-44 | `gh` not logged in; or git with no user name and email | `publish --push --json` | exit 3; `env.gh_auth`, whose fix asks the person to run `gh auth login`; or `env.git_identity`; the app received no request. |
| DEV-S-45 | DEV-S-41 with a mod remote that refuses every push | `publish --push --json` | exit 4; `publish.push_failed` names the push and its fix is `git -C '<folder>' ... push ...`; `result.release` is set; the site was pushed; the remote has no tag. |
| DEV-S-46 | `publish --push --no-source --json` | — | exit 0; no mod repository was created; `mod.toml` is unchanged; `result.push.mod` is null; the site was pushed. With a folder whose git has an `origin` and no `repository`, plain `--push` exits 1 with `publish.origin_differs`; with no `repository` and a non-empty `alice/reading-list` that dev did not push, it exits 1 with `publish.repository_exists`; in both, the app was not asked, nothing was created and `mod.toml` is unchanged. |
| DEV-S-47 | DEV-S-41's release, and its remote with that release's tag plus a `README.md` | `new ratings --from <link> --json` | exit 0; `result.fork.tag` is the release; `ratings` is a git repository whose `HEAD` is the tag's commit on branch `main`, with remote `upstream`; no `README.md`; files and `mod.toml` as DEV-S-35, with no `repository`. |
| DEV-S-48 | DEV-S-47 with the tag moved to a commit that changes `ui/index.html` | `new ratings --from <link> --json` | exit 0; warning `new.fork_differs` names `ui/index.html`; no `.git`; the files equal those of DEV-S-35. |
| DEV-S-49 | DEV-S-47 with the remote deleted | `new ratings --from <link> --json` | exit 0; warning `new.fork_unavailable`; no `.git`; the files equal those of DEV-S-35. |
| DEV-S-50 | DEV-S-47's `ratings` with its import fixed, `gh` logged in as `carol`, an approving app | `publish --push --json` | exit 0; `result.push.mod.forked` is true; `remotes/carol/ratings` is a fork of `alice/reading-list` whose default branch is `watane`, holding Alice's tagged commit and Carol's commit with the tag `<Carol key>/ratings@0.1.0`; its `main` equals `alice/reading-list`'s `main`; no warning. A rerun after a declined first run uses that fork and still sets the default branch. |
| DEV-S-51 | DEV-S-50 where `carol` already has a fork of `alice/reading-list` under another name; or a derived mod made from the package (no `upstream`) | `publish --push --json` | exit 0; warning `publish.fork_unavailable`; `remotes/carol/ratings` was created (not a fork); the existing fork is unchanged; with the clone, its `main` holds Alice's tagged commit and Carol's commit. |
