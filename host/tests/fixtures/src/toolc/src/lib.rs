//! Tests toolset access when a mod also holds Manage (TECHNICAL 19.5).

wit_bindgen::generate!({ path: "../../mods/toolc/wit", world: "toolc", generate_all });

struct Toolc;
static TOUCHED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

impl exports::mods::toolc::api::Guest for Toolc {
    async fn open(toolsets: Vec<String>) -> String {
        let opening = match watane::host::agent_tools::open(&toolsets) {
            Ok(opening) => opening,
            Err(error) => return format!("open:{error:?}"),
        };
        match opening.toolset.await {
            Ok(toolset) => format!("ready:{:?}", toolset.describe()),
            Err(error) => format!("ready:{error:?}"),
        }
    }

    fn touch() -> u32 {
        TOUCHED.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
    }
}

export!(Toolc);
