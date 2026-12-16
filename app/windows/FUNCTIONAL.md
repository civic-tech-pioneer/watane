# app windows: functional specification

What the windows capability of the app does: it shows each mod's page in a window of its own, and the manager and Settings in the main window.
Ids keep their `APP-F-<n>` form, unchanged by the split; requirements that span capabilities are in
[the index](../FUNCTIONAL.md). Each `Traces:` line cites ids of `spec/FUNCTIONAL.md`.

## Terms

None beyond those of the index and `spec/FUNCTIONAL.md`.

## Requirements

### Mod views (serves V5)

- **APP-F-5** When the participant opens a mod that has a page, the app must show that page in a window of its own. The window must load the origin that the host serves for that mod. Traces: F-APP-3, F-RUN-4.
- **APP-F-6** The app must title each mod window with the name of the mod and its publisher, or "local". The page must not change this title. Traces: F-APP-3.
- **APP-F-7** When the participant opens a mod whose window is open, the app must focus that window and open no second one. Traces: F-APP-3.
- **APP-F-8** A mod window must reach no app command and no plugin command. Traces: F-RUN-4, F-APP-4.
- **APP-F-9** If a mod page tries to navigate to another origin, open a new window, or start a download, then the app must refuse it. Traces: F-RUN-4.
- **APP-F-10** Each mod window must start with empty web storage and keep none after it closes. Traces: F-RUN-4, F-INST-5.
- **APP-F-11** When the participant disables or removes a mod, the app must close the window of that mod before it asks the host. Traces: F-INST-5, J2.

### Manage mods (serves V1, V5)

- **APP-F-20** When the participant chooses one or more mod folders, or drops them on the manager, the app must ask the host for a plan of all of them and install the plan after consent. Traces: F-INST-1, F-INST-2, F-INST-4, J2.
- **APP-F-21** If a plan needs a provider that is not installed and not supplied, then the app must name each missing provider and install nothing. Traces: F-INST-4, F-QUAL-3.
- **APP-F-22** The app must show, for each mod, its name and installed version next to each other outside Details, publisher or "local", grants in words, page origin and package id. Traces: F-APP-5.
- **APP-F-93** An any-host grant must appear at install and in mod details in words distinct from a named-host grant. Its text must warn that it can send data to any HTTPS host and point to a gateway mod as the safer route. When both grants are declared, both appear. Traces: F-RUN-10, APP-F-19, APP-F-22.
- **APP-F-23** The participant must be able to open, disable, enable and remove each mod, withdraw each grant, including the any-host grant, and give back a withdrawn or withheld grant. A page whose call is not granted shows `not granted` with the host's message. Traces: F-INST-5, J2.
- **APP-F-24** When the participant removes a mod, the app must ask whether to delete its data, with "keep data" as the default. Traces: F-INST-5.

### Main mod and manager (serves V1)

- **APP-F-62** At start, the app must open the window of the main mod when one is set and enabled, and otherwise the main window with the manager. Traces: F-APP-1, F-APP-7, J10.
- **APP-F-63** The participant must be able to make any installed mod with a page the main mod, and to unset it, in the details of that mod. When no main mod is set and a mod that proposes itself as main is installed new, whether the participant, a local program or a managing mod asked for the install, the app must make it the main mod, and the consent view for that install must say that it becomes the start window: `<name> opens when watane starts, in place of the manager.` An update must never make a mod main. The library must mark the main mod with `Opens at start`. When the main mod is removed, no mod is main. Traces: F-APP-7.
- **APP-F-64** The app menu must hold `Mods…` (⇧⌘M on macOS, Ctrl+Shift+M elsewhere), which opens or focuses the main window on the manager, and `Settings…` (⌘, on macOS, Ctrl+, elsewhere), which opens it on the settings. The usual edit commands (cut, copy, paste, undo, select all) must work in every field and page. The app must quit when its last window other than the consent view closes. Traces: F-APP-7.
- **APP-F-65** The manager must hold the views Library, Find and Updates, and the details of one mod. The views of the identity, the site, the backup, the agents and the own machines must be in Settings, not in the manager. Followed channels and indexes must be in Find. Traces: F-APP-8.
- **APP-F-66** The details of a mod must show its connections, each a link to that mod's details: the mods it calls (`Uses`), the mods whose events or collects it receives (`Adds to`), the mods that call it (`Used by`) and the mods that receive its events or collects (`Extended by`). Following a connection link must open the target details and move keyboard focus to its first control or heading. Only granted links of installed mods count. A mod with none must read `Works on its own: it uses no mod and no mod uses it.` Traces: F-APP-9, J9.
- **APP-F-67** When the participant disables or removes a mod that an enabled mod calls or receives events from, the app must first ask `Disable <name>?` or `Remove <name>?`, naming enabled callers with `These mods use it: <names>.` and enabled subscribers with `These mods extend it: <names>.` Only granted links count. Empty groups are omitted; when both apply, uses comes first, and a mod in both groups appears in both. A mod that only extends it must not be called a user. Disabling or removing the main mod must also ask, and say what then opens at start. The button that confirms a removal that deletes the mod's data must say so; `Cancel` is the default and Escape cancels. Traces: F-APP-9, F-INST-5.
- **APP-F-68** The library must list the main mod first, then the mods with a problem, then those with an update, then the rest by name. It must filter its entries by words in the name or the publisher, and by published or local. When nothing matches, it must say so and link to Find. Traces: F-APP-8.
- **APP-F-69** Updates must list, in this order: the offers that need the participant (a new grant, a withdrawal, a compromised channel), the channels that could not be read, and the updates that installed without a question since the app started, newest first. Traces: F-INST-7, F-INST-8, F-APP-8.
- **APP-F-76** The app views must follow the light or dark appearance of the system. Traces: F-APP-8.
- **APP-F-77** The details of a mod must show each grant in plain words, naming each provider by its mod name, with a switch that takes effect at once; the consent view must keep the exact words of every grant. Traces: F-APP-5, F-INST-5.
- **APP-F-78** When an install that the participant started in the manager adds a new mod, the manager must show the library with that mod selected and say that it is installed. Traces: F-APP-8.
- **APP-F-79** The manager must show that a check for updates is running until it ends, and show where a folder dragged over its window will go before it is dropped. Traces: F-APP-8, F-INST-7.

## Offer

Opens, focuses and closes a mod's window when another capability asks, and shows in the manager and in Settings what the others report.

## Scenarios

Each scenario is a test (TECHNICAL 11 names the test).

**APP-S-6 Hostile page** (APP-F-8, APP-F-9, APP-F-10). Given the installed
fixture mod `hostile`, when its page runs its attacks, then no app command
handler runs for a label `mod-*`, no plugin command succeeds, the test
listener gets no connection, no new window exists, the window URL stays on
its origin, and `<home>/mods/` is unchanged.

**APP-S-7 Fresh storage** (APP-F-10). Given a mod page that wrote localStorage,
when its window closes and opens again, then localStorage is empty.

**APP-S-8 Close on disable** (APP-F-11). Given an open mod window, when the
participant disables the mod, then the window no longer exists.

**APP-S-9 Withdraw a grant** (APP-F-23, J2). Given `recommendations` with its
call grant, when the participant withdraws it and adds a book in
`reading-list`, then the `recommendations` page shows `not granted` with the host's message (`no provider is linked`). With its provider disabled, opening the page shows the host's `disabled or unavailable`; after enabling the provider, the page reads again and clears its error. When the participant gives the grant back in the library, with no consent view, then the page
shows the book again.

**APP-S-10 Remove** (APP-F-24). Given `recommendations`, when the participant
removes it and chooses "delete data", then its folder in `<home>/mods/`
does not exist; after a new install of the same folder, its state is empty.

**APP-S-37 Start in the main mod** (APP-F-62, APP-F-63). Given a home with
`reading-list` and a fixture `desk` whose `mod.toml` has `main = true`,
installed in that order, when the app restarts, then the window
`mod-desk` opens and the main window does not. When `desk` is disabled
and the app restarts, the main window opens on the library.

**APP-S-38 Choose and unset** (APP-F-63). Given APP-S-37, when the participant
makes `reading-list` main, then `<home>/app/main` holds `reading-list\n`;
when they unset it, the file is gone; when they remove the main mod, the
file is gone.

**APP-S-39 Menu** (APP-F-64). Given APP-S-37 with only `mod-desk` open, when the
participant chooses `Mods…`, then the main window opens on the library;
when they close `mod-desk` and then the main window, the app quits.

**APP-S-40 Connections** (APP-F-66). Given `reading-list` and
`recommendations` (which calls and subscribes to it) installed, then the
details of `recommendations` show `Reading list` under `Uses` and under
`Adds to`, and those of `reading-list` show `Recommendations` under
`Used by` and `Extended by`. After the participant withdraws the
call grant, `Uses` and `Used by` are gone.

**APP-S-41 Warn before disable** (APP-F-67). Given APP-S-40, when the participant
disables `reading-list`, then the page names `Recommendations` and
`Cancel` has the focus; Cancel leaves both enabled.

**APP-S-42 Settings apart** (APP-F-65). The library, Find and Updates views
hold no control of identity, site, backup, agents or machines; Settings
holds them all.

**APP-S-50 Light and dark** (APP-F-76). When the system turns dark, the
manager's page and tiles turn dark; back to light, they turn light.

**APP-S-51 Main through a local program** (APP-F-63). Given a running app with
no main mod, when a local program installs `desk` (`main = true`) and the
participant approves the consent view, which says that `desk` becomes the
start window, then `desk` is the main mod and the next start opens its
window. After the participant turns `Opens at start` off, an update of `desk`
leaves no main mod.

**APP-S-52 After install, while checking, while dropping** (APP-F-78,
APP-F-79). Given APP-S-49, when the participant installs `book-club` from
Find and approves the consent view, then the library shows with
`Book club` selected and `Book club is installed.` above the tiles. When
they choose `Check now`, the button reads `Checking…` and cannot be
chosen until the refresh ends, and then `Checked just now` shows. When
they drag a folder over the window, `Drop to install` covers it; when
the drag leaves, it is gone.

**APP-S-53 Disable the main mod** (APP-F-67). Given APP-S-49, when the participant
disables `desk`, then the panel `Disable Desk?` says `Until you enable it,
the manager opens at start.`; when they remove `reading-list` with
`Delete its data` chosen, the confirming button reads `Remove and delete
data`.
