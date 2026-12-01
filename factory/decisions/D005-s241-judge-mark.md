---
id: D005
date: 2026-12-01
rung: 2
trigger: door-C
door: [C]
docs: [pkg/TECHNICAL.md#4.2, app/TECHNICAL.md#16, app/TECHNICAL.md#19.4, host/TECHNICAL.md#19.4]
blind_agree: true
rounds: 1
codex: local
outcome: concluded
human: narrowed
---

# D005: the pkg manifest mark for a mod that declares a judge (S241, collective-stack P11)

Raised by the S241 build team (BLOCKED bec51a13). Steward: Deputy Paper. Counterpart: Codex (local, read-only).

# Frame

Question: In watane, how should a mod's package declare that it calls a judge (so the app offers that mod the `Judge key` section on its manager page), for mods that are not Claude Code providers?

Repository: watane, main (`origin/main`), and branch `slice/S241` (commit bec51a13) where a build team drafted spec text. Read pkg/TECHNICAL.md 4.2 (`mod.toml`), 4.5 if relevant, app/TECHNICAL.md section 16 Q13 and 19.4 ("Which mods"), host/TECHNICAL.md 19.4 (account `judge`).

Clauses, verbatim:
- pkg/TECHNICAL.md 4.2: "UTF-8 TOML, at most 16 KiB. Unknown keys and tables are refused."
- pkg/TECHNICAL.md 4.2: "`main` (W36, pkg stage 10): the mod proposes itself as the main mod of the participant (the view the app opens at start). It is only a proposal: the app decides. A TOML boolean; any other value is refused with `` `main` must be true or false ``. A mod with `main = true` and no `ui/index.html` is refused ... The release body does not carry it: the app reads it from the installed mod."
- app/TECHNICAL.md 16 Q13 (main): "agentic-harness 5 and 10 say the judge key is entered on the manager page of "that checked provider", but give no mark by which the app can tell a checked provider from an unchecked one ... Answer until a mark exists (for example a manifest field or a provided interface, a pkg change): a mod that holds `Grant::ClaudeCode` or `Grant::ClaudeCodeShell` and at least one `Http` grant gets the section. A wrong guess shows the section on an unchecked provider, where a key entered by the participant is used only if that mod asks for the `judge` account (host 19.4); it widens nothing the participant did not enter."
- app/TECHNICAL.md 19.4 (main): "A mod can enter or replace a key when it holds `Grant::ClaudeCode` or `Grant::ClaudeCodeShell` and at least one `Http` grant (see section 16, Q13). A mod with a kept key always has the section."
- Initiative ledger (watane-mods initiatives/collective-stack.md, part P11): "the app offers the key section to a mod that holds an `Http` grant and declares a judge (a pkg manifest mark, app 16 Q13), not only to Claude Code providers; spec-change in app 19.4, app 16 Q13 and pkg; S63 variant with a non-Claude mod. Host unchanged (19.4 keys the account by the caller's identity)."
- Ledger contract C7: "Account `judge` (host 19.4, N10): keyed by the calling mod's identity, one origin, POST only, no redirects, the host adds `Authorization`; local and preview mods get `no-account` ... From P11: the app offers the key section to a non-Claude mod that declares a judge."
- spec/VISION.md (watane): a person can run a stranger's mod without risk to their data; each authority is explicit, minimal and visible, and the person can withdraw it.

Door: C (a format on disk: mod.toml, read by pkg, dev, app; published packages carry it). Kind: judgement.
Drivers: published mods carry the format (costly to change once mods use it); grants and consent must stay explicit and visible (VISION); the release body and its golden bytes (pkg) are costly to change; existing Claude Code providers must keep the section (app 19.4).

# Blind position, Claude (written before reading Codex)

Options:
O1 A top-level boolean in mod.toml, `judge = true`, beside `main`, refused without [http]; not a grant, not in the release body; app reads it from the installed mod.
  + mirrors `main` (pkg 4.2, W36) exactly: same parse, same "only a proposal, the app decides" semantics, no release-body or golden-byte change.
  + keeps grants unchanged: the key is entered by the participant for one origin (host 19.4), so the mark widens nothing.
  - top-level keys mix descriptive and behavioural marks; a future set of capability marks may want a table.
  - an update that adds the mark asks no consent (it only shows a section; acceptable since nothing is used until the participant enters a key).
O2 `[http] judge = true`, inside the [http] table.
  + binds the mark to its precondition (Http).
  - [http] lists hosts that become grants (consent); a non-grant key inside a grant table blurs what a person consents to (VISION: explicit, visible).
O3 A provided WIT interface (e.g. the mod exports a host-known `judge-client` interface).
  + typed, machine-checkable at the WIT level.
  - a new host-known interface name, pkg 4.5 row, possibly release-body change: costly to undo; host must stay unchanged per ledger P11.
O4 No document change: keep Q13's rule (Claude Code grant + Http) and make non-Claude mods hold a Claude Code grant.
  - forces a needless grant on mods that do not use Claude Code: against "minimal" authority.

Choice: O1. It is the smallest format change that the existing `main` precedent already proves out, and it keeps grants, release body and host unchanged.

# Blind position, Codex (verbatim)

My choice is an optional boolean `judge = true` in `mod.toml`, used only to offer account setup. Keep the existing Claude Code eligibility path and leave host enforcement unchanged. S241 chooses the right mechanism, but its draft needs corrections before acceptance.

I compared local `origin/main` (`19698a53`) with `slice/S241` (`bec51a13`).

1. **Keep the current rule; change no document.**  
   For: this preserves published formats and existing providers. Main’s app 16 Q13 explicitly adopts the Claude Code plus HTTP heuristic, and 19.4 preserves the section whenever a key is kept.

   Against: this cannot give a new, genuinely non-Claude mod its initial key section. P11 explicitly needs that case. Importing an unused Claude Code interface would obtain the wrong authority: [pkg 4.5](/private/tmp/w241/pkg/TECHNICAL.md:240) maps those imports to Claude Code grants, contrary to [VISION V5’s](/private/tmp/w241/spec/VISION.md:51) requirement for minimal authority. Deferring the feature is a valid no-document option; there is no compliant no-document solution to the requested behavior under today’s contracts.

2. **Offer the section to every mod holding HTTP permission.**  
   For: this avoids a package-format extension and retains existing providers. Host 19.4 already binds the account to the executing mod, participant-entered origin, POST, and HTTP permission; exposing setup does not itself supply a credential. Main’s Q13 already accepts false positives on that basis.

   Against: ordinary network access says nothing about using a judge. [Pkg 4.5](/private/tmp/w241/pkg/TECHNICAL.md:240) gives HTTP grants for general outgoing requests as well as `https-stream`. This would clutter unrelated manager pages and abandon P11’s explicit declaration requirement. It requires changing app policy, although it avoids changing pkg.

3. **Add the boolean manifest mark.**  
   For: this expresses precisely the missing fact: the mod intends to call the host’s reserved `judge` account. [Pkg 4.2’s `main` field](/private/tmp/w241/pkg/TECHNICAL.md:174) establishes a precedent for optional metadata that influences app behavior without granting authority or adding a release-body field. P11 specifically requests a manifest mark. A boolean fits the current account’s single-origin model; there is no demonstrated need for endpoint configuration or multiple judge definitions.

   Against: this is a real compatibility change. Pkg 4.2 refuses unknown keys, and [the parser](/private/tmp/w241/pkg/src/meta.rs:10) enforces that rule. Older readers will reject marked packages, including packages spelling `judge = false`. Reader support must therefore precede publication of marked mods. Also, the declaration proves intent only; it cannot establish that the mod performs checks or uses the account correctly.

4. **Declare judge use through WIT.**  
   For: main’s Q13 explicitly names a provided interface as another possible mark. WIT is already the mod’s contract, and [pkg 4.5](/private/tmp/w241/pkg/TECHNICAL.md:240) classifies imports and exports. A meaningful judge interface could be appropriate if other mods actually needed to call it.

   Against: the present need is account-setup discovery, not another callable service. Importing `https-stream` alone cannot distinguish judge use from other requests. A dedicated host interface would expand classification and host contracts; an exported marker would advertise an interface without demonstrated consumers. Exported interfaces also enter release `offers`. This costs more than a manifest hint, although it does **not necessarily require changing the release encoding**.

For the boolean option, I would specify eligibility exactly:

```text
can_enter_or_replace = granted_http && (declared_judge || granted_claude)
show_section = kept_key || can_enter_or_replace
```

That preserves existing providers and removal after withdrawal. The app must apply the same eligibility to saving keys. Absent and false mean “no declaration”; neither deletes a stored credential nor revokes permission. The [host’s existing checks](/private/tmp/w241/host/TECHNICAL.md:3796) remain decisive: exact caller identity, entered origin, POST, HTTP permission, injected authorization, and no redirects. The mark grants nothing.

S241 gets this separation substantially right, including dev preserving the field during rewrites. I would require three corrections:

- Its [golden-byte assertion](/private/tmp/w241/pkg/TECHNICAL.md:1001) is too strong. Adding manifest text changes package bytes and their hash; the release contains that package ID and size. Preserve the release **schema and existing golden fixtures**, not identical release bodies for two different packages. [Pkg 6.3 and 7.1](/private/tmp/w241/pkg/TECHNICAL.md:565) establish that distinction.
- [S63b](/private/tmp/w241/app/TECHNICAL.md:3021) must distinguish HTTP withdrawal **with a kept key**, which retains removal and explains missing permission, from no HTTP permission **without a kept key**, which hides the section.
- The [showing contract](/private/tmp/w241/app/TECHNICAL.md:2900) should consistently include `declared` in its view description, replace “both permissions” with the actual eligibility rule, and document reader compatibility.

The question is mostly fair: it supplies competing constraints and asks reviewers to judge the draft. However, P11 already selects a manifest mark, so the frame partly preselects the mechanism. A broader question would ask how the app discovers judge-account users. Also, unchanged release encoding and compatibility with older package readers are separate properties; the frame should make that distinction explicit.
# Tree

Q  How does a mod's package declare that it calls a judge?
O1 top-level `judge = true` in mod.toml (beside `main`)  changes: pkg 4.2, app 16 Q13, app 19.4, dev  door: C  undo: drop one key; a mod.toml with it is then refused (cheap before marked mods are published)
   + mirrors `main` (W36): no grant, not in the release schema, app reads the installed mod [claude, codex; pkg 4.2; diagnostic: yes]
   + names exactly the missing fact (intends to call account `judge`) [codex; ledger P11; diagnostic: yes]
   - older readers refuse a mod.toml with an unknown key [codex; pkg 4.2, pkg/src/meta.rs]  status: accepted cost (same as `main`; reader support ships with S241 before any marked mod is published)
   - an update adding the mark asks no consent [claude]  status: accepted cost (it only shows a section; nothing is used until the participant enters a key; host 19.4)
   - proves intent only [codex]  status: accepted cost (host 19.4 checks stay decisive)
O2 `[http] judge = true`  - a non-grant key inside a grant table blurs consent [claude; VISION explicit/visible; diagnostic: yes]  + binds the mark to its precondition [claude]
O3 a provided WIT interface  - new host-known name, pkg 4.5 row, offers entry, more contract for a setup hint [claude, codex; ledger P11 host unchanged; diagnostic: yes]  + typed, Q13 names it as possible [codex]
O4 no change (keep Q13 rule)  - a non-Claude mod would need an unused Claude Code grant: against minimal authority [claude, codex; VISION V5, pkg 4.5; diagnostic: yes]  + no format change [codex]
O5 every mod with Http gets the section  - Http says nothing about a judge; abandons P11's declaration [codex; diagnostic: yes]  + no pkg change [codex]
Positions: blind: claude O1, codex O1; r1: not run (blind agreement, each other option steelmanned).

# Six conditions
1. Same option: yes (O1, blind).
2. Changes named: yes (none).
3. Diagnostic cons rebutted or accepted by both: yes (older readers: accepted cost, as for `main`).
4. Keeps every VISION clause, no Door H: yes (no grant widened, no check weakened).
5. Deciding facts backed by the repository: yes (pkg 4.2 unknown-key refusal and `main` precedent, read in pkg/TECHNICAL.md and pkg/src/meta.rs).
6. Each option steelmanned by a side that did not choose it: yes (codex gave the case for O2-O5; claude for O2, O3).

# Outcome
Concluded O1. Corrections to the S241 draft (Codex): eligibility exactly `can_enter_or_replace = granted_http && (declared_judge || granted_claude)`, `show_section = kept_key || can_enter_or_replace`, applied to saving keys too; absent or false is no declaration and revokes nothing; pkg must not claim identical release bodies (manifest bytes change the package id and size), only an unchanged release schema and existing golden fixtures; S63b separates Http withdrawn with a kept key (removal and missing permission shown) from no Http and no key (no section); 19.4's showing contract uses `declared` consistently and states reader compatibility.


# Human (2026-12-01, relayed by the sync session to Deputy Rock)

Veto of the general mark, narrowed. The human: "Shouldn't this just have been handled by a judge capability with a WIT interface contract that we give a grant on?" and "I was thinking more in terms of a Jev mod, so that we didn't have to change the host than then other mods can be granted access to the Jev mod."

The mark `judge = true` stays, but only means "this mod keeps a judge key, show its key section". It is for the one key-holding judge mod (the Jev mod), grants nothing, and no consumer carries it. Consumers import `mods:jev/judge` and get the `Call { interface, provider }` grant (pkg 4.5): shown at install, withdrawable; they hold no key and no account. Host unchanged.

Root cause noted by the sync session: the ledger part P11 stated a mechanism ("a pkg manifest mark", "Host unchanged") instead of the demand, and this frame quoted it as a clause, which anchored both sides.
