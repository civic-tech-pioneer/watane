# app machines: vision

Machines is the one place in `app` where the participant turns on, pairs
and sees their own machines.

## Why

A participant may run one identity on several machines (app vision). One
capability holds that view and every call that reaches own machines, so
no other path turns machines on, pairs or reaches out.

## Role

Interfacer.

## Goals served

| Goal | How machines serves it |
|---|---|
| V1 Own environment | The participant's machines share their channels and indexes. |
| V4 No center | Machines meet on the local network or through relays the participant chose. |

## Responsibilities

- does the participant's controls for own machines: turning them on and off, asking for a pairing code, removing a machine;
- knows which machines this home knows, their roles, and whether this home holds the identity;
- decides when to ask the participant before a relay or a public lookup is used;
- knows each refusal of a machine and each machine that cannot be reached.

## Secrets

How the machines view is kept current.

## Never

- **app:VB15** Never lets a mod or a local program reach own machines: the settings of the windows capability are the only way in.
- **app:VB16** Never changes a machine's class without an act of the participant: `net` keeps each class as the participant set it.

## Collaborators

Relies on the joiner of holder and network and on the consent capability.
Relied on by the windows capability, whose settings show own machines, and
by the channels capability, which reads through them.

## Success

- With own machines off, every function works as before.
- A machine pairs only after the participant approves its short key.
