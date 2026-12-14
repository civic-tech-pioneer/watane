# node: vision

`node` is the one place that joins `dist` and `net`: it holds a home's
channels for the participant's own machines, and runs the always-on home
that has no window and no identity.

## Why

`dist` holds the channels and packages of a home and verifies every byte.
`net` connects the participant's own machines and moves signed objects
between them. Neither may know the other: `dist` keeps no thread and no
network but reads from web hosts, and `net` stores no channel. Something
has to join them, and a server in a cupboard needs a program that runs a
home with no window and no identity. Its row in the project TECHNICAL
says it joins `dist` and `net`: the holder, the sync loops, the always-on
program.

## Role

Coordinator and interfacer.

## Goals served

| Goal | How `node` serves it |
|---|---|
| V1 Own environment | The participant's machines keep each other current; a light machine finds and installs through a full one. |
| V4 No center | The always-on home runs on the participant's own hardware. It needs no host, no account and no endpoint that someone else runs; it can be the relay of the participant's own machines. |
| V5 Safe by default | A node home holds no participant key, so a stolen server cannot sign. Everything `net` hands over is verified again by `dist` before it is stored. |
| V6 Chosen trust | Pairing goes through the participant's confirmation in the app; `node` adds no trust rule of its own. |

## Responsibilities

- does the join: it gives `net` access to a home's verified channels, and opens both on one home;
- decides whether a home opens with the participant's identity or without one;
- does telling: it tells `net` when a head moved here;
- does asking: it asks `net` for what a light machine lacks before `dist` reads;
- decides which hits of the participant's other machines a search shows: only those this home verified;
- knows the consent texts the participant reads for each choice about their own machines;
- does the always-on home: the program that runs a home with no window and no identity.

## Secrets

The order in which a home's holder and network open; how answers of other
machines are matched with what this home verified.

## Never

- **node:VB1** Never a rulebook: verification, storage and the statement rules stay in `dist` and `log`; classes, the wire and limits stay in `net`. `node` only calls them in the right order.
- **node:VB2** Never a signer: `node` never asks `dist` to sign on its own; own statements are signed only through the consent that `app` asks.
- **node:VB3** Never a cache of its own: `node` keeps no copy of channels or packages; `dist` holds them.
- **node:VB4** Never a second network: `node` opens no connection of its own. Every byte between machines goes through `net`; every byte from a web host through `dist`.
- **node:VB5** Never a requirement: with `net` off, `node` is a thin pass-through and every function of the home works as before; `dist` alone does the work.

## Collaborators

Relies on the holder of verified channels and packages, and on the
connector of the participant's machines. Relied on by the participant's
window, which reaches both through it, and by the participant who runs an
always-on home.

## Success

- An always-on home on a server, paired as a full machine, holds a
  release within seconds of its publish on the laptop, with no static host.
- A light laptop searches and installs through it and verifies every byte.
- The server's disk holds no participant key.
- With `net` off, a home opened through `node` follows, finds and
  installs as it does without `node`.
