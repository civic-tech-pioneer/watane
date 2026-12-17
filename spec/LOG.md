# Log of spec changes

A record, newest first: never cite it as a rule.

## 2026-12-15: scenario ids carry their unit

Merlijn chose ids that do not overlap over a narrower slice pattern (PR #803 closed): every scenario id is `<UNIT>-S-<n>`. Renamed here: host S1–S100 to HOST-S-n, log S1–S36 to LOG-S-n, pkg A1–A45 to PKG-S-n, dist A1–A50 to DIST-S-n (dev and install already had DEV-S and INST-S). README rule 7 states it. app, net and node follow in their rollout PR.

## 2026-12-14: project VISION in template form (proposal)

Proposed for Merlijn's approval with the rollout PR; nothing here is decided until they answer.

- Sections now follow the project VISION template: statement, Why, Goals, Non-goals, Trade-offs, Priorities, Success, Later. "Order of work" became Priorities, ranked outcomes without step numbers; "Each step must work before the next one starts" and "a question that only a later step needs waits" left the vision (scheduling belongs to the plan).
- proposed for VISION: statement without "the watane maker tools" and with "unlike an app store or a platform".
- proposed for VISION: Why and why-now without technology ("a runtime that connects mods through typed interfaces", "isolated runtimes and signed publication").
- proposed for VISION: V1, V2, V4, V5, V7 reworded as outcomes for a person without parts or technology; V5's device-use sentence moved to VB5; V7's last sentence moved to VB4, which says it carries what people want, believe and know (dist does move mods between people).
- proposed for VISION: VB1 to VB5 ids; VB2 reworded without part names.
- proposed for VISION: Priorities 1 to 9 as observable outcomes; Success 6 to 9 added for priorities 6 to 9; Later without the first-version wording.
- Reviewed by three fresh reviewers against the template; the last found no departures.

## 2026-12-14: project documents state what holds today

Form, by the rollout of the spec structure (M12, M3). No rule changes meaning; where a record was the only place a rule was stated, the rule now sits in TECHNICAL and the story in NOTES.md.

- History out: step, stage, slice, review and plan-item ids (P16, P17, P21, P22), dates and "built in A3, until then" notes removed from FUNCTIONAL and TECHNICAL. Each "until then" note that describes a 0.1.0 mod now reads "For a 0.1.0 mod: ..."; TECHNICAL states the 0.2.0 rule in its body.
- FUNCTIONAL areas renamed from build steps to what they do, each with `serves` (inferred from the goals each area's requirements name).
- TECHNICAL: `Realises:` on every section (inferred, for review); section 7 renamed "Decisions"; section 8 now holds only where journeys are tested; section 9 holds only what is not designed yet; section 11 has no open question.
- Records moved to NOTES.md: the build order (section 8), the design status per step (section 9), the settled O-2, and PEERS section 11.
- Rules extracted from those records: W35 gains the six manager answers, W38 the restart detection and ask-resolved answers, TC-8 the three host parts that stay, section 4 the durable workflow library, and a new decision W44 holds the vault and gateway rules.
- split check: none (code: the project's requirements are already split by subsystem; a capability of the project would not match one code unit).

## 2026-12-14: adopted by spec-adopt

Merlijn approved rolling the spec structure out to every watane subsystem and mod (thread "Restructure watane project, pkg, log, dist, install specs"). `factory/config.toml` gains `[spec]` with levels, subsystems and records (`S[0-9]{3}`, the slice ids); spec-lint findings are errors from here on.

## 2026-12-13: objects cross between mods

The human, in the sync session, after weighing the rule "only host resources cross links" against the gateway:

> Just allow passing objects, not just values. Not passing objects is too restrictive a rule. That includes both WASI interfaces, but also ones of mods themselves. It is up to the software developers to write something that is safe, and it is up to human evaluation and "certification" whether a mod's requested permissions are legitimate and safe.

On where authority-flow safety lives: "this probably fits better at another level - norms for mod api design and include enforcing those norms through agentic code evaluation", and a mod design guide: "How to not accidentally leak resources that would violate grants or their withdrawal, or the mod lifecycle". On certification: "People can evaluate certifications from anyone. How they trust that person is up to them." On V5: "that part of the vision is probably too absolutist. It would be better worded as that permissions are fine-grained and enforced, so the user has a high level of transparency and control." On a stopped maker: "Owned data fields on the object can probably continue to be responsive. But references that would call the mod back would obviously have to respond differently (defaults, exceptions, many options)". After the probes (`spec/design/objects/PROBES.md`), on a call that cannot answer "gone":

> B - We should support responding for mods that are gone. But if it is not or incorrectly implemented, panic is correct. Probably good to include a warning at installation time as well though.

On where the agent check runs: "Before install is probably best. Before publishing is probably also a good moment. Both can just be mentioned without implementing them though for now. I want to first get the basics of packaging and distribution working well". To the rest (the V5 and V6 wording, holding is the authority, the gateway's vision wording): "agree with the rest".

- V5 changed (vision, approved): fine-grained, enforced permissions and the person's view and control replace "without risk to their data, or to the data and authority of their other mods".
- V6 changed (vision, approved): anyone can evaluate a mod and vouch for it; each person decides whose evaluations to trust.
- F-RUN-5 changed (decided, said): holding an object is the authority to call it, without a grant of its own.
- F-RUN-17 added (decided, said): objects, standard and mod-defined, cross between mods and move.
- F-RUN-18 added (decided, said): a stopped or removed maker gives a "gone" answer where the design leaves room; otherwise the holder's instance ends, as a trap does.
- F-INST-17 added (decided, said): the plan warns of objects whose calls leave no room for "gone".
- F-MAKE-7 added (decided, said): the mod design guide. F-MAKE-8 added (decided, said): an agent check before install and before publishing; later, after packaging and distribution work well.
- TECHNICAL section 4: the rule "a resource that a mod defines never crosses a link" replaced by "Objects across links" (stand-ins, move, holding is the authority, fences, the `gone` case, the link type check, `wasi:http` moves). Section 6: an Objects row, the Broker exception, two Not protected lines. Security check relaxed by the human's decision: the broker's grant check at each call does not apply to a method call on a held object.
- Deferred: the host, pkg and app documents and the code follow in one slice; until it merges they still describe the old rule (host 6.6 step 4). Not designed yet: the consent before a `session` is handed on, which mod's settings govern a moved request, a moving `toolset`, typed streams (Wasmtime 53 or 54).

## 2026-12-09: parked nested refusal device-use limit

Deputy ruling in [PR #580](https://github.com/civic-tech-pioneer/watane/pull/580#issuecomment-7569788659): a parked refused nested call holds its lifted arguments on the host until its task ends, many times over, until the person disables the mod.

- TECHNICAL section 6 Not protected changed (decided): this host memory use is an accepted device-use limit.

## 2026-12-09: review round 1 accepted async limits

Deputy ruling in [PR #580](https://github.com/civic-tech-pioneer/watane/pull/580#issuecomment-7555409106):

> A stream end is closed; a future end stays pending. The sync gate does not hold async commits. An inbound allowance can remain held by a callee that ignores cancellation. Pipe payloads are `u8` or `list<u8>` until A4.

- TECHNICAL 4 and 6 changed (decided): a cross-store future or stream has a byte payload; a wrapped nested result is refused at admission. Cancellation leaves a returned future pending while closing streams. A callee that ignores cancellation may keep inbound allowance occupied. The review's zero-size-element cost was fixed by charging at least one byte per element.
- TECHNICAL 4 also refuses nested-call parameters carrying a future or stream (inferred from F1.1's cross-store boundary): their ends cannot move into the provider's store.
- Removed stale pre-A3 status markers in TECHNICAL 1 and 4 and corrected the 0.2.0 stub citation to host 6.7 rules 1 and 3.

## 2026-12-09: D006 refusal ABI for A3

Deputy answer to the build team's BLOCKED S443 question, recorded in
[PR #580](https://github.com/civic-tech-pioneer/watane/pull/580#issuecomment-7549308533):

> Host-owned 0.2.0 imports carry explicit WIT errors.
>
> Nested `mods:*` calls: 0.2.0 admits them only as async imports to async exports.
>
> Accepted limit: a guest that receives the error runs on; it holds only its own instance.

- The security model's Not protected entry records the guest run-on limit (decided, deputy ruling).
- The section 4 `on-cancel` comment cites host 6.7 without assigning it to the nested-call rule.
- The Wasmtime 51.0.1 nested-call probe passed before the ABI change: refusal before provider entry and at result return propagated exact codes and cancellation; both affected instances later committed another call.

## 2026-12-09: cut the live release proof ([watane#519](https://github.com/civic-tech-pioneer/watane/issues/519#issuecomment-7542773147))

The human, asked to reduce the live proof's setup to one controller repository and one seed, answered:

> Yes, cut it.

They also said: “Yes, you can create repos and environments with my install as you have done many times before. Secrets I will set up.”

- The disposable provider and consumer live inside the controller repository. There is no source tag in this proof.
- `WATANE_RELEASE_IDENTITY_B64` is the only secret. Jobs use the built-in `GITHUB_TOKEN` with explicit permissions for state, site and dispatch work. The dispatch GitHub App returns only if agents later receive their own GitHub identity.
- The seed remains confined to the signing step on protected `main`; the durable state record and pinned tool digests remain required.

## 2026-12-08: O-1 decided, memory limit only

The human, in the sync session, after seeing how the fuel, time and memory limits work, what they cost and how far they reach into the code:

> Remove fuel and time, keep memory.

- O-1 closed: the sandbox keeps its memory limit and drops the fuel and time limits
- F-RUN-3 changed (decided, said): the host limits the memory of each call, no longer its time
- F-RUN-9 changed (decided, inferred): the exception for an answer that uses up the call's time or fuel goes, as those limits go
- TECHNICAL section 6, Sandbox row; the collect paragraph of section 4; W34: fuel and time removed (inferred from the same words)
- Deferred: the subsystem documents (host, app, dev and others) and the code follow in one slice; until it merges they still describe fuel and time
- Bounding execution again stays the VISION's Later line (V5)

## 2026-12-08: V5 staged by risk appetite; idiomatic component-model forms first; optional durable workflows; limits open

The human, in the sync session, on system-one's 24-hour retention and the per-call limits:

> I would very much like to stick to an idiomatic Rust/WASI style of communication and not put something custom next to it if we don't need to.

> On hindsight, this stuff was a bit premature. They are interesting features, but we may assume that the installation itself is an acceptance of risks. We can add extra protective features, but we have to consider the costs and benefits. A mod that is ill behaved can easily be killed off as a process and uninstalled. Should we complicate all mod integrations for these reasons?

> Sure, but we can kill Watane, it's not like we have never had to deal with runaway processes in OSes

> I don't mind to keep it, but it shouldn't complicate the overal async design. It's async design first, then safety can come after.

> I would prefer it if we can disregard this even for now. Because we will keep dragging these features around. I have to understand first how they could (needlessly) complicate our code

> I'm just more generally looking into keeping the host as lean as possible

> we don't need durable workflow steps for everything. We should just have the option to make durable workflows.

> I feel like this is a rather big re-design. And I want it to be done properly.

- TC-8 added (should, said: "very much like to stick to an idiomatic Rust/WASI style ... if we don't need to")
- O-1 added (open): the per-call limits; the human wants to see their cost first ("I have to understand first")
- O-2 added (open): which of watane's own async mechanisms give way, settled by the async design document
- V5 changed (vision, proposed and approved): safe for the person's data and for the data and authority of their other mods; risk appetite managed with tools, grants first; the device use of a mod outside them for now. The human, on the proposal: "That is fair. Alternatively, we can make the vision also staggered. E.g. it is our ambition to have mods be safe in use, and we will offer tools to manage risk appetite. Initially that is grants that provide a certain level of protection within the system, but leaves part of it outside. In the future that might be additional mechanisms that bound execution and/or resources." On the staggered draft: "LGTM, proceed"
- Trade-offs section added to VISION (proposed and approved): "V3 beats V5 for protections against how much of the device a mod uses". The human: "I like it!"
- Later line added to VISION (approved): tools that bound a mod's execution and its use of the device
- F-RUN-16 added (decided; inferred in its detail: steps, restart, calls across mods): optional durable workflows. The human, asked where they belong: "I imagine that I will want to exchange workflows also across mods. Which options allow that possibility?"; on a library in each mod plus one shared workflow interface, with a runner mod later for handing running workflows between mods: "LGTM, proceed"
- F-RUN-3 unchanged, under O-1
- no change: "keeping the host as lean as possible" is already the VISION's thin layer

## 2026-12-07 — unattended releases with the participant's own identity

The human, on the release demo with each signature approved in the app (deputy, about 16:40 UTC):

> Now, I don't mind this as part of the demo. But just as a headsup: I don't want this to be the normal release cycle :). Claude/Codex are permitted to update these mods outside of Watane.

Asked whether a separate factory identity or their own key should sign:

> My own key is fine. Both of these processors are under my control, so it's fine that I reuse the same key.

- F-AGENT-4 and F-PUB-10 permit unattended release statements only, signed on the participant's own channel. Releases made in the app and every other kind of signature still require app confirmation.
- This supersedes [agentic-harness #271](https://github.com/civic-tech-pioneer/agentic-harness/issues/271)'s “the signing key never leaves the human's Mac” for releases. The participant provisions one workflow secret themselves. Agents get dispatch access only.
- Accepted risk under spec TECHNICAL 6, Not protected: whoever holds the secret store or gets a copy of the seed can sign as the participant, including outside the release workflow's allowed kind. Revoking workflow access does not revoke a copied seed.

## 2026-12-07 — release pins and a maker's release command

On “C. watane-dev fetches the original instead of keeping a copy”, the human said:

> I'd favor pulling this forward tbh. I think we're due making the whole releasing more mature so that it becomes usable.

S425 proposes exact build inputs, app-equivalent keyless verification and a resumable release command. The later answer above governs release signing. The design and build order await the human's veto opportunity before implementation. [S425](design/S425.md)

## 2026-12-07: vault and gateway mods, co-designed

The human, on a vault that must hold an unlocked key between calls (each call gets a new instance, host 6.5): "Host capability to hook into encrypted/secure storage capabilities of the OS. But we can start with plain first."

The human, on where a gateway may send: "A gateway can reach any destination in principle. Downstream dependent mods request grants for specific hosts with their release."

The human, on a consumer's request scope for a gateway: "Just host is granular enough. No need for paths/methods at this point."

The human chose: the gateway checks each request's host against its caller's scope itself (not the host, through the caller's own `[http]` grants); the vault and the gateway in two repositories (civic-tech-pioneer/vault, civic-tech-pioneer/gateway); the order host surface, vault, gateway, the Jev mod on the gateway, then the account `judge` retired.

- F-RUN-7 and spec/TECHNICAL 9, the any-HTTPS-host grant: designed since by S481; TECHNICAL W44 adds that the gateway, not the host, checks each request against its consumer's scope, by host only (said); the 6 row "Vault and gateway" names the stronger grant (inferred)
- FUNCTIONAL Later: a host capability over the OS's secure storage for a vault (said); until then a vault keeps values in its own state (said: "start with plain first")
- record: the mods' own design is in watane-mods `vault/design/VISION.md` and `gateway/design/VISION.md`; ledger collective-stack ST7a, ST7b

## 2026-12-06: plans approved whole, publishing with providers, signed configurations, audited updates

The human, on a publish that needs several statements: "How it is viewed is indeed separate. My ideal would be a visualization of the graph of mods, their dependencies, and their required grants between them that you can as a batch accept. After all, it's usually not that useful if you want to install some top-level app and it has a requirement that you install a whole bunch of other apps, but ultimately fail to grant one mandatory thing that makes the whole app chain impossible. So regardless of how we provide the overview, I do think it's important to be able to understand the totality of the required change and accept that as a whole, or not."

The human, earlier in the same conversation: "every mod should be able to declare its dependencies. And we need to be able to resolve those dependencies and install them in reverse topological order." and "we ought to be able to save our configuration and start the app from that saved configuration. If I want to just start with the previous configuration, I should not have to reinstall every app and re-approve every grant." and "we start from a safe configuration and then get offered updated releases at startup time."

The human, on a saved configuration: "Yes, I want this. And indeed, a signature is a requirement in order to be counted as consent; otherwise, it's too easy to manipulate a config file."

The human, on updates: "Yes, automatic installation should be possible when no new grants are required, but I do want there to be a kind of safeguard in place that the upgrade is a safe one. That the logic has not been manipulated in bad ways. But that builds on top of the trust system and signatures. So, if it is signed as safe by a trusted channel, then indeed we can consider it safe to upgrade."

The human's answers to the open points: on withholding, "Yes. No warnings for optionally demanded grants. With some kind of feedback when leaving out a required grant that the app may not operate as desired by the user or intended by the developer."; on a publisher as its own auditor, "Yes. In the end it is just a signature. It is up to the consumer whether they feel that the signature warrants trust in the release."; on local mods in a configuration, "Fine to start with public mods. But local mods are a definite requirement, so we should build for extensibility there."; on updates, "if we change the behavior at all, I'd prefer it to be a configuration option per mod or mod provider or so (e.g. auto-update). I'd prefer to not make changes until we introduce that option, because what's currently there is also a desirable behavior in many cases"

- terms auditor (any channel, the publisher's own included: said, with the human's reason), configuration added (said)
- F-INST-12 added (should, inferred): installing a plan all or none follows from "accept that as a whole, or not"; the human said nothing about failed installs
- F-INST-13 added (decided, said: "important to be able to understand the totality of the required change and accept that as a whole, or not"); the graph view is may ("My ideal would be", "How it is viewed is indeed separate")
- F-INST-14 added (should, said "I'd prefer"): a change to updates comes as a setting; granularity assumed ("per mod or mod provider or so"); the auditor condition is one choice of it; F-INST-7 and APP-F-39 are unchanged ("I'd prefer to not make changes until we introduce that option")
- F-INST-15 added (should, said "we start from a safe configuration and then get offered updated releases at startup time")
- F-INST-16 added (said, option c): withholding stays; feedback for a withheld required grant ("some kind of feedback": the form is open); the optional mark on a grant is inferred from "optionally demanded grants"
- F-PUB-9 added: dependencies first (said: "resolve those dependencies and install them in reverse topological order"); each release keeps its own confirmation, and one confirmation for the whole publish is later. The human, asked about the dist VISION line: "I really have trouble to through all of these details right now. I just want to get something simple working here." So the dist VISION stays unchanged.
- F-CONF-1, F-CONF-2 added (said: "Yes, I want this"); F-CONF-3 signature as the condition of consent (said), the plan for differing parts inferred; F-CONF-4 pinned releases (should, inferred); F-CONF-5 local mods (said: "a definite requirement"), room in the format should ("we should build for extensibility there")
- F-INST-2, F-AGENT-4 widened: a signed configuration counts as the confirmation (said)
- spec/TECHNICAL 6 confirmation floor row: the configuration check (inferred)
- dev DEV-F-54 replaces DEV-F-36
- retired: DEV-F-36 (replaced, see the line above)
- Later: audits narrowed to those other than F-INST-14
- deferred: F-INST-12 to F-INST-16, F-PUB-9, DEV-F-54, F-CONF-1 to F-CONF-4 in spec/TECHNICAL 9, Not designed yet

## 2026-12-05: watane stays a thin layer; mods do the work

Asked whether stage-5 sharing (signing, publishing and verifying shared batches) is done by the attitudes mod on watane's general capabilities rather than by watane itself, the human answered, and stated it as a general preference: "Yes. Watane should stay a thin layer between the OS and the mods. The mods should do the work whenever possible"

- spec/TECHNICAL 2, Rules: a demand that a mod could meet goes to a mod, and watane gets the general capability that the mod lacks (should, said; "the general capability that the mod lacks" and the reason in a section 7 row inferred)
- proposed for VISION, appended to the paragraph "watane serves the implicit route ...": "watane stays a thin layer between the operating system and the mods: the mods do the work wherever they can, and watane adds only the general capabilities that mods cannot provide themselves." (answer: approved, the human 2026-12-05 ~17:45 CET: "You have my blessing"; applied to spec/VISION.md)
- record: stage-5 sharing by the attitudes mod is the case that prompted it; no watane requirement changes for it here

## 2026-12-02: vault and gateway, after a second independent review and spec-check

The human, on how watane recognises a call to a vault: "Watane doesn't have to recognize this; that was your own suggestion."

The human chose: a mod may set its own credential headers on `https-stream` to its granted hosts; the V5 sentence as written.

- retired: F-VAULT-3 (watane showing a vault call as a stronger grant: my suggestion, not the human's)
- F-VAULT-1: the vault mod's private state named as the exception (inferred, review N1)
- F-VAULT-4: scope and call grant decided together; bound to the provider; a changed scope is a new grant; another provider asks again; text set apart in the consent view (inferred, review B1, S4, S5)
- F-VAULT-5: prefix grammar, host variables never given, matching names shown, previews get fixtures (inferred, review S1, N3)
- spec/TECHNICAL 6: the agent layer row and W39, and host TECHNICAL 14, narrowed to "no mod sees a credential that the app or the host holds" (inferred, review S6)
- spec/TECHNICAL 9: credential headers on `https-stream` (said); release-body field, Env as an import, process environment, a gateway's fixed hosts (inferred); inferred items marked (review S7)

## 2026-12-02: vault and gateway as mods on a minimal host (replaces the host vault of 2026-12-01)

The human (relayed by the sync session, on #328): "I'm considering splitting this into a vault and a gateway. The gateway would then do the credential injections by reading from the vault. The ideology then becomes that _very_ few apps should have access to the vault, and that most have enough by using the gateway. We should then be able to set a dependency in our mod on a gateway or vault, including a spec of what exact path/details you're requesting a grant to."

The human: "Make the host an unprotected gateway that mods are granted access to when their user wants them to allow network access without any identity/credentials. Then the gateway becomes a mod that facilitates identity/credential injection into network requests that it reads from the vault, through configuration (e.g. host/path => header name + vault key, etc.). The secure gateway mod is then what other mods use to obtain network access that includes identification."

The human: "Absolutes are only rarely practical/useful. The more nuanced answer is that we should dissuade people from using or granting that access, and show them safer routes. But there are cases where such a direct grant is the best route or only viable route, and where it doesn't have to hinder safety." and "The general design principle is to have the minimal host surface, and have mods do most of the work so that it becomes easy to plug and play on the same thin app shell."

Answers: vault read access for "Any mod who is granted access"; env source by a tiny host grant; the request spec as an opaque block shown at install; rewrite #328.

- V5 sentence replaced: "Where a safer route exists, watane shows it and steers toward it, such as a mod that uses a secret without reading it; it leaves the stronger grant to the person." (proposed from the human's words; answer: yes, 2026-12-02; replaces the two V5 sentences of 2026-12-01, which never reached main)
- terms secret, vault redefined as mods; gateway, request scope added (said)
- F-VAULT-1 to F-VAULT-5 redefined (should for F-VAULT-2, said "dissuade"; the rest said); they never reached main
- retired: F-VAULT-6 F-VAULT-7 F-VAULT-8 (the host vault, superseded before merge)
- F-RUN-7: the grant kind for the host's environment by prefix (said)
- F-MAKE-4: a preview gets no host environment (inferred)
- FUNCTIONAL Later: shell-session secrets kept; the read grant item removed (reads are now allowed by grant)
- spec/TECHNICAL 6 row "Vault and gateway" and a Not protected item; 9 entry (said; "pkg and the host check only its size and form" inferred)
- deferred: the vault and gateway mods are designed in their own repositories (inferred from "minimal host surface")
- record: spec/design/vault/PROPOSAL.md rewritten; the host vault is kept there as the alternative

## 2026-12-01: the vault, after an independent review and spec-check

The human, on reading a secret: "There might be legitimate routes where reading the key is the best way forward. I don't mean to block those from ever happening. There is just a preferred route where the mod doesn't read it and we manage to inject it where required."

The human chose: pin the vault mod by publisher identity; apply the reviewer's remaining fixes.

- V5 sentence replaced (proposed, from the human's words): "A mod uses the person's secrets only where the person allowed. By default the host applies a secret for the mod and the mod does not read it; a mod reads one only where the person allowed that as well."
- VISION step 11 and F-AGENT-5: "holds no key" narrowed to "holds no key of its own" (inferred: the vault keeps the participant's keys)
- F-VAULT-1 weakened from "no mod reads" to "by default no mod reads; no read grant in the first version" (said)
- F-VAULT-2: binding confirmed before use, optional path prefix, closed list of sealed operations, never in a body or query (inferred from the review)
- F-VAULT-3: a use also needs the `Http` grant of its destination (inferred, as the judge account requires today)
- F-VAULT-4: values typed only in an app view; name grammar, collisions and CR/LF refused; undefined `${}` fails the use; env secrets bound in the app (inferred)
- F-VAULT-5: prefix by identity, no `${}` expansion, deleted with the mod (inferred; closes a leak the review found)
- F-VAULT-7: record of the last 30 days (assumed)
- F-VAULT-8: pinned identity; new values typed in the consent view (said, inferred)
- F-MAKE-4: previews get fixture secrets only (inferred)
- FUNCTIONAL Later: egress-locked read replaced by a read grant shown as stronger (said)
- spec/TECHNICAL 6 Vault row and 9 entry follow; judge migration one secret per provider, granted to it only (inferred)
- correction to the entry below: F-VAULT-6 "ends each use in progress" is inferred from host 19.4, not said; the human said only "next use"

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
