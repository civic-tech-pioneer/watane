# dev: vision

`dev` is the one place that lets a maker and their coding agent make a mod:
create, check, build, test and preview it, and then hand it to the
participant for approval.

## Why

A coding agent can write code, but it does not know the watane constraints,
and it must not get authority. Its row in the project TECHNICAL says it lets
a maker and a coding agent make a mod. `dev` is one command line for that.
Its commands are its product. Each command gives a result that an agent can
read and act on without a person.

## Role

Service provider and interfacer.

## Goals served

| Goal | How `dev` serves it |
|---|---|
| V3 Cheap making | A template that passes its tests at once, results that name the fix, and a preview in the same session. |
| V5 Safe by default | A build that runs no code of the mod on the device, outside a sandbox. A mod is installed or published only through the home host, which asks the participant. |
| V2 Stigmergy | Contract tests with fakes let a maker build on the interface of another mod, and a maker can start from another participant's release. |
| V4 No center | No watane account, no key, no server. The build is offline. |

## Responsibilities

- does making a mod on the maker's device: the template, the check, the build and the tests;
- does running a mod in a preview home of its own;
- does handing a mod to the participant's running home, to install or publish, and reporting the answer;
- does building on another participant's release: starting from it, or depending on it;
- does sharing a published mod's source and site through the maker's own code host account;
- knows the pinned and verified inputs of a release-managed project, and asks for its unattended release;
- does the stand-ins for the agent layer's outside parties, for tests and previews;
- decides the result of each command: its code, its fix, and its exit class.

## Secrets

How a mod is built and tested in isolation; where dev keeps its cache and
the folders of local providers; how it finds a running host.

## Never

- **dev:VB1** Never holds a key, signs, or approves anything: `dist` signs, a participant-authorized release workflow signs the releases of a release-managed project, and the participant approves in `app`.
- **dev:VB2** Never runs a mod for use, or installs a mod in a home other than its own preview home: `host` runs mods, on the participant's confirmation.
- **dev:VB3** Never opens a network connection, except to a running home on the same device: `dist` reads public channels, and the maker's own tools reach the code host.
- **dev:VB4** Never installs build tools or fetches dependencies: `install` puts the tools on the machine.
- **dev:VB5** Never runs code of the mod, or of its tests, natively on the device: the host's runtime runs them confined.
- **dev:VB6** Never writes the code of a mod: the coding agent does.

## Collaborators

Relies on the definer of what a mod is, on the runner of mods, on the
publisher's keyless verifier for pinned inputs, and on the participant's
window for every approval. Relied on by makers and their
coding agents, and by the tests of the other subsystems for the agent
layer's stand-ins.

## Success

- A coding agent that has never seen watane creates a mod, reads the guide
  in its new folder, and gets a mod that passes its tests with no help from
  a person.
- Each failure names a code, a file and line where it has one, and a fix.
  The agent fixes the cause in the next try.
- A preview gives a page address and a token for agents in seconds after the
  first build. A second preview shows the change and keeps the preview
  data.
- An install or a publish returns when the participant answers in the app,
  with the answer.
- The first journey, from a description to a previewed mod, passes on the
  real programs.
