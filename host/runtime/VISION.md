# host runtime: vision

The runtime is the one place that runs a mod: it turns a granted call into
sandboxed work with a limit, a caller and committed state.

## Why

A hostile mod must not read another mod's state, reach the device or run
without limit (host vision). That holds only if every execution of mod
code goes through one place that enforces the sandbox, the limits and the
wiring between mods.

## Role

Service provider; the enforcer of the sandbox.

## Goals served

| Goal | How the runtime serves it |
|---|---|
| V1 Own environment | Each mod keeps its private state over a restart. |
| V2 Stigmergy | Calls between mods and events from one mod to others are delivered as they were wired. |
| V3 Cheap making | A maker checks a mod against its contract before anyone installs it. |
| V5 Safe by default | Each run is sandboxed and limited, and reaches only the interfaces it was granted. |

## Responsibilities

- does a call into a mod: in a sandbox, within its limits, with its caller known to the callee;
- knows and commits each mod's state, so a failed call leaves no partial change;
- decides which host interfaces a mod may reach, from its grants;
- does event delivery and collects from one mod to the mods that listen;
- does the contract check of a mod against the interfaces it declares.

## Secrets

How a mod is confined, how its instances live and end, and how limits are measured.

## Never

- **host:VB11** Never decides what is installed or granted: the catalog does.
- **host:VB12** Never listens on a network or serves a page: the edge does.
- **host:VB13** Never runs a long-lived agent stream, timer or account on its own: the agent capability does.
- **host:VB14** Never shares state between mods: data moves only through granted calls and events.

## Collaborators

Relies on the catalog for grants and binds. Relied on by the edge (calls
from pages and tools) and the agent capability (calls on behalf of an agent).

## Success

- A hostile mod cannot read another mod's state, reach the device, call an ungranted interface, or run without limit.
- J2: two mods call each other, react to events and keep their state over a restart.
