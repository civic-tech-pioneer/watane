//! Release profile for S612 at the same guest call boundary and sizes as S611 (TECHNICAL 6.4).
#![allow(clippy::unwrap_used, reason = "local benchmark runner")]
use serde_json::json;
use std::path::Path;
use watane_host::{Caller, Host, Limits, LocalName, Mode};

fn median(samples: &mut [u64]) -> u64 {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

fn main() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let path = std::env::temp_dir().join(format!(
        "watane-s612-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&path).unwrap();
    let host = Host::open(&path, Mode::Preview, Limits::default()).unwrap();
    let mods = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
    host.install_folders(
        &[
            mods.join("echo"),
            mods.join("bytes-prov"),
            mods.join("bytes-page"),
        ],
        0,
    )
    .unwrap();
    let echo = LocalName::parse("echo").unwrap();
    let page = LocalName::parse("bytes-page").unwrap();

    for size in [200, 28_500, 52_000, 96_000] {
        let key = format!("b{size}");
        host.call(
            &Caller::Page,
            &echo,
            "api.put",
            json!({"key": key, "value": vec![73u8; size]}),
        )
        .unwrap();
        let mut state = Vec::new();
        let mut nested = Vec::new();
        for _ in 0..30 {
            let elapsed = host
                .call(&Caller::Page, &echo, "api.timed-read", json!([key]))
                .unwrap();
            state.push(elapsed.as_u64().unwrap());
            let elapsed = runtime
                .block_on(host.call_async(
                    Caller::Page,
                    page.clone(),
                    "api.timed-return".into(),
                    json!([size]),
                ))
                .unwrap();
            nested.push(elapsed.as_u64().unwrap());
        }
        println!(
            "bytes={size} state_get_median_ns={} nested_return_median_ns={}",
            median(&mut state),
            median(&mut nested)
        );
    }
    drop(host);
    std::fs::remove_dir_all(path).unwrap();
}
