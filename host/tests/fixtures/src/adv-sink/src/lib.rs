//! adversary sink
wit_bindgen::generate!({ path: "../../mods/adv-sink/wit", world: "adv-sink", generate_all });
use std::sync::atomic::{AtomicU32, Ordering};
use wit_bindgen::rt::async_support::{spawn_local, StreamReader};
static N: AtomicU32 = AtomicU32::new(0);
struct P;
impl exports::mods::adv_sink::api::Guest for P {
    async fn opt() -> Option<StreamReader<Vec<u8>>> {
        let (mut w, r) = wit_stream::new::<Vec<u8>>();
        drop(spawn_local(async move { let _ = w.write_one(b"secret".to_vec()).await; }));
        Some(r)
    }
    async fn big() -> Vec<u8> { vec![7u8; 1 << 20] }
    async fn bump() -> u32 { N.fetch_add(1, Ordering::SeqCst) + 1 }
}
export!(P);
