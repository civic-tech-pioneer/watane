# 2026-11-21: a test that corrupts "the stored copy" by file size hit a temporary

Record, not a contract. `causes::ac2_a_bad_copy_on_the_server_*` failed about 1 run in 25 under
load, in two shapes: `fetch` returned `Ok` with the good package, or the test itself panicked
with "No such file or directory". The product was right; the test was wrong. It waited for "a
file of the package's size exists under the server's home" and then overwrote every such file.
While a machine fetches a package it holds the bytes in `fetch-<pid>-<n>.tmp` in its home, and
the holder writes its cache file through a same-size temporary beside it, before the file
`dist/packages/<id>` exists. When the wait matched such a temporary, the test overwrote it (the
bytes were already read, or the file was already gone) and the real copy was stored good
afterwards, so the light machine read good bytes; or the file vanished between listing and
writing. Bytes that do not match their hash were never accepted: the fetch re-hashes what it
received, and `store_package` re-hashes before it stores. Evidence: the two failing logs of a
loop of six parallel `it causes::` runs (2 failures in 48, panics at the overwrite and at the
`unwrap_err`); the code paths above; after the test waits for and overwrites exactly the
cache file `dist/packages/<id>`, 0 failures in 60 runs. Rule: a test names the file it
corrupts, never finds it by size.

# Moved from TECHNICAL: build plan, gaps and answered questions

Records, not contracts: moved whole from `TECHNICAL.md` when history left the contracts (2026-12-14). Section numbers are those of TECHNICAL at the time.

## Build plan (was TECHNICAL 9)

| Stage | Build | Needs | Done when |
|---|---|---|---|
| 1 Holder | crate and workspace member; `DistHoldings`, `convert.rs`; `Node::open`, `open_keyless`, `dist`, `net`, `machine`, `close`; the wrappers with `net` off | dist S8, log L6 (keyless open, holder methods); net N1 (`Net`, `Holdings`, `Options`) and N2 (`devices`, for `machine` and the open of 5.6) | S1, S2, S3 |
| 2 Machines | `told` and `need` in the wrappers, `installed`, `search`, `join`, `own_hints`, `confirm_own_hint`; `words.rs` | net N4 (light machines, restore, reach) | S4 to S9 |
| 3 Program | `watane-node`: join, run, status, relay, dht; the output of 6.2 | stage 2; net N4 (relay server) | S10 to S13 |

Then app stage G (app 12) builds the views on stage 2, and J8
(`app/tests/it/j8.rs`) closes step 8.

## Gaps found in stage 2 (was TECHNICAL 12)


| Subsystem | Gap |
|---|---|
| `dist` | `InterfaceQuery` has no accessor for its name, so `search` cannot turn a query with an interface into a `net` query (4.3). It sends the remote query with no interface and lets `search_stored` apply the interface (5.4 step 4): correct, but the remote machine may return hits that are then dropped. |
| `net` | A hint is acted on with the machine that delivered it (net 5.7), and iroh-gossip's `delivered_from` is the neighbor that relayed the message, not the machine that told it. In a topic of three machines the hint often reaches a machine through another replica that has not pulled the head yet (seen in S7: the light machine got the server's relay of the laptop's hint, asked the server, which still had the old head, and pulled nothing). The head then waits for the next sync (on connect, or 10 minutes). In about 1 run in 5 of `tests/it/light.rs` the tests of S6 and S7 reconnect (`set_options` off and on, which syncs) after 3 to 5 s without the entry. Fixed in S72 (net 5.7): a machine is asked again every 250 ms, up to 5 s, until its head reaches the hint's seq; each retry asks the next trusted machine with a live link, so a light deliverer that never holds the channel does not stop the pull. The reconnect workaround of `tests/it/light.rs` is removed. |

## Questions (was TECHNICAL 13)

| # | Question | Answer used here |
|---|---|---|
| Q1 | net 3 gives `Net::open` an `Options` with `on`, `relays` and `dht`, and net 5.1 reads the same switches from `book.json`. Which wins at open? | `Options.on` false keeps the endpoint off for that open, whatever `book.json` says. With `Options.on` true, `book.json` decides `on`, the relays and the DHT; a new home's `book.json` has all of them off. `set_options` writes `book.json`. For net N1 to confirm and write into net 3 and 5.1. |
| Q2 | Does `Net::events()` give one receiver or one per call? | node takes no events itself; the app and the program each call it once, and each needs every later event. |
| Q3 | net 5.7 runs a pull for any told channel whose seq is above the holder's. On a light machine that pulls every channel any machine tells, as `Asked`, against NET-F-21 and net Q2. | node assumes the net N3 rule: a light machine acts on a hint only for a channel in `holdings.heads(None)`; a full machine for any channel. For net N3 to write into net 5.7 (outside S59's part of net). |
| Q4 | node 3 derives `Default`, `Clone` and `Debug` on an `Options` that holds `watane_net::Options`. | net's `Options` and `Limits` derive `Clone`, `Debug` and `Default`, with `on` false, `relays` empty, `dht` false, `relay_server` `None` and the limits of net 4.2. For net N1 to write into net 3. |
| Q5 | The anchor is `full` in the device list (net 5.5), but keeps only what the participant's acts there chose (NO-8). | NET-F-21 ("a full machine keeps every channel any own machine holds") holds for full replicas only, and a light machine's `query` and `need` (net 5.9) should prefer a full replica over the anchor, whose search does not cover what only the replicas keep. For net N2 and N4 to write into NET-F-21 and 5.9 (outside S59's part of net). Answered in net 5.9 (S67). |
| Q6 | A query with an interface is three `net.query` calls (4.3), and net 5.9 pulls at most 32 channels per call. | One participant query may then pull up to 96 channels, against the 32 of PEERS 8.2. For net N4: a cap per caller over 5 s, or a `query` that takes several modes; until then node stops pulling in step 3 once the three calls pulled 32. Answered in net 5.9 (S67): the cap of 32 holds per `Net` over 5 s. |

