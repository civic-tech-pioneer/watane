//! S466 watane-dev contract delivery with an async nested caller (TECHNICAL 8.1).
#![allow(clippy::unwrap_used, reason = "test fixtures may panic")]

use std::path::Path;

#[test]
fn s466_contract_deliver_awaits_fake_provider_call() {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/s466-listener");
    let slug = "s466-listener".parse().unwrap();
    let (report, problems) = watane_dev::contract::contract_tests(&dir, &slug).unwrap();
    assert!(
        problems
            .iter()
            .all(|p| p.code == watane_dev::outcome::Code::TestUncovered),
        "{problems:?}"
    );
    assert_eq!((report.files, report.failed), (1, 0));
    assert_eq!(report.passed, 2);
}

#[test]
fn s466_watane_dev_test_admits_async_subscription_world() {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/s466-listener");
    let (status, outcome) = crate::in_process::dev(&dir, &["test", "--json"], &[]);
    assert_eq!(status, 0, "{outcome}");
    assert_eq!(outcome["result"]["contract"]["passed"], 2, "{outcome}");
}
