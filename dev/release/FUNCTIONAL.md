# dev release: functional specification

What the release capability of `dev` does: it keeps a release-managed project's inputs pinned and
verified without the app, and dispatches the participant-authorized release workflow.
Ids keep their `DEV-F-<n>` and `DEV-S-<n>` form, unchanged by the split; requirements that span capabilities are in
[the index](../FUNCTIONAL.md). Each `Traces:` line cites ids of `spec/FUNCTIONAL.md`.

## Terms

None beyond those of the index and `spec/FUNCTIONAL.md`.

## Requirements

### 4. Publish (serves V2, V3)

- **DEV-F-55** `release` dispatches the participant-authorized release workflow for an exact source commit and mod version, reports the request and its public result, and can resume the same request. The workflow uses the release-only signer and refuses to sign a consumer until its pinned providers are public and verified. Traces: F-PUB-10, F-PUB-8, F-PUB-9, F-AGENT-4, DEV-F-4.

### 5. Find and build on (serves V2, V3)

- **DEV-F-56** A release-managed project pins exact provider releases and its Watane distribution. The keyless dist helper verifies them without the app. Preparation, dependency verification, updates, builds and tests work offline with their verified local inputs. They report the required input when it is absent. Only an explicit online read fetches remote channel entries or packages. `deps update` changes only explicitly selected inputs and the affected graph, and reports what changed. Traces: F-BUILD-5, F-QUAL-1, DEV-F-4, DEV-F-5.

## Offer

When a project has a lock of pinned inputs, release prepares a stage of verified inputs on which the other capabilities run their commands.

## Scenarios

Each scenario is an acceptance test; TECHNICAL 15.2 names its oracle.

| Id | Given | When | Then |
|---|---|---|---|

No scenario of its own yet: its proofs are named in TECHNICAL 15.2.
