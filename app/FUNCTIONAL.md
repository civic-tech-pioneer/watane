# app: functional specification

What the app does, free of implementation. "The app" is the desktop
application of FUNCTIONAL.md section 1. Ids `APP-F-<n>`. Each `Traces:`
line cites spec/FUNCTIONAL.md. J1 needs nothing from the app (it uses a
preview). The app is split into capabilities, each with its own
FUNCTIONAL and TECHNICAL in its folder; this index holds the map and the requirements that span
them.

## Capabilities

Each capability has a charter (`<capability>/VISION.md`) under `VISION.md`: what belongs in it, and what belongs elsewhere.

| Capability | Responsibility (one line) | Offers to the others | Code | Sections |
|---|---|---|---|---|
| [consent](consent/FUNCTIONAL.md) | asks the participant, in a view no mod can cover or imitate, and words each grant | a request in the consent view and its answer; the grant words | `src/consent.rs`, `src/mark.rs`, `src/words.rs` | 4, 5.2, 6, 17 |
| [windows](windows/FUNCTIONAL.md) | shows each mod's page in a window of its own, and the manager and Settings in the main window | opens and closes mod windows; shows the others' state | `src/views.rs`, `src/main_mod.rs`, `ui/` | 5, 5.1, 5.3, 5.4 |
| [channels](channels/FUNCTIONAL.md) | keeps the participant's identity and publishes, follows, finds and fetches releases | publish, follow, find, fetch; publisher names | `src/api.rs`, `src/confirm.rs`, `src/find.rs`, `src/build_on.rs`, `src/configuration.rs` | 8, 9, 9.1 to 9.7 |
| [machines](machines/FUNCTIONAL.md) | joins this home to the participant's own machines and shows them | replica or not; where a result came from | `src/machines.rs` | 9.8 |
| [agents](agents/FUNCTIONAL.md) | keeps the participant's agent accounts and hands them to the host in process only | the accounts to the host, in process; agent consent words | `src/accounts.rs`, `src/chatgpt.rs`, `src/claude_bin.rs` | 19 |

## Requirements

### Start and library (serves V1)

- **APP-F-1** When the app starts, the app must open the home of the participant, run its host in the app process, and serve the host on the loopback interface. Traces: F-APP-1, J2.
- **APP-F-2** If the app cannot open the home, then the app must show the cause, run no mod, and accept no request. A busy loopback port keeps the main window open with `Port P is in use, maybe by another watane app. Start this one with --port <n> or WATANE_PORT=<n> to use another port, or --port 0 for any free port.` The same line goes to stderr once. Traces: F-QUAL-3.
- **APP-F-3** The manager must show a library with one entry for each installed mod: its name, its publisher or "local", its version, and whether it is off, has an update, has a problem or is the main mod. When no mod is installed, the library must show no entry and offer the three ways to add one: a link, an index and a folder. Traces: F-APP-1, J2.
- **APP-F-4** The app must show the consent mark of the home in the header of each app view. Traces: F-APP-4.

### Toolsets and tokens (serves V1, V5)

- **APP-F-25** The participant must be able to define a toolset: a name and a choice of calls of installed mods. The app must name each call by its MCP tool name, derived by the app in Rust, including saved entries whose mod is disabled or unavailable. The participant can remove a saved toolset; its row and token selection disappear, while bound tokens remain as the host leaves them. Traces: F-AGENT-1, F-AGENT-3.
- **APP-F-26** When the participant asks for a token for a toolset and an agent handle, the app must get one from the host and show it once, with the MCP address of the toolset. Traces: F-AGENT-2, W6.
- **APP-F-27** The app must list the active tokens without their secret, and end a token when the participant asks. Traces: F-AGENT-2.

## Scenarios

Each scenario is a test (TECHNICAL 11 names the test). Those of one capability are in its
FUNCTIONAL.

**APP-S-1 Empty start** (APP-F-1, APP-F-3, APP-F-4). Given a new home, when the
app starts, then the library shows no mod entry, the header shows two mark
words, and `<home>/mods/` holds no mod.

**APP-S-2 Install two local mods** (APP-F-12, APP-F-19, APP-F-20). Given the
built folders `reading-list` and `recommendations` (which calls and
subscribes to `reading-list`), when the participant chooses both, then the
consent view lists `reading-list` before `recommendations`, both "local",
with the grant texts of TECHNICAL.md section 4; and when the participant
approves, then both appear in the library and in `<home>/mods/`.

**APP-S-11 Token** (APP-F-25, APP-F-26, APP-F-27). Given a toolset `reader` with
the list tool of `reading-list`, when the participant asks for a token for
handle `claude`, then an MCP `tools/call` of that tool with that token
succeeds; and after the participant ends the token, the same call is
refused as unauthorized.

**APP-S-49 The manager looks as drawn** (APP-F-3, APP-F-77, W37). Given
`desk` (main), `reading-list` with an offer that asks for a new grant, and
`recommendations` disabled, then the library shows `3 mods` and three tiles
in this order: `Desk` marked `Opens at start`, `Reading list` with the
badge `Update` and `Recommendations` with the badge `Off`; selecting `Recommendations`
shows its details beside the tiles with `Call books of Reading list (local)`
and a switch that is on; switching it off withdraws the grant at once.
Updates shows the offer under `Needs you` with `Review…`; `Not now` hides it.
A home with no mod shows `Install your first mod` with the three ways and no
Updates tab.
