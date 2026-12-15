# dev: functional specification

What `watane-dev` does, free of implementation. "dev" below is the program
`watane-dev`. Requirement ids are `DEV-F-<n>`, in every capability. Each `Traces:` line cites
ids of `spec/FUNCTIONAL.md`. Each scenario `DEV-S-<n>` is an acceptance
test; TECHNICAL 15.2 names its oracle. `dev` is split into capabilities, each with its own
FUNCTIONAL and TECHNICAL in its folder; this index holds the map and the requirements that span
them.

## Capabilities

Each capability has a charter (`<capability>/VISION.md`) under `VISION.md`: what belongs in it, and what belongs elsewhere.

| Capability | Responsibility (one line) | Offers to the others | Code | Sections |
|---|---|---|---|---|
| [make](make/FUNCTIONAL.md) | makes, checks, builds and tests a mod on the maker's device | the test pipeline each command runs first | `src/template.rs`, `src/check.rs`, `src/builder.rs`, `src/unit.rs`, `src/contract.rs` and their helpers | 4, 5, 6, 7, 8 |
| [home](home/FUNCTIONAL.md) | runs a mod in a preview, and sends it to the participant's running home | a publish to the home; the verified package of a release | `src/preview.rs`, `src/api.rs`, `src/deps.rs`, `src/build_on.rs` | 9, 10, 10.1 to 10.3 |
| [share](share/FUNCTIONAL.md) | shares a published mod on GitHub with the maker's own tools | nothing | `src/share.rs` | 10.4, 10.4.1, 10.4.2, 15.4 |
| [release](release/FUNCTIONAL.md) | keeps a release-managed project's inputs pinned and verified, and dispatches its release | a stage of verified inputs | `src/pins.rs`, `src/release.rs` | 10.3.1, 10.4.3 |
| [fakes](fakes/FUNCTIONAL.md) | stands in for the agent layer's outside parties in tests and previews | a fake `claude`, a scripted Responses endpoint and judge | `src/scripted.rs`, `src/bin/fake-claude.rs`, `src/bin/scripted-responses.rs` | 18, 15.5 |

## Terms

None beyond those of `spec/FUNCTIONAL.md`.

## Requirements

### 1. All commands (serves V3)

- **DEV-F-1** When a command runs with `--json`, dev must write exactly one JSON object on standard output, which holds the result or the errors of the command. Traces: F-MAKE-5, J1.
- **DEV-F-2** dev must give each error a stable code, a message, the file and line where the error has one, and a fix where dev knows one. Traces: F-MAKE-5, F-QUAL-3.
- **DEV-F-3** When a command fails, dev must exit with the status of the class of its first error: 1 for the mod, 2 for the use of the command, 3 for the environment, 4 for a refusal by the host or the participant, 5 for an internal error. Traces: F-MAKE-5.
- **DEV-F-4** dev holds no key, has no account of its own, signs nothing and approves nothing. `publish --push` uses the maker's own `gh` login, and `release` uses the caller's authorized `gh` login or the workflow's delegated dispatch credential. `gh` handles those credentials. Traces: F-MAKE-6, F-AGENT-4, F-PUB-8, F-PUB-10.
- **DEV-F-5** dev must open no network connection, except HTTP to `localhost`, on the port that a host of watane names in its own files. DEV-F-56 delegates public reads to the keyless dist helper. `publish --push` runs the maker's `git` and `gh` for the code host. `release` delegates controller dispatch and status reads to `gh`. Traces: F-QUAL-1, F-MAKE-6, F-PUB-8, F-PUB-10.

### 2.6 Environment (serves V3)

- **DEV-F-30** When the maker runs `doctor`, dev must report the toolchain, the target, the allowlist, the program `watane` and the home host, and print a command for each gap. Traces: F-MAKE-5.

## Scenarios

Those that hold for every command.

| Id | Given | When | Then |
|---|---|---|---|
| DEV-S-32 | any command | `--json` | standard output parses as one JSON object with the fields of the envelope. |
