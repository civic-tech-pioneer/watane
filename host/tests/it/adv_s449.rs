//! S449 review: a kept 0.2.0 Claude session ends when its owner ends (TECHNICAL 19.3).
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::streams::{fixture, local};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;
use watane_host::{Caller, Host, Limits, Mode};

fn alive(pid: u32) -> bool {
    let out = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    out.status.success() && !String::from_utf8_lossy(&out.stdout).trim().starts_with('Z')
}
fn kill(pid: u32) {
    let _ = std::process::Command::new("kill")
        .args(["-9", &format!("-{pid}")])
        .status();
    let _ = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status();
}
async fn kept_session(which: &str) -> (bool, String) {
    let home = tempfile::tempdir().unwrap();
    let fake = tempfile::tempdir().unwrap();
    let program = fake.path().join("claude");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fake-claude/claude"
        ),
        &program,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        fake.path().join("init"),
        format!("{}\n", crate::claude::INIT),
    )
    .unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.set_fake_claude(&program).unwrap();
    let copy = tempfile::tempdir().unwrap();
    let folder = copy.path().join("s448-provider");
    assert!(
        std::process::Command::new("cp")
            .arg("-R")
            .arg(fixture("s448-provider"))
            .arg(&folder)
            .status()
            .unwrap()
            .success()
    );
    host.install_folders(std::slice::from_ref(&folder), 0)
        .unwrap();
    let launch = "{\"version\":1,\"workspace\":\"scratch\"}";
    assert_eq!(
        host.call_async(
            Caller::Page,
            local("s448-provider"),
            "api.hold".into(),
            json!({"launch":launch}),
        )
        .await
        .unwrap(),
        json!("held")
    );
    let pid = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let log = std::fs::read_to_string(fake.path().join("claude.log")).unwrap_or_default();
            if let Some(pid) = log.lines().find_map(|line| {
                line.strip_prefix("PID ")
                    .and_then(|n| n.parse::<u32>().ok())
            }) {
                break pid;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert!(alive(pid));
    match which {
        "disable" => host.disable(&local("s448-provider")).unwrap(),
        "remove" => host.remove(&local("s448-provider"), true).unwrap(),
        "update" => {
            let toml = folder.join("mod.toml");
            let text = std::fs::read_to_string(&toml).unwrap();
            std::fs::write(
                &toml,
                text.replace("A linked 0.2.0", "An updated linked 0.2.0"),
            )
            .unwrap();
            assert!(
                !host
                    .install_folders(std::slice::from_ref(&folder), 0)
                    .unwrap()
                    .is_empty()
            );
        }
        _ => unreachable!(),
    }
    let ended = tokio::time::timeout(Duration::from_secs(5), async {
        while alive(pid) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .is_ok();
    let log = std::fs::read_to_string(fake.path().join("claude.log")).unwrap_or_default();
    if !ended {
        kill(pid);
    }
    (ended, log)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s449_disable_ends_kept_v2_session() {
    let (ended, log) = kept_session("disable").await;
    assert!(
        ended,
        "Claude kept running after its owner was disabled: {log}"
    );
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s449_remove_ends_kept_v2_session() {
    let (ended, log) = kept_session("remove").await;
    assert!(
        ended,
        "Claude kept running after its owner was removed: {log}"
    );
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s449_update_ends_kept_v2_session() {
    let (ended, log) = kept_session("update").await;
    assert!(
        ended,
        "Claude kept running after its owner was updated: {log}"
    );
}
