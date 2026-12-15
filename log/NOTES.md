# log: notes

A record: how the log documents got here. Never cite it as a rule; `FUNCTIONAL.md` and
`TECHNICAL.md` hold the rules.

## Build plan (moved from TECHNICAL section 9)

`log` needs no sibling. It can be built and finished before `dist`. Each
stage ends with `cargo test` and clippy green.

| Stage | Build | Done when | Needs | Fake until then |
|---|---|---|---|---|
| L1 Keys | `key.rs`, `PublicKey`, `EntryId`, text forms; `identity.rs` key file | `key_text.rs`, `identity_file.rs` pass | none | none |
| L2 Entries | `entry.rs`: encode, decode, strict rule | `entry_codec.rs`, `strict_verify.rs` pass | none | none |
| L3 Store | `store.rs`, `schema.sql`, `Log::open/append/ingest/entries/head/status` | `append.rs`, `ingest.rs`, `corrupt.rs`, `concurrency.rs`, `model.rs` pass | none | none |
| L4 Backup | backup format, `export_identity`, `restore_identity`, own-head confirmation | `backup.rs`, `restore_head.rs` pass | none | none |
| L5 Use | `dist` publishes and follows with `Log`; `host` verifies a release with `Entry::decode` | the tests of `dist` and `host` that use `log` pass, then J3 | `dist`, `host` | none in `log`; `dist` and `host` need no fake of `log` |
| L6 Keyless | 5.5: `open_keyless`, `identity() -> Option<PublicKey>`, `drop_identity`, `channels`; `NoIdentity`, `HasIdentity`; the `Option` in `Inner`. `identity()` changes its type, so L6 lands in the same slice as dist S8, whose task adapts dist's calls | `keyless.rs` (S29 to S33) passes; every test of L1 to L5 passes, with `identity()` unwrapped where it is read | none | none |

Step 4 (find) needs no new stage. If `dist` later needs entries of many
channels by kind, a schema version 2 adds an index on a `kind` column; the
`user_version` check is the place for that migration. Not designed now.


## Questions for spec/ (moved from TECHNICAL section 12)

1. **Text form of a public key.** Decided: 52-character z-base-32 (section
   4.1); spec/TECHNICAL.md section 3 names it.
2. **Name of a release.** Decided (spec W16): `<publisher key>/<slug>@<version>`
   outside its channel; the entry id only inside it.
3. **Backup format** (`spec/TECHNICAL.md` section 9, step 3). Proposal used:
   section 4.9, format `watanek1`.
4. **Restore after the first start.** F-APP-2 creates an identity at the
   first start, and F-APP-6 restores one. Proposal used: a restore replaces
   the current identity only if it signed no entry (LOG-F-6). F-APP-6 should
   say so.
5. **Restore and the own head.** After a restore, `log` does not know the
   newest own entry. An append would fork the own channel and mark it
   compromised for every follower (F-PUB-7). Proposal used: no append until
   the caller confirms the head (LOG-F-8). J3 or F-APP-6 should name this
   step; `dist` and `app` need a flow for it.
6. **"The same position" in F-PUB-7.** Proposal used: two entries cannot
   both be in one chain (same seq and other id, or the next seq with another
   prev). Both need the key, so both prove a fork. F-PUB-7 should use this
   wording.
7. **Keychain.** spec/ is silent. Proposal used: a 0600 file, by the threat
   model of section 6; the keychain is a later hardening.
8. **Signature domain.** Proposal used: each signature covers the prefix
   `watane/entry/1` and a zero byte (section 4.4), so a later signature kind
   cannot be confused with an entry. No conflict; record it as a decision.
9. **Unfollow keeps entries.** F-PUB-6 is silent. Proposal used: `log` keeps
   every stored entry and proof (LOG-F-18); `dist` only stops reading.
10. **Range of seq and time.** Proposal used: at most 2^53 − 1, so a JSON
    reader (`watane.js`, the app) never loses precision.

11. **Exposed diagnostic (log).** Include "exposed" in `Error::Exposed` so the message names the refusal required by S2.

12. **Status read check (log).** Clarified section 5.3: status validates the stored channel entries as well as its fork proof, so S26 cannot report a corrupt channel as healthy.

13. **A home with no identity (spec W33).** Decided: stage
    L6, section 5.5. `Log::open_keyless(dir)` opens or creates the store
    and creates no key, and refuses a directory with a key file
    (`HasIdentity`); every signing path gives `NoIdentity`; `identity()`
    is `Option<PublicKey>`. `drop_identity` deletes a key that signed
    nothing, so an app home can join as a replica (`node` 5.5), and
    `channels` lists the stored authors for `dist`'s holder (`dist`
    5.12). No format changes.
14. **Forgetting (`PEERS.md` D5).** `Log::forget(key)` removes a channel
    that no reader needs. Not before D5; until then stored channels only
    grow (`dist` Q12). A later forget keeps the channel's head entry and its
    fork rows (S200 option B).
15. **Invalid stored authors (L6).** `channels` cannot report an invalid
    key through `CorruptStore { author: PublicKey, .. }`. It uses `Storage`
    with an explicit corrupt-store diagnostic instead. The public error
    shape stays unchanged. The L6 oracle uses section 8.1, not another
    `Log`, so it checks the reader independently of the writer.

## Step 4: Find (moved from FUNCTIONAL)

No new function. `dist` reads the status of each channel that an index
names (F-FIND-4) and reports a compromised one (J4) through LOG-F-16 and
LOG-F-19. New statement kinds of an index (W15) need no change in `log`.
