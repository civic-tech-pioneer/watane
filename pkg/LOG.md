# Package spec change log

Newest entries first; records explain changes, while TECHNICAL holds the contract.

## 2026-12-09: D006 async nested-call admission

Deputy answer to the build team's BLOCKED S443 question, recorded in
[PR #580](https://github.com/civic-tech-pioneer/watane/pull/580#issuecomment-7549308533):

> Nested `mods:*` calls: 0.2.0 admits them only as async imports to async exports, with no synchronous entry path of the caller that can block on them (admission refuses any other shape).

- TECHNICAL 4.7 and 4.9 changed (decided): pkg refuses synchronous nested-call functions and synchronous callable exports of an async-model nested caller, and checks that the component ABI agrees with its WIT. The 0.1.0 world remains accepted.
- The conservative caller-export rule follows from WIT metadata: it does not prove which export can reach an imported function.
- A3 refuses an async-model mod's own event or collect outlet under rule `import`; its sync void or list result cannot carry a D006 WIT refusal code. Existing 0.1.0 outlets continue to load, and the 0.2.0 outlet ABI remains undecided.
