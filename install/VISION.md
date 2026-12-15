# install: vision

`install` is the one place that puts watane on a person's machine, and
upgrades and removes it there.

## Why

Its row in the project TECHNICAL says it puts watane on a machine. Without
it a person gets the programs and the app only by building them from the
source, which needs a toolchain and the whole repository. A person on a
Mac with no developer tools, and a coding agent asked to "install watane",
both need one command that works, says what it did, and leaves the person
in control.

## Role

Service provider and interfacer.

## Goals served

| Goal | How `install` serves it |
|---|---|
| V1 Own environment | The programs and the app land in the person's own folders, as the person's own user; the person can see every file, upgrade with the same command and remove it all while keeping their home. |
| V3 Cheap making | One pasted line, or one command an agent runs, puts the maker tools on the machine, and the toolchain they need is one yes away. |
| V4 No center | The only source is a public release page that anyone can mirror; there is no account, no installer service and no update server. |
| V5 Safe by default | Nothing is written before the download is checked against the checksums of the same release; nothing runs as an administrator, and nothing runs that the person did not ask for. |

## Responsibilities

- does the packing of the programs, the app and the files they need beside them into one archive per platform, with the checksums of the release;
- does the publishing of watane's own release, its archives and checksums, from a reviewed version of the source, and nothing from an unreviewed one;
- does the installing of one release into the person's own folders, only after the download matches its checksums;
- knows every path it installed, and decides from that alone what an upgrade replaces and an uninstall removes;
- decides when the maker's toolchain may be installed: only after a yes that the person typed, never by default;
- does the deleting of the person's home only after the person types the word that asks for it;
- does the telling of what was installed, where, and the next step, and of what the operating system will ask on first open.

## Secrets

Where on the machine each file goes; how a run that fails or is stopped
puts the previous version back; how the release is built, packed and
checked; how a clean machine is made for the proof.

## Never

- **install:VB1** Never decides what the programs and the app do: `host`, `dev`, `node`, `dist` and `app` do; `install` only packs them.
- **install:VB2** Never checks for or fetches a new version on its own: nobody does (the person runs the command again).
- **install:VB3** Never installs the maker's toolchain silently, or anything beyond it: the person does, by answering yes.
- **install:VB4** Never needs an account, a key or a token, and never sends anything about the person or the machine: nobody does: V4 forbids a center.
- **install:VB5** Never asks for administrator rights or writes outside the person's own folders: the operating system's owner does.
- **install:VB6** Never touches the person's data in their home, except a deletion the person typed: `app` and the parts it runs own that data.
- **install:VB7** Never edits the person's shell settings: the person does, with the line `install` prints.

## Collaborators

Relies on the parts whose programs it packs: the runner of mods, the maker
tools, the node of own machines, the release reader and the app. Relied on
by the person and their coding agent, and by the release proof, which
takes its tools from the same archive.

## Success

- On a Mac with no developer tools and no source, one pasted line ends
  with the programs and the app in place, a clear next step, and no file
  outside the person's home.
- After a yes to the toolchain question, the maker tools build a new mod
  with no further setup; with no terminal to ask on, nothing is installed
  and the commands are printed. A person who only uses mods answers no and
  has a working app.
- A download that does not match its checksums installs nothing.
- Running the line again upgrades; an interrupted upgrade leaves the
  previous version working; one command uninstalls and keeps the person's
  home.
- A run on a fresh virtual Mac proves the install with assertions about
  what the machine lacks, not with the account it runs in.
