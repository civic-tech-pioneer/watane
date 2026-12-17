#![allow(clippy::unwrap_used, reason = "tests may panic")]
//! Current 0.2 host generation and Claude grant checks.

use crate::streams::{call_as, fixture, local};
use serde_json::{Value, json};
use watane_host::{CallCode, Caller, Harness, Host, Limits, Mode};
use watane_pkg::Grant;

#[tokio::test]
async fn regress_s198_harness_ask_without_a_fake_says_no_fake() {
    let harness = Harness::open(&fixture("s574-host-info"), Default::default()).unwrap();
    let message = match harness
        .call_async(
            "api.start",
            json!({"launch":"{\"version\":1,\"workspace\":\"scratch\"}"}),
        )
        .await
    {
        Ok(outcome) => panic!("expected a trap, got {outcome}"),
        Err(error) => error.message,
    };
    assert!(!message.contains("expected string"), "{message}");
    assert!(message.contains("no fake"), "{message}");
}

#[test]
fn ac1_generation_is_1_at_first_open_and_2_after_reopen() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("s574-host-info")], 0)
        .unwrap();
    for _ in 0..2 {
        assert_eq!(
            call_as(
                &host,
                Caller::Page,
                "s574-host-info",
                "api.generation",
                Value::Null
            )
            .unwrap(),
            json!(1)
        );
    }
    drop(host);
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    assert_eq!(
        call_as(
            &host,
            Caller::Page,
            "s574-host-info",
            "api.generation",
            Value::Null
        )
        .unwrap(),
        json!(2)
    );
}

#[test]
fn ac3_claude_code_without_its_grant_is_not_granted() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("s574-host-info")], 0)
        .unwrap();
    let target = local("s574-host-info");
    host.revoke(&target, &Grant::ClaudeCode).unwrap();
    let error = call_as(
        &host,
        Caller::Page,
        "s574-host-info",
        "api.start",
        json!({"launch":"{\"version\":1,\"workspace\":\"scratch\"}"}),
    )
    .unwrap_err();
    assert_eq!(error.code, CallCode::NotGranted);
    assert!(
        error.message.contains("watane:host/claude-code"),
        "{error:?}"
    );
    assert_eq!(
        call_as(
            &host,
            Caller::Page,
            "s574-host-info",
            "api.generation",
            Value::Null
        )
        .unwrap(),
        json!(1)
    );
}
