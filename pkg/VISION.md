# pkg: vision

`pkg` is the one place that says what a mod is, what it may ask for, and
what bytes stand for it.

## Why

Every other subsystem handles mods. If two of them read a mod folder, a
package or a release in two ways, a check in one place is a hole in the
other. Its row in the project TECHNICAL says it defines what a mod and a
package are; `host`, `dev` and `dist` build on it.

## Role

Information holder: it defines the forms that every other part reads mods
through.

## Goals served

| Goal | How `pkg` serves it |
|---|---|
| V5 Safe by default | The grants come only from the mod's own contract. A built logic part cannot ask for more than its contract says. Unpacking cannot write outside its folder. |
| V3 Cheap making | Every refusal names the rule, the file and the fix, so a coding agent can act on it alone. |
| V2 Stigmergy | One canonical package and one release body, so a trace means the same bytes for everyone. |
| V4 No center | The package id is a hash of the bytes. A release names it, so any untrusted host can carry the package. |
| V1 Own environment | A mod stays a plain folder that a person can read and change. |

## Responsibilities

- knows what a mod folder holds and each rule it must keep;
- decides the grants a mod asks for, from its contract alone, which is the only list of grants;
- knows the one form of a package, and the id that names it;
- knows the one form of a release body, and decides whether a release, its package and its mod agree;
- knows the one text form of each name that the parts exchange: a slug, a version, an interface, a host, a publisher key, a package id and a release;
- decides when an offered version satisfies a wanted one;
- does the copy of a provider's contract into a mod that depends on it.

## Secrets

How a mod folder is parsed and checked; how a package and a release body are
laid out in bytes.

## Never

- **pkg:VB1** Never runs, links or compiles code, or starts a process: `host` and `dev` do.
- **pkg:VB2** Never signs, verifies a signature, or knows a channel: `log` and `dist` do.
- **pkg:VB3** Never reads the network, a home or an install record: `host` and `dist` do.
- **pkg:VB4** Never decides trust, or what a participant approves: `app` and `host` do.

## Collaborators

Relies on no other part, and depends on no other watane subsystem. Relied on by the runner of mods, the maker's
tools, the mover of releases, and through them the participant's window.

## Success

- `host`, `dev` and `dist` accept and refuse exactly the same mods,
  packages and releases, with the same named rule.
- Equal folders give equal package bytes on every platform a participant
  runs.
- A hostile package cannot write outside its folder, exhaust memory, or
  smuggle an import past the grants.
- J1, J2 and J3 pass with no change to the formats of this subsystem.
