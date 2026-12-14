# app channels: vision

Channels is the one place in `app` that publishes, follows, finds and
fetches releases for the participant and for local programs.

## Why

The participant publishes on a channel of their own and installs from the
channels of others (app vision). One capability holds the identity, the
followed channels and the indexes, so a publish, a follow and a search
agree on who is who.

## Role

Service provider.

## Goals served

| Goal | How channels serves it |
|---|---|
| V2 Stigmergy | A published mod becomes a link others install from, and others build on it. |
| V4 No center | The identity is made on the device; publishing writes a folder, not a service. |
| V6 Chosen trust | Search reads only the indexes the participant chose; each result names its publisher and verification. |

## Responsibilities

- knows the participant's identity, site and backup;
- does publishing, withdrawing and listing releases, after the participant's yes;
- does following channels and refreshing them, and the updates that follow;
- does finding mods in chosen indexes and picking a provider that fits;
- does saving and importing a configuration of the home.

## Secrets

How publishers are named and cached; how a refresh is scheduled; how a
saved configuration is checked.

## Never

- **app:VB12** Never signs or verifies a statement: `dist` and `log` do.
- **app:VB13** Never ranks or recommends results: the project non-goal VB1 forbids it.
- **app:VB14** Never reaches the network of own machines: the machines capability does.

## Collaborators

Relies on the publisher of the home and on the consent capability.
Relied on by the windows capability, by local programs over the local API,
and by the machines capability for the home it opens.

## Success

- The third journey passes on two real apps.
- A tampered file installs nothing and names its cause.
