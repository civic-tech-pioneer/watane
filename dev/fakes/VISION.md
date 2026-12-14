# dev fakes: vision

Fakes is the one place in watane that stands in for the agent layer's
outside parties, for tests and for a maker's preview.

## Why

The agent layer talks to programs and servers outside watane. Tests of
every subsystem and a maker's preview need them without accounts, money or
the internet (dev vision). One capability owns the stand-ins, so every test
speaks to the same ones.

## Role

Service provider.

## Goals served

| Goal | How fakes serves it |
|---|---|
| V3 Cheap making | A maker previews a mod of the agent layer with no account, from a script. |
| V5 Safe by default | The stand-ins hold no secret and reach no outside server. |

## Responsibilities

- does a stand-in for the coding agent program, from a script, recording what it was sent;
- does a scripted server for the agent's model endpoint and its judge, recording every request;
- does offering the stand-ins to a preview in place of the real ones.

## Secrets

How each stand-in is scripted and how it records.

## Never

- **dev:VB19** Never reaches an outside server or holds a secret: the real agent layer, in `host`, does.
- **dev:VB20** Never runs in the participant's own home: only previews and tests use it; the home capability offers it to a preview.

## Collaborators

Relies on the runner of mods, which starts the stand-ins in a preview.
Relied on by the home capability's preview and by the tests of the other
subsystems.

## Success

- A preview of an agent-layer mod runs with no account, from a script or a default reply.
- A test of another subsystem scripts each outside answer and reads every request it got.
