# net: spec change log

Newest entries first. A record: it says why the contracts changed; FUNCTIONAL and TECHNICAL hold the rules.

## 2026-12-14: adopted by spec-adopt

The human (Merlijn): "It's fine to try it as a pilot, ... if it's successful, we should implement it across everything."

- areas cite the goals they serve (inferred from the Goals served table); every TECHNICAL section has a `Realises:` line (inferred from section titles and the ids each section cites); `## Not designed yet` added, empty.
- "shall" written as "must".
- terms "own machine", "full machine" and "light machine" removed from net's terms: spec/FUNCTIONAL defines them. net's "own machine" also said "a node in the device list that the anchor signed; its class is trusted", which NET-F-13 states.
- "may not" in TECHNICAL 4.2 (allowances) written as "is refused": the product refuses, so the reading "must not" is the only one.
