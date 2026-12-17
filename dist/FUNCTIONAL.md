# dist: functional specification

What `dist` does, free of implementation. "dist" in a requirement is the
subsystem. "The participant" is the person who owns the home. "The app"
is the product that answers each confirmation. Ids of `spec/` are cited in
`Traces:` lines only. The terms of `spec/` and of `log` (such as
compromised) hold here.

## 1. Terms of this subsystem

| Term | Meaning |
|---|---|
| statement | One signed entry of a channel, of kind `profile`, `release`, `withdraw`, `list`, `include` or `unlist` (W15). |
| listing | A `list` statement (one mod of a channel) or an `include` statement (another index) that no `unlist` ended. |
| chosen index | A channel whose listings the participant chose to search. The own channel is always one. |
| read set | The channels that dist reads for one chosen index: the index, the channels it lists or includes, and the channels that an included index lists. |
| site folder | The folder of plain files that holds the own channel and its packages, ready for a static host. |
| site URL | The address where the maker serves the site folder. |
| link | Text that names a channel by its key and its site URL, and optionally one mod in it by slug. |
| followed channel | A channel of another participant that dist reads and keeps up to date. |
| refresh | One read of the followed channels from their web hosts. |

## 2. Requirements

### 2.1 Identity (serves V4, V5)

- **DIST-F-1** When dist opens a home with no identity, dist must create the identity on the device, with no network contact.
  Traces: F-APP-2, J3.
- **DIST-F-2** When the participant asks for a backup, dist must give the identity as a file protected by a passphrase.
  Traces: F-APP-6.
- **DIST-F-3** When the participant restores a backup while the own channel has no statement, dist must replace the identity, and must sign nothing until the own channel is confirmed: read and verified from its link, or stated by the participant as never published.
  Traces: F-APP-6, F-PUB-7.
- **DIST-F-4** If the link given to confirm the own channel names another key, or its channel cannot be read and verified, then dist must keep the own channel unconfirmed and name the cause.
  Traces: F-APP-6, F-QUAL-3.

### 2.2 Statements and the confirmation floor (serves V5)

- **DIST-F-5** dist must sign exactly the statement approved in the app, or append the exact reserved release through the participant-authorized unattended release signer on the participant's own channel (F-PUB-10).
  Traces: F-AGENT-4, J3.
- **DIST-F-6** If the app refuses a statement, then dist must sign nothing and change no file.
  Traces: F-AGENT-4.
- **DIST-F-7** When dist asks for a confirmation, dist must show the kind of the statement, the key of the own channel, and every field of the body that it will sign. For a release, this includes the size of the package and whether it includes the source.
  Traces: F-AGENT-4, F-APP-4, F-PUB-4.
- **DIST-F-8** When the participant sets a name, dist must append a `profile` statement with that name.
  Traces: F-APP-3, F-INST-1.
- **DIST-F-9** If a name or a reason is empty, too long, or holds a control or direction character, then dist must refuse it before it asks for a confirmation.
  Traces: F-APP-4, F-QUAL-3.
- **DIST-F-10** If the own channel is compromised or not confirmed after a restore, then dist must refuse every new statement before it asks for a confirmation.
  Traces: F-PUB-7, F-APP-6.

### 2.3 Publish (serves V2, V4)

- **DIST-F-11** When the participant publishes a package, dist must append a `release` statement with the release body of that package, which holds its name, version and package id.
  Traces: F-PUB-1, F-PUB-2, J3.
- **DIST-F-12** If the own channel already holds a release with the same slug and version, then dist must refuse the publish, also when that release is withdrawn.
  Traces: F-PUB-2.
- **DIST-F-13** If a provider of the package has no release, then dist must refuse the publish and name the provider.
  Traces: F-PUB-2, F-INST-4.
- **DIST-F-14** If a package is larger than 64 MiB, then dist must refuse the publish.
  Traces: F-PUB-2, F-RUN-3.
- **DIST-F-15** When the participant withdraws a version of the own channel with a reason, dist must append a `withdraw` statement that names that release and the reason.
  Traces: F-PUB-5, J4.
- **DIST-F-16** If the named release is not a release of the own channel, or is already withdrawn, then dist must refuse the withdrawal.
  Traces: F-PUB-5.

### 2.4 Site folder and link (serves V2, V4)

- **DIST-F-17** When dist appends a statement to the own channel, dist must write the own channel and its packages as plain files into the site folder.
  Traces: F-PUB-3, J3.
- **DIST-F-18** When the participant names another folder, dist must write the same files into it and leave every other file in it unchanged.
  Traces: F-PUB-3.
- **DIST-F-19** The site folder must hold only the statements of the own channel and the packages of its releases that are not withdrawn.
  Traces: F-PUB-3, F-PUB-5, F-RUN-2.
- **DIST-F-20** If a folder already holds a channel of another key, or another statement at a position of the own channel, then dist must refuse to write and name the file.
  Traces: F-PUB-7, F-QUAL-3.
- **DIST-F-21** When the participant has set the site URL, dist must give a link to the own channel, and a link to one mod of it.
  Traces: F-PUB-6, J3.

### 2.5 Follow and refresh (serves V2, V5, V6)

- **DIST-F-22** When the participant follows a link, dist must read the channel from its web host, verify each statement against the key in the link, keep the verified statements, and add the channel to the followed channels.
  Traces: F-PUB-6, J3.
- **DIST-F-23** If the first read of a followed link fails, then dist must not add the channel, and must name the cause.
  Traces: F-PUB-6, F-QUAL-3.
- **DIST-F-24** If a file from a web host fails verification, belongs to another key, or holds another position than its name, then dist must keep nothing of that file and name the cause.
  Traces: F-INST-6, F-QUAL-3, J3.
- **DIST-F-25** When the participant asks for a refresh, dist must read each followed channel that is not compromised, and report for each channel its new names, new releases, new withdrawals, unreadable statements and failures.
  Traces: F-PUB-6, F-INST-7, F-INST-8, J4.
- **DIST-F-26** If two valid statements claim one position of a channel, or a statement does not follow the one before it, then dist must mark the channel compromised, keep both statements, report it, and read and fetch nothing more from that channel.
  Traces: F-PUB-7, J4.
- **DIST-F-27** If a web host serves an older state of a channel than dist holds, then dist must keep what it holds and report the channel as behind.
  Traces: F-PUB-6, F-QUAL-3.
- **DIST-F-28** dist must record, for each followed channel, the time of the last read that succeeded.
  Traces: F-FIND-4, F-INST-8.
- **DIST-F-29** When the participant unfollows a channel, dist must stop reading it.
  Traces: F-PUB-6.
- **DIST-F-30** If a link names the own channel, then dist must refuse to follow it.
  Traces: F-PUB-1.
- **DIST-F-61** If a web host answers a read with a server error (HTTP 5xx), then dist must try that read twice more with a short wait, all within the time allowed for the read, and if the host keeps failing, fail within that time and name the URL and the status.
  Traces: F-INST-6, F-QUAL-3, J3.
- **DIST-F-62** When the participant opens, follows or chooses a link that names a new base for a channel dist already knows, dist must keep the new base beside the old ones, and every later read of the channel must check every base.
  Traces: F-PUB-6, F-INST-8.

### 2.6 Fetch (serves V5)

- **DIST-F-31** When the caller asks for the package of a release, dist must give it only after it verified that the release is a statement of a channel that is not compromised, that the release is not withdrawn, and that the BLAKE3 hash of the bytes equals the package id of the release.
  Traces: F-INST-6, J3.
- **DIST-F-32** If the hash of a package differs from the release, or its slug or version differs from the release, then dist must refuse it, keep none of its bytes, and name the cause.
  Traces: F-INST-6, F-QUAL-3, J3.
- **DIST-F-33** When the participant opens a link that names a mod, dist must follow the channel, refresh it, and fetch the newest release of that mod that is not withdrawn.
  Traces: F-INST-1, F-PUB-6, J3.
- **DIST-F-34** dist must keep each verified package on the device, so that a later fetch of the same release needs no network.
  Traces: F-QUAL-1.

### 2.7 Limits and failures (serves V5)

- **DIST-F-35** dist must limit the size and the time of each read from a web host, and stop a read that exceeds a limit.
  Traces: F-RUN-3, F-QUAL-3.
- **DIST-F-36** dist must do every function except a read from a web host with no network.
  Traces: F-QUAL-1.
- **DIST-F-37** When dist refuses or fails, dist must name the cause, the file or address involved, and the statement involved.
  Traces: F-QUAL-3.

### 2.8 Find (serves V2, V6)

- **DIST-F-40** When the participant chooses an index from a link, dist must read it as a channel with the same verification, and then read every channel of its read set.
  Traces: F-FIND-1, F-FIND-2, J4.
- **DIST-F-41** When the participant searches, dist must search the releases of the own channel, the followed channels and the read sets of the chosen indexes by text, publisher and interface, and give a release of another participant only from the verified channel of its publisher.
  Traces: F-FIND-3, F-FIND-4, J4.
- **DIST-F-42** dist must give, for each mod, only its newest version that is not withdrawn, and must mark a result whose channel it could not read since the time of the last read that succeeded.
  Traces: F-FIND-4, F-INST-8.
- **DIST-F-43** dist must read includes one level deep: the listings of an included index count, its own includes do not.
  Traces: F-FIND-1.
- **DIST-F-44** dist must read at most a fixed number of channels because of listings, in all and for each chosen index, and report how many it left out.
  Traces: F-RUN-3, F-QUAL-3.
- **DIST-F-45** dist must search with no network, over what it read before.
  Traces: F-QUAL-1.
- **DIST-F-46** When the participant lists a mod or includes an index, dist must append a `list` or `include` statement with its link and a note; when the participant ends a listing, an `unlist` statement. Each asks for a confirmation (DIST-F-5).
  Traces: F-FIND-1, F-AGENT-4.
- **DIST-F-47** If a listing names the own channel, names a mod with no release that is not withdrawn, repeats a live listing, or its note breaks the text rules, then dist must refuse it before it asks for a confirmation.
  Traces: F-FIND-1, F-QUAL-3.
- **DIST-F-48** A listing must never decide the version, the bytes or the withdrawals of a mod: they come only from the channel of its publisher.
  Traces: F-FIND-4, F-INST-6.
- **DIST-F-49** dist must read a listed channel from every base that listings give on each refresh, within the base and channel limits, and must not read a listed base on the participant's own device or local network.
  Traces: F-FIND-4, V5.

### 2.9 Build on (serves V2, V3)

- **DIST-F-50** When the caller fetches a release of a channel that has no record, dist must read that channel from the bases that live `list` and `include` statements name for its key, in the own channel, the channel of the release that needs it, and the followed, chosen and listed channels, in that order, with the limits and the local-address rule of a listed channel, and verify it against that key. When the stored channel already holds the release, a failed read must not stop the fetch.
- **DIST-F-51** If no such base gives the channel, then dist must refuse the fetch and say that nothing names where that key publishes.
- **DIST-F-52** dist must give, with each fetched release, the link of its publisher's channel that it was read from.
- **DIST-F-54** When a local program asks for a release by its link, dist must read the channel without following it or keeping a record. Traces: F-AGENT-4.
- **DIST-F-53** When the caller searches by origin, dist must give the mods whose newest live release names a release of that publisher and slug as its origin.

### 2.10 Own machines (serves V1, V4)

- **DIST-F-55** When the caller opens a home with no identity, dist must create none, and must read, verify, store and search channels as on a home with one; every signature must then fail and name the cause.
  Traces: F-OWN-3, W33.
- **DIST-F-56** dist must give, from what it stored and with no request, the heads, the entries as their original bytes, the fork proofs and the package files of the channels it holds, and the packages of their live releases that it lacks.
  Traces: F-OWN-4, PG-3.
- **DIST-F-57** When the caller hands it entries or a package from an own machine, dist must verify them as it verifies a web host's, store only what verifies, and keep a channel handed as a full machine's copy, so that a refresh does not drop it.
  Traces: F-OWN-3, F-OWN-4, V5.
- **DIST-F-58** No answer of DIST-F-56 or DIST-F-57 must wait for a read from a web host.
  Traces: F-OWN-4.
- **DIST-F-59** After a restore, dist must confirm the own head from own machines only when it stored and verified exactly the head that the participant picked.
  Traces: F-APP-6, W18.
- **DIST-F-60** dist must delete an identity only when it signed no statement.
  Traces: F-OWN-3, F-PUB-7.

### 2.11 Saved configurations (serves V1, V5)

- **DIST-F-63** dist must decode a canonical saved configuration and resolve each pin to that exact verified release, using its signed channel base, or name why it cannot. It never substitutes a later release. Traces: F-CONF-3, F-CONF-4.

## 3. Acceptance scenarios

Each scenario is one test. "Alice" and "Bob" are two homes on one device.
"The host" is a local HTTP server that serves Alice's site folder.

### Publish, follow and fetch

- **DIST-S-1 Identity offline.** Given an empty home and no network, when dist
  opens it, then an identity exists and a second open gives the same key.
  (DIST-F-1, DIST-F-36)
- **DIST-S-2 Refused publish.** Given an app that refuses, when Alice publishes a
  package, then the publish fails as refused, the own channel has no new
  statement, and the site folder is unchanged. (DIST-F-5, DIST-F-6)
- **DIST-S-3 What is shown is what is signed.** Given an app that records each
  request and approves, when Alice publishes, then the release in the
  request equals the release decoded from the new statement, and the
  request names Alice's key, the size and the source flag. (DIST-F-7,
  DIST-F-11)
- **DIST-S-4 Same version twice.** Given Alice published `reading-list` 1.0.0,
  when she publishes another package with the same slug and version, then
  the publish fails as "version exists" before any confirmation.
  (DIST-F-12)
- **DIST-S-5 Unreleased provider.** Given a package whose provider has no release,
  when Alice publishes it, then the publish fails and names the provider.
  (DIST-F-13)
- **DIST-S-6 Site folder.** Given Alice published two releases and withdrew one,
  when dist writes the site folder, then the folder holds exactly `head`,
  `entries/0` to `entries/2`, and the one package that is not withdrawn,
  and each file has the expected bytes. (DIST-F-17, DIST-F-19)
- **DIST-S-7 Export keeps foreign files.** Given a folder with `index.html` and
  `CNAME`, when Alice exports into it, then both files are unchanged.
  (DIST-F-18)
- **DIST-S-8 Export conflict.** Given a folder that holds Carol's channel, when
  Alice exports into it, then the export fails and names `head`.
  (DIST-F-20)
- **DIST-S-9 Link round trip.** Given Alice set the site URL, when she asks for a
  link of `reading-list`, then the link text parses back to her key, the
  URL and the slug. (DIST-F-21)
- **DIST-S-10 Follow and fetch from a link (J3, dist half).** Given the host
  serves Alice's site folder, when Bob opens Alice's link of
  `reading-list`, then Bob follows Alice, and he gets the package whose
  bytes equal Alice's package, with the release statement that Alice's
  channel holds. (DIST-F-22, DIST-F-31, DIST-F-33)
- **DIST-S-11 Changed package.** Given Bob follows Alice and one byte of the
  package file on the host changed, when Bob fetches the release, then the
  fetch fails as a hash mismatch that names the URL, and Bob's package
  folder holds no file for it. (DIST-F-32)
- **DIST-S-12 Changed statement.** Given one byte of `entries/1` on the host
  changed, when Bob follows the link, then the follow fails with an
  invalid signature at `entries/1`, and Bob holds no entry above seq 0.
  (DIST-F-24)
- **DIST-S-13 Another key.** Given the host serves Carol's channel at Alice's
  URL, when Bob follows Alice's link, then the follow fails as "wrong
  channel" and Bob follows nothing. (DIST-F-24, DIST-F-23)
- **DIST-S-14 Refresh reports.** Given Bob follows Alice, when Alice publishes
  1.1.0, withdraws 1.0.0 and copies her folder to the host, and Bob
  refreshes, then the report for Alice holds one new release (1.1.0) and
  one withdrawal (1.0.0, with Alice's reason), in this order.
  (DIST-F-25)
- **DIST-S-15 Fork (J4 step).** Given Bob follows Alice at seq 2, when the host
  serves a channel with Alice's key and another statement at seq 1, and Bob
  refreshes, then Alice's channel is compromised, the report says so, a
  later fetch of any of Alice's releases fails as compromised, and a
  further refresh makes no request to the host. (DIST-F-26)
- **DIST-S-16 Behind.** Given Bob holds Alice's channel at seq 2, when the host
  serves the state at seq 1, then the refresh reports "behind" and Bob
  still holds seq 2. (DIST-F-27)
- **DIST-S-17 Limits.** Given the host sends a package one byte above the limit,
  or stops sending for longer than the timeout, when Bob fetches, then the
  fetch fails as "too large" or "timeout" and names the URL. (DIST-F-35)
- **DIST-S-18 Offline refetch.** Given Bob fetched a release once, when the host
  stops, then a second fetch of that release succeeds. (DIST-F-34,
  DIST-F-36)
- **DIST-S-19 Restore.** Given Alice's backup and her link, when a new home
  restores the backup, then a publish fails as "own head unconfirmed"
  before the app is asked. When the home confirms the own channel with
  the link and Alice publishes there, then the new statement has the next
  seq of her published channel, and Bob's refresh stores it with no fork.
  A link of another key leaves the channel unconfirmed. (DIST-F-3,
  DIST-F-4, DIST-F-26)
- **DIST-S-20 Bad name.** Given the name `"Al\u{202E}ice"`, when Alice sets it,
  then dist refuses it before the app is asked. (DIST-F-9)

### Indexes and search

"Ivy" owns an index, "Carol" searches. Each home's site folder is served by
its own local host.

- **DIST-S-21 Choose an index.** Given Ivy lists Alice's `reading-list`, when
  Carol chooses Ivy's link, then Carol holds Ivy's and Alice's verified
  channels, `follows.json` marks Ivy as an index and Alice as listed (not
  followed). (DIST-F-40)
- **DIST-S-22 Search finds a verified mod.** Given DIST-S-21, when Carol searches
  `reading`, then one hit is Alice's `reading-list` at its newest version,
  with Alice's profile name and `Via::Index` of Ivy with Ivy's note.
  (DIST-F-41)
- **DIST-S-23 A listing cannot vouch.** Given Ivy lists Alice's key with a base
  that serves Mallory's channel, when Carol chooses Ivy, then the read of
  that base fails as "wrong channel" and no search gives a hit of it.
  (DIST-F-41, DIST-F-48)
- **DIST-S-24 Withdrawn versions are hidden.** Given DIST-S-21 and Alice withdraws her
  newest version, when Carol refreshes and searches, then the hit is the
  version before it; when Alice withdraws every version, there is no hit.
  (DIST-F-42)
- **DIST-S-25 Freshness mark.** Given DIST-S-21 and Alice's host stops, when Carol
  refreshes and searches, then the hit is still there, with
  `unchecked_since` equal to the time of the last read that succeeded.
  (DIST-F-42)
- **DIST-S-26 One level of includes.** Given Ivy includes Jay, Jay lists Ken's
  mod and includes Lou, when Carol chooses Ivy, then the search gives Jay's
  mods and Ken's mod, nothing of Lou, and Lou's host gets no request.
  (DIST-F-43)
- **DIST-S-27 Unlist.** Given DIST-S-21 and Ivy unlists Alice's mod, when Carol
  refreshes, then no hit of Alice remains and her listed record is gone; a
  followed Alice stays. (DIST-F-40, DIST-F-46)
- **DIST-S-28 A compromised index lists nothing.** Given DIST-S-21, when Ivy's channel
  forks, then Carol's search gives no hit through Ivy's listings and Alice
  is no longer read. (DIST-F-26, DIST-F-40)
- **DIST-S-29 Filters.** Given hits that offer, call and subscribe to
  `mods:reading-list/books@0.1.0`, when Carol searches by that interface
  with and without the version, and by Alice's key, then exactly the
  matching hits come back. (DIST-F-41)
- **DIST-S-30 Own listings.** Given an app that refuses, when Ivy lists a mod,
  then nothing is signed. A list of her own channel, of a slug with no
  release, or of a mod already listed fails before the app is asked.
  (DIST-F-46, DIST-F-47)
- **DIST-S-31 Cap.** Given Ivy lists 513 channels and `max_listed` is 512, when
  Carol chooses Ivy, then 512 channels are read and `skipped` is 1.
  (DIST-F-44)
- **DIST-S-32 Offline search.** Given DIST-S-21, when every host stops, then the
  search gives the same hits. (DIST-F-45)
- **DIST-S-33 J4, dist half.** Alice publishes; Ivy lists it; Carol chooses Ivy,
  searches, follows the hit's link and fetches the release; Alice
  publishes 0.2.0 and Carol's refresh reports it; Alice withdraws 0.2.0
  and the refresh reports the withdrawal; a second statement at a used
  position marks Alice compromised and the hit carries that status.
  (DIST-F-40 to DIST-F-42, DIST-F-25, DIST-F-26)
- **DIST-S-34 A stale mirror.** Given Ivy lists Alice with a base that serves
  Alice's channel before her withdrawal, and Jay lists Alice with her real
  base, when Carol chooses Ivy and Jay, then the hit is the version that is
  not withdrawn and has no freshness mark. (DIST-F-49, DIST-F-42)
- **DIST-S-35 No local reads.** Given Ivy lists a mod at `http://127.0.0.1:<p>/`
  and `listed_local` is false, when Carol chooses Ivy, then that server
  gets no request and `skipped` is 1. (DIST-F-49)
  The same holds for `http://localhost./`, and when a listed base answers
  with a redirect to such an address: that target gets no request and the
  read fails with `BadUrl` ("redirects to a local address"); a redirect to a
  non-local host is followed, at most 5 times. A redirect to a scheme other than
  http or https (`socks5://127.0.0.1:<p>/`) gets no request from any read.
  A listed base or redirect target that is a host name resolving to a local
  address is refused the same way (unless an HTTP CONNECT proxy resolves it). A base of a followed or chosen record
  without explicit permission is read as listed. This covers legacy bases,
  listing bases, search hits and fetched releases. A local base gets no
  request, including the first read of a derived follow or index choice.
  Only `follow`, `choose_index`, or `open_link` of the participant's link
  gives its base (TECHNICAL 4.4, DD-48). (DIST-F-49)

### Provider bases

- **DIST-S-36 Provider from a listing.** Given Dave lists Carol's `ratings` in
  his channel, and Eve follows Dave only, when Eve fetches
  `<Carol>/ratings@0.1.0`, then dist reads Carol's channel from the listed
  base, gives the verified package and `link` with that base, and
  `follows.json` has no record for Carol. When the listed base serves a
  channel of another key, the fetch fails with `WrongChannel` and no
  package is kept. (DIST-F-50, DIST-F-52)
- **DIST-S-37 No hint.** Given Eve follows no channel that names Carol, when she
  fetches that release, then the fetch fails with `NotFollowed` and makes
  no request. A listed base on `127.0.0.1` with `listed_local` false gets
  no request either. Given Eve has a listed record for Carol whose base is
  dead and the package is not cached, when Eve's own channel lists Carol at
  a live base, the fetch tries the record's base, then that base, and gives
  the package; the record's bases and timestamps are unchanged (its `seen`
  keeps each base read, 4.4). A redirect target of a provider
  base or of a `read_link` read gets the same address check as the base; a
  refused redirect fails that base, and a provider fetch tries the next
  eligible base. (DIST-F-51)
- **DIST-S-38 Derived.** Given Carol's `ratings` names
  `<Alice>/reading-list@0.1.0` as its origin, and Alice's own channel
  holds `reading-list` 0.2.0, when Eve searches with `origin` (Alice,
  `reading-list`), then the one hit is Carol's `ratings`. (DIST-F-53)
- **DIST-S-39 Trust order and two levels.** Given Eve follows Dave and chooses
  an index of Zed, whose key sorts first, and Zed lists Carol with four
  dead bases, and Dave lists Carol, and Carol lists her provider Gil's
  `tags`, when Eve calls `fetch_for(<Carol>/ratings, Some(Dave))` and then
  `fetch_for(<Gil>/tags, Some(Carol))`, then both succeed, `Fetched.link`
  of `ratings` has Dave's base for Carol, and no dead base is read before
  it. (DIST-F-50)
- **DIST-S-40 Read a link.** When Eve calls `read_link` on Carol's link, then
  she gets the verified package and no record of Carol in `follows.json`.
  The read confers no permission to use the base. No consent is asked. A link on
  `127.0.0.1` with `listed_local` false is `BadUrl`, with no request.
  (DIST-F-54)
- **DIST-S-41 Offline provider.** Given DIST-S-36 done once, when every host stops,
  then the same `fetch_for` gives the cached package. (DIST-F-50)

### Own machines

- **DIST-S-42 Keyless home.** Given an empty home, when dist opens it with no
  identity, then `<home>/log/` has no key file, `identity()` is `None`,
  and publish, set_name, list, backup and confirm_own each give
  `NoIdentity` and ask nothing; Bob's follow and fetch of Alice's mod work
  as in DIST-S-10 and DIST-S-11. (DIST-F-55)
- **DIST-S-43 Drop an unused identity.** Given a home whose identity signed
  nothing, when dist drops it, then the key file is gone and publish gives
  `NoIdentity`. Given one statement, the drop fails with `IdentityInUse`
  and the key file is unchanged. On Windows, dropping an unused identity
  also refuses and leaves the key file intact because a durable directory
  flush is unavailable. (DIST-F-60)
- **DIST-S-44 Holder answers and ingest.** Given Bob's home holding Alice's
  channel, then `heads`, `entries` and `fork` give the stored bytes. When a
  keyless home ingests those entries as `Kept`, then it stores them and
  its `follows.json` has a record with only `kept`; a refresh and an
  unfollow keep it; an entry with one changed byte is not stored.
  (DIST-F-56, DIST-F-57)
- **DIST-S-45 Bounded keep.** Given `max_kept` 2 and two kept channels, when a
  third is ingested as `Kept`, then it gives `NotWanted` and stores
  nothing; as `Asked`, it is stored with no record and not in `heads(None)`.
  (DIST-F-57)
- **DIST-S-46 Package from a machine.** Given a keyless home that holds Alice's
  release entry, when it stores the package file from another home, then
  `fetch` gives it with no request; a file with one changed byte gives
  `HashMismatch` and no package file. (DIST-F-57)
- **DIST-S-47 No wait.** Given a refresh that waits on a host that answers after
  20 s, when another thread calls `heads(None)`, `entries` and `ingest`,
  then each returns within 1 s. (DIST-F-58)
- **DIST-S-48 Own head from own machines.** Given a restored identity whose own
  entries 0 to 2 were ingested, when the caller confirms seq 2 with the id
  of entry 2, then the next statement has seq 3; with another id or seq 1
  it gives `HeadNotStored` and a statement stays `OwnHeadUnconfirmed`.
  (DIST-F-59)

- **DIST-S-49 Pinned fresh-home fetch.** Given a signed configuration and an unfollowed new home, when `fetch_pinned` reads the signed base, it returns the exact verified release and package, or a named missing, withdrawn, unavailable or mismatched difference (a base that serves an older head than this home holds is missing); a newer release is never substituted, and no follow record is added. (DIST-F-63)
- **DIST-S-50 Signed body.** Given an approved grant subset, when dist signs and reopens the configuration, its exact pins, approved grants and bindings survive; a changed file or foreign signer is refused, and a reserved local entry kind is named. (DIST-F-63)
