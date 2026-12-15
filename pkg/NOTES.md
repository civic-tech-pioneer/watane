# pkg: notes

A record: how the pkg documents got here. Never cite it as a rule; `FUNCTIONAL.md` and
`TECHNICAL.md` hold the rules.

## Build plan (moved from TECHNICAL section 12)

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
| 8 | `repository` in `meta.rs` (4.2), `Mod::repository` | `mod_toml_repository` passes | dev `publish --push`, `new --from` |
| 9 | the outlet-function rule and `World::collects` in `world.rs` (4.5) | `outlet_functions` passes (A26, A27) | host collect and cycle check, dev contract fakes |
| 10 (W36) | `main` in `meta.rs` (4.2), `Mod::main` | `mod_toml_main` passes (A28, A29) | app stage I |
| 10b | `judge` in `meta.rs` (4.2), `Mod::judge` | `mod_toml_judge` passes | app 19.4 (the key section), dev 2.2 (its fix) |
| 11 | `Grant::Manage` (5.1), `World::manage` and the 4.5 row in `world.rs`, the grant `[4]` and the limit 82 in `release.rs` (7.2) | `grant_manage` passes (A30, A31); every earlier golden byte unchanged | host stage 11, dev stage 13, app stage J |
| 12 | `Grant::ClaudeCode` and `Grant::ClaudeCodeShell` (5.1), the rows of the agent layer (the `host-info` row is added by S99, built with host's `host-info`) and the three host-only exports (`World::host_exports`) in `world.rs` (4.5) and their logic part in `folder.rs` (4.6), `https-stream` in rule `http` and `World::http`, the grants `[5]` and `[6]` and the step 11 limit 84 in `release.rs` (7.2; P16 raises it to 85; P17 to 86) | `grant_claude_code`, `agent_layer_world`, `release_agent_grants` pass (A32 to A35); every earlier golden byte unchanged | host stages A1 to A5 (host 19); app stage L |

Stage 12 splits for the host's stages (agentic-harness TECHNICAL 17): stage A
(host A1: `streams`, `timers`, the three exports) needs only the rows of
4.5, which carry no grant, so it can land first; the two grants and their
release encoding are needed by stage B (host A2). Build the whole stage at
once when A1 starts, as it is small and its tests are listed together.

`Grant::same_authority` is one function; build it with stage 3 or
when step 4 starts.


## Questions for spec/ (moved from TECHNICAL section 15)

Each answer below is the one that this specification uses.

1. **Slug and version in `mod.toml`**: decided, sections 4.1–4.2.
2. **`deps.json` fields**: decided, section 4.3.
3. **WIT namespace**: decided, always `mods`.
4. **A mod with only a page**: does it need a world? Answer: yes, an empty
   world, so every mod has one contract file and one place for its identity.
5. **Where the built logic part lives**: spec §3 says `logic/` "builds to
   logic.wasm". Answer: `<mod>/logic.wasm`, at the folder root.
6. **"Base WASI interfaces"** (spec §4) are not listed. Answer:
   `wasi:{cli,clocks,filesystem,io,random,sockets}` at `0.2.x`.
   `wasi:http/*@0.2.x` is refused at `Mod::read` with rule `import`; `wasi:http/*@0.3.x`, `accounts@0.2.0`, and legacy `https-stream@0.1.0` carry `Http` grants.
7. **World functions, plain-named interfaces, unversioned packages** are not
   covered by the table of spec §3. Answer: refused.
8. **How a release is named** across channels: decided, `ReleaseRef`;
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

20. **The grant `Manage` in a release body**. W35 makes
    `Manage` a grant kind, and a release body carries its grants (7.1), so
    it is encoded `[4]`. A home built before step 10 refuses such a
    release as a bad release body, and names it: it cannot install that
    mod, which it could not run anyway. Every release without `Manage`
    keeps its bytes, and the body format stays `1`. The other way, a body
    that leaves `Manage` out, would make F-INST-7's "no new grant" check
    blind to it. Decided; the cost to undo is a new body format.

21. **Tool annotations** (host 17, 19.5). `@parallel` and
    `@idempotent` mark a tool function for the agent layer; host 19.5 reads
    them from a doc-comment line of the WIT function, or from a `mod.toml`
    `[tools]` table. Answer: doc comments only. The host already reads the
    doc comments of a mod's WIT itself (host 10.1), annotations give no
    grant (host 19.5), and a second source would need a schema, a check
    against the world's functions and a rule for a conflict. `mod.toml`
    gains no `[tools]` table, so 4.2 refuses one as an unknown table, and
    pkg adds no API; host 19.5 drops its `[tools]` alternative. Cost to
    undo: a new optional table in 4.2 and an accessor on `Mod`.
