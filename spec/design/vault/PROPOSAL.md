# Vault: design proposal (Door H and C)

A record, not a contract: the rules are F-VAULT-* in `spec/FUNCTIONAL.md`,
the Vault row of `spec/TECHNICAL.md` 6 and its entry in section 9. This
page keeps why, and what was not chosen. Settled with the human on
2026-12-01 in an interview; their words are in `spec/LOG.md`.

Door H: it moves a security boundary (`spec/TECHNICAL.md` 6). Door C: it
adds a format (`[vault]` in `mod.toml`, a grant kind in the release) and
a reserved host interface, and it retires the account `judge` and the
mark `judge = true` that S241 shipped.

## Change

The host's two accounts (`openai`, `judge`) become a general store of
secrets, the vault:

1. **Values stay in the host by default.** A mod names a secret and the
   host applies it; the mod does not read it. This keeps "no mod sees a
   credential" (section 6) and system-one's "never a key in a mod: the
   host keeps it". Reading is not ruled out forever (the human: "There is
   just a preferred route"): a read grant waits for a case (Later).
2. **A secret carries its binding**, confirmed by the participant: a
   header pattern for named origins and methods (today's judge account,
   generalised), or a sealed operation (HMAC, signature) whose result
   alone returns to the mod (signed requests, JWTs, most of AWS SigV4).
3. **Anything a binding cannot express goes in an adapter mod**: one mod
   per service uses the secret through 2 and offers a typed interface;
   other mods get a `Call` grant, never the secret. The Jev mod (system-one
   P13, collective-stack C8) is the first one.
4. **Grants**: a mod declares `[vault] uses = ["jev.key"]`; each becomes a
   grant `Secret { key }`, shown at install, withdrawable, checked at each
   use, together with the mod's `Http` grant for the destination.
5. **Sources**: the app; `WATANE_VAULT_<NAME>` at host start, mapped as
   Spring Boot's relaxed binding does (`WATANE_VAULT_JEV_KEY` is
   `jev.key`); a value `${VARIABLE}` resolved at each use. The
   environment wins, and the app shows it read-only.
6. **Mod writes**: under the prefix of the mod's identity only,
   write-only, never expanding `${...}`; the binding waits for the
   participant; removal of the mod deletes them.
7. **Rotation and audit**: a new value applies from the next use; removal,
   a changed binding or a withdrawn grant ends live uses (`gone`); each
   use is recorded without the value.
8. **The vault mod**, pinned by publisher identity: the page; the only importer of a
   reserved admin interface (as `agent-access` is `mods:agent`'s); it reads
   names, sources, bindings, grants and the record, and requests every
   change, which the participant decides in the consent view.
9. **The judge key migrates**: account `judge` and `judge = true` retire;
   a kept key moves once to a secret. Account `openai` stays, since it is
   an OAuth login the app refreshes.

## Alternatives

**Where a value may go** (the human: "I'm just not sure it is practical in
all cases"). Every outgoing byte of a mod already passes the host
(`https-stream`, `wasi:http`); a mod has no sockets. So the host can always
enrich a request; the question is how much it must understand.

| Rung | What | Chosen |
|---|---|---|
| A | header pattern for bound origins | yes |
| B | `{{vault:k}}` placeholder anywhere: header, query, body | no: a service that echoes input (an LLM repeats its prompt) hands the value back to the mod |
| C | sealed operations: HMAC, signature | yes |
| D | adapter mods offering typed interfaces | yes (no host change) |
| E | a mod reads a secret if its whole egress is the secret's binding | later, as one form of a read grant (FUNCTIONAL Later) |
| F | a plain "may read" grant | later, shown as stronger than a use; not the default route |

**Mod or host.** A pure mod that stores values and serves them under
`Call` grants needs no host change, but puts values in mods' memory
(rung F). A host part with no mod is simplest, but the page belongs in a
mod. Chosen: the host enforces, the vault mod is the page and the
policy editor.

**Grants.** Declared in `mod.toml` with install consent (chosen); granted
on the vault page only (a mod finds out at use); or the vault mod decides
at each use (makes a replaceable mod part of the boundary).

**Names.** Dotted names with both env mappings (chosen); names
namespaced by the owning mod; placeholders only.

**Shell sessions.** A CLI in a Claude Code shell (`gh`, `aws`) needs the
value in its environment, where the agent can `printenv` it (Q39 removed
the OAuth token for this reason). Options: adapter toolsets (rung D for
agents); an env grant shown as readable; a dummy token swapped by a host
egress proxy (needs TLS interception and an egress component, V27). The
human deferred it: no secret in a session's environment for now.

## Consequences

- One mechanism for every key; the judge account and its mark leave. Mods
  published with `judge = true` stop parsing once the mark is retired
  (pkg 4.2 refuses unknown keys): the slice must either keep accepting and
  ignoring it for a time or republish the Jev mod first.
- New grant kind `Secret`: a release-encoding change (pkg 5.1, 7.2), new
  consent words (app), a fake and preview rule (dev), host checks at call
  and apply.
- The host gains sealed crypto. Each operation is a small, testable
  primitive, but it is a signing oracle for the granted mod (section 6,
  Not protected).
- A participant can provision a headless or cloud home from its
  environment; whoever sets that environment owns the secrets (as with
  another program of the same user today).
- Agents in shells still cannot use vault secrets; services they need go
  through adapter mods and toolsets until the deferred case is taken up.
- Deputy work on judge keys and secrets waits for the slice that builds
  this.

## After review (2026-12-01)

An independent review and spec-check (Codex confirming) found: a mod could
store `${AWS_SECRET_ACCESS_KEY}` as its own token and have the host send it
out (now: mod values never expand); previews would have read real secrets
(now: fixtures only); the slug-only reservation let any publisher ship
`vault` (now: pinned identity); a `Secret` grant could reach an origin the
mod had no `Http` grant for (now: both); and V5's "never reads" contradicted
the Later read grant (the human: reading allowed, injection preferred).
