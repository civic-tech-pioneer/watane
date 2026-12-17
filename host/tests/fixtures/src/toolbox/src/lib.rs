//! Exercises the async host toolset resource (TECHNICAL 19.5).

wit_bindgen::generate!({ path: "../../mods/toolbox/wit", world: "toolbox", generate_all });

struct Toolbox;
static ATTEMPTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl exports::mods::toolbox::api::Guest for Toolbox {
    async fn probe(toolsets: Vec<String>) -> String {
        ATTEMPTED.store(true, std::sync::atomic::Ordering::SeqCst);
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

    async fn attempted() -> bool {
        ATTEMPTED.load(std::sync::atomic::Ordering::SeqCst)
    }

    async fn spin(ms: u32) -> u32 {
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_millis(u64::from(ms)) {
            std::hint::spin_loop();
        }
        ms
    }
}

export!(Toolbox);
