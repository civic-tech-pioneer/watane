//! Async offers guest exercising the error-bearing own outlet (TECHNICAL 9.4).
wit_bindgen::generate!({ path: "../../mods/s452-bad-type/wit", world: "s452-offers", generate_all });

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

static REFUSAL_SEEN: AtomicBool = AtomicBool::new(false);
static BUMPS: AtomicU32 = AtomicU32::new(0);
struct Guest;

impl exports::mods::s452_offers::api::Guest for Guest {
    async fn bump() -> u32 {
        BUMPS.fetch_add(1, Ordering::SeqCst) + 1
    }
    async fn offer(id: String) -> bool {
        let accepted = mods::s452_offers::offers::proposed(&id).is_ok();
        REFUSAL_SEEN.store(!accepted, Ordering::SeqCst);
        accepted
    }

    async fn refusal_seen() -> bool {
        REFUSAL_SEEN.load(Ordering::SeqCst)
    }

    async fn list() -> Vec<String> {
        mods::s452_offers::offers::collect().expect("collect was refused")
    }
}

export!(Guest);
