//! Runs the S436 async guest on one long-lived component store.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use wasmtime::{
    AsContextMut, Config, Engine, Store,
    component::{Component, Linker, ResourceType, TaskGroupHook, TaskGroupId},
};
use wasmtime_wasi::{ResourceTable, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

#[derive(Clone, Debug)]
struct Call {
    caller: &'static str,
    origin: &'static str,
    staged: u32,
}

struct State {
    calls: HashMap<TaskGroupId, Call>,
    committed: Vec<(String, u32)>,
    tags: Vec<(String, u32)>,
    ctx: WasiCtx,
    table: ResourceTable,
    current: Arc<Mutex<Option<TaskGroupId>>>,
}

struct Hook(Arc<Mutex<Option<TaskGroupId>>>);
impl TaskGroupHook for Hook {
    fn handle_start(&mut self, _: TaskGroupId) -> wasmtime::Result<()> {
        Ok(())
    }
    fn handle_enter(&mut self, id: TaskGroupId) -> wasmtime::Result<()> {
        *self.0.lock().unwrap() = Some(id);
        Ok(())
    }
    fn handle_exit(&mut self, _: TaskGroupId) -> wasmtime::Result<()> {
        *self.0.lock().unwrap() = None;
        Ok(())
    }
    fn handle_finish(&mut self, _: TaskGroupId) -> wasmtime::Result<()> {
        Ok(())
    }
}

impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.ctx,
            table: &mut self.table,
        }
    }
}

fn call_for(mut state: impl AsContextMut<Data = State>) -> wasmtime::Result<TaskGroupId> {
    state
        .as_context_mut()
        .data()
        .current
        .lock()
        .unwrap()
        .ok_or_else(|| wasmtime::Error::msg("no current task group"))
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
        .unwrap_or_else(|| "probes/s436/guest/target/wasm32-wasip2/release/s436_guest.wasm".into());
    let component = Component::from_file(&engine, path)?;
    let mut linker = Linker::<State>::new(&engine);
    wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;
    wasmtime_wasi::p3::add_to_linker(&mut linker)?;
    let mut host = linker.instance("probe:s436/host")?;
    host.resource("token", ResourceType::host::<u32>(), |_, _| Ok(()))?;
    host.func_wrap("tag", |mut store, (id,): (u32,)| {
        let task = call_for(&mut store)?;
        let call = store
            .data_mut()
            .calls
            .get_mut(&task)
            .ok_or_else(|| wasmtime::Error::msg("missing task context"))?;
        let caller = call.caller.to_owned();
        if id < 1000 {
            call.staged = id + 10;
        }
        store.data_mut().tags.push((caller, id));
        Ok(())
    })?;
    host.func_wrap_concurrent("wait", |accessor, (id,): (u32,)| {
        Box::pin(async move {
            let task = accessor.with(|mut a| call_for(&mut a))?;
            let delay = if id == 1 {
                Duration::from_secs(
                    std::env::var("S436_WAIT_SECS")
                        .ok()
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(125),
                )
            } else {
                Duration::from_millis(100)
            };
            tokio::time::sleep(delay).await;
            accessor.with(|mut a| {
                let call = a
                    .data_mut()
                    .calls
                    .get_mut(&task)
                    .ok_or_else(|| wasmtime::Error::msg("lost task context"))?;
                call.staged = id + 10;
                Ok::<_, wasmtime::Error>(())
            })?;
            Ok((id + 10,))
        })
    })?;
    host.func_wrap_async("wait-sync", |mut store, (id,): (u32,)| {
        Box::new(async move {
            let task = call_for(&mut store)?;
            tokio::time::sleep(Duration::from_millis(700)).await;
            let _ = task;
            Ok((id + 20,))
        })
    })?;
    let current = Arc::new(Mutex::new(None));
    let mut store = Store::new(
        &engine,
        State {
            calls: HashMap::new(),
            committed: Vec::new(),
            tags: Vec::new(),
            ctx: WasiCtxBuilder::new().build(),
            table: ResourceTable::new(),
            current: current.clone(),
        },
    );
    store.task_group_hook(Hook(current));
    let instance = linker.instantiate_async(&mut store, &component).await?;
    let api = instance
        .get_export_index(&mut store, None, "probe:s436/api")
        .unwrap();
    let wait = instance
        .get_export_index(&mut store, Some(&api), "wait-and-return")
        .unwrap();
    let quick = instance
        .get_export_index(&mut store, Some(&api), "quick")
        .unwrap();
    let sync = instance
        .get_export_index(&mut store, Some(&api), "sync-wait")
        .unwrap();
    let background = instance
        .get_export_index(&mut store, Some(&api), "start-background")
        .unwrap();
    let timer = instance
        .get_export_index(&mut store, None, "probe:s436/timer-sink")
        .unwrap();
    let fired = instance
        .get_export_index(&mut store, Some(&timer), "fired")
        .unwrap();
    let wait = instance.get_typed_func::<(u32,), (u32,)>(&mut store, &wait)?;
    let quick = instance.get_typed_func::<(u32,), (u32,)>(&mut store, &quick)?;
    let sync = instance.get_typed_func::<(u32,), (u32,)>(&mut store, &sync)?;
    let background = instance.get_typed_func::<(u32,), (u32,)>(&mut store, &background)?;
    let fired = instance.get_typed_func::<(u32,), ()>(&mut store, &fired)?;
    let start = Instant::now();
    store
        .run_concurrent(async |accessor| -> wasmtime::Result<()> {
            let slow = accessor.with(|mut a| wait.start_call_concurrent(&mut a, (1,)))?;
            let fast = accessor.with(|mut a| quick.start_call_concurrent(&mut a, (2,)))?;
            accessor.with(|mut a| {
                a.data_mut().calls.insert(
                    slow.group(),
                    Call {
                        caller: "alice",
                        origin: "page-a",
                        staged: 0,
                    },
                );
                a.data_mut().calls.insert(
                    fast.group(),
                    Call {
                        caller: "bob",
                        origin: "page-b",
                        staged: 0,
                    },
                );
            });
            let slow_task = slow.group();
            let fast_task = fast.group();
            let slow_future = async { wait.finish_call_concurrent(accessor, slow).await };
            let fast_future = async {
                let result = quick.finish_call_concurrent(accessor, fast).await?;
                accessor.with(|mut a| {
                    let call = a.data_mut().calls.remove(&fast_task).unwrap();
                    assert_eq!((call.caller, call.origin), ("bob", "page-b"));
                    a.data_mut()
                        .committed
                        .push((call.caller.into(), call.staged));
                });
                println!("fast returned at {:?}: {:?}", start.elapsed(), result);
                Ok::<_, wasmtime::Error>(result)
            };
            let (slow_result, fast_result) = tokio::join!(slow_future, fast_future);
            assert_eq!(fast_result?, (3,));
            assert_eq!(slow_result?, (11,));
            accessor.with(|mut a| {
                let call = a.data_mut().calls.remove(&slow_task).unwrap();
                assert_eq!((call.caller, call.origin), ("alice", "page-a"));
                a.data_mut()
                    .committed
                    .push((call.caller.into(), call.staged));
            });
            let sync_call = accessor.with(|mut a| sync.start_call_concurrent(&mut a, (3,)))?;
            accessor.with(|mut a| {
                a.data_mut().calls.insert(
                    sync_call.group(),
                    Call {
                        caller: "carol",
                        origin: "page-c",
                        staged: 0,
                    },
                );
            });
            let sync_task = sync_call.group();
            let sync_start = Instant::now();
            let sync_future = sync.finish_call_concurrent(accessor, sync_call);
            let quick_future = async {
                tokio::time::sleep(Duration::from_millis(50)).await;
                let q = accessor.with(|mut a| quick.start_call_concurrent(&mut a, (6,)))?;
                accessor.with(|mut a| {
                    a.data_mut().calls.insert(
                        q.group(),
                        Call {
                            caller: "erin",
                            origin: "page-e",
                            staged: 0,
                        },
                    );
                });
                let task = q.group();
                let result = quick.finish_call_concurrent(accessor, q).await?;
                accessor.with(|mut a| {
                    a.data_mut().calls.remove(&task);
                });
                Ok::<_, wasmtime::Error>((result, sync_start.elapsed()))
            };
            let (sync_result, quick_result) = tokio::join!(sync_future, quick_future);
            let (quick_result, quick_elapsed) = quick_result?;
            assert_eq!(quick_result, (7,));
            println!("quick during sync wait returned after {:?}", quick_elapsed);
            assert!(quick_elapsed >= Duration::from_millis(650));
            let sync_result = sync_result?;
            assert_eq!(sync_result, (23,));
            accessor.with(|mut a| {
                a.data_mut().calls.remove(&sync_task);
            });
            let bg = accessor.with(|mut a| background.start_call_concurrent(&mut a, (4,)))?;
            accessor.with(|mut a| {
                a.data_mut().calls.insert(
                    bg.group(),
                    Call {
                        caller: "dana",
                        origin: "page-d",
                        staged: 0,
                    },
                );
            });
            assert_eq!(background.finish_call_concurrent(accessor, bg).await?, (5,));
            println!("background export returned at {:?}", start.elapsed());
            let timer_call = accessor.with(|mut a| fired.start_call_concurrent(&mut a, (5,)))?;
            accessor.with(|mut a| {
                a.data_mut().calls.insert(
                    timer_call.group(),
                    Call {
                        caller: "timer",
                        origin: "clock",
                        staged: 0,
                    },
                );
            });
            fired.finish_call_concurrent(accessor, timer_call).await?;
            println!("timer fired returned at {:?}", start.elapsed());
            tokio::time::sleep(Duration::from_millis(300)).await;
            Ok(())
        })
        .await??;
    println!(
        "elapsed={:?} tags={:?} committed={:?}",
        start.elapsed(),
        store.data().tags,
        store.data().committed
    );
    assert!(
        start.elapsed()
            >= Duration::from_secs(
                std::env::var("S436_WAIT_SECS")
                    .ok()
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(125)
                    .saturating_sub(5)
            )
    );
    assert!(store.data().tags.contains(&("dana".into(), 1004)));
    assert!(store.data().tags.contains(&("timer".into(), 1005)));
    assert_eq!(
        store.data().committed,
        [("bob".into(), 12), ("alice".into(), 11)]
    );
    Ok(())
}
