# Spec log

Append-only, newest first. A record: never cite it as a rule.

## 2026-12-01: the vault, a host-kept store of secrets with a reserved vault mod

The human: "I think that we need an environment variable mod or some kind of secure configuration mod. Maybe that's more generic. This mod can come with policies of mapping who, which mods, and query what keys. So then we can inject environment variables as a particular key, And grant certain mods the privilege of querying that. Maybe this vault can be called 'vault'."

The human, on env vars: "When I said it I meant that we could do something like Spring Boot. Mapping environment variables to a namespaced key name. Or alternatively, map a secret configuration key to an environment variable expression that resolves to a value if it is defined."

The human, on keeping values from mods: "I forgot about the rule that mods should not access keys at all. That's obviously most secure, but I'm just not sure it is practical in all cases. It would mean something needs to be able to enrich outgoing calls in fairly arbitrary ways... Maybe let's collaboratively explore the possibilities here"

Answers chosen in the interview: values never reach a mod, the host injects; the host keeps values and the vault mod is UI and policy; keys come from the app, the host environment and mods; header patterns, sealed operations and adapter mods now, egress-locked reads later; shell sessions deferred; grants from `mod.toml` with install consent; dotted names with both env mappings; mod writes write-only under its prefix; the vault replaces the judge account; a new value at next use, with a record of each use; a reserved admin interface for `mods:vault`, every change confirmed.

- secret, vault: terms added (said)
- F-VAULT-1 to F-VAULT-8 added (must level as written, said; F-VAULT-6 ends live uses: said, as "next use"; the `gone` outcome inferred from host 19.4)
- F-RUN-7 widened: the grant kind "the use of a named secret" (said)
- FUNCTIONAL Later: secrets in shell sessions (said, deferred); egress-locked reads (said, later)
- spec/TECHNICAL 6: row Vault and a Not protected item (said; the "no placeholder in a body or query" rule inferred from rung B being rejected)
- deferred: F-VAULT-* in spec/TECHNICAL 9, Not designed yet, with the fixed decisions listed (they are the human's decisions, so the entry names them; the build slice designs the rest)
- replaced on build: the account `judge` (host 19.4) and the mark `judge = true` (pkg 4.2) by F-VAULT-*; their text stays until the slice retires it
- proposed for VISION: append to V5 "A mod uses the person's secrets only where the person allowed, and never reads them." (answer: yes, 2026-12-01)
- record: spec/design/vault/PROPOSAL.md
