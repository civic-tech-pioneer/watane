//! A detached commit races its root's manage effects (TECHNICAL 6.10).
wit_bindgen::generate!({ path: "../../mods/adv-s592-order/wit", world: "manager", generate_all });
use wit_bindgen::rt::async_support::{spawn_local, yield_async};
struct Manager;
impl exports::mods::adv_s592_order::api::Guest for Manager {
    async fn kick(spins: u32) {
        let _ = watane::host::manage::disable("counter");
        watane::host::manage::open_page("shelf").expect("open");
        drop(spawn_local(async move {
            for _ in 0..spins { yield_async().await; }
            watane::host::manage::close_page("shelf").expect("close");
            watane::host::state::commit().expect("commit detached manage");
        }));
    }
}
export!(Manager);
