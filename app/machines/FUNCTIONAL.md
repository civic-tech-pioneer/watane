# app machines: functional specification

What the machines capability of the app does: it joins this home to the participant's own machines and shows them.
Ids keep their `APP-F-<n>` form, unchanged by the split; requirements that span capabilities are in
[the index](../FUNCTIONAL.md). Each `Traces:` line cites ids of `spec/FUNCTIONAL.md`.

## Terms

None beyond those of the index and `spec/FUNCTIONAL.md`.

## Requirements

### Own machines (serves V1, V4)

"Own machines" are the participant's machines that `net` connects (spec
F-OWN). "The anchor" is the home that holds the identity; a "replica"
holds none (W33). A machine is named by its short key (8 characters).

- **APP-F-50** The app must open its home through `node`. With own machines off, every function must work as before. On a replica, the app must show that this home holds no identity and is a full or light machine of the anchor, offer no publish, backup, restore or own listing, and answer a local publish request with `no_identity`. Traces: F-OWN-1, F-OWN-3, F-QUAL-1.
- **APP-F-51** Own machines must be off until the participant turns them on in the main window, after the app showed what turning on does; the participant must be able to turn them off. Traces: F-OWN-1, W32.
- **APP-F-52** On the anchor, the participant must be able to ask for a pairing code for a full or a light machine. The app must show the code, a copy button and the time it stays valid. Traces: F-OWN-2.
- **APP-F-53** When a machine presents a code, the consent view must show the join question with the machine's short key and its role, and the anchor must pair it only on approve; every other end is a no (W19). Traces: F-OWN-2.
- **APP-F-54** On a home whose identity signed no statement, the participant must be able to join own machines with a code. The app must first say that this home's unused identity, named by its fingerprint, will be deleted, with "cancel" as the default, and must show this machine's short key while the anchor's answer is pending. A home whose identity signed a statement must be refused, with the cause. Join must be disabled immediately while a join starts and enabled again on failure. Before the first signature, the consent view must warn that this home can no longer join its other machines. Traces: F-OWN-2, F-OWN-3.
- **APP-F-55** The app must show the own machines: each one's short key, role, whether it is this machine or the anchor, for other machines whether it is online or when it was last seen, and when this machine last pulled from it. This machine's row must say `this machine` without online or last-seen text. On the anchor, the participant must be able to remove a machine after a question, change its role, and set the expiry of the list in days (0 for never). Traces: F-OWN-3, F-OWN-4, F-OWN-6.
- **APP-F-56** The participant must be able to list, add and remove relays. A relay must be added only after the consent view showed what a relay can see. Traces: F-OWN-7, W32.
- **APP-F-57** The participant must be able to turn the DHT on and off. It must be turned on only after the consent view showed what the DHT publishes. Traces: F-OWN-7, F-OWN-8, W32.
- **APP-F-58** The app must show each refusal of a machine and each machine it cannot reach, with the short key and the cause. When no path exists without a relay or the DHT, the text must say so. Traces: F-OWN-7, F-QUAL-3.
- **APP-F-59** On a light machine, a search result that came through another machine must name that machine, and must be verified like any other result. Traces: F-OWN-5, F-FIND-4.
- **APP-F-60** After a restore, the identity view must show the heads of the own channel that own machines report, each with its machine and position, as claims to pick from. The app must confirm the own channel only after the participant picks one, and must offer no pick for a forked head. Traces: F-APP-6, W18.
- **APP-F-61** No mod and no local program must reach any function of this step: no local API route and no mod window command turns machines on, pairs, removes, or changes a relay or the DHT. Traces: F-AGENT-4, F-OWN-7.

## Offer

Says whether this home holds the identity or is a replica, and gives the machines that a search result came through.

## Scenarios

Each scenario is a test (TECHNICAL 11 names the test).

**APP-S-28 Off by default** (APP-F-50, APP-F-51). Given a new home, when the
app starts, then the machines view says own machines are off, no UDP
socket is open, and J3's publish works as before. When the participant
turns them on, the view first shows the text of `node` 7.

**APP-S-29 Pair a full machine** (APP-F-52, APP-F-53, APP-F-55). Given the
anchor's app with own machines on, when the participant asks for a full
code and `watane-node join` uses it, then the consent view shows the
node's short key, the same that the program printed, and "full"; after
approve, the machines view lists both. When a second machine uses a new
code and the participant closes the consent view, the list is unchanged.

**APP-S-30 Join as light** (APP-F-54, APP-F-50). Given a second app home whose
identity signed nothing, when the participant enters a light code, then
the question names that identity's fingerprint; after confirm and the
anchor's approve, the identity view says this home holds no identity,
`<home>/log/identity.key` is gone, and `POST /api/publish` answers 409
`no_identity`. A home that published is refused with the cause, and its
key is unchanged.

**APP-S-31 Manage machines** (APP-F-55). Given APP-S-30, when the participant
removes the light machine on the anchor and confirms, then the full
machine stops serving it; a role change and an expiry of 1 day show in the
machines view of every machine.

**APP-S-32 Relay and DHT** (APP-F-56, APP-F-57). When the participant adds a
relay, the consent view shows the relay text; a deny leaves the list
unchanged, an approve adds it. When the participant turns the DHT on, the
consent view shows the DHT text; after approve it is on; turning it off
asks nothing.

**APP-S-33 Problems named** (APP-F-58). Given a full machine that serves a
changed byte, the machines view shows `refused <short key>: <cause>`.
Given two machines with no path, it shows the cause that names a relay or
the DHT.

**APP-S-34 Results through a machine** (APP-F-59). Given APP-S-30 and the full
machine holding Ivy's index and Alice's channel, when the light machine
searches `reading`, then the result names the full machine's short key
and shows "signature verified"; installing it runs the mod.

**APP-S-35 Restore from machines** (APP-F-60). Given a restored identity on a
new home that paired the full machine with `replace`, then the identity
view lists the full machine's hint with its seq; a publish is refused
until the participant picks it; then the next release has the next seq.

**APP-S-36 No outside path** (APP-F-61). The hostile page's calls of every
command of own machines are refused; no local API route names machines,
relays or the DHT.
