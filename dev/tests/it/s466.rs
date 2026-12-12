//! S466 watane-dev contract delivery with an async nested caller (TECHNICAL 8.1).
#![allow(clippy::unwrap_used, reason = "test fixtures may panic")]

use std::path::Path;

#[test]
fn s466_watane_dev_test_admits_async_subscription_world() {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/s466-listener");
    let (status, outcome) = crate::in_process::dev(&dir, &["test", "--json"], &[]);
    assert_eq!(status, 0, "{outcome}");
    assert_eq!(outcome["result"]["contract"]["passed"], 2, "{outcome}");
    assert_eq!(
        outcome["result"]["check"]["subscriptions"],
        serde_json::json!(["mods:s466-source/changes@0.1.0"]),
        "{outcome}"
    );
}
