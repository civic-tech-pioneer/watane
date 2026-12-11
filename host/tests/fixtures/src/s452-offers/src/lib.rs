//! Async offers guest exercising the error-bearing own outlet (TECHNICAL 9.4).
wit_bindgen::generate!({ path: "../../mods/s452-offers/wit", world: "s452-offers", generate_all });

use std::sync::atomic::{AtomicBool, Ordering};

static REFUSAL_SEEN: AtomicBool = AtomicBool::new(false);
struct Guest;

impl exports::mods::s452_offers::api::Guest for Guest {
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
