use wasmtime::{Config, Engine, Store, component::{Component, Linker}};

#[tokio::main(flavor = "current_thread")]
async fn main() -> wasmtime::Result<()> {
    let mut config = Config::new();
    config.wasm_component_model_async(true);
    let engine = Engine::new(&config)?;
    let bytes = wat::parse_str("(component (core module $m (func (export \"f\"))) (core instance $i (instantiate $m)) (func (export \"f\") (canon lift (core func $i \"f\"))))")?;
    let component = Component::new(&engine, bytes)?;
    let linker = Linker::<()>::new(&engine);
    let mut store = Store::new(&engine, ());
    let instance = linker.instantiate(&mut store, &component)?;
    let f = instance.get_typed_func::<(), ()>(&mut store, "f")?;
    store.run_concurrent(async |accessor| {
        f.call_concurrent(accessor, ()).await?;
        f.call_concurrent(accessor, ()).await?;
        Ok::<_, wasmtime::Error>(())
    }).await??;
    println!("two calls completed on one store under run_concurrent; wasmtime 48.0.11");
    Ok(())
}
