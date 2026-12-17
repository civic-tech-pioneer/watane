//! Relays async toolbox calls from another mod (TECHNICAL 19.5).

wit_bindgen::generate!({ path: "../../mods/toolbox-front/wit", world: "toolbox-front", generate_all });

struct Front;

impl exports::mods::toolbox_front::api::Guest for Front {
    async fn probe(toolsets: Vec<String>) -> String {
        mods::toolbox::api::probe(toolsets).await
    }

    async fn call(toolsets: Vec<String>, key: String, tool: String, args: String) -> String {
        mods::toolbox::api::call(toolsets, key, tool, args).await
    }
}

export!(Front);
