# app channels: functional specification

What the channels capability of the app does: it keeps the participant's identity and publishes, follows, finds and fetches releases.
Ids keep their `APP-F-<n>` form, unchanged by the split; requirements that span capabilities are in
[the index](../FUNCTIONAL.md). Each `Traces:` line cites ids of `spec/FUNCTIONAL.md`.

## Terms

None beyond those of the index and `spec/FUNCTIONAL.md`.

## Requirements

### Identity and publish (serves V2, V4, V6)

- **APP-F-28** At the first start, the app must create the identity of the participant, with no network contact. Traces: F-APP-2, J3.
- **APP-F-29** The app must show the identity as the profile name and the key fingerprint. The participant must be able to set the profile name, after consent, and the web address of the site folder. The app must show the site folder and the link to the own channel. Traces: F-PUB-1, F-PUB-3, J3.
- **APP-F-30** When the participant asks for a backup, the app must ask for a passphrase twice, refuse a passphrase shorter than 12 characters or two that differ, and write the backup to a file the participant chooses. Traces: F-APP-6.
- **APP-F-31** When the participant restores a backup with its passphrase, the app must replace the identity, and then ask for the link to the own channel or the statement that this identity never published. If the own channel already holds a statement, then the app must refuse the restore and name the cause. Traces: F-APP-6, F-PUB-7.
- **APP-F-32** When a local program asks to publish a package, the app must ask dist to publish it after consent, and answer with the release, the site folder and the link. Traces: F-PUB-2, F-PUB-3, F-AGENT-4, J3, W13.
- **APP-F-33** For a signature, the consent view must show the kind of statement, the signer, and its details with readable names first and the full key or release reference after ` — `: for a release, the mod, the version, the package id and whether the source is included; for a withdrawal, the release and the reason; for a profile, the name. Traces: F-AGENT-4, F-PUB-4, F-PUB-5.
- **APP-F-34** When the participant enters a link, the app must follow its channel. When the link names a release, the app must fetch that release, plan its install with each provider fetched, and install it after consent. Traces: F-PUB-6, F-INST-6, F-INST-4, J3.
- **APP-F-35** The app must show the publisher of each published mod by its profile name and key fingerprint, with "signature verified". Traces: F-APP-3, F-APP-5, J3.
- **APP-F-36** The app must refresh each followed channel at start, every 10 minutes and on request. Traces: F-PUB-6, F-QUAL-1.
- **APP-F-37** If a refresh, a fetch or a verification fails, then the app must show the channel or the release with the cause that dist names. Followed-channel rows show the party label and `Read <ago>`, `Couldn't read: <plain words>` for a failed read, or `Compromised` for a compromised channel. App TECHNICAL 9.3 defines the plain words. Compromised rows explain why the channel cannot be trusted and how to ask for a new link. The Updates card keeps the complete cause of a failed read and leads with the compromise when both apply. The row text omits the base URL and raw status tokens. Following a channel or adding an index disables its button with `aria-busy="true"` and `Following…` or `Adding…` until it settles, then restores the button on success or error. Errors use plain Display text, with each cause once and no Debug or serde diagnostics. A failed index read says `Could not read <index>: <cause>` using its name, else its fingerprint. Mod refresh notices use the same channel name and cause text. A wrong-channel follow names both the served and expected parties, using stored profiles, `you` for the own identity, else fingerprints. Only the latest main-window action may set its error line; a fast retry clears an earlier failure and an older pending failure cannot return. Traces: F-PUB-7, F-QUAL-3, J3.

### Find (serves V2, V6)

- **APP-F-38** The participant must be able to add an index from a link, and to use a followed channel as an index, see each chosen index with its name, fingerprint, state and the number of mods it lists, and drop it. The app must add no index by itself. With only an empty own index, its row is hidden and the add-an-index hint shows alone; a live own listing or include, or another chosen index, shows the own row again. Traces: F-FIND-2, J4, W23.
- **APP-F-43** The participant must be able to search the chosen indexes by words, by publisher and by interface. Each result must show the mod's name, summary and version, its publisher by profile name and fingerprint with "signature verified" (or "compromised", APP-F-44), and the indexes that list it with their notes. An empty search reads `No mods found`. Duplicate direct/through provenance reads once as `listed by Ivy through Alice`; own-index provenance reads `listed by you`. Traces: F-FIND-3, F-FIND-4, F-APP-3, J4.
- **APP-F-44** The app must show when each result's channel was last read, and mark a result whose channel could not be read since then. It must show a result of a compromised channel as compromised, offer no install for it, and say in words why and what the participant can do. Traces: F-FIND-4, F-QUAL-3.
- **APP-F-45** When the participant chooses Install on a result, the app must read and fetch that release and show the install plan in the consent view. It must follow the publisher only after the install succeeds (APP-F-49). Traces: F-FIND-4, F-INST-1, F-INST-6, J4.
- **APP-F-46** The participant must be able to list a mod of a followed channel in the own index with a note, include a followed channel as an index, and end each listing. Each one is a signature in the consent view. An already listed mod says `already listed`; an already included channel says `This channel is already in the index.`, without sequence numbers. Traces: F-FIND-1, F-AGENT-4, APP-F-33.
- **APP-F-39** When a refresh reports a new version that asks for no new grant, the app must ask the host to update with no consent view. When a version asks for a new grant, the app must show the plan in the consent view. A declined update reads `You declined the update to <version>.`; other failures read `Update to <version> failed: <cause>`. Compromise and withdrawal notices take priority. The offer names new grants as `Install <version> — asks for: <text>, <text>` even after a restart; an offer without new grants reads `Install <version>`. Traces: F-INST-7, J4.
- **APP-F-40** When a refresh reports a withdrawn installed version, the app must tell the participant and offer the newest version that is not withdrawn. Own withdrawn releases read `Withdrawn: <reason>`; another publisher's release reads `Withdrawn by the publisher: <reason>`. Invalid withdrawal reasons use dist's cause: `invalid character count` reads `Give a reason of 1 to 280 characters.`; others read `This reason cannot be used: <cause>.` Traces: F-INST-8, J4.

### Build on (serves V2)

- **APP-F-41** When a provider of a mod to install cannot be fetched, the app must show the cause and the released mods of the chosen indexes and followed channels that fit in its place, verified and not compromised, and bind the one the participant picks only after the install consent shows that bind. Every party in picks, binds, grants, origins and index/search views uses its locally stored profile name even if not followed; the own identity reads `you`. With no fitting mod, or no pick, nothing is installed. Traces: F-BUILD-3, W26, J5.
- **APP-F-42** The app must show the release a mod was made from as the publisher's claim, in the details, the install consent and the release signature, and list the mods made from an installed release as far as the chosen indexes list them. An installed derived mod shows `Installed` and no install button. Traces: F-BUILD-1, F-BUILD-4, W24.
- **APP-F-47** When the participant publishes a release that depends on a mod of another publisher, the app must offer to list that mod in the own index, each listing with its own signature, and report which providers are listed. Traces: F-BUILD-2, W25, J5.
- **APP-F-48** When a local program asks for a release by its link, the app must fetch and verify it and answer with the package, and must install, grant, sign and follow nothing. A request with both/neither link and release (including both null) answers 400 `bad_request`, `give link or release`. Non-JSON or wrong-shaped bodies answer 400 `bad_request`, `give link or release: <serde cause>`, keeping the rejection body text. A wrong method on an app API route answers 405 `method_not_allowed` in the common JSON error envelope. Traces: F-BUILD-1, F-BUILD-2, F-AGENT-4.
- **APP-F-49** After it installs a release of a publisher that it does not follow, the app must follow that publisher's channel when it has a link. A declined Find install follows nothing. Traces: F-INST-7, F-INST-8, J5.

### Saved configurations (serves V1, V5)

- **APP-F-89** The app must ask in the consent window before signing a saved configuration, name any invalid or differing part at import, and offer updates on startup without changing a saved file. Only a participant-started new-home import may reuse signed consent. Traces: F-CONF-1 to F-CONF-4, F-INST-15.

## Offer

Publishes, follows, finds and fetches releases for the commands and the local API, and names each publisher by its profile name and fingerprint.

## Scenarios

Each scenario is a test (TECHNICAL 11 names the test).

**APP-S-12 Identity** (APP-F-28, APP-F-30, APP-F-31). Given a new home with the
network disabled, when the app starts, then an identity exists. When the
participant saves a backup and restores it on a second new home, and states
that the identity never published, then both homes show the same
fingerprint. When the second home has published, then a restore is refused
with the cause.

**APP-S-13 Publish** (APP-F-32, APP-F-33). Given a packed mod, when a local
program sends its bytes in `POST /api/publish`, then the consent view shows
"release", the slug, the version and the package id; after approve, the
answer is 200 with the release, the site folder and the link; after deny,
the answer is 403 with code `refused` and the site folder is unchanged.

**APP-S-14 Install from a link** (APP-F-34, APP-F-35, J3). Given Alice's site
folder on a local static server and her link, when Bob enters the link,
then his consent view shows Alice's profile name, her fingerprint and
"signature verified"; after approve, the mod runs in Bob's app.

**APP-S-15 Tampered file** (APP-F-37, J3). Given Alice's site folder on a local
static server, when a byte of the package file changes before Bob enters
the link, then Bob's app shows a cause that names the hash mismatch and
installs nothing.


**APP-S-16 Stay up to date without an index** (APP-F-33, APP-F-36, APP-F-37,
APP-F-39, APP-F-40). Given Carol installed Alice's reading list from a link,
a refresh installs 0.2.0 with unchanged grants without opening consent and
keeps her books. A 0.3.0 update requesting network access shows the new
grant; declining leaves 0.2.0 and shows `You declined the update to 0.3.0.` until a successful
install. Alice sees her releases and withdraws 0.3.0 with reason `breaks
lists`, signing in consent. Carol's next refresh shows that reason and an
`Install 0.2.0` button. Installing it keeps data and asks no question.
A different signed statement at an already read position marks both the
channel and the installed mod as compromised.

**APP-S-17 Add an index** (APP-F-38, J4). Given Ivy's site folder, which lists
Alice's `reading-list`, and Alice's site folder, each on a local static
server, when the participant adds Ivy's link as an index, then the find
view lists Ivy with her name and "1 mod", and no consent view opened.

**APP-S-18 Search and install** (APP-F-43, APP-F-45, J4). Given APP-S-17, when the
participant searches `reading`, then one result shows `reading-list`, its
version, Alice's name and fingerprint with "signature verified", and
"listed by Ivy" with Ivy's note; when the participant installs it and
approves, then the mod runs and Alice is a followed channel.

**APP-S-19 Stale mark** (APP-F-44). Given APP-S-17, when Alice's server stops and the
participant refreshes, then the result still shows, with "could not check
since" and the time of the last read that succeeded.

**APP-S-20 Compromised result** (APP-F-44). Given APP-S-17, when Alice's channel forks,
then the result shows "compromised" and has no install button.

**APP-S-21 List in my index** (APP-F-46). Given the participant follows Alice,
when they list `reading-list` with the note `good for books`, then the
consent view shows "list", the mod `<Alice key>/reading-list`, Alice's
location and the note; after approve, the own site folder has the new
entry; after a later "unlist", another entry.

**APP-S-22 No index at first** (APP-F-38, W23). Given a new home, the find view
lists no index and says to add one from a link.

**APP-S-23 Pick a provider** (APP-F-41, J5). Given Eve follows Dave, whose
`stats` needs Carol's `ratings`, Carol's site is down, and Eve's index
lists Frank's `ratings` (same WIT), when Eve installs `stats`, then a pick
view names Carol's `ratings`, the cause, and one candidate, Frank's; after
she picks it, the install consent shows `stats` with the line
`Frank's ratings in place of Carol's ratings (your pick)`; after approve,
`stats` calls Frank's mod, its grant line reads `Call ... of ratings by
Frank (in place of ratings by Carol)`, and Frank is a followed channel. A `Deny` in the
pick view installs nothing.

**APP-S-24 No fit** (APP-F-41). Given APP-S-23 with Frank's `ratings` lacking an
interface that `stats` calls, when Eve installs `stats`, then no pick view
opens and the error names Carol's `ratings` and says that no mod fits.

**APP-S-25 Made from** (APP-F-42). Given Carol's `ratings` names Alice's
`reading-list@0.1.0` as its origin, when Eve installs it, then the consent
view and the details show `made from` Alice's mod with Alice's name and
`(the publisher says so)`; Alice's `reading-list` details list `ratings`
under the mods made from it.

**APP-S-26 Publish lists the provider** (APP-F-47). Given `stats` depends on
Carol's `ratings`, when Dave publishes `stats` with Carol's link in
`Watane-Provider-Links`, then the consent view asks to sign the release,
then to list `<Carol>/ratings` with the note `used by stats`; after both
approves the answer has `providers: [{provider: "<Carol>/ratings", listed:
true}]`. A `Deny` of the listing keeps the release and gives `listed:
false`.

**APP-S-27 Fetch route** (APP-F-48). Given Carol's site, when `POST /api/fetch`
names her `ratings` link, then the answer is the package bytes with the
headers of `Watane-Release` and `Watane-Package`, no consent view opened,
and Carol is not a followed channel. A link with no slug is 400; with an
`Origin` header, 403.

**APP-S-71 Saved and replayed** (APP-F-89). Given a configuration saved after a Broker consent, an exact new-home import installs only its approved grants. Importing the same file into a continuing home after a withdrawal asks again. A missing provider pin is shown with a cancel or verified replacement choice; a missing top-level pin is shown with its cause and a cancel choice. Replacing a withdrawn top-level release is not done yet (watane#477).

**APP-S-72 Startup offer** (APP-F-89). Given a home started from a pinned release, when its followed channel has a newer release, the app offers it under F-INST-7, and the saved configuration file remains byte-identical.
