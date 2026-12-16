# app machines: technical specification

How the machines capability of `app` works today: the own machines view and every call with a `net` side. It realises the requirements of
[FUNCTIONAL.md](FUNCTIONAL.md). Its sections keep their numbers in `app` (9.8), so a `TECHNICAL n.m`
citation anywhere in `app` resolves without naming this file; [the index](../TECHNICAL.md) maps each
number to its capability.

## 9.8 Own machines

Realises: APP-F-50, APP-F-51, APP-F-52, APP-F-53, APP-F-54, APP-F-55, APP-F-56, APP-F-57, APP-F-58, APP-F-59, APP-F-60

The app calls `node` (node 3) for every call with a `net` side
and `node.dist()` for the rest. `node.net()` is used only by `Core` and
`machines.rs`; no route of section 8 and no mod reaches it (APP-F-61).

Decisions: the app opens `Node` with `net.on = true`
to read the persisted switches; a new book still leaves it off. Driver
builds accept `WATANE_DRIVER_NET_BIND=127.0.0.1:0`; net disables mDNS for
loopback binds. Normal builds ignore that environment variable.
`tests/support/node.rs` exports `watane_node_bin() -> PathBuf` and
`NodeProc::{spawn, line, until, exited, stderr}`; `spawn(home, "join"|"run",
args)` always supplies `--bind 127.0.0.1:0`. The helper locates this
workspace's executable through Cargo artifact messages and kills and
reaps the child on drop. Its cold-build scenario is marked slow.

The running app's router uses `router_node` with the shared node. The
existing public `api::router(Option<Arc<Dist>>)` remains for the existing
standalone HTTP contract tests, using the same handlers without a network
owner. Neither router has a machines route or accesses `node.net()`.
Search's `from` holds short keys in both views; the HTTP result keeps its
existing fields (in particular no `verified`; the UI HitView has it).

**Calls through node.** In sections 8, 9.1 to 9.7, these calls go to
`node` in place of `dist`: `set_name`, `publish`, `withdraw`, `list`,
`include`, `unlist`, `confirm_own`, `follow`, `refresh`,
`refresh_channel`, `choose_index`, `choose_index_derived`, `fetch`, `fetch_for`, `open_link`,
`read_link` and `search` (`node.search` gives `NodeHit`; `HitView.from`
is its machines' short keys, APP-F-59). After each install of a fetched
release (9.4, 9.6, 9.7), `node.installed(&fetched)` (node 5.3). The views
(`own`, `channel`, `followed`, `indexes`, `latest`) stay on `dist`.

**A replica** (APP-F-50). `Status.identity` is `null` when
`dist.identity()` is `None`. The identity view then reads `This machine
holds no identity. It is a <full|light> machine of <anchor short key>.`
and shows no name, backup, restore, site or own listing controls; the
commands `identity_*`, `site_set_url`, `release_withdraw`, `index_list`,
`index_include` and `index_unlist` give `bad_input` with dist's
`NoIdentity` text.

The machine heading reads `This machine: <short> · anchor` on the anchor,
`This machine: <short> · <full|light> of <anchor short>` on a replica,
and `This machine: <short> · alone` alone. A row marked `you` reads
`this machine` and omits online/offline and `Last seen`; other rows keep
those fields. `Last pull` is unchanged.

While own machines are off, `relay-url`, `relay-add`, every `Remove relay`
button, and `dht-on` are disabled. Turning on enables them, including
existing relay rows that a refresh does not rebuild.

**The machines thread.** One thread (not a tokio task: `net` blocks)
takes `node.net().events()` and updates `Machines`:

```rust
pub(crate) struct Machines { inner: std::sync::Mutex<MachinesState> }
// MachinesState: last code and its expiry; joining; per node: online, last_seen, last_pull; problems (20)
```

| Event (net 3) | Effect |
|---|---|
| `JoinAsked { node, role }` | `broker.ask_blocking(Request::Join { node: short, role, text: words::join_asked(..) })`; then `net.answer_join(&node, approved)`. No answer in 600 s is `Deny` (6.1), which equals the code's deadline (net 5.5) |
| `PeerUp(n)`, `PeerDown(n)` | `online`; `last_seen` = now on each |
| `Pulled { from, .. }` | `last_pull` of `from` = now |
| `Refused { node, cause }`, `Unreachable { node, cause }` | a problem `refused <short>: <cause>` or `unreachable <short>: <cause>`; the cause of `Unreachable` already names a relay or the DHT when that is what is missing (NET-F-28, APP-F-58) |
| `DevicesChanged(_)` | nothing: `machines` reads `net.devices()` on each call |

This state is in memory only: a restarted app shows `lastSeen` and
`lastPull` as `null` until the next event (net Q3: there is no heads count
per machine; net gives none).

**Commands** (section 7). Each runs in `spawn_blocking` and returns the
`MachinesView` of after the change; `NetError` and `NodeError` map to
`CmdError` code `net` with their whole cause chain (13).

- `machines`: `net.devices()`, `net.node_key()`, `node.machine()`, the
  stored switches, and `Machines`. The page polls it with `status` (7).
- `machines_on(on)`: the page shows `node::words::net_on()` above the
  switch, and the switch is the participant's own act in `main`, as a
  grant give-back is (7, host 4.4): `net.set_options` with `on`.
- `pair_code(role)`: `net.pair_code(role)`; `NotAnchor` on a replica.
  The page shows the code text in a read-only field with `Copy` and
  `Valid until <time>`; it keeps the code only in memory.
- `machine_join(code, replace)`: `PairCode::from_str` (`bad_input`).
  `Status.identity.signed` is `dist.has_signed()` (own head or the durable `mod-signed` marker, P17 or configuration); the page reads
  `status` at the click. When identity is set and `signed` is false, the
  page first asks `This home's identity
  <fingerprint> has signed nothing. Joining your machines deletes it, and
  this machine then signs nothing. Join?` with `Cancel` (focused) and
  `Join`. The `replace` box shows only when `machine` is not `alone`. Then
  `node.join` in `spawn_blocking`; while it waits, `joining` is set, and
  the view shows `This machine: <short key>. Confirm it on <anchor short
  key>.` A home that signed calls `machine_join` directly without the
  question and shows node's `IdentityInUse` text. The first click disables
  `Join` synchronously, before reading status or refreshing machines; a
  pending join stays disabled across refreshes and sends only one
  `machine_join`. A failed join, failed status read, or cancelled question
  enables it again (unless the machines view still reports a join).
- `machine_remove(node)`: the page asks `Remove <short key>? It stops
  being trusted when your machines learn of it.` (`Cancel` focused);
  `net.remove_device`. `machine_role`: `net.set_role`. `machines_expiry`:
  `net.set_expiry(days)`; the page reads `Machines stop trusting each other
  after <n> days without reaching this one. 0: never.` A key in `node`
  may be the short form: the app matches it against the device list and
  gives `bad_input` when none or two match.
- `relay_add(url)`: `url::Url` parse through `tauri::Url` (`bad_input`);
  `broker.ask(Request::Reach { what: Relay, url, text:
  node::words::relay_add(url) })`; on approve `net.set_options` with the
  relay added; a deny gives `refused`. `relay_remove`: no question.
- `dht_set(on)`: on: `Request::Reach { what: Dht, url: None, text:
  node::words::dht_on(node_key) }` first, as `relay_add`; off: no question.
- `own_hints`: `node.own_hints()`, each with the short key. `identity_
  confirm_hint(node, seq, id)`: the hint of that node with that head from a
  new `own_hints()` call (`bad_input` when it is gone or forked); then
  `node.confirm_own_hint` (node 5.7, APP-F-60).

**Restore** (APP-F-60). After a restore (9.1), the identity view adds a
third way: `From your machines`, the list of `own_hints` with each
machine's short key and `position <seq>`, a forked one marked `forked`
with no button, and a button `Use this` per hint. The view says that a
machine's answer is its claim and that watane checks every statement it
reads.

A publish refused with dist's `OwnHeadUnconfirmed` keeps its
`publish_refused` API code (409). Both the command and `/api/publish`
message read `Confirm the restored own head before signing: in Settings,
identity, choose From your machines, or restore again.` The app maps this
error; dist's text is unchanged.

**Consent page.** `Join` shows the title `Pair a machine`, the `text`,
and the short key in large type; `Reach` shows `Use a relay` or `Turn on
the DHT` and the `text`. Both use the approve gate of 6.3 (APP-F-16).

## Not designed yet

None: every requirement of FUNCTIONAL has a design above.
