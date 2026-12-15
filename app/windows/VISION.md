# app windows: vision

Windows is the one place in `app` that shows each mod's page and the
participant's manager and settings.

## Why

A participant uses mods in windows of their own and manages them in one
place (app vision). One capability holds every window, so isolation and
the manager's design change together.

## Role

Interfacer.

## Goals served

| Goal | How windows serves it |
|---|---|
| V1 Own environment | The participant opens, arranges, turns off and removes mods, and chooses the one that opens at start. |
| V5 Safe by default | Each mod page runs in its own window, with no app command and no storage kept after it closes. |

## Responsibilities

- does each mod's window: open, focus, title, isolation, close;
- does the main window: the manager and the settings, in the human's design;
- knows the main mod and the menu;
- does the warning before a mod that others use is turned off or removed.

## Secrets

How windows are built and isolated; the colours and type of the manager; how
the main mod is kept.

## Never

- **app:VB9** Never asks for the approval of an install, a grant or a signature: the consent capability does.
- **app:VB10** Never decides what a mod may reach: `host` does, from its grants.
- **app:VB11** Never reaches a channel or a release: the channels capability does.

## Collaborators

Relies on the consent capability for each approval, on the channels
capability for what it shows of releases and channels, on the machines
capability for the own machines in the settings, and on the runner of mods
for each mod's page. Relied on by the participant.

## Success

- A hostile page reaches no app command, no other origin and no other window.
- The manager looks as the human's design draws it, in light and dark.
