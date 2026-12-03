# General host capabilities (S312, proposal)

This is a design record. `SPEC.diff` contains the proposed contract edits; neither
file changes the current runtime. P16 covers three general capabilities. P17
(signing) and statement formats are outside this design.

## Contract and consent

| Capability | Request in `mod.toml` and WIT | Install plan and manager | Withdrawal and absence |
|---|---|---|---|
| Picked folder | Import `watane:host/picked-folder@0.1.0`; no path in `mod.toml`. Grant `PickedFolder`. The participant picks one directory for this mod at approval; the absolute path stays in local host consent, never in the release. | `Read and change files in a folder you choose`; after choice, show its resolved path and mod name. Manager shows the same path and a withdraw control. | Close handles and refuse subsequent operations with `not_granted`; in-flight writes must not commit after withdrawal. No import or withheld grant exposes no folder. Preview binds a disposable fixture directory. |
| Network write | `[http]` has `hosts` (existing read) and optional `write_hosts` (subset of `hosts`, same `HttpHost` syntax). `wasi:http/outgoing-handler` or `watane:host/https-stream` imports yield `Http { host, write: bool }`. | `Read from {host}` or `Read from and write to {host} (POST, PUT)`, per host, in plan and manager. | Revoke closes active streams; next request returns `not_granted`. Read grant denies POST/PUT; no grant denies all methods. A write grant never authorizes other hosts. |
| Followed channel keys | Import `watane:host/followed-keys@0.1.0`; no `mod.toml` field. Grant `FollowedKeys`. App supplies a fresh snapshot of `Dist::followed()` to host through an in-process provider; host does not open `dist` or fetch channels. | `Read public keys of channels you follow`, in plan and manager. | A call after revocation returns `not_granted`; removed follows disappear on the next call. No grant reveals no list. Preview supplies explicit fixture follows only, empty by default. |

`PickedFolder` is one grant and one selected directory per mod. A second
directory requires another design; the maker cannot choose or suggest a path.
The host opens the chosen directory as a handle after consent and confines all
operations beneath that handle with descriptor-relative, no-follow traversal.
It refuses `..`, absolute child paths, symlinks in every component and special
files. Rename and create remain beneath the selected handle; no raw WASI
filesystem preopen escapes the checked API. A replaced or deleted selection
fails closed. Revocation invalidates handles and is checked at the final write
effect, including for a running mod.

`write_hosts` is a requested authority, not a second implicit host list.
The default is read only. GET and HEAD are read; POST and PUT require write.
Other methods stay denied until separately designed. Both HTTP surfaces check
method and destination for every request, including redirects (which remain
denied by current policy). The existing host restriction to named hosts, TLS
rules and local address checks still apply. The release carries the write bit;
an update that adds it asks for new consent. Grant equality and authority
comparison include the bit, with read to write an increase and write to read
a reduction.

The key list contains only public channel keys and the W31 location from the
participant's direct follows, sorted by key. It excludes the own identity key,
private identity material, chosen indexes that are not followed, discovered
channels, listings, and channel contents. A follow link and an invitation
retain the key and location together. If app or dist is unavailable, the call
fails `no-app`; an empty follow list returns an empty list. The host checks
the grant before asking app for the snapshot and before returning it.

## Security test (spec/TECHNICAL.md section 6)

| Grant | Assets reachable to a hostile granted mod | Attacker and protected boundary |
|---|---|---|
| PickedFolder | **Yes:** all ordinary files beneath the chosen folder can be read, overwritten or deleted. | A hostile mod with the grant can harm that folder. The sandbox and linker still protect other mods' state, the identity key, other folders, and the rest of the device. Symlinks and `..` cannot leave the selected handle. A mod without the grant reaches none of it. |
| HTTP write | **Yes:** a hostile granted mod can send bytes and change remote state at the named host. | The network boundary limits destination and methods for this mod. It cannot reach an ungranted host or use the read grant to write. A named host may itself forward data; the participant controls that choice. |
| FollowedKeys | **Yes:** a hostile granted mod learns the participant's direct follow graph and public key to location mapping. | The linker and per-call check protect that list from other mods. The grant does not expose identity secrets, statements, or keys of merely discovered channels. A granted mod may share the public list using another granted capability. |

All three are Door H as well as Door C: they deliberately expand what a
hostile granted mod can reach at the sandbox, network and social graph
boundaries. Door C covers the release grant encoding and the new WIT imports.
The build slice must adversarially test each boundary; design review does not
stand in for those tests.

## Proposed contract tests for the build slice

Two fixtures: `grants_holder` imports all three interfaces, requests one read
host and one write host; `grants_bystander` imports them but has each grant
withheld. `pkg::general_grants` checks literal JSON, TOML and release CBOR,
including an old read grant's unchanged bytes. `host::picked_folder_confines`
checks chosen files, `..`, symlink and swap, special files, and revocation
during a write. `host::network_write_scope` checks GET, POST, PUT, denied
methods and cross-host redirects on both HTTP imports. `host::followed_keys_scope`
checks exact direct follows, unfollow, absence and revocation. `app::general_grant_words`
checks the exact plan and manager words and chosen path. `dev::general_grants_preview`
checks the disposable folder and fixture-only follows. The C9 test
`host::p16_two_fixture_contract` runs both mods: only `grants_holder` reaches
the chosen folder, named write host and chosen follows. The signature half of
C9 belongs to P17.

## Alternatives and undo

- A maker-specified path would let a release steer selection toward a sensitive
  directory. Undo the chosen design by adding a path field and a new consent
  review; old `PickedFolder` releases remain pathless.
- A general WASI filesystem preopen makes ordinary filesystem calls easy but
  makes no-follow confinement and immediate revocation harder. It could be
  adopted later behind the same grant after proving those properties.
- A separate `HttpWrite` grant permits two grant entries per host. The bit on
  `Http` keeps each host's read and write authority together; undo requires a
  new grant tag and migration of approved grants.
- Getting keys through `dist` would create a host to dist dependency or expose
  dist to mods. The app already owns dist; a provider snapshot keeps that
  dependency direction. Undo by replacing the provider with a narrower host
  data source; the WIT result can remain stable.

## Wire and compatibility notes

The WIT package version is `watane:host@0.1.0`; its proposed interfaces are
`picked-folder` (`list`, `read`, `write`, `remove`, `rename` with relative UTF-8
paths and `result<_, error>`) and `followed-keys` (`list() ->
result<list<followed-key>, error>`, where `followed-key` has `key: string` and
`location: string`). The build slice must define byte limits, listing order,
write atomicity and precise error variants in host 6.11 before implementation.
The patch proposes `[7]` and `[8]` for the two new flag grants and `[9, host]`
for an HTTP write grant. Existing `[1, host]` stays read only, and the old
JSON `{"kind":"http","host":"..."}` still decodes as read only. The new
JSON includes `"write":true`; canonical serialization omits false. An old
release remains byte-for-byte unchanged. `same_authority` treats the write
bit as authority so an update from read to write triggers consent.
