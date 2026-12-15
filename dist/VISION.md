# dist: vision

`dist` is the one place that moves releases between people: it publishes
the participant's channel as plain files, and reads, verifies and finds the
channels of others.

## Why

Its row in the project TECHNICAL says it moves releases between people:
publish, follow, find. A mod becomes a trace for other people only when it
leaves the device, and a person can use a stranger's mod safely only when
they can check who published it and that the bytes are the published bytes.
`dist` does both with plain files on any static web host, so no operator and
no server has to be trusted.

## Role

Service provider and interfacer.

## Goals served

| Goal | How `dist` serves it |
|---|---|
| V1 Own environment | What the participant's own machines hand over is verified as strictly as what a web host serves, so the channels the participant keeps are the same on each machine. |
| V2 Stigmergy | A maker publishes a mod as a release under their own name; others follow the channel from a link, fetch its packages and find releases through indexes. |
| V4 No center | The channel and its packages are plain files that any static host serves. A link carries the key, so the host decides nothing. |
| V5 Safe by default | Every statement and every package is verified before anything leaves `dist`, and every read from a web host is bounded. |
| V6 Chosen trust | The participant chooses the channels they follow and the indexes they search. `dist` has no default channel and no global list. |

## Responsibilities

- decides what the statements about releases, names, withdrawals and listings mean, and which of them a channel may hold together;
- does the appending of each statement of the participant once `app` has confirmed it, or of a reserved release through the signer that the participant authorized;
- does the publishing: writes the own channel and its packages as a folder of plain files, and gives the link to it;
- knows which channels the participant chose to follow, search as indexes or keep for own machines, and keeps them current from their web hosts;
- decides whether a release and its package may be handed over: its channel is not compromised, the release is not withdrawn, and its package is the one the release names;
- does the search over the releases of the channels it reads, by text, publisher, interface and origin;
- knows where the channel of a provider's publisher can be read when no one follows it;
- does the storing of channels and packages from own machines only after it verified them, and answers from that store with no web read;
- decides when a saved configuration may be signed, and resolves each of its pins to exactly the release it names.

## Secrets

How the site folder and the home store channels and packages; how a link is
written; how reads from a web host are limited, retried and ordered across
the bases of a channel.

## Never

- **dist:VB1** Never listens for others or uploads to a host: the maker's own tools copy the folder, and `net` moves data between own machines.
- **dist:VB2** Never plans, installs or runs a mod: `host` does.
- **dist:VB3** Never ranks, curates or keeps a list for everyone: nobody does (VB1).
- **dist:VB4** Never decides whom to trust or which channels to follow: the participant does, in `app`.
- **dist:VB5** Never asks the participant for a confirmation itself: `app` does.
- **dist:VB6** Never defines the signed envelope of a statement, its signature or what makes a channel compromised: `log` does.
- **dist:VB7** Never defines the package or the body of a release: `pkg` does.

## Collaborators

Relies on the keeper of signed statements and on the reader of mod folders
and packages. Relied on by the app, which asks it to publish, follow, find
and fetch; by the maker tools, which read exact releases through it; and by
the network of own machines, which holds and serves channels through it.

## Success

- Alice publishes, confirms once, copies one folder to any static host and
  shares one link. Bob follows the link and receives her verified package;
  a changed byte on the host is refused with its cause named.
- A refresh reports new versions and withdrawals of followed channels; two
  contradicting statements mark a channel compromised and stop every read
  and fetch from it.
- A search gives only releases verified against their publisher's channel,
  hides withdrawn versions and marks a result it could not check.
- A web host can delay statements, but cannot make `dist` accept a changed
  byte or read a device on the participant's own network.
- Every refusal names its cause, and everything except a read from a web
  host works with no network.
