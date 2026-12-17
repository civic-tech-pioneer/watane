# host catalog: functional specification

What the catalog capability of `host` does: the homes, the catalog of installed mods, their plans, installs, grants, binds and releases, and the requests of a manager. It offers the installed mods, their links, grants and binds, read by the runtime at each call; a plan and its install for the edge and the app.
Ids keep their `HOST-F-<n>` form, unchanged by the split; requirements that span capabilities are in
[the index](../FUNCTIONAL.md). Fixtures are in TECHNICAL 13.1.

## 1. Terms

| Term | Meaning here |
|---|---|
| manager (a mod) | A mod with the grant to manage mods: one of the project's managers, played by a mod. |
| request | An addition that a manager asks for: the app decides it, and the host acts only on the answer. |

## 2. Requirements

### 2.1 Homes (serves V1, V3)

- **HOST-F-1** The host must run each home in the mode that was fixed when the home was created: participant home or preview. Traces: F-MAKE-4, F-RUN-2.
- **HOST-F-2** If a program opens a home in a mode other than its own, then the host must refuse to open it. Traces: F-MAKE-4.
- **HOST-F-3** If a home is held by a running host, then a second host must refuse to open it. Traces: F-RUN-8.

### 2.2 Plan and install (serves V1, V5)

- **HOST-F-5** When a mod is installed in a preview, the host must grant it exactly the grants that it declares, without a question. Traces: F-MAKE-4.
- **HOST-F-21** If a mod has no part, has more than one page or logic part, or its component imports anything outside its world, then the host must refuse to install it. Traces: F-RUN-1, F-RUN-2.
- **HOST-F-22** When a caller asks for a plan, the host must list each mod with its publisher or "local", its grants, its providers and whether it is new or an update, and name each provider that is neither installed nor supplied. Traces: F-INST-1, J2.
- **HOST-F-23** The host must install the providers of a mod before the mod. Traces: F-INST-4.
- **HOST-F-24** If the call links of a plan would form a cycle, then the host must refuse the plan and name the cycle. A collect link counts as a link from the collector to the subscriber. Traces: F-RUN-5, F-RUN-9.
- **HOST-F-25** In a participant home, the host must install a plan that adds a mod or a grant only after the app confirms it, and only with the grants that the participant approved. Traces: F-INST-2, F-AGENT-4.
- **HOST-F-26** If a participant home has no app, then the host must refuse each install that needs a confirmation. Traces: F-AGENT-4.
- **HOST-F-27** When an update of an installed mod asks for no new grant, the host must install it without a question, and keep its local name, its state and its granted grants. Traces: F-INST-7, J1.
- **HOST-F-28** The host must install a mod from a built folder without a signature, and mark it as local. Traces: F-INST-3.
- **HOST-F-29** The host must give each installed mod a local name that is unique in that home and follows the grammar of `TECHNICAL.md` 3.2. Traces: F-AGENT-3.
- **HOST-F-30** The host must link an import or a subscription only to an installed mod of the WIT package and the publisher that `deps.json` pins, at a compatible version. Traces: F-RUN-5, F-RUN-6.
- **HOST-F-76** The host must check that the app-supplied plan covers a mod and all its providers before consent, and reject a conflict or missing source with its cause. Traces: F-INST-12, F-INST-13.
- **HOST-F-77** A failed install must leave none of that plan installed; a crash must recover the old or the complete new catalog. Traces: F-INST-12.
- **HOST-F-78** Only a participant-started new-home import of an exact verified configuration may reuse consent. Every import into a continuing home asks for normal whole-plan consent, even for an older or exact file. Traces: F-CONF-2, F-CONF-3, F-CONF-4.

### 2.3 Releases of other participants (serves V6)

- **HOST-F-40** Before a plan with a package of another participant, the host must check the signature of its release, that the release names the hash of this package, and that slug and version agree. If a check fails, then the host must refuse and name the check. Traces: F-INST-6, F-QUAL-3, J3.
- **HOST-F-41** The host must mark a mod of another participant with its publisher, and the mod of each release only once per identity. Traces: F-INST-1, F-APP-5.
- **HOST-F-42** The host must keep the release of each installed mod, so that `dist` and the app can compare it with updates and withdrawals. Traces: F-INST-7, F-INST-8.

### 2.4 Installed mods (serves V1, V5)

- **HOST-F-35** The participant must be able to enable, disable and remove each mod, and withdraw and give back each grant that the mod declares. A removal deletes the state only when the participant asks. Traces: F-INST-5.
- **HOST-F-36** When a grant is withdrawn, the host must fail the next call that needs it with "not granted". Traces: F-INST-5, J2.
- **HOST-F-37** The host must keep the installed mods, their grants, their links and their state across a restart. Traces: J2.
- **HOST-F-39** The host must give, for each installed mod, its version, publisher, grants, links, origin release and enabled state. Traces: F-APP-5, F-BUILD-1.

### 2.5 Binds (serves V2)

- **HOST-F-43** A link must name its provider by local name, so that a provider that the participant picks can be bound. Traces: F-BUILD-3.
- **HOST-F-44** When the app plans with a bind, the host must link that consumer to the picked mod in place of the provider that `deps.json` names, only if the picked mod has the same slug and offers every interface that the consumer needs, must ask the participant for every new bind, and must keep the bind across updates of the consumer until the picked mod is removed, which deletes the bind. Traces: F-BUILD-3, J5.
- **HOST-F-45** In a preview, the host must link a provider by slug and interface, whatever its publisher. Traces: F-BUILD-2, W27.

### 2.6 Own manager (serves V1, V5)

- **HOST-F-49** When a manager asks, the host must give it every installed mod with its version, publisher, origin, enabled state, grants, links and binds. If a mod without the grant to manage uses a function of management, then the host must fail that call with "not granted". Traces: F-INST-9, J10.
- **HOST-F-50** A manager must be able to disable a mod, withdraw a grant of a mod, and close the page of a mod, without a question. Traces: F-INST-10, J10.
- **HOST-F-51** When a manager asks for an install, an update, an enable, a grant or a removal, the host must pass the request to the app, give the manager an id to follow it by, and act only after the app's answer. A manager must have at most one open request. Traces: F-INST-11, F-AGENT-4, J10.
- **HOST-F-52** The host must ask the app before each install or update that a manager asked for, also one that adds no grant. Traces: F-INST-11, F-AGENT-4.
- **HOST-F-53** When a manager loses the grant to manage, the host must end its open requests as denied and fail its later functions of management. Traces: F-INST-5, F-INST-9, J10.
- **HOST-F-54** If a call of a manager fails, then the host must disable, withdraw and ask nothing for it. Traces: F-RUN-8.
- **HOST-F-55** In a preview, or in a home with no app, the host must refuse each request of a manager at once. The reductions still work. Traces: F-AGENT-4, F-MAKE-4.
- **HOST-F-56** In a contract test, the host must fake the functions of management and record each reduction and request of the mod under test, in order. Traces: F-MAKE-3.

## 3. Scenarios

The mod `manager` (TECHNICAL 13.1) passes each function of management
through its `api`. Unless a scenario says otherwise, it holds the grant to
manage, beside `counter`, `shelf` and `recs` in a participant home whose
app is a fake that records what it is asked.

- **HOST-S-2 Mode is fixed** (HOST-F-2). Given D is a preview home. When
  `watane --home D` starts, then it prints an error line with code
  `mode_mismatch` and exits with status 1.
- **HOST-S-3 One host per home** (HOST-F-3). Given a host runs on D. When a second
  host opens D, then it fails with code `busy`.
- **HOST-S-17 Refused package** (HOST-F-21). When a folder with neither
  `logic.wasm` nor `ui/index.html` is planned, then the plan fails with
  code `invalid_mod`.
- **HOST-S-18 Plan order** (HOST-F-22, 23, 28). Given an empty participant home.
  When `recs` and `shelf` are planned together, then the plan lists `shelf`
  first, both with publisher `null` (local), and `recs` with providers
  `["shelf"]`.
- **HOST-S-19 Missing provider** (HOST-F-22). When `recs` alone is planned, then
  `missing` names the local provider `shelf` at version 0.1.0, and an install fails with
  code `missing_providers`.
- **HOST-S-20 Cycle** (HOST-F-24). When two mods that import each other are
  planned, then the plan fails with code `cycle` and the message names
  both.
- **HOST-S-21 Confirmation** (HOST-F-25). Given a home with an app that denies.
  When `counter` is installed, then the app was asked once, the result is
  code `refused`, and the active catalog has no `counter`.
  With an app that approves
  with the storage grant withheld, `counter` is installed without it.
- **HOST-S-22 No app** (HOST-F-26). Given a home host with no app. When
  `POST /api/install` asks for `counter`, then the answer is 403 with code
  `refused`.
- **HOST-S-23 Quiet update** (HOST-F-27). Given `counter` installed and counted
  to 2. When a changed build with the same grants is installed, then the
  app is not asked, and `api.get` returns 2.
- **HOST-S-28 Restart** (HOST-F-37). Given HOST-S-24. When the host is closed and
  opened again, then `recs`'s `api.suggest` still returns `"Dune"`.
- **HOST-S-29 Remove** (HOST-F-35). When `counter` is removed with
  `delete_data = false` and installed again, then `api.get` returns the
  old count. When it is removed with `delete_data = true` and installed
  again, then `api.get` returns 0.
- **HOST-S-31 Signed release** (HOST-F-40, 41). Given a package of `counter` and
  a release signed by key K that names its hash. When it is planned, then
  the entry has publisher K, identity `K/counter` and release
  `K/counter@0.1.0`.
- **HOST-S-32 Changed byte** (HOST-F-40). When one byte of a file in that package
  changes, then the plan fails with code `verify` and check
  `package_hash`. When one byte of the release changes, then
  `Entry::decode` refuses it, so it cannot reach the host. When a release
  signed by K names the hash of this package but another summary, then the
  check is `mismatch` and the message names `summary`.
- **HOST-S-33 Bind a picked provider** (HOST-F-44). Given `recs` released by K2,
  whose `deps.json` pins `shelf` to K1, and `shelf` released by K3 (same
  WIT). When `plan` gets both, then `missing` names `K1/shelf`. When
  `plan_with` gets them with the bind `{consumer: "K2/recs", provider:
  "K1/shelf", to: "K3/shelf"}`, then nothing is missing, the `recs` entry
  lists that bind, and after install `recs`'s `api.who-of-shelf` returns
  `mod:recs` through K3's `shelf`. After a restart the bind and the link are
  still there. A plan of the installed `recs` with a new bind and no other
  change needs confirmation. After `remove` of K3's `shelf`, `recs` has no
  bind; installing K3's `shelf` again does not bind it.
- **HOST-S-34 A bind that does not fit** (HOST-F-44). Given the same, with K3's
  `shelf` lacking the interface that `recs` calls. When `plan_with` gets the
  bind, then `missing` still names `K1/shelf`. A bind with `to` of another
  slug is `bad_request`.
- **HOST-S-35 Preview by slug** (HOST-F-45). Given a preview and the folders of
  `shelf` (local) and `recs` whose `deps.json` pins `shelf` to K1. When
  both are installed, then `recs` links to `shelf`. In a participant home
  the same plan names `K1/shelf` as missing.
- **HOST-S-38 Collect cycle** (HOST-F-24). When `menu` and `item-back`, which
  answers `menu`'s collect and calls `menu`'s `api`, are planned, then the
  plan fails with code `cycle` and the message names both.
- **HOST-S-40 Read** (HOST-F-49). When `manager`'s `api.mods` runs, then it
  returns four entries in the order `counter`, `manager`, `recs`, `shelf`;
  `recs` has the call link to `shelf` and its grants with `granted` true.
  Given `manager` installed with the grant to manage withheld, `api.mods`
  fails with `not_granted`.
- **HOST-S-41 Reduce** (HOST-F-50). When `api.disable("counter")` runs, then the
  app was told `Disable(counter)` before, and `counter`'s `api.get` fails
  with `disabled`. When `api.withdraw` runs for `recs`'s call grant, then
  `recs`'s `api.suggest` fails with `not_granted`. `api.close-page("shelf")`
  tells the app `ClosePage(shelf)` and changes no catalog. `api.disable("nope")`
  returns the failure `no_mod`. `api.open-page("shelf")` tells the app `OpenPage(shelf)` after the call succeeds, without changing the catalog.
- **HOST-S-42 Ask** (HOST-F-51). Given `recs`'s call grant withdrawn, when
  `api.request-grant` runs for it, then it returns an id of 32 hex
  characters, the app got `Ask::Grant` with `by` = `manager`, and
  `api.request(id)` is `pending`; after the app answers `Approved`, it is
  `approved`, and the grant is still withdrawn, because the app acts, not
  the host. `api.request-enable("counter")` for an enabled `counter` is the
  failure `bad_request`.
- **HOST-S-43 Always asked** (HOST-F-52). An update of `counter` (a copy with
  one byte of `ui/app.js` changed, so no new grant), installed with `Requester::Mod(manager)`, calls the app's
  `install` once, with that requester; installed with `Requester::App`, it
  calls none. With `manager`'s grant withdrawn, the install with
  `Requester::Mod(manager)` is `refused`.
- **HOST-S-44 One at a time** (HOST-F-51). While a request is pending, a second
  `request-*` returns the failure `request_open` naming the first id; after
  the app answers, a new request succeeds.
- **HOST-S-45 Grant gone** (HOST-F-53). Given a pending request, when the
  participant withdraws `manager`'s grant to manage, then the request is
  `denied`, the app's future was dropped, and `api.mods` fails with
  `not_granted`.
- **HOST-S-46 A failed call** (HOST-F-54). `api.disable-then-fail("counter")`
  fails with `trap`; `counter` is still enabled and the app was told
  nothing. `api.disable-then-read("counter")` returns `true`, and after
  it `counter` is disabled.
- **HOST-S-47 No app, harness** (HOST-F-55, 56). In a preview with `manager` and
  `counter`, `api.request-enable("counter")` returns the failure `refused`
  and `api.disable("counter")` disables it. In a harness of `manager`,
  `api.disable("x")` returns ok and records `disable {"local":"x"}`, and
  `api.mods` returns `[]`; with the fake `{"watane:host/manage": {"mods":
  [...]}}` it returns that list. A served `manager`'s `/events` gets
  `{"type":"catalog"}` after the app disables `counter`.
- **HOST-S-70 Whole graph** (HOST-F-76). Given a diamond of providers, when the app supplies every source, host returns one plan with each provider once; conflicting binds are refused with the consumer named.
- **HOST-S-71 One commit** (HOST-F-77). Given a late stage failure, no node of the plan is installed. A crash before or after `catalog.current` switches reopens the old or the complete new plan, and a changed catalog revision makes an approved plan `stale_plan`.
- **HOST-S-72 No replay** (HOST-F-78). Given a saved configuration followed by a withdrawn grant, importing into the continuing home asks for normal consent. Removing every mod and importing still asks. A `Requester::Mod` install matching the file asks. A fresh home at initial catalog revision may import exact pins and their withheld grants with the one-shot app answer.
