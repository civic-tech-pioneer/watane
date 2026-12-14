# Objects across mod links: assumptions and probes

Status: plan, 2026-12-13, from the human's decision in the sync session (see spec/LOG.md once
recorded). Probe code goes under `probes/objects/` on this branch, built on the A1 harness
(`origin/slice/S436-probe`, `probes/s436/`, Wasmtime 51.0.1 as pinned in `host/Cargo.toml`).

## The direction (the human, 2026-12-13)

- Objects pass between mods, not only values: both WASI objects and objects a mod defines.
  "Not passing objects is too restrictive a rule."
- Whether a mod's API leaks authority is a matter of API design norms, enforced by agentic code
  evaluation and by people's own evaluation and certification (from anyone; whom to trust is up
  to each person), not by the host refusing objects.
- A mod design guide covers "how to not accidentally leak resources that would violate grants or
  their withdrawal, or the mod lifecycle".
- An object moves; it is not shared.
- When its maker is removed or stopped, an object's behaviour may change, but not necessarily to
  "everything fails": owned data can stay readable; what calls the maker back must answer
  differently (a default, an error, ...), as the object's design chooses.
- Withdrawal reaching handed-out objects: a spike for a reusable pattern (for example a
  `Revocable` interface on a mod's own objects).
- Showing the person a consent-bound object being passed on: only if a simple design and a proof
  show it can be done simply.

## Assumptions to test

| Id | Assumption | Probe | Pass when |
|---|---|---|---|
| O1 | The host can relay an object that mod A defines to mod B, each mod in its own store: B calls its methods, the calls run in A's store. The WIT is known only at run time. | Guest A exports `resource counter` and `make`; guest B imports the interface; the host gives B a stand-in that forwards each method to A. | B's calls change and read A's counter; no static Rust type for `counter` in the host. |
| O2 | Moving, not sharing: once A passes the object on, A no longer holds it; B can pass it on to C. | Extend O1: A passes `own<counter>`; B passes it to C. | A's handle is gone after the pass; C's calls reach A's store; B's handle is gone. |
| O3 | When the maker stops or is removed, the holder gets a signal its own code can turn into a default or an error, without a trap; data copied by value stays usable. | Stop A's store while B holds the object; call a method that returns `result<_, e>` with a `gone` case, and one that returns a plain value. | The `result` method gets a host-made error the guest handles; record the behaviour of the plain-value method (trap or not) as a design input for the norm. |
| O4 | Withdrawal reaches handed-out objects through the host relay, with no work in each mod (the existing fence idea, host TECHNICAL 6.6 step 6). | Mark the relay entry with a generation; bump it; call again. | The next call fails with a defined error; no call lands after the bump. Then judge whether a mod-level `Revocable` interface is still needed. |
| O5 | A `wasi:http@0.3` request and response (with a streamed body) can move from one mod's store to another's, and the receiver sends it under its own grant. | Guest A builds a request with a body stream and passes it to B; B sends it through the host's `wasi:http` hook (a fake transport); the response moves back to A, body streamed. | The bytes arrive in order on both legs; the send is checked against B's grant, not A's. |
| O6 | Typed futures and streams can cross inside records and as parameters (A1: Wasmtime 51 has no generic reader over `Val`). | Read the latest Wasmtime release's API; if a generic reader exists, a small pipe test on it. | A version that has it, and what moving to it costs; or a confirmed "not yet", with the workaround. |
| O7 | The host can show the person a consent-bound object (Claude session, toolset) being passed on, simply, by reusing the existing consent wait that host operations already suspend on. | Read the consent path (host 19.7, 6.6 step 6); a sketch of where a relayed move would suspend. | A design of a page or less on existing machinery; or "not simple", and the feature is dropped. |
| O8 | Agentic code evaluation can check mods against API norms (for example: methods that call back return a `result` with a `gone` case; no raw grant-backed object handed out without a revocation path). | Write the norms as a checklist; run an agent over two existing mods' WIT and code. | It finds the real cases and few false ones. |

## Results (2026-12-13)

| Id | Result | Record |
|---|---|---|
| O1 | held: dynamic host resource stand-ins forward each method to the maker's store; no static type | `probes/objects/relay/FINDINGS.md` |
| O2 | held: Wasmtime's handle tables enforce the move; a stale handle traps | same |
| O3 | partly: a method returning `result` with a `gone` case gets it, no trap; a plain-value method can only trap (poisons the caller's whole instance) or get a made-up value | same |
| O4 | held: a generation bump plus a drain of in-flight calls; no call lands after withdrawal returns; no code in either mod | same |
| O5 | held: request and response convert out of one store and into another (`into_http`/`from_http`), bodies stream, the receiver's grant applies; about 100 host lines | `probes/objects/http/FINDINGS.md` |
| O6 | not yet: no Wasmtime has a generic future/stream reader; earliest 53 or 54 (bytecodealliance/wasmtime#11161); byte streams only until then | `probes/objects/research/FINDINGS.md` |
| O7 | simple for a Claude session (one move site, reuse the consent wait); not simple for a toolset (never moves today) | same |
| O8 | partly: an agent found all planted violations and real flaws, one false positive; cannot see run-time object flow or cross-mod leaks; run it on the diff | `probes/objects/norms/FINDINGS.md`, `NORMS.md` |
