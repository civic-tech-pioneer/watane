//! S612 typed state byte-list binding regression and guest-boundary rate (TECHNICAL 6.4).
#![allow(clippy::unwrap_used, reason = "integration tests may panic")]

use serde_json::{Value, json};
use std::path::Path;
use watane_host::{CallCode, Caller, Host, Limit, Limits, LocalName, Mode};
use watane_pkg::Grant;

fn host(limits: Limits) -> (tempfile::TempDir, std::sync::Arc<Host>, LocalName) {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, limits).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods/echo");
    host.install_folders(&[fixture], 0).unwrap();
    (home, host, LocalName::parse("echo").unwrap())
}

fn call(
    host: &Host,
    name: &LocalName,
    function: &str,
    args: Value,
) -> Result<Value, watane_host::CallError> {
    host.call(&Caller::Page, name, function, args)
}

// HOST-F-8 (part): typed byte lists round-trip and failed calls do not commit earlier writes.
// HOST-F-9 (part): typed get and put still reject a withdrawn storage grant.
#[test]
fn typed_state_round_trip_and_refusals() {
    let (_home, host, name) = host(Limits {
        value_bytes: 100_000,
        ..Limits::default()
    });
    for size in [200, 28_500, 52_000, 96_000] {
        let bytes: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
        let key = format!("b{size}");
        call(&host, &name, "api.put", json!({"key": key, "value": bytes})).unwrap();
        assert_eq!(
            call(&host, &name, "api.read", json!([key])).unwrap(),
            json!(bytes)
        );
    }
    let storage = Grant::Storage;
    host.revoke(&name, &storage).unwrap();
    for (function, args) in [
        ("api.read", json!(["b200"])),
        ("api.put", json!(["denied", [1]])),
    ] {
        let error = call(&host, &name, function, args).unwrap_err();
        assert_eq!(error.code, CallCode::NotGranted);
        assert!(error.message.contains("watane:host/state"), "{error}");
    }
}

// HOST-F-8 (part): an oversized second put aborts the earlier typed put.
#[test]
fn typed_put_size_limit_rolls_back() {
    let (_home, host, name) = host(Limits {
        value_bytes: 4,
        ..Limits::default()
    });
    let error = call(&host, &name, "api.put-then-fail", json!(null)).unwrap_err();
    assert_eq!(error.code, CallCode::Limit(Limit::StateSize));
    assert_eq!(
        call(&host, &name, "api.read", json!(["atomic"])).unwrap(),
        json!(null)
    );
}

// HOST-F-8 (part): a cancelled task's late typed get is refused after its active call ends.
#[tokio::test]
async fn typed_get_after_cancel_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(
        home.path(),
        Mode::Preview,
        Limits {
            quota_bytes: 2,
            ..Limits::default()
        },
    )
    .unwrap();
    let mods = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
    host.install_folders(&[mods.join("async-provider"), mods.join("async-page")], 0)
        .unwrap();
    let page = LocalName::parse("async-page").unwrap();
    let provider = LocalName::parse("async-provider").unwrap();
    let error = host
        .call_async(Caller::Page, page, "api.probe-nested".into(), json!(null))
        .await
        .unwrap_err();
    assert_eq!(error.code, CallCode::Limit(Limit::StateQuota));
    for _ in 0..200 {
        let flags = host
            .call_async(
                Caller::Page,
                provider.clone(),
                "api.probe-flags".into(),
                json!(null),
            )
            .await
            .unwrap()
            .as_u64()
            .unwrap();
        if flags & (1 << 5) != 0 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("cancelled task's late state.get was not refused");
}

// HOST-F-8 (part): 96 KB guest-observed get must stay below the release-build bound in TECHNICAL 6.4.
#[test]
#[ignore = "slow: release-build state.get rate regression"]
fn typed_state_get_rate() {
    let (_home, host, name) = host(Limits::default());
    for size in [200, 28_500, 52_000, 96_000] {
        let key = format!("b{size}");
        call(
            &host,
            &name,
            "api.put",
            json!({"key": key, "value": vec![73u8; size]}),
        )
        .unwrap();
        let mut samples = Vec::new();
        for _ in 0..30 {
            let elapsed = call(&host, &name, "api.timed-read", json!([key])).unwrap();
            samples.push(elapsed.as_u64().unwrap());
        }
        samples.sort_unstable();
        eprintln!("S612 guest_get bytes={size} median_ns={}", samples[15]);
        if size == 96_000 {
            assert!(
                samples[15] < 3_000_000,
                "96 KB state.get regressed to {} ns",
                samples[15]
            );
        }
    }
}

#[tokio::test]
#[ignore = "slow: release-build nested byte-list comparison for #601"]
async fn nested_byte_list_return_rate() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let mods = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
    host.install_folders(&[mods.join("bytes-prov"), mods.join("bytes-page")], 0)
        .unwrap();
    let page = LocalName::parse("bytes-page").unwrap();
    for size in [200, 28_500, 52_000, 96_000] {
        let mut samples = Vec::new();
        for _ in 0..30 {
            let elapsed = host
                .call_async(
                    Caller::Page,
                    page.clone(),
                    "api.timed-return".into(),
                    json!([size]),
                )
                .await
                .unwrap();
            samples.push(elapsed.as_u64().unwrap());
        }
        samples.sort_unstable();
        eprintln!("S612 nested_return bytes={size} median_ns={}", samples[15]);
    }
}
