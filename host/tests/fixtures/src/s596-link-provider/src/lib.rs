//! A provider returns a Claude session and its host-generated identity through a mod link.
wit_bindgen::generate!({ path: "../../mods/s596-link-provider/wit", world: "s596-link-provider", generate_all });
struct Provider;
static HELD: std::sync::Mutex<Vec<watane::host::agent_tools::Toolset>> =
    std::sync::Mutex::new(Vec::new());
impl exports::mods::s596_link_provider::api::Guest for Provider {
    async fn start(
        launch: String,
    ) -> Result<exports::mods::s596_link_provider::api::IdentifiedSession, String> {
        let opening = watane::host::agent_tools::open(&["t".into()])
            .map_err(|error| format!("open:{error:?}"))?;
        let tools = opening
            .toolset
            .await
            .map_err(|error| format!("toolset:{error:?}"))?;
        let starting = watane::host::claude_code::start_with_tools(&launch, &tools)
            .map_err(|error| format!("start:{error:?}"))?;
        let identified = starting
            .session
            .await
            .map_err(|error| format!("session:{error:?}"))?;
        HELD.lock().expect("toolset lock").push(tools);
        Ok(exports::mods::s596_link_provider::api::IdentifiedSession {
            session: identified.session,
            identity: identified.identity,
        })
    }
    async fn start_wrong(
        launch: String,
    ) -> Result<exports::mods::s596_link_provider::api::IdentifiedSession, String> {
        let mut identified = Self::start(launch).await?;
        identified.identity = format!("agent:h{}", "0".repeat(30));
        Ok(identified)
    }
}
export!(Provider);
