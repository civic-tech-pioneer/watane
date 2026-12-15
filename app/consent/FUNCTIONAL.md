# app consent: functional specification

What the consent capability of the app does: it asks the participant, in a view no mod can cover or imitate, and words each grant.
Ids keep their `APP-F-<n>` form, unchanged by the split; requirements that span capabilities are in
[the index](../FUNCTIONAL.md). Each `Traces:` line cites ids of `spec/FUNCTIONAL.md`.

## Terms

None beyond those of the index and `spec/FUNCTIONAL.md`.

## Requirements

### Consent (serves V5, V6)

- **APP-F-12** When the host or dist asks for a confirmation, the app must show the request in the consent view. The app must answer "approve" only when the participant approves in that view. Traces: F-APP-4, F-AGENT-4, F-INST-2.
- **APP-F-13** The app must answer confirmations inside its process. No request from outside the process must answer one. Traces: F-AGENT-4.
- **APP-F-14** The consent view must stay above every mod window, on every desktop space, and take the focus when it opens. Traces: F-APP-4.
- **APP-F-15** The consent view must show the consent mark of the home. Traces: F-APP-4.
- **APP-F-16** The approve control must accept no input until 800 ms after the consent view last got the focus. The approve control must not be the default control. Traces: F-APP-4.
- **APP-F-17** The app must show one request at a time, in the order of arrival.
- **APP-F-18** If the participant closes the consent view, or the app quits, or a request has no answer for 10 minutes, then the app must answer "deny" to that request. Traces: F-AGENT-4, W19.
- **APP-F-19** For an install plan, the consent view must show each mod in the order of install, with its name, version, publisher (with "signature verified") or "local", the version it replaces if any, each grant in words with each new grant marked, and the provider mods it uses. The heading is `Install <name>` for one new mod, `Update <name> to <version>` for one replacement, or `Install <n> mods` for several. Install origins start with the mod name (else slug), version and publisher label, followed by the full release reference after ` — `. The participant must be able to withhold each grant; the app must then approve only the other grants. Traces: F-INST-1, F-INST-2, F-INST-3, F-INST-4, F-INST-7, J2.

### One plan (serves V1, V5)

- **APP-F-88** The app must show every mod, provider binding and grant in one plan and ask for one decision. Withholding a grant without an optional mark names the mods it may stop; withholding an optional grant does not. Traces: F-INST-13, F-INST-16.

### A mod as manager (serves V1, V5)

- **APP-F-70** The grant to manage must read in words in the consent view and in the details of a mod, like every other grant. Traces: F-INST-9, F-APP-5, J10.
- **APP-F-71** Each request of a managing mod must show in the consent view, which must name that mod, with its publisher or "local", as the one who asks. The app must act on it only after the participant approves. Traces: F-INST-11, F-APP-4, F-AGENT-4, J10.
- **APP-F-72** An install or an update that a managing mod asked for must show in the consent view also when it adds no grant. For a link of a channel that the app does not read yet, the app must first ask the participant whether to read it, and must contact no host for the request before the participant approves. Every request of a managing mod must offer to deny it and stop that mod's asks, which withdraws its grant to manage. Traces: F-INST-11, F-OWN-7, J10.
- **APP-F-73** A request to remove a mod must say whether its data is deleted, and name the mods that use it (APP-F-67). Traces: F-INST-5, F-INST-11, J10.
- **APP-F-74** When a managing mod disables a mod or closes its page, the app must close that mod's window, and the details of a disabled mod must say which mod turned it off, until the app restarts. Traces: F-INST-10, F-APP-9, J10.
- **APP-F-75** When the participant denies a request, closes the consent view or does not answer in 10 minutes, nothing must change, and the managing mod must learn that the request was denied. Traces: F-INST-11, W19.

## Offer

Puts a request of another capability in the consent view (an install plan, a signature, a pick, a join, a relay or DHT, a managing mod's request, an agent consent) and gives back the participant's answer; gives the words of each grant.

## Scenarios

Each scenario is a test (TECHNICAL 11 names the test).

**APP-S-2b Withhold a grant** (APP-F-19). Given the plan of APP-S-2, when the
participant unchecks the storage grant of `reading-list` and approves, then
the details of `reading-list` show that grant as not granted.

**APP-S-3 Deny** (APP-F-12, APP-F-18). Given an open install request, when the
participant closes the consent view, then the request gets "deny" and
`<home>/mods/` is unchanged.

**APP-S-4 Approve delay** (APP-F-16). Given a consent view that got the focus at
time t, when approve is clicked at t + 100 ms, then no answer goes out; when
it is clicked at t + 900 ms, then "approve" goes out.

**APP-S-5 Stays above** (APP-F-14). Given an open mod window, when a request
arrives, then the consent window is always-on-top, visible on all spaces and
focused, and the mod window is not always-on-top.

**APP-S-70 One plan** (APP-F-88). Given a mod with two providers and a required grant withheld, the consent view names every provider and the affected mods in one request. Withholding an optional grant shows no failure warning.
