# app agents: vision

Agents is the one place in `app` that keeps the participant's agent
accounts and hands them to the runner of mods in process only.

## Why

Agents act for the participant through their own accounts (app vision).
One capability holds the sign-in, the keys and the coding tool's program,
so no mod ever reads them.

## Role

Information holder.

## Goals served

| Goal | How agents serves it |
|---|---|
| V1 Own environment | The participant's own accounts and tools drive the agents their mods start. |
| V5 Safe by default | No mod reads a sign-in, a key or the program path; each agent consent is asked. |

## Responsibilities

- knows the participant's sign-in with their agent provider, and keeps it current;
- knows the judge keys, each for one provider and one origin;
- knows the coding tool program the participant chose;
- does ending what depends on a sign-in or a key when the participant removes it.

## Secrets

How tokens are kept and renewed; where keys live; how the program's
version is read.

## Never

- **app:VB17** Never shows a credential to a mod or a local program: `host` receives it in process only.
- **app:VB18** Never runs an agent: mods do, through `host`.

## Collaborators

Relies on the consent capability and on the runner of mods. Relied on by
the runner of mods for each account-bound request.

## Success

- A mod page that tries to read a sign-in, a key or the program path gets nothing.
- A withdrawn consent ends what depends on it.
