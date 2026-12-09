//! S443 r1 F1.7: a linked installed provider must expose async functions to an async caller.

use std::path::Path;
use watane_host::{Host, Limits, Mode};

#[test]
fn s443_async_caller_refuses_a_link_to_an_installed_sync_provider() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let mods = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
    let result = host.install_folders(
        &[mods.join("async-provider-sync"), mods.join("async-page")],
        0,
    );
    let error = result.expect_err("linked sync provider export was admitted");
    assert_eq!(error.code(), "refused", "{error:?}");
    assert!(
        error.to_string().contains("synchronous provider export"),
        "{error:?}"
    );
}
