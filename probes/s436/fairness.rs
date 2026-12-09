//! Runs a CPU-bound synchronous guest on one store thread while another store responds.
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Instant,
};
use wasmtime::{
    Config, Engine, Store,
    component::{Component, Linker, ResourceType},
};
use wasmtime_wasi::{ResourceTable, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};
struct State {
    ctx: WasiCtx,
    table: ResourceTable,
    signal: Option<mpsc::Sender<()>>,
}
impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.ctx,
            table: &mut self.table,
        }
    }
}
async fn setup(
    engine: &Engine,
    component: &Component,
    signal: Option<mpsc::Sender<()>>,
) -> wasmtime::Result<(Store<State>, wasmtime::component::Instance)> {
    let mut linker = Linker::<State>::new(engine);
    wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;
    wasmtime_wasi::p3::add_to_linker(&mut linker)?;
    let mut host = linker.instance("probe:s436/host")?;
    host.resource("token", ResourceType::host::<u32>(), |_, _| Ok(()))?;
    host.func_wrap("tag", |store, (_id,): (u32,)| {
        if let Some(tx) = &store.data().signal {
            let _ = tx.send(());
        }
        Ok(())
    })?;
    host.func_wrap_concurrent("wait", |_, (id,): (u32,)| {
        Box::pin(async move { Ok((id,)) })
    })?;
    host.func_wrap_async("wait-sync", |_, (id,): (u32,)| {
        Box::new(async move { Ok((id,)) })
    })?;
    let mut store = Store::new(
        engine,
        State {
            ctx: WasiCtxBuilder::new().build(),
            table: ResourceTable::new(),
            signal,
        },
    );
    let instance = linker.instantiate_async(&mut store, component).await?;
    Ok((store, instance))
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> wasmtime::Result<()> {
    let mut config = Config::new();
    config
        .wasm_component_model_async(true)
        .concurrency_support(true);
    let engine = Engine::new(&config)?;
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/wasm32-wasip3/release/s436_guest.wasm".into());
    let component = Component::from_file(&engine, path)?;
    let (tx, rx) = mpsc::channel();
    let (mut busy_store, busy_instance) = setup(&engine, &component, Some(tx)).await?;
    let api = busy_instance
        .get_export_index(&mut busy_store, None, "probe:s436/api")
        .unwrap();
    let busy_idx = busy_instance
        .get_export_index(&mut busy_store, Some(&api), "busy")
        .unwrap();
    let busy = busy_instance.get_typed_func::<(u64,), (u64,)>(&mut busy_store, &busy_idx)?;
    let done = Arc::new(AtomicBool::new(false));
    let done_worker = done.clone();
    let steps = std::env::var("S436_BUSY_STEPS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(400_000_000);
    let worker = std::thread::spawn(move || -> wasmtime::Result<()> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let result = runtime.block_on(async {
            busy_store
                .run_concurrent(async |a| busy.call_concurrent(a, (steps,)).await)
                .await
        })??;
        println!("busy result={:?}", result);
        done_worker.store(true, Ordering::SeqCst);
        Ok(())
    });
    rx.recv()?;
    let (mut quick_store, quick_instance) = setup(&engine, &component, None).await?;
    let api = quick_instance
        .get_export_index(&mut quick_store, None, "probe:s436/api")
        .unwrap();
    let quick_idx = quick_instance
        .get_export_index(&mut quick_store, Some(&api), "quick")
        .unwrap();
    let quick = quick_instance.get_typed_func::<(u32,), (u32,)>(&mut quick_store, &quick_idx)?;
    let start = Instant::now();
    let result = quick_store
        .run_concurrent(async |a| quick.call_concurrent(a, (7,)).await)
        .await??;
    println!(
        "quick result={:?} elapsed={:?} busy_done={}",
        result,
        start.elapsed(),
        done.load(Ordering::SeqCst)
    );
    assert_eq!(result, (8,));
    assert!(
        !done.load(Ordering::SeqCst),
        "busy store finished before fairness observation"
    );
    worker.join().unwrap()?;
    Ok(())
}
