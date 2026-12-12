//! S443 nested byte-result consumer.
wit_bindgen::generate!({ path: "../../mods/adv-src-twice/wit", world: "adv-src-big", generate_all });
use std::sync::atomic::{AtomicU32, Ordering};
static N: AtomicU32 = AtomicU32::new(0);
struct P;
impl exports::mods::adv_src_big::api::Guest for P {
    async fn pull_big() -> u32 {
        let _first = mods::adv_sink_big::api::big().await;
        mods::adv_sink_big::api::big().await.len() as u32
    }
    async fn bump() -> u32 { N.fetch_add(1, Ordering::SeqCst) + 1 }
}
export!(P);
