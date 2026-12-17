# watane (working name)

An empty host that people fill with their own mods.

`watane/` is one git repository. This folder, `spec/`, holds the
specification of the whole. Each subsystem is a folder beside it, with its
own `VISION.md`, `FUNCTIONAL.md`, `TECHNICAL.md` and `AGENTS.md`.

## Read in this order

1. [VISION.md](VISION.md): why, the goals, and the priorities.
2. [FUNCTIONAL.md](FUNCTIONAL.md): what watane does, and its journeys.
3. [TECHNICAL.md](TECHNICAL.md): the subsystems, what flows between them, and the security model.
4. `../<subsystem>/`: the same three documents for one subsystem, and `AGENTS.md` for the agent that builds it.

[PEERS.md](PEERS.md): the peer model and the data plane (unknown, public,
friendly and trusted peers). Its first stage is designed; the rest is a
sketch.

[LOG.md](LOG.md) and [NOTES.md](NOTES.md) are records: why and how the documents
got here. Never cite them as a rule.

| Subsystem | Reason to exist |
|---|---|
| [pkg](../pkg/VISION.md) | Defines what a mod and a package are. |
| [host](../host/VISION.md) | Runs the installed mods together and guards every authority. |
| [dev](../dev/VISION.md) | Lets a maker and a coding agent make a mod. |
| [app](../app/VISION.md) | Gives the participant a window, and the one place for every approval. |
| [log](../log/VISION.md) | Makes statements that others can verify. |
| [dist](../dist/VISION.md) | Moves releases between people. |
| [net](../net/VISION.md) | Connects machines directly, by the class of each peer ([PEERS.md](PEERS.md)). |
| [node](../node/VISION.md) | Joins `dist` and `net`, and runs `watane-node`. |
| [install](../install/VISION.md) | Puts watane on a machine: the script, the release archive and workflow. |

## Rules

1. **The chain decides.** Vision, then functional, then technical, then the
   documents of a subsystem, then code. When two disagree, fix one of them
   at once.
2. **One fact in one place.** `TECHNICAL.md` says what flows between
   subsystems. A signature is only in the `TECHNICAL.md` of the subsystem that owns it.
   Another subsystem cites it and never redefines it.
3. **Design one step ahead of the code.** A later step gets only what keeps
   it open, marked as such, not a guess.
4. **A journey passes on the real programs**, never on the tests of one
   subsystem alone.
5. **No history in a contract.** A contract says what holds today; the story
   goes to git, `LOG.md` or `NOTES.md`.
6. **`../colos` is reference.** Code is written new here.
7. **Ids never overlap.** A requirement is `<UNIT>-F-<n>` and a scenario
   `<UNIT>-S-<n>` (`HOST-S-12`, `DIST-S-3`), so neither reads as a slice id
   (`S<n>`), a decision or another unit's id. Where a short id stays
   ambiguous, its context decides.
