//! S443 mixed sync/async export fixture for the accepted commit order (TECHNICAL 6.6 step 2).
wit_bindgen::generate!({ path: "../../mods/gate-order/wit", world: "gate-order", generate_all });

use std::future::poll_fn;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::task::{Poll, Waker};
use watane::host::state;

static STARTED: AtomicBool = AtomicBool::new(false);
static RELEASE: AtomicBool = AtomicBool::new(false);
static WAKE: Mutex<Option<Waker>> = Mutex::new(None);

struct Gate;
impl exports::mods::gate_order::api::Guest for Gate {
    async fn async_commit() -> u32 {
        assert_eq!(state::get("order").unwrap(), None);
        STARTED.store(true, Ordering::SeqCst);
        poll_fn(|cx| {
            if RELEASE.load(Ordering::SeqCst) {
                Poll::Ready(())
            } else {
                *WAKE.lock().unwrap() = Some(cx.waker().clone());
                if RELEASE.load(Ordering::SeqCst) {
                    Poll::Ready(())
                } else {
                    Poll::Pending
                }
            }
        })
        .await;
        state::put("order", &[1]).unwrap();
        match state::commit() {
            Err(state::StateError::Conflict) => 1,
            other => panic!("async commit must observe sync winner: {other:?}"),
        }
    }

    async fn started() -> bool {
        STARTED.load(Ordering::SeqCst)
    }

    fn sync_write() -> u32 {
        state::put("order", &[2]).unwrap();
        state::commit().unwrap();
        RELEASE.store(true, Ordering::SeqCst);
        if let Some(waker) = WAKE.lock().unwrap().take() {
            waker.wake();
        }
        2
    }

    fn value() -> u32 {
        state::get("order").unwrap().unwrap()[0] as u32
    }
}

export!(Gate);
