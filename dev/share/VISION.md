# dev share: vision

Share is the one place in `dev` that shares a published mod on the
maker's code host account, with the maker's own tools.

## Why

A release is easier to read, fork and build on when its source lives in a
public repository (dev vision, building on another participant's release).
Sharing touches the maker's account and history, so one capability holds
the rules that keep it to what the participant agreed to publish.

## Role

Interfacer.

## Goals served

| Goal | How share serves it |
|---|---|
| V2 Stigmergy | A published mod's source and site are public, and a derived mod keeps its origin's history. |
| V4 No center | The maker's own account and tools carry it; `dev` holds no token. |

## Responsibilities

- does pushing a published mod's site and source to the maker's repositories;
- decides which files may be pushed: only those of the package the participant agreed to publish;
- does making a derived mod from its origin's repository, only when that holds exactly the verified source.

## Secrets

How repositories are created, joined and forked; how a failed push is
finished.

## Never

- **dev:VB13** Never holds or reads a token: the maker's own tools hold the login.
- **dev:VB14** Never publishes a release: the home capability does, on the participant's answer.
- **dev:VB15** Never rewrites history it did not push: the maker owns the repository.

## Collaborators

Relies on the home capability for a publish and a verified release, and on
the maker's own code host tools. Relied on by makers who share their mods.

## Success

- A first push creates the maker's repositories; a later one adds to them without rewriting anything and marks the release.
- A failed push reports what was pushed and the commands that finish it.
