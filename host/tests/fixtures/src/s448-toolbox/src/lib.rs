wit_bindgen::generate!({ path: "../../mods/s448-toolbox/wit", world: "s448-toolbox", generate_all });

struct Toolbox;
static HELD_TOOLSET: std::sync::Mutex<Option<watane::host::agent_tools::Toolset>> =
    std::sync::Mutex::new(None);
static HELD_PROGRESS: std::sync::Mutex<Vec<wit_bindgen::rt::async_support::StreamReader<watane::host::claude_types::Progress>>> =
    std::sync::Mutex::new(Vec::new());
static POST_CANCEL_STARTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static POST_CANCEL_AWOKE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static POST_CANCEL_DONE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static POST_CANCEL_RESULT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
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
        let opening = watane::host::agent_tools::open(&["limit".into()]).expect("open");
        let toolset = opening.toolset.await.expect("ready toolset");
        let calls = (0..33).map(|i| {
            toolset.call(format!("k{i}"), "toolbox_api_spin".into(), r#"{"ms":4000}"#.into())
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
    async fn drop_progress_only() -> String {
        let opening = watane::host::agent_tools::open(&["t".into()]).expect("open accepted");
        drop(opening.progress);
        format!("{:?}", opening.toolset.await)
    }
    async fn drop_future_only() -> String {
        let opening = watane::host::agent_tools::open(&["t".into()]).expect("open accepted");
        HELD_PROGRESS.lock().expect("progress lock").push(opening.progress);
        drop(opening.toolset);
        "future-dropped".into()
    }
    async fn release_progress() {
        HELD_PROGRESS.lock().expect("progress lock").clear();
    }
    async fn hold_toolset() -> String {
        let opening = watane::host::agent_tools::open(&["t".into()]).expect("open accepted");
        let toolset = opening.toolset.await.expect("ready toolset");
        *HELD_TOOLSET.lock().expect("toolset lock") = Some(toolset);
        POST_CANCEL_STARTED.store(false, std::sync::atomic::Ordering::SeqCst);
        POST_CANCEL_AWOKE.store(false, std::sync::atomic::Ordering::SeqCst);
        POST_CANCEL_DONE.store(false, std::sync::atomic::Ordering::SeqCst);
        "held".into()
    }
    async fn post_cancel_call() -> wit_bindgen::rt::async_support::StreamReader<Vec<u8>> {
        let (writer, reader) = wit_stream::new();
        drop(wit_bindgen::rt::async_support::spawn_local(async move {
            let mut writer = writer;
            let _ = writer.write_one(vec![1]).await;
            POST_CANCEL_STARTED.store(true, std::sync::atomic::Ordering::SeqCst);
            watane::host::caller::on_cancel().await;
            POST_CANCEL_AWOKE.store(true, std::sync::atomic::Ordering::SeqCst);
            let toolset = HELD_TOOLSET.lock().expect("toolset lock").take().expect("held toolset");
            let answer = toolset.call("fence".into(), "s448-tool-fence_api_mark".into(), "{}".into()).await;
            *POST_CANCEL_RESULT.lock().expect("result lock") = format!("{answer:?}");
            *HELD_TOOLSET.lock().expect("toolset lock") = Some(toolset);
            POST_CANCEL_DONE.store(true, std::sync::atomic::Ordering::SeqCst);
        }));
        reader
    }
    async fn post_cancel_describe() -> wit_bindgen::rt::async_support::StreamReader<Vec<u8>> {
        let (writer, reader) = wit_stream::new();
        drop(wit_bindgen::rt::async_support::spawn_local(async move {
            let mut writer = writer;
            let _ = writer.write_one(vec![1]).await;
            POST_CANCEL_STARTED.store(true, std::sync::atomic::Ordering::SeqCst);
            watane::host::caller::on_cancel().await;
            POST_CANCEL_AWOKE.store(true, std::sync::atomic::Ordering::SeqCst);
            let toolset = HELD_TOOLSET.lock().expect("toolset lock").take().expect("held toolset");
            let answer = toolset.describe();
            *POST_CANCEL_RESULT.lock().expect("result lock") = format!("{answer:?}");
            *HELD_TOOLSET.lock().expect("toolset lock") = Some(toolset);
            POST_CANCEL_DONE.store(true, std::sync::atomic::Ordering::SeqCst);
        }));
        reader
    }
    async fn post_cancel_started() -> bool {
        POST_CANCEL_STARTED.load(std::sync::atomic::Ordering::SeqCst)
    }
    async fn post_cancel_awoke() -> bool {
        POST_CANCEL_AWOKE.load(std::sync::atomic::Ordering::SeqCst)
    }
    async fn post_cancel_done() -> bool {
        POST_CANCEL_DONE.load(std::sync::atomic::Ordering::SeqCst)
    }
    async fn post_cancel_result() -> String {
        POST_CANCEL_RESULT.lock().expect("result lock").clone()
    }
    async fn release_toolset() {
        HELD_TOOLSET.lock().expect("toolset lock").take();
    }
}
export!(Toolbox);
