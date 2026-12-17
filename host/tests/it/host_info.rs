#![allow(clippy::unwrap_used, reason = "tests may panic")]
//! Current 0.2 host generation and Claude grant checks.

use crate::streams::{call_as, fixture, local};
use serde_json::{Value, json};
use watane_host::{CallCode, Caller, Harness, Host, Limits, Mode};
use watane_pkg::Grant;

#[test]
fn s574_claude_page_and_front_fixtures_install_with_02_grants_and_link() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("claude"), fixture("claude-front")], 0)
        .unwrap();
    let claude = host.get(&local("claude")).unwrap();
    assert!(
        claude
            .grants
            .iter()
            .any(|g| g.grant == Grant::ClaudeCode && g.granted)
    );
    assert!(
        claude
            .grants
            .iter()
            .any(|g| g.grant == Grant::ClaudeCodeShell && g.granted)
    );
    let front = host.get(&local("claude-front")).unwrap();
    assert_eq!(front.links.len(), 1);
    assert_eq!(front.links[0].provider, Some(local("claude")));
}

#[tokio::test]
async fn s574_harness_start_without_a_claude_binary_reports_no_binary() {
    let harness = Harness::open(&fixture("s574-host-info"), Default::default()).unwrap();
    let result = harness
        .call_async(
            "api.start",
            json!({"launch":"{\"version\":1,\"workspace\":\"scratch\"}"}),
        )
        .await
        .unwrap();
    assert_eq!(result, json!("StartError::NoBinary"));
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
