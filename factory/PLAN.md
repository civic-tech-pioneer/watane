# Plan

The deputy's state, and only the present (deputy skill, section 0): CI fails this file past 500
lines. History is in `factory/DONE.md`. Upkeep work is in GitHub issues labelled `upkeep` (with
`guard`, `core` or `polish`) and `flaky`. Deputy decisions past their veto window are written into
the spec that owns them.

## Slices

The main line: step 11, the agent layer; its next slice, JF1-1, is in flight in civic-tech-pioneer/watane-factory (its PLAN.md; routine `trig_0115fFChXSGujUeQtnujmzEk` 07:35 UTC, builder claude).
The human chose (2026-11-21, "the bridge") to build the agent layer next, driven by the collection's
product owner (watane-mods `/po`, `factory/config.toml` here; watane keeps its own foreman, agents,
check.sh and CI). The design lives in `watane-mods/agentic-harness/design/` (VISION, FUNCTIONAL,
TECHNICAL; N1 to N11 and R1 are the human's answers there). Its TECHNICAL 15 is the checklist of
watane changes the human accepted (N3); TECHNICAL 17 gives each stage its watane part and its
agentic-harness part. A stage's watane slice goes first; the agentic-harness slice that uses it
names the same interface in its sketch and fakes it until this one merges.

### S388 watane upkeep: DEV-F-24 warning, dev pins, lock and prose leftovers (upkeep lane)
Sketched 2026-12-05 08:20 UTC by Deputy Paper. Builder Claude, reviewer Codex. Upkeep: exempt from the size rule; no spec-check (upkeep). Protects: core (1, 2), polish (3, 4).
1. #422: when a mod exports a logic function that no contract step calls, `watane-dev`'s contract run warns and names the function; a test `..._dev_f_24` with `// DEV-F-24` above it fails when the warning is removed. DEV-F-24.
2. #415: the DEV-F-26 clause in `dev/tests/it/serve.rs` says only what the assertion checks (or the assertion checks every byte); the DEV-F-17 pin checks component import refusal at fixture level instead of a cold build, and still fails when refusal is removed. DEV-F-26, DEV-F-17.
3. #414: `Cargo.lock` and `workspace-hack/` re-resolved to the minimal set Wasmtime 48.0.11 needs (`cargo hakari generate`, never by hand); `pkg/TECHNICAL.md` names 48.0.11 and the lock's `wit-parser`/`wasmparser` version.
4. #418 P1.1 only: the app/TECHNICAL.md test-plan prose S375 changed reads right. The partial pins APP-F-1/11/53 stay as recorded limits.
- Touches: dev/src, dev/tests/it, Cargo.lock, workspace-hack/, pkg/TECHNICAL.md, app/TECHNICAL.md. Not host/ (S383) or net/ (S367). Interfaces: none change.
- PR body: Fixes #422, #415, #414; "Refs #418" unless the issue's other items are closed by a recorded limit.

### S383 watane upkeep: host ids pinned (upkeep lane)
Sketched 2026-12-05 05:45 UTC by Deputy Scissors. Upkeep slice (exempt from the size rule). Builder Claude (rule 3: S381 Claude, S382 Codex), reviewer Codex. Issue: #364 (core).
1. #364: each HOST-F id the issue lists is named by a test beside the assertion that checks it, in the `host_f_<n>` form, and the line above that test carries the id in the spec's own form (`// HOST-F-<n>`, or `// HOST-F-<n> (part): <what is checked; what is not>`), because `spec-trace.sh` reads only that form; a sibling test that covers the rest of a part id names it too. Each id with no behaviour behind it is listed in the PR body with why, not built (the deputy places it). Fixes #364.
2. The pin bar of S370 r1 holds: a pin is a test that can fail when the id's behaviour breaks (a rename alone is no pin), and no clause claims a check the test does not make. `spec-trace.sh --open` on the slice's head lists no HOST-F id.
- Touches: host/tests/ (names, comment lines, an assertion or a small test where a pin needs one), host/src only for a test seam, host/AGENTS.md (the trace form). Interfaces: none change. Not net/ (S367 held), not spec/ or any TECHNICAL.md beyond a test-plan citation.
- Leaves out: #370 (spec ids, the next pin slice), #418 (S375 polish).

### S367 watane net: a stale address that a wrong key answered is forgotten (#380, the human's narrowing)
Sketched 2026-12-04 17:10 UTC by Deputy Rock. Builder Codex (rule 3: S365 Codex, S366 Claude), reviewer Claude. Small on purpose: it is the narrowing the human chose for #380 ("It seems you took the right path here", Human answers 2026-12-04). It also guards main, because the gap behind it caused the #358 flake. No spec-check: the slice changes no interface or format. Touches: net/ only.
1. When a dial to a machine meets another node at one of its known addresses (the identity check fails), that address is dropped from the machine's `addrs` and from `book.json`. The next direct dial to the machine no longer meets the squatter. NET-F-27, the narrowing part.
2. `reach::a_stale_address_taken_by_another_node_does_not_stop_the_dial` is no longer ignored for the second dial: a second dial after the first one failed reaches the machine through its remaining paths. If the first dial still fails (iroh 1.4.1 sends to every known address), the test says so and names the limit.
3. An all-fail gives the cause and advice of net TECHNICAL 5.10, not TLS text. The early hello's cause text no longer says "or through the relay; turn on the DHT" when the relay was never tried.
- Leaves out: patching iroh (c), a second endpoint (d), and making the first dial succeed. Per the human, return to them only if the narrowing does not cure the flake.
- Constraints from #380's review history: no extra endpoint or connection, nothing registered at a relay under the node's key, and the bind IP unchanged.

## Suite time

Wall time of each subsystem's tests on `main` (`factory/README.md`, "Time and value"): the
default `cargo test` (budget 2 min) and `--include-ignored` (budget 10 min). From the main check
after each merge; under load, say so. A row over budget, or up more than 20% in one slice, makes
that subsystem's next slice a test-cost slice.

| Subsystem | Default | With ignored | Measured |
|---|---|---|---|
| app | 9 s; 95 s with `--features driver` | 79 s (11 slow, no front/real/vm; S90) | main `393ae6c` (MAIN PASS), integration binary, load ~10 to 17 |
| dev | 22 s | 283 s (46 slow, real `watane`) | main `393ae6c`; slow set at `e04b480` (S93), load ~10 |
| dist | 28 s | not measured | main `393ae6c` (MAIN PASS), integration binary, load ~10 to 17 |
| host | 11 s | not measured | main `393ae6c` (MAIN PASS), integration binary, load ~10 to 17 |
| install | 125 s (S94; cloud 8 s) | 483 s | main `b5e54ab`, Mac, integration binary, load ~6 to 11 |
| log | 7 s | not measured | main `393ae6c` (MAIN PASS), integration binary, load ~10 to 17 |
| net | 24 s | not measured | main `393ae6c` (MAIN PASS), integration binary, load ~10 to 17 |
| node | 16 s | not measured | main `393ae6c` (MAIN PASS), integration binary, load ~10 to 17 |
| pkg | 8 s | not measured | main `393ae6c` (MAIN PASS), integration binary, load ~10 to 17 |

## Waiting on the human


- **After release: Mac test v0.1.2 (non-blocking; Human answers 2026-11-30).** A full local Mac run with the real providers (real `claude`, Sign in with ChatGPT once S210 lands). Nothing waits on it; results become issues.

- **V8 writer busy share (S96).** One durable write per batch costs 24.5% writer busy at stage A's load
  (budget 10%, which S96 applies to the no-write run). Options: (a) keep "durable first" (19.6) and
  accept the write run's share as N4's price (rec: a kernel batch rarely writes); (b) group commits
  across batches (a host change, weaker per-batch durability). Undo: (a) none; (b) a host write path.

- (2026-11-21, from S95; none blocks stage A's A1) Six security questions in host/TECHNICAL 18, each
  with its options there: Q38 the consent key names no provider (`via`), blocks A3 (answered (b) by the human, 2026-11-24: Human answers); Q39 the Claude
  login token and loopback under the shell grant (probe V28; agentic-harness S1's V27 found a
  loopback proxy breach), blocks the shell grant in A2; Q40 sessions read each other's scratch and
  run folders, blocks A2's scratch work; Q41 symlinks past the deny rules (V29), blocks A2; Q42 login
  files the closed deny list misses under the shell grant; Q43 the content shape of `say` and a
  lookalike `/` (V30), blocks A2. Also Q37: requests ride the call chain, but writes commit per
  invoke (host Q3).

- (2026-11-20, from S93; not blocking) The build boundary: wit-bindgen, run by rustc during a
  mod build, opens an absolute `generate!`/include path the mod names (e.g. a macOS autofs
  `/net/<host>/...`) before dev's dep-info check rejects it. dev's own check no longer touches it.
  May a mod's build reach such a path at all? Options: (a) refuse absolute or outside paths in
  `generate!`/include by scanning the source before the build (recommended: cheap, no build
  starts; undo: drop the scan); (b) run the build with no read access outside the mod and the
  cache (sandbox-exec on macOS; strong, platform-specific); (c) accept it as a known limit (the
  maker's own machine, their own mod). PO leans (a).

- S16/S17: should the host mark some MCP tools read-only (`readOnlyHint`), so harnesses like Codex
  call them without an approval setting? Options: (a) no hint; the template `AGENTS.md` documents
  the approval line per harness; (b) a mod declares read-only functions (a new `mod.toml` or WIT
  convention) and the host passes the hint on. Recommendation: (a). The hint is the mod's own
  claim, so a mod could mark a write read-only to skip approval, and (b) adds a format. Cost to
  undo: (a) nothing; (b) a format change in pkg, host and dev. S17 built (a).

## Human answers
- 2026-12-05 ~08:45 UTC (via the sync session; the human: "Can we clear _ALL_ the gates please", each as recommended): (1) P17 build slice (app-confirmed signing, S368 design #394): GO as designed, seam first (#399); next main-line slice, ahead of upkeep. (2) Folder-grant build slice (S372 design #401): GO as designed, #409 first incl. per-folder byte+entry quota, after P17 so the codes stay [8] signing, [9] folder; design-independent tasks may run in parallel if files do not overlap. (3) NET-380 / S367 (#391): D, keep the known gap as on main; S367 parked as a known limit, its lane freed; one public issue on n0-computer/iroh asking for a per-remote forget-address / drop-path API (minimal facts only), linked on #380. (4) Jev key: the human pastes it into watane-app on ~/.watane; on "key is in", run the ST4/ST6 real-Jev deliberation round. (6) spec-trace.sh: fix in mboogerd/claude-plugin to read snake-form test ids (host_f_n, dist_f_n, inst_f_n, pkg_f_n, dev_f_n) and the logged misreads, with tests; merge on green. Main-line work goes first from now on; a new main-line human gate goes under Waiting on the human as Ahead at once.

- **2026-12-04 ~18:05 CET, the human (relayed by the sync session): the ST5 signing path is A.** "A: app-confirmed signing". P17 is a general call: any mod granted it asks the app for one signature over bytes it supplies. The person confirms in the app first, a purpose label keeps one use from passing as another, the key never reaches a mod, and the person's own public key can be read. This changes security row W13 ("Only `dist` signs..."), and the human decided that change. Asked without slots. Never ask again. Ledger: watane-mods#29.
- **2026-12-04 ~17:45 CET, the human (relayed by the sync session): S312 R2.2 folder grant is A.** "A should be the default indeed." The picker makes a new, empty folder for the mod, and the folder-grant follow-up goes ahead on A. A wider choice (B or C) can come later as an option that is off by default.
- **2026-12-04 ~17:45 CET, the human (relayed by the sync session): #380 gets the cheap narrowing.** "What's the action point? It seems you took the right path here." Drop an address that answered with the wrong key from `addrs` and from `book.json`. No iroh patch (c) and no second endpoint (d) for now. Come back only if the narrowing does not cure it.
- **2026-12-04 ~17:45 CET, the human (relayed by the sync session): ST5 needs no slots; slots stays parked.** "Ratings / Rankings / Deliberation _all_ are made to support multiple people and agents. You don't need slots for a use case of multiple people." On adopting slots: "No. Thanks. Not needed for now." ST5's several-people demo runs on rating, ranking or deliberation, and the ledger re-traces it without P19. The signing path (A, B or C) is still unanswered: the sync session asks it again, framed without slots, so no deputy asks it.
- **2026-12-03 ~08:00 CET, the human (in the sync session): the vault/gateway design #328 "Looks good to me".** Merged 07:00Z by the sync session (squash). The hold on judge-key and secret-handling work (2026-12-01 vault answer) is lifted: the vault and gateway are the design to build on. Ledger: collective-stack ST7.
- **2026-12-03 ~08:00 CET, the human: claude-plugin #24 (proportional security test before asking) and #25 (requirement trace) "Let's go".** Both merged 07:00Z (plugin 0.1.20; #25's version conflict with #24 resolved, spec-trace test passes).
- **2026-12-03 ~08:00 CET, the human, on the real-Jev probe: "It is stored in my environment variables"** (`TYPESAFE_API_KEY` on the Mac). The app does not read it: the key goes in the Judge key section of System One's manager page (app TECHNICAL 19.4), origin `https://api.typesafe.ai`, in the human's own app (`~/.watane`, no mods installed). Agents never type the key. The deputy installs System One in that app and tells the human when the section is there; the human pastes the key (e.g. after `printenv TYPESAFE_API_KEY | pbcopy`).

- **2026-12-03 ~08:00 CET, the human (in the sync session): ST5, several people, may start, as mods.** Asked "May a mod start the several-people work: a mod that carries signed statements, plus slots, which finds a group's common free times?": "Yes". On watane's part ("Watane's only job would be to let the person's signature travel through the interfaces untouched, without checking it. Does that match what you want?"): "Watane is really only the minimal shell with integration points to expose OS capabilities to mods that may build on top of that. My hope is that eventually Watane just exposes the filesystem, the network, processes, etc. and a module/package system to build on top of it with fine-grained grants to use particular capabilities. Then mods can use those capabilities, and enrich them for other mods to build on top of." So: V7 stands as written (watane does not carry statements); no host work W1 to W4 and no vision edit for V7. Carrying signed statements between people is a mod; slots is un-parked as its first demo. Signature checking is not the host's job (D-AUTH answer, 2026-12-01). The minimal-shell sentence sharpens "a narrow substrate" in VISION; a wording proposal, if any, goes to the human as a proposal only. attitudes Q2 (agent voices in the person's batch vs a delegated key) is not answered by this; it is traced with ST5. Ledger: collective-stack ST5.

- **2026-12-02 ~07:50 CET, the human (relayed by the sync session): vault #328 not ready to merge; more co-design.** "I'm considering splitting this into a vault and a gateway. The gateway would then do the credential injections by reading from the vault. The ideology then becomes that _very_ few apps should have access to the vault, and that most have enough by using the gateway. We should then be able to set a dependency in our mod on a gateway or vault, including a spec of what exact path/details you're requesting a grant to. Just some rapid high-level thoughts, we should dedicate a session on making this precise." The vault co-design session (local_14d21610) takes it up with the human; judge-key and secret work stays held. Ledger: collective-stack ST7.
- **2026-12-02 ~07:35 CET, the human (relayed by the sync session): watane v0.1.3 "approved".** Environment `release` approved on run 46800509561 (~06:34Z); v0.1.3 published with macOS and Linux archives. `test-linux-archive` is skipped on tag pushes by design (`if: github.event_name != 'push'`); it passed in the workflow_dispatch dry run 46796603503.
- **2026-12-02 ~07:35 CET, the human (relayed by the sync session): Drift house style for new mods (#322) "approved".** Merged 06:35Z.
- **2026-12-01 ~20:20 UTC, the human: mod gates may build on Linux.** "as long as the tests are still ran, and the releases still work on macOS, it's fine for me to build on linux". S267 ships a Linux build of the command-line programs; the factory-ci template then runs mod gates on `ubuntu-latest`.
- **2026-12-01 ~21:20 CET, the human (relayed by the sync session): #262 option 1.** "Yeah, that go with this. This is most likely the most user-friendly in what they expect. We can always narrow down the security later on as well." Allow the mach service `com.apple.TrustEvaluationAgent` in the shell grant's sandbox when `allowedDomains` is non-empty: S266.
- **2026-12-01 ~21:20 CET, the human: a vault mod, held for co-design.** "I think that we need an environment variable mod or some kind of secure configuration mod. Maybe that's more generic. This mod can come with policies of mapping who, which mods, and query what keys. So then we can inject environment variables as a particular key, And grant certain mods the privilege of querying that. Maybe this vault can be called 'vault'. Probably worth a session to co-design this one." The sync session co-designs it with the human; it may generalise the judge key (S241, D005). Sketch no further judge-key or secret-handling work until the vault design lands; slices in flight continue.
- **2026-12-01 ~19:55 UTC, the human (relayed by the sync session): #262 is not (a).** "This does deserve some research. I would like to be able to do web searches and web fetches, and HTTPS is almost universal for websites... do some research on what could be the root cause there. I make some proposals for how we could fix it in a way that is simple and doesn't weaken our security model too much. And by too much, I mean also with respect to what the user configures, right? If they want to have this kind of access, we should not prevent them from having that access. It's up to them." The sync session researches the root cause and brings proposals to the human; no #262 slice until then.

- **2026-12-01, the human (relayed by the sync session, to Deputy Rock): D005 narrowed; judges go through a Jev mod.** "Shouldn't this just have been handled by a judge capability with a WIT interface contract that we give a grant on?" and "I was thinking more in terms of a Jev mod, so that we didn't have to change the host than then other mods can be granted access to the Jev mod." So: a Jev mod (e.g. `mods:jev`, likely in agentic-harness beside the claude-code provider) is the only mod that holds the judge key (host account `judge`, host 19.4 unchanged) and exports a `judge` interface; consumers (deliberation now, later the checked claude-code provider) import `mods:jev/judge` with the existing `Call { interface, provider }` grant (pkg 4.5). Host unchanged. D005's `judge = true` mark stays, narrowed to the key-holding mod; S241 merges as built, the Jev mod being its non-Claude case. The collective-stack ledger (C7, D10, P11, a new Jev-mod part with its public `judge` WIT contract, Door C) is reworked by decompose.

- **2026-12-01 ~12:25 UTC, the human (relayed by the sync session): the real Sign in with ChatGPT on the Mac succeeded** ("signed in, settings shows my account"), on main 19698a53 (with S238), home ~/.watane. S210 outcome 5's sign-in half is done; the deputy runs the one real `openai` stream reply as its Mac probe. Unblocks watane-factory JF1-3's real review run.

- **2026-11-30, the human (to Deputy Scissors): Q39 (b) and Q42 turned into an allowlist** (host TECHNICAL 19.3, the shell grant). Q39: "Let's go with B": never pass `CLAUDE_CODE_OAUTH_TOKEN` to a `claude-code-shell` start; `claude` uses its own stored login, which the protected reads already deny to its tools. Q42: "I would turn this around. We should have a whitelist for what a shell can access, which by default should be like a workspace folder or so." So a shell-grant session reads the participant's files only in an allowlist, by default its workspace folders, in place of a closed deny list (the system and toolchain paths a command needs to run are not the participant's files). V27 (agentic-harness, same day): no host egress component; the participant's network allowlist is hers to get right. Undo: the allowlist back to the deny list; pass the token again.

- **2026-11-30, the human: SIWC-PATH (a).** Sign in with ChatGPT may use OpenAI's fixed callback path `/auth/callback` (and a fixed port for the first registration) in place of app 19.1's 16 random path bytes; PKCE (S256), `state` and `nonce` stay. Undo: one constant.

- **2026-11-30, the human (via the sync session): after each release, a full local Mac test with the real providers**, "but it shouldn't block anything from making further progress". It goes on the list as a non-blocking item; its results are collected whenever it has run. No slice, merge or release waits for it. First one: v0.1.2.

- 2026-11-25, the human (to deputy-5), repeated 2026-11-30 ("I already told this. Please prevent this from popping up again"): **the judge is Jev.** Its key is `TYPESAFE_API_KEY` on the Mac only (never read into a context or log, never a GitHub or cloud secret); spending limits are set at Jev. Every check against the real judge is a deputy probe on the Mac; cloud teams use the scripted judge. Source: agentic-harness PLAN, Human answers. Never ask again.

- 2026-11-29 (via the human's sync session): **CI pin: option (b), a release.** PR #185 bumps watane to 0.1.1 (Fixes #78); once it merges, the sync session tags v0.1.1 and pushes the watane-mods template bump (branch `ci/watane-dev-v0.1.1`). No parallel release. watane-factory S176 resumes once the template is synced there. The rulesets of watane-factory and agentic-harness now allow `plan/*` pushes.

- 2026-11-28 (to Deputy Paper): **JF1-ADOPT, yes to both**: civic-tech-pioneer/watane-factory adopted into the collection (adopt.sh, c32ad56 there; a `[watane-factory]` row in the local watane-mods `projects.toml`), mod slug `factory`, signed with the human's own maker identity. watane-factory is in the Codex `watane` environment since 2026-11-28 ~07:44 UTC (Deputy Paper); its setup script does not install watane-dev (not yet asked). JF1-1 is in flight there (its own PLAN.md).

- 2026-11-28: **Codex runs on GPT-6 Sol, not GPT-6.2 Sol** ("this is the way forward"). OpenAI's Daybreak troubleshooting page: GPT-6.2 Sol and Astra stay on standard safeguards under Daybreak Blue; GPT-6 Sol and Luna get its reduced refusals. GPT-6.2 Sol withheld S162 r2 ("This content can't be shown"); the same brief on GPT-6 Sol came through (approve). Pick it in the composer's model picker before each dispatch. The factory's rule: mboogerd/claude-plugin, deputy 4c.

- 2026-11-27 (to Deputy Paper): STEP6-REPO, option (a), "feel free to do it in my stead": Deputy Paper made https://github.com/civic-tech-pioneer/watane-factory (public, main, README only) at 08:00 UTC. Publisher and mod identity not yet named. Evidence #56 closed.

- 2026-11-26: S120's Door H (where the factory mods live, `spec/design/factory/TECHNICAL.md` 5, first row): **one combined factory mod in one new repository**, W29 kept, "for now". Isolation of the foreman's authority comes from agentic-harness profile narrowing at stage F, not a second mod. The next factory design or build slice writes it into that row with spec-change and settles the "Planning and foreman split" Door C row to match.

- 2026-11-26: the Codex `watane` environment's secrets will not be rotated; never ask again. mboogerd/claude-plugin#6 (10-minute Codex timer) merged by the human.

- **2026-11-25, the human (to deputy-5): no test run in a cloud (CI or a cloud team) calls an external provider** (OpenAI, Jev or another judge, GitHub's API, any real service). Unit and integration tests use fakes: dev's scripted Responses server and scripted judge, fake `claude`, fake-watane. A check against a real provider is a deputy probe on the Mac (V7 on Jev). Checked 2026-11-25: no workflow in watane or agentic-harness passes a provider secret to a test.

- 2026-11-24 Codex Daybreak (authorized security work) is set up ("Done with daybreak"): security rounds go to Codex again; a round it withholds after this goes to the human.

- 2026-11-24 host 18 **Q38: (b)**, the human ("b is fine for q38"). A workspace or account consent is kept per (origin client, `via` = the provider's identity, folder or account); a new provider asks again. S103 built (b); its next answer round writes host 18 Q38 as decided by the human, 2026-11-24, and the 19.7 rows to match. agentic-harness TECHNICAL 8 already cites 19.7.

## Deputy decisions
- 2026-12-05 Scissors: S374 dispatched before its sketch PR (#407) merged, because that PR's own lint could not pass before S374; #407 closed, S374 recorded straight into DONE.
- 2026-12-05 Scissors: S372 cut at r3 (2/8, stalled): design merges as it stands; F3.1, P3.1 to P3.8 go to the folder-grant build slice's first task (#409); A3.1 and A3.2 accepted as recorded limits.
- 2026-12-05 Scissors: S371 merges after a merge of main with no re-review (its only blocking finding was the wasmtime lint); polish to #415.
- 2026-12-04 (Deputy Scissors, rung 1) S357 r3: the user-sim REJECTED line (HOST-F-59 comment clause only) graded polish as the lead did; merged on 0/6, polish #395. S357's scope cut to the #386 corrections and this branch's pins (Scissors' earlier ruling, PR comment 'Deputy ruling'): the ids still open stay in #361 #363 #364 #370.
- S322 (Scissors, 2026-12-04): #380 (stale-address dial, NET-F-27) cut at round 1; this was the fourth failed attempt at the same mechanism. Root cause: iroh 1.4.1 sends the first Initial to every known address, and no public API drops a path. Two tests stay ignored, and net 5.10 has a 'Known gap (#380)' paragraph. The next step (patch iroh, or a dial-only endpoint, plus dropping addresses that a wrong key answered) goes to the human. Undo: that slice.
- S317 CUT (Paper, 2026-12-03): fallback dial cut at review round 3 (three rounds in one mechanism). client.rs stays as on main, the stale-address guard is ignored, and the gap is in #380.
- S319 R1.1, R1.2, R2.2 accepted (Paper, 2026-12-03): the preview pid writer is not protected (spec 6); the manage.grant followed-keys case follows the A2 precedent (host 6.10); the pid reuse race needs a same-user attacker.

- 2026-12-01 (NARROWED by the human, see Human answers 2026-12-01 D005) (Deputy Paper, rung 2, Door C, [D005](decisions/D005-s241-judge-mark.md)): a mod declares a judge with a top-level `judge = true` in `mod.toml` (beside `main`), refused without `[http]`; no grant, no release-schema change; Claude Code providers keep the section. Codex and Claude agreed blind. Undo: cheap until marked mods are published. Narrowed: the mark only says "this mod keeps a judge key, show its key section"; it is for the key-holding judge mod (the Jev mod) and grants nothing; consumers import `mods:jev/judge` with a `Call` grant and never carry the mark.
- 2026-12-01 07:40 (Deputy Scissors, rung 1): a ChatGPT sign-in whose verified ID token carries no `chatgpt_plan_type` is kept, and Settings shows no plan; `sub` and every check of app 19.1 step 5 stay. Why: the human's real sign-in failed only on the missing plan, which is display only. Undo: require it again. Built by S238.
- 2026-12-01 06:19 (Deputy Scissors, S230 r2, rung 1): RISK 4 settled by the probe: all six egress variants refused in CI (Linux, macOS). Accepted R1.1 (the allowlist names a host, not port, SNI or Host; nothing reached the listener) and R1.2 (a half-close right after the sign-in callback waits for the timeout): both are existing behaviour, no check weakened, cheap to undo; spec lines via #286. The probe's late-arrival gap (adversary) is guard #285.
- 2026-12-01 05:10 (Deputy Paper, S229 r1, rung 1): accepted R1.2 (outgoing wire connections are not in the Gate's registry; data stays protected by the per-request check; same limit as net TECHNICAL 6 "Bounded work") and R1.3 (a long-lived anchor connection may close near list expiry and redials; availability only). Not accepted: R1.1, a removed gossip neighbour keeps receiving own-machine hints (net TECHNICAL 6 protects it): guard issue #281.
- 2026-12-01 03:43 (Deputy Paper, S226 r1 merge, rung 1): accepted: app/src/chatgpt.rs:874 can show the success page and save the account when a browser opener completes the callback and then returns a late error (needs both; app TECHNICAL 19.1). Not accepted: RISK 4's unprobed egress variants (no_proxy, SOCKS, plain http, IP literal, other SNI or port) to an unlisted host. They stay unrecorded and are probed first (#275, guard); a bypass, or recording them as Not protected, goes to the human. S226 changed no egress code, so the merge adds no exposure.
- 2026-11-30 23:45 (Deputy Rock, S220 r3 merge): accepted the reviewer's four proposed risks. A3.1: preapproved WebFetch hosts that Claude Code adds after 2.1.330 stay reachable until the host list and the CI pin are bumped. A3.2: Claude follows a `www.` redirect between hosts that are otherwise the same. A3.3: macOS hard links into the workspace are unproven, and the probe runs first in line (#267; a printed secret goes to the human). A3.4: there is no unlisted-curl probe yet (#267). The spec 6 and host 19.3 wording goes with #267. Polish #268.

- 2026-11-30 (Deputy Paper, S218 merge, rung 1): accepted (test-only, needs two losses together): the causes guards keep a test-chosen port with one bind retry, so a double loss stays possible; piped stderr is read after the child exits (doc comment says so). Undo: a port from the server itself.
- 2026-11-30 22:15 (Deputy Scissors, S220 CUT at r3): CI on 2f7be896 failed only `listed curl` on macOS (curl exit 60, certificate verification) while every refusal held, the same finding as F2.ci. Cut: refusals stay as built; HTTPS to a listed domain from a sandboxed command on macOS is a known limit in host 19.3 (#262); the macOS probe passes on reaching the host (http, or a certificate failure). No vision promise or security check is dropped. Undo: #262.
- 2026-11-30 (Deputy Paper, S220 r2 stalled, rung 1): `CLAUDE_CODE_EVAL_CONFINED` is dropped: in 2.1.330 it drops every settings-file allow and the sandbox domains. The promise stays (listed domains reached, every other host refused, preapproved ones included), by deny rules or another way; if none holds, the builder says so and the deputy takes it to the human. The probe must run the commands (host argv shape) and pass only on sandbox refusals; a macOS keychain read through the search list is probed and, if not refused, goes to the human. Accepted risk: other `~/.claude` folders the read block reopens (skills, rules, agents, commands, plugins), in spec TECHNICAL 6 Not protected beside Q42; `session-env` and `plugins/data` denied. Cut at r3 if still failing. Undo: the spec lines.
- 2026-11-30 (Deputy Rock, S220 r1 F1.1, rung 1): Claude Code's built-in preapproved WebFetch hosts pass without an allow rule, so the shell grant also denies each one not on the participant's allowlist (`WebFetch(domain:<h>)` deny, checked before the preapproved list), or turns the list off where Claude offers a setting; the CI probe fetches one preapproved host and must see it refused. The promise stays as written. Clause: S220 story, host 19.3. Undo: drop the deny rules and narrow the promise (the human's call).
- 2026-11-30 (Deputy Rock, agentic-harness S221 Q1, rung 1): a `claude-code-shell` start in the current chain is a session for `claude-session.say`, as host 19.3 and 19.6 write start, say and hand-off in one call. Undo: one `matches!` arm.
- 2026-11-30 (Deputy Rock, S220 BLOCKED, rung 1): the shell grant keeps `WebFetch` and `WebSearch` and its domain promise. `WebFetch` follows Claude Code's permission rules, not the sandbox: the host's `--settings=` allows `WebFetch(domain:<d>)` per allowlisted domain, and a run that never asks denies every other fetch. No bare deny, which would win over the allows. `WebSearch` runs on Anthropic's server-side backend and reaches no host from her machine. Clause: host 19.3 grants table, S220 story; V27 (no host egress component) holds. Undo: drop the two tools from the grants table row.

- 2026-11-29 (Deputy Scissors, S198 question, rung 1): #66's cache-sibling path stays open as a known limit. There is no source provenance (S198's sketch rules out a format change), and no guessed maker path. One known-limit line goes in dev TECHNICAL, and #66 stays open for that item. Clause: deputy skill 4, rulings narrow. Undo: a slice that stores provenance.

- 2026-11-29 (Deputy Scissors, S200 design spike, rung 1, each Door none): #104 is a known limit until PEERS D5 (dist Q12; log decision 14 records that a forget keeps the head and the fork rows; the option that deletes everything would weaken "Forks are found and kept" and is H). #99 is a known limit, with a line naming the receipt's home (install 3.4.2; rebasing the receipt is H, because a copied receipt could replace a person's own file, INST-S-35). #77: a vanished hidden name is skipped in read and pack (pkg 4.7 and 6.4; hidden content is never packed, and a name that is gone holds no link). Built as S201. Undo: the spec lines, and two match arms in pkg.
- 2026-11-30 (Deputy Paper, S200 #64, rung 2, Door C, for veto): in a preview home (mode from `home.json`), a successful install enables every mod in its `folders` (new, updated or unchanged), state kept, the enable persisted with `Host::enable`'s effects; mods outside the set keep their state; a failed install enables nothing; participant homes and manager `request-enable` unchanged. Accepted cost: a re-serve ends a disable of a supplied mod, providers included. Claude and Codex agreed blind; [D002](decisions/D002-preview-reenable.md). Undo: drop the preview rule and its tests. Built by S205.

- 2026-11-29 (Deputy Scissors, S197, rung 1): on agentic-harness#115, (c): the consent window keeps the exact grant first and #115 closes as not planned. A rewording built on S197 was breached twice by the adversary; the alternatives were a dist format rule or a visual-only defence, at the consent boundary (spec TECHNICAL 6), for a polish item. Clause: deputy skill 4, rulings narrow. Undo: a slice takes the dist rule and the two-element layout.
- 2026-11-29 (Deputy Paper, S196 r2, rung 1): the lead approved but user-sim REJECTED the `--push` lookup handover. The merge was held and only P2.1 went back (a merge needs user-sim ACCEPTED); P2.2 to P2.7 went to #211. Undo: none needed (fixed in 91f3d091).

- 2026-11-29 (Deputy Rock, S190 r1/r2, rung 1): accepted under one known-limit line in dev TECHNICAL 2.3: text mode does not escape Unicode format or bidi characters (R1.1), a name can wrap to look like a separate line in a terminal (R2.1), and a text rerun of a path or argument holding an escaped newline is not the same value; JSON keeps it exact (R1.2, R2.2). None adds a line, which is #201's outcome. Undo: escape Cf; `$'...'` quoting.
- 2026-11-29 (Deputy Rock, S193, rung 1): delivered as diagnostics only, from its sketch ("if the cause needs a macOS failure log, add the diagnostics"); #135 and #136 stay open, the 20-run outcome waived (no cloud runs the app tests on macOS). Undo: a cause-level fix after the next recurrence.
- 2026-11-29 (Deputy Scissors, rung 1): S185 merged with R2.1 accepted: a text-mode rerun can keep `--json` when prose before it holds an unbalanced quote; the command still runs correctly (format flag only; S185 protects polish). Recorded as #199. Undo: the red test in PR #195 r2.
- 2026-11-29 (Deputy Scissors, rung 1): #201, text output escapes control characters in mod-supplied text; JSON unchanged. Clause: dev TECHNICAL text-mode rule; the maker agent reads text output. Undo: drop the escape.

- 2026-11-29 (Deputy Rock, S185, rung 1): #89 keeps `internal` for a removal timeout; a busy-mod error code is a later interface slice (Door C), #89 stays open. S185 may touch `app/ui/app.js` for #90 only. Clause: the sketch's "no interface or error-code change". Undo: the interface slice.
- 2026-11-29 (Deputy Rock, S182 r1): accepted as out of scope (spec TECHNICAL 6, Not protected, same-user attacker): the installer's checksum "got" line can show control bytes from a locally replaced checksum tool. Undo: filter that line through show_err.
- 2026-11-29 (Deputy Scissors, S181 merge): accepted, each needing a scheduling race, two invalid inputs together, or a same-user attacker (spec TECHNICAL 6 "Not protected"): net light.rs single-flight test bounded by 3 s, not an exact signal; dev check's early return on a host-WIT link hides a second hidden-folder finding; dev check's metadata-to-open race. P1.1 filed as #182; #63 closed not planned. Undo: an exact test signal; collect both findings; open by handle.
- 2026-11-29 (Deputy Scissors, agentic-harness S180 r2, stalled): F2.2 fixed narrowly (held input dropped at every turn end); F2.1 accepted as a known limit (a Stop can leave one row "Allowed" after a short allow raced its ask; the call never runs), agentic-harness TECHNICAL 18.6. User-sim by source review (no watane-dev in the cloud). Undo: link a short decision to its ask.
- 2026-11-29 (Deputy Scissors, watane-factory S176 r3): accepted the transient transcript-read failure right after a reload (TECHNICAL 1.2); S176 held with no further rounds until the CI pin moves. Undo: retry the read.

- 2026-11-29 (Deputy Scissors, S177 merge): S177's two adversary RISK notes (raw tool stderr, unchecked SHA256SUMS field) need a checksum-matched release, outside the Install row's attacker: accepted as out of scope, hardening filed as #178. Undo: fix #178.

- 2026-11-29 (Deputy Rock, S172 r2): R2.1 and R2.2 accepted (a dev answers record left stale by a failed write, an interrupt or two concurrent `serve` runs: two unusual events, the maker the only actor); one line in dev TECHNICAL 18.4 or the five-line fix, in #167. Undo: the fix.

- 2026-11-29 (Deputy Rock, S175 r1): #104 out of the slice, left open (its fix needs a log `forget` API, against the sketch's "no interface change"). Accepted, each in log TECHNICAL 4.7 known limits: #94 Windows identity and store opened by path (same user, outside spec TECHNICAL 6); #117 note 3, a failed second restore clears the pending identity's marker (two unusual events); #117 note 1, a `MoveFileExW` misreport. Undo: handle-relative Windows FFI; restore the earlier marker row on a failed key write.

- 2026-11-29 (Deputy Rock, S172 r1): R1.1 accepted (`agent-access` gated on the slug `agent`, the spec's literal rule; every question still goes to Alice) and R1.2 accepted (reach and change text checked for length only; markup ruled out, the frame unaffected), each one line in host TECHNICAL 14 / 19.7, written by the builder. Undo: pin the kernel's publisher; narrow the text to printable plus newline.

- 2026-11-29 (Deputy Scissors, in the veto window, not yet reported in full): watane-factory S173 and S174 built by Claude against rule 3 (the Codex env has no watane-dev); S173's two accepted limits (#19); S174's user-sim by a Claude routine (ACCEPTED); agentic-harness S169: P1.4, R1.1 accepted then withdrawn at r2, the r3 cut (single-row fallback). Inherited from Deputy Paper, not yet written into specs: D001, S168's risks, S171's builder choice.

- 2026-11-29 (Deputy Scissors, S175 BLOCKED, rung 1): a copied or moved home does not rebase old absolute receipt and journal paths; the ownership rule stays, #99 stays open for a design of non-copyable ownership. Clause: the sketch's "no weaker check" and the install foreign-file protection. Undo: allow rebasing (a small code change plus a receipt migration).

- 2026-11-28 (Deputy Paper, S172 BLOCKED, rung 2, Door C): `caller.connection()` comes only from the page transport the call arrived on (one bidirectional page channel); `/call` without it keeps working with connection none; a reconnect needs a new lease. Codex and Claude chose this blind. Record `factory/decisions/D001-s172-page-connection-binding.md`. Undo: a later page API change.

- 2026-11-28 (Deputy Rock, from Scissors' handover): JF1-1 merged with user-sim `not run (environment)` (watane-factory PLAN; evidence civic-tech-pioneer/watane-factory#7); S165 r3 P3.4 LOG index waived; S166 #114 out of the slice (option B, agentic-harness PLAN). Cut: S164 #106 (needs a macOS probe). Undo: reopen as slices.

- 2026-12-04 Paper: the ids S350 reported as not built or partly pinned (DEV-F-4, -5, -17, -24, -26, INST-F-6, -23, PKG-F-25) stay in their open pin issues #362, #365, #369, which the trace counts as planned; a later watane upkeep slice tests or reports each. #386 holds the S350 r2 polish.

## Friction