

### S241: a non-Claude mod that declares a judge gets the key section (Initiative part: collective-stack / P11: done)

Sketched 2026-12-01 10:35 UTC by Deputy Paper. Builder claude by rule 3 (last two: S239 codex, S240 codex), reviewer codex. Main line: ST6 (deliberation stands alone) needs it before P6. Size: under 1,500 lines with reason: it unblocks deliberation P6. spec-check not run: the decomposer worded the part against app 19.4, app 16 Q13 and pkg today; the foreman's first task is the spec change, and a pkg manifest format change goes to the deputy before code (Door C).

Initiative part: collective-stack / P11, ledger https://github.com/civic-tech-pioneer/watane-mods/blob/main/initiatives/collective-stack.md (9cbb21d). Copied verbatim from the ledger:

Story:
| 4 | ST6: Bo opens a question on its own; a proposer and a judge build the map, and a crux he answers moves the answer | deliberation's page: one-click demo, live map, three lenses, cruxes in the worklist; real Jev only as a deputy probe on the Mac | deliberation (1), Jev key for a non-Claude mod (C7) | agreed; ready once P1 is done, beside ST3 (its chain touches no ST3 part) |

Part:
| ST6, ST4 | watane | P11: the app offers the key section to a mod that holds an `Http` grant and declares a judge (a pkg manifest mark, app 16 Q13), not only to Claude Code providers; spec-change in app 19.4, app 16 Q13 and pkg; S63 variant with a non-Claude mod. Host unchanged (19.4 keys the account by the caller's identity). | owns "a person can run a stranger's mod without risk to their data ... each authority is explicit, minimal and visible" | none | no | agreed, ready | |

Demand:
| D10 | P6 deliberation | watane | ST4: Jev's key kept by the host for one origin, the mod never holding it; work while the page is closed | C7 |

Contract it owns:
| C7 | watane | deliberation | Account `judge` (host 19.4, N10): keyed by the calling mod's identity, one origin, POST only, no redirects, the host adds `Authorization`; local and preview mods get `no-account`; the scripted judge for previews (19.9). Timers are durable and fire into `timer-sink.fired` (19.6); work continues while the app runs with no page open, not while it is quit. From P11: the app offers the key section to a non-Claude mod that declares a judge. | owned by watane: S63 variant with a non-Claude mod (P11) | agreed |

Outcomes:
1. A mod that holds an `Http` grant and declares a judge in its manifest (the pkg mark) gets the key section on its manager page in the app, as Claude Code providers do; a mod without the mark, or without `Http`, does not.
2. The key the person enters is kept by the host for the declared origin; the mod never holds it, and its POST to that origin carries `Authorization` added by the host (C7, host 19.4 unchanged).
3. The S63 variant runs with a non-Claude fixture mod: install, enter key, one judged request against the scripted judge (19.9).
4. app 19.4, app 16 Q13 and pkg TECHNICAL say this, and `watane-dev` accepts the mark.

Touches: `app/` (the key section), `pkg/` (manifest mark, its schema), `dev/` (accepts the mark), `spec`: app and pkg TECHNICAL. Interfaces: the pkg manifest mark (public, a format on disk: Door C, the foreman writes it to the deputy before code); C7 as written. Host unchanged.
Not in this slice: issues #302-#304 (app polish, upkeep).

Digest: the one mod that keeps a judge key (marked `judge = true`, narrowed by the human: the Jev mod, not consumers) gets the Judge key section; the host keeps the key. Builder claude, reviewer codex; 1 round (r1 0/2); user-sim by Claude (Codex env lacks glib) ACCEPTED. Merge held 2026-12-01 ~12:40-13:45 on D005 (the human narrowed it). Polish #313, spec #314. Merged #307 2026-12-01 ~14:10 UTC.
