# app machines: vision

Machines is the one place in `app` that joins this home to the
participant's own machines and shows them.

## Why

A participant may run one identity on several machines (app vision). One
capability holds that view and every call with a network side, so no other
path turns machines on, pairs or reaches out.

## Role

Interfacer.

## Goals served

| Goal | How machines serves it |
|---|---|
| V1 Own environment | The participant's machines share their channels and indexes. |
| V4 No center | Machines meet on the local network or through relays the participant chose. |

## Responsibilities

- does turning own machines on and off, pairing and removing machines;
- knows which machines this home knows, their roles, and whether this home holds the identity;
- does the relays and the public lookup of machines, after the participant's yes;
- does showing each refusal and each machine that cannot be reached.

## Secrets

How the machines view is kept current; how a replica home is opened.

## Never

- **app:VB15** Never lets a mod or a local program reach own machines: only the participant turns them on, pairs and removes them, in the settings.
- **app:VB16** Never decides whether a machine is trusted: `net` and `node` do.

## Collaborators

Relies on the holder of own machines and on the consent capability.
Relied on by the channels capability, which reads through it.

## Success

- With own machines off, every function works as before.
- A machine pairs only after the participant approves its short key.
