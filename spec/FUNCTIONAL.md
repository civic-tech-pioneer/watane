# Functional specification: watane

What watane does, without technology. Each area names the goals of `VISION.md` that it
serves; a requirement that serves another goal names it inline. A subsystem cites these
requirements by their bare ids (F-RUN-5). `TECHNICAL.md` says how.

## 1. Terms

| Term | Meaning |
|---|---|
| mod | The unit that a person makes, installs and shares. It has a page, a logic part, or both. |
| page | The part of a mod that the person sees and uses. |
| logic part | The isolated part of a mod that computes and holds its state. |
| interface | A named, versioned set of calls that a mod offers to other mods. |
| object | Something a call can hand to another mod that has calls of its own: a standard one, such as a web request, or one that a mod defines. Its maker is the mod that made it; its holder is the mod that has it now. |
| event | A message that a mod sends to the mods that subscribe to it. |
| collect | A question that a mod asks all the mods that subscribe to it at once. It gets back their answers in one list. |
| grant | One authority that a mod asks for and the participant approves. |
| host | The program that runs the installed mods together. |
| app | The desktop application around the host. The participant gives every approval there. |
| main mod | The mod that the app opens at start. The participant chooses it among the installed mods with a page. |
| manager | The view where the participant sees, finds, updates and controls the installed mods. The app has one; a mod can be another. |
| maker tools | The watane commands with which a maker and a coding agent create, check, test, preview and publish mods. |
| coding agent | An agent of the maker's choice, outside watane, that writes the code of mods. |
| preview | A host that runs a mod for its maker, with no identity and no data of the participant. |
| toolset | A named list of calls of installed mods that the participant gives to an agent. |
| client | The mod, or its page, that starts an agent session and reads it. It is the session's owner. |
| profile | A named, complete setting of an agent: instructions, model, tools, permissions, skills, subagents, limits and output format. The participant makes it. |
| agent session | A conversation between a mod and an agent, with its turns and its stored transcript. It lives until the mod that started it deletes it. |
| kernel | The mod `mods:agent`: it keeps the profiles, the sessions and their transcripts, the permissions and the delegation of agents. |
| provider | The mod that holds the Claude Code grant and starts the participant's `claude` program for the kernel: unchecked, or checked by a judge. |
| judge | A service that the participant chose, which reads an agent step and says whether it is safe. |
| workspace | A folder in which agents may read and change files: one that the participant picked for a client mod, or the scratch folder of one session. |
| origin client | The mod, or its page, at the start of a chain of calls that ends in an agent. A consent names it. |
| secret | A value, such as an API key, that the participant keeps in a vault under a dotted name (`jev.key`). |
| vault | A mod that keeps the participant's secrets and gives each to the mods that the participant granted a call for it. |
| gateway | A mod that sends network requests for the mods that call it, and adds to each the credentials that its configuration maps to it, read from a vault. |
| request scope | What a mod asks of a provider that it calls, written in that provider's terms, such as a method, a URL and a credential for a gateway. watane shows it and passes it on, and does not interpret it. |
| participant | A person with an identity in watane. |
| identity | A key pair that signs the statements of the participant. |
| channel | The public, ordered, append-only record of the signed statements of one participant. |
| package | One immutable version of a mod, as a file. |
| release | A statement in a channel that publishes one package. |
| mod repository | A public git repository with the source of one mod. The mod names it. |
| index | A channel that lists mods, also of other participants, and that a participant chose to search. |
| auditor | A channel that the participant chose to trust to state that a release is safe to update to. It can be any channel, the publisher's own included: it is only a signature, and the participant judges whether it warrants trust. |
| configuration | A list of installed releases with the grants that the participant approved for each and the providers each is bound to, signed with the participant's identity. |
| own machine | A machine of the participant, paired with the home that holds the identity. It holds no identity of its own. |
| full machine | An own machine that keeps everything that any own machine holds. |
| house style | Drift: the one look that the app and a new mod share, with its colours for a light and a dark theme, its type, its shapes and its rules. |
| light machine | An own machine that keeps only what it uses, and asks a full machine for the rest. |

## 2. Requirements

### 2.1 Make (serves V3)

- **F-MAKE-1** The maker tools create a complete mod from a template: a page, a logic part, its interface and its tests.
- **F-MAKE-2** The maker tools check a mod against the watane constraints, build it and run its tests.
- **F-MAKE-3** The tests include contract tests, which use a fake for each interface that the mod imports.
- **F-MAKE-4** The maker tools run a mod in a preview. The preview runs the mod in the same host as an installed mod, with exactly the grants that the mod declares, except the Claude Code grants, the participant's accounts and the host's environment: the maker tools offer a fake `claude` instead, a disposable host-made folder, fixture followed keys, a scripted followed-read response, and a scripted OpenAI stream. A preview cannot sign with the participant's identity; only an explicit test fake supplies a signature.
- **F-MAKE-5** Each command of the maker tools gives a result that a coding agent can read and act on.
- **F-MAKE-6** The maker tools hold no key and need no account.
- **F-MAKE-7** The maker tools include a mod design guide: how to design an interface that hands out objects without leaking authority past the participant's grants, past their withdrawal, or past the lifecycle of the mod that made them. (V3, V5)
- **F-MAKE-8** A coding agent checks a mod's interfaces and code against the norms of the design guide, and reports each place that breaks one, before the mod is installed and before it is published. (V3, V5)

### 2.2 Run together (serves V1, V2, V5)

- **F-RUN-1** The host accepts as a mod only a package with at least one part, and with at most one page and one logic part.
- **F-RUN-2** The host isolates each logic part from the device, from the host and from other mods. A logic part has only the grants that the participant approved.
- **F-RUN-3** The host limits the memory of each mod instance and stops a mod instance that exceeds the limit. The instance serves all calls of its mod until it ends.
- **F-RUN-4** The host isolates each page from the host and from other pages. A page calls only the logic part of its own mod.
- **F-RUN-5** A mod calls an interface of another mod only if it declared the call and the participant granted it. A mod that holds an object calls it without a grant of its own: holding the object is the authority (F-RUN-17).
- **F-RUN-6** The host delivers an event only to the mods that the participant granted the subscription. The sender does not choose or see its subscribers.
- **F-RUN-7** The grant kinds are: private storage, network access to named hosts and, by a separate stronger grant, any HTTPS host (sending and receiving data), a per-mod host-made folder, a read of followed channels' public keys and locations, a bounded read of public files at explicitly followed locations, calls to a named interface of a named provider, subscriptions to the events and collects of a named provider, the management of mods, starting Claude Code, with or without programs and the web, asking the app to sign purpose-labelled bytes and reading the own public key, and reading the host's environment variables whose names start with a stated prefix.
- **F-RUN-8** Each mod has private state. A failed call changes no state.
- **F-RUN-9** A mod can collect: the host asks each mod that the participant granted the subscription and gives the asking mod all their answers in one list. The asking mod does not choose or see who answered. An answer that fails is left out and does not fail the collect.
- **F-RUN-10** A named-host network grant permits sending data to and receiving data from its named host under the host's method and destination checks. A separate any-host grant permits a mod to send to any HTTPS host it chooses, after the person grants it, but never to a local address. The plan and manager distinguish the broader authority, warn that it can send data anywhere, and point to a gateway as the safer route. Either grant is withdrawable; withdrawal refuses the next send.
- **F-RUN-11** With its grant a mod reads and may share the public keys, optional locations and compromised flags of followed channels, including installed publishers. Withdrawal stops new reads, not retention of data already read. A preview gets fixture follows only.
- **F-RUN-12** With the identity-sign grant, a mod reads the own public key and asks for one signature over bytes and an ASCII purpose. Every signature needs a fresh yes in the app; the private key never reaches a mod. A withheld or withdrawn grant refuses the call. A preview has no real identity.
- **F-RUN-13** With its grant a mod reads, changes and deletes ordinary files in one host-made folder under its fixed folder parent. A returning approved import brings back the kept folder and its files; a first grant gets a new empty folder. The app approves the authority without choosing a path. Withdrawal stops new operations but keeps the files; removal keeps them by default and deletes them only when the person chooses delete-data. A preview has a disposable folder.

- **F-RUN-14** With a followed-read grant, a mod reads public bytes by GET beneath a base given by an explicit follow call for a non-compromised channel. Withdrawal always stops new reads; unfollow clears the explicit mark and stops new reads. A preview uses fixtures. File names the mod asks for can carry its data to those locations; eligibility probes reveal to the mod whom the person follows, and requests reveal that interest to those hosts.
- **F-RUN-15** Each followed-read connect refuses local addresses, including an explicitly followed base; paths cannot escape the base, redirects and credentials are refused, and response size and chain time are bounded. Remote bytes remain untrusted.
- **F-RUN-16** A maker can make a workflow of a mod durable and chooses which groups of calls are its steps: after watane restarts, a durable workflow goes on after its last completed step, and work that the maker did not make durable is not recorded. A mod can start another mod's durable workflow under a call grant and wait for its result. (V1, V3)
- **F-RUN-17** A call between mods can hand over objects, not only values: standard objects and objects that a mod defines. An object moves: once a mod hands it over, that mod no longer holds it. (V2)
- **F-RUN-18** When an object's maker is stopped or removed, its holder keeps what the object carries by value. A call that needs the maker gets a "gone" answer where the object's design leaves room for one, and the holder falls back to a default or reports an error, as its design chooses. Where the design leaves no room for one, the call ends the holder's instance, as a trap does; its next call starts it again. (V2, V5)

### 2.3 Install (serves V1, V5, V6)

- **F-INST-1** Before an install, watane shows a plan: the mod, its publisher or "local", the grants it asks for, and the provider mods it needs.
- **F-INST-2** watane installs a mod only after the participant approves the plan, or after the participant signed a configuration that lists that release with those grants (F-CONF-2), and only with the approved grants. The participant can withhold each grant.
- **F-INST-3** A mod that was made on this device installs without a signature. watane marks it as local.
- **F-INST-4** watane installs the provider mods of a mod first.
- **F-INST-5** The participant can open, disable, enable and remove each mod, and withdraw each grant at any time. A removal asks whether to delete the data of the mod.
- **F-INST-6** watane installs a package of another participant only after it verified the signature of the release and the digest of the package.
- **F-INST-7** watane installs an update without a question only if the update asks for no new grant.
- **F-INST-8** When a publisher withdraws an installed version, watane tells the participant and offers the newest version that is not withdrawn.
- **F-INST-9** A mod manages mods only with the grant to manage them. With it, the mod sees the installed mods, their grants and how they connect.
- **F-INST-10** A managing mod can make things do less on its own: disable a mod, withdraw a grant, close a page.
- **F-INST-11** A managing mod only asks for anything more: an install, an update, an enable, a grant, a pick of a provider, or a removal, with or without its data. The participant decides each request in the consent view, as if they had started it in the app. A managing mod never signs, never answers a consent and never reaches the identity.
- **F-INST-12** watane should install the mods of one plan together or not at all: when one of them cannot be installed, it installs none of them and names the cause. A half-installed chain of mods is what the participant decided against (F-INST-13). (inferred)
- **F-INST-13** The plan shows the whole change before the participant decides: each mod, the providers it needs, and each grant between them. The participant decides the plan as one: approving it installs every mod in it, with each grant that the participant did not withhold (F-INST-2, F-INST-16). The participant can only judge a chain of mods from the whole of it. The app may show the plan as a graph of the mods and the grants between them.
- **F-INST-14** A change to how an update that asks for no new grant arrives should come as a setting that the participant makes, for each mod or each publisher (assumed), not as a new default: installing such an update without a question (F-INST-7) suits many mods. One choice of that setting can be to install without a question only when an auditor of the participant signed the release as safe. Until the setting exists, F-INST-7 stays as it is. (V5, V6)
- **F-INST-15** When the app starts, it should check the followed channels for updates and offer each update that it does not install without a question, so that a participant who starts from a known configuration sees what is newer.
- **F-INST-16** A mod can mark a grant that it asks for as optional (inferred). When the participant withholds a grant that is not optional, the plan gives feedback that the mod can fail to work as the participant wants or as its maker intended, and names each mod in the plan that the withheld grant stops from working. Withholding an optional grant gives no such feedback.
- **F-INST-17** The plan warns of each object that a mod in it hands out or receives whose calls to its maker leave no room for a "gone" answer: when that maker is stopped or removed, a call on such an object ends the holder's instance (F-RUN-18).

### 2.4 App (serves V1, V5)

- **F-APP-1** The app starts empty. At start it opens the main mod; with no main mod, it opens the manager.
- **F-APP-2** At the first start, the app creates the identity of the participant, with no contact to a server.
- **F-APP-3** The app shows the page of each mod in its own view, with the name of the mod and its publisher.
- **F-APP-4** Each approval happens in a consent view of the app, which no mod can cover or imitate.
- **F-APP-5** The app shows, for each mod, its version, its publisher, its grants and its origin.
- **F-APP-7** The participant can make any installed mod with a page the main mod, and can unset it. When none is set, a mod that declares itself a main view becomes the main mod when the participant installs it. The manager is always one menu command away.
- **F-APP-8** The manager holds only the mods: the installed ones and how they connect, finding new ones, and their updates. The identity, the agents and the own machines are settings of the app, outside the manager.
- **F-APP-9** The manager shows, for each mod, the mods it calls, the mods it receives events from or answers, and the mods that use it. Before the participant disables or removes a mod that other mods use, the manager names them.
- **F-APP-6** The participant can save the identity to a backup file and restore it. After a restore, watane signs nothing until the participant has given the link to the own channel, or has stated that the identity never published. A full own machine may also give the newest own statement; the participant still confirms it.

### 2.5 Agents (serves V3, V5)

- **F-AGENT-1** The participant defines toolsets. An agent reaches only the calls of its toolset.
- **F-AGENT-2** An agent uses a toolset only with a token. The host gives a token only when the participant asks for one, or when the participant consents to a toolset for a client mod (an agent's handle), and the participant can end it.
- **F-AGENT-3** Each tool has a name that identifies its mod, so no mod can hide or replace a tool of another mod.
- **F-AGENT-4** **The confirmation floor.** No agent, tool or command installs a mod, approves a grant, or signs a statement without the confirmation of the participant in the app, except that a participant-authorized release workflow signs release statements on their own channel with their own identity (F-PUB-10). Every release made in the app and every other signature with the participant's identity requires app confirmation. A configuration that the participant signed after a confirmation in the app counts as that confirmation for the installs and grants it lists (F-CONF-2).
- **F-AGENT-5** With the participant's consent, a mod can run agent sessions on the participant's own Claude or ChatGPT subscription. watane holds no key of its own and runs no service for it.
- **F-AGENT-6** An agent session is private to the client that started it. The client may publish what it chooses.
- **F-AGENT-7** The participant decides, for each client mod, the folders, the plan and the toolsets its agents may use, sees them, and withdraws each one.
- **F-AGENT-8** The participant defines the profiles of agents. A client can only narrow a profile.
- **F-AGENT-9** The participant can pick a provider that checks each agent step with a judge of their choice. A check that cannot be done denies.
- **F-AGENT-10** Before an agent stores or removes a skill, the participant sees its local name and, for storage, the agent's plain-text summary in the app, and answers there.

### 2.6 Publish (serves V2, V4, V6)

- **F-PUB-1** Each participant has one channel.
- **F-PUB-2** When the participant publishes a mod, watane adds a release with the name, the version and the digest of the package. A published version never changes.
- **F-PUB-3** watane writes the channel and the packages as plain files. The maker puts them on any static web host. That host is not trusted.
- **F-PUB-4** Where the maker agrees, the package includes the source of the mod, and the mod has its own repository with that source, tagged for each release.
- **F-PUB-5** The participant can withdraw a version, with a reason.
- **F-PUB-6** The participant can follow a channel from a link. watane keeps a followed channel up to date and verifies each statement.
- **F-PUB-7** If two validly signed statements of one channel cannot both be in it (two at the same position, or two that follow the same statement), watane marks the channel as compromised and stops updates from it.
- **F-PUB-8** The maker tools push the site to a GitHub repository of the maker and each mod to its own GitHub repository, with the maker's own git login. The link reads the site from the repository's raw URL by default; GitHub Pages or any other static host also works.
- **F-PUB-9** When the participant publishes a mod whose providers on this device have no release, watane publishes those providers first, each before the mods that depend on it, and the participant confirms each release as today (F-AGENT-4). One confirmation for the whole publish is for later.
- **F-PUB-10** The participant can authorize an unattended release workflow to sign and publish a mod on their own channel with their own identity. An authorized agent or CI can dispatch it with one documented command. The workflow verifies provider releases before releasing a consumer, reports when the exact signed package is public, and resumes partial releases of the same bytes. The participant provisions and revokes workflow access. Releases made in the app and every other signature with that identity require app confirmation (F-AGENT-4, F-PUB-9, V2, V3, V4, V5).

### 2.7 Find (serves V2, V4)

- **F-FIND-1** An index lists releases of its owner and mods of other participants, and it can include other indexes. Includes count one level deep.
- **F-FIND-2** The participant chooses the indexes that watane reads, each from a link. watane has no index of its own.
- **F-FIND-3** The participant searches the chosen indexes by text, by publisher, and by the interfaces that a mod offers or uses.
- **F-FIND-4** watane shows a result only after it verified the release against the channel of its publisher. It hides a withdrawn version, and it marks a result whose withdrawals it could not check.

### 2.8 Build on (serves V2, V3)

- **F-BUILD-1** The maker tools make a new mod from the source of a published mod. Where the mod has a repository, the new mod is a fork of it. The new mod records the release it came from, and watane shows this origin.
- **F-BUILD-2** The maker tools add a dependency on an interface of a published mod, and make that interface available to the coding agent.
- **F-BUILD-3** When no mod of the named provider is available, watane shows other mods whose interface fits, and binds one only after the participant picks it.
- **F-BUILD-4** watane shows the mods that derive from a mod, as far as the chosen indexes list them.
- **F-BUILD-5** A maker can build and test against named versions of published providers and Watane. The maker tools verify those releases as the app does, can prepare them without the app and build from a verified cache offline. An explicit update changes the pins and shows what changed (F-INST-6, F-QUAL-1, V2, V3, V5).

### 2.9 Own machines (serves V1, V4)

- **F-OWN-1** watane connects to other machines only after the participant turned this on. With it off, every other function works as before.
- **F-OWN-2** The participant pairs a machine with a one-time code from the home that holds the identity. The home shows the new machine's short key, and pairs it only after the participant confirms. A code is valid for 10 minutes and for one use.
- **F-OWN-3** A paired machine holds no identity and signs no statement. Each machine is full or light, as the participant chose.
- **F-OWN-4** Own machines keep each other current directly: a new statement or package on one reaches the others that keep it, with no static host between them. A machine that was offline catches up when it comes back.
- **F-OWN-5** A light machine searches and installs through a full machine, and verifies every result itself (F-FIND-4).
- **F-OWN-6** The participant can remove a machine. The other machines stop trusting it once they learn of the removal. The participant can also set the list of machines to expire after a number of days; by default it never expires.
- **F-OWN-7** No endpoint that someone else runs is used unless the participant chose it: not a relay, not the DHT. Where the machines cannot reach each other without one, watane says so.
- **F-OWN-8** watane publishes nothing that ties the participant to a machine or an address, unless the participant turned on a function that names it, such as the DHT.

### 2.10 Get watane (serves V3, V4)

- **F-GET-1** One command that a person pastes in a terminal puts the programs `watane`, `watane-dev` and `watane-node` and the desktop app on a Mac, in the person's own folders, with no root, no account and no checkout.
- **F-GET-2** The install verifies the download against the checksums of the same release before it writes a file, and installs nothing when they differ.
- **F-GET-3** The install offers to install the Rust toolchain that the maker tools need, with a question that the person answers; it installs it only after a yes. With no terminal to ask on, it installs nothing and prints the commands. The maker tools themselves install nothing (DEV-F-13).
- **F-GET-4** The same command upgrades an installed watane. One command removes it and keeps the participant's home unless the participant types a word that deletes it.
- **F-GET-5** The install tells the person how to open the app although it is not signed by an Apple developer, and sends nothing about the person or the machine.

### 2.11 Quality (serves V4, V5)

- **F-QUAL-1** Every function works offline, except reading a channel or an index from its web host, and reaching another machine.
- **F-QUAL-2** watane runs on macOS first and on Linux second.
- **F-QUAL-3** watane never hides a failed verification. It names the cause.

### 2.12 Look (serves V1, V3)

- **F-LOOK-1** The app and every mod that the maker tools create start in the house style, in a light and a dark theme that follow the participant's system setting. A maker may change the look of their own mod. (V1, V3)
- **F-LOOK-2** In the house style, text keeps a contrast of 4.5:1 and control edges and focus rings 3:1, in both themes (WCAG 2.2 AA). No state is shown by colour alone. Controls are at least 32 px high, and each has a visible focus ring. (inferred)
- **F-LOOK-3** When the participant's system asks for reduced motion, nothing in the house style moves on its own; when it asks for reduced transparency, every surface is solid. (inferred)
- **F-LOOK-4** The house style keeps one treatment for the consent view that it does not offer to mods. The consent mark stays the proof (F-APP-4). (V5)

### 2.13 Vault and gateway (serves V5)

- **F-VAULT-1** The host keeps no secret for mods beyond the accounts that agent sessions use (F-AGENT-5), except as a vault mod's private state, which the host does not read. A vault mod keeps the participant's secrets; a mod reads one only through a call to the vault that the participant granted.
- **F-VAULT-2** A mod that needs a credential to reach a service should reach it through a gateway mod: the gateway adds the credential, and the calling mod does not read it.
- **F-VAULT-4** A mod can state a request scope for each interface that it calls. watane shows the scope, as the mod's text and set apart from the app's own, with the call grant at install and in the manager; the participant grants or withholds the two together. The provider reads, for each call, the scope that the participant approved for that caller and that provider, and nothing else; a caller with no approved scope gives none. A changed scope is a new grant (F-INST-7), and picking another provider (F-BUILD-3) asks again. A provider that the participant granted is trusted to honour the scope: watane does not check it.
- **F-VAULT-5** A mod can be granted the host's environment variables whose names start with a stated prefix, such as `WATANE_VAULT_` for a vault. A prefix is capital letters, digits and `_`, at least three characters before a final `_`. The mod never gets a variable that the host itself uses (its own `WATANE_` settings outside that prefix, and the variables of a Claude Code start). watane shows the names that match at install. A preview gets fixture variables only, never the host's environment.

### 2.14 Saved configuration (serves V1, V5)

- **F-CONF-1** The participant can save the installed published mods as a configuration: the release of each mod, the grants that the participant approved for it, and the provider that each mod is bound to. watane signs the configuration with the identity after a confirmation in the app.
- **F-CONF-2** When the participant starts a home from a configuration that the identity of that home signed, watane installs its releases with its grants and bindings without a further confirmation.
- **F-CONF-3** watane treats a configuration as consent only when its signature verifies against the identity of the home: an unsigned file is too easy to change. For a configuration that does not verify, and for each part of one that differs from what watane can install (a release it cannot fetch or verify, a grant that a release no longer asks for or a new one it asks for), watane shows a plan in the consent view (inferred).
- **F-CONF-4** A home started from a configuration should install the pinned releases, not newer ones, so that it starts from the state that the participant knew to be safe; updates then follow F-INST-7, F-INST-14 and F-INST-15. (inferred)
- **F-CONF-5** A configuration can also hold local mods, which have no release. The first build that delivers F-CONF-1 may hold published mods only; its format should leave room for local mods, which a later build adds.

## 3. Journeys

One journey for each success criterion of `VISION.md` (J1 to J5) and for each
later outcome. A journey passes as a test on the real programs.

### J1: Make a mod

Alice asks her coding agent for a reading list. The agent creates the mod
with the maker tools and writes the code. A contract test fails; the agent
reads the result, fixes the code, and the tests pass. The agent starts a
preview. Alice tries the page, asks for one change, and sees it in the
preview. The agent reads the list through a toolset of the preview.

### J2: Use mods together

Alice starts the app for the first time. It shows an empty manager. She
installs her reading list and a recommendations mod
that calls the reading list and subscribes to its events. The plan shows
both as local, with their grants, and the reading list first. Alice
approves. She adds a book in one mod, and the other mod reacts. After a
restart, the data is still there. She withdraws the call grant, and the
recommendations mod reports the missing grant. She removes a mod.

### J3: Publish and install from a link

Alice's app holds her identity, which it created with no server. Alice
publishes the reading list. The app asks, and she confirms. watane-dev
pushes the site to her GitHub repository and the source to the reading
list's own repository. She shares the link with Bob. Bob
follows the link. His plan shows Alice as the publisher, with a verified
signature. He installs the mod and uses it. When a file on the web host is
changed, Bob's watane refuses it and names the cause.

### J4: Find a mod

Ivy shares the link of her index, which lists Alice's mod. Carol adds it
as an index. She describes her need in a few words, and the search shows
the mod, verified, with Ivy's note. She installs it. Alice releases a new
version with no new grant, and Carol's watane updates it without a
question. Alice withdraws that version, and Carol's watane tells her. A
second statement at a used position marks Alice's channel as compromised.

### J5: Build on a mod

Carol's coding agent forks the repository of Alice's mod and makes a
ratings mod from it.
Carol publishes it, and its origin is visible. Dave's agent adds a
dependency on the interface of Carol's mod; his contract tests use a fake
of it. Eve installs Dave's mod, and watane installs Carol's mod first. Where
Carol's mod is not available, watane shows another mod whose interface
fits, and binds it after Eve picks it.

### J7: Get watane

Alice has a Mac and has never installed Rust. She pastes one line from the
watane release page into a terminal. It downloads the release, checks it
against the release's checksums, and puts `watane`, `watane-dev` and
`watane-node` in `~/.local/bin` and `watane.app` in `~/Applications`. It
asks whether to install the Rust toolchain for the maker tools, and she
answers yes. It tells her how to open the unsigned app if macOS asks, and, if her Mac lacks the macOS command line tools, the one command that installs them. She
opens the app, and her coding agent runs `watane-dev new reading-list`
straight after. A week later she pastes the line again and watane is
upgraded, with her home as it was. A corrupted download installs nothing.
An uninstall removes the programs and the app, and asks before it would
delete her home.

### J8: Own machines

Alice turns on her own machines in the app. She runs `watane-node` on a
home server on her network and pairs it as a full machine with a code;
the app shows the server's short key, and she confirms. A second use of
the code is refused. She publishes a release on her laptop; the server
has it within seconds, with no static host. She pairs a second laptop as
a light machine; it finds and installs Ivy's listed mod through the
server, and verifies it. The server serves a changed byte, and the
second laptop refuses it and names the server. Alice removes the second
laptop; the server stops serving it. Alice restores her identity on a new
laptop, pairs the server again, and the new laptop learns her newest
statement from it; she confirms it before she publishes. No relay and no
DHT was used.

### J9: Extend a shell

Alice installs a shell mod and two mods that add commands to it. The plan
shows, for each command mod, the grant to answer the shell. The shell
collects and shows both commands; it does not learn which mod gave which.
Alice clicks one, and the mod that gave it acts. One command mod fails
when asked; the shell still shows the other command. Alice withdraws one
mod's grant, and its command is gone at the next collect. A command
mod that also calls the shell is refused at the plan, which names the
cycle.

### J10: Manage from a shell

Alice installs Desk, a shell that declares itself a main view and asks to
manage her mods. The plan shows that grant in words. At the next start the
app opens Desk, not the manager. Desk lists her mods with their grants and
connections. From Desk, Alice turns Weather off, and it stops at once.
From Desk she asks to install Book club, which her index lists: the
consent view shows the plan and that Desk asked, and Desk cannot approve
it. Alice approves, and Desk sees Book club installed. Desk asks to remove
Notes with its data, and the consent view asks Alice. Alice withdraws
Desk's grant to manage; Desk still runs, and its next request fails. "Mods…" in the app menu opens the
manager of the app at any time.

### J11: Run agents from a mod

Alice installs Notes and the agent kernel. The plan of Notes says it uses
agents; the plan of the Claude Code provider says it starts Claude Code with
her account, unchecked. In the kernel's page she makes a profile "Tidy":
Sonnet, file tools, no shell, her own instructions, and lets Notes use it.
She asks Notes to tidy her notes folder. The app asks whether Notes may have
agents work in that folder with "Tidy" through the provider; she agrees. The
agent's text streams into Notes as it works. The agent asks to delete a file;
Notes shows the ask; Alice denies it, and the agent goes on without it.
She quits watane mid-turn and starts it again. Notes shows the session as
not running, with everything up to the last finished message. She sends
"continue", and the agent resumes where Claude left off. In the manager she
withdraws the folder consent, and Notes' next session there asks again.

## 4. Later

These come later (`VISION.md`, Later):

- audits other than an auditor's statement that a release is safe to update
  to (F-INST-14), and trust policies;
- a tool grant for each agent, a confirmation setting for each tool, and a
  record of tool calls;
- direct transfer between friends and strangers, and helper services;
- the factory, and statements between participants (V7);
- recovery of a lost identity without a backup;
- finding mods through the search of a code host, such as a GitHub topic;
- secrets for the programs that an agent runs in a Claude Code shell session
  (`gh`, `aws`): the agent could read any value in that session's
  environment, so none goes there until a story needs it;
- a host capability over the operating system's secure storage, so that a
  vault mod keeps its values encrypted (the human, 2026-12-07); it changes
  F-VAULT-1, so it is designed when picked up. Until then a vault keeps
  its values in its own state.
