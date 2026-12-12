//! S443 user-sim regressions: async stderr, state value, and memory limits.
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::streams::Env;
use serde_json::json;
use std::time::Duration;

async fn limits_call(
    host: &std::sync::Arc<watane_host::Host>,
    function: &str,
    args: serde_json::Value,
) -> Result<serde_json::Value, watane_host::CallError> {
    tokio::time::timeout(
        Duration::from_secs(30),
        host.call_async(
            watane_host::Caller::Page,
            watane_host::LocalName::parse("async-limits").unwrap(),
            function.into(),
            args,
        ),
    )
    .await
    .expect("call did not complete")
}

#[tokio::test]
// HOST-F-7, 6.2: a 0.2.0 call past the 64 MiB instance memory fails with limit `memory`.
async fn regress_s443_async_memory_limit_is_reported_by_name() {
    let env = Env::new(&["async-limits"]);
    let error = limits_call(&env.host, "api.grow", json!({"mib": 80}))
        .await
        .unwrap_err();
    assert_eq!(
        error.code,
        watane_host::CallCode::Limit(watane_host::Limit::Memory),
        "{error:?}"
    );
    assert!(
        error.message.contains("linear memory limit exceeded"),
        "{error:?}"
    );
    assert_eq!(
        limits_call(&env.host, "api.quick", json!(null))
            .await
            .unwrap(),
        json!(42)
    );
}

#[tokio::test]
#[ignore = "slow: S457 full nested WASM regression lifecycle"]
async fn regress_s443_async_trap_keeps_its_cause_and_stderr_tail() {
    let env = Env::new(&["async-provider", "async-page"]);
    let error = tokio::time::timeout(
        Duration::from_secs(10),
        env.host.call_async(
            watane_host::Caller::Page,
            watane_host::LocalName::parse("async-page").unwrap(),
            "api.trap".into(),
            json!(null),
        ),
    )
    .await
    .expect("guest trap did not complete")
    .unwrap_err();
    assert_eq!(error.code, watane_host::CallCode::Trap, "{error:?}");
    assert!(
        error.message.contains("S443 deliberate guest trap"),
        "{error:?}"
    );
}

#[tokio::test]
// 6.7, HOST-F-6: a 0.2.0 guest that writes a line to stderr keeps running.
async fn regress_s443_async_guest_stderr_write_does_not_trap() {
    let env = Env::new(&["async-limits"]);
    assert_eq!(
        limits_call(&env.host, "api.say", json!(null))
            .await
            .unwrap(),
        json!(5)
    );
}

#[tokio::test]
// 6.2, 6.7 rules 1 and 3: a state value up to `value_bytes` (4 MiB) is accepted, and one past
// it is a `limit-state-size` WIT error; neither traps the instance.
#[ignore = "slow: S457 full nested WASM regression lifecycle"]
async fn regress_s443_async_state_put_within_value_bytes_does_not_trap() {
    let env = Env::new(&["async-limits"]);
    assert_eq!(
        limits_call(&env.host, "api.put-n", json!({"n": 3_000_000}))
            .await
            .unwrap(),
        json!(0)
    );
    assert_eq!(
        limits_call(&env.host, "api.put-n", json!({"n": 4_194_304}))
            .await
            .unwrap(),
        json!(0)
    );
    let error = limits_call(&env.host, "api.put-n", json!({"n": 4_194_305}))
        .await
        .unwrap_err();
    assert_eq!(
        error.code,
        watane_host::CallCode::Limit(watane_host::Limit::StateSize),
        "{error:?}"
    );
}
