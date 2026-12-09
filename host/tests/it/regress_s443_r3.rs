//! S443 r3 user-sim regressions: a linked interface with a record type, a large nested argument.
#[allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::streams::Env;
use serde_json::json;
use std::time::Duration;
use watane_host::{Caller, LocalName};

#[tokio::test]
// pkg 4.5, host 5.3: an ordinary provider and caller whose linked interface declares a record
// type (`record info`) link and work; the link check must not read the type as a function.
async fn regress_s443_linked_interface_with_a_record_type_installs_and_works() {
    let env = Env::new(&[]);
    let mods = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
    env.host
        .install_folders(&[mods.join("rec-prov"), mods.join("rec-page")], 0)
        .expect("a linked interface with a record type was refused");
    let info = env.host.call_async(Caller::Page, LocalName::parse("rec-page").unwrap(),
        "api.describe".into(), json!({"n": 7})).await.unwrap();
    assert_eq!(info, json!(7));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// HOST-F-6, 6.2, 6.7 rule 3: a 3 MB byte list (a photo) handed to a linked provider is within
// the 16 MiB inbound allowance; it reaches the provider, and never traps the caller's instance.
async fn regress_s443_nested_call_with_a_3_mb_byte_list_works() {
    let env = Env::new(&["bytes-prov", "bytes-page"]);
    let page = LocalName::parse("bytes-page").unwrap();
    let waiting = {
        let host = std::sync::Arc::clone(&env.host);
        let page = page.clone();
        tokio::spawn(async move {
            host.call_async(Caller::Page, page, "api.wait".into(), json!(null)).await
        })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    let uploaded = env.host.call_async(Caller::Page, page.clone(), "api.upload".into(),
        json!({"n": 3_000_000})).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let other_ended = waiting.is_finished();
    waiting.abort();
    assert_eq!(uploaded.map_err(|e| e.code), Ok(json!(3_000_000)), "the 3 MB upload failed");
    assert!(!other_ended, "the mod's other waiting call ended with the upload");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// HOST-F-6, 6.2: an 8 MiB nested byte list stays within the 16 MiB pair allowance.
async fn regress_s443_nested_call_with_an_8_mib_byte_list_works() {
    let env = Env::new(&["bytes-prov", "bytes-page"]);
    let page = LocalName::parse("bytes-page").unwrap();
    let uploaded = env.host.call_async(Caller::Page, page.clone(), "api.upload".into(),
        json!({"n": 8 << 20})).await;
    assert_eq!(uploaded.map_err(|e| e.code), Ok(json!(8 << 20)), "the 8 MiB upload failed");
    assert_eq!(env.host.call_async(Caller::Page, page, "api.quick".into(), json!(null)).await.unwrap(), json!(42));
}
