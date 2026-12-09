//! Exhausts the internal concurrent resource table with host-created future handles.
use wasmtime::{
    Config, Engine, Store,
    component::{FutureReader, ResourceTable},
};
fn main() -> wasmtime::Result<()> {
    let mut config = Config::new();
    config
        .wasm_component_model_async(true)
        .concurrency_support(true);
    let engine = Engine::new(&config)?;
    let mut store = Store::new(&engine, ());
    let mut readers: Vec<FutureReader<u32>> = Vec::new();
    let err = loop {
        match FutureReader::new(&mut store, std::future::pending::<wasmtime::Result<u32>>()) {
            Ok(reader) => readers.push(reader),
            Err(err) => break err,
        }
        if readers.len() > 400_000 {
            return Err(wasmtime::Error::msg("exceeded expected table bound"));
        }
    };
    let table_size = store.concurrent_state_table_size();
    println!(
        "default ResourceTable max={} futures={} concurrent table size={} error={err:#}",
        ResourceTable::new().max_capacity(),
        readers.len(),
        table_size
    );
    #[cfg(not(feature = "v51"))]
    assert_eq!(readers.len(), 333_333);
    #[cfg(not(feature = "v51"))]
    assert!(err.to_string().contains("resource table has no free keys"));
    #[cfg(feature = "v51")]
    assert_eq!(readers.len(), 100_000);
    #[cfg(feature = "v51")]
    assert!(err.to_string().contains("store handle limit exceeded"));
    assert!(table_size <= 1_000_000);
    Ok(())
}
