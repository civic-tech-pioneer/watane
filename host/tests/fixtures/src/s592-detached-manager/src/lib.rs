//! A detached commit that carries a manage effect (TECHNICAL 6.10).
wit_bindgen::generate!({ path: "../../mods/s592-detached-manager/wit", world: "manager", generate_all });
use std::sync::atomic::{AtomicBool, Ordering};
use wit_bindgen::rt::async_support::{spawn_local, yield_async};

static RELEASED: AtomicBool = AtomicBool::new(false);
struct Manager;
impl exports::mods::s592_detached_manager::api::Guest for Manager {
    async fn kick() {
        RELEASED.store(false, Ordering::SeqCst);
        drop(spawn_local(async {
            while !RELEASED.load(Ordering::SeqCst) {
                yield_async().await;
            }
            watane::host::manage::open_page("shelf").expect("stage open page");
            watane::host::state::commit().expect("commit detached manage");
        }));
    }
    async fn release() {
        RELEASED.store(true, Ordering::SeqCst);
    }
}
export!(Manager);
