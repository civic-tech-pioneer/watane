//! A live A3 provider that returns byte streams and honours cancellation.
wit_bindgen::generate!({ path: "../../mods/async-provider/wit", world: "async-provider", generate_all });

use std::sync::atomic::{AtomicU32, Ordering};
use wit_bindgen::rt::async_support::{StreamReader, spawn_local};

static CANCELLED: AtomicU32 = AtomicU32::new(0);

struct Provider;

impl exports::mods::async_provider::api::Guest for Provider {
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
            if writer.write_one(b"first".to_vec()).await.is_some() {
                return;
            }
            watane::host::caller::on_cancel().await;
            if watane::host::caller::cancelled() {
                CANCELLED.fetch_add(1, Ordering::Relaxed);
            }
        }));
        reader
    }

    fn cancelled_count() -> u32 {
        CANCELLED.load(Ordering::Relaxed)
    }
}

export!(Provider);
