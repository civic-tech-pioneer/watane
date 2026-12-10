//! A live 0.2.0 Claude session across two installed mods.
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::streams::{fixture, local};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::time::Duration;
use watane_host::{Caller, Host, Limits, Mode};

#[tokio::test]
async fn s448_linked_session_moves_once_and_reads_events() {
    let home = tempfile::tempdir().unwrap();
    let fake = tempfile::tempdir().unwrap();
    let program = fake.path().join("claude");
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake-claude/claude"), &program).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(fake.path().join("init"), format!("{}\n", crate::claude::INIT)).unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.set_fake_claude(&program).unwrap();
    host.install_folders(&[fixture("s448-provider"), fixture("s448-client")], 0).unwrap();
    let result = tokio::time::timeout(Duration::from_secs(20), host.call_async(
        Caller::Page,
        local("s448-client"),
        "api.begin".into(),
        json!({"launch":"{\"version\":1,\"workspace\":\"scratch\"}"}),
    )).await.unwrap().unwrap();
    assert!(result.as_str().unwrap().contains("\"type\":\"system\""), "{result:?}");
}
