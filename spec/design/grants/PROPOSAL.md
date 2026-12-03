# S312: network words and followed channel keys

Design record. `SPEC.diff` is the proposed contract patch; no code is changed here. The participant-picked folder grant is **deferred** to [FOLDER-DRAFT.md](FOLDER-DRAFT.md) and its own design slice after the human's Door H answer. No folder grant, binding or WIT import is proposed by this patch. P17 signing and statement formats also remain outside S312.

## Decision D-S312a: existing network authority, truthful words

The existing `[http] hosts` entry yields `Http { host }`, encoded as `[1, host]`. It retains every method and check currently accepted by host 6.8 and 19.4, including POST. There is no write bit, read-only grant, release migration or changed HTTP check. The install plan and manager will say: `Send data to {host} and receive from it; requests can carry your data there`. A GET can carry data in its URL, headers or body. A granted hostname may resolve to loopback or LAN. A hostile mod can send data and change remote state at that host; the existing destination check still protects ungranted hostnames. A granted provider can relay a caller's data. Withdrawal cannot recall data already sent.

The build slice changes the grant words in `app/src/words.rs` (`grant_line_bound`, `grant_short_bound`) and the plan and manager callers in `app/src/core.rs`. Its assertions and DOM snapshots include `app/tests/it/gui_shell.rs`, `j4.rs`, `agent.rs`, `look.rs`, `app/tests/support/consent_dom.mjs` and `manager_dom.mjs`. `host::legacy_http_grant_post_still_allowed` pins a legacy `[1,"api.openai.com"]` release making an account-backed POST through `https-stream`. No existing mod changes behavior. A later consumer may justify a distinct read-only grant and new tag without changing `[1,host]`.

## FollowedKeys

Import `watane:host/followed-keys@0.1.0` to request `FollowedKeys`. There is no `mod.toml` field. Pkg appends this grant after `ClaudeCodeShell`, with release tag `[7]`; the maximum becomes 85. JSON is `{"kind":"followed-keys"}`, text and `GrantLine.key` are `followed-keys`. The install plan and manager say: `Read the public keys and web locations of the channels you follow, including the publisher of each mod you installed. This tells it whom you follow and whose mods you use.` The list also carries a compromised flag.

The app maps `Dist::followed()` records whose `followed` flag is true, including derived follows, to `(ChannelView.channel.to_string(), ChannelView.base, matches!(ChannelView.status, Status::Compromised { .. }))`. The WIT `location` is `option<string>` because `base` may be absent. The list excludes the participant's own identity, non-followed indexes and merely listed channels. No channel is fetched for this call. The host checks the live grant before and after the snapshot. Without an app the call returns `no-app`; with an empty follow list it returns `[]`. Withdrawal or unfollow removes future access, while data already read remains with the mod.

**Security test, spec 6:** Yes, a hostile granted mod learns and may share the public key, optional base, compromised flag, social graph and installed publisher inventory. A location may be private or LAN (AR4). A provider may relay the list to a caller whose own plan shows only `Call`. The grant does not expose private identity material or channels outside `Dist::followed()`.

A preview gets only an explicit fixture, empty by default; it never reads the participant's follows. `watane-dev serve --followed-keys-fixture <file>` passes `--followed-keys <file>` to `watane --preview`; host installs the fixture via `set_followed_keys_fixture`. The file is local JSON with `[{"key":"...","location":null,"compromised":false}]`. Invalid files give `preview.followed_keys_fixture` before serving. `Harness` fakes the import with the contract test's `fakes` mapping, with `list` defaulting to `[]`. `host::followed_keys_scope`, `host::followed_keys_missing_base`, `app::followed_keys_includes_derived_follow` and `dev::followed_keys_preview_fixture` are build-slice tests. `pkg::followed_keys_grant` pins literal JSON, Display, ordering and CBOR `[7]` while old release bytes remain unchanged.

## Accepted limits and alternatives

AR1 (Http): a `wasi:http` request or body already under way may finish after withdrawal; new requests are refused. AR3: a granted hostname may resolve to loopback or LAN. AR4: a followed base may be private or LAN. These stay as `Not protected` lines in proposed spec 6. Only AR1’s folder half (the rename race), AR2, AR5 and AR6 were accepted for the deferred folder design and are preserved in [FOLDER-DRAFT.md](FOLDER-DRAFT.md); S312 gives no folder authority. WIT imports, grant tags and consent words are Door C; FollowedKeys disclosure is Door H. The host interprets no statement format and does not depend on dist.

A mod could receive keys from a provider mod through `Call`, but that would make this first general capability depend on a particular provider. An app-supplied snapshot preserves the current host dependency direction. A later source can replace that snapshot without changing the mod WIT. The participant can revoke the direct grant; a caller that receives keys from a provider relies on that provider's choices.

## Review round 3 disposition

- F3.1 — moved to [FOLDER-DRAFT.md](FOLDER-DRAFT.md) in 9c2840ca per R3.1; the Door H residual awaits the human and is absent from the active patch.
- F3.2 — moved to [FOLDER-DRAFT.md](FOLDER-DRAFT.md) in 9c2840ca per R3.1; the protected-root design is absent from the active patch.
- F3.3 — moved to [FOLDER-DRAFT.md](FOLDER-DRAFT.md) in 9c2840ca per R3.1; no folder binding or update flow remains in the active patch.
- F3.4 — moved to [FOLDER-DRAFT.md](FOLDER-DRAFT.md) in 9c2840ca per R3.1; no picker or give-back route remains in the active patch.
- P3.1 — fixed for what stays in 9c2840ca: host 6.10 maps `FollowedKeys` for manager reads, withdrawal and grant requests; `Http` mapping remains unchanged.
- P3.5 — fixed for what stays in 9c2840ca: dev grammar and result identify a fixture file, default `[]`, error code, restart path and Harness fake.
- P3.6 — fixed for what stays in 9c2840ca: the duplicate withdrawal sentence was removed with the folder text.

Checks: `git apply --check` passes; the host gate passes after `cargo fetch --locked` supplied an uncached crate used by a nested offline test; focused app consent and manager DOM tests pass. No code or existing test source changed.

## Review round 4 disposition

F4.1 — fixed in a3b7597a: the HTTP half of AR1 remains in proposed spec 6; only the folder half moves to the deferred draft.
