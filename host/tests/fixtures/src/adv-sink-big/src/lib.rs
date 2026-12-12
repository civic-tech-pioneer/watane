//! S443 nested result provider with an immediate byte list.
wit_bindgen::generate!({ path: "../../mods/adv-sink-big/wit", world: "adv-sink-big", generate_all });
use std::sync::atomic::{AtomicU32, Ordering};
static N: AtomicU32 = AtomicU32::new(0);
struct P;
impl exports::mods::adv_sink_big::api::Guest for P {
    async fn big() -> Vec<u8> { vec![7u8; 1 << 20] }
    async fn bump() -> u32 { N.fetch_add(1, Ordering::SeqCst) + 1 }
}
export!(P);
