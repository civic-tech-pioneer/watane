# dev release: vision

Release is the one place in `dev` that keeps a release-managed project's
inputs pinned and verified, and asks for its unattended release.

## Why

A project that releases without a person at the keyboard must build the
same inputs every time and must not sign anything itself (dev vision). One
capability that owns the pins, their verification and the request for the
release keeps those rules together.

## Role

Information holder and coordinator.

## Goals served

| Goal | How release serves it |
|---|---|
| V3 Cheap making | A project's builds and tests work offline on its verified inputs. |
| V5 Safe by default | Every pinned input is verified before use, and the release is signed only by the participant-authorized workflow. |
| V4 No center | Inputs are verified without the app or any server of watane. |

## Responsibilities

- knows the pinned providers and the watane version of a project;
- does preparing a stage of verified inputs on which the other commands run;
- does updating a pin only when the maker asks, and reporting what changed;
- does asking the participant-authorized workflow for a release through the maker's own tools, and following it to its result.

## Secrets

How the pins are stored and verified; how the stage is made.

## Never

- **dev:VB16** Never signs: the participant-authorized release workflow does, with its release-only signer.
- **dev:VB17** Never reads a network source itself: the keyless verifier of `dist` does.
- **dev:VB18** Never chooses a pin: the maker selects each one.

## Collaborators

Relies on the keyless verifier of `dist`, on the make and home
capabilities for the commands it runs on a stage, and on the release
workflow. Relied on by makers of release-managed projects.

## Success

- A project with pinned inputs prepares, builds and tests offline once its inputs are verified.
- A release request reports its stage and its public result, and can resume.
