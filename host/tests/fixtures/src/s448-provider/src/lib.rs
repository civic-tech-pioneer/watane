//! A 0.2.0 Claude session provider for the real linked-resource test.
wit_bindgen::generate!({ path: "../../mods/s448-provider/wit", world: "s448-provider", generate_all });

struct Provider;

static HELD: std::sync::Mutex<Option<watane::host::claude_session::Session>> =
    std::sync::Mutex::new(None);
static HELD_PROGRESS: std::sync::Mutex<Vec<wit_bindgen::rt::async_support::StreamReader<watane::host::claude_types::Progress>>> =
    std::sync::Mutex::new(Vec::new());
static POST_CANCEL_DONE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static POST_CANCEL_STARTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static POST_CANCEL_AWOKE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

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
        if launch.contains("\"extra-workspaces\"") {
            // Await the resource before reading progress: two queued consent
            // statuses must not block a completed start or replace each other.
            let session = starting.session.await.map_err(|error| format!("{error:?}"))?;
            let first = progress.next().await;
            let second = progress.next().await;
            let (Some(watane::host::claude_types::Progress::ConsentPending(a)),
                 Some(watane::host::claude_types::Progress::ConsentPending(b))) = (&first, &second) else {
                return Err(format!("missing distinct consent progress: {first:?}, {second:?}"));
            };
            if a == b { return Err(format!("duplicate consent progress: {first:?}, {second:?}")); }
            if let Some(extra) = progress.next().await {
                return Err(format!("unexpected third consent progress: {extra:?}"));
            }
            return Ok(session);
        }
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
    async fn fail_after_pending(launch: String) -> u32 {
        let starting = watane::host::claude_code::start(&launch).expect("start accepted");
        let mut progress = starting.progress;
        assert!(progress.next().await.is_some(), "consent must be pending");
        panic!("S448 deliberate failure while workspace consent is pending");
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
    async fn drop_future(launch: String) -> String {
        match watane::host::claude_code::start(&launch) {
            Ok(starting) => { drop(starting); "dropped".into() }
            Err(error) => format!("{error:?}"),
        }
    }
    async fn drop_session(launch: String) -> String {
        match Self::begin(launch).await {
            Ok(session) => { drop(session); "dropped".into() }
            Err(error) => error,
        }
    }
    async fn hold(launch: String) -> String {
        let session = Self::begin(launch).await.expect("session");
        *HELD.lock().expect("held session lock") = Some(session);
        POST_CANCEL_DONE.store(false, std::sync::atomic::Ordering::SeqCst);
        POST_CANCEL_STARTED.store(false, std::sync::atomic::Ordering::SeqCst);
        POST_CANCEL_AWOKE.store(false, std::sync::atomic::Ordering::SeqCst);
        "held".into()
    }
    async fn post_cancel() -> wit_bindgen::rt::async_support::StreamReader<Vec<u8>> {
        let (writer, reader) = wit_stream::new();
        drop(wit_bindgen::rt::async_support::spawn_local(async move {
            let mut writer = writer;
            let _ = writer.write_one(vec![1]).await;
            POST_CANCEL_STARTED.store(true, std::sync::atomic::Ordering::SeqCst);
            watane::host::caller::on_cancel().await;
            POST_CANCEL_AWOKE.store(true, std::sync::atomic::Ordering::SeqCst);
            let session = HELD.lock().expect("held session lock").take().expect("held session");
            let _ = session.say("POST-CANCEL".into()).await;
            *HELD.lock().expect("held session lock") = Some(session);
            POST_CANCEL_DONE.store(true, std::sync::atomic::Ordering::SeqCst);
        }));
        reader
    }
    async fn post_cancel_events() -> wit_bindgen::rt::async_support::StreamReader<Vec<u8>> {
        let (writer, reader) = wit_stream::new();
        drop(wit_bindgen::rt::async_support::spawn_local(async move {
            let mut writer = writer;
            let _ = writer.write_one(vec![1]).await;
            POST_CANCEL_STARTED.store(true, std::sync::atomic::Ordering::SeqCst);
            watane::host::caller::on_cancel().await;
            POST_CANCEL_AWOKE.store(true, std::sync::atomic::Ordering::SeqCst);
            let session = HELD.lock().expect("held session lock").take().expect("held session");
            let answer = session.events();
            drop(answer);
            *HELD.lock().expect("held session lock") = Some(session);
            POST_CANCEL_DONE.store(true, std::sync::atomic::Ordering::SeqCst);
        }));
        reader
    }
    async fn post_cancel_direct() -> String {
        POST_CANCEL_STARTED.store(true, std::sync::atomic::Ordering::SeqCst);
        watane::host::caller::on_cancel().await;
        POST_CANCEL_AWOKE.store(true, std::sync::atomic::Ordering::SeqCst);
        let session = HELD.lock().expect("held session lock").take().expect("held session");
        let answer = session.say("POST-CANCEL".into()).await;
        *HELD.lock().expect("held session lock") = Some(session);
        POST_CANCEL_DONE.store(true, std::sync::atomic::Ordering::SeqCst);
        format!("{answer:?}")
    }
    async fn post_cancel_done() -> bool {
        POST_CANCEL_DONE.load(std::sync::atomic::Ordering::SeqCst)
    }
    async fn post_cancel_started() -> bool {
        POST_CANCEL_STARTED.load(std::sync::atomic::Ordering::SeqCst)
    }
    async fn post_cancel_awoke() -> bool {
        POST_CANCEL_AWOKE.load(std::sync::atomic::Ordering::SeqCst)
    }
    async fn release() {
        HELD.lock().expect("held session lock").take();
    }
    async fn trap_kept(launch: String) -> u32 {
        assert_eq!(Self::hold(launch).await, "held");
        panic!("S448 deliberate trap with a kept session");
    }
    async fn drop_progress_only(launch: String) -> String {
        let starting = watane::host::claude_code::start(&launch).expect("start accepted");
        drop(starting.progress);
        format!("{:?}", starting.session.await)
    }
    async fn drop_future_only(launch: String) -> String {
        let starting = watane::host::claude_code::start(&launch).expect("start accepted");
        HELD_PROGRESS.lock().expect("progress lock").push(starting.progress);
        drop(starting.session);
        "future-dropped".into()
    }
    async fn release_progress() {
        HELD_PROGRESS.lock().expect("progress lock").clear();
    }
}

export!(Provider);
