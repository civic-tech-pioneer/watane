//! Calls a tool twice and writes caller state in one invoke (TECHNICAL 6.2, 19.5).

wit_bindgen::generate!({ path: "../../mods/s578-caller/wit", world: "s578-caller", generate_all });

use watane::host::{agent_tools, state};

struct Caller;

impl exports::mods::s578_caller::api::Guest for Caller {
    async fn both(toolsets: Vec<String>, mine: u32) -> String {
        let opening = agent_tools::open(&toolsets).expect("open toolset");
        let toolset = opening.toolset.await.expect("toolset consent");
        let (a, b) = futures::join!(
            toolset.call(
                "a".into(),
                "async-limits_api_put-twice".into(),
                r#"{"n":8}"#.into()
            ),
            toolset.call(
                "b".into(),
                "async-limits_api_put-n".into(),
                r#"{"n":16}"#.into()
            )
        );
        // A second committed 17-byte write exposes any allowance shared by
        // tool calls, even if the failed call above was refunded on rollback.
        let c = toolset
            .call(
                "c".into(),
                "async-limits_api_put-n".into(),
                r#"{"n":16}"#.into(),
            )
            .await;
        let written = state::put("mine", &vec![1; mine as usize]);
        format!("a:{a:?} b:{b:?} c:{c:?} mine:{written:?}")
    }

    async fn mine_size() -> u32 {
        state::get("mine")
            .expect("caller state read")
            .map_or(0, |value| value.len() as u32)
    }
}

export!(Caller);
