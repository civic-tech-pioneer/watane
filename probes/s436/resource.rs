//! Moves one host-defined resource from one guest instance/store into another.
use wasmtime::{
    Config, Engine, Store,
    component::{Component, Linker, Resource, ResourceType},
};
use wasmtime_wasi::{ResourceTable, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

struct State {
    ctx: WasiCtx,
    table: ResourceTable,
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
) -> wasmtime::Result<(
    Store<State>,
    wasmtime::component::TypedFunc<(Resource<u32>,), (Resource<u32>,)>,
)> {
    let mut linker = Linker::<State>::new(engine);
    wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;
    wasmtime_wasi::p3::add_to_linker(&mut linker)?;
    let mut host = linker.instance("probe:s436/host")?;
    host.resource("token", ResourceType::host::<u32>(), |_, _| Ok(()))?;
    host.func_wrap("tag", |_, (_id,): (u32,)| Ok(()))?;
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
        },
    );
    let instance = linker.instantiate_async(&mut store, component).await?;
    let api = instance
        .get_export_index(&mut store, None, "probe:s436/api")
        .unwrap();
    let forward = instance
        .get_export_index(&mut store, Some(&api), "forward-resource")
        .unwrap();
    let forward =
        instance.get_typed_func::<(Resource<u32>,), (Resource<u32>,)>(&mut store, &forward)?;
    Ok((store, forward))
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
    let (mut store_a, forward_a) = setup(&engine, &component).await?;
    let (token,) = store_a
        .run_concurrent(async |a| {
            forward_a
                .call_concurrent(a, (Resource::<u32>::new_own(436),))
                .await
        })
        .await??;
    assert_eq!(token.rep(), 436);
    let (mut store_b, forward_b) = setup(&engine, &component).await?;
    let (token,) = store_b
        .run_concurrent(async |a| forward_b.call_concurrent(a, (token,)).await)
        .await??;
    assert_eq!(token.rep(), 436);
    println!(
        "resource rep={} moved from store A through store B",
        token.rep()
    );
    Ok(())
}
