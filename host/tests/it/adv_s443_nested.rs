//! adversary S443: nested-call results that bypass the pipe and inbound path.
use std::path::Path;
use std::time::Duration;
use watane_host::{Caller, Host, Limits, LocalName, Mode};

async fn call(
    host: &std::sync::Arc<Host>,
    local: &LocalName,
    name: &str,
) -> Result<serde_json::Value, watane_host::CallError> {
    tokio::time::timeout(
        Duration::from_secs(10),
        host.call_async(
            Caller::Page,
            local.clone(),
            format!("api.{name}"),
            serde_json::Value::Null,
        ),
    )
    .await
    .expect("timeout")
}
fn mods() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods")
}

#[tokio::test]
async fn adv_s443_nested_option_stream() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let error = host
        .install_folders(&[mods().join("adv-sink"), mods().join("adv-src")], 0)
        .expect_err("wrapped stream result crossed pkg admission");
    assert!(
        error
            .to_string()
            .contains("nested-call result holds no wrapped future or stream"),
        "{error}"
    );
}

#[tokio::test]
async fn adv_s443_nested_result_bytes_uncharged() {
    let home = tempfile::tempdir().unwrap();
    let limits = Limits {
        inbound_pair_bytes: 1024,
        inbound_total_bytes: 1024,
        ..Limits::default()
    };
    let host = Host::open(home.path(), Mode::Preview, limits).unwrap();
    host.install_folders(
        &[mods().join("adv-sink-big"), mods().join("adv-src-big")],
        0,
    )
    .unwrap();
    let src = LocalName::parse("adv-src-big").unwrap();
    assert_eq!(call(&host, &src, "bump").await.unwrap(), 1);
    let error = call(&host, &src, "pull-big")
        .await
        .expect_err("a 1 MiB nested result crossed a 1 KiB inbound allowance");
    assert_eq!(
        error.code,
        watane_host::CallCode::Limit(watane_host::Limit::Inbound)
    );
    assert_eq!(
        call(&host, &src, "bump").await.unwrap(),
        2,
        "inbound refusal ended the caller instance"
    );
}

#[tokio::test]
async fn adv_s443_sequential_nested_results_do_not_accumulate() {
    let home = tempfile::tempdir().unwrap();
    let limits = Limits {
        inbound_pair_bytes: 3 << 19,
        inbound_total_bytes: 3 << 19,
        ..Limits::default()
    };
    let host = Host::open(home.path(), Mode::Preview, limits).unwrap();
    host.install_folders(
        &[mods().join("adv-sink-big"), mods().join("adv-src-twice")],
        0,
    )
    .unwrap();
    let src = LocalName::parse("adv-src-big").unwrap();
    assert_eq!(call(&host, &src, "pull-big").await.unwrap(), 1 << 20);
}
