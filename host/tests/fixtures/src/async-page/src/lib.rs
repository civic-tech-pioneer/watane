//! A page mod that relays a linked provider's async byte stream (TECHNICAL 6.6).
wit_bindgen::generate!({ path: "../../mods/async-page/wit", world: "async-page", generate_all });

use std::sync::atomic::{AtomicU32, Ordering};
use wit_bindgen::rt::async_support::spawn_local;
use wit_bindgen::rt::async_support::{FutureReader, StreamReader};

static REFUSAL_COUNT: AtomicU32 = AtomicU32::new(0);
static AFTER_REFUSAL: AtomicU32 = AtomicU32::new(0);
static AFTER_SYNC_REFUSAL: AtomicU32 = AtomicU32::new(0);
static ACTIVE: AtomicU32 = AtomicU32::new(0);

struct Page;

impl exports::mods::async_page::api::Guest for Page {
    async fn read() -> StreamReader<Vec<u8>> {
        mods::async_provider::api::bytes_two().await
    }

    async fn hold() -> StreamReader<Vec<u8>> {
        mods::async_provider::api::bytes_hold().await
    }

    async fn future_hold() -> FutureReader<Vec<u8>> {
        mods::async_provider::api::future_hold().await
    }

    async fn wait() -> u32 {
        ACTIVE.fetch_add(1, Ordering::Relaxed);
        watane::host::caller::on_cancel().await;
        ACTIVE.fetch_sub(1, Ordering::Relaxed);
        41
    }

    fn active_count() -> u32 {
        ACTIVE.load(Ordering::Relaxed)
    }

    fn trap() -> u32 {
        panic!("S443 deliberate guest trap")
    }

    fn quick() -> u32 {
        42
    }

    async fn refuse_state() -> u32 {
        drop(spawn_local(async {
            watane::host::caller::on_cancel().await;
            if watane::host::caller::cancelled() {
                REFUSAL_COUNT.fetch_add(1, Ordering::Relaxed);
            }
        }));
        watane::host::state::put("too-large", &[1, 2]);
        AFTER_REFUSAL.fetch_add(1, Ordering::Relaxed);
        1
    }

    fn refusal_count() -> u32 {
        REFUSAL_COUNT.load(Ordering::Relaxed)
    }

    fn after_refusal_count() -> u32 {
        AFTER_REFUSAL.load(Ordering::Relaxed)
    }

    fn sync_refusal() -> u32 {
        let value = mods::async_provider::api::cancelled_count();
        AFTER_SYNC_REFUSAL.fetch_add(1, Ordering::Relaxed);
        value
    }

    fn after_sync_refusal_count() -> u32 {
        AFTER_SYNC_REFUSAL.load(Ordering::Relaxed)
    }
}

export!(Page);
