# host claude: vision

The claude capability is the one place that runs the participant's coding agent for a mod, as a program on the device.

## Why

Running an agent program on the device is the widest authority a mod can
ask for. It stays safe only if one place fixes what may be launched, what
may be said to it and which of the participant's files stay out of its
reach, and refuses everything else.

## Role

Controller of one external process.

## Goals served

| Goal | How the claude capability serves it |
|---|---|
| V3 Cheap making | A mod offers its participant a coding agent session in a workspace. |
| V5 Safe by default | Only a granted mod launches it, from a closed set of choices, and the participant's credentials stay out of its reach. |

## Responsibilities

- decides whether a launch is allowed: the grant, the launch grammar, the workspace consent;
- does the process: start, input, output and end;
- decides what a mod may write to the session, and refuses the rest;
- knows the participant's files the session must never reach: credentials and the home's catalog.

## Secrets

The exact launch arguments and the format of the session's input and output.

## Never

- **host:VB23** Never launches any other program on the device: another agent program is a new decision under the host vision.
- **host:VB24** Never holds consents or streams of its own: the agent capability does.
- **host:VB25** Never widens a launch from a mod's input beyond the grammar.

## Collaborators

Relies on the agent capability (streams, consents) and the catalog
(grants). Relied on by mods that hold the grant for a coding agent.

## Success

- A mod without the grant, or with a launch outside the grammar, is refused with the field named.
- A session never reads or changes the participant's credentials or the home's catalog.
- In a preview, the participant's own coding agent never runs.
