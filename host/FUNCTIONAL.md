# host: functional specification

What `host` does, free of implementation. `host` is split into capabilities, each with its own
FUNCTIONAL and TECHNICAL in its folder; this index holds the map, the terms more than one capability
uses, and the requirements that span them. Ids `HOST-F-<n>`, in every capability. Each requirement
traces to `spec/FUNCTIONAL.md`. The fixture mods named in the scenarios (`counter`, `echo`, `hog`,
`shelf`, `recs`, `net`) are defined in TECHNICAL 13.1.

Two versions of the host interface run side by side, `watane:host@0.1.0` and `@0.2.0`. A
requirement or section states the rule for a 0.1.0 mod; a note "For a 0.2.0 mod" states where a
0.2.0 mod differs. Both are current.

## 0. Capabilities

Each capability has a charter (`<capability>/VISION.md`) under `VISION.md`: what belongs in it, and what belongs elsewhere.

| Capability | Responsibility | Offers to the others | Code | TECHNICAL sections |
|---|---|---|---|---|
| [catalog](catalog/FUNCTIONAL.md) | the homes, the catalog of installed mods, their plans, installs, grants, binds and releases, and the requests of a manager | the installed mods, their links, grants and binds, read by the runtime at each call; a plan and its install for the edge and the app | `src/home.rs`, `src/catalog.rs`, `src/manage.rs` | 2.4, 3, 4, 5, 6.10 |
| [runtime](runtime/FUNCTIONAL.md) | running mods: the engine, limits, the linker and host interfaces, the call algorithm, state, events and collects, and the contract harness | a call into a mod, with its caller, limits and committed state; event delivery | `src/runtime/`, `src/state.rs`, `src/harness.rs`, `src/preview_caller.rs`, `src/identity_sign.rs`, `src/picked_folder.rs`, `src/followed_read.rs`, `src/env.rs` | 2.5, 2.6, 6, 7, 9 |
| [edge](edge/FUNCTIONAL.md) | what reaches the host from outside the mods: the HTTP server, pages and their events, tools over MCP, the local API, the confirmation the app answers, and the program `watane` | the HTTP routes and the `Confirm` trait the app implements | `src/server.rs`, `src/pages.rs`, `src/bus.rs` (page bus), `src/watane.js`, `src/tools.rs`, `src/api.rs`, `src/confirm.rs`, `src/bin/` | 8, 9.3, 10, 11, 12 |
| [agent](agent/FUNCTIONAL.md) | the agent layer apart from Claude Code: streams, requests and timers, callers and consents, HTTPS and accounts, agent tools | streams, timers, consents and toolsets for mods and for the claude capability | `src/agent/` except `src/agent/claude/` | 19 |
| [claude](claude/FUNCTIONAL.md) | running Claude Code for a mod: the launch grammar, the process, its input and output, and the protected files | a Claude Code session to a mod that holds the grant | `src/agent/claude/`, `src/agent/accounts.rs` | 19.3 |

## 1. Terms

| Term | Meaning here |
|---|---|
| home | One data directory with one running host. A home is a participant home or a preview home, fixed at creation. |
| local name | The name that a host gives an installed mod. It names the page origin and the tools. |
| identity (of a mod) | `<publisher>/<slug>`, or `local/<slug>` for a local mod. An update keeps it. In host's documents a bare "identity" means this; the participant's key pair is the project's identity. |
| call | One call of a function of an interface that a mod exports from its own package. |
| top-level call | A call that a page, an agent or an event delivery starts. Its nested calls share its budget. |
| link | The binding of an import or a subscription of a mod to one installed provider. |
| plan | What an install would do: the mods, their grants, their providers, and what is missing. |

A host has no app, or one app, in its own process: the app answers each confirmation.

## 2. Requirements

### 2.1 Failures (serves V3, V5)

- **HOST-F-20** The host must report each failure with a fixed machine-readable code and a message that names the cause. Traces: F-MAKE-5, F-QUAL-3.

## 3. Scenarios

Each scenario names the requirements it checks. A test drives the public
API, the HTTP server or the program `watane`.

Each capability lists its own scenarios; none crosses capabilities yet.
