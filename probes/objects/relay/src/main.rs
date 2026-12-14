//! Relays a mod-defined resource between stores, with the WIT known only at run time.
//!
//! Shape follows host/src/runtime/async_instance.rs: one actor thread per mod owns its Store
//! and drives it with `run_concurrent`; imports that reach another mod are linked with
//! dynamic `func_new_async` and forward `Val`s to the target actor over a channel.
//!
//! The relay: the maker keeps the real `ResourceAny` (an owned handle in the maker's store,
//! held by the host). Every other mod gets a stand-in: a host resource of type
//! `ResourceType::host_dynamic(payload)` whose rep names a relay "hand". No Rust type for
//! `counter` exists in this file.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use futures::StreamExt;
use futures::stream::FuturesUnordered;
use tokio::sync::{mpsc, oneshot};
use wasmtime::component::types::{ComponentFunc, ComponentItem, Type};
use wasmtime::component::{
    Accessor, Component, Instance, Linker, ResourceAny, ResourceDynamic, ResourceType, Val,
};
use wasmtime::{AsContextMut, Config, Engine, Result, Store, bail, format_err};
use wasmtime_wasi::{ResourceTable, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

type Guest = usize;

// ---------- relay table ----------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Refusal {
    Gone,
    Withdrawn,
}
impl Refusal {
    fn case(self) -> &'static str {
        match self {
            Refusal::Gone => "gone",
            Refusal::Withdrawn => "withdrawn",
        }
    }
}

#[derive(Debug)]
enum CallErr {
    Refused(Refusal),
    Trap(String),
}
fn trap(e: impl std::fmt::Display) -> CallErr {
    CallErr::Trap(format!("{e:#}"))
}

/// The real object: an owned handle in the maker's store, held by the host.
struct Entry {
    maker: Guest,
    handle: ResourceAny,
    payload: u32,
    generation: u32,
    admitted: u64,
    in_flight: u32,
}
/// One holder's stand-in. Its rep is the key in `Relay::hands`.
#[derive(Clone, Copy, Debug)]
struct Hand {
    entry: u32,
    generation: u32,
    holder: Guest,
}
#[derive(Default)]
struct Relay {
    entries: HashMap<u32, Entry>,
    hands: HashMap<u32, Hand>,
    next: u32,
    payloads: HashMap<(Guest, String), u32>,
}
impl Relay {
    fn fresh(&mut self) -> u32 {
        self.next += 1;
        self.next
    }
    /// One dynamic resource type per (maker, "iface#resource").
    fn payload(&mut self, maker: Guest, name: &str) -> u32 {
        let n = self.payloads.len() as u32 + 1;
        *self.payloads.entry((maker, name.to_owned())).or_insert(n)
    }
}
static RELAY: LazyLock<Mutex<Relay>> = LazyLock::new(Default::default);
fn relay() -> std::sync::MutexGuard<'static, Relay> {
    RELAY.lock().unwrap()
}

/// What a plain-value method answers when the maker is gone: trap the caller, or a default.
static PLAIN_TRAPS: AtomicBool = AtomicBool::new(false);

// ---------- values crossing stores ----------

/// A value in flight between stores. Plain values cross as they are; objects by entry id.
#[derive(Debug)]
enum Wire {
    Plain(Val),
    Obj { entry: u32, generation: u32, own: bool },
    Result(Result<Option<Box<Wire>>, Option<Box<Wire>>>),
    Option(Option<Box<Wire>>),
    List(Vec<Wire>),
}

/// Per-store data: which guest this is, and the resource types it exports (it is their maker).
struct State {
    me: Guest,
    exported: Vec<(ResourceType, u32)>,
    ctx: WasiCtx,
    table: ResourceTable,
}
impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView { ctx: &mut self.ctx, table: &mut self.table }
    }
}

/// Lift out of the source store.
fn to_wire(mut store: impl AsContextMut<Data = State>, v: Val) -> Result<Wire> {
    let mut store = store.as_context_mut();
    Ok(match v {
        Val::Resource(any) => {
            let me = store.data().me;
            let own_type = store.data().exported.iter().find(|(t, _)| *t == any.ty()).map(|p| p.1);
            if let Some(payload) = own_type {
                // The maker hands out its own object: the host takes the only owning handle.
                if !any.owned() {
                    bail!("probe relays only own<T> from the maker");
                }
                let mut r = relay();
                let entry = r.fresh();
                r.entries.insert(
                    entry,
                    Entry { maker: me, handle: any, payload, generation: 0, admitted: 0, in_flight: 0 },
                );
                Wire::Obj { entry, generation: 0, own: true }
            } else {
                // A stand-in coming back out of a holder.
                let d = ResourceDynamic::try_from_resource_any(any, &mut store)?;
                let mut r = relay();
                let hand = if d.owned() { r.hands.remove(&d.rep()) } else { r.hands.get(&d.rep()).copied() };
                let hand = hand.ok_or_else(|| format_err!("unknown stand-in rep {}", d.rep()))?;
                Wire::Obj { entry: hand.entry, generation: hand.generation, own: d.owned() }
            }
        }
        Val::Result(r) => Wire::Result(match r {
            Ok(v) => Ok(v.map(|v| to_wire(&mut store, *v).map(Box::new)).transpose()?),
            Err(v) => Err(v.map(|v| to_wire(&mut store, *v).map(Box::new)).transpose()?),
        }),
        Val::Option(o) => Wire::Option(o.map(|v| to_wire(&mut store, *v).map(Box::new)).transpose()?),
        Val::List(l) => Wire::List(l.into_iter().map(|v| to_wire(&mut store, v)).collect::<Result<_>>()?),
        other => Wire::Plain(other),
    })
}

/// Lower into the destination store.
fn from_wire(mut store: impl AsContextMut<Data = State>, w: Wire) -> Result<Val> {
    let mut store = store.as_context_mut();
    Ok(match w {
        Wire::Obj { entry, generation, own } => {
            let me = store.data().me;
            let mut r = relay();
            let e = r.entries.get(&entry).ok_or_else(|| format_err!("entry {entry} is gone"))?;
            if e.maker == me {
                // Home again: the maker gets its own handle (as a borrow for `self`, or back as own).
                let handle = e.handle;
                if own {
                    r.entries.remove(&entry);
                }
                Val::Resource(handle)
            } else {
                if !own {
                    bail!("probe does not lend stand-ins to third mods");
                }
                let payload = e.payload;
                let rep = r.fresh();
                r.hands.insert(rep, Hand { entry, generation, holder: me });
                drop(r);
                Val::Resource(ResourceDynamic::new_own(rep, payload).try_into_resource_any(&mut store)?)
            }
        }
        Wire::Result(r) => Val::Result(match r {
            Ok(v) => Ok(v.map(|v| from_wire(&mut store, *v).map(Box::new)).transpose()?),
            Err(v) => Err(v.map(|v| from_wire(&mut store, *v).map(Box::new)).transpose()?),
        }),
        Wire::Option(o) => Val::Option(o.map(|v| from_wire(&mut store, *v).map(Box::new)).transpose()?),
        Wire::List(l) => Val::List(l.into_iter().map(|v| from_wire(&mut store, v)).collect::<Result<_>>()?),
        Wire::Plain(v) => v,
    })
}

// ---------- actors ----------

enum Cmd {
    Call { iface: String, func: String, args: Vec<Wire>, reply: oneshot::Sender<Result<Vec<Wire>, CallErr>> },
    Drop { entry: u32 },
    Stop,
}
static ACTORS: LazyLock<Mutex<HashMap<Guest, mpsc::UnboundedSender<Cmd>>>> = LazyLock::new(Default::default);

async fn call(target: Guest, iface: &str, func: &str, args: Vec<Wire>) -> Result<Vec<Wire>, CallErr> {
    let (reply, answer) = oneshot::channel();
    let sender = ACTORS.lock().unwrap().get(&target).cloned();
    let cmd = Cmd::Call { iface: iface.into(), func: func.into(), args, reply };
    match sender.map(|s| s.send(cmd)) {
        Some(Ok(())) => answer.await.unwrap_or(Err(CallErr::Refused(Refusal::Gone))),
        _ => Err(CallErr::Refused(Refusal::Gone)),
    }
}
fn call_blocking(target: Guest, iface: &str, func: &str, args: Vec<Wire>) -> Result<Vec<Wire>, CallErr> {
    futures::executor::block_on(call(target, iface, func, args))
}

/// The fence (host TECHNICAL 6.6 step 6) for every object argument bound for its maker.
fn admit(me: Guest, args: &[Wire]) -> Result<Vec<u32>, CallErr> {
    let mut r = relay();
    let mut admitted = Vec::new();
    for a in args {
        if let Wire::Obj { entry, generation, .. } = a {
            let Some(e) = r.entries.get(entry) else { return Err(CallErr::Refused(Refusal::Gone)) };
            if e.maker == me && e.generation != *generation {
                return Err(CallErr::Refused(Refusal::Withdrawn));
            }
            if e.maker == me {
                admitted.push(*entry);
            }
        }
    }
    for entry in &admitted {
        let e = r.entries.get_mut(entry).unwrap();
        e.admitted += 1;
        e.in_flight += 1;
    }
    Ok(admitted)
}
fn release(admitted: &[u32]) {
    let mut r = relay();
    for entry in admitted {
        if let Some(e) = r.entries.get_mut(entry) {
            e.in_flight -= 1;
        }
    }
}

async fn serve(acc: &Accessor<State>, inst: Instance, iface: String, func: String, args: Vec<Wire>) -> Result<Vec<Wire>, CallErr> {
    let me = acc.with(|mut s| s.get().me);
    let admitted = admit(me, &args)?;
    let run = async {
        let (f, params, mut results) = acc
            .with(|mut s| -> Result<_> {
                let i = inst.get_export_index(&mut s, None, &iface).ok_or_else(|| format_err!("no {iface}"))?;
                let fi = inst.get_export_index(&mut s, Some(&i), &func).ok_or_else(|| format_err!("no {func}"))?;
                let f = inst.get_func(&mut s, fi).ok_or_else(|| format_err!("{func} is not a func"))?;
                let n = f.ty(&s).results().len();
                let params = args.into_iter().map(|w| from_wire(&mut s, w)).collect::<Result<Vec<_>>>()?;
                Ok((f, params, vec![Val::Bool(false); n]))
            })
            .map_err(trap)?;
        f.call_concurrent(acc, &params, &mut results).await.map_err(trap)?;
        acc.with(|mut s| results.into_iter().map(|v| to_wire(&mut s, v)).collect::<Result<Vec<_>>>()).map_err(trap)
    };
    let out = run.await;
    release(&admitted);
    out
}

/// Called in a holder's store when it drops its stand-in.
fn standin_dropped(rep: u32) {
    let mut r = relay();
    let Some(hand) = r.hands.remove(&rep) else { return };
    let Some(maker) = r.entries.get(&hand.entry).map(|e| e.maker) else { return };
    let sender = ACTORS.lock().unwrap().get(&maker).cloned();
    if sender.map(|s| s.send(Cmd::Drop { entry: hand.entry }).is_ok()) != Some(true) {
        r.entries.remove(&hand.entry); // maker gone: nothing to run, forget the entry
    }
}

/// What the relay answers in place of a maker that cannot be reached.
fn refuse(ty: &ComponentFunc, why: Refusal, results: &mut [Val]) -> Result<()> {
    let result = ty.results().next();
    if let Some(Type::Result(rt)) = &result
        && let Some(Type::Enum(e)) = rt.err()
        && e.names().any(|n| n == why.case())
    {
        results[0] = Val::Result(Err(Some(Box::new(Val::Enum(why.case().into())))));
        return Ok(());
    }
    if PLAIN_TRAPS.load(Ordering::SeqCst) {
        bail!("relay: maker {why:?}");
    }
    match result {
        None => Ok(()), // e.g. inc(): the call is dropped silently
        Some(Type::U32) => {
            results[0] = Val::U32(0);
            Ok(())
        }
        Some(t) => bail!("relay: no default for {t:?}"),
    }
}

fn link(linker: &mut Linker<State>, engine: &Engine, component: &Component, routes: &HashMap<&str, Guest>) -> Result<()> {
    let ty = component.component_type();
    for (iface, target) in routes {
        let Some(import) = ty.get_import(engine, iface) else { continue };
        let ComponentItem::ComponentInstance(inst_ty) = import.ty else { bail!("{iface} is not an interface") };
        let mut inst = linker.instance(iface)?;
        for (name, item) in inst_ty.exports(engine) {
            match item.ty {
                ComponentItem::Resource(_) => {
                    // The maker of a relayed resource is the mod that exports the interface
                    // whose `use` it came from; in this probe that is always counters' maker.
                    let maker = routes["probe:objects/counters"];
                    let payload = relay().payload(maker, &format!("probe:objects/counters#{name}"));
                    inst.resource(name, ResourceType::host_dynamic(payload), |_, rep| {
                        standin_dropped(rep);
                        Ok(())
                    })?;
                }
                ComponentItem::ComponentFunc(_) => {
                    let (target, iface, func) = (*target, iface.to_string(), name.to_string());
                    inst.func_new_async(name, move |mut cx, ty, params, results| {
                        let (iface, func) = (iface.clone(), func.clone());
                        Box::new(async move {
                            let args = params.iter().map(|v| to_wire(&mut cx, v.clone())).collect::<Result<Vec<_>>>()?;
                            match call(target, &iface, &func, args).await {
                                Ok(ws) => {
                                    for (slot, w) in results.iter_mut().zip(ws) {
                                        *slot = from_wire(&mut cx, w)?;
                                    }
                                    Ok(())
                                }
                                Err(CallErr::Refused(why)) => refuse(&ty, why, results),
                                Err(CallErr::Trap(m)) => bail!("callee trapped: {m}"),
                            }
                        })
                    })?;
                }
                _ => {}
            }
        }
    }
    linker.define_unknown_imports_as_traps(component)?;
    Ok(())
}

fn spawn(me: Guest, engine: &Engine, wasm: &str, routes: HashMap<&'static str, Guest>, exports: &[&'static str]) -> std::thread::JoinHandle<()> {
    let (tx, mut rx) = mpsc::unbounded_channel();
    ACTORS.lock().unwrap().insert(me, tx);
    let engine = engine.clone();
    let component = Component::from_file(&engine, wasm).unwrap();
    let exports: Vec<_> = exports.to_vec();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async move {
            let mut linker = Linker::<State>::new(&engine);
            wasmtime_wasi::p2::add_to_linker_async(&mut linker).unwrap();
            wasmtime_wasi::p3::add_to_linker(&mut linker).unwrap();
            link(&mut linker, &engine, &component, &routes).unwrap();
            let state = State { me, exported: vec![], ctx: WasiCtxBuilder::new().build(), table: ResourceTable::new() };
            let mut store = Store::new(&engine, state);
            let inst = linker.instantiate_async(&mut store, &component).await.unwrap();
            for iface in exports {
                let i = inst.get_export_index(&mut store, None, iface).unwrap();
                let ri = inst.get_export_index(&mut store, Some(&i), "counter").unwrap();
                let rt = inst.get_resource(&mut store, &ri).unwrap();
                let payload = relay().payload(me, &format!("{iface}#counter"));
                store.data_mut().exported.push((rt, payload));
            }
            // A trap ends `run_concurrent` with an error. Keep the same store and serve again,
            // to show what the instance does after it (the real host re-instantiates instead).
            loop {
                let rx = &mut rx;
                let ended = store
                    .run_concurrent(async |acc| {
                        let mut running = FuturesUnordered::new();
                        loop {
                            tokio::select! {
                                cmd = rx.recv() => match cmd {
                                    None | Some(Cmd::Stop) => return,
                                    Some(Cmd::Call { iface, func, args, reply }) => running.push(Box::pin(async move {
                                        let _ = reply.send(serve(acc, inst, iface, func, args).await);
                                    }) as std::pin::Pin<Box<dyn Future<Output = ()> + Send + '_>>),
                                    Some(Cmd::Drop { entry }) => running.push(Box::pin(async move {
                                        let handle = relay().entries.remove(&entry).map(|e| e.handle);
                                        if let Some(h) = handle {
                                            h.resource_drop_concurrent(acc).await.unwrap();
                                        }
                                    })),
                                },
                                Some(()) = running.next(), if !running.is_empty() => {}
                            }
                        }
                    })
                    .await;
                match ended {
                    Ok(()) => break,
                    Err(e) => println!("  [actor {me}] run_concurrent ended with: {}", format!("{e:#}").replace('\n', " | ")),
                }
            }
            // Store drops here: the mod is stopped.
        });
    })
}

/// Bump the generation and wait until calls admitted before the bump have left the maker.
fn withdraw(entry: u32) -> (u64, u32) {
    let admitted = {
        let mut r = relay();
        let e = r.entries.get_mut(&entry).unwrap();
        e.generation += 1;
        (e.admitted, e.in_flight)
    };
    while relay().entries.get(&entry).is_some_and(|e| e.in_flight > 0) {
        std::thread::sleep(Duration::from_micros(50));
    }
    admitted
}

// ---------- scenario ----------

const A: Guest = 0;
const B: Guest = 1;
const C: Guest = 2;
const D: Guest = 3;
const CTR: &str = "probe:objects/counters";
const HOLD: &str = "probe:objects/holder";

fn u32w(v: u32) -> Wire {
    Wire::Plain(Val::U32(v))
}
fn hold(g: Guest, func: &str, args: Vec<Wire>) -> Result<Vec<Wire>, CallErr> {
    call_blocking(g, HOLD, func, args)
}
fn ctr(func: &str) -> u32 {
    match call_blocking(A, CTR, func, vec![]).unwrap().pop() {
        Some(Wire::Plain(Val::U32(v))) => v,
        other => panic!("{other:?}"),
    }
}
fn hands() -> String {
    let r = relay();
    let mut v: Vec<_> = r.hands.iter().map(|(rep, h)| format!("rep {rep}->entry {} gen {} holder {}", h.entry, h.generation, ["A", "B", "C", "D"][h.holder])).collect();
    v.sort();
    format!("hands=[{}] entries={}", v.join(", "), r.entries.len())
}
fn kept_entry(g: Guest) -> u32 {
    relay().hands.values().find(|h| h.holder == g).unwrap().entry
}

fn main() -> Result<()> {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "probes/objects/relay/target".into());
    let mut config = Config::new();
    config.wasm_component_model_async(true).concurrency_support(true);
    let engine = Engine::new(&config)?;
    let (maker, keeper) = (format!("{dir}/maker.wasm"), format!("{dir}/keeper.wasm"));
    let a = spawn(A, &engine, &maker, HashMap::new(), &[CTR]);
    let routes = |sink: Option<Guest>| {
        let mut m = HashMap::from([(CTR, A)]);
        if let Some(s) = sink {
            m.insert("probe:objects/sink", s);
        }
        m
    };
    spawn(B, &engine, &keeper, routes(Some(C)), &[]);
    spawn(C, &engine, &keeper, routes(None), &[]);
    spawn(D, &engine, &keeper, routes(Some(C)), &[]);

    println!("== O1: B uses A's counter through a stand-in");
    let made = call_blocking(A, CTR, "make", vec![u32w(5)]).unwrap();
    println!("host called A.make(5) -> {made:?}");
    hold(B, "keep", made).unwrap();
    println!("B.keep: {}  A.live={}", hands(), ctr("live"));
    println!("B.poke -> {:?}", hold(B, "poke", vec![]).unwrap());
    hold(B, "inc-plain", vec![]).unwrap();
    println!("B.inc-plain; B.poke -> {:?}", hold(B, "poke", vec![]).unwrap());
    hold(B, "make-and-keep", vec![u32w(10)]).unwrap(); // B calls A.make itself, then inc; drops the first
    std::thread::sleep(Duration::from_millis(20));
    println!("B.make-and-keep(10) (B -> A.make via import; old stand-in dropped): {}  A.live={}", hands(), ctr("live"));
    println!("B.poke -> {:?}  A.landed={}", hold(B, "poke", vec![]).unwrap(), ctr("landed"));

    println!("\n== O2: move B -> C");
    println!("before: {}", hands());
    println!("B.pass-kept (B -> C.sink.take: inc, get, keep) -> {:?}", hold(B, "pass-kept", vec![]).unwrap());
    println!("after:  {}", hands());
    println!("B.has-kept -> {:?}  C.has-kept -> {:?}", hold(B, "has-kept", vec![]).unwrap(), hold(C, "has-kept", vec![]).unwrap());
    println!("C.poke -> {:?}  A.live={}", hold(C, "poke", vec![]).unwrap(), ctr("live"));
    hold(D, "make-and-keep", vec![u32w(100)]).unwrap();
    println!("D.make-and-keep(100); D.pass-kept -> {:?} (C's previous counter dropped)", hold(D, "pass-kept", vec![]).unwrap());
    std::thread::sleep(Duration::from_millis(20));
    println!("after:  {}  A.live={}", hands(), ctr("live"));
    println!("D.stale-get (D reuses its old handle index) -> {:?}", hold(D, "stale-get", vec![]));
    println!("D.quick after that -> {:?}", hold(D, "quick", vec![]));

    println!("\n== O4: withdraw by generation");
    hold(B, "make-and-keep", vec![u32w(0)]).unwrap();
    let entry = kept_entry(B);
    let landed0 = ctr("landed");
    let hammer = std::thread::spawn(|| {
        let t = Instant::now();
        let r = hold(B, "hammer", vec![u32w(50_000_000)]);
        (r, t.elapsed())
    });
    std::thread::sleep(Duration::from_millis(300));
    let (admitted_at_bump, in_flight_at_bump) = withdraw(entry);
    let landed_at_fence = ctr("landed");
    let (r, took) = hammer.join().unwrap();
    let landed_after = ctr("landed");
    let ok = match r.unwrap().pop() {
        Some(Wire::Plain(Val::U32(v))) => v,
        other => panic!("{other:?}"),
    };
    println!("hammer: {ok} inc-checked ok before the first error, in {took:?} ({:?}/call)", took / ok.max(1));
    println!("entry {entry}: admitted at bump={admitted_at_bump} (1 inc from make-and-keep + hammer), in flight at bump={in_flight_at_bump}");
    println!("A.landed: before hammer={landed0}, at fence={landed_at_fence}, after hammer returned={landed_after} (each ctr() read adds 0: not a method)");
    let generation = relay().entries[&entry].generation;
    let host_read = call_blocking(A, CTR, "[method]counter.get", vec![Wire::Obj { entry, generation, own: false }]).unwrap();
    println!("host reads A's counter directly at current gen -> {host_read:?} (expect 1 + {ok})");
    println!("B.poke after withdraw -> {:?}", hold(B, "poke", vec![]).unwrap());
    println!("B.peek-plain after withdraw (default policy) -> {:?}", hold(B, "peek-plain", vec![]));

    println!("\n== O3: stop A while B and C hold stand-ins");
    hold(B, "make-and-keep", vec![u32w(20)]).unwrap();
    println!("B.poke -> {:?}  {}", hold(B, "poke", vec![]).unwrap(), hands());
    ACTORS.lock().unwrap().remove(&A).unwrap().send(Cmd::Stop).ok();
    a.join().unwrap();
    println!("A's store dropped");
    println!("B.poke (result<u32, gone-error>) -> {:?}", hold(B, "poke", vec![]));
    println!("B.peek-plain (u32, default policy) -> {:?}", hold(B, "peek-plain", vec![]));
    println!("B.inc-plain (no result, default policy) -> {:?}", hold(B, "inc-plain", vec![]));
    println!("B.quick -> {:?}", hold(B, "quick", vec![]));
    println!("C.poke -> {:?}", hold(C, "poke", vec![]));
    println!("C.drop-kept -> {:?}  {}", hold(C, "drop-kept", vec![]), hands());
    println!("C.quick -> {:?}", hold(C, "quick", vec![]));
    PLAIN_TRAPS.store(true, Ordering::SeqCst);
    println!("B.peek-plain (u32, trap policy) -> {:?}", hold(B, "peek-plain", vec![]));
    println!("B.quick after the trap -> {:?}", hold(B, "quick", vec![]));
    Ok(())
}
