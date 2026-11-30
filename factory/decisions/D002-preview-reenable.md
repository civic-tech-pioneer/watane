---
id: D002
date: 2026-11-30
rung: 2
trigger: door-C
door: [C]
docs: [dev/FUNCTIONAL.md#DEV-F-27, dev/TECHNICAL.md#9.3, host/TECHNICAL.md#6.10, host/TECHNICAL.md#11, spec/TECHNICAL.md#W5]
blind_agree: true
rounds: 1
codex: local
outcome: concluded
human: pending
---

# D002: how a maker gets back a mod that was disabled in a preview (issue #64)

## Frame

**Question.** In a running preview (`watane-dev serve`), a mod that was disabled
(by a manager mod through `manage.disable`) stays disabled when the maker runs
`serve` again, and the only way back today is `serve --stop`, which deletes the
preview's data. How should a maker get that mod running again while the preview
keeps its data?

**Clauses (origin/main 783b4ac0, verbatim).**
- `dev/FUNCTIONAL.md` DEV-F-27: "When the maker runs `serve` while a preview of the same folder runs, dev shall install the new revision in that preview and keep the data of the preview. Traces: J1."
- `dev/FUNCTIONAL.md` DEV-F-28: "When the maker runs `serve --stop`, dev shall stop the preview and delete its home. Traces: F-MAKE-4."
- `dev/VISION.md` Success 3: "`watane-dev serve` gives a page address and a toolset token in seconds after the first build. A second `serve` shows the change and keeps the preview data."
- `dev/TECHNICAL.md` 9.3 step 4: "`POST <api>install` with `{"folders": [<absolute folders of 9.2>]}`. The preview grants what each mod declares and asks nothing (W5). ... A folder with the slug of an installed local mod updates it; its state stays, because the host keys state by identity (`local/<slug>`)."
- `spec/TECHNICAL.md` W5: "A preview has no identity and no data of the participant. It grants each mod what the mod declares, with no question, except that it refuses the two Claude Code grants and the accounts: dev's fakes stand in (W38; dev 18)."
- `host/TECHNICAL.md` 6.10: "`disable(local)` | reduction | `Host::disable` (4.4), after `Confirm::reduced` (12.1); a disabled mod stays disabled (ok)"
- `host/TECHNICAL.md` 6.10, Requests: "In a preview, or a participant home without an app, every `request-*` fails with `refused` ("a preview has no consent view" or "no app is attached to decide the request") and queues nothing."
- `host/TECHNICAL.md` 11: "Released packages do not come over the local API: the app hands them to `Host::plan` in process. Destructive operations and tokens have no route (Q7)."
- `host/TECHNICAL.md` 4.4: "`enable`: `enabled = true`; send `reload` to its pages."
- `host/TECHNICAL.md` security table: "A preview never holds participant data | mode fixed in `home.json`; one host per home (3.1)"
- `spec/FUNCTIONAL.md` F-INST-5: "The participant can open, disable, enable and remove each mod, and withdraw each grant at any time."
- `host/FUNCTIONAL.md` HOST-F-51: "When a manager asks for an install, an update, an enable, a grant or a removal, the host shall pass the request to the app, give the manager an id to follow it by, and act only after the app's answer."

**Door** C: whatever is chosen is a behaviour or interface between `dev` and `host`
(and possibly a local API route or CLI flag). No vision clause is changed by
the options known so far; no security check is weakened if the change is
limited to preview homes (participant homes keep the consent path).
**Fit**: DEV-F-27 and dev Success 3 are not met today; host 6.10 "stays
disabled" and host 11 "no route" pull against new surfaces.
**Kind**: judgement.

**Drivers.** (1) DEV-F-27 / dev Success 3: a second serve keeps the data. (2) W5:
a preview asks nothing. (3) Participant homes: an enable is the participant's
choice (F-INST-5, HOST-F-51); nothing may let a local program undo it there.
(4) Few new interfaces (host 11, Q7). (5) A maker testing a manager's `disable`
must still be able to observe it.

## Blind position: Claude (written before reading Codex)

Options I see:
- **A. A preview's install enables the mods it installs.** The host's install
  path, in preview mode only (`home.json`), sets `enabled = true` for each mod in
  `folders` and reloads it as `Host::enable` does. dev 9.3 step 4 says so.
  + DEV-F-27 and dev Success 3 met with no new surface (driver 1, 4).
  + W5: a preview already asks nothing (driver 2); keyed on the home's mode, not
    the requester, so participant homes are untouched (driver 3).
  - A maker testing a manager's `disable` sees the target enabled again after
    re-serving the target's folder; serving only the manager's folder leaves
    it disabled, but 9.2 installs providers too, so a provider that was
    disabled comes back on the manager's serve (driver 5). Diagnostic.
  - "A disabled mod stays disabled" (host 6.10) gains a preview exception.
- **B. A preview-only enable route plus a dev flag** (`POST /api/enable`, 404 outside
  a preview; `watane-dev serve --enable <local>`).
  + Explicit: the maker chooses; a manager test is never undone silently (driver 5).
  - Two new interfaces for a corner case; host 11 "no route" gets an exception
    (driver 4). Diagnostic.
- **C. Known limit with a warning** (`preview.disabled`, next `serve --stop`).
  + No host change, no new interface.
  - DEV-F-27 stays broken: the remedy deletes the data (driver 1). Diagnostic.
- **D. Re-enable only when the folder's revision changed** (A, but only for a mod
  whose content hash differs from the installed one).
  + Re-serving an unchanged provider leaves a manager's disable visible (driver 5).
  - Hidden rule: the same command behaves differently by content; harder to explain.

**My choice: A.** Driver 5's con is real but mild: the maker's own act (`serve` of
that folder) re-enables, which matches "serve means run this folder", and a
manager's test of `disable` runs inside `watane-dev test` fixtures (DEV-S-53), not
across two serves. B's two interfaces cost more than the corner case is worth.

## Blind position: Codex (local, verbatim)

I would make a successful `serve` re-enable the mods it installs into its preview, while preserving their stored data, and document that behavior explicitly. I would reuse the install route rather than add a general enable route.

The checkout’s HEAD differs from the requested revision. I read `783b4ac0` directly from Git; all line references below refer to that commit. Nothing was edited.

The options I see are:

1. **Keep the current behavior and documents.** This is the clearest option requiring no document change.

   **For:** It preserves a disabled state across updates, which is useful when testing a manager. The implementation deliberately copies `old.enabled` into the replacement record ([host/src/catalog.rs:560](/Users/merlijn/Documents/local-projects/watane/host/src/catalog.rs:560)). It also preserves the existing small API: the documented routes cover status, mods, plan and install ([host/TECHNICAL.md:1750](/Users/merlijn/Documents/local-projects/watane/host/TECHNICAL.md:1750)).

   **Against:** It supplies no supported recovery that meets the question’s data-preservation requirement. `serve --stop` explicitly deletes the home under DEV-F-28, and its implementation removes the preview folder ([dev/FUNCTIONAL.md:56](/Users/merlijn/Documents/local-projects/watane/dev/FUNCTIONAL.md:56); [dev/src/preview/unix.rs:530](/Users/merlijn/Documents/local-projects/watane/dev/src/preview/unix.rs:530)). That makes an ordinary management test costly to undo. It also frustrates the practical promise that another `serve` shows the maker’s change ([dev/VISION.md:38](/Users/merlijn/Documents/local-projects/watane/dev/VISION.md:38)).

2. **Re-enable through preview installation, using the existing interface.** This is my choice, with a short clarification in the owning documents.

   **For:** `serve` already installs the requested folders through the local API ([dev/TECHNICAL.md:1463](/Users/merlijn/Documents/local-projects/watane/dev/TECHNICAL.md:1463)). Making that operation start the supplied mods again gives the maker one familiar recovery action, without another route or flag. Preserving data is compatible with enabling: `enable` changes the enabled flag and sends a reload, while deletion belongs to a separate removal operation ([host/TECHNICAL.md:704](/Users/merlijn/Documents/local-projects/watane/host/TECHNICAL.md:704)). The result fits dev Success 3 and W5’s automatic preview setup ([dev/VISION.md:38](/Users/merlijn/Documents/local-projects/watane/dev/VISION.md:38); [spec/TECHNICAL.md:282](/Users/merlijn/Documents/local-projects/watane/spec/TECHNICAL.md:282)).

   **Against:** Updating code would also reset one lifecycle choice. A maker could no longer use ordinary `serve` to update a mod while deliberately keeping it disabled; today the implementation preserves that choice. Furthermore, `serve` includes providers, so the behavior must specify that every supplied install entry is re-enabled, rather than quietly changing unrelated mods ([dev/FUNCTIONAL.md:53](/Users/merlijn/Documents/local-projects/watane/dev/FUNCTIONAL.md:53)). This trades some testing flexibility for the simpler workflow.

   An **implementation-only variant changes no document** and is defensible: neither DEV-F-27 nor the install procedure explicitly requires preserving `enabled`. Nevertheless, I prefer documenting the choice because starting a previously disabled mod is observable behavior between subsystems. W5 addresses grants and questions; it does not itself define enable semantics.

3. **Add an explicit preview recovery action**, such as `serve --enable <local>`, backed by a narrowly scoped host operation.

   **For:** This separates installing a revision from changing enabled status. It preserves the current update behavior and lets a maker inspect a manager’s disable across repeated builds. The host already has the underlying enable operation ([host/TECHNICAL.md:704](/Users/merlijn/Documents/local-projects/watane/host/TECHNICAL.md:704)), and an explicit action would clearly express recovery intent.

   **Against:** An existing library operation is not an existing external interface. This option needs a command contract and a way for dev to reach that operation, extending the currently enumerated API ([host/TECHNICAL.md:1750](/Users/merlijn/Documents/local-projects/watane/host/TECHNICAL.md:1750)). It also makes recovery an extra step despite dev’s stated second-serve experience. Its strongest benefit is preserving disabled status *across updates*, which is stronger than driver 5’s requirement merely to observe disable.

For my chosen option, the rule should apply only when the host has actually opened a preview home. The security contract fixes mode in `home.json` ([host/TECHNICAL.md:1977](/Users/merlijn/Documents/local-projects/watane/host/TECHNICAL.md:1977)); a caller-supplied assertion is insufficient. Participant installs must continue preserving disabled status. Manager `request-enable` must retain its consent behavior and preview refusal ([host/TECHNICAL.md:1133](/Users/merlijn/Documents/local-projects/watane/host/TECHNICAL.md:1133), [1166](/Users/merlijn/Documents/local-projects/watane/host/TECHNICAL.md:1166)). Recovery should also work for an identical package, which the planner classifies as `Unchanged` ([host/src/catalog.rs:537](/Users/merlijn/Documents/local-projects/watane/host/src/catalog.rs:537)).

The question is mostly fair, but its “Fit” statement prejudges the interpretation. DEV-F-27 requires installation and retained data; those can both happen while a mod remains disabled. Success 3 supplies the stronger usability argument. Also, “a disabled mod stays disabled (ok)” describes the idempotence of another `disable` call, not an explicit prohibition on later enabling ([host/TECHNICAL.md:1127](/Users/merlijn/Documents/local-projects/watane/host/TECHNICAL.md:1127)). Finally, host 11 and Q7 omit enable from their prohibited-operation lists; their support for few interfaces is persuasive, but they are not an express enable ban. The real judgment is whether `serve` means “install this revision” or “make this supplied preview set run again.” I favor the latter, with that meaning written down.
## Tree (merged)

```
Q  How does a maker get a mod disabled in a preview running again while the preview keeps its data?
   clauses: see Frame
   drivers: D1 DEV-F-27 / dev Success 3; D2 W5; D3 participant consent (F-INST-5, HOST-F-51);
            D4 few interfaces (host 11, Q7); D5 a manager's disable stays observable to the maker
O1 (claude A / codex 2) A preview's install enables each mod in `folders` (keyed on home.json mode),
   also for an Unchanged package; dev 9.3 step 4 and host install path say so.
   changes: host/TECHNICAL.md (preview install path), dev/TECHNICAL.md 9.3 step 4, a DEV-S scenario
   door: C  undo: cheap (one preview rule and its tests)
   + meets D1 with no new surface [claude, codex; dev Success 3; diagnostic: yes]
   + W5 already asks nothing in a preview; mode from home.json, not the requester, so D3 holds [claude, codex; host 1977; diagnostic: yes]
   + reuses the one familiar action, serve [codex; dev 9.3:1463; diagnostic: yes]
   - re-serving resets a deliberate disable, including providers installed by 9.2 [claude, codex; host/src/catalog.rs:560; diagnostic: yes]  status: open
   - host 6.10 "stays disabled" gains a preview exception [claude]  status: rebutted by codex (6.10 describes idempotence of disable, not a ban on enabling; host 1127)
O2 (claude B / codex 3) A preview-only enable action: route + `serve --enable <local>`.
   changes: host 11 (a route), dev 4 (a flag), JSON and errors  door: C  undo: medium (shipped surface makers' agents call)
   + separates install from enable; a disable survives updates (D5) [claude, codex; diagnostic: yes]
   - two new interfaces for a corner case; extends the enumerated API [claude, codex; host 1750; diagnostic: yes]
   - recovery is an extra step against the second-serve experience [codex; dev Success 3; diagnostic: yes]
O3 (claude C / codex 1) Keep behaviour (optionally a warning with next = serve --stop).
   changes: none (or a dev warning code)  door: none  undo: trivial
   + a disable survives updates; no new surface [codex; catalog.rs:560; diagnostic: yes]
   - the only recovery deletes the data (DEV-F-28) [claude, codex; dev/src/preview/unix.rs:530; diagnostic: yes]
O4 (claude D) A, but only for a mod whose content changed.
   - a hidden content-dependent rule; and recovery of an unchanged mod (codex: Unchanged must work) fails [claude, codex; diagnostic: yes]
Framing (codex): Fit prejudged; DEV-F-27 can be met with the mod disabled. The deciding judgement is whether
   serve means "install this revision" or "make this supplied preview set run again".
Positions: blind: claude O1, codex O1
```

## Round 1: Claude (written before reading Codex's round 1)

Strongest case for O2 (not chosen): serve's meaning stays "install this revision", one
verb per effect; a maker who disabled a provider to test a consumer's `not_granted`
path ("provider <local> is disabled", host 4.4) can iterate on the consumer with serve
and keep the provider off. Under O1 every serve of the consumer re-enables that
provider, because 9.2 installs providers too, so that test cannot span serves at all.

Strongest objection to O1: exactly that loss. It is real, but the same test runs in
`watane-dev test` with the manage fake (DEV-S-53) and inside one preview session
between serves; nothing in dev's vision or functional spec promises a disable that
survives a serve, while dev Success 3 does promise a second serve that shows the
change. The open con becomes an accepted cost, named in dev 9.3 step 4.

Choice again: O1.

## Round 1: Codex (local, verbatim)

I choose **O1: installing folders in a preview enables those supplied mods, including unchanged packages**. The strongest alternative is O2, and its claim is that updating code and changing runtime state should remain separate operations.

**1. The strongest case for O2**

A preview is also a test environment. Its disabled mods can be part of the condition under investigation. Suppose a maker is building a manager that disables a provider, then checking how consumers behave while that provider is unavailable. The maker edits the manager’s page and runs `serve` to see the change. O1 revives the provider because dev submits the entire dependency set. The environment no longer represents the condition being tested.

That is a substantial loss of control. Preserving data does not preserve every useful aspect of a running preview. The enabled bit, withdrawn grants, bindings and other runtime decisions can matter to a reproduction. Keeping those decisions across code updates gives the maker a more faithful development environment.

O2 expresses the distinction directly: ordinary `serve` installs code; `serve --enable <local>` deliberately changes availability. It recovers the mod without deleting its data and lets a maker choose precisely which disabled mod returns. It also avoids making provider traversal carry an implicit instruction to enable everything traversed.

The contracts leave room for this interpretation. DEV-F-27 requires installing the new revision and preserving preview data; it does not explicitly require enabling the revision. Success 3’s promise that a second serve “shows the change” favors O1, but does not conclusively settle every deliberately disabled state. W5 settles whether previews ask for consent; it does not independently prescribe enabled-state behavior.

O2’s additional route and flag therefore buy a meaningful capability: updating code while retaining a deliberate disable. Calling that merely a corner case understates its value when the feature being developed is mod management itself.

**2. My strongest objection to O1**

O1 makes a familiar command overwrite a runtime decision whose scope can exceed the maker’s immediate attention. The provider issue is especially strong because it follows from the existing command: [dev’s serve procedure](/Users/merlijn/Documents/local-projects/watane/dev/TECHNICAL.md:1416) submits the resolved folders, providers included. “Enable each supplied mod” is simple to specify, but the supplied set is larger than “the mod I just edited.”

The objection becomes sharper for unchanged packages. A maker may reasonably expect a no-change serve to leave the environment alone. Under O1, it can revive a provider and resume its activity. That is useful recovery behavior, but it makes package equality insufficient to predict whether installation changes runtime state.

This is also more than changing one assignment. The current [catalog planning code](/Users/merlijn/Documents/local-projects/watane/host/src/catalog.rs:560) preserves `old.enabled`, while the commit path can skip writing `installed.json` when all packages and bindings are unchanged. A correct implementation must persist the enable transition, invalidate outstanding plans appropriately, and perform the relevant enable lifecycle effects. Otherwise an unchanged recovery could appear successful and disappear after restart.

The strongest objection is thus loss of experimental continuity, compounded by deceptively small implementation scope. Documentation cannot remove that tradeoff.

**3. My choice again**

I still choose O1 because the ordinary recovery operation should be the ordinary preview operation. For a maker or coding agent facing an unavailable mod, running `serve` again is already the established action for making the supplied code available. Requiring discovery of a separate enable command adds a second lifecycle interface to repair a state that preview installation can reasonably resolve.

The decisive distinction is between preserving the preview’s accumulated data and preserving every runtime reduction across a fresh maker installation. I would promise the former. A manager’s disable should remain effective and observable until the next successful installation that explicitly supplies that mod. O1 therefore still permits testing disable: invoke it, inspect the disabled state, and exercise the affected calls. It does make editing through `serve` a boundary after which the maker must recreate that condition. I accept that cost.

The rule should be narrow and explicit: after successful installation in a preview, every supplied mod is enabled, whether its package is new, updated or unchanged. Installed mods outside the supplied set retain their enabled state. Failed planning or installation must not revive anything.

Host must determine preview status from the home’s fixed mode. Participant-home installation must continue preserving disabled state, including quiet updates and unchanged packages; manager `request-enable` must retain its consent path. W5 supports asking nothing within the preview boundary, but that boundary—not a caller’s claim—is what makes the behavior acceptable.

I would specify and test recovery with retained state for changed and unchanged packages, revival of a supplied provider, preservation of an omitted disabled mod, persistence after restart, and participant-home exclusion. Host 6.10’s “stays disabled” describes repeated disable calls; it need not prohibit a later preview installation from enabling the mod.

My choice remains O1. O2’s strongest argument—preserving a disabled test condition across edits—narrows the promise I would make, but does not outweigh recovery through `serve` without another interface.
Positions: blind: claude O1, codex O1; r1: claude O1, codex O1; r2: not run (no difference).

## Six conditions

1. Same option at the end: yes (O1).
2. Every change names its argument: yes (no change).
3. Diagnostic cons against O1: "a re-serve resets a deliberate disable, providers included" is an accepted cost for both sides (r1, both); "host 6.10 stays disabled" rebutted (codex blind: idempotence). yes.
4. Keeps every VISION clause, no Door H: yes (dev Success 3 is served; consent path in participant homes untouched).
5. Deciding factual premise backed by the repository: yes; `host/src/catalog.rs` (origin/main 783b4ac0) keeps `installed.enabled = old.enabled` on update and plans `Change::Unchanged` for a same package.
6. Each option steelmanned by a side that did not choose it: yes (O2 by both in r1; O3 by codex blind; O4 rebutted by codex's Unchanged point).

## Outcome

Concluded at rung 2: **O1**. In a preview home (mode from `home.json`), a successful install
enables every mod in its `folders`, new, updated or unchanged, with its state kept and the enable
persisted and its lifecycle effects run (as `Host::enable`); installed mods outside the supplied set
keep their enabled state; a failed plan or install enables nothing; a participant home's install
keeps a disabled mod disabled, and manager `request-enable` keeps its consent path and its preview
refusal. Accepted cost, written in dev 9.3 step 4: a re-serve ends a disable of a supplied mod,
providers included. Door C: first in the next report, for the human's veto.

Spec edits it causes (the build slice, with spec-change): `host/TECHNICAL.md` (the preview install
rule, near 4.2/4.4 and 11), `dev/TECHNICAL.md` 9.3 step 4, a DEV-S scenario beside DEV-S-22.
