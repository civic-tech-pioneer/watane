# pkg: technical specification

How `pkg` does what `FUNCTIONAL.md` says. Ids `TC-`, `W` and section numbers
"spec §n" refer to `spec/TECHNICAL.md`. Sections 1 to 8 are needed for
steps 1 to 3 and are complete. Items marked "(step 4)" or "(step 5)" are
fixed only as far as the formats of steps 1 to 3 need them.

## 1. Crate and layout

One crate at the root of this folder: package `watane-pkg`, library
`watane_pkg`, edition 2024, stable Rust, no binary, no `build.rs`,
`unsafe_code = "deny"`. It depends on no watane subsystem.
Only `watane-log-windows-fs` may use `#[allow(unsafe_code)]`
(spec/TECHNICAL 2). Review enforces this rule.

```text
pkg/
  Cargo.toml
  src/lib.rs        re-exports only; no logic
  src/names.rs      Slug, Version, compatible, InterfaceName, HttpHost,
                    PublisherKey, PackageId, ReleaseRef, NameError   (section 3)
  src/grant.rs      Grant, Provider, Requirement                     (section 5)
  src/meta.rs       mod.toml                                         (section 4.2)
  src/deps.rs       Deps, deps.json                                  (section 4.3)
  src/add.rs        add_provider, provider_copy_version, wit_package_name              (section 4.8)
  src/inputs.rs     materialize_inputs                               (section 4.8.1)
  src/world.rs      WIT reading, World, classification               (sections 4.4, 4.5)
  src/folder.rs     Mod, Mod::read, Violation, Rule, ModError        (sections 4.6, 4.7)
  src/component.rs  Mod::check_component                             (section 4.9)
  src/package.rs    pack, Package, PackageError                      (section 6)
  src/release.rs    Release, RELEASE_KIND, ReleaseError              (section 7)
  src/open.rs       open below a root without following child links  (section 6.4)
  src/refusal.rs    causes and next steps for a link or special file
  tests/            integration tests; tests/fixtures/<case>/ folders
```

All I/O is blocking filesystem I/O (`std::fs` and Unix `rustix`). No async,
no threads, no global state.

## 2. Dependencies

| Crate | Version | Features | Use |
|---|---|---|---|
| `wit-parser` | `0.254` | default (`decoding`, `serde`) | parse `wit/`, decode `logic.wasm` |
| `wasmparser` | `=0.254.2` | default | inspect component instance origins (4.9) |
| `blake3` | `1.8` | default | package id |
| `data-encoding` | `2.11` | default | z-base-32, hex |
| `minicbor` | `2.3` | `default-features = false, features = ["alloc"]` | release body |
| `serde` | `1` | `derive` | JSON forms |
| `serde_json` | `1` | default | `deps.json`, JSON forms |
| `toml` | `1.2` | default | `mod.toml` |
| `thiserror` | `2` | default | error types |
| Unix: `rustix` | `1` | `fs` | safe descriptor-relative no-follow reads (6.4) |
| dev: `tempfile` | `3.27` | default | test folders |
| dev: `wit-component` | `0.254` | `dummy-module` | make test components (`dummy_module`, `ComponentEncoder`) |
| dev: `wat` | `=1.264.0` | default | make test components from WAT |

Wasmtime 51.0.1 (`host`, `dev`) and pkg's component checks use compatible
`wit-parser`, `wasmparser` and `wit-component` 0.254.2 APIs; the workspace
also resolves other versions of these crates. The calls of 4.4, 4.9 and
section 11 compile against 0.254.2. No public item exposes a `wit-parser`
type; when `host` moves Wasmtime, check these versions with `cargo tree`.

## 3. Text forms

`pkg` owns these forms. `host`, `dev`, `log` and `dist` use them as they are.
Each type has `FromStr` (strict), `Display` (the same text), `Serialize`
and `Deserialize` as that text, `Clone`, `Debug`, `Eq`, `Ord`, `Hash`.

| Type | Grammar | Limits | Example |
|---|---|---|---|
| `Slug` | `word *("-" word)`, `word = [a-z] *[a-z0-9]`; not a WIT keyword (3.1) | 1..=40 bytes | `reading-list` |
| `Version` | `num "." num "." num`, `num = "0" / [1-9] *[0-9]`; no pre-release, no build part | each part fits `u64` | `0.1.0` |
| `InterfaceName` | `ns ":" pkg "/" iface "@" Version`; `ns`, `pkg`, `iface` each `word *("-" word)` | ≤ 128 bytes | `mods:reading-list/books@0.1.0` |
| `HttpHost` | `label *("." label) [":" port]`; `label = [a-z0-9] [*61[a-z0-9-] [a-z0-9]]`; `port` 1..=65535, no leading zero | name ≤ 253 bytes | `api.openlibrary.org`, `127.0.0.1:8080` |
| `PublisherKey` | 32 bytes as unpadded z-base-32, alphabet `ybndrfg8ejkmcpqxot1uwisza345h769`, most significant bit first, the 4 unused bits zero | exactly 52 chars | `yryonyebyryonyebyryonyebyryonyebyryonyebyryonyebyryo` (32 × `0x01`) |
| `PackageId` | 32 bytes as lowercase hex | exactly 64 chars | `0866e9df…f62ff87b` |
| `ReleaseRef` | `PublisherKey "/" Slug "@" Version` | | `yryo…yryo/reading-list@0.1.0` |
| `Provider` (display only) | `PublisherKey "/" Slug`, or `local/` Slug | | `local/reading-list` |

Rules:
- Uppercase is refused, never folded.
- The `PublisherKey` text is the text of `log`'s `PublicKey` (log §4.1):
  same alphabet, bit order and length, and the same refusals in the same
  order (length, upper case, alphabet, unused bits). Only `log` checks that
  the bytes are a valid Ed25519 point. `PublisherKey::from_bytes([u8; 32])`
  and `as_bytes()` convert to and from `log`'s key.
- `Ord` of `Slug`, `InterfaceName` and `HttpHost` is byte order of the
  text. `Ord` of `Version` is numeric (major, minor, patch). `Ord` of
  `PublisherKey` and `PackageId` is byte order of the 32 bytes.
- A slug is also a DNS label and a WIT identifier, so `host` can build a
  local name and an origin from it.

### 3.1 WIT keywords refused as a slug

`use type func u8 u16 u32 u64 s8 s16 s32 s64 f32 f64 char resource own
borrow record flags variant enum bool string option result future stream
error-context list map as from static interface tuple world import export
package constructor include with async` (the keyword list of the
`wit-parser 0.254.2` lexer).

## 4. The mod folder

### 4.1 Layout

```text
mod.toml                     required (4.2)
deps.json                    optional; absent means no providers (4.3)
wit/world.wit                required; the package line and the one world (4.4)
wit/*.wit                    optional; more files of the same package
wit/deps/<slug>/*.wit        the WIT package of each mod provider, as a copy
wit/deps/watane-host/*.wit   the WIT of watane:host (the text comes from host)
wit/deps/<name>/*.wit        WASI packages used by the world; `wasi:http@0.3.x` needs `[http] hosts` or `any_host = true`
logic/Cargo.toml             the logic crate (source; built by dev)
logic.wasm                   the built logic part, at the folder root
ui/index.html                the page; ui/ holds its other files
tests/                       contract tests (source; their form is dev's)
```

Every file read below the mod folder uses the private shared opener of 6.4.
Size and regular-file checks and the bounded read use the same opened handle;
there is no path metadata check followed by a second open for content.

The slug and the version are the package line of `wit/world.wit`:
`package mods:<slug>@<version>;`. The namespace is always `mods`.

### 4.2 `mod.toml`

UTF-8 TOML, at most 16 KiB. Unknown keys and tables are refused.

```toml
name = "Reading list"                  # required; 1..=64 chars
summary = "Keep a list of books."      # required; 1..=280 chars
repository = "https://github.com/alice/reading-list"   # optional (step 6)
main = true                            # optional (W36); a boolean; only with ui/
judge = true                           # optional (S241); a boolean; only with named [http] hosts
optional_grants = ["call mods:shelf/items"] # optional (F-INST-16); checked grant marks

[http]                                 # optional
hosts = ["api.openlibrary.org"]        # optional with any_host = true; otherwise 1..=16 HttpHost, no duplicates
any_host = true                        # optional, default false; a separate stronger grant

[env]                                  # optional; requires watane:host/env import
prefix = "WATANE_VAULT_"

[request_scopes]                       # optional; only for imported Call interfaces
"mods:gateway/request" = "POST https://api.jev.ai/v1/judge\ncredential: jev.key"

[origin]                               # optional (step 5); written by dev
release = "<ReleaseRef>"               # the release this mod was made from
```

S481: `[http]` may carry `hosts`, `any_host = true`, or both. A nonempty named-host list is still at most 16 distinct `HttpHost`s; `*` is never a host. Absent `hosts` means no named-host grants only when `any_host = true`; `hosts = []` is valid only then. `[http]` with neither a nonempty host list nor `any_host = true` is rule `http`. `any_host = false` grants nothing by itself. Only `wasi:http@0.3` uses the broad grant; `accounts` and legacy `https-stream` continue to require named hosts. `judge = true` still needs named hosts, since its account destination is unchanged.

`optional_grants` is an optional root array of bytewise sorted, unique mark keys. For `Call` and `Subscribe`, the key is `call mods:<slug>/<interface>` or `subscribe mods:<slug>/<interface>`; a workflow Call uses `call watane:workflow/workflow`. It deliberately omits publisher and interface version, so `add_provider`, publish-with-providers and a provider version bump keep the maker's mark. Other kinds use the kind's `Grant` display name from 5.1 (for `Http`, `http <host>`). Each key must match exactly one grant derived from this mod; a missing, ambiguous, wrong-type or unsorted key is a `mod-toml` violation naming the key. An absent array is empty. Optionality is consent metadata, never authority. `Mod::optional_grants()` exposes the checked slice `&[String]` (8).

`[env]` is present exactly when `watane:host/env@0.1.0` is imported. Its sole key is `prefix`: `[A-Z][A-Z0-9_]{2,}_`, at most 64 bytes. Refuse every prefix beginning `WATANE_` except `WATANE_VAULT_` itself or a prefix beneath that fixed subtree. Outside it, refuse a prefix that begins a protected exact name, or overlaps a protected family in either direction (host 6.15). `WATANE_DRIVER_`, `CLAUDE_CODE_`, `GITHUB_`, `GH_`, and `CARGO_` are refused; `WATANE_VAULT_` and `HOMEBREW_` are valid. `pkg::env::protected_name(name: &str) -> bool` and `pkg::env::prefix_overlaps_protected(prefix: &str) -> bool` own the shared exact-name and prefix-family registry; host and app call them, and a new host environment consumer updates them. An imported env without this table or a table without the import is rule `mod-toml`. `Mod::env_prefix() -> Option<&str>` exposes the checked value.

`[request_scopes]` has at most 16 bytewise sorted, unique keys of the form `mods:<slug>/<interface>`, without an interface version, as for Call optional marks. Each key matches exactly one external Call import after removing its version; provider version bumps keep the key and scope. Values are 1..=4096 UTF-8 bytes. LF and TAB are allowed; other Unicode Cc and Cf, every Unicode Default_Ignorable_Code_Point, the Hangul fillers U+115F, U+1160, U+3164, U+FFA0, and U+2028/U+2029 are refused using the 4.4 table. No other interpretation of scope text is made. Missing key means no scope; an empty value is invalid. `Mod::request_scopes() -> &BTreeMap<String, String>` exposes checked pairs.

`name` and `summary`: no character of Unicode category Cc (this includes
newlines), no leading or trailing white space, length counted in `char`.
`repository` (step 6, W29, S40): the git repository with the source of
this mod. It is the publisher's claim: `host` and `dist` never fetch it;
dev clones it only to compare it with a verified package (dev 10.4.2).
A TOML string, checked by this grammar (no URL crate; the release body
does not change):

```text
repository = "https://" host [":" port] ["/" path]   ; 1..=256 bytes in all
host       = label *("." label)
label      = 1*63(ALPHA / DIGIT / "-")
port       = 1*5DIGIT
path       = *(ALPHA / DIGIT / "-" / "." / "_" / "~" / "/" / "%")
```

So no user name, password, query, fragment, white space or control
character. A refusal is one violation, rule `mod-toml`, file `mod.toml`;
the first failing check in this order gives the message exactly:

| Check | Message |
|---|---|
| over 256 bytes | `` `repository` is longer than 256 bytes `` |
| does not start with `https://` | `` `repository` must start with https:// `` |
| an `@` before the first `/` after `https://` | `` `repository` must not hold a user name or password `` |
| an empty host | `` `repository` has no host `` |
| any other break of the grammar | `` `repository` may hold only letters, digits and - . _ ~ / % after the host `` |

A value that is not a TOML string fails the second check (S41).

`Mod::repository()` returns the text as written.

`main` (W36, pkg stage 10): the mod proposes itself as the main mod of
the participant (the view the app opens at start). It is only a proposal:
the app decides. A TOML boolean; any other value is refused with
`` `main` must be true or false ``. A mod with `main = true` and no
`ui/index.html` is refused with `` `main` needs a page (ui/index.html) ``.
Both are rule `mod-toml`, file `mod.toml`. `Mod::main()` gives the value,
`false` when the key is absent. The release body does not carry it: the
app reads it from the installed mod.
`judge` (S241, collective-stack P11; narrowed by the human, D005, 2026-12-01):
the mod keeps a judge key, so the app shows it the `Judge key` section on its
manager page (app 19.4), and the mod calls the judge with the host's account
`judge` (host 19.4). The mark is meant for the one mod that keeps the key (a
judge mod, such as agentic-harness's Jev mod). No mod that uses a judge
carries it: such a mod imports the judge mod's interface with a `Call` grant
(4.5), shown at install and withdrawable, and holds no key and no account.
It is only a mark: it
gives no grant, carries no origin and widens nothing by itself, since a key
is used only after the participant enters it and its origin there. A TOML
boolean; any other value is refused with `` `judge` must be true or false ``.
A mod with `judge = true` and no named `[http] hosts` is refused with
`` `judge` needs [http] hosts ``. Both are rule `mod-toml`, file `mod.toml`,
and when both apply only the first is given. `judge = false` is the same as no key.
`Mod::judge()` gives the value, `false` when the key is absent; absent or
`false` is no declaration. Like `main`, the release schema does not carry it
and the version rule ignores it: the app reads it from the installed mod.
The mark is part of `mod.toml`, so a marked mod's package bytes, id and size
differ from an unmarked one's; the release schema (7) and every existing
golden fixture are unchanged. Readers before S241 (pkg, so app and dev)
refuse a `mod.toml` with `judge` as an unknown key.
The message for an unknown key `slug` or `version` is: "`<key>` is not a
mod.toml key: the slug and the version come from the package line of
wit/world.wit".

### 4.3 `deps.json`

A JSON object, at most 64 KiB and 32 members. Each key is
`mods:<slug>` of one provider; duplicate keys are refused. Each value is
the publisher key text, or `null` for a local provider.

```json
{
  "mods:reading-list": null,
  "mods:tags": "yryonyebyryonyebyryonyebyryonyebyryonyebyryonyebyryo"
}
```

`Deps::write` gives the canonical text: `serde_json::to_string_pretty` of
the map in key order, then `"\n"`. No members gives `{}\n`. It writes
`deps.json.tmp` in the folder and renames it over `deps.json`.

The version of a provider is not in `deps.json`: it is the version of the
package `mods:<slug>` in `wit/deps/<slug>/`. The release that a mod depends
on is `<publisher>/<slug>@<that version>` (a `ReleaseRef`).

### 4.4 Reading the WIT

1. Walk `wit/` (4.7 rule `path`), and check the sizes and the nesting
   (rule `limit`) before any parse.
2. Group the checked bytes by WIT package directory in `SourceMap`s and
   resolve with `Resolve::push_groups` inside `std::panic::catch_unwind`.
   Never pass filesystem paths to a parser that reopens them. Component
   import checking uses the imports from this same checked resolution.
   An error or a panic is rule `wit`, with the parser message rendered by wit-parser (its `--> <path>:<line>:<column>` location and snippet), cut to 2000 bytes at a UTF-8 boundary with that line kept. Before the cut the message escapes every control character except the `\n` between lines (`\u{1b}`, `\r`) and every invisible character of the untrusted source (`\u{202e}`): every Unicode Default_Ignorable_Code_Point or general category Cf character (Unicode 16.0), the Hangul fillers U+115F, U+1160, U+3164, U+FFA0, and U+2028 and U+2029, from a hand-written range table in `world.rs`. Before escaping, wit-parser's Rust debug text for a character (`EscapeUnicode(...)`) becomes the escaped character itself, and the byte column of its `path:line:col` location becomes a character column; the source snippet stays as written, except that the leading spaces of its `^` marker line count the characters of the snippet line as shown (after escaping), so the caret stands under the character column.
3. The main package must be `mods:<slug>@<version>` with a valid `Slug` and
   `Version`, and hold exactly one world.
4. Classify each item of that world (4.5). `wit-parser` has elaborated the
   world, so interfaces pulled in by `use` are imports too.

Nesting scan: for each `.wit` file, skip `//` comments, `/* */` comments
and the token `->`; count `<`, `(`, `{` up and `>`, `)`, `}` down (never
below 0). A depth above 32 is rule `limit`.

### 4.5 Classification and grants

Every interface name comes from `Resolve::id_of`. A package without a
version is rule `wit`. A world item that is a function, or an interface
with a plain name (`import x: interface {…}` or `import x: ns:p/i`), is
rule `wit`. Type items are allowed and ignored. The accepted limit is:
"root-level world items do not select the async model in pkg; the host's guard covers them".

| World item | Interface | Meaning | Grant |
|---|---|---|---|
| import | `watane:host/refusal@0.2.0` | type-only closed WIT refusal codes (host 6.7); no callable function, accepted in declared WIT and decoded component imports | none |
| import | `watane:host/state@0.2.0` | private storage | `Storage` |
| import | `watane:host/caller@0.2.0` | the caller (`identity`, step 11, host 19) | none |
| import | `watane:host/picked-folder@0.2.0` (P16) | checked operations below a host-made root; no path in mod.toml | `PickedFolder` |
| import | `watane:host/followed-keys@0.2.0` (P16) | followed public keys, optional bases and compromised flags | `FollowedKeys` |
| import | `watane:host/followed-read@0.2.0` (P21) | bounded GET beneath an explicitly followed base; no `[http] hosts` | `FollowedRead` |
| import | `watane:host/env@0.2.0` (P22) | read names and values under `[env] prefix`, after host-owned exclusions (host 6.15) | `Env { prefix }` |
| import | `watane:host/identity-sign@0.2.0` (P17) | read own public key; ask for an app-confirmed signature; a world that also imports `manage` is refused with rule `import` at `Mod::read`, also on update, so a manager never holds the signing grant | `IdentitySign` |
| import | `watane:host/manage@0.2.0` (step 10) | the management of mods (W35; host 6.10); `World::manage` | `Manage` |
| import | `watane:host/streams@0.1.0` (step 11) | 0.1.0, removed in A4 (S434 1.1): open, push, close, cancel, hand off and resume a stream (host 19.2) | none |
| import | `watane:host/reader-stream@0.2.0` (S460) | a provider-owned channel, actual page-reader attachment and bounded writes across call instances (host 6.6, `spec/design/S460.md`) | none |
| import | `watane:host/claude-types@0.2.0` (step 11) | the types shared by the Claude Code interfaces (host 19.3, 19.8) | none |
| import | `watane:host/claude-code@0.2.0` (step 11) | start Claude Code, unchecked (host 19.3) | `ClaudeCode` |
| import | `watane:host/claude-code-shell@0.2.0` (step 11) | start Claude Code with shell and web, unchecked (host 19.3) | `ClaudeCodeShell` |
| import | `watane:host/claude-session@0.2.0` (step 11) | say, answer, interrupt and compact on the stream a mod consumes (host 19.3) | none |
| import | `watane:host/https-stream@0.1.0` (step 11) | 0.1.0, removed in A4 (S434 1.1): an HTTPS request as a stream (host 19.4); needs `[http] hosts` (rule `http`) | one `Http { host }` for each host of `[http] hosts` |
| import | `watane:host/accounts@0.2.0` (`spec/design/S434.md` 1.3) | send a request with an account that the host holds, as `sending`: `progress` and a `future` of the response (host 19.4); needs `[http] hosts` (rule `http`) | one `Http { host }` for each host of `[http] hosts` |
| import | `watane:host/agent-tools@0.2.0` (step 11) | open, describe, call and close toolsets (host 19.5) | none |
| import | `watane:host/timers@0.2.0` (step 11) | per-mod timers (host 19.6) | none |
| import | `watane:host/host-info@0.2.0` (step 11) | the host's start number (host 19.1) | none |
| import | `watane:host/agent-access@0.2.0` (S172) | ask the participant about the kernel's profiles (host 19.1); only `mods:agent` may import it, all other slugs get rule `import` | none |
| import | `watane:workflow/workflow@0.1.0` (F-RUN-16) | start, wait for, read and cancel a durable run of another mod (`spec/design/S434.md` 4.3); a call (`World::calls`) to the one `deps.json` member whose world exports it; none or more than one is rule `provider` | `Call { interface, provider }` |
| import | other `watane:*` | — | rule `import` |
| import | `wasi:{cli,clocks,filesystem,io,random,sockets}/*@0.2.x` | base WASI, linked to nothing | none |
| import | `wasi:http/*@0.2.x` | not built; refused at `Mod::read` | rule `import` |
| import | `wasi:http/*@0.3.x` (`spec/design/S434.md` 1.3, S481) | an HTTP client; `send` reaches exact named grants or, under separately approved `HttpAny`, any HTTPS host passing host 6.8; needs named hosts or `any_host = true` (rule `http`) | one `Http { host }` per named host and `HttpAny` when requested |
| import | other `wasi:*` | — | rule `import` |
| import | `mods:<own slug>/*` | an outlet: its events and collects (`World::events`; 4.7). A 0.1.0 sync world uses the legacy void/list form. An async-model world uses the error-bearing form (4.7). | none |
| import | `mods:<other slug>/*` | a call (`World::calls`) | `Call { interface, provider }` |
| import | any other namespace | — | rule `import` |
| export | `mods:<own slug>/*` | an offered interface (`World::exports`) | none |
| export | `watane:workflow/workflow@0.1.0` (F-RUN-16) | the mod's durable workflows, offered to other mods (`World::exports`) | none |

The workflow interface has the exact methods, variants, parameter names and result types of `wit/workflow.wit` (S434 4.3). `Mod::read` refuses a changed copy under rule `import` or `export`, including extra methods. A workflow provider named by `deps.json` must have exactly one world, as for an ordinary Call provider.
| export | `watane:host/timer-sink@0.2.0` (step 11) | the host calls the mod with the fired timers of host 19.6; `fired` is an `async func`; host-only: no other mod calls it | none |
| export | `watane:host/stream-sink@0.1.0`, `watane:host/stream-producer@0.1.0`, `watane:host/timer-sink@0.1.0` (step 11) | 0.1.0, refused in an async-model world: the host calls a synchronous legacy mod with items, producer signals and timers; host-only | none |
| export | `mods:<other slug>/*` | a subscription (`World::subscriptions`) | `Subscribe { interface, provider }` |
| export | any other | — | rule `export` |

The `wasm32-wasip3` guest's base WASI imports at `0.3.0` are accepted beside `0.2.x`, with no grant: `wasi:cli/{environment,exit,stderr,stdin,stdout,terminal-input,terminal-output,terminal-stderr,terminal-stdin,terminal-stdout,types}` and `wasi:clocks/{monotonic-clock,system-clock,types}`. This is the decoded import set of the S443 page and provider fixtures. The 0.2.0 host interfaces include Claude, agent-tools, agent-access and accounts. `wasi:http@0.3` is accepted under `Http` grants, and `watane:workflow@0.1.0` is accepted under a Call grant to its provider.

> The `watane:host@0.1.0` rows remain beside `@0.2.0`; `accounts`, `wasi:http@0.3` and `watane:workflow@0.1.0` are accepted. R removes `watane:host@0.1.0` acceptance.

In `watane:host@0.2.0`, `session` and `toolset` are resources of `claude-session` and
`agent-tools` that the host owns; they give no grant, because the host records the owner of each
and checks it at each method (`spec/design/S434.md` 1.3). `identity-sign.sign` and `timer-sink.fired` are
`async func`s of interfaces already allowed, so they change no row. A resource that the mod
itself defines is refused where it would cross a link (4.7, payload rule).

**The agent layer** (step 11; agentic-harness TECHNICAL 2.1, 4.2). The
rows marked step 11 list every import and export of the Interface list of
host 19.1, one row each, and no other `watane:host` interface. Only two give
a grant, one for each way to start Claude Code (5.1): the two grants do not
imply each other, so a mod that imports both holds both. `claude-types`,
`claude-session`, `streams`, `agent-tools`, `timers`, `host-info` and the three
exports give none: what they allow is decided by the host at run time (host 19:
the stream's consumer, a consent, the caller's identity). `https-stream`
gives only the `Http` grants of the mod's own `[http] hosts`, so it reaches
only the hosts that `mod.toml` names; the host checks every request's URL
against them (host 19.4). The `identity` function of `caller` is a function
of an interface already allowed, so it changes no row. The human chose
`host-info.generation()` for restart detection (host 18, Q34, 2026-11-21),
in place of `caller.boot`: a new interface, so it has its own row, and a
pure read that gives no grant. The source's row named `caller.boot`
(agentic-harness TECHNICAL 15); it was replaced and is not built. A
host-only export is
an export that a mod makes for the host and that is not one of its own
`mods:` interfaces: it is not in `World::exports` (a mod offers it to no
one) but in `World::host_exports` (sorted, no duplicates), and
`check_component` (4.9) compares it as any export. A host-only export counts
toward a logic part (4.6): a consumer of streams or timers, such as the
kernel `mods:agent`, is a mod with a logic part whose only exports are these. An export of
any other `watane:host` interface is rule `export`. Importing an interface
of this step does not need any other import.

**Outlet functions** (step 9, W34). In a legacy world each function of an
outlet has no result (an event) or a result `list<T>` for any `T` (a collect).
In an async-model world it has the result form of 4.7. A wrong result is
rule `import`, with one message naming the form required by that world:
`<interface>.<function>: an outlet in the async model returns result<_, code> or result<list<T>, code>`
or `<interface>.<function>: a legacy outlet returns nothing or a list`.
`<interface>` is the full versioned interface name.
`World::collects` lists the outlets that
hold at least one collect; it is a subset of `World::events`. A
subscription to an outlet takes its collects with its events: the
subscriber exports the whole interface, so it answers both. From 0.2.0 an outlet function and
its subscribed function may be async; their types carry no `future`, `stream` or resource (4.7,
Outlet ABI).

`provider` = `Provider { slug: <other slug>, publisher: deps.json value }`.
`Mod::grants()` returns the grants sorted by `Ord` (5.1), without
duplicates. An imported interface with only types still gives a `Call`
grant: the table of spec §3 is applied as written.

### 4.6 Parts

- The mod has a logic part if and only if `World::exports`,
  `World::subscriptions` or (step 11) `World::host_exports` is not empty. Then the folder holds `logic.wasm`
  or `logic/Cargo.toml`.
- With no logic part, the world imports nothing, and neither `logic.wasm`
  nor `logic/Cargo.toml` exists.
- The mod has a page if and only if `ui/` exists; then `ui/index.html` is a
  regular file.
- At least one part exists (F-RUN-1). All of these are rule `parts`.

### 4.7 Rules

`read_file` opens once through 6.4, takes file type and size from that
handle and reads it with a cap. A refused link is rule `path`, with
`a symbolic link; replace it with a regular file`; a non-regular file, a
socket included, is `expected a regular file` under the caller's rule. A missing optional
file remains `Ok(None)`. A part (`mod.toml`, `deps.json`, `logic.wasm`, `ui`, `wit`) that is a symbolic link gets exactly one violation, rule `path` with the part's name; no `parts` or other derived violation is added for it.

`Mod::read` collects every violation that it can find and returns them all
in `ModError::Invalid`. If `mod.toml`, `deps.json` or the WIT does not
parse, the cross checks that need it are skipped. Tests check `rule` and
`file`, and the exact provider messages specified below.

| Rule | File | Refused when |
|---|---|---|
| `path` | the path, or the outermost hidden directory that contains the link | `mod.toml`, `deps.json`, `logic.wasm`, `ui`, `wit` or anything below `ui/` or `wit/` is a symbolic link; in `wit/`: a directory other than `wit/deps` and `wit/deps/<segment>`, a `.wit` file deeper than `wit/deps/<segment>/`, a name that starts with `.` and is a directory or ends in `.wit`, a `.wasm` or `.wat` file in `wit/deps/`, a name outside the segment grammar (6.2). Other files in `wit/` are ignored. |
| `limit` | the file | a `.wit` file over 1 MiB, all `.wit` files over 4 MiB, nesting over 32; more than 32 exports, events, calls or subscriptions |
| `mod-toml` | `mod.toml` | missing, over 16 KiB, not UTF-8 TOML, an unknown key, a missing key, a bad value |
| `deps-json` | `deps.json` | over 64 KiB, not a JSON object, more than 32 members, a bad key or value |
| `wit` | the `.wit` file, or `wit/world.wit` | `wit/world.wit` missing; a parse or resolve error; a package line other than `mods:<slug>@<version>`; not exactly one world in the main package; a package without a version; one package name at two versions; a package whose namespace is not `mods`, `wasi` or `watane`; a `watane` package other than `watane:host` at the accepted version (below) or `watane:workflow@0.1.0`; a `mods:<slug>` dependency that is not in `wit/deps/<slug>/`; a world function or a plain-named interface |
| `import` | `wit/world.wit` | an import that 4.5 refuses |
| `export` | `wit/world.wit` | an export that 4.5 refuses |
| `provider` | `deps.json` | a call or subscription whose package has no member; a member that no call or subscription uses, except a `null` publisher member with no copied provider WIT in an async mod with no linked calls (4.8); a member for the mod's own package; the provider package has not exactly one world; a called interface that the provider's world does not export; a subscribed interface that the provider's world does not import |
| `http` | `mod.toml` | `wasi:http@0.3` imported with neither named `[http] hosts` nor `any_host = true`, `any_host = true` without a `wasi:http@0.3` import, accounts or legacy `https-stream` imported without named hosts, hosts listed without an HTTP import, or an `[http]` table with neither named hosts nor `any_host = true` |
| `parts` | `.` (the mod folder) | a rule of 4.6 |
| `component` | `logic.wasm` | a rule of 4.9 (only in `check_component`) |

**Accepted versions of `watane:host` (C1).** From release R, `Mod::read` accepts only
`watane:host@0.2.0`. A mod whose `wit/deps/` or imports name `watane:host@0.1.0` is rule `wit`,
message `watane:host@0.1.0 is not accepted; build against watane:host@0.2.0`. A mod that names
any other version is rule `wit`, message `watane:host@<v> is not accepted; the version is
0.2.0`.
From A3, `0.2.0` is accepted beside `0.1.0` in builds of main (`spec/design/S434.md` 5.1). R accepts only `0.2.0` (C1).

**One instance (`spec/design/S434.md` 2.2).** The host starts one instance for each mod, so
`check_component` (4.9) refuses a component whose exports come from more than one instance, rule
`component`, message `logic.wasm exports come from more than one instance; build one component
with wit-bindgen`. `check_component` traces each callable export through component instances and canonical lifts to its originating core instance. Wit-bindgen's interface wrapper instances inherit the origin of the core functions passed to them. An opaque nested instance cannot prove one origin and is refused.

**Outlet ABI (S452, C10; S466).** A function of an own-package outlet or a
subscription export may be async in a 0.2.0 world. The provider and subscriber
use the same WIT interface, including its async ABI. Their parameters and payload
contain no `future`, `stream` or resource. In a legacy 0.1.0 sync world an event returns
nothing and a collect returns `list<T>`. In an async-model world an event
returns `result<_, watane:host/refusal@0.2.0.code>` and a collect returns
`result<list<T>, watane:host/refusal@0.2.0.code>`. The outlet interface imports
the code from `watane:host/refusal@0.2.0`, commonly with
`use watane:host/refusal@0.2.0.{code};`. Any alias that resolves to that
enum is accepted; an ad hoc enum or another error type is refused. Importing
this type selects the async model. No grant follows from the type-only import.
The host maps a failed outlet operation to its matching refusal code; it
also records the failure on the invocation, so a guest that ignores `err`
cannot turn a refused call into a successful commit. A successful event
answers `ok`, and a successful collect answers `ok` with the joined list.
A function of an outlet that breaks this is rule `import`; one of a subscription is rule `export`.
The message for an outlet is `<interface>.<function>: an event or a collect has no
future, stream or resource`; for a subscription it is
`<interface>.<function>: a subscription has no future, stream or resource`.

**Nested calls in the async model (D006).** A world importing or exporting
`watane:host@0.2.0`, using `wasi:*@0.3.0` or `wasi:http/*@0.3.x`, or carrying async exports may import another
mod's call interface only when every function in that interface is async.
The provider's exported WIT interface is the same resolved interface.
Because WIT cannot prove which exported entry reaches an import, such a
caller has only async functions, including subscription and host-only exports. `Mod::read`
also requires async entries when an own outlet import is async: an async collect
can wait for a subscriber, so it has the same pending-call risk.
`Mod::read` refuses a sync nested function under rule `import` with
`<call>.<function>: a nested call in the async model must import an async function targeting an async provider export`.
It refuses a sync caller entry under rule `export` with
`<interface>.<function>: a nested-call caller in the async model must expose only async entry functions`.
When a mod has both a nested call and an async own outlet, this nested-caller
message applies. Otherwise an async outlet with a sync entry is refused with
`<interface>.<function>: a mod with an async outlet must expose only async entry functions`.
`check_component` checks the decoded import and export async ABI against the
WIT, and also applies the rule when the component uses WASI 0.3. Existing
0.1.0 synchronous nested calls remain accepted.

An async-model world cannot import the 0.1.0 agent interfaces `streams`,
`claude-types`, `claude-code`, `claude-code-shell`, `claude-session`,
`agent-tools`, `agent-access`, `https-stream`, `timers` or `host-info`.
`Mod::read` refuses each such import with rule `import` and the message
`<interface>: a 0.1.0 agent import cannot be used in the async model`.
It also refuses the legacy exports `stream-sink`, `stream-producer` and
`timer-sink` with rule `export` and the message
`<interface>: a 0.1.0 sink export cannot be used in the async model`.
An otherwise synchronous 0.1.0 world keeps these imports until release R.
The async-model check uses the decoded component's imports too, so an
undeclared base WASI 0.3 import cannot bypass these refusals.

**Async outlet rule (S452).** An async-model world may import its own
`mods:*` event or collect outlet only in the error-bearing C10 form. The
legacy form in that world is rule `import`; the admitted 0.1.0 synchronous
outlet remains available. If an undeclared compiled import selects the async
model while WIT declares a legacy outlet, `check_component` refuses it under
rule `component`: `` logic.wasm uses the async model with legacy outlet `<interface>` ``.

**Payloads across a link (spec 4; `spec/design/S434.md`, "The model", item 1).** A future or a stream in a function of a
linked interface, or of an interface a page may call, is `future<list<u8>>`,
`stream<u8>` or `stream<list<u8>>`. Any other payload type
is refused at `Mod::read`: rule `import` for an interface that the mod imports from another
mod or its own outlet, rule `export` for an interface that it exports; the host reports it as
`invalid_mod`. The message is `<interface>.<function>: a future carries list<u8> and a stream carries u8 or list<u8>`. The payload rule applies at any depth of a record,
tuple, variant, `result`, `option` or list. A future or stream in a nested-call
result is admitted only as its top-level result, since the host cannot re-pipe a
wrapped result; rule `import` or `export` by direction, message
`<interface>.<function>: a nested-call result holds no wrapped future or stream`.
A nested-call parameter holds no future or stream at any depth, because the
host cannot move the parameter's end into the provider's store; rule `import`,
message `<interface>.<function>: a nested-call parameter holds no future or stream`.
A `toolset` is refused,
at any depth, in any argument, result, or future or stream payload of an
interface that crosses a link, and in any page-callable function; rule `import`
or `export` by direction. The message is `<interface>.<function>: a toolset never crosses a link`. The host's `not-yours` at run time (host 19.1) is the second check.
A function of an interface that a page may call, with a future or stream parameter, is not page-callable (host 6.9). A future or stream that stays inside the mod's own
code is not in its world and is not checked.
A resource that a mod defines may cross a linked interface inside a parameter or result, including
records, variants, lists, options and results. Its methods without a top-level `result<_, E>`
whose enum or variant `E` has a payload-free `gone` case are listed by
`Mod::object_methods_without_gone() -> &[String]` as `<interface>.<resource>.<method>` in sorted order.
This list includes imported and exported linked interfaces. A linked function that carries a
mod-defined object anywhere in its signature carries no future or stream; pkg refuses it with
`<interface>.<function>: an object link holds no future or stream`.
The host excludes functions that
carry resources from its page-callable list (host 6.9). A host resource may cross a mod link only as the owned `session`
in the Ok arm of a provider export's top-level `result<session,E>` and the matching consumer
import. Type aliases of that session, including a re-export through `claude-code`, keep the
defining `claude-session` type. Any host resource in a parameter, an Err arm, or a wrapper such
as `option`, `list`, tuple or record is refused at `Mod::read` under rule `import` or `export`,
with `<interface>.<function>: host resource may cross a link only as a provider result<session,E>`.
`toolset` refusals above still apply first. The host uses the same
shape at its link check and excludes functions whose arguments or result hold a resource from
page and tool callable lists (host 6.9). At run time it checks the session owner and hand-off
rule (host 19.1).
The signature scan refuses an alias or nested type chain past 64 levels under the
same `import` or `export` rule, rather than treating an unvisited tail as safe.
It does not memoize repeated branches of a type DAG. A hostile WIT can therefore
make `scan_signature` take exponential time and stall `Mod::read` during plan or
install. Memoization that preserves the depth refusal is upkeep.

For a `deps.json` member that no call or subscription uses, other than the
mod's own package, the `provider` message is exactly
`deps.json lists mods:<slug> but wit/world.wit imports none of its interfaces`.
An async 0.2.0 mod with no linked calls may list a local provider built against `watane:host@0.1.0` as a preview sidecar in
`deps.json` without copying its WIT into the consumer. This keeps a 0.1.0
provider beside the async mod without asking wit-bindgen to resolve both
versions of `watane:host` in one guest. It creates no linked call.
For a member equal to the mod's own slug, it is exactly
`deps.json lists this mod itself as mods:<slug>`. The own-package case emits
one violation, even when the world exports its own interfaces.
A copy of the mod's own package under `wit/deps/<segment>/` (any version)
with no `deps.json` member for it is one `provider` violation at file
`wit/deps/<segment>`, exactly `wit/deps/<segment> holds this mod's own
package mods:<slug>`; it is reported before WIT resolution, so no
duplicate-package `wit` error hides it.

A symbolic link below `ui/` or `wit/` is rule `path` at the link's own path unless it is
inside a hidden directory. The reader reports one violation at the outermost hidden directory
containing the link. Below `ui/` the message is `a hidden directory contains a symbolic link. Remove
the link.`. Below `wit/` the WIT directory rule applies. Below any other WIT directory this section
refuses, the reader still descends without following links and reports the applicable link
refusals. With no links, the WIT directory rule applies. A non-hidden entry below `ui/` that is
neither a regular file nor a directory is rule `path`,
`not a regular file or a directory (a FIFO, socket or device); replace or remove it`. Both the
reader and pack ignore hidden special files (S46).

For a link inside a hidden directory, pack still names the link itself (6.4).

Pack and `Mod::read` share refusal text for special files and violations named at the link (S57).
A link where a file or directory may stand is `a symbolic link; replace it with a regular file or
directory`; a link where only a file may stand (`mod.toml`, `deps.json`, `logic.wasm`, `read_file`)
is `a symbolic link; replace it with a regular file`. `PackageError::Symlink` displays
`` `<path>`: `` followed by the text for that path. A directory that was listed and is gone or no
longer a directory when the reader opens it is rule `path` at that directory, `changed while the
mod was read; read it again`. A child that vanishes before its listing stat gives the same rule
at the child's path. A child whose name starts with `.`, or that lies below a
hidden directory, and that vanishes before its stat or open is skipped: such
content is never packed (6.4), and a name that is gone holds no link. On
Windows, a hidden name whose stat or open returns `PermissionDenied` is retried;
only `NotFound` after that denial proves a deletion and is skipped. A lasting denial
remains `ModError::Io`, and a link found by a retry is still refused. A
`changed` violation under `wit/` skips the WIT checks; the next read reports
them (#77). If listing fails before it knows the child's name, it reports the
directory being listed. On Windows a vanished parent of a hidden name may not
be reported. Other I/O errors stay `ModError::Io`.

### 4.8 `add_provider` (step 2)

`add_provider(dir, provider, publisher)` makes `provider` usable by the mod
in `dir`. When `publisher` is `null`, the local provider is built against
`watane:host@0.1.0`, and the consumer passes `Mod::read` as an async 0.2.0 mod with no
linked calls, the provider is a preview sidecar: only step 4 runs and the function returns `true`. Otherwise it returns `false` and
the function does not require the consumer to pass `Mod::read`, and the WIT
copy steps below run as before.

1. For each entry `E` of `<provider>/wit/deps/` (as the walk of 4.7 sees
   it): if `<dir>/wit/deps/E` exists and its files or bytes differ, refuse
   with rule `provider`, file `wit/deps/E`, and write nothing, unless the
   provider's copy of `E` is a mod package (its package line is `mods:E`) and the
   consumer's `deps.json` does not name `mods:E`. Such an `E` is only a copy
   that an earlier `add` brought in for another provider: it is replaced by the
   provider's copy in step 3. A host or other non-mod entry (`watane-host`, ...)
   that differs is always refused (S402: after a chain of local providers raises its
   versions, re-adding the middle provider refreshes the consumer).
2. Replace `<dir>/wit/deps/<provider slug>/` with a copy of the top-level
   `.wit` files of `<provider>/wit/`.
3. Copy each entry of step 1 that does not exist yet, and replace each one that
   step 1 found differing and not named by `deps.json`.
4. Read `deps.json` (absent means empty), set `mods:<slug>` to `publisher`,
   and write it (4.3).

Preflight reads `deps.json` and checks the resulting member limit before any
write. Copy and comparison select regular `.wit` files; unrelated files
are ignored as in 4.7. Consumer destination ancestors must be directories
without symbolic links. Conflicts use `provider` at `wit/deps/E`; path
violations use `path`. I/O failures may leave completed copies in place.

Every read and write goes through the no-follow handles of 6.4. Preflight opens the consumer's
`wit/deps` once (creating `wit` and `wit/deps` when absent) and `wit/deps/<slug>` when present;
all later writes are relative to those handles, a link inside the old slug folder is unlinked and
never followed, and a link swapped in after the checks is never written through. `deps.json` is
written as in 4.3: the temporary file is created with `create_new` and renamed over `deps.json`,
so a link at either name is replaced, never followed.

A name created, removed or replaced between preflight and write (EEXIST or ENOENT from `mkdirat`,
`openat`, `unlinkat` or a listing) is `ModError::Invalid`, rule `path`, `changed while the mod was
read; read it again` at the path relative to the mod, never `ModError::Io` with raw OS text. A
listed `.wit` that changed before it is read is rule `path`, never rule `limit`: a directory is
`expected a regular file, found a directory`; a FIFO, socket or device the special-file cause of
4.7; a link the link cause of 4.7; gone, or below a part that is no longer a directory, the
`changed` cause at that part.

`provider_copy_version(dir, slug)` gives the version of the package that the
top-level `.wit` files of `<dir>/wit/deps/<slug>/` declare, read through the same handles and
parsed by `wit-parser` as in step 1 (depth-checked, panic-guarded), never from a text line, so a
comment or a nested package cannot change it. It is `None` when the folder is absent, does not
parse, or declares another package than `mods:<slug>`. It does not read the consumer's world, so
it works when a stale copy makes `Mod::read` fail (dev 9.7.1 step 2, `publish.provider_version`).
`wit_package_name(dir, relative)` is the same parse for any folder: `Some("<namespace>:<name>")` of
the package its top-level `.wit` files declare, `None` when the folder is absent, a link, or does
not parse. dev decides with it whether a `wit/deps/<E>` is a generated mod slot (dev 10.3.1).

#### 4.8.1 Materialized release inputs (S425)

Realises: F-BUILD-5.

Dev passes pkg a staging directory: a copy of the maker's mod without generated inputs (no
`deps.json`, no `wit/deps/` of selected providers), and the verified provider folders. Pkg obtains
each provider's WIT package from its verified mod folder using the 4.7 and 4.8 path and parse
rules, checks embedded mod dependency snapshots against the verified selected WIT, and refuses
conflicting bytes in one WIT slot. The check of the staged world against the distribution's host
WIT is the one `Mod::read` and `pack` make on the finished stage. Dist establishes the
verification of provider artifacts. Pkg owns parsing, validation and packing the staged folder.
The dev lock is a maker file. Packages carry the materialized WIT and `deps.json` so the wire
format, release body and installed-reader contract remain as in sections 6 and 7.

```rust
pub fn materialize_inputs(stage: &Path, direct: &[(&Mod, PublisherKey)],
                          closure: &[&Mod], host_wit: &str) -> Result<(), ModError>
```

`closure` is every selected provider, the direct ones included, each read from its verified
unpacked package folder; `direct` entries are also in `closure` (one that is not: rule `provider`,
file `deps.json`). `stage` is a copy of the maker's mod without generated inputs. The function
does not read the stage's world. Every read and write goes through the no-follow handles of 6.4,
and the `.wit` and path rules of 4.7 and 4.8 apply to providers and stage alike. All checks run
before the first write; a refusal leaves the stage unchanged. Rule `provider` unless stated:

1. More than 32 packages in `closure`: rule `limit`, file `wit/deps`.
2. The `deps.json` of the selected providers, among themselves, has a dependency cycle: message
   names it as `a -> b -> a` (file `deps.json`).
3. For each entry `E` of a provider's own `wit/deps/` (as in 4.8): `watane-host` must be the one
   file `host.wit` equal to `host_wit`; a mod package `mods:E` must be a selected provider
   whose top-level `.wit` files equal the snapshot, and one that is not selected is refused with
   a message naming `E` as missing from the selected providers; any other (non-mod) entry is kept
   as its bytes. A difference is refused at `wit/deps/E`.
4. The slots to write are `wit/deps/<slug>` (the top-level `.wit` files of each selected provider),
   `wit/deps/watane-host/host.wit` (`host_wit`) and each non-mod snapshot. Two different byte sets
   for one slot, between providers or against a slot the stage already holds, are refused at
   `wit/deps/<slot>`; equal bytes in the stage are kept as they are.
5. Then the missing slots are written, and `deps.json` is replaced by one naming each `direct`
   provider with its publisher key (4.3); the stage's own `deps.json` is not read.

### 4.9 `Mod::check_component`

Needed only when the mod has a logic part; otherwise it returns `Ok`.

1. `logic.wasm` exists, is a regular file, and is at most 64 MiB.
2. The bytes start with the WebAssembly component header
   (`00 61 73 6d 0d 00 01 00`), and
   `wit_parser::decoding::decode(bytes)` inside `catch_unwind` gives
   `DecodedWasm::Component(resolve, world)`. Anything else: "logic.wasm is
   not a WebAssembly component".
3. Each import of that world is an interface whose name is an import of
   the mod's world, or an interface of a base WASI package
   (`wasi:{cli,clocks,filesystem,io,random,sockets}` at `0.2.x`, any
   interface; the exact `0.3.0` list of 4.5). Any other import, a function import or a plain name: "logic.wasm
   imports `<name>`, which wit/world.wit does not declare".
   > `wasi:http@0.3` is an import of the mod's world under `Http` grants; `watane:workflow@0.1.0` is a Call import under its provider grant.
4. The set of export names equals the set of export names of the mod's
   world. Each difference is one violation.
5. Every export comes from one instance (4.7, One instance).
6. For an async-model component, the decoded async import and export ABI
   agrees with the declared WIT. A nested-call caller has no synchronous
   callable export (4.7, Nested calls in the async model). A decoded component
   whose imports or exports select the async model is refused with rule
   `component` when its declared or decoded world carries a 0.1.0 agent
   import or a 0.1.0 sink export, even when the async trigger is an undeclared
   base WASI 0.3 import. The async-model trigger includes `wasi:http/*@0.3.x`.

## 5. Grants, providers and the version rule

### 5.1 Types

```rust
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Provider { pub slug: Slug, pub publisher: Option<PublisherKey> }   // None = local

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", try_from = "RawGrant")]
pub enum Grant {
    Storage,
    Http { host: HttpHost },
    Call { interface: InterfaceName, provider: Provider },
    Subscribe { interface: InterfaceName, provider: Provider },
    Manage,                                       // step 10 (W35): import watane:host/manage
    ClaudeCode,                                   // step 11 (W38): import watane:host/claude-code
    ClaudeCodeShell,                              // step 11 (W38): import watane:host/claude-code-shell
    FollowedKeys,                                 // P16: import watane:host/followed-keys
    IdentitySign,                                 // P17: import watane:host/identity-sign
    PickedFolder,                                 // P16: import watane:host/picked-folder
    FollowedRead,                                 // P21: import watane:host/followed-read
    Env { prefix: String },                       // P22: import watane:host/env with [env]
    HttpAny,                                      // S481: [http] any_host = true, wasi:http@0.3 only
}
```

- Invariant of `Call` and `Subscribe`: `interface.namespace() == "mods"`
  and `interface.package() == provider.slug`; a `Call` may also have the interface
  `watane:workflow/workflow@0.1.0` with any provider (4.5). `Deserialize` checks it
  (through a private `RawGrant`, whose `rename_all` is the same).
- Order: `Storage`, `Http`, `Call`, `Subscribe`, `Manage`, `ClaudeCode`,
  `ClaudeCodeShell`, `FollowedKeys`, `IdentitySign`, `PickedFolder`, `FollowedRead`, `Env`, `HttpAny`; then host or interface text; then publisher, with local
  first. `HttpAny` is appended, so every grant list that
  a release of an earlier step carries keeps its order and its bytes.
- JSON form, one per kind:
  `{"kind":"storage"}`,
  `{"kind":"http","host":"api.openlibrary.org"}`,
  `{"kind":"call","interface":"mods:reading-list/books@0.1.0","provider":{"slug":"reading-list","publisher":null}}`,
  `{"kind":"subscribe","interface":"mods:reading-list/events@0.1.0","provider":{"slug":"reading-list","publisher":"yryo…yryo"}}`,
  `{"kind":"manage"}` (step 10),
  `{"kind":"claude-code"}` and `{"kind":"claude-code-shell"}` (step 11; the
  serde attribute is `rename_all = "kebab-case"`, which gives the older kinds
  the same text as `lowercase` did and these two their hyphen).
- P16 folder JSON form: `{"kind":"picked-folder"}`. `PickedFolder` is derived only from the WIT import, with no mod.toml path or field.
- P16 JSON form: `{"kind":"followed-keys"}`. The existing `Http { host }` JSON stays unchanged.
- P17 JSON form: `{"kind":"identity-sign"}`.
- P21 JSON form: `{"kind":"followed-read"}`; its text and `GrantLine.key` are `followed-read`.
- P22 JSON form: `{"kind":"env","prefix":"WATANE_VAULT_"}`; its text, optional mark and `GrantLine.key` are `env WATANE_VAULT_`.
- S481 JSON form: `{"kind":"http-any"}`; its text, optional mark and `GrantLine.key` are `http-any`. It is separate from `Http`, not a wildcard host.
- Text form (`Display`, for logs and errors, not consent words):
  `storage`, `http <host>`, `call <interface> from <provider>`,
  `subscribe <interface> from <provider>`, `manage` (step 10), `claude-code` and
  `claude-code-shell` (step 11), `followed-keys` (P16), `identity-sign` (P17), `picked-folder` (P16), and `followed-read` (P21), `env <prefix>` (P22), and `http-any` (S481).
- `Grant::optional_mark(&self) -> String` gives the 4.2 optional-mark key; for `Call` and `Subscribe` it drops publisher and interface version, and for other grants it uses the stable 5.1 text. Host and app call this one rule.
- (step 4) `Grant::same_authority(&self, other) -> bool`: equal after
  removing the `@<version>` of the interface. `host` uses it for F-INST-7.
- P22 `same_consent(old: (&Grant, Option<&str>), new: (&Grant, Option<&str>)) -> bool` is `old.0.same_authority(new.0)` and equal scope bytes (both absent counts equal). For non-Call grants the scope is always absent. A Call version bump with unchanged scope retains consent; a changed scope or provider asks again. All plan, commit, app confirmation, manager and configuration carry-over sites use this rule. The scope lookup uses the unversioned Call key from 4.2.

```rust
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Requirement { pub provider: Provider, pub version: Version }
impl Requirement {
    /// Same slug, same publisher (both local, or equal keys), and compatible(&self.version, version).
    pub fn satisfied_by(&self, provider: &Provider, version: &Version) -> bool;
}
```

`Mod::requires()` gives one `Requirement` for each provider slug in calls
and subscriptions, with the version of `mods:<slug>` in `wit/deps/`, sorted
by provider.

### 5.2 The version rule

`compatible(wanted, offered)`:
- if `wanted.major >= 1`: `offered.major == wanted.major` and `offered >= wanted`;
- if `wanted.major == 0`: `offered.major == 0`, `offered.minor == wanted.minor` and `offered.patch >= wanted.patch`.

`InterfaceName::satisfied_by(&self, offered)`: same namespace, package and
interface, and `compatible(self.version(), offered.version())`.
An outlet may add functions in a compatible version. Existing subscribers keep
their links and hear the functions they export; a new function they do not
export is left undelivered and logged by the host (host 9.2).

| wanted | offered | compatible |
|---|---|---|
| 1.2.0 | 1.2.0 | yes |
| 1.2.0 | 1.3.5 | yes |
| 1.2.0 | 1.1.9 | no |
| 1.2.0 | 2.0.0 | no |
| 0.1.0 | 0.1.7 | yes |
| 0.1.3 | 0.1.2 | no |
| 0.1.0 | 0.2.0 | no |
| 0.1.0 | 1.0.0 | no |
| 0.0.1 | 0.0.2 | yes |

## 6. The package

### 6.1 Content

| Path | Class | When |
|---|---|---|
| `mod.toml` | mod | always |
| `deps.json` | mod | when it exists |
| `wit/<s>.wit`, `wit/deps/<s>.wit`, `wit/deps/<s>/<s>.wit` | mod | always |
| `logic.wasm` | mod | when the mod has a logic part |
| `ui/<path>` | mod | when the mod has a page |
| `logic/Cargo.toml`, `logic/Cargo.lock`, `logic/src/<path>` | source | `include_source` and the file exists |
| `tests/<path>` | source | `include_source` |

A decoded package may hold only these paths. `has_source()` is true when
it holds a path of class source. Hidden regular files and directory contents
are omitted; hidden directories are still walked for links at every depth.

### 6.2 Paths

```text
path    = segment *15("/" segment)      ; 1..=255 bytes in all
segment = first *127rest                ; 1..=128 bytes
first   = ALPHA / DIGIT / "_" / "-"
rest    = ALPHA / DIGIT / "_" / "-" / "."
```

Also refused: two paths equal after ASCII lowercase (macOS file systems
ignore case); a path that is also the parent directory of another path.

Every platform also refuses Windows device names in any segment. Compare
the part before the first dot without regard to ASCII case. Reserved names
are `CON`, `PRN`, `AUX`, `NUL`, `COM1` through `COM9`, and
`LPT1` through `LPT9`. A package published before this rule (S112) with such a
segment no longer decodes (`PackageError::Path`); no compatibility is owed
before 1.0, so its publisher republishes without the name.

### 6.3 Byte format

All integers are big-endian.

| Offset | Size | Field |
|---|---|---|
| 0 | 8 | magic `57 41 54 41 4E 45 50 4B` (`WATANEPK`) |
| 8 | 1 | format `01` |
| 9 | 4 | `count` (u32), 1..=4096 |
| 13 | … | `count` records |

Record: `path_len` (u16, 1..=255), `path` (`path_len` bytes, 6.2),
`size` (u32), `data` (`size` bytes). Records are in strictly ascending
byte order of `path`. Nothing follows the last record. The whole package
is at most `MAX_PACKAGE_BYTES` = 67 108 864 bytes (64 MiB). There is no
compression, no time, no owner and no mode, so equal files give equal
bytes, and the unpacked size is never larger than the package.

Count 0 is `PackageError::Format`; count above 4096 is
`PackageError::TooManyFiles` (`too many files; the limit is 4096`), in both
pack and decode. The package id is `blake3(all bytes)`.

### 6.4 Pack, decode and unpack

`pack(dir, include_source)`:
1. Walk the paths of 6.1 using no-follow metadata. Skip each entry whose
   name starts with `.` only after checking it and every descendant for
   symbolic links. Hidden regular content is omitted; links under hidden
   directories (including nested hidden directories under `ui/` and `wit/`)
   are `Symlink` with the full relative path, before mod validation. A hidden
   name that vanishes while being walked is skipped (4.7). Refuse a symbolic link (`PackageError::Symlink`),
   anything that is not a regular file or a directory, and a name outside
   6.2 (`PackageError::Path`). Never walk outside these paths, so
   `logic/target/`, root `.git/` and root `.cargo/` are never read.
2. `Mod::read(dir)?` and `check_component()?`. The path walk comes first
   so selected links and special files are refused as package errors before
   any mod parser or file read can reach them.
3. Sort, check 6.2 and the limits, write the bytes of 6.3. Stop when the
   size passes the limit. The private opener shared with `folder.rs` returns
   an I/O result plus the relative prefix that failed. Open the caller's
   mod root normally (it may itself be a link, e.g. `/tmp` on macOS).
   On Unix, walk every part below it with safe `rustix::fs::openat`,
   `NOFOLLOW | RDONLY | CLOEXEC`, plus `DIRECTORY` for middle parts and
   `NONBLOCK` for the last part. Map `ELOOP` and `EMLINK` to `Symlink`;
   when `DIRECTORY` reports `ENOTDIR`, use no-follow `statat` relative to
   the open parent to distinguish a link. Name the prefix through the link,
   e.g. `wit/deps/x`. Non-directory middle parts and non-regular final
   handles give `Path`; FIFOs never block. Check size/type and read through
   the same final handle. Non-Unix uses a plain open and handle metadata.

4. Return `Package::from_bytes` of the result, so pack only gives what
   decode accepts.

`Package::from_bytes(bytes)`: check the length against the limit first,
then the header, then each record. Compare each declared length with the
bytes that remain before using it. Keep offsets into the input; allocate
nothing in proportion to a declared size. Refusals are `TooLarge`,
`TooManyFiles`, `Format` or `Path`, naming the actual cause.

`Package::unpack(dest)`:
1. The parent of `dest` exists. Create `dest` with `create_dir` (mode
   0755); if it exists, `PackageError::DestExists` and nothing changes.
2. For each file in order: create the missing parent directories with
   `create_dir` (0755), then the file with `create_new(true)` (0644), and
   write it.
3. `Mod::read(dest)?` and `check_component()?`.
4. On any error after step 1, attempt to remove `dest` and return the
   original unpack error even if cleanup also fails. Successful cleanup
   leaves no destination; a cleanup failure can leave partial output.

Every walk of the mod folder (`Mod::read` and pack) opens directories through the shared no-follow
walk and lists and stats entries relative to the open directory handle, never by a path string
below the root (S46). The write helpers of `open.rs` act relative to an open directory: `mkdirat`
(mode 0755), `openat` with `CREAT | EXCL | NOFOLLOW` (mode 0644) and `unlinkat` (with `REMOVEDIR`
for a directory); `add_provider` is the only writer (S57). An entry listed and then gone or
replaced when opened is the `changed while the mod was read` violation of 4.7. In `pack` each
gives a `PackageError::Path` at that path. An entry gone during listing, stat or open has the reason
`changed while the mod was read; read it again`. During enumeration, retain the name of the entry
whose metadata lookup failed. Use the directory entry's file type when available to detect a file
that was replaced with a directory before the size lookup. A directory found in place of a listed
file, during enumeration or on open, gives `expected a regular file, found a directory`, as does a
directory at a file-only path. A FIFO, socket or device gets the special-file reason.
`open::file` tells these apart (`IsADirectory` against `InvalidInput`); `PackageError::Io` is left
for errors that name no such cause.

### 6.5 Example (golden)

The committed folder `tests/fixtures/hello`, packed without source:
- `mod.toml`: `name = "Hello"\nsummary = "Says hello."\n`
- `ui/index.html`: `<p>hello</p>\n`
- `wit/world.wit`: `package mods:hello@0.1.0;\n\nworld hello {}\n`

Bytes (159), hex (line breaks only for reading; this also holds for 7.3):

```text
574154414e45504b0100000003
00086d6f642e746f6d6c00000027
6e616d65203d202248656c6c6f220a73756d6d617279203d2022536179732068656c6c6f2e220a
000d75692f696e6465782e68746d6c0000000d3c703e68656c6c6f3c2f703e0a
000d7769742f776f726c642e7769740000002a
7061636b616765206d6f64733a68656c6c6f40302e312e303b0a0a776f726c642068656c6c6f207b7d0a
```

Package id: `0866e9df433265eaf0d959c589d82f1c2020d5b07faf7a530b012ec9f62ff87b`.
These values were made by an independent Python script and the `blake3`
crate, not by `pkg`.

## 7. The release body

### 7.1 Type

```rust
pub const RELEASE_KIND: &str = "release";    // the kind of the log entry that carries the body
pub const MAX_RELEASE_BYTES: usize = 32_768;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub slug: Slug,
    pub version: Version,
    pub name: String,
    pub summary: String,
    pub package: PackageId,
    pub size: u64,                       // package bytes
    pub source: bool,                    // package.has_source()
    pub offers: Vec<InterfaceName>,      // World::exports, sorted
    pub events: Vec<InterfaceName>,      // World::events, sorted
    pub grants: Vec<Grant>,              // Mod::grants(), sorted; every provider has a publisher
    pub origin: Option<ReleaseRef>,      // mod.toml [origin] (step 5)
    pub optional_grants: Vec<String>,    // 4.2 mark keys, bytewise sorted; empty for v1
    pub request_scopes: BTreeMap<String, String>, // 4.2 unversioned Call keys; empty for v1/v2
}
```

The publisher is not in the body: it is the channel of the `log` entry.

### 7.2 Encoding

Deterministic CBOR (RFC 8949 §4.2.1: shortest heads, definite lengths),
written with `minicbor::Encoder` on a `Vec<u8>`:

```text
release = [ 1, slug: tstr, version: tstr, name: tstr, summary: tstr,
            package: bstr .size 32, size: uint, source: bool,
            offers: [* tstr], events: [* tstr], grants: [* grant],
            origin: null / [publisher: bstr .size 32, slug: tstr, version: tstr] ]
        / [ 2, slug: tstr, version: tstr, name: tstr, summary: tstr,
            package: bstr .size 32, size: uint, source: bool,
            offers: [* tstr], events: [* tstr], grants: [* grant],
            origin: null / [publisher: bstr .size 32, slug: tstr, version: tstr],
            optional_grants: [+ tstr] ]
        / [ 3, slug: tstr, version: tstr, name: tstr, summary: tstr,
            package: bstr .size 32, size: uint, source: bool,
            offers: [* tstr], events: [* tstr], grants: [* grant],
            origin: null / [publisher: bstr .size 32, slug: tstr, version: tstr],
            optional_grants: [* tstr],
            request_scopes: [* [call-key: tstr, scope: tstr]] ]
grant   = [0] / [1, host: tstr]
        / [2, interface: tstr, publisher: bstr .size 32 / null]
        / [2, "watane:workflow/workflow@0.1.0", publisher: bstr .size 32, provider-slug: tstr]
        / [3, interface: tstr, publisher: bstr .size 32 / null]
        / [4]                                    ; step 10: Manage
        / [5]                                    ; step 11: ClaudeCode
        / [6]                                    ; step 11: ClaudeCodeShell
        / [7]                                    ; P16: FollowedKeys
        / [8]                                    ; P17: IdentitySign
        / [9]                                    ; P16: PickedFolder; [8] is P17 IdentitySign
        / [10]                                   ; P21: FollowedRead
        / [11, prefix: tstr]                     ; P22: Env
        / [12]                                   ; S481: HttpAny
```

`Release::decode(bytes)` refuses: more than `MAX_RELEASE_BYTES`; anything
but an array of 12 with first item `1`, 13 with `2`, or 14 with `3`; a value that breaks its type in
section 3 or 4.2; `offers`, `events` or `grants` not strictly ascending; an
offer or event whose package is not `mods:<slug>@<version>` of the
release, except the exact offer `watane:workflow/workflow@0.1.0`; a grant whose interface is not `mods:` of another slug, except a four-item Call grant for exactly `watane:workflow/workflow@0.1.0` with an explicit provider slug; a `null`
publisher in a grant (`ReleaseError::LocalProvider`); more than 32 offers,
32 events or 90 grants for v3 (89 for v1/v2: 1 storage, 16 named hosts, 1 any-host, 32 calls, 32
subscriptions, 1 manage, 1 each of `ClaudeCode` and `ClaudeCodeShell`,
1 `FollowedKeys`, 1 `IdentitySign`, 1 `PickedFolder`, 1 `FollowedRead` and 1 `Env`); bytes that differ from `encode` of the result
(`ReleaseError::NotCanonical`, which also covers trailing bytes,
indefinite lengths and long heads). Version 1 has no optional marks. Version 2 requires a nonempty `optional_grants` array of at most 89 bytewise strictly ascending mark keys, each matching exactly one grant of that release under 4.2; empty marks must use version 1. Readers before version 2 reject it. A mark mismatch between release and package is `Mismatch { field: "optional_grants" }`. Version 3 permits at most 90 optional marks, may have none, and is required when Env or a scope exists; v3 with neither is `NotCanonical`. Scope pairs must be bytewise strictly ascending and unique, use the unversioned key of a Call grant of this release, satisfy 4.2 size and character rules, and match the package; otherwise decode refuses (or `Mismatch { field: "request_scopes" }` at `check`). Env prefixes obey 4.2 and host 6.15, including protected-prefix overlap refusal. V1 and v2 have no scopes and no Env; their encoding is unchanged.

A workflow Call is `[2, "watane:workflow/workflow@0.1.0", publisher, provider-slug]` in every release version; only that exact interface can use four fields. The provider slug is explicit because the interface package is `watane:workflow`, not the mod slug. Existing three-field grants and their bytes remain unchanged. A workflow export may appear in `offers` as that exact interface.

`Release::new(m, package)`: build the fields from `m` and `package`; refuse
a local provider (`LocalProvider { slug }`). `new` emits version 3 when Env or scopes exist, else version 1 when marks are empty and version 2 otherwise. It checks the encoded length against `MAX_RELEASE_BYTES` and returns `ReleaseError::TooLarge { size }` rather than emitting a release its decoder would refuse. The current 16 KiB `mod.toml` limit also bounds the mark list, but does not itself prove a 32 KiB release bound.

`Release::check(&self, m, package)`: `Release::new(m, package)?` must equal
`self`; else `Mismatch { field }` with the first differing field in the
order of 7.1.

A malformed release body is reported as `<field>: expected <what>, found <what was there>`; the
top-level array has no field prefix, since the error already reads `bad release body:` (S46). When the bytes end inside a value whose type was already read, `found` says so (`a text string cut short by the end of input`); when nothing was there it stays `end of input`.

### 7.3 Example (golden)

The release of the committed `tests/fixtures/hello` (6.5):
`[1, "hello", "0.1.0", "Hello", "Says hello.", h'0866e9df…f62ff87b', 159, false, [], [], [], null]`,
73 bytes:

```text
8c016568656c6c6f65302e312e306548656c6c6f6b536179732068656c6c6f2e5820
0866e9df433265eaf0d959c589d82f1c2020d5b07faf7a530b012ec9f62ff87b
189ff4808080f6
```

Grants `[storage, http api.openlibrary.org, call mods:reading-list/books@0.1.0
from K/reading-list, subscribe mods:reading-list/events@0.1.0 from
K/reading-list]` with K = 32 × `0x01`:

```text
8481008201736170692e6f70656e6c6962726172792e6f7267
8302781d6d6f64733a72656164696e672d6c6973742f626f6f6b7340302e312e30
58200101010101010101010101010101010101010101010101010101010101010101
8303781e6d6f64733a72656164696e672d6c6973742f6576656e747340302e312e30
58200101010101010101010101010101010101010101010101010101010101010101
```

Step 10: the grants `[storage, manage]` encode as `82 8100 8104`
(`828100 8104` without spaces: an array of 2, `[0]`, `[4]`).

Step 11: the grants `[storage, claude-code, claude-code-shell]` encode as
`83 8100 8105 8106` (an array of 3, `[0]`, `[5]`, `[6]`), and `[manage,
claude-code]` as `82 8104 8105`. A release body without these two grants
keeps its bytes, and the body format stays `1`: every golden byte above is
unchanged. A home built before step 11 refuses a release that holds `[5]`
or `[6]` as a bad release body, as it does for `[4]` before step 10 (question
20); its installer cannot run the mod either.

Origin `K/reading-list@0.1.0`:
`835820` + 32 × `01` + `6c72656164696e672d6c69737465302e312e30`.
These were made by a hand-written CBOR encoder in Python.

A hand-encoded v2 example uses the section 7.3 hello fields, one `[0]` storage grant and `optional_grants = ["storage"]`. This illustrates the wire form; it is not the committed hello package's release because that package requests no storage. Its bytes (hex) are:

```text
8d026568656c6c6f65302e312e306548656c6c6f6b536179732068656c6c6f2e5820
0866e9df433265eaf0d959c589d82f1c2020d5b07faf7a530b012ec9f62ff87b
189ff48080818100f6816773746f72616765
```

The first `8d` is 13 items and the first value `02` selects v2. An independent minimal Python CBOR encoder of the stated fields produced the same 84 bytes. The section 7.3 v1 golden remains byte-identical.

## 8. Public API

All items are re-exported at the crate root.

```rust
// names.rs: section 3
pub struct Slug(String);            pub fn as_str(&self) -> &str;
pub struct Version { pub major: u64, pub minor: u64, pub patch: u64 }
pub fn compatible(wanted: &Version, offered: &Version) -> bool;
pub struct InterfaceName(String);
impl InterfaceName {
    pub fn namespace(&self) -> &str;  pub fn package(&self) -> &str;
    pub fn interface(&self) -> &str;  pub fn version(&self) -> Version;
    pub fn satisfied_by(&self, offered: &InterfaceName) -> bool;
}
pub struct HttpHost(String);        pub fn as_str(&self) -> &str;
pub struct PublisherKey([u8; 32]);  pub fn from_bytes(b: [u8; 32]) -> Self;  pub fn as_bytes(&self) -> &[u8; 32];
pub struct PackageId([u8; 32]);     pub fn of(bytes: &[u8]) -> Self;  pub fn from_bytes(b: [u8; 32]) -> Self;  pub fn as_bytes(&self) -> &[u8; 32];
pub struct ReleaseRef { pub publisher: PublisherKey, pub slug: Slug, pub version: Version }
#[derive(Debug, thiserror::Error)] #[error("invalid {kind} `{text}`: {reason}")]
pub struct NameError { pub kind: &'static str, pub text: String, pub reason: &'static str }  // text cut to 80 chars

// grant.rs: section 5
impl Grant { pub fn optional_mark(&self) -> String; } // 4.2, 5.1
pub struct Provider { .. }  pub enum Grant { .. }  pub struct Requirement { .. }

// folder.rs, world.rs, component.rs, deps.rs: section 4
#[derive(Clone, Debug)]
pub struct Mod { /* private */ }
impl Mod {
    pub fn read(dir: &Path) -> Result<Mod, ModError>;
    pub fn check_component(&self) -> Result<(), ModError>;
    pub fn dir(&self) -> &Path;
    pub fn slug(&self) -> &Slug;
    pub fn version(&self) -> &Version;
    pub fn name(&self) -> &str;
    pub fn summary(&self) -> &str;
    pub fn http_hosts(&self) -> &[HttpHost];       // sorted
    pub fn origin(&self) -> Option<&ReleaseRef>;
    pub fn optional_grants(&self) -> &[String]; // 4.2
    pub fn object_methods_without_gone(&self) -> &[String]; // 4.7, sorted display names
    pub fn repository(&self) -> Option<&str>;        // step 6, 4.2
    pub fn main(&self) -> bool;                      // W36, 4.2
    pub fn judge(&self) -> bool;                     // S241, 4.2
    pub fn deps(&self) -> &Deps;
    pub fn world(&self) -> &World;
    pub fn page(&self) -> Option<PathBuf>;        // <dir>/ui
    pub fn logic(&self) -> Option<PathBuf>;       // <dir>/logic.wasm (may be unbuilt)
    pub fn grants(&self) -> Vec<Grant>;
    pub fn requires(&self) -> Vec<Requirement>;
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct World {                                // each list sorted, no duplicates
    pub exports: Vec<InterfaceName>,
    pub events: Vec<InterfaceName>,
    pub collects: Vec<InterfaceName>,             // step 9: the outlets of `events` with a collect (4.5)
    pub calls: Vec<InterfaceName>,
    pub subscriptions: Vec<InterfaceName>,
    pub host_exports: Vec<InterfaceName>,         // step 11: stream-sink, stream-producer, timer-sink (4.5)
    pub storage: bool,
    pub http: bool,                               // imports 0.1.0 https-stream, 0.2.0 accounts or wasi:http@0.3
    pub manage: bool,                             // step 10: imports watane:host/manage (4.5)
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Deps(/* BTreeMap<Slug, Option<PublisherKey>> */);
impl Deps {
    pub fn read(dir: &Path) -> Result<Deps, ModError>;
    pub fn write(&self, dir: &Path) -> Result<(), ModError>;
    pub fn get(&self, slug: &Slug) -> Option<Option<&PublisherKey>>;
    pub fn set(&mut self, slug: Slug, publisher: Option<PublisherKey>);
    pub fn remove(&mut self, slug: &Slug) -> bool;
    pub fn iter(&self) -> impl Iterator<Item = (&Slug, Option<&PublisherKey>)>;
}
pub fn add_provider(dir: &Path, provider: &Mod, publisher: Option<PublisherKey>) -> Result<(), ModError>;
pub fn materialize_inputs(stage: &Path, direct: &[(&Mod, PublisherKey)], closure: &[&Mod], host_wit: &str) -> Result<(), ModError>; // 4.8.1
pub fn provider_copy_version(dir: &Path, slug: &Slug) -> Option<Version>;   // 4.8
pub fn wit_package_name(dir: &Path, relative: &str) -> Option<String>;       // 4.8

#[derive(Debug, thiserror::Error)]
pub enum ModError {
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, #[source] source: std::io::Error },
    #[error("the mod breaks {} rule(s): {}", .0.len(), list(.0))]   // "[rule] file: message; …"
    Invalid(Vec<Violation>),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Violation { pub rule: Rule, pub file: String, pub message: String }   // file relative to the mod folder
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)] #[serde(rename_all = "kebab-case")]
pub enum Rule { Path, Limit, ModToml, DepsJson, Wit, Import, Export, Provider, Http, Parts, Component }

// package.rs: section 6
pub const MAX_PACKAGE_BYTES: u64 = 67_108_864;
pub fn pack(dir: &Path, include_source: bool) -> Result<Package, PackageError>;
#[derive(Clone, Debug)]
pub struct Package { /* bytes, offsets, cached id */ }
impl Package {
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Package, PackageError>;
    pub fn id(&self) -> PackageId;
    pub fn as_bytes(&self) -> &[u8];
    pub fn into_bytes(self) -> Vec<u8>;
    pub fn len(&self) -> u64;
    pub fn paths(&self) -> impl Iterator<Item = &str>;
    pub fn file(&self, path: &str) -> Option<&[u8]>;
    pub fn has_source(&self) -> bool;
    pub fn unpack(&self, dest: &Path) -> Result<Mod, PackageError>;
}
#[derive(Debug, thiserror::Error)]
pub enum PackageError {
    #[error("the package is {size} bytes; the limit is 67108864")] TooLarge { size: u64 },
    #[error("too many files; the limit is 4096")] TooManyFiles,
    #[error("bad package format: {0}")] Format(String),
    #[error("path `{}` is not allowed: {reason}", path.escape_debug())] Path { path: String, reason: &'static str },
    #[error("`{}`: {}", path.escape_debug(), refusal::link(path) /* 4.7 */)] Symlink { path: String },
    #[error("{} exists already", path.display())] DestExists { path: PathBuf },
    #[error("{}: {source}", path.display())] Io { path: PathBuf, #[source] source: std::io::Error },
    #[error(transparent)] Mod(#[from] ModError),
}

// release.rs: section 7
impl Release {
    pub fn new(m: &Mod, package: &Package) -> Result<Release, ReleaseError>;
    pub fn encode(&self) -> Vec<u8>;
    pub fn decode(bytes: &[u8]) -> Result<Release, ReleaseError>;
    pub fn check(&self, m: &Mod, package: &Package) -> Result<(), ReleaseError>;
}
#[derive(Debug, thiserror::Error)]
pub enum ReleaseError {
    #[error("the mod depends on the local provider {slug}; publish it first")] LocalProvider { slug: Slug },
    #[error("bad release body: {0}")] Malformed(String),
    #[error("the release body is not in canonical form")] NotCanonical,
    #[error("the release body is {size} bytes; the limit is 32768")] TooLarge { size: usize },
    #[error("the release and the package differ in `{field}`")] Mismatch { field: &'static str },
}
```

`Malformed` adds the context `bad release body:` once. Its cause does
not repeat that context: empty input displays `bad release body: end of
input bytes`; truncation keeps its field and end-of-input cause. Name
errors similarly avoid `slug: invalid slug` and `version: invalid version`,
while preserving any distinct enclosing field context.

## 9. Example folders (fixtures for J2)

`reading-list` (`deps.json` absent):

```toml
name = "Reading list"
summary = "Keep a list of books to read."
```

```wit
package mods:reading-list@0.1.0;

interface books {
  add: func(title: string) -> result<_, string>;
  all: func() -> list<string>;
}

interface events {
  added: func(title: string);
}

world reading-list {
  import watane:host/state@0.1.0;
  import watane:host/caller@0.1.0;
  import events;
  export books;
}
```

Plus `wit/deps/watane-host/host.wit` (the WIT of spec §4), `ui/index.html`,
and `logic.wasm` (for tests: made with `wit-component` from this world).

`recommendations`: `name = "Recommendations"`, `summary = "Suggest the next
book."`, `deps.json` = `{\n  "mods:reading-list": null\n}\n`, the copies
`wit/deps/reading-list/world.wit` and `wit/deps/watane-host/host.wit`,
`logic.wasm` (made the same way), and:

```wit
package mods:recommendations@0.1.0;

interface suggest {
  next: func() -> option<string>;
}

world recommendations {
  import watane:host/state@0.1.0;
  import mods:reading-list/books@0.1.0;
  export mods:reading-list/events@0.1.0;
  export suggest;
}
```

## 10. Security properties

| Property | Enforced by |
|---|---|
| Grants come only from the world (W2) | `Mod::grants` reads only the world, `deps.json`, named `[http] hosts` and `[http] any_host`; no other input exists. |
| A logic part cannot use an undeclared import | `check_component` (4.9) runs in `pack` and in `unpack`, so every installed and every published logic part passed it. |
| A provider is pinned by publisher (W14) | `Call` and `Subscribe` carry the publisher from `deps.json`; `Requirement::satisfied_by` compares it; `Release` refuses a local provider. |
| No path traversal | path grammar (6.2) in pack and decode, before any write; `unpack` writes only below a directory it has just created, with `create_new`. |
| No overwrite through case or file/directory clashes | the lowercase and parent checks of 6.2. |
| No size bomb | no compression; the length limit is checked first; each declared size is compared with the remaining input; `.wit`, `mod.toml`, `deps.json` and release limits are checked before parsing; WIT nesting ≤ 32. |
| A malformed input cannot stop the host | the WIT parser and the component decoder run inside `catch_unwind`; every refusal is a value, never a panic. The `wit` message escapes control and invisible characters of the source, the set of 4 step 2 (default-ignorable, format, Hangul fillers, line separators). Malformed release errors name context and cause once. `Path` and `Symlink` display paths with `str::escape_debug`, preserving raw path fields without emitting control characters; an unpack error survives cleanup failure. |
| No secret leaves through a package | only the paths of 6.1; hidden directory descendants checked for links before omission; symbolic links refused; every mod and pack content read and every `add_provider` read and write uses the shared all-components no-follow walk and same-handle checks of 6.4 on Unix; WIT resolves checked bytes without reopening; private state lives in the home, never in a mod folder. |
| One meaning, one byte string | canonical package bytes (6.3) and canonical release CBOR (7.2) with decode-then-re-encode; so one id and one signature per meaning. |
| A package matches its release | `Release::check` re-derives the body from the unpacked mod and compares every field. |
| The two Claude Code grants are never implied (W38) | only an import of `watane:host/claude-code` gives `ClaudeCode` and only an import of `claude-code-shell` gives `ClaudeCodeShell` (4.5); no other import, no `mod.toml` key and no provider gives either, so the plan, the manager and F-INST-7's "no new grant" check see each one as a grant of its own. A release that left them out would make that check blind, so they are in the body (7.2). |
| An interface of the agent layer is never a stand-in for network access (W39) | `https-stream` gives only the `Http` grants of `[http] hosts` (4.5), and `watane:host/stream-sink`, `stream-producer` and `timer-sink` are the only `watane:host` exports; any other is rule `export`, so a mod cannot export an interface that the host would call as something else. |
| `pkg` runs nothing | it only parses; it starts no process and loads no Wasm into a runtime. |

Residual: a fault in `wit-parser` or `wasmparser` (stack overflow is not
caught by `catch_unwind`; the nesting limit reduces it).
On Windows the walk re-resolves paths and has no coverage for links swapped
in by a running program of the same user (spec/TECHNICAL 6, Not protected).

## 11. Test plan

Each test computes its expectation from this file, from hand-written
bytes, or from another tool. None calls the function under test to get its
expected value.

| Test | Checks | Oracle |
|---|---|---|
| `names` | each grammar of section 3: accepted and refused examples; `Display` gives the input back | hand-written tables from section 3 |
| `zbase32` | key text of 32 × `0x00` is 52 × `y`; of 32 × `0x01` is A25; the RFC 8032 key of log §4.1 | Python of this spec; log §4.1 |
| `compatible` | the table of 5.2 | the table |
| `mod_toml`, `deps_json` | schema, limits, unknown keys (A8), canonical write | literal texts |
| `grant_manage` (step 10) | A30: the world of A30 gives `World::manage` true and grants `[storage, manage]`; `{"kind":"manage"}` and the text `manage` both ways; `Manage` sorts after a `Subscribe`; `same_authority(Manage, Manage)`; A31: the release of a mod with `[storage, manage]` encodes its grants as `828100 8104` and decodes back; a release whose grants hold `[4]` before a `[3, ...]` is refused as not ascending | the table of 4.5; literal JSON, text and hex written by hand |
| `followed_read_grant` | import derives `FollowedRead`; JSON, text, order, CBOR `[10]`, v1/v2 89 accepted and 90 refused; `wasi:http@0.2` imports refused with rule `import`; old goldens unchanged | literal WIT, JSON and CBOR |
| `env`, `scope` | env import and table pair, protected-prefix refusal, Env JSON/text/CBOR `[11, prefix]`, v3 now holds up to 90 grants; scope keys and text, exact consent comparison and canonical v3 release | literal WIT, TOML and CBOR |
| `p16_picked_folder::{grant_has_literal_json_and_text, release_tag_nine_round_trips, import_derives_grant_without_a_path_field}` | a temporary WIT import derives `PickedFolder`; JSON/text/order and CBOR `[9]`; release limit is 89 for v1/v2 | literal WIT, JSON and CBOR |
| `followed_keys_grant`, `grant_claude_code::p16_import_requests_followed_keys_only_when_present` | FollowedKeys JSON, text, order and import-derived grant; release tag `[7]` and 89-grant limit for v1/v2 | literal JSON, WIT and CBOR |
| `p17_identity_sign_grant` | Import derives `IdentitySign`, JSON and text `identity-sign`, order after `FollowedKeys`, release tag `[8]`, 89 accepted and 90 refused; old goldens unchanged. A world importing both `manage` and `identity-sign` is refused at `Mod::read` with rule `import`. | literal WIT, JSON and CBOR |
| `grant_claude_code` (step 11) | A32 (each world also with a page and an export of its own, so it has a logic part, 4.6): a world that imports `watane:host/state@0.1.0`, `claude-code@0.1.0` and `claude-session@0.1.0` gives grants exactly `[storage, claude-code]`; one that imports `state`, `claude-code-shell@0.1.0` and `claude-types@0.1.0` gives `[storage, claude-code-shell]`; one that imports `state` and both gives both; `{"kind":"claude-code"}`, `{"kind":"claude-code-shell"}` and the texts `claude-code`, `claude-code-shell` both ways; `ClaudeCode` sorts after `Manage` and before `ClaudeCodeShell`; `same_authority` of each with itself, and not with the other | the table of 4.5; literal JSON and text written by hand |
| `agent_layer_world` (step 11) | A33 (each world with a page and an export of its own, as A32, except where noted): a legacy 0.1.0 world importing `state`, `streams`, `claude-types`, `claude-session`, `agent-tools`, `timers` and `caller` and exporting `stream-sink`, `stream-producer` and `timer-sink` has grants exactly `[storage]` and no `Call`; a legacy world importing `state` and `https-stream` with `[http] hosts = ["api.openai.com"]` has grants `[storage, http api.openai.com]`; the same with no hosts is refused with rule `http`; hosts listed and no HTTP import are refused with rule `http`; a 0.2.0 `accounts` import derives the named `Http` grants, while `wasi:http@0.3.x` derives those and `HttpAny` if declared, with the pairing rules above; `wasi:http@0.2.x` and `@0.4.0` are refused with rule `import`; a `wasi:http@0.3.1` import selects the async model; an export of `watane:host/state@0.1.0` or of `watane:host/timers@0.1.0` is refused with rule `export`; an import of `watane:host/unknown@0.1.0` is refused with rule `import`; a world with no page and no export of its own whose only exports are `stream-sink` and `timer-sink` has `World::host_exports` of those two, a logic part and no `parts` violation, and the same world with no export at all and no page is refused with rule `parts` | the table of 4.5; literal worlds |
| `release_agent_grants` (step 11) | A34: the grants `[storage, claude-code, claude-code-shell]` encode as `83 8100 8105 8106` and decode back; `[manage, claude-code]` as `82 8104 8105`; a body with `[6]` before `[5]` or with `[5]` twice is refused as not ascending; 89 grants are accepted and 90 refused; `release_golden` and the hex of 7.3 are unchanged | hand-written hex |
| `mod_toml_main` (W36) | A28, A29: `main = true` with a page gives `Mod::main()` true; absent gives false; `main = "yes"` and `main = true` without `ui/index.html` give the exact messages of 4.2 | literal texts |
| `mod_toml_judge` (S241) | `judge = true` with `[http] hosts` gives `Mod::judge()` true; absent and `judge = false` give false; `judge = "yes"` and `judge = true` without `[http]` give the exact messages of 4.2, rule `mod-toml`, file `mod.toml`; `release_golden` and every existing golden fixture are unchanged (the release schema has no field for the mark) | literal texts |
| `mod_toml_repository` (step 6) | accepted: `https://github.com/alice/reading-list`, `https://git.example.org:8443/a/b-c.d_e~f%20`, `https://h`, a 256-byte URL; refused, with the exact message of 4.2: `http://github.com/a/b`, `https://user@github.com/a/b`, `https://user:pw@h/x`, `https://`, `https:///a`, a 257-byte URL, `https://h/a b`, `https://h/a?b=c`, `https://h/#x`, a non-string value; `Mod::repository()` gives the text back; a package of a mod with `repository` unpacks and reads it back | literal texts |
| `grants` | A1, A2, A3; ordering of 5.1; JSON forms of 5.1 | the table of 4.5 and the literals of 5.1 |
| `rules` | one fixture for each line of 4.7; `rule` and `file` as expected (A4–A7) | the table of 4.7 |
| `component` | A9, A10, a missing export, an extra export, a core module, `wasi:http/types` without the world import | components made by `wit-component` (`dummy_module`, `embed_component_metadata`, `ComponentEncoder`) from a world written in the test, not from `pkg` |
| `pack_golden` | A11 | hex and id of 6.5 |
| `pack_determinism` | A12 | the other copy |
| `pack_content` | A13, A14, a name with a space, a FIFO | literal path lists |
| `decode_refusals` | A15, A16, bad magic, format `02`, count 0, unsorted, duplicate, trailing byte, short record | bytes built in the test by a raw writer that neither sorts nor checks |
| `unpack` | the files on disk equal the package map; modes 0644 and 0755; A17; A18 | a directory walk compared with a literal map |
| `round_trip` | 200 file sets from a seeded generator: `from_bytes(pack(dir))` gives back each file | the generated map |
| `add_provider` | A20; a conflicting `wit/deps` entry writes nothing | literal files |
| `optional_grants` (S404) | mark absent, one call mark after add/publish/provider version bump, duplicate or unknown mark, v2 encode/decode and hand-made 7.3 vector, v1 bytes unchanged, v2 over-size returns `TooLarge` | hand-made CBOR |
| `release_golden` | A21; `decode` of the hex of 7.3 equals the literal struct; the grant and origin hex of 7.3 | hex of 7.3 |
| `release_refusals` | A22, A23, a `null` publisher, unsorted offers, 13 items with format `1`, format `2` with empty marks or invalid mark keys | hand-edited hex |
| `release_check` | A24 and one case for each field | literal structs |

S22 tests: `ac1_s22_hidden_links` and `ac1_s22_hidden_regular_files_omitted`
check hidden descendant links and byte/id equality; private opener unit test
`ac2_s22_every_part_no_follow` checks linked middle parts, FIFOs and linked
roots; `read_file` unit tests `ac3_s22_checked_handle` and
`ac3_s22_missing_optional_file` preserve diagnostics and optional absence.
`ac4_s22_committed_fixtures_pack` packs both on-disk logic fixtures and
checks the local-provider refusal. Their committed `logic.wasm` files are
produced independently by `dummy_module` → metadata → `ComponentEncoder`;
regenerate with `cargo test -p watane-pkg --test it support::regenerate_fixtures -- --ignored`
(the test is `#[ignore = "regenerates fixtures"]`). Ordinary release tests
copy these committed files without rebuilding. `ac5_s22_disk_hello_golden`
checks the disk fixture against both 6.5's id and 7.3's 73 literal bytes.
`ac6_s22_release_cause_once` and `ac6_s22_other_repeated_contexts` check
non-repeating contexts and the retained cause. All existing golden bytes
and ids remain fixed.

`cargo test` runs all of them; no network, no Wasm runtime, no toolchain
for `wasm32-wasip2`.

## 12. Build plan

`pkg` needs no sibling at any stage, so nothing is faked. Each stage ends
with `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo
fmt --check` green.

| Stage | Build | Done when | Needed by |
|---|---|---|---|
| 1 | `names.rs` (section 3, 5.2) | `names`, `zbase32`, `compatible` pass | all |
| 2 | `meta.rs`, `deps.rs` (read, write), `Violation`, `Rule`, `ModError` | `mod_toml`, `deps_json` pass | dev `check` |
| 3 | `world.rs`, `folder.rs`, `grant.rs` (4.4–4.7, 5.1) | `grants`, `rules` pass | host plan, dev `check` (J1) |
| 4 | `component.rs` (4.9) | `component` passes | dev `test`, host install (J1) |
| 5 | `package.rs` (section 6) | `pack_*`, `decode_refusals`, `unpack`, `round_trip` pass | host preview and install (J1, J2) |
| 6 | `add_provider` (4.8) | `add_provider` passes | dev `add` (J2) |
| 7 | `release.rs` (section 7) | `release_*` pass | dist publish and fetch, host verify (J3) |
| 8 (step 6) | `repository` in `meta.rs` (4.2), `Mod::repository` | `mod_toml_repository` passes | dev `publish --push`, `new --from` (step 6) |
| 9 (step 9) | the outlet-function rule and `World::collects` in `world.rs` (4.5) | `outlet_functions` passes (A26, A27) | host collect and cycle check, dev contract fakes (step 9) |
| 10 (W36) | `main` in `meta.rs` (4.2), `Mod::main` | `mod_toml_main` passes (A28, A29) | app stage I |
| 10b (S241) | `judge` in `meta.rs` (4.2), `Mod::judge` | `mod_toml_judge` passes | app 19.4 (the key section), dev 2.2 (its fix) |
| 11 (step 10) | `Grant::Manage` (5.1), `World::manage` and the 4.5 row in `world.rs`, the grant `[4]` and the limit 82 in `release.rs` (7.2) | `grant_manage` passes (A30, A31); every earlier golden byte unchanged | host stage 11, dev stage 13, app stage J |
| 12 (step 11) | `Grant::ClaudeCode` and `Grant::ClaudeCodeShell` (5.1), the rows of the agent layer (the `host-info` row is added by S99, built with host's `host-info`) and the three host-only exports (`World::host_exports`) in `world.rs` (4.5) and their logic part in `folder.rs` (4.6), `https-stream` in rule `http` and `World::http`, the grants `[5]` and `[6]` and the step 11 limit 84 in `release.rs` (7.2; P16 raises it to 85; P17 to 86) | `grant_claude_code`, `agent_layer_world`, `release_agent_grants` pass (A32 to A35); every earlier golden byte unchanged | host stages A1 to A5 (host 19); app stage L |

Stage 12 splits for the host's stages (agentic-harness TECHNICAL 17): stage A
(host A1: `streams`, `timers`, the three exports) needs only the rows of
4.5, which carry no grant, so it can land first; the two grants and their
release encoding are needed by stage B (host A2). Build the whole stage at
once when A1 starts, as it is small and its tests are listed together.

`Grant::same_authority` (step 4) is one function; build it with stage 3 or
when step 4 starts.

## 13. Provides to other subsystems

| Item | Users |
|---|---|
| `Slug`, `Version`, `InterfaceName`, `HttpHost`, `PublisherKey`, `PackageId`, `ReleaseRef`, `NameError`, `compatible` | all |
| `Mod` (read, check_component, accessors), `World`, `Violation`, `Rule`, `ModError` | host, dev |
| `Grant`, `Provider`, `Requirement` (one shape and one JSON form everywhere; step 11: `ClaudeCode`, `ClaudeCodeShell`) | host, app (through host), dev |
| `Deps`, `add_provider`, `provider_copy_version`, `wit_package_name`, `materialize_inputs` (4.8.1) | dev |
| `pack`, `Package`, `PackageError`, `MAX_PACKAGE_BYTES` | host, dev, dist |
| `Release`, `RELEASE_KIND`, `MAX_RELEASE_BYTES`, `ReleaseError` | dist, host |
| the classification rows of 4.5 for the interfaces of host 19.1 (step 11), through `World` and `Mod::grants` | host (links the interfaces that a world imports and exports), dev (`check`, templates) |

Public types are `Send + Sync`, errors also `'static`. Callers use section
8 as it is (D-A3); no request of host §17, dist §10 or dev §14 adds an item:
- `Error` and its `provider()`, `field()`: `ModError`, `PackageError`,
  `ReleaseError`; match `LocalProvider { slug }`, `Mismatch { field }`.
- Text fields and accessors, `Hash`, `is_slug`: the typed items of section
  3 (`PackageId` for `Hash`); `Display`, `FromStr` and serde give the text.
- `has_logic`, `has_page`, `World::package`, `Provider { version, release
  }`: `logic().is_some()`, `page().is_some()`, `slug()` and `version()`,
  `requires()`. `Grant` is that of 5.1.
- `Release::of(&Package)`, `check(&Package)`: `package.unpack(tmp)?`, then
  `Release::new(&m, &package)` or `release.check(&m, &package)`.
- (step 11, host 17) `World` flags for the agent layer's imports: the two
  starts are seen as `Grant::ClaudeCode` and `Grant::ClaudeCodeShell` in
  `Mod::grants()`, `https-stream` as `World::http` and the `Http` grants,
  and the three exports as `World::host_exports`; the imports with no grant
  need no flag, since the host links them for any mod that imports them
  (host 19.1). The
  `[tools]` table: none (question 21).

## 14. Needs from other subsystems

Nothing at build time. These are the facts that the formats above rely on:

| From | Need |
|---|---|
| `log` | `PublicKey` is 32 bytes (Ed25519), with `as_bytes(&self) -> &[u8; 32]` and a fallible constructor from `&[u8; 32]`; its text form is the `PublisherKey` text of section 3. An entry `kind` is a string, and a body of `MAX_RELEASE_BYTES` (32 KiB) fits. |
| `host` | The canonical text of `watane:host@0.1.0` (spec §4) as a `pub const`, which `dev` copies to `wit/deps/watane-host/host.wit`. To install a package of another participant: `Entry` kind = `RELEASE_KIND`, `Release::decode(body)`, `release.package == package.id()`, `unpack`, `release.check(&m, &package)`. |
| `dev` | The builder writes the component to `<mod>/logic.wasm`. The template follows 4.1–4.2 (no `slug` or `version` in `mod.toml`; package line `mods:<slug>@0.1.0`). `add <mod folder>` calls `add_provider(dir, &provider, None)`. |
| `dist` | The body of a `release` entry is `Release::encode`. Publish refuses a second release of one slug and version in the own channel; when reading, the first release of a slug and version in a channel is the one that a `ReleaseRef` names. Fetch refuses more than `release.size` bytes, then compares `PackageId::of`. |

## 15. Questions for spec/

Each answer below is the one that this specification uses.

1. **Slug and version in `mod.toml`**: decided (D-A2), sections 4.1–4.2.
2. **`deps.json` fields**: decided (D-A2), section 4.3.
3. **WIT namespace**: decided (D-A2), always `mods`.
4. **A mod with only a page**: does it need a world? Answer: yes, an empty
   world, so every mod has one contract file and one place for its identity.
5. **Where the built logic part lives**: spec §3 says `logic/` "builds to
   logic.wasm". Answer: `<mod>/logic.wasm`, at the folder root.
6. **"Base WASI interfaces"** (spec §4) are not listed. Answer:
   `wasi:{cli,clocks,filesystem,io,random,sockets}` at `0.2.x`.
   `wasi:http/*@0.2.x` is refused at `Mod::read` with rule `import`; `wasi:http/*@0.3.x`, `accounts@0.2.0`, and legacy `https-stream@0.1.0` carry `Http` grants.
7. **World functions, plain-named interfaces, unversioned packages** are not
   covered by the table of spec §3. Answer: refused.
8. **How a release is named** across channels: decided (D-A1), `ReleaseRef`;
   a `log` entry id names an entry only inside its channel.
9. **Release body fields**: the sketches list slug, version, package,
   summary, interfaces, origin. Answer: also `name`, `size` (fetch limit),
   `source` (F-PUB-4, F-BUILD-1), `events` and `grants` (F-FIND-3, F-INST-7).
10. **What "the source" is** (spec §3, F-PUB-4). Answer: `logic/Cargo.toml`,
    `logic/Cargo.lock`, `logic/src/`, `tests/`.
11. **Who owns the WIT text of `watane:host`**. Answer: `host`; `pkg` knows
    only the interface names `state` and `caller`.
12. **Version rule details**: section 5.2; no pre-release versions.
13. **An imported interface with only types** is a call grant by spec §3.
    Answer: kept; `host` links it with no functions.
14. **Folder-level violation paths** (pkg, host, dev): `parts` uses `file = "."`, the relative path of the mod folder, so diagnostics need no absolute path or empty-string convention.
15. **Duplicate provider keys** (pkg, host, dev): `deps.json` refuses duplicate object keys instead of silently choosing a publisher; section 4.3 makes this explicit.
16. **Component versus core module** (pkg, host, dev): `wit-parser` 0.254.2 decodes an empty core module as `DecodedWasm::Component`; section 4.9 checks the component header explicitly before decoding.
17. **Package preflight** (pkg, host, dev, dist): section 6.4 walks selected paths before `Mod::read`, preserving `PackageError::Symlink` and refusing special files before opening them; the byte format and mod checks are unchanged.

18. **Provider copy preflight** (pkg, dev): section 4.8 compares selected `.wit` files, checks dependency metadata before writes, and refuses linked destination ancestors; I/O failures do not promise rollback.

19. **Folder reads and fixture provenance** (pkg; host, dev, dist see no API change):
    6.4's private safe `rustix` walk checks each child component, permits a
    linked caller root, and shares checked handles with folder reads. WIT
    parses the bounded bytes instead of reopening paths. Hidden descendant
    links are refused before omission. J2 logic fixtures commit independently
    generated components; the on-disk hello is exactly 6.5 and 7.3. Malformed
    release contexts appear once. Public signatures and byte formats stay fixed.

20. **The grant `Manage` in a release body** (S73, step 10). W35 makes
    `Manage` a grant kind, and a release body carries its grants (7.1), so
    it is encoded `[4]`. A home built before step 10 refuses such a
    release as a bad release body, and names it: it cannot install that
    mod, which it could not run anyway. Every release without `Manage`
    keeps its bytes, and the body format stays `1`. The other way, a body
    that leaves `Manage` out, would make F-INST-7's "no new grant" check
    blind to it. Decided; the cost to undo is a new body format.

21. **Tool annotations** (step 11; host 17, 19.5). `@parallel` and
    `@idempotent` mark a tool function for the agent layer; host 19.5 reads
    them from a doc-comment line of the WIT function, or from a `mod.toml`
    `[tools]` table. Answer: doc comments only. The host already reads the
    doc comments of a mod's WIT itself (host 10.1), annotations give no
    grant (host 19.5), and a second source would need a schema, a check
    against the world's functions and a rule for a conflict. `mod.toml`
    gains no `[tools]` table, so 4.2 refuses one as an unknown table, and
    pkg adds no API; host 19.5 drops its `[tools]` alternative. Cost to
    undo: a new optional table in 4.2 and an accessor on `Mod`.
