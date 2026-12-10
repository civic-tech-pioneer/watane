//! A 0.2.0 Claude session provider for the real linked-resource test.
wit_bindgen::generate!({ path: "../../mods/s448-provider/wit", world: "s448-provider", generate_all });

struct Provider;

impl exports::mods::s448_provider::api::Guest for Provider {
    async fn begin(launch: String) -> Result<watane::host::claude_session::Session, String> {
        let starting = watane::host::claude_code::start(&launch)
            .map_err(|error| format!("{error:?}"))?;
        starting.session.await.map_err(|error| format!("{error:?}"))
    }
    async fn hidden() -> u32 { 17 }
}

export!(Provider);
