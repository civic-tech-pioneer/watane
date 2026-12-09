//! Exercises caller-future drop, suspended import cancellation, returned-handle close, and trap.
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use wasmtime::{
    Config, Engine, Store,
    component::{Component, FutureReader, Linker, ResourceType},
};
use wasmtime_wasi::{ResourceTable, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};
struct Shared {
    tags: Mutex<Vec<u32>>,
    cancelled_imports: AtomicUsize,
}
struct State {
    ctx: WasiCtx,
    table: ResourceTable,
    shared: Arc<Shared>,
}
impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.ctx,
            table: &mut self.table,
        }
    }
}
struct Guard {
    shared: Arc<Shared>,
    completed: bool,
}
impl Drop for Guard {
    fn drop(&mut self) {
        if !self.completed {
            self.shared.cancelled_imports.fetch_add(1, Ordering::SeqCst);
        }
    }
}
async fn setup(
    engine: &Engine,
    component: &Component,
    shared: Arc<Shared>,
) -> wasmtime::Result<(Store<State>, wasmtime::component::Instance)> {
    let mut linker = Linker::<State>::new(engine);
    wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;
    wasmtime_wasi::p3::add_to_linker(&mut linker)?;
    let mut host = linker.instance("probe:s436/host")?;
    host.resource("token", ResourceType::host::<u32>(), |_, _| Ok(()))?;
    host.func_wrap("tag", |store, (id,): (u32,)| {
        store.data().shared.tags.lock().unwrap().push(id);
        Ok(())
    })?;
    host.func_wrap_concurrent("wait", |accessor, (id,): (u32,)| {
        Box::pin(async move {
            let shared = accessor.with(|mut a| a.data_mut().shared.clone());
            let mut guard = Guard {
                shared,
                completed: false,
            };
            tokio::time::sleep(if id == 1 {
                Duration::from_millis(500)
            } else {
                Duration::from_millis(200)
            })
            .await;
            guard.completed = true;
            Ok((id + 10,))
        })
    })?;
    host.func_wrap_async("wait-sync", |_, (id,): (u32,)| {
        Box::new(async move { Ok((id,)) })
    })?;
    let mut store = Store::new(
        engine,
        State {
            ctx: WasiCtxBuilder::new().build(),
            table: ResourceTable::new(),
            shared,
        },
    );
    let instance = linker.instantiate_async(&mut store, component).await?;
    Ok((store, instance))
}
fn api_index(
    instance: &wasmtime::component::Instance,
    store: &mut Store<State>,
    name: &str,
) -> wasmtime::component::ComponentExportIndex {
    let api = instance
        .get_export_index(&mut *store, None, "probe:s436/api")
        .unwrap();
    instance.get_export_index(store, Some(&api), name).unwrap()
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
    let shared = Arc::new(Shared {
        tags: Mutex::new(Vec::new()),
        cancelled_imports: AtomicUsize::new(0),
    });
    // Dropping the host future loses the result; the Wasm task keeps running.
    let (mut store, instance) = setup(&engine, &component, shared.clone()).await?;
    let idx = api_index(&instance, &mut store, "wait-and-return");
    let wait = instance.get_typed_func::<(u32,), (u32,)>(&mut store, &idx)?;
    store
        .run_concurrent(async |a| -> wasmtime::Result<()> {
            let call = a.with(|mut x| wait.start_call_concurrent(&mut x, (1,)))?;
            let mut future = Box::pin(wait.finish_call_concurrent(a, call));
            assert!(
                tokio::time::timeout(Duration::from_millis(50), &mut future)
                    .await
                    .is_err()
            );
            drop(future);
            tokio::time::sleep(Duration::from_millis(650)).await;
            Ok(())
        })
        .await??;
    assert!(shared.tags.lock().unwrap().contains(&1001));
    assert_eq!(shared.cancelled_imports.load(Ordering::SeqCst), 0);
    println!("dropped caller future: guest completed and tagged 1001");
    // Drop a store while an import is suspended; the import future is cancelled.
    let (mut store, instance) = setup(&engine, &component, shared.clone()).await?;
    let idx = api_index(&instance, &mut store, "wait-and-return");
    let wait = instance.get_typed_func::<(u32,), (u32,)>(&mut store, &idx)?;
    store
        .run_concurrent(async |a| -> wasmtime::Result<()> {
            let call = a.with(|mut x| wait.start_call_concurrent(&mut x, (1,)))?;
            let mut future = Box::pin(wait.finish_call_concurrent(a, call));
            assert!(
                tokio::time::timeout(Duration::from_millis(50), &mut future)
                    .await
                    .is_err()
            );
            drop(future);
            Ok(())
        })
        .await??;
    drop(store);
    assert_eq!(shared.cancelled_imports.load(Ordering::SeqCst), 1);
    println!("store drop cancelled suspended import");
    // Explicitly close returned future and stream read ends.
    let (mut store, instance) = setup(&engine, &component, shared.clone()).await?;
    let idx = api_index(&instance, &mut store, "make-future");
    let make_f = instance.get_typed_func::<(u32,), (FutureReader<u32>,)>(&mut store, &idx);
    assert!(make_f.is_err(), "wrong payload must be rejected");
    let idx = api_index(&instance, &mut store, "make-future");
    let make_f = instance.get_func(&mut store, &idx).unwrap();
    let idx = api_index(&instance, &mut store, "make-stream");
    let make_s = instance.get_func(&mut store, &idx).unwrap();
    store
        .run_concurrent(async |a| -> wasmtime::Result<()> {
            let mut vals = vec![wasmtime::component::Val::Bool(false)];
            make_f
                .call_concurrent(a, &[wasmtime::component::Val::U32(4)], &mut vals)
                .await?;
            let wasmtime::component::Val::Future(mut future) = vals.remove(0) else {
                panic!("expected future")
            };
            a.with(|mut x| future.close(&mut x))?;
            let mut vals = vec![wasmtime::component::Val::Bool(false)];
            make_s
                .call_concurrent(a, &[wasmtime::component::Val::U32(5)], &mut vals)
                .await?;
            let wasmtime::component::Val::Stream(mut stream) = vals.remove(0) else {
                panic!("expected stream")
            };
            a.with(|mut x| stream.close(&mut x))?;
            tokio::time::sleep(Duration::from_millis(350)).await;
            Ok(())
        })
        .await??;
    let tags = shared.tags.lock().unwrap().clone();
    assert!(
        tags.contains(&2004),
        "future writer did not see dropped reader: {tags:?}"
    );
    assert!(
        tags.contains(&3005),
        "stream writer did not see dropped reader: {tags:?}"
    );
    println!("closed future and stream handles: guest saw dropped reader");
    // Trap in one export, then see whether Wasmtime itself poisons the store.
    let (mut store, instance) = setup(&engine, &component, shared).await?;
    let idx = api_index(&instance, &mut store, "trap");
    let trap = instance.get_typed_func::<(), ()>(&mut store, &idx)?;
    let outcome = store
        .run_concurrent(async |a| trap.call_concurrent(a, ()).await)
        .await;
    assert!(outcome.is_err() || outcome.as_ref().unwrap().is_err());
    println!(
        "trap outcome={}",
        outcome
            .as_ref()
            .err()
            .map(|e| e.to_string())
            .or_else(|| outcome
                .as_ref()
                .ok()
                .and_then(|r| r.as_ref().err().map(|e| e.to_string())))
            .unwrap()
    );
    let idx = api_index(&instance, &mut store, "quick");
    let quick = instance.get_typed_func::<(u32,), (u32,)>(&mut store, &idx)?;
    let after = store
        .run_concurrent(async |a| quick.call_concurrent(a, (7,)).await)
        .await;
    println!("same store after trap={after:?}");
    Ok(())
}
