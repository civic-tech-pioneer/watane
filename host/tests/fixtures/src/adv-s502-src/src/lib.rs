//! A detached commit loop that can queue blocked deliveries (TECHNICAL 9.2).
wit_bindgen::generate!({ path: "../../mods/adv-s502-src/wit", world: "adv-s502-src", generate_all });
use wit_bindgen::rt::async_support::spawn_local;
use std::sync::atomic::{AtomicU32, Ordering};

static PROGRESS: AtomicU32 = AtomicU32::new(0);

struct Guest;
impl exports::mods::adv_s502_src::api::Guest for Guest {
    async fn spray(n: u32) -> u32 {
        drop(spawn_local(async move {
            for i in 0..n {
                let bumped = mods::adv_sink::api::bump().await;
                let _ = mods::adv_s502_src::changes::ping(i).await;
                let _ = watane::host::state::commit();
                PROGRESS.store(bumped, Ordering::SeqCst);
            }
        }));
        n
    }
    async fn progress() -> u32 { PROGRESS.load(Ordering::SeqCst) }
    async fn emit(value: u32) -> u32 {
        let _ = mods::adv_s502_src::changes::ping(value).await;
        value
    }
}
export!(Guest);
