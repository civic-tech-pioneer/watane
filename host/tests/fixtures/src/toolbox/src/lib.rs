//! Exercises the async host toolset resource (TECHNICAL 19.5).

wit_bindgen::generate!({ path: "../../mods/toolbox/wit", world: "toolbox", generate_all });

struct Toolbox;

impl exports::mods::toolbox::api::Guest for Toolbox {
    async fn probe(toolsets: Vec<String>) -> String {
        let opening = match watane::host::agent_tools::open(&toolsets) {
            Ok(opening) => opening,
            Err(error) => return format!("open:{error:?}"),
        };
        match opening.toolset.await {
            Ok(toolset) => format!("describe:{:?}", toolset.describe()),
            Err(error) => format!("ready:{error:?}"),
        }
    }

    async fn call(toolsets: Vec<String>, key: String, tool: String, args: String) -> String {
        let opening = match watane::host::agent_tools::open(&toolsets) {
            Ok(opening) => opening,
            Err(error) => return format!("open:{error:?}"),
        };
        match opening.toolset.await {
            Ok(toolset) => format!("call:{:?}", toolset.call(key, tool, args).await),
            Err(error) => format!("ready:{error:?}"),
        }
    }
}

export!(Toolbox);
