# P16 general host capabilities — S312 review round 1

Design record; `SPEC.diff` is the proposed contract change, not an applied rule. No code or statement format belongs to this slice. P17 signing remains separate. These are coarse capabilities: the host checks the grant and confinement; a mod decides what to do with the data.

## Decisions and consent

| Capability | Package and WIT | Plan, manager and withdrawal |
|---|---|---|
| Picked folder | Import `watane:host/picked-folder@0.1.0` yields `PickedFolder`. There is no `mod.toml` path. One folder per installed mod is chosen by the participant. | `Read, change and delete any file in one folder you pick`; advise `Pick a folder made for this mod`. Show the resolved path before approval and in the manager. Withdrawal stops new access; bytes already read remain with the mod. Preview uses a disposable folder. |
| Network | Existing `[http] hosts` and `Http { host }` remain exactly as today. No new grant, bit, release tag, method check or migration. The existing grant permits every method host 19.4 accepts, including POST. | Change words to `Send data to {host} and receive from it; requests can carry your data there`. The manager uses the same words. Withdrawal keeps today's network cancellation behavior; sent data cannot be recalled. |
| Followed keys | Import `watane:host/followed-keys@0.1.0` yields `FollowedKeys`. No `mod.toml` field. | `Share the public keys and locations of channels you follow, including publishers of installed mods, with this mod. This reveals your follow list and installed publishers.` Manager uses the same words. Withdrawal stops new reads; previously read data remains. Preview gets fixture follows only, empty by default. |

The network wording is the P16 change: it makes the existing write authority visible. Existing `[1, host]` bytes, JSON, `Display`, `GrantLine.key`, `same_authority`, HTTP hooks, `https-stream` methods, grant approval and runtime behavior remain unchanged. A GET can carry data in URL, headers or body. No local-address protection is claimed: a granted hostname may resolve to loopback or LAN. No read-only grant is proposed; a later need can add one.

## Folder boundary and flow

A pick is refused if the selected folder is `/`, the user's home, the watane home, the app account folders, their ancestors or descendants, or overlaps another mod's picked folder. These checks occur at selection and every reopen. Resolve existing ancestors to directory handles and compare identity (`dev, inode` on Unix, file ID and volume on Windows), not spelling. Links and reparse points cannot turn an accepted path into a protected path. A root renamed or replaced since consent fails closed. A pick is one installed instance's binding, not a slug-wide inheritance.

The app's native picker opens before final approval and after the consent line is checked. It shows the resolved path in that line before the 800 ms approve gate completes. Cancel or uncheck withholds the grant. `POST /api/install`, CLI installs or a home without an app cannot pick and leave it ungranted; no default path. Host persists the binding and root identity with the approved grant, and calls the app's in-process `FolderPicker` trait to obtain the choice. A manager's `request-grant(picked-folder)` opens the same picker and cannot supply a path. Updating a mod keeps its binding if the same installed instance retains the grant; removal deletes it, so a later `local/<slug>` starts without one.

The WIT and portable path grammar are in the proposed host 6.11. Operations resolve below a held root with descriptor-relative no-follow opens; Windows rejects reparse points. Refuse hard-linked regular files (`nlink > 1`) on read, write and remove. Writes create a new temporary regular file beneath the same parent and atomically rename it; they never modify an existing inode in place. Open a leaf nonblocking and `fstat` it before reading, so a FIFO cannot block the host thread. Refuse special files. No raw WASI filesystem preopen is provided. A running operation can finish across withdrawal (accepted AR1); subsequent operations fail `not_granted`.

## Key source and exact disclosure

The app calls `Dist::followed()` and passes `(ChannelView.key, ChannelView.base)` as key and W31 location. The list includes explicit and derived follows; installing a release can add its publisher. It excludes the participant's own identity key, merely listed channels, and chosen indexes that are not followed. Compromised or forked followed channels remain in the list, marked `compromised: true`; a public key and stored base are still exposed, but no statement is trusted or fetched for this call. The host checks `FollowedKeys` before and after the app snapshot. A missing app returns `no-app`; an empty list returns `[]`. Withdrawal and unfollow affect the next call. The list exposes a social graph and installed publisher inventory to the granted mod. A location can be private or LAN.

## Security test (spec/TECHNICAL.md 6)

- **Yes, PickedFolder:** a hostile granted mod can read, overwrite and delete ordinary files in the chosen root, then keep or share what it read. Protected: other roots, other mods' state, identity, account files, hard-link targets, symlinks, `..` and reparse escapes. A granted provider can relay this authority to a caller through its own WIT interface; the caller's plan shows its `Call` grant, not the provider's folder grant.
- **Yes, Http:** a hostile mod granted a host can send data and change remote state using the existing methods. The named host may resolve to loopback or LAN and can forward data. Protected: ungranted hostnames under today's host checks. A provider with an HTTP grant may relay a caller's data.
- **Yes, FollowedKeys:** a hostile granted mod learns and may share the public key, base, compromised flag, social graph and installed publisher inventory. Protected: private identity material and channels not in `Dist::followed()`. A granted provider can relay the list to a caller.

These are Door H for folder and follow graph disclosure and Door C for two new WIT interfaces and grant tags. HTTP has no new grant format or runtime boundary. Accepted limits AR1–AR4 are explicit `Not protected` lines in the proposed section 6 patch.

## Build-slice contract tests

Two fixtures: `grants_holder` imports both new interfaces and has `[http] hosts = ["api.openai.com"]`; `grants_bystander` imports both but has grants withheld. A third `grants_relay` calls the holder and proves that a provider may relay data to a caller with only `Call`. The contract test `host::p16_two_fixture_contract` checks that the holder reaches the selected root, existing POST host and followed list, and the bystander reaches none of the new capabilities. `host::legacy_http_grant_post_still_allowed` pins a legacy `[1,"api.openai.com"]` release sending an account-backed POST through `https-stream`. `host::pick_ancestor_of_home_refused`, `app::overlapping_pick_refused`, `host::hardlink_write_does_not_change_outside`, `app::remove_forgets_folder`, `host::path_grammar`, `host::fifo_read_bounded`, `host::remove_root_refused`, `host::followed_keys_scope`, `app::followed_keys_includes_derived_follow` and `dev::general_grants_preview` test the named edges. `pkg::general_grants` checks JSON, text, ordering, exact CBOR `[7]` and `[8]`, and unchanged `[1,host]` bytes. P17 owns the signature half of C9.

The network word change touches `app/src/words.rs` (`grant_line_bound` and `grant_short_bound`), `app/src/core.rs` (plan, `ModView.grants` and `offerGrants`, especially the assertion at line 1888), and `app/tests/it/gui_shell.rs`, `j4.rs`, `agent.rs`, and `look.rs`. The build slice must update assertions of `Connect to {host}` in those callers and tests to the exact new sentence, including rendered plan and manager snapshots. There is no HTTP runtime behavior change.

## Alternatives and undo

A maker-specified path could steer a participant to a sensitive folder; adding one later needs a fresh consent review. A general WASI preopen would ease filesystem calls but weaken this design's checked path and revocation boundary; it requires a new proof. A separate read-only HTTP grant is deferred until a consumer needs it; it can be added under a new tag without changing `[1,host]`. A dist interface directly imported into host would invert the subsystem dependency; replacing the app's snapshot later leaves the mod WIT stable.

## Review round 1 disposition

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
