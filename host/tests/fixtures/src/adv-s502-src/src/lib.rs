//! A detached commit loop that can queue blocked deliveries (TECHNICAL 9.2).
wit_bindgen::generate!({ path: "../../mods/adv-s502-src/wit", world: "adv-s502-src", generate_all });
use wit_bindgen::rt::async_support::spawn_local;

struct Guest;
impl exports::mods::adv_s502_src::api::Guest for Guest {
    async fn spray(n: u32) -> u32 {
        drop(spawn_local(async move {
            for i in 0..n {
                mods::adv_sink::api::bump().await;
                let _ = mods::adv_s502_src::changes::ping(i).await;
                let _ = watane::host::state::commit();
            }
        }));
        n
    }
}
export!(Guest);
