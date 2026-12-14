# host agent: vision

The agent capability is the one place that lets a mod act over time and
toward the outside world: streams, requests and timers, consents, web
requests and accounts, and tools for agents.

## Why

A mod that drives an agent needs more than a single call: it waits,
streams, reaches a service and acts for a participant. Each of these is an
authority, so each must be held by consent of the participant and
checked in one place, never spread over the mods.

## Role

Service provider; keeper of consents.

## Goals served

| Goal | How the agent capability serves it |
|---|---|
| V2 Stigmergy | Mods exchange streams and requests in order, with backpressure. |
| V3 Cheap making | A coding agent gets the toolset of the mods it builds. |
| V5 Safe by default | A mod reaches a service or an account only with a consent its origin client holds. |

## Responsibilities

- does streams between producers and consumers, in order and bounded;
- does requests and timers that outlive one call;
- knows the consents of each origin client, and decides each crossing that needs one;
- does web requests and account use on a mod's behalf, within its consent;
- knows the tools a mod offers to an agent.

## Secrets

How streams are buffered, how timers persist, and where account secrets are kept.

## Never

- **host:VB19** Never runs an agent program on the device: the claude capability does.
- **host:VB20** Never decides an install or a grant: the catalog does.
- **host:VB21** Never runs mod code outside the runtime's sandbox.
- **host:VB22** Never lets a mod read an account secret: it uses the account, it never holds it.

## Collaborators

Relies on the runtime (calls), the catalog (grants). Relied on by the
claude capability (streams, consents) and the edge (agent tools).

## Success

- A mod with a consent reaches its service; the same mod without it is refused, and the refusal names the consent.
- A slow consumer slows its producer instead of losing items.
