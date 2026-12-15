# net: vision

`net` is the one place that connects machines directly: dialed by key,
rated by the class the participant gave each, moving the signed objects
that `log` and `dist` already define.

## Why

Without it a channel moves only through a static web host: the maker
copies a folder, a reader polls it. That works with no operator (V4), but a
participant's own machines cannot keep each other current without a host
in between, an always-on machine cannot hold what a laptop reads, and a
host that withholds new statements is caught only by chance. Its row in
the project TECHNICAL says it connects machines directly: node keys,
classes, the wire, pairing, sync. It serves the participant's own
machines.

## Role

Service provider and interfacer.

## Goals served

| Goal | How `net` serves it |
|---|---|
| V4 No center | Machines dial each other by key. Nothing that someone else runs is on by default: no relay, no public lookup, no bootstrap host, no public peer. Each is one choice of the participant. |
| V5 Safe by default | `net` is off until turned on. It passes on only objects that verify, pulls and never accepts a push, forwards nothing, and checks a byte limit before any work. It publishes nothing that ties the participant to a machine or an address. |
| V6 Chosen trust | The participant puts each machine in a class. A class comes only from the participant's own acts (pairing, a ticket), never from a public statement or a measurement. |
| V1 Own environment | The participant's own machines keep each other current, and a light machine uses what a full machine holds. |

## Responsibilities

- knows each machine's node key, and keeps this machine's own;
- knows the class of each machine, set by the participant's own acts only;
- does pairing and keeps the participant's signed list of own machines;
- decides what each caller may ask and how much, before any work;
- does moving signed objects between machines: by pull, checked before they reach the holder;
- does telling the own machines of a new head, and syncing what each one's role needs;
- does reaching machines: on the local network, at known addresses, and through a relay or a public lookup only when the participant chose them.

## Secrets

How machines find and dial each other; the wire between them; how
objects are streamed and checked on the way.

## Never

- **net:VB1** Never a signer of statements: `net` never opens the participant's identity and never holds the participant key; `log` signs statements, and the node key signs only `net`'s own forms.
- **net:VB2** Never a store of channels: entries and packages live in `dist`. `net` asks the holder what it holds and hands it what arrives; the holder verifies and stores.
- **net:VB3** Never a reader of meaning: `net` knows entries, heads, packages and query filters. What a release or a listing means is `dist`'s.
- **net:VB4** Never a translator: `net` passes on the original bytes. It does not re-sign, re-encode or summarise another key's objects; `log` and `dist` define and decode them.
- **net:VB5** Never a trust authority: the class of a machine is the participant's choice, made in `app`. Measurements order machines inside a class; they never change a class.
- **net:VB6** Never a publisher of the participant: no public record names the participant's machines, unless the participant turned on a function that does; `app` asks the participant for that choice.
- **net:VB7** Never a requirement: every function of watane keeps working with `net` off, from static hosts and offline; `dist` reads from web hosts.

## Collaborators

Relies on the decoder of signed statements, and on a holder that verifies
and stores. Relied on by the joiner of holder and network, and through it
by the participant's window and the always-on home.

## Success

- Two machines of one participant pair with one code and a confirmation,
  and keep each other current within seconds, with no static host and no
  endpoint that someone else runs.
- A light machine searches and installs through a full machine, and
  verifies every byte itself.
- A changed byte from any machine is refused, with the machine named.
- A removed machine can no longer read from the participant's other machines.
- After a restore, the own channel's newest statement comes back from a
  full machine.

## Later

- Friends, strangers and public peers, on the same objects and the same wire.
