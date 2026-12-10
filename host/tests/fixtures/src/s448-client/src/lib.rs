//! A client that receives and uses a Claude session across one real mod link.
wit_bindgen::generate!({ path: "../../mods/s448-client/wit", world: "s448-client", generate_all });

struct Client;

impl exports::mods::s448_client::api::Guest for Client {
    async fn begin(launch: String) -> String {
        let session = match mods::s448_provider::api::begin(launch).await {
            Ok(session) => session,
            Err(error) => return error,
        };
        let (mut events, _ended) = match session.events() {
            Ok(pair) => pair,
            Err(error) => return format!("events: {error:?}"),
        };
        match events.next().await {
            Some(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            None => "no event".into(),
        }
    }
}

export!(Client);
