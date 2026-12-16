# net: notes

Records, not contracts: they say how net was built and why; FUNCTIONAL and TECHNICAL hold the rules.

# Moved from TECHNICAL: test limits, build plan and questions

Moved whole from `TECHNICAL.md` when history left the contracts (2026-12-14). Section numbers are those of TECHNICAL at the time.

Known test limit (2026-11-25, S124): the byte-budget test can miss the
exhausted state if its bucket refills before each of five probes. A test
clock would remove that timing race.

Known test limit (2026-11-25, S117): the 200 ms `STORE_WAIT` applies to all
net unit tests. A slow Windows runner can leave the store open long enough
for `no_default_services` or `ac2_the_book_decides_the_switches` to report
`Database already open`. Limit the short wait to the forced test if this
recurs.

## Build plan (was TECHNICAL 9)


| Stage | Build | Done when |
|---|---|---|
| N1 | crate, node key, pairing code text, wire codecs and limits, `hello`, `heads`, `entries`, `fork` between two local nodes, the 4.3 vectors; pin iroh, iroh-blobs and iroh-gossip | S1, and `heads` and `entries` between two trusted test nodes |
| N2 | device list, pairing, classes, allowances and budgets | S2, S3, S4, S9 (budget part), S10 |
| N3 | sync, gossip hints, blobs | S5, S6, S7, S9 |
| N4 | light machines, restore, reach (mDNS, addresses, relay, the DHT switch) | S8, S11, S12 |

N1 notes (built):

- N1 builds the endpoint with `presets::Minimal`, `RelayMode::Disabled`,
  `clear_address_lookup`, `PortmapperConfig::Disabled`,
  `NetReportConfig::minimal()` (no HTTPS or captive-portal probes) and one
  IP socket at `Options::bind`. A node dials the addresses of `add_addrs`
  and nothing else. `Options::relays`, `dht` and `relay_server` exist and N1
  ignores them until N4 (wired in part 2, below). iroh-gossip adds its own in-memory address lookup
  to an endpoint at spawn (N3); that is no network service.
- `Net::open` makes no runtime and no socket while `on` is false; the
  runtime is made on the first turn-on. `set_options` with `on` false
  shuts the router and the endpoint down.
- A trusted node is one of `Options::trusted` (and the own node). N2
  replaces it with the device list.
- The pairing code text (4.1) is built and parsed (`PairCode`, `Hint`);
  nothing uses it before N2. `Ticket` is D2.
- Tests: `node.rs` (S1), `code.rs`, `vectors.rs`, `serve.rs` (hello, heads,
  entries, fork, unknown caller, ops of later stages, limits), `faults.rs`
  (the caller's checks, deadlines), `keyfile.rs`, `q1.rs`, and
  `no_default_services` in `lib.rs`.

N2 notes (built):

- `allow.rs`: `Gate<P>` wraps `Serve` for `watane/1`. It renews `anchor_seen`
  when the peer is the anchor (ND-17), rates the peer, closes a connection
  whose class has no allowance for its ALPN or that is over a connection
  budget, and polls `Connection::stats()` every 100 ms for an unknown peer.
  Streams of an unknown peer are counted in `Serve`, which polls the
  connection's bytes first, so a stream over the stream or byte budget gets
  `over_budget`. The byte bucket may run into debt of one second's worth, so a
  burst keeps an unknown peer out for a while; bytes of the handshake (before
  the Gate counts the connection) are not charged. A request of 16 KiB on a
  4 KiB/s bucket may itself be refused, because most of it has arrived by the
  time its stream is accepted.
- `pairing.rs`: the stored list (`devices`, `anchor`, `anchor_seen` in
  `book.json`, every write temp, fsync, rename, 0600), codes, `sign_next`
  (one function signs every new list), `accept_list` (forward only, the
  stored anchor's only), `join`'s `install`. The code lives as long as
  `pair_deadline` of the anchor at the time it was made; the same limit is
  the wait for `answer_join`. `pair` has its own stream deadline,
  `pair_deadline` plus a second.
- `devices(seq)` answers the list only when the callee's seq is higher; a
  higher seq in the request makes the callee pull from the caller. A new list
  is pushed this way to every other machine whose address is known
  (`add_addrs`, and the hints of a code for the anchor); N2 learns no address
  from a connection. `hello` sends no list, but a caller that sees a higher
  `devices_seq` of a trusted node asks that node for it and stores it under
  5.5 (a failed pull changes nothing and does not fail `hello`); N3 still syncs
  a machine that was offline on connect.
- Tests: `pair.rs` (S2, S3, S4, S10), `budget.rs` (S9), unit tests in
  `allow.rs` and `pairing.rs` (AC7, AC9, storage). Raw or fake callers are
  made trusted with `support::node_trusting`, which signs a list with the
  node's own key before it opens. A raw client that does not close its
  connection holds one of the two connections of its key until the idle
  timeout, so a test uses a new key for each call.

N3 notes (built):

- Kept connections (5.2): `sync.rs` runs a keeper task while on, ticking every
  250 ms. For each trusted machine of the list it redials when no connection is
  kept and an address is known (the machine of the larger key waits 1 s after it
  first knows the address, so that two dials rarely cross), and asks for a
  sync when the last full one is older than `Limits::sync_interval` (default
  10 min; a field `hello` does not send, so a test can shorten it). A connection
  that a trusted machine opened is kept the same way (`Serve::accept` hands it
  over) and its address is learned (first in line). Before it is kept a
  connection answers `hello`; `PeerUp` follows, then the sync; `PeerDown`
  when it ends. The machine that dialed also serves the streams the other
  opens on it.
- Gossip (5.7): `gossip.rs` joins the topic when the list names an anchor and
  rejoins when the list's seq changes, with the machines whose address is
  known as bootstrap, and joins machines that become reachable later. An
  in-memory address lookup (`MemoryLookup`) feeds `add_addrs` and learned
  addresses to gossip; with iroh-gossip's own it makes two in-memory
  services on the endpoint, still no network service (`no_default_services`).
  `told` waits up to 20 s for a neighbor on the topic and then broadcasts the
  hint; a hint lost before that is covered by the sync on connect and the timer.
  The CBOR of a hint is 70 to 72 bytes by the size of the seq.
- Blobs (5.8): the iroh-blobs store is opened in `<home>/net/blobs/` (0700)
  when net turns on. The ids net may serve are learned on request: the
  provider events of iroh-blobs are intercepted for `get` and `get_many`; for
  each hash `holdings.blob` must give a path, which is added by reference
  (`ImportMode::TryReference`) under the tag `package-<hex>`; the hash of
  that file must be the one asked. A hash the holder does not give (any more)
  is refused and its tag deleted (the store's garbage collector is not public
  in iroh-blobs 0.105, so the tree data of a withdrawn package stays until the
  store is rebuilt; nothing is served from it). Push and observe requests
  are off. A fetch asks the verified size first (a lie about the size fails
  the proof), then the blob; it holds at most `size` (at most 64 MiB) bytes in
  memory before the temp file.
- Tests: `sync.rs` (S5, S6, S7, S9, the timer, light and fork rules, the gate
  around blobs and gossip, junk on the topic), unit tests in `gossip.rs` (hint
  bytes, topic id, hint rule) and `allow.rs` (the allowances by ALPN).
  `MemHoldings` keeps its chains and packages behind locks; `pair_into` now
  waits for `PeerUp` on both machines and for the holders to go quiet.
- S9 split: unasked entries and the answer from the holder only are here;
  "a light machine's query reaches the server and no third node" waits for
  `query` in N4.
- `n0-future` (already in the lock file through iroh) is a dependency of this
  crate only to read the gossip receiver, which is a `Stream`; iroh-gossip
  re-exports nothing to name that trait.

N4 part 1 notes (built, S67):

- A fetch that fails gives a cause in watane's words (NET-F-32), never iroh's
  text: a request the serving machine cut or refused reads "not served: it
  does not have it, or its copy failed its check" (`NotServed`); any other
  transport failure reads "could not be read: the connection failed"
  (`failed()` in `blobs.rs`, `Unreachable`; `need_blob` puts "package <hex8>
  was not fetched: " before it), and the error names the machine (S80). A connection the machine closed
  as "not allowed" is `Refused { code: NotAllowed }`.

- Light machines (5.9): `light.rs` holds the choice of a full machine (`order`,
  a pure function over the list, this node and the set of connected machines),
  `need`, `need_blob`, `query`, `own_heads` and the window counter (`Window`,
  `QUERY_PULLS` 32, `QUERY_WINDOW` 5 s, in `Core`, tested with an injected
  clock). A machine with neither a kept connection nor a known address is not
  a candidate: reach by mDNS, `book.json` addresses, relay, the DHT and S11 is
  S68, so a test gives the light machine the server's address with
  `add_addrs`.
- The `query` op (4.2): `Request::Query`, codec unit tests in `wire.rs`; a
  trusted caller only; an unknown caller gets `not_allowed` before the holder.
- The anchor (5.6, 5.7): a machine whose list names it as anchor, or whose
  holder says `is_anchor`, syncs as a light machine: `heads(None)` of its
  holder only, `Asked`, hints for held channels only, `wanted_blobs(Light)`.
  Only a full replica asks for all and ingests `Kept`.
- `own_heads` hints only; it calls no `ingest` and emits no `Pulled`.
- Follow-ups (NET-F-32): a wanted package over `limits.blob` in a sync is
  skipped with no transfer and `Event::Unreachable` ("package <hex8> is <n>
  bytes, over this machine's limit of <m>"; hex8 is the first four bytes of
  the hash); a hash mismatch says "package <hex8> from <short key> does not
  match its hash"; every `Refused` cause contains the node's short key (the
  event adds "node <short>: " when the cause lacks it).
- No `Limits` field is new; `hello`'s ops now name `query`.
- Tests: `tests/it/light.rs` (S8, S9 query part, S12, the anchor, the causes),
  unit tests in `light.rs` and `wire.rs`.
- Turning net off (`set_options` with `on` false, `close`) ends every kept
  connection with an application close code, then waits at most `CLOSE_WAIT`
  (500 ms, `lib.rs`) for the router and endpoint to finish closing; the keeper
  and the blobs hook are aborted first, and router shutdown continues on the
  runtime after the wait while this `Net` remains alive. `close(self)` can drop
  the last `Net` and its runtime after that wait. Then `Store::shutdown` gets
  its own wait to close the database before a reopen; a rebuild waits for
  router shutdown to finish within `ENDPOINT_WAIT` (5 s, including unit tests)
  before starting its new endpoint (5.1).

N4 part 2 notes (built, S68):

- Services by configuration (5.1): `reach::services` is a pure function,
  unit tested for each case; the endpoint builder applies it. mDNS is off on
  a loopback bind, so no test builds an endpoint with mDNS or the DHT on:
  they are tested by configuration only. The DHT lookup publishes unfiltered
  (the participant chose it, and a machine with no relay is found only by its
  addresses); the lookup's default would publish a relay address only.
- The book rules (4.5, 5.1): `open` takes `on`, relays and DHT from
  `book.json` when `Options.on` is true; `set_options` writes them and
  `close` does not. `book.json` is written through `reach::update_book`
  (one lock, the other fields kept), also for `anchor_seen`. Test helpers
  open a home and then call `set_options`.
- The relay server (5.10) admits own machines only (W32, NET-F-29); S11 pairs the
  server, and a stranger on the same relay is refused.
- The relay server (5.10) is HTTP; `relay_url` is `http://<addr>/`. node's
  text says `https://<addr>/` (a question for node).
- The cause (5.10, `reach::no_path_cause`), the deadline: a dial gives up at
  `min(connect_timeout, deadline)`; a call whose deadline ends while it is
  connecting is `Unreachable`, not `Timeout`.
- Stored addresses are written when a connection to a machine of the list is
  made or accepted, with the address of the selected IP path (none for a
  relay path), and only when they change.
- `devices` answers carry addresses (4.2); `pairing::take_answer` checks and
  adds them. They are asked for when the list changes (a push, a pull), not
  at every connect.
- Tests: `tests/it/reach.rs` (S11 with an in-process relay on 127.0.0.1, the
  redial from the book, the addresses of a `devices` answer), unit tests in
  `reach.rs` (services, cause, book), `lib.rs` (the switch rules,
  `no_default_services`) and `wire.rs` (the codec).

S13 runs from N1 on. `node` and the `app` views follow N4 in step 8; J8
closes the step.

## Questions for the step 8 design slice (was TECHNICAL 12)


| # | Question | Proposal |
|---|---|---|
| Q1 | 5.4 and 5.8 rest on two library features: adding a file to the iroh-blobs store by reference, and wrapping a protocol handler in iroh's router. | Answered by N1 against iroh 1.4.1, iroh-blobs 0.105.0 and iroh-gossip 0.102.0: both are present. `ImportMode::TryReference` (`api::blobs::AddPathOptions`) leaves a 1 MiB file out of the store (`q1a_blobs_by_reference_keep_no_second_copy`; the store's redb file is preallocated at about 1 MiB whatever it holds, so the test measures growth and the `data/` directory, and a `Copy` import as the control). A wrapper `Gate<P: ProtocolHandler>` that checks `Connection::remote_id()` before it calls the inner `accept`, and forwards `shutdown`, works around `BlobsProtocol` and around `Gossip`, both in one `Router`; a refused node's download fails and the inner handler is not called (`q1b_a_wrapper_admits_a_connection_by_its_remote_key`). |
| Q2 | What does a light machine keep after a search pulled a channel? | **Decided (S59).** `Asked` channels stay in the store with no record, like a channel read for a provider today (`dist` 5.11): not held, so not in `heads(None)`, not synced and not refreshed (`dist` 5.12, DD-38). A search shows one only when `node` verified the remote hit against it (`node` 5.4). An install from such a hit gives the channel a `kept` record on the replica, so it stays current through the full machines (`node` 5.3, NO-6). `Log::forget` cleans up at D5. |
| Q4 | (node Q4) Do `Options` and `Limits` derive `Clone`, `Debug` and `Default`? | **Answered (S62).** Yes, both, since N1; `Default` is `on` false, no relays, `dht` false, no relay server, no bind, and the limits and budgets of 4.2 (section 3). |
| Q5 | (node Q5, the N2 part) The anchor is `full` in the device list, but keeps only what the participant's acts there chose (node NO-8). Which machine is a full machine for NET-F-21 and for a light machine's `query` and `need`? | **Answered for N2 (S62).** The list keeps the anchor as `full` (4.3 unchanged; it is the role a lost anchor's restore needs). NET-F-21's "keep everything" binds full replicas only, not the anchor. A light machine asks a full replica first and the anchor only when no full replica is reachable; built in 5.9 (S67). |
| Q3 | How does the app show own machines and their freshness? | **Decided (S59), `app/TECHNICAL.md` 9.8 (stage G).** A machines view with each machine's short key, role, this machine and anchor marks, online or last seen (`PeerUp`, `PeerDown`), and the last pull from it (`Pulled`), kept in memory from `events()`; refusals and unreachable machines with their causes. No heads count: it needs no new op, and the last pull says how current a machine keeps this one. The join question, the relay and the DHT switch go through the app's consent view with the texts of `node` 7. |
| Q6 | (node Q3) Does a hint make a light machine pull any channel any machine tells? | **Answered (N3).** No: a full machine acts for any channel; a light machine only for a channel in `holdings.heads(None)` (5.7). |

