# dev make: vision

Make is the one place in `dev` that turns a mod folder into a checked,
built and tested mod, on the maker's device and with no network.

## Why

Every other command of `dev` starts from a mod that passes its checks and
its tests (dev vision). One capability that owns the template, the check,
the isolated build and both kinds of test keeps those rules in one place,
so no command can skip one.

## Role

Service provider.

## Goals served

| Goal | How make serves it |
|---|---|
| V3 Cheap making | A new mod passes its tests at once, and each failure names its fix. |
| V5 Safe by default | No code of the mod or its tests runs natively; the build sees no secret of the maker and no file outside the mod. |
| V2 Stigmergy | Contract tests with fakes let a maker build on another mod's interface before it is installed. |

## Responsibilities

- knows the template of a new mod and the guide it gives the coding agent;
- decides whether a mod folder is acceptable to build: its files, its manifest and its dependencies;
- does the build: offline, isolated, the same bytes on every device;
- does the unit tests and the contract tests, with fakes for every other mod.

## Secrets

How the build is isolated and made repeatable; how tests are confined and
how a fake answers.

## Never

- **dev:VB7** Never sends a mod anywhere: the home capability sends it to a preview or to the participant's home.
- **dev:VB8** Never reads a release or a network source: the home capability gets releases, and the release capability keeps pinned inputs.
- **dev:VB9** Never runs a mod for use: `host` does, in a preview or a home.

## Collaborators

Relies on the definer of what a mod is and on the runner of mods for its
contract tests. Relied on by the home and release capabilities, which run
its test pipeline first.

## Success

- A new mod from the template passes its unit and contract tests with no change.
- A mod that breaks a rule is refused with the item named, before anything is built.
- Two builds of the same sources on two devices give the same bytes.
