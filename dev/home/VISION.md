# dev home: vision

Home is the one place in `dev` that talks to a running watane: it runs a
mod in a preview home of its own, hands a mod to the participant's home to
install or publish, and gets the releases a maker builds on.

## Why

A mod is only useful once it runs and once the participant has approved
it (dev vision). Every request that reaches a running host or app, and
every answer that comes back, goes through one capability, so the rule
that the participant approves each step is checked in one place.

## Role

Interfacer.

## Goals served

| Goal | How home serves it |
|---|---|
| V3 Cheap making | A preview runs a mod seconds after its build, and keeps its data across changes. |
| V5 Safe by default | A mod is installed or published only through the participant's home, which asks the participant. |
| V2 Stigmergy | A maker starts from, or depends on, another participant's release, verified by the participant's home. |

## Responsibilities

- does the preview: its own home, the mod and its local providers in it, and its addresses;
- knows the local providers of a mod and the order in which they go;
- does handing a mod to the participant's running home, to install or publish, and reports the answer;
- does searching and getting releases through the participant's running app, as a provider or a starting point.

## Secrets

How a running host or app is found and asked; how a preview is kept and
reused.

## Never

- **dev:VB10** Never decides an install or a publish: the participant answers in `app`.
- **dev:VB11** Never builds or tests a mod itself: the make capability does.
- **dev:VB12** Never pushes to a code host: the share capability does.

## Collaborators

Relies on the make capability for the test pipeline, on the fakes
capability for the stand-ins a preview offers, on the runner of mods for
previews, and on the participant's window for approvals and
releases. Relied on by the share capability for a publish and a verified
release, and by the release capability for its commands on a stage.

## Success

- A preview gives a page address and a toolset token in seconds after the
  first build, and a second preview keeps the data.
- An install or a publish returns when the participant answers, with the answer.
- A maker starts a mod from another participant's release and previews it with no network.
