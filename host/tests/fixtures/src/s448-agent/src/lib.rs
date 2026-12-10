wit_bindgen::generate!({ path: "../../mods/s448-agent/wit", world: "agent", generate_all });

struct Agent;
impl exports::mods::agent::api::Guest for Agent {
    async fn ask_manage() -> wit_bindgen::rt::async_support::StreamReader<Vec<u8>> {
        watane::host::agent_access::ask(watane::host::agent_access::Question::Manage)
            .await.expect("manage ask")
    }
}
export!(Agent);
