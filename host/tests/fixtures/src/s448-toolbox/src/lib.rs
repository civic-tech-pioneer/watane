wit_bindgen::generate!({ path: "../../mods/s448-toolbox/wit", world: "s448-toolbox", generate_all });

struct Toolbox;
impl exports::mods::s448_toolbox::api::Guest for Toolbox {
    async fn probe() -> String {
        let opening = match watane::host::agent_tools::open(&["t".into()]) {
            Ok(opening) => opening,
            Err(error) => return format!("open:{error:?}"),
        };
        let mut progress = opening.progress;
        let first = progress.next().await;
        let toolset = match opening.toolset.await {
            Ok(toolset) => toolset,
            Err(error) => return format!("future:{error:?}; progress:{first:?}"),
        };
        let count = match toolset.describe() {
            Ok(tools) => tools.len(),
            Err(error) => return format!("describe:{error:?}; progress:{first:?}"),
        };
        let called = toolset.call("k".into(), "tool_api_hello".into(), r#"{"name":"Ada"}"#.into()).await;
        format!("progress:{first:?}; count:{count}; call:{called:?}")
    }
    async fn probe_progress() -> String {
        let opening = watane::host::agent_tools::open(&["t".into(), "u".into()]).expect("open");
        let mut progress = opening.progress;
        opening.toolset.await.expect("ready toolset");
        let mut seen = Vec::new();
        while let Some(item) = progress.next().await {
            seen.push(format!("{item:?}"));
        }
        seen.join("|")
    }
    async fn probe_limit() -> u32 {
        let opening = watane::host::agent_tools::open(&["t".into()]).expect("open");
        let toolset = opening.toolset.await.expect("ready toolset");
        let calls = (0..33).map(|i| {
            toolset.call(format!("k{i}"), "tool_api_slow".into(), r#"{"ms":200}"#.into())
        });
        futures::future::join_all(calls).await.into_iter().filter(|result| {
            matches!(result, Err(watane::host::agent_tools::ToolsError::Refused(
                watane::host::refusal::Code::LimitToolCalls
            )))
        }).count() as u32
    }
    async fn probe_withdraw() -> String {
        let opening = watane::host::agent_tools::open(&["t".into()]).expect("open");
        let toolset = opening.toolset.await.expect("ready toolset");
        let _ = toolset.call("slow".into(), "tool_api_slow".into(), r#"{"ms":500}"#.into()).await;
        format!("{:?}", toolset.describe())
    }
    async fn fail_after_open() -> u32 {
        let opening = watane::host::agent_tools::open(&["t".into()]).expect("open accepted");
        let mut progress = opening.progress;
        assert!(progress.next().await.is_some(), "consent must be pending");
        panic!("S448 deliberate failure while toolset consent is pending");
    }
    async fn drop_pending() -> String {
        let opening = watane::host::agent_tools::open(&["t".into()]).expect("open accepted");
        let mut progress = opening.progress;
        assert!(progress.next().await.is_some(), "consent must be pending");
        drop(opening.toolset);
        drop(progress);
        "dropped".into()
    }
}
export!(Toolbox);
