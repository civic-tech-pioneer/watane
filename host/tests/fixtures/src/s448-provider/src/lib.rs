//! A 0.2.0 Claude session provider for the real linked-resource test.
wit_bindgen::generate!({ path: "../../mods/s448-provider/wit", world: "s448-provider", generate_all });

struct Provider;

impl exports::mods::s448_provider::api::Guest for Provider {
    async fn begin(launch: String) -> Result<watane::host::claude_session::Session, String> {
        let starting = watane::host::claude_code::start(&launch)
            .map_err(|error| format!("{error:?}"))?;
        starting.session.await.map_err(|error| format!("{error:?}"))
    }
    async fn begin_consent(launch: String) -> Result<watane::host::claude_session::Session, String> {
        let starting = watane::host::claude_code::start(&launch)
            .map_err(|error| format!("{error:?}"))?;
        let mut progress = starting.progress;
        let pending = progress.next().await;
        if !matches!(pending, Some(watane::host::claude_types::Progress::ConsentPending(_))) {
            return Err(format!("missing consent progress: {pending:?}"));
        }
        starting.session.await.map_err(|error| format!("{error:?}"))
    }
    async fn hidden() -> u32 { 17 }
    async fn fail_after_start(launch: String) -> u32 {
        let _starting = watane::host::claude_code::start(&launch).expect("start accepted");
        panic!("S448 deliberate failure after start");
    }
    async fn watch(launch: String) -> String {
        let starting = match watane::host::claude_code::start(&launch) {
            Ok(starting) => starting,
            Err(error) => return format!("start:{error:?}"),
        };
        let session = match starting.session.await {
            Ok(session) => session,
            Err(error) => return format!("future:{error:?}"),
        };
        let (mut events, ended) = match session.events() {
            Ok(pair) => pair,
            Err(error) => return format!("events:{error:?}"),
        };
        let _ = events.next().await;
        if let Err(error) = session.say("watch-ready".into()).await {
            return format!("say:{error:?}");
        }
        while events.next().await.is_some() {}
        format!("{:?}", ended.await)
    }
}

export!(Provider);
