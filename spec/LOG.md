# Log of spec changes

A record, newest first: never cite it as a rule.

## 2026-12-01: house style Drift (F-LOOK-1 to F-LOOK-4)

The human: "we haven't identified a house style, a default style for our application and all of our
mods. And I find myself having to repeat that over and over." After four proposals they chose
Trace with Strata's gradients and glow, rounded corners, Geist + Space Mono, glow at 15%: "Can you
make this a reusable design system? and include it in the repos indeed?"

- Added the term `house style` and area 2.12 Look: F-LOOK-1 (should-level for mods: a maker may
  change it), F-LOOK-2 and F-LOOK-3 (inferred from "also consult my UX/UI skills, and
  accessibility"), F-LOOK-4 (cites F-APP-4).
- dev TECHNICAL 4.2: the template ships `ui/drift.css`, with the rules in its header comment and
  a pointer on an existing line of AGENTS.md (the guide's 150-line cap holds).
- spec TECHNICAL 9: the app's adoption waits for its slice. The human then approved shipping the
  fonts ("Yes, add fonts"): Geist and Space Mono Latin woff2 with their OFL texts in the template.
- Design record: artifacts "watane Drift" (https://claude.ai/artifact/KfVzrKiC8cWELAt39CW1zD) and
  the design system (https://claude.ai/artifact/RYuTQRvgF9VC58Z6zjaZ5w).
- spec-adopt has not run on watane: the ids follow `links.md`, the area carries no `serves` line,
  like its siblings.
