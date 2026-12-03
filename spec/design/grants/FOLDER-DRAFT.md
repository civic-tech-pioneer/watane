# Folder grant — deferred draft

**Draft, not a contract: deferred from S312 to its own design slice after the human's Door H answer (R2.2).** Nothing below is proposed for merge into the active specs by S312. The snapshots preserve the design text as it stood at `7dabe725`; the next design slice may change it.

## Open review findings

- [F3.1](https://github.com/civic-tech-pioneer/watane/pull/360#issuecomment-7374920005): option A still permits a new folder under an existing project or configuration location; the Door H residual needs the full reach or a narrower root rule.
- [F3.2](https://github.com/civic-tech-pioneer/watane/pull/360#issuecomment-7374920005): the shared protected-root list is incomplete and missing protected paths need name checks.
- [F3.3](https://github.com/civic-tech-pioneer/watane/pull/360#issuecomment-7374920005): confirmed updates must preserve an existing binding unless explicitly withheld.
- [F3.4](https://github.com/civic-tech-pioneer/watane/pull/360#issuecomment-7374920005): define the picker command, ownership, approval payload and give-back route.
- [P3.2–P3.4 and folder part of P3.6](https://github.com/civic-tech-pioneer/watane/pull/360#issuecomment-7374920005): refusal words and cleanup; edge errors; WIT/host mapping types; manager withdrawal words.

**Candidate start from the lead:** the host makes each root itself under one fixed parent and keeps the path. No page or picker supplies a path. Test this against the human's Door H answer before treating it as a contract.

Accepted limits AR1’s folder half (the rename race), AR2, AR5 and AR6 belong to this deferred folder design. AR1’s `Http` half, AR3 and AR4 remain relevant to the network and followed-keys design in S312.

## Snapshot: proposal at 7dabe725

# P16 general host capabilities — S312 review round 2

Design record; `SPEC.diff` is the proposed contract change, not an applied rule. No code or statement format belongs to this slice. P17 signing remains separate. These are coarse capabilities: the host checks the grant and confinement; a mod decides what to do with the data.

## Decisions and consent

| Capability | Package and WIT | Plan, manager and withdrawal |
|---|---|---|
| Picked folder | Import `watane:host/picked-folder@0.1.0` yields `PickedFolder`. There is no `mod.toml` path. One folder per installed mod is chosen by the participant. | `Read, change and delete any file in one new folder made for this mod`; advise `Pick a folder made for this mod`. Show the resolved path before approval and in the manager. Withdrawal stops new access; bytes already read remain with the mod. Preview uses a disposable folder. |
| Network | Existing `[http] hosts` and `Http { host }` remain exactly as today. No new grant, bit, release tag, method check or migration. The existing grant permits every method host 19.4 accepts, including POST. | Change words to `Send data to {host} and receive from it; requests can carry your data there`. The manager uses the same words. Withdrawal keeps today's network cancellation behavior; sent data cannot be recalled. |
| Followed keys | Import `watane:host/followed-keys@0.1.0` yields `FollowedKeys`. No `mod.toml` field. | `Read the public keys and web locations of the channels you follow, including the publisher of each mod you installed. This tells it whom you follow and whose mods you use.` Manager uses the same words. Withdrawal stops new reads; previously read data remains. Preview gets fixture follows only, empty by default. |

The network wording is the P16 change: it makes the existing write authority visible. Existing `[1, host]` bytes, JSON, `Display`, `GrantLine.key`, `same_authority`, HTTP hooks, `https-stream` methods, grant approval and runtime behavior remain unchanged. A GET can carry data in URL, headers or body. No local-address protection is claimed: a granted hostname may resolve to loopback or LAN. No read-only grant is proposed; a later need can add one.

## Folder boundary and flow

The picker offers only `Make a folder for <mod>`: it creates a new empty directory strictly inside the user's home, never selects an existing directory. It rejects the user-home root, watane home and app account folders with their ancestors and descendants. One shared `ProtectedRoots` list owns the host 19.3 credential paths (`~/.claude`, `~/.codex`, `~/.ssh`, `~/.aws`, `~/.gnupg`, `~/.config/gh`, `~/.docker`, `~/.kube`, `~/Library/Keychains`) plus login and autostart folders (`~/Library/LaunchAgents`, `~/.config/autostart`, `~/.config/systemd`). It refuses overlap in either direction with another picked folder or a held workspace consent; workspace consent checks the converse. Compare resolved ancestors by file identity, not spelling, including both protected spellings. Recheck under the catalog lock when persisting a binding. A refusal says why and advises `Pick a folder made for this mod.` The host checks root identity at each reopen; identity reuse and bind mounts remain accepted AR5 and AR6 limits.

The app owns the picker. In app 6.3 the folder line starts unchecked, shows the advice and `Choose folder…`, and becomes checked only after a new empty root is made and its resolved path displayed. Change folder is available; Cancel leaves it unchecked. The 800 ms approve gate re-arms when the picker closes. App sends `FolderChoice` in `Answer::Approve { withhold, folders }`; host validates and stores it with the installed instance's grant. A missing choice withholds it. `Host::grant_folder` is the app-only give-back route. A manager may withdraw `PickedFolder` but cannot request it; the app's own grant view makes a new root. Withdrawal and removal erase the binding. An update of the same installed instance retains it while approved. CLI/API installs and a home without an app never default to a path. `InstalledMod` exposes the bound path to the native app; `manage.mods()` omits it.

The WIT and portable path grammar are in proposed host 6.11. `write` creates missing parents; `remove` takes a file or empty directory; `rename` refuses an existing target. Operations resolve below a held root with descriptor-relative no-follow opens; Windows rejects reparse points. Refuse hard-linked regular files (`nlink > 1`). A write uses a new temporary regular file with mode 0600, never inherits execute bits and atomically renames it. Open a leaf nonblocking and `fstat` it before reading, so a FIFO cannot block the host thread. Refuse special files. No raw WASI filesystem preopen is provided. An ungranted import uses the W9 stub and fails the whole call with `not_granted`. An already running operation may finish across withdrawal (AR1); a new operation is refused.

## Key source and exact disclosure

The app calls `Dist::followed()` and passes `(ChannelView.channel.to_string(), ChannelView.base)` as key and W31 location. The list includes explicit and derived follows; installing a release can add its publisher. It excludes the participant's own identity key, merely listed channels, and chosen indexes that are not followed. Compromised or forked followed channels remain in the list, marked `compromised: true` when `ChannelView.status` is `Compromised`; a public key and optional stored base are still exposed, but no statement is trusted or fetched for this call. The host checks `FollowedKeys` before and after the app snapshot. A missing app returns `no-app`; an empty list returns `[]`. Withdrawal and unfollow affect the next call. The list exposes a social graph and installed publisher inventory to the granted mod. A location may be absent, private or LAN.

## Security test (spec/TECHNICAL.md 6)

- **Yes, PickedFolder:** a hostile granted mod can read, overwrite and delete ordinary files in the chosen root, then keep or share what it read. Protected from direct folder operations: other roots, other mods' state, identity and account files, hard-link targets, symlinks, `..` and reparse escapes. **Pending the human (Door H):** a mod can plant git config, hooks or build scripts in its new folder. If the participant later runs a tool there, that code runs as the participant and can reach identity and account files. A granted provider can relay this authority to a caller through its own WIT interface; the caller's plan shows its `Call` grant, not the provider's folder grant.
- **Yes, Http:** a hostile mod granted a host can send data and change remote state using the existing methods. The named host may resolve to loopback or LAN and can forward data. Protected: ungranted hostnames under today's host checks. A provider with an HTTP grant may relay a caller's data.
- **Yes, FollowedKeys:** a hostile granted mod learns and may share the public key, base, compromised flag, social graph and installed publisher inventory. Protected: private identity material and channels not in `Dist::followed()`. A granted provider can relay the list to a caller.

These are Door H for folder and follow graph disclosure and Door C for two new WIT interfaces and grant tags. HTTP has no new grant format or runtime boundary. Accepted limits AR1–AR6 are explicit `Not protected` lines in the proposed section 6 patch.

## Build-slice contract tests

Two fixtures: `grants_holder` imports both new interfaces and has `[http] hosts = ["api.openai.com"]`; `grants_bystander` imports both but has grants withheld. A third `grants_relay` calls the holder and proves that a provider may relay data to a caller with only `Call`. The contract test `host::p16_two_fixture_contract` checks that the holder reaches the selected root, existing POST host and followed list, and the bystander reaches none of the new capabilities. `host::legacy_http_grant_post_still_allowed` pins a legacy `[1,"api.openai.com"]` release sending an account-backed POST through `https-stream`. `app::pick_inside_user_home_accepted`, `host::pick_ssh_refused`, `app::pick_overlapping_workspace_refused`, `host::write_drops_exec_bit`, `app::folder_line_unchecked_until_chosen`, `app::grant_give_picked_folder_binds`, `host::pick_ancestor_of_home_refused`, `app::overlapping_pick_refused`, `host::hardlink_write_does_not_change_outside`, `app::remove_forgets_folder`, `host::path_grammar`, `host::fifo_read_bounded`, `host::remove_root_refused`, `host::followed_keys_scope`, `host::folder_directory_semantics`, `app::followed_keys_includes_derived_follow`, `host::followed_keys_missing_base` and `dev::general_grants_preview` test the named edges. `pkg::general_grants` checks JSON, text, ordering, exact CBOR `[7]` and `[8]`, and unchanged `[1,host]` bytes. P17 owns the signature half of C9.

The network word change touches `app/src/words.rs` (`grant_line_bound` and `grant_short_bound`), `app/src/core.rs` (plan, `ModView.grants` and `offerGrants`, especially the assertion at line 1888), and `app/tests/it/gui_shell.rs`, `j4.rs`, `agent.rs`, and `look.rs`, plus `app/tests/support/consent_dom.mjs` and `manager_dom.mjs`. The build slice must update assertions of `Connect to {host}` in those callers and tests to the exact new sentence, including rendered plan and manager snapshots. There is no HTTP runtime behavior change.

## Alternatives and undo

A maker-specified path could steer a participant to a sensitive folder; adding one later needs a fresh consent review. A general WASI preopen would ease filesystem calls but weaken this design's checked path and revocation boundary; it requires a new proof. A separate read-only HTTP grant is deferred until a consumer needs it; it can be added under a new tag without changing `[1,host]`. A dist interface directly imported into host would invert the subsystem dependency; replacing the app's snapshot later leaves the mod WIT stable.

## Review round 1 disposition (historical; round 2 decisions above supersede the folder flow and field names)

- F1.1 — fixed in 5524fb6a: legacy `[1, host]` permits the same methods; the new consent sentence states it can send data. The affected callers and tests, including the legacy POST pin, are listed above.
- F1.2 — fixed in 5524fb6a: protected and overlapping roots are refused by file identity; hard-linked leaves are refused and writes replace by atomic rename.
- F1.3 — fixed in 5524fb6a: the HTTP line says requests can carry data; GET bodies remain allowed under the unchanged grant, and no local-address check is claimed. Disagree with `host::read_grant_get_with_body_refused`: there is no read-only grant in this slice.
- F1.4 — fixed in 5524fb6a: the app supplies `ChannelView.key` and `base`, including derived follows and compromised records; the words name the follow graph and installed publishers. Disagree with exclusion test; `app::followed_keys_includes_derived_follow` pins the chosen disclosure.
- F1.5 — fixed in 5524fb6a: manager WIT gains both new grants; no write bit exists; `request-grant(picked-folder)` opens the native picker and `mods()` does not expose its path.
- F1.6 — fixed in 5524fb6a through the F1.1 ruling: there is no additional network authority to withhold in part. Disagree with `host::withhold_write_keeps_read`, which assumes a new write grant.
- F1.7 — fixed in 5524fb6a: app picker and host binding ownership, approval order, cancellation, API/CLI absence, update and removal rules are specified.
- F1.8 — fixed in 5524fb6a: proposed section 6 states retained reads and provider relay; the third fixture tests relay.
- F1.9 — fixed in 5524fb6a: two new grant variants are appended with JSON, text, CBOR and 86-grant limit; HTTP encoding stays unchanged. `pkg::general_grants` must also update the existing S96 limit assertion from 84/85 to 86/87 and preserve old golden bytes. Disagree with the read/write duplicate test: no write tag exists.
- F1.10 — fixed in 5524fb6a: host 6.11 now gives WIT signatures, errors, a portable path grammar, reparse and special-file rules, and root removal refusal.
- AR1–AR4 — accepted as limits in 5524fb6a: all four appear under `Not protected` in the proposed spec 6 patch.

## Review round 2 disposition

- F2.1 — fixed in df5a2dfd: the new empty root is strictly inside the user home; the shared protected-root list, workspace overlap in both directions, and catalog-lock recheck are specified. The user's home and `/` are forbidden picks, not forbidden ancestors.
- F2.2 — fixed in df5a2dfd as the deputy's option A, pending the human's Door H call: a new empty directory reduces exposure to an existing project, the remaining planted-code route is named under `Not protected`, and writes create a 0600 file without inherited execute bits.
- F2.3 — fixed in df5a2dfd: app owns the picker, `FolderChoice` rides approval or app-only give-back, the catalog and `InstalledMod` hold the binding, and app 6.3 and 17 define the unchecked line, gate, withdrawal and manager limit.
- F2.4 — fixed in df5a2dfd: `write` creates parents, `remove` takes an empty directory, `rename` refuses replacement, errors map to conditions, and an ungranted W9 call fails the whole call.
- F2.5 — fixed in df5a2dfd: the source maps `ChannelView.channel`, `base: Option<String>` and `status` into the WIT fields without inventing fields.
- F2.6 — fixed in df5a2dfd: preview root is outside its home; the fixture flag and setter are in host 2.1, 3.1 and 12.2, with dev wiring.
- AR5 and AR6 — accepted in df5a2dfd: root identity reuse and bind-mount aliasing are stated under `Not protected`.
- P2.1–P2.6 — addressed in df5a2dfd where applicable: pkg limit test, WIT list, kind names, caller list, placement, words, refusal messages, glyphs and Windows device names.

Checks for this design-only round: `git apply --check` passed; `factory/check.sh` for pkg passed; the app gate failed because this Linux environment lacks GLib development libraries; the two focused app DOM files passed under `node --test`. No implementation or existing test source changed.

## Snapshot: proposed spec diff at 7dabe725 (archival only)

```diff
--- a/spec/FUNCTIONAL.md
+++ b/spec/FUNCTIONAL.md
@@ -53,7 +53,7 @@
 - **F-MAKE-1** The maker tools create a complete mod from a template: a page, a logic part, its interface and its tests.
 - **F-MAKE-2** The maker tools check a mod against the watane constraints, build it and run its tests.
 - **F-MAKE-3** The tests include contract tests, which use a fake for each interface that the mod imports.
-- **F-MAKE-4** The maker tools run a mod in a preview. The preview runs the mod in the same host as an installed mod, with exactly the grants that the mod declares, except the Claude Code grants, the participant's accounts and the host's environment: the maker tools offer a fake `claude` instead (step 11, stage B), and a scripted OpenAI stream from stage D (`dev/TECHNICAL.md` question 15).
+- **F-MAKE-4** The maker tools run a mod in a preview. The preview runs the mod in the same host as an installed mod, with exactly the grants that the mod declares, except the Claude Code grants, the participant's accounts and the host's environment: the maker tools offer a fake `claude` instead (step 11, stage B), a disposable picked folder and fixture followed keys, and a scripted OpenAI stream from stage D (`dev/TECHNICAL.md` question 15).
 - **F-MAKE-5** Each command of the maker tools gives a result that a coding agent can read and act on.
 - **F-MAKE-6** The maker tools hold no key and need no account.
 
@@ -65,9 +65,12 @@
 - **F-RUN-4** The host isolates each page from the host and from other pages. A page calls only the logic part of its own mod.
 - **F-RUN-5** A mod calls an interface of another mod only if it declared the call and the participant granted it.
 - **F-RUN-6** The host delivers an event only to the mods that the participant granted the subscription. The sender does not choose or see its subscribers.
-- **F-RUN-7** The grant kinds are: private storage, network access to named hosts, calls to a named interface of a named provider, subscriptions to the events and collects of a named provider, (step 10) the management of mods, and (step 11) starting Claude Code, with or without programs and the web, and (vault) reading the host's environment variables whose names start with a stated prefix.
+- **F-RUN-7** The grant kinds are: private storage, network access to named hosts (including sending data), a participant-picked folder, a read of followed channels' public keys and locations, calls to a named interface of a named provider, subscriptions to the events and collects of a named provider, (step 10) the management of mods, and (step 11) starting Claude Code, with or without programs and the web, and (vault) reading the host's environment variables whose names start with a stated prefix.
 - **F-RUN-8** Each mod has private state. A failed call changes no state.
 - **F-RUN-9** A mod can collect: the host asks each mod that the participant granted the subscription and gives the asking mod all their answers in one list. The asking mod does not choose or see who answered. An answer that fails is left out and does not fail the collect, unless it uses up the time or the fuel of the whole call. (step 9)
+- **F-RUN-10** With its grant a mod reads, changes and deletes files below one folder the participant picked; withdrawal stops new access, though data already read stays with the mod. A preview gets a disposable folder.
+- **F-RUN-11** A network grant permits a mod to send data to and receive data from its named host, under the host's method and destination checks. The plan and manager say so.
+- **F-RUN-12** With its grant a mod reads and may share the public keys and locations of followed channels, including derived follows of installed publishers. Withdrawal stops new reads, not retention of data already read. A preview gets fixture follows only.
 
 ### 2.3 Install (step 2)
 
--- a/spec/TECHNICAL.md
+++ b/spec/TECHNICAL.md
@@ -98,6 +98,8 @@
 | export an interface of another package | a subscription to those events and collects of that provider |
 | import an interface of its own package | none: these are the events and collects that the mod sends |
 | import `watane:host/caller` | none: always present |
+| import `watane:host/picked-folder` (P16) | `PickedFolder`; path chosen by participant, absent from package |
+| import `watane:host/followed-keys` (P16) | `FollowedKeys`; followed public keys, locations and compromised flags |
 | import `watane:host/manage` (step 10) | the management of mods (W35) |
 | import `watane:host/claude-code` (step 11) | `ClaudeCode`: start Claude Code to read and change files in folders the participant chose (W38) |
 | import `watane:host/claude-code-shell` (step 11) | `ClaudeCodeShell`: also run programs and use the web, inside Claude's sandbox (W38) |
@@ -152,6 +154,8 @@
   who: func() -> string;
   identity: func() -> string;  // step 11: <publisher>/<slug>, local/<slug>, page or agent:<handle-name> (host 19.1)
 }
+interface picked-folder { ... } // P16: signatures and path rules in host 6.11
+interface followed-keys { ... } // P16: signatures and key fields in host 6.11
 interface manage { ... }      // step 10 (W35): reads, reductions, requests; host 6.4, 6.10
 // step 11 (W38): streams, claude-types, claude-code, claude-code-shell, claude-session,
 // https-stream, agent-tools, timers; exports stream-sink, stream-producer, timer-sink
@@ -184,6 +188,7 @@
 - An import with no grant is linked to a stub. A call to it fails the
   whole call with the code `not_granted`, which the page shows. The mod
   itself still loads and runs its other calls.
+- `watane:host/picked-folder@0.1.0` and `watane:host/followed-keys@0.1.0` use W9 stubs when ungranted, so a call fails the whole chain with `not_granted`. With a live grant they reach the host. The folder has no WASI filesystem preopen; the keys get an app snapshot, not direct dist access.
 - The base WASI interfaces are linked with nothing behind them: no
   directory, no environment variable and no socket.
 
@@ -222,6 +227,9 @@
 |---|---|---|
 | Sandbox | The device and the host from a logic part | Wasmtime; fuel, memory and time limits for each call |
 | Linker | The host and other mods from an ungranted import | only granted imports reach a provider; the rest are stubs |
+| Picked folder (P16) | Other device files and other mods' state from a granted mod | app creates a new empty root strictly inside the user home, excluding protected folders and overlaps by file identity; host rechecks with the catalog write, confines operations, and writes a new 0600 file by temporary file and atomic rename. A mod may still plant files a participant later runs there (pending the human, Door H). |
+| Network grant | Other hostnames from a mod with an `Http` grant | the host checks scheme and exact hostname as host 6.8 and 19.4 specify; the grant permits data to be sent and remote state to change |
+| Followed keys (P16) | Follow graph and installed publisher inventory from ungranted mods | per-mod `FollowedKeys` check on each call; app provides only `Dist::followed()` public key, base and compromised flag; no private identity material (host 6.11) |
 | Origin | The host and other mods from a page | one origin for each mod; a strict content policy; `/call` accepts only the exact origin |
 | Broker | Mods from each other | the caller comes from the transport, never from the request; a grant check at each call and at each answer of a collect; no cycles of call and collect links |
 | Toolset | Mods and the participant from an agent | only the calls of the toolset; a token for each run; no request with an `Origin` header |
@@ -252,6 +260,14 @@
 domain-safety preflight, regardless of the participant's list.
 
 Not protected in the first version:
+- P16: data a granted mod already read stays with it after withdrawal. A provider with a grant may relay folder bytes or followed keys to a caller whose own plan shows only the `Call` grant; a network provider may send the caller's data.
+- P16 AR1: a read or `wasi:http` body already under way may finish after withdrawal; a race remains between the final folder check and atomic rename. New operations are refused.
+- P16 AR2 (Sandbox): a FUSE or network mount inside a picked folder can block; the build slice defines byte and operation limits in host 6.11.
+- P16 AR3 (beside host 19.4 judge loopback limit): a granted network hostname can resolve to loopback or LAN; the existing checks do not block these addresses.
+- P16 AR4 (FollowedKeys): a stored followed-channel base may itself be private or LAN; the list shares it with the granted mod.
+- P16 (pending the human, Door H): a granted mod can plant git config, hooks or build scripts in its new folder. If the participant later runs a tool there, that code runs as the participant and may reach identity and account files.
+- P16 AR5 (PickedFolder): after deletion a filesystem may reuse a `(dev, inode)` root identity; Alice or another local program must cause this.
+- P16 AR6 (PickedFolder): a root or user mount can bind protected files beneath an allowed root; the host does not detect every bind alias.
 - the maker's own binary can write a false ready line during a local preview;
   that binary is part of the maker's trusted tools;
 - before an agent session is initialized, stopping during a consent wait can
@@ -354,6 +370,7 @@
 | W36 | **Main mod**: at start the app opens the main mod, else its manager (F-APP-1, F-APP-7). The choice is the participant's and lives in the app's part of the home; the host knows nothing of it. A mod proposes itself with `main = true` in `mod.toml` (pkg 4.2), and only a mod with a page may; the app takes the proposal at install when no main mod is set. A shell is a mod like any other: there is no application level above mods. |
 | W38 | **The agent layer** (step 11; agentic-harness TECHNICAL, N3 accepted 2026-11-20): mods run agent sessions on the participant's own Claude or ChatGPT plan. It is a layer of mods on the host: the kernel `mods:agent` and the two providers `mods:claude-code` (unchecked, and checked by a judge) live in their own repositories. watane gives them the host interfaces of host 19 (streams, the launch of `claude`, HTTPS streams with accounts, agent tools, requests and timers, consents, errors), the two grants `ClaudeCode` and `ClaudeCodeShell` of pkg 5.1, the app's accounts and consents of app 19, and dev's fakes of dev 18 (the binary `fake-claude`, the test server `ScriptedResponses` with its judge origin). Consents (workspace, account `openai`, toolset) are kept by the host with the grants, per origin client, and withdrawn like grants. The host reaches tokens, keys and the `claude` path only through the in-process trait `AccountSource` that the app implements; with no app, or no entry, it fails `no-app` or `no-account`. watane holds no key and runs no service. |
 | W39 | **The agent layer's boundary** (agentic-harness 14): a mod cannot widen `claude` past its launch, a failing check cannot let a tool run, no mod sees a credential that the app or the host holds, a token and a judge key go only to the endpoints they are bound to, a mod in the middle gains no authority (consent per origin client), a session is private to its owner, and the confirmation floor (F-AGENT-4) holds: no agent installs, grants or signs. The security row and its "Not protected" lines are in section 6. The host and app files that hold each property are named in agentic-harness 14; a slice that changes one gets the adversary step. |
+| W40 | **P16 general host capabilities (proposed):** `PickedFolder` and `FollowedKeys` are per-mod grants, visible at consent and withdrawable. The participant chooses the folder; the app supplies followed public keys, bases and compromised flags. The existing `Http` grant and its wire format keep their behavior, with words that say it can send data. The host interprets no statement format. |
 
 ## 8. Build order
 
--- a/pkg/TECHNICAL.md
+++ b/pkg/TECHNICAL.md
@@ -254,6 +254,8 @@
 |---|---|---|---|
 | import | `watane:host/state@0.1.0` | private storage | `Storage` |
 | import | `watane:host/caller@0.1.0` | the caller (`identity`, step 11, host 19) | none |
+| import | `watane:host/picked-folder@0.1.0` (P16) | one participant-picked folder, no path in mod.toml | `PickedFolder` |
+| import | `watane:host/followed-keys@0.1.0` (P16) | followed public keys, bases and compromised flags | `FollowedKeys` |
 | import | `watane:host/manage@0.1.0` (step 10) | the management of mods (W35; host 6.10); `World::manage` | `Manage` |
 | import | `watane:host/streams@0.1.0` (step 11) | open, push, close, cancel, hand off and resume a stream (host 19.2) | none |
 | import | `watane:host/claude-types@0.1.0` (step 11) | the types shared by the Claude Code interfaces (host 19.3, 19.8) | none |
@@ -470,6 +472,8 @@
     Manage,                                       // step 10 (W35): import watane:host/manage
     ClaudeCode,                                   // step 11 (W38): import watane:host/claude-code
     ClaudeCodeShell,                              // step 11 (W38): import watane:host/claude-code-shell
+    PickedFolder,                                 // P16: import watane:host/picked-folder
+    FollowedKeys,                                 // P16: import watane:host/followed-keys
 }
 ```
 
@@ -477,7 +481,7 @@
   and `interface.package() == provider.slug`. `Deserialize` checks it
   (through a private `RawGrant`, whose `rename_all` is the same).
 - Order: `Storage`, `Http`, `Call`, `Subscribe`, `Manage`, `ClaudeCode`,
-  `ClaudeCodeShell`; then host or interface text; then publisher, with local
+  `ClaudeCodeShell`, `PickedFolder`, `FollowedKeys`; then host or interface text; then publisher, with local
   first. The new variants are last, in that order, so every grant list that
   a release of an earlier step carries keeps its order and its bytes.
 - JSON form, one per kind:
@@ -489,10 +493,11 @@
   `{"kind":"claude-code"}` and `{"kind":"claude-code-shell"}` (step 11; the
   serde attribute is `rename_all = "kebab-case"`, which gives the older kinds
   the same text as `lowercase` did and these two their hyphen).
+- P16 JSON forms: `{"kind":"picked-folder"}` and `{"kind":"followed-keys"}`; the stable `GrantLine.key` uses their `Display` text. The existing `Http { host }` JSON stays unchanged.
 - Text form (`Display`, for logs and errors, not consent words):
   `storage`, `http <host>`, `call <interface> from <provider>`,
   `subscribe <interface> from <provider>`, `manage` (step 10), `claude-code` and
-  `claude-code-shell` (step 11).
+  `claude-code-shell` (step 11), `picked-folder` and `followed-keys` (P16).
 - (step 4) `Grant::same_authority(&self, other) -> bool`: equal after
   removing the `@<version>` of the interface. `host` uses it for F-INST-7.
 
@@ -716,6 +721,8 @@
         / [4]                                    ; step 10: Manage
         / [5]                                    ; step 11: ClaudeCode
         / [6]                                    ; step 11: ClaudeCodeShell
+        / [7]                                    ; P16: PickedFolder
+        / [8]                                    ; P16: FollowedKeys
 ```
 
 `Release::decode(bytes)` refuses: more than `MAX_RELEASE_BYTES`; anything
@@ -724,9 +731,9 @@
 offer or event whose package is not `mods:<slug>@<version>` of the
 release; a grant whose interface is not `mods:` of another slug; a `null`
 publisher in a grant (`ReleaseError::LocalProvider`); more than 32 offers,
-32 events or 84 grants (1 storage, 16 hosts, 32 calls, 32
-subscriptions and, from step 10, 1 manage, and from step 11, 1 each of
-`ClaudeCode` and `ClaudeCodeShell`); bytes that differ from `encode` of the result
+32 events or 86 grants (1 storage, 16 hosts, 32 calls, 32
+subscriptions, 1 manage, 1 each of `ClaudeCode` and `ClaudeCodeShell`,
+and 1 each of `PickedFolder` and `FollowedKeys`); bytes that differ from `encode` of the result
 (`ReleaseError::NotCanonical`, which also covers trailing bytes,
 indefinite lengths and long heads).
 
@@ -1005,7 +1012,7 @@
 | `grant_manage` (step 10) | A30: the world of A30 gives `World::manage` true and grants `[storage, manage]`; `{"kind":"manage"}` and the text `manage` both ways; `Manage` sorts after a `Subscribe`; `same_authority(Manage, Manage)`; A31: the release of a mod with `[storage, manage]` encodes its grants as `828100 8104` and decodes back; a release whose grants hold `[4]` before a `[3, ...]` is refused as not ascending | the table of 4.5; literal JSON, text and hex written by hand |
 | `grant_claude_code` (step 11) | A32 (each world also with a page and an export of its own, so it has a logic part, 4.6): a world that imports `watane:host/state@0.1.0`, `claude-code@0.1.0` and `claude-session@0.1.0` gives grants exactly `[storage, claude-code]`; one that imports `state`, `claude-code-shell@0.1.0` and `claude-types@0.1.0` gives `[storage, claude-code-shell]`; one that imports `state` and both gives both; `{"kind":"claude-code"}`, `{"kind":"claude-code-shell"}` and the texts `claude-code`, `claude-code-shell` both ways; `ClaudeCode` sorts after `Manage` and before `ClaudeCodeShell`; `same_authority` of each with itself, and not with the other | the table of 4.5; literal JSON and text written by hand |
 | `agent_layer_world` (step 11) | A33 (each world with a page and an export of its own, as A32, except where noted): one world importing `state`, `streams`, `claude-types`, `claude-session`, `agent-tools`, `timers` and `caller` and exporting `stream-sink`, `stream-producer` and `timer-sink` has grants exactly `[storage]` and no `Call`; a world importing `state` and `https-stream` with `[http] hosts = ["api.openai.com"]` has grants `[storage, http api.openai.com]`; the same with no hosts is refused with rule `http`; hosts listed and no `https-stream` or `outgoing-handler` import is refused with rule `http`; an export of `watane:host/state@0.1.0` or of `watane:host/timers@0.1.0` is refused with rule `export`; an import of `watane:host/unknown@0.1.0` is refused with rule `import`; a world with no page and no export of its own whose only exports are `stream-sink` and `timer-sink` has `World::host_exports` of those two, a logic part and no `parts` violation, and the same world with no export at all and no page is refused with rule `parts` | the table of 4.5; literal worlds |
-| `release_agent_grants` (step 11) | A34: the grants `[storage, claude-code, claude-code-shell]` encode as `83 8100 8105 8106` and decode back; `[manage, claude-code]` as `82 8104 8105`; a body with `[6]` before `[5]` or with `[5]` twice is refused as not ascending; 84 grants are accepted and 85 refused; `release_golden` and the hex of 7.3 are unchanged | hand-written hex |
+| `release_agent_grants` (step 11) | A34: the grants `[storage, claude-code, claude-code-shell]` encode as `83 8100 8105 8106` and decode back; `[manage, claude-code]` as `82 8104 8105`; a body with `[6]` before `[5]` or with `[5]` twice is refused as not ascending; 86 grants are accepted and 87 refused; `release_golden` and the hex of 7.3 are unchanged | hand-written hex |
 | `mod_toml_main` (W36) | A28, A29: `main = true` with a page gives `Mod::main()` true; absent gives false; `main = "yes"` and `main = true` without `ui/index.html` give the exact messages of 4.2 | literal texts |
 | `mod_toml_judge` (S241) | `judge = true` with `[http] hosts` gives `Mod::judge()` true; absent and `judge = false` give false; `judge = "yes"` and `judge = true` without `[http]` give the exact messages of 4.2, rule `mod-toml`, file `mod.toml`; `release_golden` and every existing golden fixture are unchanged (the release schema has no field for the mark) | literal texts |
 | `mod_toml_repository` (step 6) | accepted: `https://github.com/alice/reading-list`, `https://git.example.org:8443/a/b-c.d_e~f%20`, `https://h`, a 256-byte URL; refused, with the exact message of 4.2: `http://github.com/a/b`, `https://user@github.com/a/b`, `https://user:pw@h/x`, `https://`, `https:///a`, a 257-byte URL, `https://h/a b`, `https://h/a?b=c`, `https://h/#x`, a non-string value; `Mod::repository()` gives the text back; a package of a mod with `repository` unpacks and reads it back | literal texts |
--- a/host/TECHNICAL.md
+++ b/host/TECHNICAL.md
@@ -151,6 +151,8 @@
     pub fn remove(&self, local: &LocalName, delete_data: bool) -> Result<(), HostError>;
     pub fn grant(&self, local: &LocalName, grant: &Grant) -> Result<(), HostError>;   // only a declared grant
     pub fn revoke(&self, local: &LocalName, grant: &Grant) -> Result<(), HostError>;
+    pub fn grant_folder(&self, local: &LocalName, choice: FolderChoice) -> Result<(), HostError>; // app only; validates under catalog lock
+    pub fn set_followed_keys_fixture(&self, path: &Path) -> Result<(), HostError>; // preview only
     // step 11 (19.4, 19.7, 19.9)
     pub fn withdraw_consent(&self, local: &LocalName, consent: &Consent) -> Result<(), HostError>;
     pub fn account_changed(&self, account: &Account);
@@ -356,6 +358,7 @@
     pub grants: Vec<GrantState>, pub links: Vec<LinkView>, pub error: Option<String>,
     #[serde(default)]
     pub binds: Vec<Bind>,         // step 5 (4.5); [] when none
+    #[serde(default)] pub picked_folder: Option<PathBuf>, // native app view only; omitted by manage.mods()
 }
 pub struct GrantState { pub grant: Grant, pub granted: bool }
 pub struct LinkView {
@@ -547,6 +550,7 @@
 6. Start the epoch ticker (6.3), the stream worker (19.2) and the timer worker
    (19.6).
 
+P16 preview: `home.json` remains `{ "watane_home": 1, "mode": "preview" }`. The disposable picked root is a sibling temporary directory outside the preview home, held by the preview process and removed on stop. `--followed-keys <file>` supplies only fixture JSON to `Host::set_followed_keys_fixture`; it does not change `home.json`.
 ### 3.2 Local name grammar
 
 ```abnf
@@ -579,6 +583,7 @@
       "release": null,
       "enabled": true,
       "grants": [{"grant": <Grant>, "granted": true}],
+      "picked_folder": null,
       "consents": [{"kind": "workspace", "folder": "/Users/a/code"}],
       "links": [{"kind": "call", "interface": "mods:shelf/items@0.1.0",
                  "provider": "shelf", "provider_interface": "mods:shelf/items@0.1.0"}],
@@ -605,6 +610,7 @@
 `installed.json.tmp`, `sync_all`, rename over `installed.json`, sync the
 directory. `generation` increases by one on each write.
 
+P16: `picked_folder` is `null` or `{ "path": "<resolved absolute path>", "identity": { "volume": "<stable id>", "file": "<stable id>" } }` in `installed.json`, serde default `null`. The host keeps the root identity with the installed instance and erases it on withdrawal or removal. It validates it under the same catalog lock before saving a grant. `InstalledMod.picked_folder` returns the path to the native app; the manager WIT omits it.
 ## 4. Catalog
 
 ### 4.1 Identity
@@ -921,7 +927,7 @@
 interface manage {
   /// A grant as pkg names it. `provider` is "<publisher key>/<slug>" or "local/<slug>".
   record provided { %interface: string, provider: string }
-  variant grant { storage, http(string), call(provided), subscribe(provided), manage, claude-code, claude-code-shell }
+  variant grant { storage, http(string), call(provided), subscribe(provided), manage, claude-code, claude-code-shell, picked-folder, followed-keys }
   record grant-state { grant: grant, granted: bool }
   enum link-kind { call, subscribe }
   /// `provider` is the local name of the linked mod; none while unbound.
@@ -938,7 +944,8 @@
   record failure { code: string, message: string }
   variant request-state { pending, approved, denied, failed(string) }
 
-  /// Every installed mod, by local name.
+  /// Every installed mod, by local name. `grants` shows picked-folder authority,
+  /// never its private selected path to another managing mod.
   mods: func() -> list<mod-info>;
   /// Make things do less, at once.
   disable: func(local: string) -> result<_, failure>;
@@ -1125,6 +1132,7 @@
 `result<u32, string>` (`_` for no payload), `record { a: u32, b: string }`,
 `variant { a, b(u32) }`, `enum { a, b }`, `flags { a, b }`.
 
+P16: a manager may withdraw `PickedFolder` or `FollowedKeys`. `request-grant(picked-folder)` fails `not_declared` for this request kind: only the app's own consent view can create its empty root. The manager never supplies a path or sees the binding through `mods()`.
 ### 6.10 Manage (step 10)
 
 The interface `watane:host/manage` (6.4) is the grant `Manage` (W35,
@@ -1237,6 +1245,33 @@
 the file fakes it. Each reduction, `open-page` and request is recorded in
 `Outcome.manages` as a `ManageRecord`, in call order; reads are not
 recorded. A failed call records none.
+
+### 6.11 General capabilities (P16, proposed)
+
+`PickedFolder` binds one new empty directory made by the app for this installed instance. `Confirm::install` returns `Answer::Approve { withhold, folders }`, where `folders: Vec<FolderChoice>` and `FolderChoice { local: LocalName, grant: PickedFolder, path: PathBuf, identity: FileIdentity }`. App alone creates the directory through its native picker; the host validates and persists it atomically with the approved grant. `Host::grant_folder(local, choice)` is the app-only path to give it back. `Host::grant(local, &PickedFolder)` refuses without a choice. `Confirm::pick_folder` and `FolderPicker` are not used. No app, cancellation or an unchecked line withholds the grant. An update of the same installed instance retains the binding while granted; withdrawal and removal delete it. `InstalledMod.picked_folder: Option<PathBuf>` exposes the resolved path to the native app, while `manage.mods()` omits it.
+
+A valid new root is strictly inside the participant's user home, never the home itself. Shared `ProtectedRoots` owns the host 19.3 credential list in one place, extended by `~/Library/LaunchAgents`, `~/.config/autostart`, `~/.config/systemd` and login startup folders; both 19.3 workspace consent and picked-folder consent use it. Reject the watane home and app account directories and any ancestor or descendant of them, but the user's home and `/` are forbidden as picks rather than forbidden ancestors. Reject any overlap in either direction with another mod's picked root or any held 19.7 workspace consent; workspace consent performs the converse check. Canonical and original protected spellings are checked by file identity (`dev, inode` on Unix, volume and file ID on Windows), including symlink aliases. Recheck all roots and overlaps under the catalog lock in the same transaction that persists the choice, so concurrent approvals cannot both claim an overlap. Reopen checks the saved identity. A renamed or replaced root fails closed subject to AR5 and AR6 in spec 6.
+
+```wit
+interface picked-folder {
+  enum error { bad-path, outside-root, not-found, not-regular, too-large, exists, not-empty, io }
+  record entry { name: string, directory: bool, size: u64 }
+  list: func(path: string) -> result<list<entry>, error>;
+  read: func(path: string) -> result<list<u8>, error>;
+  write: func(path: string, bytes: list<u8>) -> result<_, error>;
+  remove: func(path: string) -> result<_, error>;
+  rename: func(from: string, to: string) -> result<_, error>;
+}
+interface followed-keys {
+  enum error { no-app, unavailable }
+  record followed-key { key: string, location: option<string>, compromised: bool }
+  list: func() -> result<list<followed-key>, error>;
+}
+```
+
+A folder path is `/`-separated UTF-8 components, 1..=255 bytes each, total at most 4096 bytes; `list("")` alone names the root. Other empty paths, `.`, `..`, leading or trailing slash, repeated slash, backslash, colon, NUL, control characters, trailing space or dot, and Windows device names (case-insensitive `CON`, `PRN`, `AUX`, `NUL`, `CONIN$`, `CONOUT$`, `CLOCK$`, `COM1`–`COM9`, `LPT1`–`LPT9` and superscript `COM¹`–`COM³` / `LPT¹`–`LPT³`, including extensions) are `bad-path` before I/O. `remove` and `rename` never name the root. Every component uses descriptor-relative no-follow resolution; refuse symlinks, junctions and other reparse points. Open leaves nonblocking and `fstat` before read. `write` creates missing parent directories under the root, never follows links, creates its temporary file with mode 0600, and never inherits an existing file's mode or execute bits. It replaces only a regular target. `remove` takes a regular file or empty directory. `rename` may move a regular file or directory within the root, never replaces an existing target, and returns `exists` if one exists. Refuse regular files with `nlink > 1` for read, write, remove and rename. A directory can be listed or renamed but cannot be read as bytes. `bad-path` covers grammar and root-name violations before I/O; `outside-root` covers protected, overlapping, replaced or escaped roots, links and reparse points; `not-found` covers a missing source; `not-regular` covers FIFO, device, socket, directory passed to read/write or hard-linked regular file; `too-large` covers byte or entry limits; `exists` covers rename targets; `not-empty` covers removal of a nonempty directory; `io` covers other filesystem errors. An ungranted import uses the W9 stub and fails the whole call with `not_granted`, not a WIT error value. The build slice sets byte and listing limits. A revoked grant refuses new operations; an already running operation may finish (spec 6 AR1).
+
+The app provides `FollowedKeySource` over `Dist::followed()`: sorted `(ChannelView.channel.to_string(), ChannelView.base, matches!(ChannelView.status, Status::Compromised { .. }))` for records with `followed == true`, including `follow_derived`, not merely explicit follows. Do not fetch a channel for this call. Exclude own identity and non-followed index/listing records. Check the grant before and after the snapshot. No app yields `no-app`; an empty list yields `[]`. The selected `base` is the W31 location. A missing base yields `location: none`; a compromised record remains visible with `compromised: true`.
 
 ## 7. State
 
@@ -1817,7 +1852,7 @@
 pub enum Requester { App, LocalApi, Mod(LocalName) /* step 10: the manager that asked (6.10) */ }
 pub enum Answer {
     /// Install; leave these grants ungranted (by plan entry local name).
-    Approve { withhold: Vec<(LocalName, Grant)> },
+    Approve { withhold: Vec<(LocalName, Grant)>, folders: Vec<FolderChoice> }, // folders defaults empty for older confirms
     Deny,
 }
 
@@ -1861,11 +1896,12 @@
 A withheld grant that the entry does not declare is ignored. The host asks
 nothing for a plan that needs no confirmation.
 
+P16: `Answer::Approve` carries `folders: Vec<FolderChoice>` (default empty for older confirms). Each choice names an installed local and a `PickedFolder` grant; host validates it at catalog commit. A missing choice withholds that grant. The native app creates and shows the new empty directory before answering. `Host::grant_folder` is the only direct give-back API; generic `grant` refuses this kind.
 ### 12.2 The program
 
 ```text
 watane [--home <dir>] [--port <n>]
-watane --preview <dir> [--port <n>] [--install <folder>]... [--fake-claude <path>]
+watane --preview <dir> [--port <n>] [--install <folder>]... [--fake-claude <path>] [--followed-keys <file>]
     [--fake-profile-manager-answer allow|deny] [--fake-profile-access-answer allow|deny]
     [--fake-profile-change-answer allow|deny]
     [--scripted-openai <program> [--openai-script <file>]]
@@ -2498,7 +2534,7 @@
 Step 11 (19): from `pkg`, `Grant::ClaudeCode` and `Grant::ClaudeCodeShell`
 (text `claude-code`, `claude-code-shell`; JSON `{"kind":"claude-code"}`,
 `{"kind":"claude-code-shell"}`; ordered after `Manage`; release CBOR `[5]`
-and `[6]`; release grant limit 84) and `World` flags for the new imports and
+and `[6]`; release grant limit 86 after P16) and `World` flags for the new imports and
 the three exports, among them `World::host_exports` (pkg 4.5, 5.1, 7.2, 8).
 The annotations of 19.5 come from WIT doc comments only (pkg question 21):
 pkg adds no `[tools]` table. From `app`: `Confirm::consent` and
@@ -2506,7 +2542,9 @@
 the consent words, the consent view, Sign in with ChatGPT, the account files
 `<home>/app/accounts/openai.json` and
 `<home>/app/accounts/judge/<provider mod id>.json`, and the `claude` binary
-setting. From `dev` (18): the programs `fake-claude` and `scripted-responses` for tests
+setting. P16: app supplies `FolderChoice` in `Answer::Approve` or `Host::grant_folder`; host owns the binding. `FollowedKeySource` returns `(channel, optional base, compromised)` from `Dist::followed()`; no app yields `no-app` for a key read. Pkg appends `PickedFolder` and `FollowedKeys` with release tags `[7]` and `[8]`.
+
+From `dev` (18): the programs `fake-claude` and `scripted-responses` for tests
 (no watane crate links `watane-dev`, spec §2).
 
 From `app`: an implementation of `Confirm` (from step 10 with `manage`
@@ -3721,7 +3759,7 @@
   - Whether one session can read another's scratch or run folder is section
     18, Q40, still open. Mods see only ids, so moving the folders (Q40 b)
     changes no interface.
-- Picked workspace: canonical, symlinks resolved. Refused: `/`, the home
+- Picked workspace: canonical, symlinks resolved. The shared `ProtectedRoots` list is owned here and is also applied to P16 picked folders (6.11). A workspace consent also refuses overlap in either direction with a held picked-folder grant. Refused: `/`, the home
   folder, the watane home and its ancestors, `~/.claude`, `~/.codex`, `~/.ssh`,
   `~/.aws`, `~/.gnupg`, `~/.config/gh`, `~/.docker`, `~/.kube`,
   `~/Library/Keychains`, the run and scratch trees, and any folder inside one
--- a/app/TECHNICAL.md
+++ b/app/TECHNICAL.md
@@ -164,7 +164,9 @@
 | Grant | `kind` | `text` |
 |---|---|---|
 | storage | `storage` | `Keep its own data on this device` |
-| network, host `{host}` | `http` | `Connect to {host}` |
+| network, host `{host}` | `http` | `Send data to {host} and receive from it; requests can carry your data there` |
+| picked folder | `picked-folder` | `Read, change and delete any file in one new folder made for this mod`; after choice, show its resolved path |
+| followed keys | `followed-keys` | `Read the public keys and web locations of the channels you follow, including the publisher of each mod you installed. This tells it whom you follow and whose mods you use.` |
 | call of `{interface}` from `{provider}` | `call` | `Call {interface} of {provider}` |
 | subscription to `{interface}` of `{provider}` | `subscribe` | `Receive the {interface} events of {provider}`; from step 9 `Receive the {interface} events of {provider} and answer its requests`, because one subscription also answers its collects (W34) |
 
@@ -177,6 +179,7 @@
 | claude-code (step 11) | `claude-code` | `Can start Claude Code with your Claude account, to read and change files in folders you choose. Not checked by watane.` |
 | claude-code-shell (step 11) | `claude-code-shell` | `Can start Claude Code with your stored Claude login and let it run programs in the workspace folders, inside Claude's sandbox. Shell reads stay in those folders, needed system files and Claude's own folders in ~/.claude. Programs and WebFetch reach only domains you allow, and WebFetch also asks claude.ai whether a domain is safe; those domains may lead to local network addresses. WebSearch runs on Anthropic's servers. Not checked by watane.` |
 
+- P16: `GrantKind` gains `PickedFolder` and `FollowedKeys`, each with explicit `#[serde(rename = "picked-folder")]` or `#[serde(rename = "followed-keys")]`, equal to pkg text. `GrantLine.key` uses that text. A chosen folder's short form equals its full text plus path; an unchosen offer shows the grant text without a path. The path is never shown through `manage.mods()`.
 - `{host}` is the host name as `mod.toml` writes it.
 - `{interface}` is the interface as `pkg` writes it, for example
   `mods:reading-list/books@0.1.0`.
@@ -222,6 +225,7 @@
 ```
 
 ## 5. Windows
+
 
 | Label | URL | Content |
 |---|---|---|
@@ -587,12 +591,12 @@
    `#remove-dialog` are gone.
 6. `What it may do` (label): one row per grant, `[data-key=<key>]`: a
    32 px glyph box (`▤` storage, `◎` network, `→` call, `⇄` subscribe,
-   `⚙` manage), `GrantLine.short` (section 4) with `GrantLine.text` as its
+   `⚙` manage, `▣` picked-folder, `◈` followed-keys), `GrantLine.short` (section 4) with `GrantLine.text` as its
    `title`, in `--muted` when not granted, and a switch: `button.sw` with
    `role="switch"`, `aria-checked`, `aria-label` the short text, and class
    `withdraw` when granted, `give` when not; a click calls `grant_withdraw`
-   or `grant_give` at once (APP-F-23). Under the rows: `A change here takes
-   effect now. A mod that asks for more goes through the consent view.`
+   or `grant_give` at once (APP-F-23). Under the rows: `Withdrawing stops new access; what a mod already read stays with it. A change here takes
+   effect now. Withdrawing stops new access; what a mod already read stays with it. A mod that asks for more goes through the consent view.`
 7. `Connections` (label), from `ModView.links` as below: one row per
    non-empty group, `[data-rel=uses|adds-to|used-by|extended-by]`, with
    the label `Uses`, `Adds to`, `Used by`, `Extended by` and under it the
@@ -825,7 +829,7 @@
 pub struct AskId(String);             // 32 lowercase hex characters from 16 random bytes
 #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
 #[serde(tag = "answer", rename_all = "snake_case")]
-pub enum Answer { Approve { withheld: Vec<Withheld> }, Pick { choice: String }, Deny }   // Pick: step 5
+pub enum Answer { Approve { withheld: Vec<Withheld>, #[serde(default)] folders: Vec<FolderChoice> }, Pick { choice: String }, Deny }   // Pick: step 5
 #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
 pub struct Withheld { pub local: String, pub key: String }  // PlanMod.local; GrantLine.key
 #[derive(Debug, thiserror::Error)]
@@ -984,6 +988,7 @@
   and `kept` true, and carries the label `data kept from before` in place of
   `new`; every other line of that entry is as before. Then `uses <provider>` lines; step 5: `made from
   <origin> (the publisher says so)` when set, and each `binds` line.
+P16: a folder line is unchecked at load. Before the picker it says `Make a folder for <mod>` and `Pick a folder made for this mod`, with a `Choose folder…` button. The app creates an empty new directory strictly inside the user home, never selects an existing directory. On choice it shows the resolved path, checks Allow and permits Change folder. Cancel leaves it unchecked. Closing the picker re-arms the 800 ms approve gate. Approval without a choice withholds this grant; approval with one sends its `FolderChoice` to host. `POST /api/install`, CLI and a home without app never default to a path. Refusal text for a protected root is `<path> cannot be used: it is or contains your home folder or watane's own files. Pick a folder made for this mod.` An overlap says `<path> cannot be used: it overlaps a folder or workspace of <mod>. Pick a folder made for this mod.`
 - A pick (step 5) has the title `Choose a mod for <consumer>`, the text
   `<provider> is not available: <cause>`, and one radio button per
   candidate: name, version, summary, `by <party> · signature verified`,
@@ -1177,7 +1182,7 @@
 - `updates_done` (I): the automatic updates of 9.5 that succeeded since
   start, newest first, at most 50; kept in `Core`, not on disk.
 - `mod_remove`: the page first shows the Remove panel in 5.3.4.
-- `grant_withdraw`, `grant_give`: find the `GrantState` of the mod whose
+- `grant_withdraw`, `grant_give`: for `PickedFolder`, withdraw forgets the binding, and give opens the native unchecked folder line and requires a fresh root; find the `GrantState` of the mod whose
   grant text form is `key`; none gives `not_found`. Then `host.revoke` or
   `host.grant`. No consent view for either: a withdrawal only removes
   authority, and a give-back is the participant's own act in `main`, which
@@ -1402,6 +1407,8 @@
   says that a wrong "never published" forks the channel.
 
 ### 9.2 HostConfirm, DistConfirm and the parties cache
+
+P16: app creates a new empty directory through the consent view and sends a `FolderChoice` in `Answer::Approve` or `Host::grant_folder`; host validates and stores it. App implements `FollowedKeySource` in process, mapping `Dist::followed()` to `(ChannelView.channel.to_string(), ChannelView.base, matches!(ChannelView.status, Status::Compromised { .. }))` when `followed` is true, including derived follows. `base: None` remains `location: none`. Exclude own identity and non-followed indexes; never fetch for this read. A missing dist is `unavailable`.
 
 ```rust
 pub(crate) struct Parties { names: RwLock<BTreeMap<String, String>>, own: RwLock<Option<String>> }
@@ -2369,7 +2376,7 @@
 | `Install { release, link }` | If `link` is set and names a channel that dist does not already read (own, followed, or a chosen index), first `Request::Read` (17.4), with no network request before the answer (host Q30, answered b). A deny ends the request `Denied` and reads nothing. On approve, the app reads the link with `node.read_link`, retaining its verified `Fetched` and link for planning and `follow_fetched`. Unlike `open_link`, this does not follow before the install. The existing dist checks for listed locations still apply. Then, for every request, the path of `install_release` (7), with a pick request (9.7) when a provider is missing, and `host.install(plan, Requester::Mod(by))`, whose consent shows as for any manager install. After an install from a link that was read this way, the channel is followed as `install_link` follows it (`follow_fetched`); a read that leads to no changed release follows nothing. In a mixed plan, only fetched releases whose plan entry is changed can follow a publisher. Without a link, or with a link of a channel already read, dist fetches only through the bases it already holds (dist 5.11). |
 | `Update(local)` | The offer of that mod (`ModView.offer`, 9.5); none gives `Failed("no update is offered for <name>")`. Else install it as `Install` does, with `Requester::Mod(by)`. |
 | `Enable(local)` | `Request::Manage` with `Enable`; on approve, `host.enable`. |
-| `Grant { local, grant }` | `Request::Manage` with `Grant` and the grant line; on approve, `host.grant`. |
+| `Grant { local, grant }` | For `PickedFolder`, refuse the manager request: the app's own consent view alone can create that folder; a manager may withdraw it. For other grants, `Request::Manage` with `Grant` and the grant line; on approve, `host.grant`. |
 | `Remove { local, delete_data }` | `Request::Manage` with `Remove` or `RemoveData` and the users of APP-F-67; on approve, what `mod_remove` does: `views::close_mod`, `host.remove(local, delete_data)`, and the main mod file of 5.4. |
 
 `HostConfirm::install` with `Requester::Mod(by)` builds `Request::Install`
@@ -2387,6 +2394,7 @@
 restarts or the mod is enabled. `Withdraw` keeps `Grant withdrawn by
 <asker>` the same way.
 
+P16: `Grant(picked-folder)` is absent from manager requests; the native app's give-back view shows an unchecked folder line and `Choose folder…`. Approve remains off for that grant until a new empty directory is chosen. Withdrawal deletes the binding; giving back requires a fresh choice. The manager may still withdraw it.
 ### 17.4 Consent requests
 
 ```rust
--- a/dev/TECHNICAL.md
+++ b/dev/TECHNICAL.md
@@ -1428,6 +1428,8 @@
 given (2.4).
 
 ## 9. Preview and the home host
+
+P16: `serve --followed-keys-fixture <json>` passes `--followed-keys <file>` to `watane --preview`; host calls `set_followed_keys_fixture`. The fixture is a local array of `{key,location?,compromised}`, empty by default. `home.json` format stays unchanged. `PickedFolder` binds a disposable new directory outside the preview home as a preview-only exemption, deleted with the preview. No participant picker is used. Network grants still make real requests, including POST and PUT, to declared hosts; the maker controls that preview mod.
 
 ### 9.1 Finding programs and hosts
 

```
