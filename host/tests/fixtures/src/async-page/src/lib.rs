//! A page mod that relays a linked provider's async byte stream (TECHNICAL 6.6).
wit_bindgen::generate!({ path: "../../mods/async-page/wit", world: "async-page", generate_all });

use std::sync::atomic::{AtomicU32, Ordering};
use std::future::Future;
use std::task::Poll;
use wit_bindgen::rt::async_support::{FutureReader, StreamReader, spawn_local};

static REFUSAL_COUNT: AtomicU32 = AtomicU32::new(0);
static AFTER_REFUSAL: AtomicU32 = AtomicU32::new(0);
static ACTIVE: AtomicU32 = AtomicU32::new(0);
static PROBE_CANCELLED: AtomicU32 = AtomicU32::new(0);
static PROBE_AFTER: AtomicU32 = AtomicU32::new(0);
static READER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

struct Page;

impl exports::mods::async_page::api::Guest for Page {
    async fn reader_open() -> bool {
        watane::host::reader_stream::open("ask/1").is_ok()
    }

    async fn reader_attach() -> watane::host::reader_stream::Attachment {
        let attached = watane::host::reader_stream::attach("ask/1").expect("reader attach");
        READER.store(attached.reader, Ordering::SeqCst);
        attached
    }

    async fn reader_write() -> String {
        format!(
            "{:?}",
            watane::host::reader_stream::write(
                "ask/1".to_owned(),
                READER.load(Ordering::SeqCst),
                b"answer".to_vec(),
                500
            )
            .await
        )
    }

    async fn reader_ended() -> String {
        format!(
            "{:?}",
            watane::host::reader_stream::reader_ended(
                "ask/1".to_owned(),
                READER.load(Ordering::SeqCst)
            )
            .await
        )
    }

    async fn reader_attach_without_page() -> bool {
        matches!(
            watane::host::reader_stream::attach("ask/1"),
            Err(watane::host::reader_stream::Error::NotPage)
        )
    }
    async fn self_identity() -> String {
        format!(
            "{}|{}",
            watane::host::caller::identity().expect("caller identity"),
            watane::host::caller::self_identity().expect("own identity"),
        )
    }

    async fn arm_self() -> u32 {
        watane::host::timers::after("self", 0).expect("timer after");
        1
    }

    async fn timer_identity() -> String {
        String::from_utf8(
            watane::host::state::get("timer-identity")
                .expect("state get")
                .unwrap_or_default(),
        )
        .expect("utf8")
    }
    async fn read_words() -> StreamReader<u8> {
        mods::async_provider::api::words().await
    }

    async fn count_words() -> u32 {
        mods::async_provider::api::words()
            .await
            .collect()
            .await
            .len() as u32
    }
    async fn probe_nested() -> u32 {
        if watane::host::state::get("ok").expect("probe state get").is_some() {
            let mut pending = Box::pin(mods::async_provider::api::probe_return_refusal());
            // Start the admitted nested import, then let its callee enter.
            std::future::poll_fn(|cx| {
                assert!(pending.as_mut().poll(cx).is_pending());
                Poll::Ready(())
            }).await;
            while mods::async_provider::api::probe_flags().await & 1 == 0 {
                // The next linked status call gives the provider a turn.
            }
            drop(pending);
            return 0;
        }
        drop(spawn_local(async {
            watane::host::caller::on_cancel().await;
            if watane::host::caller::cancelled() {
                PROBE_CANCELLED.fetch_add(1, Ordering::SeqCst);
            }
        }));
        watane::host::state::put("p", &[1]).expect("probe state put");
        let value = mods::async_provider::api::probe_return_refusal().await;
        PROBE_AFTER.fetch_add(1, Ordering::SeqCst);
        value
    }

    async fn probe_recover() -> u32 {
        watane::host::state::put("ok", &[]).expect("caller recovery put");
        watane::host::state::commit().expect("caller recovery commit");
        75
    }

    async fn probe_flags() -> u32 {
        u32::from(PROBE_CANCELLED.load(Ordering::SeqCst) != 0)
            | (u32::from(PROBE_AFTER.load(Ordering::SeqCst) != 0) << 1)
            | (u32::from(watane::host::state::get("p").expect("state get").is_some()) << 2)
            | (u32::from(watane::host::state::get("ok").expect("state get").is_some()) << 3)
    }

    async fn read() -> StreamReader<Vec<u8>> {
        mods::async_provider::api::bytes_two().await
    }

    async fn hold() -> StreamReader<Vec<u8>> {
        mods::async_provider::api::bytes_hold().await
    }

    async fn future_hold() -> FutureReader<Vec<u8>> {
        mods::async_provider::api::future_hold().await
    }

    async fn future_ready() -> FutureReader<Vec<u8>> {
        mods::async_provider::api::future_ready().await
    }

    async fn wait() -> u32 {
        ACTIVE.fetch_add(1, Ordering::Relaxed);
        watane::host::caller::on_cancel().await;
        ACTIVE.fetch_sub(1, Ordering::Relaxed);
        41
    }

    async fn active_count() -> u32 {
        ACTIVE.load(Ordering::Relaxed)
    }

    async fn trap() -> u32 {
        panic!("S443 deliberate guest trap")
    }

    async fn commit_then_wait() -> u32 {
        watane::host::state::put("early", &[1]).expect("early put");
        watane::host::state::commit().expect("explicit state commit");
        watane::host::state::put("late", &[2]).expect("late put");
        watane::host::caller::on_cancel().await;
        1
    }

    async fn commit_flags() -> u32 {
        u32::from(
            watane::host::state::get("early")
                .expect("state get")
                .is_some(),
        ) | (u32::from(
            watane::host::state::get("late")
                .expect("state get")
                .is_some(),
        ) << 1)
    }

    async fn arm_timer(id: String) -> u32 {
        watane::host::state::put("armed", &[1]).expect("armed put");
        watane::host::timers::after(&id, 60_000).expect("timer after");
        1
    }

    async fn arm_then_trap(id: String) -> u32 {
        watane::host::state::put("rolled-back", &[1]).expect("rollback put");
        watane::host::timers::after(&id, 60_000).expect("timer after");
        panic!("S443 timer transaction rollback")
    }

    async fn quick() -> u32 {
        42
    }

    async fn refuse_state() -> u32 {
        drop(spawn_local(async {
            watane::host::caller::on_cancel().await;
            if watane::host::caller::cancelled() {
                REFUSAL_COUNT.fetch_add(1, Ordering::Relaxed);
            }
        }));
        watane::host::state::put("staged", &[1]).expect("first staged put");
        match watane::host::state::put("too-large", &[1, 2]) {
            Err(watane::host::state::StateError::Refused(
                watane::host::refusal::Code::LimitStateSize,
            )) => {
                AFTER_REFUSAL.fetch_add(1, Ordering::Relaxed);
                if matches!(
                    watane::host::state::commit(),
                    Err(watane::host::state::StateError::Refused(
                        watane::host::refusal::Code::Cancelled
                    ))
                ) {
                    AFTER_REFUSAL.fetch_add(2, Ordering::Relaxed);
                }
                if matches!(
                    watane::host::caller::identity(),
                    Err(watane::host::refusal::Code::Cancelled)
                ) {
                    AFTER_REFUSAL.fetch_add(4, Ordering::Relaxed);
                }
                if matches!(
                    watane::host::timers::firing_origin(),
                    Err(watane::host::refusal::Code::Cancelled)
                ) {
                    AFTER_REFUSAL.fetch_add(8, Ordering::Relaxed);
                }
            }
            other => panic!("expected a real state-size WIT refusal: {other:?}"),
        }
        1
    }

    async fn refusal_count() -> u32 {
        REFUSAL_COUNT.load(Ordering::Relaxed)
    }

    async fn after_refusal_count() -> u32 {
        AFTER_REFUSAL.load(Ordering::Relaxed)
    }

    async fn staged_count() -> u32 {
        u32::from(
            watane::host::state::get("staged")
                .expect("state get")
                .is_some(),
        )
    }
}

impl exports::watane::host::timer_sink::Guest for Page {
    async fn fired(id: String) {
        if id == "rearm-trap" {
            let count = watane::host::state::get("rearm-trap-count")
                .expect("rearm trap count get")
                .and_then(|bytes| bytes.first().copied())
                .unwrap_or(0);
            watane::host::state::put("rearm-trap-count", &[count + 1])
                .expect("rearm trap count put");
            if count == 0 {
                watane::host::timers::after("rearm-trap", 0).expect("immediate rearm");
                watane::host::state::commit().expect("commit rearm before trap");
                panic!("S489 timer trap after committed rearm");
            }
            return;
        }
        if id == "rearm" {
            let count = watane::host::state::get("rearm-count")
                .expect("rearm count get")
                .and_then(|bytes| bytes.first().copied())
                .unwrap_or(0);
            watane::host::state::put("rearm-count", &[count + 1])
                .expect("rearm count put");
            if count == 0 {
                watane::host::timers::after("rearm", 0).expect("immediate rearm");
                watane::host::state::commit().expect("commit rearm before export return");
            }
            return;
        }
        watane::host::state::put("fired", id.as_bytes()).expect("fired put");
        let identities = format!(
            "{}|{}|{}",
            watane::host::caller::identity().expect("caller identity"),
            watane::host::caller::self_identity().expect("own identity"),
            watane::host::timers::firing_origin()
                .expect("firing origin")
                .expect("origin in firing"),
        );
        watane::host::state::put("timer-identity", identities.as_bytes())
            .expect("timer identity put");
    }
}

export!(Page);
