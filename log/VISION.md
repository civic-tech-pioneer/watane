# log: vision

`log` is the one place that makes and checks the signed statements of a
participant: their identity and their channel.

## Why

With no operator, a person must be able to check who said what, and in
which order, from bytes that any untrusted web host can serve. Its row in
the project TECHNICAL says it makes statements that others can verify.
`log` gives each participant an identity, and a signed, chained channel of
statements. It gives every reader the one strict rule to verify them.

## Role

Information holder and service provider.

## Goals served

| Goal | How `log` serves it |
|---|---|
| V4 No center | An identity is a key that the device creates. A statement verifies with its bytes and the key alone: no account, no server, no trusted host. |
| V5 Safe by default | Each statement is signed and chained. A changed byte, a forged statement or a rewritten history fails, with the cause named. |
| V6 Chosen trust | A person trusts a key, not an authority. Two contradicting statements of one key mark that channel compromised, for every reader in the same way. |
| V2 Stigmergy | Every published trace has an author that a reader can check. |
| V7 Path to explicit collective rationality | A statement carries any kind of body, so later statements need no new form. |

## Responsibilities

- knows the one identity of a home, kept on the device, with no key server or escrow, and keeps its secret part private;
- does every signature with that identity, each in a fixed form, and signs no other bytes;
- knows the one byte form of a statement, and decides by one strict rule whether a statement is valid;
- knows the channels a home holds, in order, and decides when a channel is compromised;
- does the backup and the restore of an identity under a passphrase;
- does the reading, checking and storing of channels in a home that holds no identity.

## Secrets

How the key and the channels are kept on the device; how a statement is
laid out in bytes.

## Never

- **log:VB1** Never moves bytes over a network: `dist` and `net` do.
- **log:VB2** Never reads the meaning of a statement's body or decides which kinds exist: `pkg` and `dist` do.
- **log:VB3** Never chooses which fixed form a signature takes, or when to sign: `dist` does.
- **log:VB4** Never asks the participant for a confirmation: `app` does, before `dist` asks `log` to sign.
- **log:VB5** Never decides whom to trust: `app` does, on the participant's choice.

## Collaborators

Relies on no other part. Relied on by the mover of releases, which opens
it and asks for each signature, and by the runner of mods and the network
of own machines, which read and check statements through it.

## Success

- `dist` and `host` use `log` for every signature and every check; no other
  part of watane accepts a statement that `log` refuses.
- A third party can write a verifier from the published format alone, byte
  for byte, and agree with `log` on every test vector.
- J3 and J4 pass on the real programs: Bob verifies Alice's release, and a
  second statement at a used position marks Alice's channel compromised.
- A statement or a backup made today still verifies and restores in every
  later version.
