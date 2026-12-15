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
                if input == 500 {
                    // A durable pre-journal side effect proves each recovery
                    // attempt entered this unfinished step again.
                    watane::host::state::commit().expect("pre-commit trap marker");
                    panic!("fixture traps before the first step journal commit");
                }
                Ok::<u32, watane_durable::Failure>(input + 1)
            }).await?;
            let pause = if input == 99 {
                std::time::Duration::from_secs(2)
            } else {
                std::time::Duration::from_millis(100)
            };
            wf.sleep("pause", pause).await?;
            wf.step("second", || async {
                let count = read_count("second") + 1;
                write_count("second", count);
                if input == 100 {
                    watane::host::state::commit().expect("in-progress marker");
                    if count == 1 {
                        std::future::pending::<()>().await;
                    }
                }
                Ok::<u32, watane_durable::Failure>(first + 1)
            }).await
        }).recover_after(std::time::Duration::from_millis(100)).max_attempts(3);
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
    async fn kick(id: String, input: u32) -> String {
        let owner = watane::host::caller::identity().expect("caller identity");
        let input = input.to_string().into_bytes();
        match durable_engine().start("review", &id, &input, &owner).await {
            Ok(wait) => {
                drop(wait);
                "recorded".into()
            }
            Err(error) => format!("ERR:{error:?}"),
        }
    }
    async fn rejoin(id: String, input: u32) -> String {
        let owner = watane::host::caller::identity().expect("caller identity");
        let input = input.to_string().into_bytes();
        match durable_engine().start("review", &id, &input, &owner).await {
            Ok(wait) => match wait.await {
                Ok(Ok(bytes)) => String::from_utf8_lossy(&bytes).into_owned(),
                Ok(Err(error)) => format!("ERR:{error:?}"),
                Err(_) => "ERR:waiter dropped".into(),
            },
            Err(error) => format!("ERR:{error:?}"),
        }
    }
}
