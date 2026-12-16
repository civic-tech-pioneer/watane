# pkg: functional specification

What `pkg` does, free of implementation. `TECHNICAL.md` says how. Ids in
`Traces:` refer to `spec/FUNCTIONAL.md`. "pkg" below is the subsystem.

Two versions of the host interface run side by side, `watane:host@0.1.0` and `@0.2.0`. A
requirement states the rule for both unless it names one; both are current.

## Requirements

### Read a mod folder (serves V1, V3, V5)

- **PKG-F-1** When a caller gives a mod folder, pkg must give the slug, the version, the name, the summary, the parts (page, logic part), the interfaces that the mod offers, the events that it sends, the interfaces that it uses, its providers and its grants.
  Traces: F-MAKE-2, F-RUN-1, F-INST-1, J1.
- **PKG-F-2** If a mod folder breaks a rule, then pkg must refuse it and name each broken rule with a stable rule code, the file and a message that says what to change.
  Traces: F-MAKE-2, F-MAKE-5, F-QUAL-3, J1.
- **PKG-F-3** pkg must accept a mod only if it has at least one part, at most one page and at most one logic part.
  Traces: F-RUN-1.
- **PKG-F-4** pkg must take the identity of the mod (slug and version) from its WIT world, so that no other file repeats it.
  Traces: F-MAKE-1, F-PUB-2.
- **PKG-F-27** pkg must read whether a mod with a page proposes itself as the main mod, and refuse the proposal from a mod with no page.
  Traces: F-APP-7, J10.

### Grants (serves V5)

- **PKG-F-5** pkg must derive the grants of a mod only from its WIT world, its provider list, its list of named network hosts and its separate any-host declaration. There is no other list of grants.
  Traces: F-RUN-2, F-RUN-7, F-INST-1, F-INST-2.
- **PKG-F-6** pkg must give each grant one of the kinds of F-RUN-7: private storage, network access to one named host or, separately, any HTTPS host, a call to a named interface of a named provider, a subscription to the events and collects of a named interface of a named provider, and the management of mods.
  Traces: F-RUN-7, F-APP-5.
- **PKG-F-7** pkg must name the provider of each call and subscription with its slug and its publisher, or as local. A WIT package name alone never names a provider.
  Traces: F-RUN-5, F-RUN-6, F-INST-1.
- **PKG-F-8** If a world imports or exports an interface that watane does not offer, then pkg must refuse the mod and name the interface.
  Traces: F-RUN-2, F-QUAL-3.
- **PKG-F-19** pkg must give each grant a stable text and data form, so that the host can record it and the app can show it.
  Traces: F-INST-1, F-INST-5, F-APP-5.
- **PKG-F-24** pkg must tell whether two grants give the same authority, apart from the version of the interface.
  Traces: F-INST-7, J4.
- **PKG-F-28** pkg must give a mod whose world imports the management interface of the host the grant to manage mods, and carry that grant in the release body like any other.
  Traces: F-RUN-7, F-INST-9, J10.
- **PKG-F-29** pkg must give a mod whose world imports an agent-layer interface of the host its own grant, or none, as the table of `TECHNICAL.md` 4.5 says: importing the unchecked Claude Code start gives the grant to start Claude Code, importing the one with shell and web gives the grant to start Claude Code with shell and web, and the other agent-layer interfaces give none. pkg must allow a mod to export the host-only interface for timers (and, for a 0.1.0 mod, the two for streams) and no other host interface, must give a mod that imports `wasi:http@0.3` or the accounts interface the network grant for each host of `mod.toml`, none for the sessions and toolsets that the host owns, and must carry the two Claude Code grants in the release body like any other grant.
  Traces: F-RUN-7, F-INST-1, F-INST-9, F-AGENT-5, F-AGENT-7.
- **PKG-F-30** pkg must read a maker's optional mark only for a grant the mod requests, preserve it in a published release and verify that the release and package agree. A release without marks means all grants are required for consent wording.
  Traces: F-INST-16.

### Built logic part and host interface versions (serves V5)

- **PKG-F-9** When a logic part is built, pkg must check that it imports only the interfaces of its world and the base WASI interfaces, and that it exports exactly the exports of its world.
  Traces: F-RUN-2, F-RUN-5, F-MAKE-2.
- **PKG-F-26** pkg must tell each function of an interface that a mod imports from its own package as an event or a collect, and refuse any other result, naming the function. A legacy sync world uses no result for an event and a `list` result for a collect. An async-model world uses `result<_, watane:host/refusal@0.2.0.code>` for an event and `result<list<T>, watane:host/refusal@0.2.0.code>` for a collect. In a 0.2.0 world an outlet function and its matching subscription function may be async. Pkg must refuse an outlet or subscription function whose types carry a future, stream or resource, naming the function.
  Traces: F-RUN-6, F-RUN-9, J9.
- **PKG-F-31** pkg accepts the host interfaces of `watane:host@0.1.0` and `@0.2.0`, and refuses a mod that names another version, saying which version to build against. The `reader-stream@0.2.0` import is admitted with no grant; its other versions are refused. pkg refuses a logic part whose exports come from more than one instance. It refuses a linked or page-callable future other than `future<list<u8>>`, or a stream other than `stream<u8>` or `stream<list<u8>>`, naming the function, a nested-call result with a future or stream inside a wrapper, and a nested-call parameter with a future or stream at any depth. pkg also refuses a `toolset` in a function that crosses a link or that a page may call, and a host resource in the result of a page-callable function, naming the function. pkg reads an import of `watane:workflow@0.1.0` as a call to the one provider in `deps.json` that exports it, and an export of it as an offered interface.
  Traces: F-RUN-2, F-RUN-3, F-MAKE-2.
- **PKG-F-32** pkg must admit mod-defined resources in linked parameters and results, including records, variants, lists, options and results. It must list imported and exported object methods that cannot return payload-free `gone`, in sorted `<interface>.<resource>.<method>` form, so the install plan can warn before a holder may trap.
  Traces: F-RUN-17, F-INST-17.

### Package (serves V2, V4)

- **PKG-F-10** pkg must pack a built mod folder into one package. Equal content must give equal bytes on every device.
  Traces: F-PUB-2, F-MAKE-4.
- **PKG-F-11** pkg must give the package id, which is the BLAKE3 hash of the package bytes.
  Traces: F-PUB-2, F-INST-6.
- **PKG-F-12** pkg must put into a package only the files of the mod, and the source only when the caller asks for it. It must never include hidden files, build output, or a file reached through a link.
  Traces: F-PUB-4, F-RUN-8, V5.
- **PKG-F-13** If a package breaks a format rule or a limit, then pkg must refuse it before it writes a file, and name the rule.
  Traces: F-RUN-2, F-INST-6, F-QUAL-3.
- **PKG-F-14** When pkg unpacks a package, it must write only inside a new folder, and give the checked mod or no folder at all.
  Traces: F-RUN-2, F-INST-2, V5.

### Shared text forms (serves V2)

- **PKG-F-15** pkg must define one text form for a slug, a version, an interface name, a network host, a publisher key, a package id and a release reference, and every subsystem must use these forms.
  Traces: F-INST-1, F-APP-3, F-APP-5, F-MAKE-5.

### Providers and the version rule (serves V1, V2)

- **PKG-F-16** For each provider of a mod, pkg must give the slug, the publisher or local, and the lowest version that the mod accepts.
  Traces: F-INST-1, F-INST-4, J2.
- **PKG-F-17** pkg must give one version rule: when an offered version satisfies a wanted version.
  Traces: F-INST-4, F-RUN-5, J2.
- **PKG-F-18** When a maker adds a provider to a mod folder, pkg must copy the interface of the provider into the folder and record the provider with its publisher or as local.
  Traces: F-MAKE-3, F-BUILD-2, J2.

### Release body (serves V2, V4)

- **PKG-F-20** When a caller gives a mod and its package, pkg must make the release body: slug, version, name, summary, package id, package size, whether the source is included, the offered interfaces, the events, the grants and the origin.
  Traces: F-PUB-2, F-PUB-4.
- **PKG-F-21** If a mod depends on a local provider, then pkg must refuse to make its release body and name the provider.
  Traces: F-PUB-2, F-INST-6.
- **PKG-F-22** pkg must encode a release body in one canonical form, and refuse to decode any other form.
  Traces: F-INST-6, F-PUB-7.
- **PKG-F-23** When a caller gives a release body, a package and the mod of that package, pkg must confirm that they agree, or name the first field that differs.
  Traces: F-INST-6, F-QUAL-3, J3.
- **PKG-F-25** pkg must read and keep the origin of a derived mod, and carry it in the release body.
  Traces: F-BUILD-1, F-BUILD-4, J5.

## Later

- When watane drops `watane:host@0.1.0`, pkg refuses a mod that names it and says to build
  against `watane:host@0.2.0` (scenario PKG-S-39).

## Scenarios

Each scenario is one test. The expected values come from this file or from
`TECHNICAL.md`, never from the code under test.

| # | Given | When | Then | Checks |
|---|---|---|---|---|
| PKG-S-1 | the folder `reading-list` of `TECHNICAL.md` section 9 | it is read | slug `reading-list`, version `0.1.0`, a page and a logic part, offers `mods:reading-list/books@0.1.0`, events `mods:reading-list/events@0.1.0`, grants exactly `[storage]` | PKG-F-1, PKG-F-5 |
| PKG-S-2 | the folder `recommendations` of section 9, with a local provider | it is read | grants exactly `[storage, call mods:reading-list/books@0.1.0 from local/reading-list, subscribe mods:reading-list/events@0.1.0 from local/reading-list]`; one requirement: `local/reading-list` at `0.1.0` | PKG-F-5, PKG-F-7, PKG-F-16 |
| PKG-S-3 | a world that imports `watane:host/https-stream@0.1.0` and `mod.toml` with hosts `a.example` and `b.example` | it is read | grants include `http a.example` and `http b.example` | PKG-F-6 |
| PKG-S-4 | the same `https-stream` world with no `[http]` hosts | it is read | refused with rule `http`, file `mod.toml` | PKG-F-2 |
| PKG-S-3b | a world that imports `wasi:http/outgoing-handler@0.2.0` | it is read | refused with rule `import` before instantiate | PKG-F-6 |
| PKG-S-5 | a world that imports `wasi:keyvalue/store@0.2.0` | it is read | refused with rule `import`, and the message names `wasi:keyvalue/store@0.2.0` | PKG-F-8 |
| PKG-S-6 | a world that imports `mods:tags/api@0.1.0` and `deps.json` without `mods:tags` | it is read | refused with rule `provider`, file `deps.json` | PKG-F-7 |
| PKG-S-7 | a folder with no `ui/index.html` and a world with no export | it is read | refused with rule `parts` | PKG-F-3 |
| PKG-S-8 | `mod.toml` with a field `slug` | it is read | refused with rule `mod-toml`; the message says that the slug comes from the package line of `wit/world.wit` | PKG-F-2, PKG-F-4 |
| PKG-S-9 | a component made from a world with one more import than `wit/world.wit` | the component is checked | refused with rule `component`, naming the extra import | PKG-F-9 |
| PKG-S-10 | a component that also imports `wasi:cli/environment@0.2.3` | the component is checked | accepted | PKG-F-9 |
| PKG-S-11 | the folder `hello` of `TECHNICAL.md` section 6.5 | it is packed without source | the bytes equal the hex of section 6.5 and the id is `0866e9df433265eaf0d959c589d82f1c2020d5b07faf7a530b012ec9f62ff87b` | PKG-F-10, PKG-F-11 |
| PKG-S-12 | two copies of one folder, made in a different order, with different times and modes | both are packed | the bytes are equal | PKG-F-10 |
| PKG-S-13 | a folder with `.git/`, `logic/target/`, `.DS_Store`, `notes.md` and `logic/src/lib.rs` | it is packed without source, then with source | without: none of these; with: only `logic/src/lib.rs` is added | PKG-F-12 |
| PKG-S-14 | a file `ui/key` that is a link to a file outside the folder | it is packed | refused; the error names `ui/key` | PKG-F-12 |
| PKG-S-15 | a package with a path `ui/../../x`, `/x`, `ui//x`, `ui/.x`, or both `ui/A.js` and `ui/a.js` | it is decoded | refused with the path named, and nothing is written | PKG-F-13 |
| PKG-S-16 | a package of 64 MiB plus one byte, or a record whose size passes the end of the input | it is decoded | refused with no allocation larger than the input | PKG-F-13 |
| PKG-S-17 | a valid package and a folder path that exists | it is unpacked | refused; the existing folder is unchanged | PKG-F-14 |
| PKG-S-18 | a valid package whose `mod.toml` breaks a rule | it is unpacked | refused with rule `mod-toml`; the target folder does not exist afterwards | PKG-F-14 |
| PKG-S-19 | versions | `compatible` is asked | the table of `TECHNICAL.md` section 5.2 holds | PKG-F-17 |
| PKG-S-20 | the folders `reading-list` and an empty consumer | the provider is added as local | `wit/deps/reading-list/` holds the provider's top-level `.wit` files, `wit/deps/watane-host/` is copied, and `deps.json` is exactly `{\n  "mods:reading-list": null\n}\n` | PKG-F-18 |
| PKG-S-21 | the mod and package `hello` | the release body is made and encoded | the bytes equal the hex of `TECHNICAL.md` section 7.3 | PKG-F-20, PKG-F-22 |
| PKG-S-22 | the mod `recommendations` with a local provider | the release body is made | refused, naming `reading-list` | PKG-F-21 |
| PKG-S-23 | the release hex of section 7.3 with one change: a non-shortest integer, an indefinite array, an extra item, or trailing bytes | it is decoded | refused | PKG-F-22 |
| PKG-S-24 | a release body whose `summary` differs from the package's `mod.toml` | it is checked against the package | refused with field `summary` | PKG-F-23 |
| PKG-S-25 | the publisher key of 32 bytes `0x01` | it is written as text | `yryonyebyryonyebyryonyebyryonyebyryonyebyryonyebyryo` | PKG-F-15 |
| PKG-S-26 | a world that imports its own interface `menu` with `ask: func() -> list<string>` and `clicked: func(id: string)` | it is read | events `[mods:<slug>/menu@<version>]`, collects the same; grants unchanged | PKG-F-26 |
| PKG-S-27 | the same world with `ask: func() -> string` | it is read | refused with rule `import`, naming `menu.ask` | PKG-F-26 |
| PKG-S-28 | the folder `hello` with `main = true` in `mod.toml` | it is read | `main` is true; without the key it is false | PKG-F-27 |
| PKG-S-29 | a folder with `main = true` and no `ui/index.html`, or with `main = "yes"` | it is read | refused with rule `mod-toml` and the messages of `TECHNICAL.md` 4.2 | PKG-F-27 |
| PKG-S-30 | a world that imports `watane:host/state@0.1.0` and `watane:host/manage@0.1.0` (with a page and an export, so it has a logic part) | it is read | `World::manage` is true; grants exactly `[storage, manage]` | PKG-F-28 |
| PKG-S-31 | the mod of PKG-S-30 | its release body is made and encoded | the grants array is the hex `828100 8104`; decode gives `[Storage, Manage]` back | PKG-F-28 |
| PKG-S-32 | a world that imports `watane:host/state@0.1.0`, `watane:host/claude-code@0.1.0` and `watane:host/claude-session@0.1.0`; one that imports `state`, `claude-code-shell` and `claude-types`; one that imports `state` and both starts; each with a page and an export of its own, so it has a logic part | each is read | grants `[storage, claude-code]`, `[storage, claude-code-shell]`, and both; the JSON `{"kind":"claude-code"}` and `{"kind":"claude-code-shell"}` and the texts `claude-code`, `claude-code-shell` read back | PKG-F-19, PKG-F-29 |
| PKG-S-33 | a world that imports `state`, `streams`, `claude-types`, `claude-session`, `agent-tools`, `timers` and exports `stream-sink`, `stream-producer`, `timer-sink`; a world that imports `state` and `https-stream`, with and without `[http] hosts`; a world that exports `watane:host/state@0.1.0`; each also with a page and an export of its own, so it has a logic part | each is read | the first: grants exactly `[storage]`; the second: `http` hosts as listed, and without hosts rule `http`; the third: rule `export` | PKG-F-8, PKG-F-29 |
| PKG-S-34 | the mod of PKG-S-32 with both starts | its release body is made and encoded | the grants array is the hex `83 8100 8105 8106`; decode gives `[Storage, ClaudeCode, ClaudeCodeShell]` back; the golden hex of `TECHNICAL.md` 7.3 is unchanged | PKG-F-22, PKG-F-29 |
| PKG-S-35 | a world that imports `watane:host/state@0.1.0` and `watane:host/streams@0.1.0`, exports `stream-sink` and `timer-sink`, has no page and no export of its own | it is read | no violation; `World::host_exports` lists both; the mod has a logic part; the same world with no export at all is refused with rule `parts` | PKG-F-29 |
| PKG-S-36 | an unmarked mod | its release is encoded | v1 bytes remain the section 7.3 golden | PKG-F-30 |
| PKG-S-37 | a call grant marked optional before `add_provider`, publish-with-providers and a provider version bump | each changed folder is read and published | the mark still names the grant; the release has v2 marks | PKG-F-30 |
| PKG-S-38 | duplicate or unknown mark keys; a release with a different mark set from its package | each is checked | the folder is refused with `mod-toml`, or release `Mismatch` names `optional_grants` | PKG-F-30 |
| PKG-S-39 | a world that imports `watane:host/state@0.1.0`, in a release that drops 0.1.0 (Later) | it is read | refused with rule `wit`, saying to build against `watane:host@0.2.0`; today it is accepted | PKG-F-31 |
| PKG-S-40 | a component whose exports come from two instances | `check_component` runs | refused with rule `component`, saying to build one component | PKG-F-31 |
| PKG-S-41 | an outlet function `ask: async func() -> list<string>` in a 0.1.0 world, one `watch: func() -> stream<u8>`, and a subscription function with a resource in its types | each is read | each refused (outlets with rule `import`, the subscription with rule `export`), naming the function | PKG-F-26, PKG-F-31 |
| PKG-S-42 | an exported function returning `stream<u8>`, one returning `future<list<u8>>`, one returning `stream<record { a: u32 }>` | each is read | the first two pass; the third is refused with rule `export`, naming the function | PKG-F-31 |
| PKG-S-43 | a world that imports `wasi:http@0.3` and `mod.toml` with hosts `a.example` and `b.example` | it is read | grants include `http a.example` and `http b.example`; with no hosts it is refused with rule `http` | PKG-F-29 |
| PKG-S-44 | a world that imports `watane:workflow/workflow@0.1.0` and `deps.json` with `mods:review`, whose world exports it; a second world that exports it | each is read | the first has the grant `call watane:workflow/workflow@0.1.0 from local/review`; with no such member it is refused with rule `provider`; the second offers it and has no grant for it | PKG-F-31 |
| PKG-S-45 | a world imports `watane:host/reader-stream@0.2.0`, or the same interface under `0.1.0` or `0.3.0` | each is read | only `0.2.0` is admitted and adds no grant; `0.1.0` is refused with rule `import` and the unsupported package `0.3.0` with rule `wit` | PKG-F-31 |
| PKG-S-46 | an exported interface whose resource `private` crosses inside a borrow, a record, a variant, an option and a list, with plain methods `z-last` and `b-first` and `a-checked` returning `result<u32, e>` where `e` (also through a type alias) is an enum with a case `gone`; a second whose `gone` case carries a payload; a third whose function `pipe(item: private) -> stream<u8>` | each is read | the first two are admitted; the list is `[api.private.b-first, api.private.z-last]` for the first and names `checked` for the second; the third is refused with rule `export`, `api.pipe: a resource link holds no future or stream` | PKG-F-32 |
