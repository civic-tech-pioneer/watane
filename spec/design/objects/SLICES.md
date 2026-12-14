# Objects across mod links: slice sketches

A record for the deputy, written 2026-12-13 in the sync session after the probes held
(`PROBES.md`). The deputy numbers them and copies them into `factory/PLAN.md`; the rule they
build is `spec/TECHNICAL.md` section 4, "Objects across links" (F-RUN-17, F-RUN-18, F-INST-17).
Neither carries a human gate: the human decided the rule, the security relaxation (holding is the
authority) and the trap fallback.

## Slice 1: objects that mods define cross between mods

Builder Codex, reviewer Claude; the adversary runs (spec 6, Broker and Objects rows).

1. Mod A returns an object it defines (a counter fixture); mod B, granted A's interface, calls its
   methods; each call runs in A's store and its answer reaches B (relay probe O1).
2. B passes the object to C in a nested call; B's old handle then fails, and C's calls reach A
   without a grant of C's own to A (O2, F-RUN-5).
3. The participant withdraws B's grant to A, or disables A: calls in flight end, no call reaches A
   after it, and the next call on a `result<_, E>` method with a `gone` case gets `gone` (O4, O3).
4. With A removed, a method whose result has no `gone` case traps the holder's instance; its next
   call starts a new instance (F-RUN-18). pkg lists such methods at `Mod::read`, and the plan
   shows the warning for the mods that hand out or receive them (F-INST-17).
5. A holder whose imported method signature differs from the maker's export is refused at link
   (`no_function`), including an object nested in a record or list.
6. Dropping the last stand-in runs A's destructor; a drop after A is gone does not trap.
- Touches: `host/src/runtime/linker.rs` (stand-in types, the forwarding closure), a new relay
  module beside `async_instance.rs`, the fence of host 6.6 step 6; `pkg` 4.7 (admission of
  resource shapes, the no-`gone` list); the plan in `app` (warning text); `host/TECHNICAL.md` 6.6
  steps 4 to 6 and the section 6 rows of host; `pkg/TECHNICAL.md` 4.7; `app/TECHNICAL.md` where
  the plan's warnings are listed. Interfaces changed: none of watane's own WIT.
- Constraints: an object never outlives a restart; `toolset` still never crosses; `session` keeps
  its one hand-off; streams stay bytes only. Cost measured by the probe: about 15 µs a relayed call.
- Reference: `probes/objects/relay/` (a working relay on Wasmtime 51.0.1, no Rust type for the
  object).

## Slice 2: web requests and responses move between mods

Unblocks a gateway that takes and returns standard `wasi:http` requests (gateway, option (a) was
chosen for now; this slice lets it move to whole requests later). Builder Codex, reviewer Claude;
the adversary runs (spec 6, network grant).

1. Mod A builds a `wasi:http` request with a streamed body and passes it to B; B adds a header and
   sends it; the send is checked against B's network grant, not A's (http probe, O5).
2. B returns the response to A; A reads the streamed body; 2 MiB arrive complete and in order.
3. A cannot use a request after passing it on.
4. If A or B stops while a body flows, the other gets an error, not a hang (not run by the probe).
5. The forbidden-header filter of the receiving store applies at the hand-over.
- Touches: the relay of slice 1 (it recognises `wasi:http` request and response types),
  `host/src/agent/http.rs` where it converts, `host/TECHNICAL.md` 6.6 and 19.4.
- Open for the slice's build team to decide and record: which store's size limits and timeouts
  govern a moved request (spec 9).
- Reference: `probes/objects/http/`.

## Later, not sketched

- The consent before a `session` is handed on (O7: fits `host/src/runtime/linker.rs` near the
  session hand-off, reusing the account picker's select pattern).
- Typed streams between mods: waits for Wasmtime 53 or 54 (wasmtime#11161).
- The mod design guide (F-MAKE-7, start from `probes/objects/norms/NORMS.md`) and the agent check
  before install and before publishing (F-MAKE-8): after packaging and distribution work well.
