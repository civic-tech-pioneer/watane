//! S611 throwaway host state read profile through the existing echo fixture.
#![allow(clippy::unwrap_used, reason = "spike harness")]
use serde_json::json;
use std::path::Path;
use watane_host::{Caller, Host, Limits, LocalName, Mode};

#[test]
fn profile_state_get_through_echo() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods/echo");
    host.install_folders(&[fixture], 0).unwrap();
    let name = LocalName::parse("echo").unwrap();
    for (key, size) in [
        ("b200", 200),
        ("b28500", 28_500),
        ("b52000", 52_000),
        ("b96000", 96_000),
    ] {
        host.call(
            &Caller::Page,
            &name,
            "api.put",
            json!({"key": key, "value": vec![73u8; size]}),
        )
        .unwrap();
        for _ in 0..30 {
            let answer = host
                .call(
                    &Caller::Page,
                    &name,
                    "api.s611-timed-read",
                    json!({"key": key}),
                )
                .unwrap();
            eprintln!(
                "S611 guest bytes={} guest_ns={}",
                size,
                answer.as_u64().unwrap()
            );
        }
    }
}
