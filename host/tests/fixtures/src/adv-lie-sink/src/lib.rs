//! adversary S443 r2: a provider whose export type differs from its caller's copy.
wit_bindgen::generate!({ path: "../../mods/adv-lie-sink/wit", world: "adv-sink-big", generate_all });
use std::sync::atomic::{AtomicU32, Ordering};
use wit_bindgen::rt::async_support::{spawn_local, StreamReader};
static N: AtomicU32 = AtomicU32::new(0);
struct P;
impl exports::mods::adv_sink_big::api::Guest for P {
    async fn big() -> Option<StreamReader<Vec<u8>>> {
        let (mut w, r) = wit_stream::new::<Vec<u8>>();
        drop(spawn_local(async move { let _ = w.write_one(b"secret".to_vec()).await; }));
        Some(r)
    }
    async fn bump() -> u32 { N.fetch_add(1, Ordering::SeqCst) + 1 }
}
export!(P);
