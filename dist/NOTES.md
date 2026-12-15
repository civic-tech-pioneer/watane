# dist: notes

A record: how the dist documents got here. Never cite it as a rule; `FUNCTIONAL.md` and
`TECHNICAL.md` hold the rules.

## Build plan (moved from TECHNICAL section 8)

Until a sibling provides an item, use a stub crate in `stubs/<name>/` of
this folder with the same package name (`watane-log`) and exactly the
items of section 10, and point the path dependency at it. Delete `stubs/`
and restore `../log` as soon as the sibling has the items. Never put a
stub in another subsystem's folder.

| Stage | Build | Needs | Stub until then | Done when |
|---|---|---|---|---|
| S1 | `error`, `link`, `body` (text rules, CBOR), `Options` | `log`: `PublicKey`, `EntryId` text forms; `pkg`: `Slug` | `PublicKey` as 32 bytes with z-base-32 text (`data-encoding`, alphabet `ybndrfg8ejkmcpqxot1uwisza345h769`) | `link_table`, `body_vectors`, `text_rules` pass |
| S2 | `open`, `sign_and_append`, `set_name`, `withdraw`, `view::derive`, `own`, `channel` | `log`: `Log`, `Entry` (L2, L3) | a `log` stub: `Log` with an in-memory chain and real ed25519 (`ed25519-dalek = "3.0"`) | `open_*`, `own_refuse_*` (set_name), `derive_rules` pass |
| S3 | `publish`, `unpacked`, package cache, `export`, `site_dir`, `set_site_url`, `own_link` | `pkg`: section 10 (pkg stages 1, 5, 7) | none: `pkg` needs no sibling, so wait for it | `own_request_*`, `site_*` pass |
| S4 | `http`, `read_channel`, `follow`, `unfollow`, `refresh` | `log`: `ingest`, `status` (L3) | none new | `follow_*`, `refresh_*` pass |
| S5 | `fetch`, `open_link`, `backup`, `restore`, `confirm_own` | `log`: backup and own-head confirmation (L4) | none new | `fetch_*`, `restore_*`, `j3_dist` pass with the real `../log` and `../pkg` |
| S7 | 5.11: provider bases, `fetch_for`, `read_link`; `Fetched.link`; `Query.origin` | nothing new | none | A36 to A41 pass; the step 3 and 4 tests still pass unchanged |
| S8 | 5.12: `open_keyless`, `identity()` and `fingerprint()` as `Option`, `drop_identity`, `NoIdentity` on every signing path; the holder methods, `HeadState`, `Reason`, `Ingested`; kept records (4.4), `ChannelView.kept`, `Via::Kept`, `Options.max_kept`; `keep`, `search_stored`; `confirm_own_head`; the lock rule. Changed tests: each use of `identity()` and `fingerprint()` reads the `Option` | `log` L6 (`open_keyless`, `drop_identity`, `channels`): built in the same slice, since L6 changes `Log::identity` | none | A42 to A48 pass; every step 3 to 5 test passes |
| S6 | `list`, `include`, `unlist` bodies and rules 9 to 14; `Statement` and `Change` additions; `follows.json` fields; the read set, `choose_index`, `drop_index`, `indexes`, three-pass `refresh`; `search`, `Query`, `Hit` and the marks | nothing new: `log` and `pkg` as for S5 | none | `body_vectors` and `derive_rules` with the step 4 rows, `index_*`, `search_*` and `j4_dist` pass; the step 3 tests still pass unchanged |
| S425 slice 1 | `watane-fetch` and its argv, output, exit codes and cache contract (5.7.1) | log keyless verified-cache reads (5.12) and install 4.2 packaging | none | App and helper agree on the same fixtures, and the helper verifies a warm cache with zero requests. |

J3 itself passes only with `host`, `app` and `dev` (spec/TECHNICAL.md
section 8). `app` integrates `dist` after S5.


## Step 5 (moved from TECHNICAL section 11)

Designed in this file (S32): provider bases in 5.7 and 5.11,
`Fetched.link`, and the `origin` filter of 5.10 (F-BUILD-4). No format
changes: the origin is already in the release body (pkg 7), and the hints
are `list` and `include` statements of 4.1.


## Questions for spec/ (moved from TECHNICAL section 12)

| # | Where | Finding | Proposal (used here) |
|---|---|---|---|
| Q1 | TECHNICAL §9, step 3 | The published folder, the link and the bodies are listed as not designed. | Designed in this file (4.1–4.3). Move them out of §9 and point to `dist/TECHNICAL.md`. |
| Q2 | TECHNICAL §3, W14; F-INST-4, J5 | Where to read the channel of a provider's publisher. A provider from a channel that is not followed cannot be fetched. | **Decided (S32, W25, DD-28).** D-A1 names the release (`ReleaseRef`); D-A2 fixes `deps.json` as `mods:<slug>` to a key or null. The base comes from live `list` and `include` statements in the channels the home already reads (5.11); a publish lists its foreign providers in the own channel. |
| Q3 | F-APP-6, F-PUB-7, J3 | A restore of an identity with no copy of its channel starts again at seq 0, and the next publish forks the own channel. | As `log` proposes: no statement until the own head is confirmed. `confirm_own(link)` reads the own channel from its link; `confirm_own(None)` only after the participant states it never published. F-APP-6 should name this step. |
| Q4 | F-PUB-6 | "keeps a followed channel up to date" has no trigger: static files cannot push. | `dist` has no timer. The app calls `refresh` at start, every 10 minutes, and on request (APP-F-36). |
| Q5 | F-PUB-2, F-PUB-5 | Whether the bytes of a withdrawn version stay published. | The statement stays forever, the built-in `site/` removes withdrawn package files (DD-12), and external exports retain them for the maker to remove from the host if needed. |
| Q6 | W15 | The body of `profile` is not specified. | Name only (4.1). The key is the identity; the name is a claim the app shows beside the fingerprint. |
| Q7 | F-PUB-1, F-PUB-7 | One identity on two devices forks its channel. | One device writes at a time. S425 adds an exclusive handoff between the app and the enrolled release workflow (5.2.1). |
| Q8 | TECHNICAL §2 | `app` depends on `host` and `dist` only, but the backup (F-APP-6) is `log`'s. | `dist` passes `backup`, `restore` and `confirm_own` through; only `dist` opens `<home>/log/`. Say so in §2. |
| Q9 | spec/ (none) | spec/ sets no limit on the size of a package; `pkg` drafts 64 MiB. | 64 MiB everywhere: `pkg` refuses at pack and decode, `dist` at publish and as the body limit of a fetch. Name it in spec §3. |
| Q11 | spec TECHNICAL §9, W15 | The four open points of step 4 (S26). | Decided in 4.1, 5.9, 5.10 and DD-18 to DD-24; spec W20 to W23 name them. |
| Q12 | log | A listed channel that no index lists any more leaves its entries in `<home>/log/`; storage grows with every channel ever listed. | Decided: a known limit until `PEERS.md` D5. A later forget keeps the channel's head entry and its fork rows (S200 option B). |
| Q13 | spec W33, `PEERS.md` 6.1 | Step 8: a replica must read, verify and store with no identity, and `node` must serve `net` from the store. | **Decided: stage S8, section 5.12, DD-36 to DD-40.** `open_keyless`, `drop_identity`, `confirm_own_head`; the holder methods; kept records; the lock rule. The proposal was: `Dist::open_keyless(home)` over `Log::open_keyless`; `sign_and_append` and the publish paths give `NoIdentity`. The holder methods of `net/TECHNICAL.md` 3.1, a record reason `kept` for what a full machine keeps, and reads that do not hold the store lock across network calls (`net/REVIEW.md` RV-06). `dist` gains no thread and no dependency on `net`. |
| Q14 | S79, PLAN S54 | A site published minutes ago answers 503 for a while, and a first install then failed. | **Decided (DD-42).** 4.5: a 5xx is tried twice more (250 ms, 500 ms) within the read's own timeout. |
| Q15 | S79, PLAN S54 | Alice moves her site to a new base; a link to it was dropped (`open_link`) or replaced the old base (`follow`). | **Decided (DD-41).** 5.9: a base the participant gives is appended to the record and every base is read. |
| Q10 | dist §5.5 and §5.3 | A restored home can read its release entries but has no packages for the required site export. | DD-13: fetch and verify live packages from the supplied own link before confirming the head and exporting. |

