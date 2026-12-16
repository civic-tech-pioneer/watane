wit_bindgen::generate!({ path: "../../mods/s524-observer/wit", world: "s524-observer", generate_all });
use std::sync::atomic::{AtomicU32, Ordering};
static ENTRIES: AtomicU32 = AtomicU32::new(0);
struct Observer;
impl exports::mods::s524_observer::api::Guest for Observer {
    async fn entered() {
        ENTRIES.fetch_add(1, Ordering::SeqCst);
    }
    async fn count() -> u32 {
        ENTRIES.load(Ordering::SeqCst)
    }
}
export!(Observer);
