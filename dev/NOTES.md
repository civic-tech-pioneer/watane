# dev: notes

Records, not contracts: they say how dev was built and why; FUNCTIONAL and TECHNICAL hold the rules.

# Moved from TECHNICAL: build plan and questions for spec/

Moved whole from `TECHNICAL.md` when history left the contracts (2026-12-14). Section numbers are those of TECHNICAL at the time.

## Build plan (was TECHNICAL 16)

- S4 (dev): the counter template includes `tests/counter.json`; `test` runs
  check, build, Wasmtime unit tests and contracts through the host Harness.
  `serve` runs that whole pipeline before touching a preview. S11 links
  the file's fakes through Harness and runs `Target::Deliver` through
  `Harness::deliver`. `test.uncovered` reads the exports from `logic.wasm` in dev.
  S8 completes DEV-S-10 outside reads and DEV-S-12 reproducible bytes; both release and unit builds scan compiler dependency files.

| Stage | Build | Needs | Fake until it exists | Done when |
|---|---|---|---|---|
| 0 | crate, `cli`, `outcome`, `env`, text and JSON output, exit statuses | — | — | S-32 for `check` outside a mod: `usage.not_a_mod`, status 2 |
| 1 | `template`, `new`, `check` (5.1 to 5.3) | pkg stages 2 and 3: `Slug`, `Mod::read`, `Violation`, `Grant`, `World` | without pkg: a local slug regex and dev's own rules; the `mod.invalid` path is a test `#[ignore = "needs watane-pkg"]` | S-1, 2, 3, 5, 6, 7, 8; the template passes `Mod::read`. S1 ships the page-only cut: `.gitignore`, `AGENTS.md`, `CLAUDE.md`, `mod.toml`, `wit/world.wit`, `ui/index.html`, `ui/app.js`; no logic, host WIT or tests; `new.next` is `Edit ui/, then run: watane-dev serve --json` |
| 2 | `allowlist`, `scripts/vendor.sh`, `toolchain`, `builder` | host: `HOST_WIT`; pkg stage 4: `check_component` | `HOST_WIT` as a local const copied from `spec/TECHNICAL.md` section 4, marked for removal; `check_component` behind one fn, with an ignored test | S-9 to 13; the template builds |
| 3 | `unit`, `test` pipeline, check stage 6, template contract file | — | — | S4-2: S-14 to 16, S-20 check; S-4 with `contract: null` |
| 4 | `contract`, `json_eq` | host stage 5: `Harness` | `run_steps` tested with closures; integration tests ignored | S-17 to 20; S-4 complete |
| 5 | `preview`, `api`, `doctor`, `fake-watane` | host stage 6: the program, `Ready`, `RunInfo`, `/api/status`, `/api/install` | `fake-watane` | S-21 to 24 on the real `watane`; J1 passes |
| 6 (step 2) | `deps`, `add`, provider traversal in `serve`; `install` checks app status first, tests providers and requests home install | pkg stage 6: `add_provider`; app running for J2 | `fake-watane` | S-25 to 29 |
| 7 (step 3) | `publish`: local-provider refusal, app status, tests, pack, consent POST, result | pkg stage 5: `pack`; app: `/api/publish` | `fake-watane` | S-30, 31 implemented; dev's part of J3 |
| 8 (step 4) | `search`: app status, POST, result, `next` (section 10) | app: `/api/search` (app 8.2) | `fake-watane` answers `/api/search` from `fake.json`, with an empty default | S-33, 34 implemented; dev stage 8 complete |
| 9 (step 5) | `build_on`: 10.1 to 10.3, `release_providers`, 9.2 released providers, `publish.provider_unlisted`, the `missing_providers` fix of 9.6; template `AGENTS.md` lines for `new --from`, `add --release` and source as data | app: `/api/fetch` (app 8.3); host stage 9 (the preview rule) | `fake-watane` answers `/api/fetch` from packages named in `fake.json` | S-35 to S-40 pass; dev's part of J5 |
| 10 (step 6) | `share`: 10.4.1 `publish --push`; the codes and result of 2.2, 2.4; `fake-gh`; the fake-watane site files (15.4); template `AGENTS.md` lines for `publish --push` and asking the person for `gh auth login` | pkg stage 8 (`repository`); the maker's git and gh | `fake-gh`, local bare remotes (15.4) | S-41 to S-46 pass; with the app, J3 on a local remote (`ac2_j3_github`) |
| 11 (step 6) | `share`: 10.4.2, the fork of `new --from`; `fork` in its result; the GitHub fork of 10.4.1 step 3 and `publish.fork_unavailable` | stage 10 | as stage 10 | S-47 to S-51 pass; J5 on a local remote (`ac2_j5_github`) |
| 12 (step 9) | collect fakes and answers in contract tests (8.1); template `AGENTS.md` lines: an own-interface function with a `list` result is a collect, and how to fake it and answer one | host stage 10: collect fakes in `Harness` | none; the stage waits for host | S-52 passes; dev's part of J9 |
| 13 (step 10) | the `watane:host/manage` fake key and the `manages` step field (8.1), with `manages` in the step failure report as `emits` is; the template `AGENTS.md` lines of section 9 for a manager; `check` copies the new `HOST_WIT` (4.1, 5.1) | host stage 11: manage fakes and `Outcome.manages` in `Harness` | none; the stage waits for host | S-53 passes; dev's part of J10 |
| 14 (step 11, stage B) | the feature `fake-claude` and its manifest (1.1); `src/bin/fake-claude.rs` (18.2); the preview part of 18.4: `serve` steps of 9.3, the warning and the `doctor` field of 2.2 and 9.1 | host A2: `claude-code` start, the control protocol (host 19.3), `--fake-claude` (host 19.9); pkg stage 12 (grants) | none; the stage waits for host | DEV-S-54 to DEV-S-57 and DEV-S-64 pass; agentic-harness stage B uses it |
| 15 (step 11, stage D, built in S111) | `src/scripted.rs` (18.3): the Responses routes, usage limits, errors, tool calls, models; the test authority; the program `scripted-responses` | host A4: `https-stream`, the account `openai` (host 19.4), debug-only test routing (host 19.9) | real debug host with `set_test_net` for `scripted_host`; HTTP clients exercise the fake directly | DEV-S-58 to DEV-S-61 and DEV-S-65; agentic-harness stage D uses it |
| 16 (step 11, stage E) | the judge origin of `scripted.rs` and of the program (18.3) | host A5: the account `judge` (host 19.4); stage 15 | none; the stage waits for host | DEV-S-62 and DEV-S-63 pass; agentic-harness stage E uses it |

## Questions for spec/ (was TECHNICAL 17)

Each has a proposed answer, which this specification uses.

1. **"Run the tests of the logic part" would run mod code natively.** That
   breaks the Builder boundary (spec §6). Proposal: unit tests run as Wasm
   in Wasmtime with no capabilities; add this to the §6 Builder row.
2. **"No build script"** cannot hold for allowlisted crates (`wit-bindgen`
   has a `build.rs`; its macro is a procedural macro). Proposal: no build
   script or procedural macro in the mod; allowlisted crates are reviewed
   and pinned.
3. **The allowlist** (spec §9, step 1): a vendored directory source that
   ships with `watane-dev`, pinned by a compiled-in `Cargo.lock`; the first
   set is `wit-bindgen`, `serde`, `serde_json`.
4. **The form of a contract test file** (spec §9, step 1): JSON, 8.1.
5. **A local provider has no location.** pkg's `deps.json` maps a slug to a
   publisher or `null`; `serve` and `install` must still build the local
   provider. Proposal: dev keeps the folder in its own `.watane-dev.json`,
   outside every package.
6. **The preview token is only in the ready line**, but a second `serve`
   must reuse the running preview. Resolved: dev keeps the ready line in
   its cache with mode 0600. The preview holds no participant data (W5), so
   this is within spec §6 "not protected: another program of the same user".
7. **F-PUB-4 "where the maker agrees"**: proposal: `publish` includes the
   source unless `--no-source`; the consent view shows it, and the
   confirmation is the agreement.
8. **Where journey tests live** (spec §9): J1 in `dev/tests/`, driving the
   real programs (app proposes the same).
9. **Wasmtime in dev**: spec §2 lists `dev` → `pkg`, `host` only. dev uses
   the `wasmtime` crate directly for unit tests. Proposal: a library, not a
   subsystem, so allowed; the same version as `host`.
10. **One fact in one place for mod authors**: the `watane.js` API and the
    value encoding belong to `host`, but the agent reads them in the
    template's `AGENTS.md`. Proposal: `host` exports a `GUIDE` text that the
    template embeds; until then the template points to host's table and a
    J1 test catches drift.
11. **Contract fakes are constant** (host `Fakes`): a fake cannot fail or
    answer by argument. Proposal: enough for step 1; revisit when a maker
    needs it.

12. **Pending dependency edits after `add`** (S11-3, dev): pkg rejects an
    unused provider until the agent pastes its import or subscription line.
    Traverse `Deps::read` before validating worlds, and check the proposed
    cycle before reading the provider as a `Mod`. This preserves the fixed
    pkg interface and reports DEV-S-26 without modifying either folder.
13. **The fork of `new --from`** (S40, step 6): the sketch ran
    `gh repo fork` in `new --from`. Resolved with the human: `new --from`
    only clones and checks (10.4.2), so nothing unverified reaches GitHub;
    the GitHub fork is made at the derived mod's first `publish --push`
    (the forks API, not `gh repo fork`, which renames an existing fork),
    on a branch `watane` that becomes the fork's default (no push meets
    the fork's `main`), with a new repository and joined history as the
    fallback (one fork per account, an upstream gone or not on GitHub).
    Tags are ReleaseRefs, because a fork shares its upstream's tags.
14. **The distribution must pack the fakes** (step 11): a maker's preview
    needs `fake-claude`, found beside `watane-dev` (9.1), so the release of
    `watane-dev` must hold it, and `scripted-responses` for tests of makers.
    `install/` builds and packs the release; dev does not edit it. Proposal:
    its build uses `--no-default-features --features fake-claude` (1.1) and
    packs both programs beside `watane-dev`. Until then `serve` warns
    `preview.fake_claude_missing`.
15. **Scripted OpenAI in development previews** (decided, S114, option a):
    `serve` starts the S111 `scripted-responses` program through the host's
    separate preview setting (host 19.9). Release hosts and the app's real
    home have no access to the setting. Tests can still spawn the standalone
    program and use the debug-only test routing hook. Subsystems do not link `watane-dev`.
16. **How the host trusts the fake** (step 11): `https-stream` connects to
    `api.openai.com` and to the judge's origin over TLS, and a preview must
    run `fake-claude` in place of `claude`. Decided in host 19.9: the host's
    debug-only `Host::set_test_net` hook (never in a release) maps the
    two names to the addresses of `scripted-responses` and trusts its
    `ca_pem`; `Host::set_fake_claude` (`--fake-claude`) names the preview's
    program. dev holds no seam in the host's production path (14).
17. **The judge's wire shape** (step 11): the checked provider uses TypeSafe
    System One (agentic-harness TECHNICAL 10). The fake answers with a `noul`
    score for each scripted question in `answers`; the provider applies its
    thresholds to those scores (18.3).
18. **The fake's hook failure line** (step 11): the line that `claude`
    writes when a hook callback fails is not in any watane document. 18.2
    names the line `fake-claude` writes; a probe of stage B against the real
    `claude` confirms or corrects it.

