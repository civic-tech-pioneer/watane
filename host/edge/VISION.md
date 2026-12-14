# host edge: vision

The edge is the one place where anything outside the mods reaches `host`:
pages, tools, the local API, the app's confirmation and the program that
starts it all.

## Why

No request from outside carries authority of its own (host vision). One
boundary that authenticates every request, names its origin and passes it
on as a call keeps that rule checkable in one place.

## Role

Interfacer.

## Goals served

| Goal | How the edge serves it |
|---|---|
| V1 Own environment | The app manages a home through the local API and the participant's confirmations. |
| V2 Stigmergy | A page reaches its mod and the mods it was granted, and receives their events. |
| V3 Cheap making | A preview starts with one command and gives the coding agent a toolset and its token. |
| V5 Safe by default | Every request is tied to an origin and a token, and no request adds authority. |

## Responsibilities

- does serving: pages, their events, tools and the local API;
- decides who a request comes from: the origin of a page, the holder of a token;
- does the asking: it hands a confirmation to the app and returns the answer;
- knows how the program starts and announces where it listens.

## Secrets

How requests reach `host`, and how tokens are made.

## Never

- **host:VB15** Never decides a grant: the catalog does, on the participant's answer.
- **host:VB16** Never runs mod code itself: the runtime does.
- **host:VB17** Never draws a window: the app answers each confirmation in its own process.
- **host:VB18** Never trusts a web host for authority: a request is only what its origin and token prove.

## Collaborators

Relies on the catalog (plans, installs, requests), the runtime (calls) and
the agent capability (agent tools). Relied on by the app and by makers'
coding agents.

## Success

- J1: a coding agent runs a preview; the page is served, and the agent calls the mod with the printed token.
- A request without a valid origin or token is refused before it reaches a mod.
