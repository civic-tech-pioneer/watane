# S441 disposable release proof

Copy only `controller/` to `civic-tech-pioneer/watane-release-proof-controller`. Its `provider/` and `consumer/` fixtures are the source; there is no second repository or source tag. This is proof data for a disposable identity, never a participant's real channel. The deputy creates the repository and restrictions with the participant's `gh`; only the participant sets the seed.

## State-ref probe (run before the trim)

[Watane Actions run 48246645184](https://github.com/civic-tech-pioneer/watane/actions/runs/48246645184) ran on `slice/S441` at `6116f884` with `permissions: {contents: write}`. A built-in `GITHUB_TOKEN` created a child commit and advanced that branch from `6116f884` to `ab416ffd` through the GitHub Git refs API with `force: false`. A second child of the old parent was rejected with HTTP 422; the workflow asserted that the winning tip remained `ab416ffd` and passed. The probe ref was unprotected. The controller's `GitHub.commit_files` makes the same non-force update after checking the exact tip. A second writer cannot replace an advanced tip. Protected `main`, the participant-only control ref, exact revisions and workflow checks still gate signing. The probe did not test a ref protected only against force pushes and deletion; the deputy verifies that on the first live reserve.

## Release tools gate

The workflows call `download_tools.py` in fresh jobs. It downloads the Watane Linux archive from the URL pinned in `config.json`, verifies the archive SHA-256, then checks each selected binary against its own pinned SHA-256 before placing it in `tools/`. The vendor directory comes from that same verified archive. No tool copy is committed to this tree. The signer also independently checks its binary immediately before signing.

The latest published archive, `v0.1.5-rc.3`, contains `watane-dev` and `watane-fetch` but omits `watane-release-inspect`, `watane-release-sign` and `watane-release-control`. The known archive and two binary digests are pinned; the three missing digests in `config.json` deliberately fail closed. Before the live proof, publish a reviewed Watane release archive that includes all five tools, then replace the archive URL, archive SHA-256 and **all five** binary SHA-256 values with digests measured from that release. Submit the new pins through a PR to protected controller `main`. Do not copy locally built tools into the proof repository or weaken the digest check.

## Deputy setup with the participant's `gh`

Run these commands after the S441 PR lands, from a Watane checkout. Use the participant's signed-in `gh`. The shell variables below are derived by commands; no seed is read by the deputy.

```sh
repo=civic-tech-pioneer/watane-release-proof-controller
proof_dir=$(mktemp -d)
mkdir "$proof_dir/controller"
git archive HEAD:dist/release-proof/controller | tar -xf - -C "$proof_dir/controller"
cd "$proof_dir/controller"
git init -b main
git add .
git commit -m 'Initialize disposable release proof'
gh repo create "$repo" --public --source=. --remote=origin --push
gh api -X PUT "repos/$repo/environments/watane-release" -F 'deployment_branch_policy[protected_branches]=false' -F 'deployment_branch_policy[custom_branch_policies]=true'
gh api -X POST "repos/$repo/environments/watane-release/deployment-branch-policies" -f name=main -f type=branch
main_sha=$(gh api "repos/$repo/git/ref/heads/main" --jq .object.sha)
gh api -X POST "repos/$repo/git/refs" -f ref=refs/heads/watane-release-state -f sha="$main_sha"
gh api -X POST "repos/$repo/git/refs" -f ref=refs/heads/watane-release-control -f sha="$main_sha"
git switch --orphan gh-pages
touch .nojekyll
git add .nojekyll
git commit -m 'Initialize empty proof site'
git push origin gh-pages
git switch main
gh api -X POST "repos/$repo/pages" -f 'source[branch]=gh-pages' -f 'source[path]=/'
```

Wait for `Fixture checks / test` on `main`. The first control-ref push can start a management run before configuration is filled; it has no seed and may fail harmlessly. These commands supply the observed ids for the protected configuration:

```sh
actor_id=$(gh api user --jq .id)
actor_login=$(gh api user --jq .login)
actions_id=$(gh api 'users/github-actions%5Bbot%5D' --jq .id)
release_workflow_id=$(gh api "repos/$repo/actions/workflows/watane-release.yml" --jq .id)
control_workflow_id=$(gh api "repos/$repo/actions/workflows/watane-control-admit.yml" --jq .id)
gh api "repos/$repo/commits/main/check-runs" --jq '.check_runs[] | [.name,.app.id]'
```

Protect `main`, restrict control pushes to the participant login, and block force pushes and deletion on state and Pages refs. The following JSON uses the normal `test` check from the GitHub Actions app (`15368`); replace those two values if the observed check differs. The state and Pages protections have no required check, review or push restrictions, so ordinary fast-forward writes remain possible if GitHub grants them to the job token.

```sh
gh api -X PUT "repos/$repo/branches/main/protection" --input - <<'JSON'
{"required_status_checks":{"strict":true,"contexts":[],"checks":[{"context":"test","app_id":15368}]},"enforce_admins":true,"required_pull_request_reviews":null,"restrictions":null,"required_linear_history":true,"allow_force_pushes":false,"allow_deletions":false}
JSON
printf '{"required_status_checks":null,"enforce_admins":true,"required_pull_request_reviews":null,"restrictions":{"users":["%s"],"teams":[],"apps":[]},"allow_force_pushes":false,"allow_deletions":false}' "$actor_login" |
  gh api -X PUT "repos/$repo/branches/watane-release-control/protection" --input -
for branch in watane-release-state gh-pages; do
  gh api -X PUT "repos/$repo/branches/$branch/protection" --input - <<'JSON'
{"required_status_checks":null,"enforce_admins":true,"required_pull_request_reviews":null,"restrictions":null,"allow_force_pushes":false,"allow_deletions":false}
JSON
done
```

Fill `config.json`'s `workflow_id`, `control_admit_workflow_id`, `participant_actor_id`, actual fixture check name and app id, and `dispatch_actor_ids`. Each source policy needs both the participant id (`$actor_id`, for their dispatch or resume) and the Actions bot id (`$actions_id`, for the built-in-token dispatch). Keep `.github/watane-release-allowlist.json` identical to the two source policies. Submit these values and the five released tool digests through a PR to protected `main`; later pin changes use PRs too. The configuration PR can be created with:

```sh
git switch -c setup-proof
# Edit config.json and .github/watane-release-allowlist.json with the observed values.
git add config.json .github/watane-release-allowlist.json
git commit -m 'Pin disposable release proof policy and tools'
git push -u origin setup-proof
gh pr create -R "$repo" --base main --head setup-proof --title 'Pin release proof policy and tools' --body 'Observed workflow, check and actor ids; released tool digests'
```

Wait for that PR to merge before enrollment. The control ref is participant-only. The environment's custom branch policy admits `main` only, and the release workflow checks that the run SHA is the current protected `main` tip. The `watane-release` environment contains only the seed; the deploy and dispatch jobs have no environment secrets. The deploy job has `pages: write` to request a build after its job token advances `gh-pages`, because that push does not start a Pages build by itself.

On the participant's Mac, **quit the normal Watane app first** so its port is free. Make a new disposable home and open the proof app with that home. Use this same home for enrollment, withdrawals and the seed export; never use the normal `~/.watane` home for this proof.

```sh
PROOF_HOME="$HOME/watane-release-proof-home-S441"
test ! -e "$PROOF_HOME" && mkdir -m 700 "$PROOF_HOME"
open -n "$HOME/Applications/watane.app" --args --home "$PROOF_HOME"
```

Enroll only in the window started this way. If the proof app does not open its page, stop and check that the normal app has quit before continuing.

Once the app has created its identity in that home, the participant runs this one seed command in the same shell:

```sh
base64 < "$PROOF_HOME/log/identity.key" |
  gh secret set WATANE_RELEASE_IDENTITY_B64 --env watane-release --repo civic-tech-pioneer/watane-release-proof-controller
```

## Live proof after setup

Enroll the channel from the app started with `--home "$PROOF_HOME"` at the configured state ref. Save that app's Settings handoff as `app-result.json`. On the participant's Mac, in a controller checkout, read the participant actor id with their own `gh` and prepare enrollment:

```sh
actor_id=$(gh api user --jq .id)
python3 prepare_control.py enroll --app-answer app-result.json --channel <key> --site <Pages-base> --actor-id "$actor_id" --output enroll-request.json
```

Copy `enroll-request.json` to `request.json` and commit that file on `watane-release-control` as the participant. For later requests, use a fresh output filename, copy it over `request.json`, and commit only `request.json`. Management verifies the app proof, actor ids, protected control commit and expected state revision before creating state.

After `Fixture checks / test` passes on protected `main`, run `gh workflow run dispatch-proof.yml -R "$repo" -f mod_path=provider --ref main`. The dispatch job uses its scoped `GITHUB_TOKEN`, waits for the release result and verifies the public link with a fresh `watane-fetch --require-live` cache. The controller reports reservation, signature, site push and public verification separately. If interrupted, find the request id in the controller run name (`release r-…`). In a controller checkout with `watane-dev` installed, run `watane-dev release --dir provider --resume <request-id>` (or `--dir consumer` for that fixture); it uses the same durable reservation or committed record and cannot change the package digest. GitHub Actions concurrency serializes runs, while the durable state record refuses conflicting writes.

On the first live run, confirm that `reserve` advances protected `watane-release-state` with the job token and that deploy advances protected `gh-pages`. The S441 probe established only the unprotected case. If GitHub refuses either ordinary fast-forward update under its narrow protection, the deputy removes protection on the affected ref and records the accepted limit; the durable non-force compare-and-swap still refuses an honest stale writer. Run only the matching fallback line for a ref whose job-token update was refused:

```sh
gh api -X DELETE "repos/$repo/branches/watane-release-state/protection"
gh api -X DELETE "repos/$repo/branches/gh-pages/protection"
```

Use the provider's `release-result.json` with `python3 pin_consumer.py release-result.json` on a controller checkout. The script reads the Watane version from the pinned archive name in `config.json`, so no local Linux `tools/` directory is needed on the Mac. Review its WIT import, `deps.json` and `watane.lock` diff, submit a PR to protected `main`, and wait for `Fixture checks / test` on the merged commit. Then dispatch `mod_path=consumer`. Reservation and signing require the exact provider package to be public and verified.

To prove disablement, read `revision` from `state.json` at `watane-release-state` with `gh api "repos/$repo/contents/state.json?ref=watane-release-state" --jq .content | base64 -d | jq .revision`. Run `python3 prepare_control.py pause --revision <n> --output pause-request.json`, copy and commit it to the control ref; a new release must refuse. For withdrawal, take the app slot with `prepare_control.py take`, confirm the provider withdrawal in the app, publish its signed continuation, and return with the app proof and current revision. An online exact fetch of the withdrawn version must then refuse. All of these steps use only the disposable key.

`python3 -m unittest discover -s dist/release-proof/tests -v` checks offline policy and resume decisions. The live controller run is the final release proof.
