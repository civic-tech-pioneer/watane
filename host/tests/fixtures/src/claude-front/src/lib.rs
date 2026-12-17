//! A 0.2.0 Claude client whose plan displays the provider's grants.
wit_bindgen::generate!({ path: "../../mods/claude-front/wit", world: "claude-front", generate_all });

struct Front;

impl exports::mods::claude_front::api::Guest for Front {
    async fn run() -> bool {
        let _stream = mods::claude::api::start("{}".into()).await;
        true
    }
}

export!(Front);
