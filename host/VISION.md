# host: vision

`host` is the one place that runs the installed mods together and decides
every authority they use.

## Why

Mods are useful only together, and safe only when one party guards every
authority. `host` is that party: its row in the project TECHNICAL says it
runs the installed mods together and guards every authority. The same
part runs a preview for a maker and the home of a participant. Every call
between a page, an agent, a mod and the device crosses `host`, and `host`
decides each crossing from the grants that the participant approved.

## Role

Controller and service provider.

## Goals served

| Goal | How `host` serves it |
|---|---|
| V1 Own environment | A home starts empty and holds only the mods that the participant installed. |
| V2 Stigmergy | Mods of different makers run together, wired through their interfaces and events. |
| V3 Cheap making | A preview runs a mod seconds after its build, with the grants it declares, and gives the coding agent a toolset. |
| V5 Safe by default | Every mod runs confined, and nothing installs or gets a grant without the confirmation of the participant. |
| V6 Chosen trust | `host` checks the signature and the package of each release, and trusts no web host. |

## Responsibilities

- knows the mods installed in each home, and their links, grants and binds;
- decides which mods enter a home, and in which order, on the participant's confirmation;
- does every run of a mod: confined, limited, with its state kept and its calls and events wired;
- decides who each request from outside the mods comes from, and what it may reach;
- does a mod's work that lasts beyond one call or reaches outside the device, within the participant's consent;
- does a coding agent's session for a mod that holds the grant for it.

## Secrets

How a mod is isolated and limited; how the installed mods are stored; how
requests from outside reach a mod.

## Never

- **host:VB1** Never a signer, never a fetcher: `host` holds no key and reads no channel or package from a network; `dist` fetches, and the caller supplies every package.
- **host:VB2** Never builds a mod: the maker's own tools do, and `host` loads only built mods.
- **host:VB3** Never shows a window or asks the participant itself: `app` answers each confirmation.
- **host:VB4** Never lets a request carry authority of its own: in a home, only the participant's confirmation adds a mod or a grant.
- **host:VB5** Never keeps data that mods share: each mod has private state, and data moves only through calls and events that the participant granted.
- **host:VB6** Never talks to another machine of the participant: `net` and `node` do.

## Collaborators

Relies on the definer of what a mod is and on the maker of verifiable
statements. Relied on by the maker's preview, the participant's window,
and the mods themselves.

## Success

- J1: a coding agent starts a preview. The preview serves the page, and
  the agent calls the mod with the token it was given.
- J2: in the app, two mods install in one plan with the provider first, call
  each other, react to events, keep their state over a restart, and stop at
  a withdrawn grant.
- J3: a release of another participant installs only when its signature and
  package check out, and a changed byte gives a refusal that names the
  cause.
- A hostile mod in any of these journeys cannot read another mod's state,
  reach the device, call an ungranted interface, or run without limit.
