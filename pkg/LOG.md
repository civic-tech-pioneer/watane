# Package spec change log

Newest entries first; records explain changes, while TECHNICAL holds the contract.

## 2026-12-14: adopted by spec-adopt

Merlijn approved rolling the spec structure out to every watane subsystem and mod (thread "Restructure watane project, pkg, log, dist, install specs"). `factory/config.toml` gains `[spec]` with levels, subsystems and records (`S[0-9]{3}`, the slice ids); spec-lint findings are errors from here on.

## 2026-12-09: review round 1 pipe payload admission

Deputy ruling in [PR #580](https://github.com/civic-tech-pioneer/watane/pull/580#issuecomment-7555409106):

> Pipe payloads are `u8` or `list<u8>` until A4 adds a host-type pipe; refuse wrapped futures and streams at admission unless the host re-pipes them all. A nested component that makes a second core instance is refused.

- PKG-F-31 and TECHNICAL 4.7 changed (decided): pkg admits byte payloads only and refuses wrapped nested-call result ends. The one-instance check includes nested component instantiation.
- PKG-F-31 and TECHNICAL 4.7 also refuse nested-call parameters that carry an end (inferred from F1.1's cross-store boundary): the host cannot move a parameter end into the provider's store.
- TECHNICAL 2's dependency table and Wasmtime version were corrected to match the built workspace (P1.7).

## 2026-12-09: D006 async nested-call admission

Deputy answer to the build team's BLOCKED S443 question, recorded in
[PR #580](https://github.com/civic-tech-pioneer/watane/pull/580#issuecomment-7549308533):

> Nested `mods:*` calls: 0.2.0 admits them only as async imports to async exports, with no synchronous entry path of the caller that can block on them (admission refuses any other shape).

- TECHNICAL 4.7 and 4.9 changed (decided): pkg refuses synchronous nested-call functions and synchronous callable exports of an async-model nested caller, and checks that the component ABI agrees with its WIT. The 0.1.0 world remains accepted.
- The conservative caller-export rule follows from WIT metadata: it does not prove which export can reach an imported function.
- A3 refuses an async-model mod's own event or collect outlet under rule `import`; its sync void or list result cannot carry a D006 WIT refusal code. Existing 0.1.0 outlets continue to load, and the 0.2.0 outlet ABI remains undecided.
