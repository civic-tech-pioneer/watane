//! A subscriber's detached manage commit (TECHNICAL 6.10).
wit_bindgen::generate!({ path: "../../mods/s592-detached-subscriber/wit", world: "subscriber", generate_all });
use std::sync::atomic::{AtomicBool, Ordering};
use wit_bindgen::rt::async_support::{spawn_local, yield_async};
static RELEASED: AtomicBool = AtomicBool::new(false);
struct Subscriber;
impl exports::mods::s592_detached_subscriber::api::Guest for Subscriber {
    async fn release() { RELEASED.store(true, Ordering::SeqCst); }
}
impl exports::mods::s466_source::changes::Guest for Subscriber {
    async fn counted(_value: u32) -> Result<(), watane::host::refusal::Code> {
        RELEASED.store(false, Ordering::SeqCst);
        drop(spawn_local(async {
            while !RELEASED.load(Ordering::SeqCst) { yield_async().await; }
            watane::host::manage::open_page("shelf").expect("open");
            watane::host::state::commit().expect("detached subscriber commit");
        }));
        Ok(())
    }
}
export!(Subscriber);
