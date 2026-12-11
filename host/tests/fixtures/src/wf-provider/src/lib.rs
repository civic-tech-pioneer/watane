//! A workflow provider fixture using the maker's optional durable library (TECHNICAL 19.6).

watane_durable::export_workflows! {
    path: "../../mods/wf-provider/wit",
    world: "wf-provider",
    registry: {
        let mut registry = watane_durable::Registry::default();
        watane_durable::register(&mut registry, "review", "v1", |mut wf: watane_durable::Workflow, input: u32| async move {
            let first = wf.step("first", || async {
                let count = read_count("first") + 1;
                write_count("first", count);
                Ok::<u32, watane_durable::Failure>(input + 1)
            }).await?;
            wf.sleep("pause", std::time::Duration::from_millis(100)).await?;
            wf.step("second", || async {
                let count = read_count("second") + 1;
                write_count("second", count);
                Ok::<u32, watane_durable::Failure>(first + 1)
            }).await
        });
        registry
    }
}

fn read_count(key: &str) -> u32 {
    watane::host::state::get(key)
        .expect("state get")
        .and_then(|bytes| bytes.try_into().ok().map(u32::from_be_bytes))
        .unwrap_or(0)
}
fn write_count(key: &str, count: u32) {
    watane::host::state::put(key, &count.to_be_bytes()).expect("state put");
}

impl exports::mods::wf_provider::api::Guest for DurableExport {
    async fn counts() -> (u32, u32) {
        (read_count("first"), read_count("second"))
    }
}
