# app: vision

`app` is the one place that gives the participant a window to use their
mods in, and the one place where every approval happens.

## Why

A participant needs one window to use mods in, and one place that no mod,
agent or tool can imitate, where every approval happens. Its row in the
project TECHNICAL says it gives the participant a window and the one place
for every approval. It puts the runner of mods and the publisher of the
participant's home in one process and answers their confirmations there.

## Role

Interfacer and controller.

## Goals served

| Goal | How `app` serves it |
|---|---|
| V1 Own environment | The manager starts empty and shows only what the participant added; the participant chooses which mod opens at start. |
| V5 Safe by default | In the app the consent view is the only path to an install, a grant or a signature. Mod views reach no app command. |
| V4 No center | The app creates the identity on the device, with no server. It publishes to a folder, not to a service. |
| V2 Stigmergy | The app installs the mods of others from a link and shows where each mod came from. |
| V6 Chosen trust | The app shows the publisher and the verification result of each mod. The participant decides. |

## Responsibilities

- decides how each confirmation is put to the participant, and answers it inside the app's process;
- does the words of each grant, plan and signature, so the participant can judge it;
- does showing each mod's page in a window of its own, apart from the app and from other mods;
- does the manager: the installed mods, how they connect, finding new ones and their updates;
- does the participant's settings: identity, site, backup, own machines and agent accounts;
- does publishing, following, finding and fetching releases for the participant and for local programs;
- knows the participant's agent accounts and hands them to the runner of mods in process only.

## Secrets

How windows are built and isolated; how a request waits for its answer;
where the app keeps its own files; how the local programs reach the
publisher of the home.

## Never

- **app:VB1** Never holds a rule of installing, running, signing or verifying: `host`, `dist`, `pkg` and `log` do, and the same rules hold with no app.
- **app:VB2** Never gives a mod view an app command, a plugin command or a way to answer a confirmation: `host` serves mods only what their grants allow.
- **app:VB3** Never answers a confirmation over the network: the participant answers in the consent view, inside the app's process.
- **app:VB4** Never ranks, curates or recommends mods: the project non-goal VB1 forbids it, and indexes are what participants choose.
- **app:VB5** Never carries statements between people: mods do (project non-goal VB4).

## Collaborators

Relies on the runner of mods, on the publisher and reader of channels, and
on the holder of own machines. Relied on by the participant, and by local
programs that ask the participant's home to install, publish or fetch.

## Success

- The second journey passes on the real app: an empty manager, a plan in
  the consent view, two mods that work together, data after a restart, a
  withdrawn grant and a removal.
- The third journey passes on two real apps: a publish that the participant
  confirms, and an install from a link that shows a verified publisher.
- A hostile mod page reaches no app command, no other origin and no other
  window. A test proves this on every change.
