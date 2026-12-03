# Vault and gateway: design proposal (Door H and C)

A record, not a contract: the rules are F-VAULT-1 to F-VAULT-5 in
`spec/FUNCTIONAL.md`, the row "Vault and gateway" of `spec/TECHNICAL.md` 6
and its entry in section 9. This page keeps why, and what was not chosen.
Settled with the human on 2026-12-01 and 2026-12-02; their words are in
`spec/LOG.md`.

Door H: it changes the security model (`spec/TECHNICAL.md` 6): a granted
mod may now see a credential, and a mod may set its own credential headers
on `https-stream` (host 19.4 refused them). Door C: two formats in `mod.toml` and the
release (the grant `Env { prefix }`, the request scope), and, later, the
retirement of the account `judge` and the mark `judge = true`.

## Principles (the human, 2026-12-02)

- **Defaults, not absolutes.** "Absolutes are only rarely practical/useful."
  watane steers toward the safer route and says why, and leaves the
  stronger grant to the person (V5).
- **A minimal host.** The host grants coarse capabilities: plain network,
  a call to a provider. Path-level policy, credential mapping and their
  pages are mods, so they "plug and play on the same thin app shell".

## Change

1. **Vault: a mod.** It keeps the participant's secrets in its own state,
   from its page and from the host's environment. A mod reads a secret by
   calling the vault, under a `Call` grant. "Any mod who is granted access"
   may read. watane does not recognise a vault: the call is a `Call`
   grant like any other.
2. **Gateway: a mod.** It holds a call grant to a vault and `Http` grants.
   Its configuration maps, for example, `host/path` to a header name and a
   vault key. It sends requests for the mods that call it and adds the
   credential; they never read it. "Very few apps should have access to the
   vault, and most have enough by using the gateway."
3. **Host: plain network.** The `Http` grant and `https-stream`, with no
   host-held credentials, stay what a mod uses when no identity is needed.
4. **Request scope.** A mod writes, for an interface it imports, what it
   asks in the provider's terms, e.g. for a gateway
   `POST https://api.jev.ai/v1/judge` with `jev.key`. pkg carries it opaque,
   the app shows it with the call grant, and the provider reads the
   approved scope of each caller. The host does not interpret it.
5. **Credential headers on streams.** A mod may set its own
   `Authorization`, `Cookie` and `Proxy-*` headers on `https-stream` to
   its granted hosts (until now only the host could, for its accounts), so
   a gateway can serve streaming APIs.
6. **Env grant `Env { prefix }`.** The other new host capability: a mod reads
   the host's environment variables with a stated prefix. A vault uses it
   for the Spring Boot-style source (`WATANE_VAULT_JEV_KEY` gives
   `jev.key`; a value `${VARIABLE}` read at use). A preview gets none.
7. **Providers are picked.** A consumer imports a gateway or vault
   interface; the participant picks the mod that serves it (F-BUILD-3), so
   gateways for AWS signing or OAuth can compete.
8. **Judge key.** Once a gateway serves the Jev mod, the account `judge`
   and the mark `judge = true` retire. The account `openai` stays (a login
   the app refreshes).
9. **Deferred:** secrets in a Claude Code shell session's environment.

The vault and gateway mods are designed in their own repositories, not
here; watane holds only the host surface and the consent.

## Alternatives

**The host as the vault and gateway** (this PR's first version,
2026-12-01). The host kept values and injected them as a header for bound
origins, or ran sealed HMAC and signature operations; a mod never read a
value; a reserved vault mod edited policy. Strongest isolation, but every
new way to apply a credential grows the security core, and it kept the
absolute "no mod reads a secret", which the human did not mean. Its review
also found leaks that came from host-side expansion (`${VAR}` in a value a
mod wrote).

**Where the request detail lives.**

| Option | For | Against |
|---|---|---|
| Gateway config only | no watane change | consent on a mod page, not the consent view; consumer learns at run time |
| Request scope, opaque, shown at install (chosen) | consent in the app; host stays HTTP-agnostic; works for any provider | enforcement is the provider's |
| Runtime ask through the gateway | no watane change | approval on a spoofable mod page |
| A typed grant the host checks | strongest | the host learns HTTP gateway rules: half a host part again |

**The environment source.** A host grant with a prefix (chosen: small and
reusable by any configuration mod); the app hands the variables over once;
or no environment source.

## Consequences

- §6 no longer says no mod sees a credential: a vault and a gateway that
  the participant granted see the secrets they read and the traffic they
  carry. The participant chooses which to trust.
- system-one's charter line "never a key in a mod: the host keeps it" needs
  a new reason: the Jev mod still holds no key, but a gateway does, not the
  host (a change in `watane-mods/projects.toml`, not here).
- watane's host gains two small things (the env grant, the scope pass-through)
  instead of a secret store, a binding checker and crypto.
- A provider can ignore a scope; a granted gateway is trusted, as a
  granted provider is today.
- Until a gateway mod exists, the Jev mod keeps the account `judge`.
- Deputy work on judge keys and secrets waits for this PR.

## After the second review (2026-12-02)

A second review found: an update could widen a scope silently (now a new
grant); a gateway could not add a key on a stream (now allowed to granted
hosts); `Env { prefix }` could reach the host's own variables (now never,
with a prefix grammar); a scope was not tied to its provider (now it is).
The human removed watane's recognition of vault calls: "Watane doesn't have
to recognize this; that was your own suggestion."
