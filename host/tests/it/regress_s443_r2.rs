//! S443 r2 user-sim regressions: page stream ends that trap, a large state put, a commit that blocks.
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::streams::Env;
use serde_json::json;
use std::time::Duration;
use watane_host::{Caller, LocalName};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// HOST-F-8, HOST-F-31, 6.6: each call has its own transaction. A call that ran `state.commit`
// and then waits must not hold up the reply of the same mod's next writing call (here
// `arm-timer`: a put and a timer; `probe-recover`, a put and a commit, hangs the same way).
async fn regress_s443_a_waiting_committed_call_does_not_hold_the_next_write() {
    let env = Env::new(&["async-provider", "async-page"]);
    let page = LocalName::parse("async-page").unwrap();
    let waiting = {
        let host = std::sync::Arc::clone(&env.host);
        let page = page.clone();
        tokio::spawn(async move {
            host.call_async(Caller::Page, page, "api.commit-then-wait".into(), json!(null)).await
        })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    let armed = tokio::time::timeout(
        Duration::from_secs(5),
        env.host.call_async(Caller::Page, page.clone(), "api.arm-timer".into(), json!({"id": "t1"})),
    )
    .await;
    waiting.abort();
    assert_eq!(armed.expect("api.arm-timer never answered while commit-then-wait waits").unwrap(), json!(1));
}

#[tokio::test]
// 6.2, 6.7 rules 1 and 3: any state value past `value_bytes` that fits in the instance's
// memory is the `limit-state-size` refusal, never a trap (8 MB here; 4 MiB + 1 passes today).
async fn regress_s443_async_state_put_of_8_mb_is_refused_not_trapped() {
    let env = Env::new(&["async-limits"]);
    let error = tokio::time::timeout(
        Duration::from_secs(30),
        env.host.call_async(
            Caller::Page,
            LocalName::parse("async-limits").unwrap(),
            "api.put-n".into(),
            json!({"n": 8_000_000}),
        ),
    )
    .await
    .expect("call did not complete")
    .unwrap_err();
    assert_eq!(error.code, watane_host::CallCode::Limit(watane_host::Limit::StateSize), "{error:?}");
}
