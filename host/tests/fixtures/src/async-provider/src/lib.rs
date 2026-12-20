//! A live A3 provider that returns byte streams and honours cancellation.
wit_bindgen::generate!({ path: "../../mods/async-provider/wit", world: "async-provider", generate_all });

use std::sync::atomic::{AtomicU32, Ordering};
use wit_bindgen::rt::async_support::{FutureReader, StreamReader, spawn_local};

static CANCELLED: AtomicU32 = AtomicU32::new(0);
static PROBE_ENTERED: AtomicU32 = AtomicU32::new(0);
static PROBE_CANCELLED: AtomicU32 = AtomicU32::new(0);
static PROBE_RETURNED: AtomicU32 = AtomicU32::new(0);
static PROBE_LATE_GET_REFUSED: AtomicU32 = AtomicU32::new(0);

struct Provider;

impl exports::mods::async_provider::api::Guest for Provider {
    async fn random_bytes() -> Vec<u8> {
        wasi::random::random::get_random_bytes(32)
    }
    async fn words() -> StreamReader<u8> {
        let (mut writer, reader) = wit_stream::new();
        drop(spawn_local(async move {
            let _ = writer.write_all(b"part".to_vec()).await;
        }));
        reader
    }
    async fn probe_return_refusal() -> u32 {
        PROBE_ENTERED.fetch_add(1, Ordering::SeqCst);
        if watane::host::state::get("ok").expect("probe state get").is_some() {
            watane::host::caller::on_cancel().await;
            if watane::host::caller::cancelled() {
                PROBE_CANCELLED.fetch_add(1, Ordering::SeqCst);
            }
            return 73;
        }
        drop(spawn_local(async {
            watane::host::caller::on_cancel().await;
            if watane::host::caller::cancelled() {
                PROBE_CANCELLED.fetch_add(1, Ordering::SeqCst);
                if watane::host::state::get("ok").is_err() {
                    PROBE_LATE_GET_REFUSED.fetch_add(1, Ordering::SeqCst);
                }
            }
        }));
        // The export succeeds; its host-owned automatic commit must refuse.
        let _refused = watane::host::state::put("r", &[1, 2]);
        PROBE_RETURNED.fetch_add(1, Ordering::SeqCst);
        73
    }

    async fn probe_recover() -> u32 {
        watane::host::state::put("ok", &[]).expect("provider recovery put");
        watane::host::state::commit().expect("provider recovery commit");
        74
    }

    async fn probe_flags() -> u32 {
        u32::from(PROBE_ENTERED.load(Ordering::SeqCst) != 0)
            | (u32::from(PROBE_CANCELLED.load(Ordering::SeqCst) != 0) << 1)
            | (u32::from(watane::host::state::get("r").expect("state get").is_some()) << 2)
            | (u32::from(watane::host::state::get("ok").expect("state get").is_some()) << 3)
            | (u32::from(PROBE_RETURNED.load(Ordering::SeqCst) != 0) << 4)
            | (u32::from(PROBE_LATE_GET_REFUSED.load(Ordering::SeqCst) != 0) << 5)
    }

    async fn bytes_two() -> StreamReader<Vec<u8>> {
        let (mut writer, reader) = wit_stream::new();
        drop(spawn_local(async move {
            if writer.write_one(b"first".to_vec()).await.is_some() {
                return;
            }
            let _ = writer.write_one(b"second".to_vec()).await;
        }));
        reader
    }

    async fn bytes_hold() -> StreamReader<Vec<u8>> {
        let (mut writer, reader) = wit_stream::new();
        drop(spawn_local(async move {
            // Closing the page may drop this first write before the provider
            // task reaches its cancellation wait. The stream still has to
            // observe that cancellation for the close contract.
            let _ = writer.write_one(b"first".to_vec()).await;
            watane::host::caller::on_cancel().await;
            if watane::host::caller::cancelled() {
                CANCELLED.fetch_add(1, Ordering::Relaxed);
            }
        }));
        reader
    }

    async fn future_hold() -> FutureReader<Vec<u8>> {
        let (writer, reader) = wit_future::new(Vec::new);
        drop(spawn_local(async move {
            watane::host::caller::on_cancel().await;
            if watane::host::caller::cancelled() {
                CANCELLED.fetch_add(1, Ordering::Relaxed);
            }
            let _ = writer.write(b"after-cancel".to_vec()).await;
        }));
        reader
    }

    async fn future_ready() -> FutureReader<Vec<u8>> {
        let (writer, reader) = wit_future::new(Vec::new);
        drop(spawn_local(async move {
            let _ = writer.write(b"ready".to_vec()).await;
        }));
        reader
    }

    async fn cancelled_count() -> u32 {
        CANCELLED.load(Ordering::Relaxed)
    }
}

export!(Provider);
