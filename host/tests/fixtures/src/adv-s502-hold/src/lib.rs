//! A held nested emit chain for the S521 delivery regression (TECHNICAL 9.2).
wit_bindgen::generate!({ path: "../../mods/adv-s502-hold/wit", world: "adv-s502-hold", generate_all });
use std::sync::atomic::{AtomicBool, Ordering};
use wit_bindgen::rt::async_support::yield_async;

static ENTERED: AtomicBool = AtomicBool::new(false);
static NESTED: AtomicBool = AtomicBool::new(false);
static RELEASE: AtomicBool = AtomicBool::new(false);

struct Guest;
impl exports::mods::adv_s502_hold::api::Guest for Guest {
    async fn entered() -> bool {
        ENTERED.load(Ordering::Acquire)
    }
    async fn release() {
        RELEASE.store(true, Ordering::Release);
    }
}
impl exports::mods::s466_source::changes::Guest for Guest {
    async fn counted(_value: u32) -> Result<(), watane::host::refusal::Code> {
        if !NESTED.swap(true, Ordering::AcqRel) {
            let _ = mods::s466_source::api::emit(99).await;
            ENTERED.store(true, Ordering::Release);
        }
        while !RELEASE.load(Ordering::Acquire) {
            yield_async().await;
        }
        Ok(())
    }
}
impl exports::mods::s521_collect::changes::Guest for Guest {
    async fn counted(_value: u32) -> Result<(), watane::host::refusal::Code> {
        assert_eq!(mods::s521_collect::api::collect().await, 1);
        ENTERED.store(true, Ordering::Release);
        while !RELEASE.load(Ordering::Acquire) {
            yield_async().await;
        }
        Ok(())
    }
}
 export!(Guest);
