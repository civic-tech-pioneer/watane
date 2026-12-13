# Objects relay probe: O1-O4 findings

Status: probe ran on 2026-12-13, Wasmtime 51.0.1 (`component-model-async`, `task-group-hook`),
wasmtime-wasi 51.0.1 (p2 + p3), guest wit-bindgen 0.63.0 for `wasm32-wasip3`, rustc 1.100.0.
Disposable spike; nothing on `main` changed. "Ran" = printed by the command below (`run.txt`);
"inferred" = read from source or docs. Written by the probe subagent; saved by the sync session.

## Files and reproduction

- `wit/world.wit`: `counters` (resource `counter` with `inc`, `get`, `inc-checked`, `get-checked`;
  `make`, `landed`, `live`; `enum gone-error { gone, withdrawn }`), `sink` (`take: func(c: counter)
  -> u32`), `holder` (drivers). World `maker` exports `counters`; world `keeper` imports
  `counters` and `sink`, exports `sink` and `holder`.
- `guest/src/lib.rs`: `--features maker` builds A; `--features keeper` builds B, C and D.
- `src/main.rs`: host relay and scenario; one actor thread per mod owning its Store with
  `run_concurrent` (as `host/src/runtime/async_instance.rs`); cross-mod imports linked with
  dynamic `func_new_async` (as `host/src/runtime/linker.rs`). No Rust type for `counter`.

```sh
cd probes/objects/relay
export CARGO_TARGET_DIR=$PWD/target
for f in maker keeper; do
  cargo build --manifest-path guest/Cargo.toml --release --target wasm32-wasip3 --features $f
  cp target/wasm32-wasip3/release/relay_guest.wasm target/$f.wasm
done
cargo build --release
cd ../../.. && probes/objects/relay/target/release/objects-relay probes/objects/relay/target
```

## Mechanism

- The maker's object: A returns `own<counter>`; the host keeps the lifted `ResourceAny` (owned, in
  A's store) in a relay entry `{maker, handle, payload, generation, admitted, in_flight}`.
- The stand-in: each importer links every resource of an imported interface with
  `LinkerInstance::resource(name, ResourceType::host_dynamic(payload), dtor)`; the host lowers
  `ResourceDynamic::new_own(rep, payload)`; `rep` names a hand `{entry, generation, holder}`.
- A method call: a `func_new_async` closure lifts `self`, finds the hand and entry, sends the call
  to A's actor, which checks the fence (`admit`), substitutes the entry's `ResourceAny`, calls A's
  export with `call_concurrent`, and converts results back (new `own` objects become new entries).
- A drop: the stand-in's dtor sends `Drop{entry}` to the maker's actor, which runs
  `resource_drop_concurrent`, running A's destructor.

## O1: B's calls on A's object run in A's store: held

Ran: `A.make(5)` → entry 1; `B.poke` → 5; `B.inc-plain; B.poke` → 6; B replaced its counter via
its own `make` import and the old stand-in's drop reached A's destructor (`A.live=1`).

APIs: `ResourceType::host_dynamic`, `ResourceDynamic::{new_own, try_from_resource_any,
try_into_resource_any, rep, owned}`, `LinkerInstance::{resource, func_new_async}`,
`Linker::define_unknown_imports_as_traps`, component type introspection, `Func::{ty,
call_concurrent}`, `ResourceAny::{ty, owned, resource_drop_concurrent}`, `Store::run_concurrent`,
`Accessor::with`.

## O2: move, not share: held

Ran: B passed the counter to C (`sink.take`): hand rep 4 (B) deleted, rep 5 issued to C; same
entry; `B.has-kept=false`, `C.has-kept=true`; C's `inc`/`get` reached A (11 → 12). D reused its old
raw handle index after passing the counter on: trap `unknown handle index 1`. Wasmtime's handle
table enforces the move; no relay code needed.

## O3: maker stopped while B and C hold stand-ins: partly held

Ran, after A's store was dropped:
- `result<u32, gone-error>` method: host made `Err(gone)` from the run-time type; B and C handled
  it, no trap.
- Dropping a stand-in after the maker had gone: no trap.
- Plain `u32` method, default policy: returned `0`; plain no-result `inc`: silently dropped.
- Plain method, trap policy: B's whole `run_concurrent` ended; the next call got `wasm trap:
  cannot enter component instance`: the whole instance is poisoned, not only the calling task.

So for a plain-value method the host's only choices are: trap (poisons the caller's instance),
make up a value (a lie the caller cannot tell apart), or, untested, leave an `async func` call
pending or cancelled (a sync import would block the whole instance).

## O4: withdrawal through a generation: held, with a fence

Ran: a hammer of 20666 `inc-checked` calls (about 15 µs per relayed call); withdrawal bumped the
entry's generation, then waited for `in_flight == 0`. A's `landed` count was equal at the fence
and after the hammer ended; A's counter equalled the calls admitted before the bump; B's next
checked call got `Err(withdrawn)`. The bump alone is not enough (a call admitted just before can
land after); the drain makes it "none in A after withdraw returns". Neither A nor B had any
withdrawal code: a mod-level `Revocable` interface is not needed to stop calls; it matters only
for objects that never call their maker (owned data), which the relay cannot see.

## Cost and risk for the real host

- Cost (ran): about 15 µs per relayed call (release, one caller, sync import).
- Code (inferred): relay table (entries, hands), a run-time `Val`-to-wire conversion recursing into
  every compound type (the probe covers `result`, `option`, `list`), the admit/drain fence, a drop
  forwarder, a refusal rule by result type. Fits the existing actor and `func_new_*` shape;
  replaces today's refusal at host 6.6 steps 4-6.
- Plain-value methods (ran): with the maker gone, the only honest answer is a trap, which poisons
  the caller's whole instance: a strong argument for the norm "methods that call the maker return
  `result<_, e>` with a `gone` case" (O8).
- Re-entrancy (inferred): a sync import holds the caller's store while the maker runs; a callback
  into the caller may deadlock. Needs a cycle rule or async imports.
- ABA (inferred): Wasmtime may reuse a handle index after a move; a stale raw index could reach a
  newer object.
- Handle budget (inferred): each stand-in uses a slot in the holder's store; each entry pins one
  in the maker's store until dropped.
- Guest (ran): `thread_local!` state did not persist between export calls on `wasm32-wasip3`;
  plain statics fixed it. Cause not established. Mod makers need to know.

## Open questions

- Borrows lent to a third mod (`borrow<counter>` from B to C): refused by the probe.
- Objects inside `record`, `variant`, `tuple`: not walked yet.
- Different payloads for an aliased resource type: not tested.
- Finding a resource's maker through `use` chains: hard-coded in the probe.
- Whether a refused `async func` call can be cancelled or held without a trap.
- Whether the relay should ever trap, or always return a default or `gone`, with norms (O8).
