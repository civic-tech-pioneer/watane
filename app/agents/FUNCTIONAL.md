# app agents: functional specification

What the agents capability of the app does: it keeps the participant's agent accounts and hands them to the host in process only.
Ids keep their `APP-F-<n>` form, unchanged by the split; requirements that span capabilities are in
[the index](../FUNCTIONAL.md). Each `Traces:` line cites ids of `spec/FUNCTIONAL.md`.

## Terms

None beyond those of the index and `spec/FUNCTIONAL.md`.

## Requirements

### Agent layer (serves V1, V5)

- **APP-F-80** The participant must be able to sign in with their ChatGPT account in Settings. The app must open the participant's browser at OpenAI, accept the answer only on a loopback address that it listens on for that one attempt, and keep the result on this device. Settings must say `Signed in with ChatGPT` with the plan when the sign-in carried one, or `Not signed in`; a refused or failed attempt shows its cause, never beside the waiting line, and the browser page then says the sign-in did not finish; a refusal of the kept sign-in by OpenAI reads `Signed out: OpenAI no longer accepts this sign-in. Sign in again.` also after a restart. Traces: F-AGENT-5, J11.
- **APP-F-81** The participant must be able to sign out in Settings. After that no mod must be able to use the account, and the sessions that use it must end. A sign-in that cannot be renewed must show as signed out, with the cause. Traces: F-AGENT-5, F-AGENT-7.
- **APP-F-82** When a mod first asks to start agents in a folder, to use the participant's ChatGPT plan, or to let agents call a toolset, the consent view must ask, naming the mod that began the call, in the words `Let <mod> have agents work in <folder> (<profile>, through <provider>)?` (`<profile>` is the profile of the launch and `<provider>` the mod whose request waits; with no profile the words are `Let <mod> have agents work in <folder> (through <provider>)?`), `Let <mod> use your ChatGPT plan?` and `Let <mod>'s agents call: <functions>?`. The consent view must never make the mod wait for the answer inside a call: the start returns at once, tells the mod once that a consent is pending, and for a mod on `watane:host@0.2.0`, finishes when the participant answers; a denial must change nothing and must be asked again next time. Traces: F-AGENT-7, F-APP-4, J11.
- **APP-F-83** The details of a mod must list the consents it holds, each in the words of its question, and the participant must be able to withdraw each one. A withdrawal must end what depends on it. Traces: F-AGENT-7, F-INST-5, J11.
- **APP-F-84** The grants to start Claude Code must read in words in the consent view and in the details of a mod, `Can start Claude Code with your Claude account, to read and change files in folders you choose. Not checked by watane.` and `Can start Claude Code with your stored Claude login and let it run programs in the workspace folders, inside Claude's sandbox. Shell reads stay in those folders, needed system files and Claude's own folders in ~/.claude. Programs and WebFetch reach only domains you allow, and WebFetch also asks claude.ai whether a domain is safe; those domains may lead to local network addresses. WebSearch runs on Anthropic's servers. Not checked by watane.` The plan of every mod whose calls reach either grant must say `Uses Claude Code through <provider>.` Traces: F-AGENT-5, F-INST-1, J11.
- **APP-F-85** The participant must be able to choose the `claude` program in Settings. The app must refuse a program older than the minimum version, with the version found and the version needed, and keep none until a good one is chosen. Traces: F-AGENT-5.
- **APP-F-86** On the page that the manager shows for a checked provider, the participant must be able to enter a key and the origin of the provider's judge, see that a key is kept and for which origin (never the key), and remove it. The origin must show next to the key before it is saved and must never be filled in from the provider. A kept key remains visible by its origin and removable after the participant withdraws a grant needed to use it. Removing the key, or removing the provider, must delete it. Traces: F-AGENT-9.
- **APP-F-87** No mod must be able to read a sign-in, a key or the `claude` path: they stay in the app and reach the host in process only. Traces: F-AGENT-5, F-AGENT-9, F-RUN-4.
- **APP-F-94** The consent view must name a skill when an agent asks to store or remove it, show its local name, and show the agent's complete summary as untrusted plain text for storage. Traces: F-AGENT-10.

## Offer

Hands the host the ChatGPT sign-in, the judge keys and the `claude` program in process, and gives the words of the agent consents. Before an agent stores or removes a skill, the app names the skill and shows the agent's plain-text summary when storing it (F-AGENT-10).

## Scenarios

Each scenario is a test (TECHNICAL 11 names the test).

**APP-S-54 Sign in with ChatGPT** (APP-F-80). Given the app with a
stand-in for OpenAI's sign-in, when the participant chooses `Sign in with
ChatGPT` in Settings, then the browser stand-in is opened at the stand-in
issuer, the participant's answer arrives on the loopback address, and
Settings reads `Signed in with ChatGPT` with the plan.

**APP-S-57 Sign out** (APP-F-81). Given APP-S-54, when the participant chooses `Sign
out`, Settings reads `Not signed in` and `<home>/app/accounts/openai.json`
holds no token (it keeps this install's ChatGPT client, TECHNICAL 19.1).

**APP-S-58 A consent for an agent** (APP-F-82). Given a mod that asks to start
agents in a new folder, when it asks, the consent view reads `Let <mod>
have agents work in <folder> (<profile>, through <provider>)?` and the
mod's call has already returned (under `watane:host@0.2.0` the start has
returned at once with `consent-pending` told once, and finishes when the
participant answers); when
the participant denies, nothing is kept and the next ask shows the view again.

**APP-S-60 Consents in the details** (APP-F-83, APP-F-84). Given APP-S-58 approved,
when the participant opens the details of the mod, then the consent shows
in the words of its question, and so does the grant to start Claude Code
in its short words; when they withdraw the consent, it is gone from the
details and the mod's next ask shows the consent view again.

**APP-S-61 Choose `claude`** (APP-F-85). Given a stand-in `claude` that reports
a version below the minimum, when the participant chooses it in Settings,
then Settings says `Claude Code <found> is too old; watane needs <need>
or later.` and keeps no program; a stand-in at the minimum is kept and
shown by its path.

**APP-S-63 The judge key** (APP-F-86). Given a checked provider
installed, when the participant opens its details, enters a key and the
origin `https://judge.example` (a lone trailing `/` is accepted and shown without it; any other path, a query or a fragment is refused), then the origin shows next to the key
before saving; after saving, the page says `A key is kept for
https://judge.example` and never shows the key; a fresh start of the app
shows the same. After the participant withdraws Claude Code, the page
still shows the kept origin and `Remove key`. The participant can remove the
key, which removes the section while the grant is withdrawn.

**APP-S-66 Remove the provider** (APP-F-86). Given APP-S-63 with a key kept, when the
participant removes the provider, its key file is gone, and a reinstall of the
same mod shows no key kept.
