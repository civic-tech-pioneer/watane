//! adversary source
wit_bindgen::generate!({ path: "../../mods/adv-src/wit", world: "adv-src", generate_all });
use std::sync::atomic::{AtomicU32, Ordering};
static N: AtomicU32 = AtomicU32::new(0);
struct P;
impl exports::mods::adv_src::api::Guest for P {
    async fn attack() -> u32 {
        match mods::adv_sink::api::opt().await {
            Some(mut s) => s.next().await.map(|v| v.len() as u32 + 1000).unwrap_or(7),
            None => 9,
        }
    }
    async fn pull_big() -> u32 { mods::adv_sink::api::big().await.len() as u32 }
    async fn bump() -> u32 { N.fetch_add(1, Ordering::SeqCst) + 1 }
}
export!(P);
