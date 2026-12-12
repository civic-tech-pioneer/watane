//! A client that receives and uses a Claude session across one real mod link.
wit_bindgen::generate!({ path: "../../mods/s448-client/wit", world: "s448-client", generate_all });

struct Client;

impl exports::mods::s448_client::api::Guest for Client {
    async fn hold(launch: String) -> String {
        mods::s448_provider::api::hold(launch).await
    }
    async fn post_cancel() -> wit_bindgen::rt::async_support::StreamReader<Vec<u8>> {
        mods::s448_provider::api::post_cancel().await
    }
    async fn relay(launch: String) -> Result<watane::host::claude_session::Session, String> {
        mods::s448_provider::api::begin(launch).await
    }
    async fn begin(launch: String) -> String {
        let session = match mods::s448_provider::api::begin(launch).await {
            Ok(session) => session,
            Err(error) => return error,
        };
        let (mut events, _ended) = match session.events() {
            Ok(pair) => pair,
            Err(error) => return format!("events: {error:?}"),
        };
        let first = match events.next().await {
            Some(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            None => "no event".into(),
        };
        format!("{first}; once:{:?}", session.events().err())
    }
    async fn write(launch: String) -> String {
        let session = match mods::s448_provider::api::begin(launch).await {
            Ok(session) => session,
            Err(error) => return error,
        };
        let (mut events, _ended) = match session.events() {
            Ok(pair) => pair,
            Err(error) => return format!("events:{error:?}"),
        };
        let _ = events.next().await;
        if let Err(error) = session.say("hello".into()).await { return format!("say:{error:?}") }
        let mut event = String::new();
        for _ in 0..5 {
            let Some(bytes) = events.next().await else { break };
            event = String::from_utf8_lossy(&bytes).into_owned();
            if event.contains("\"type\":\"result\"") { break; }
        }
        if let Err(error) = session.interrupt().await { return format!("interrupt:{error:?}") }
        event
    }
    async fn consent(launch: String) -> String {
        let session = match mods::s448_provider::api::begin_consent(launch).await {
            Ok(session) => session,
            Err(error) => return error,
        };
        let (mut events, _) = match session.events() {
            Ok(pair) => pair,
            Err(error) => return format!("events:{error:?}"),
        };
        match events.next().await {
            Some(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            None => "no event".into(),
        }
    }
    async fn answer(launch: String) -> String {
        let session = match mods::s448_provider::api::begin(launch).await {
            Ok(session) => session,
            Err(error) => return error,
        };
        let (mut events, _) = session.events().expect("events");
        for _ in 0..4 {
            let Some(bytes) = events.next().await else { return "no ask".into() };
            let item = String::from_utf8_lossy(&bytes);
            if item.contains("\"type\":\"ask\"") {
                let answer = session.answer("1".into(), watane::host::claude_types::Decision::Deny("no".into())).await;
                let mut seen = Vec::new();
                for _ in 0..4 {
                    let Some(bytes) = events.next().await else { break };
                    seen.push(String::from_utf8_lossy(&bytes).into_owned());
                    if seen.iter().any(|item| item.contains("ask-resolved"))
                        && seen.iter().any(|item| item.contains("\"type\":\"result\"")) { break }
                }
                return format!("{answer:?};{}", seen.join(";"));
            }
        }
        "no ask".into()
    }
    async fn turn(launch: String) -> String {
        let session = mods::s448_provider::api::begin(launch).await.expect("session");
        let (mut events, _) = session.events().expect("events");
        let _ = events.next().await;
        session.say("hello".into()).await.expect("say");
        watane::host::caller::on_cancel().await;
        assert!(watane::host::caller::cancelled());
        // The channel cancellation closes events; a stale task must not be
        // allowed to send another line to the fake Claude process.
        let _ = session.say("POST-CANCEL".into()).await;
        "ended".into()
    }
}

export!(Client);
