# host catalog: vision

The catalog is the one place that knows which mods a home holds and what
each of them may do.

## Why

Every crossing that `host` decides is decided from the grants the
participant approved (host vision). Those grants, the installed mods and
their links must live in one place that changes only on the participant's
confirmation, so that a call never finds two answers to "may it?".

## Role

Information holder; coordinator of a plan from approval to install.

## Goals served

| Goal | How the catalog serves it |
|---|---|
| V1 Own environment | A home holds only the mods its participant installed, and keeps them over a restart. |
| V2 Stigmergy | It binds a mod's imports to the providers in the home, so mods of different makers work together. |
| V5 Safe by default | Nothing is added, granted or bound without the participant's confirmation; a manager only asks. |
| V6 Chosen trust | A release of another participant enters only after its signature and package check out. |

## Responsibilities

- knows the homes, the mods installed in each, their links, grants and binds;
- decides a plan: which mods to add or update, in which order, and what the participant must confirm;
- does an install or an update as one step that either completes or leaves the home as it was;
- decides whether a release of another participant may enter the home;
- knows what a manager asked for, and acts on it only after the participant's answer.

## Secrets

How the catalog is stored and kept consistent over a crash; how a plan is ordered.

## Never

- **host:VB7** Never runs a mod or holds a mod's state: the runtime does.
- **host:VB8** Never asks the participant itself: the edge carries the confirmation, the app answers it.
- **host:VB9** Never fetches or signs a package: the caller supplies it (host vision).
- **host:VB10** Never grants on a manager's word alone: only the participant's confirmation adds a grant.

## Collaborators

Relied on by the runtime (who may call what), the edge (plans, installs and
requests from outside) and the agent capability (grants it checks).

## Success

- J2: two mods install in one plan with the provider first, and stop at a withdrawn grant.
- J3: a changed byte in a release gives a refusal that names the cause, and the home is unchanged.
