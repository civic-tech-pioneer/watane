//! S443 r1 F1.7: a linked installed provider must expose async functions to an async caller.

use std::path::Path;
use watane_host::{Host, Limits, Mode};

#[test]
fn s443_async_caller_refuses_a_link_to_an_installed_sync_provider() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let mods = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
    let alone_home = tempfile::tempdir().unwrap();
    let alone = Host::open(alone_home.path(), Mode::Preview, Limits::default()).unwrap();
    alone
        .install_folders(&[mods.join("async-provider-sync")], 0)
        .expect("a standalone 0.1.0 sync provider remains valid");
    let result = host.install_folders(
        &[mods.join("async-provider-sync"), mods.join("async-page")],
        0,
    );
    let error = result.expect_err("linked sync provider export was admitted");
    assert_eq!(error.code(), "no_function", "{error:?}");
    assert_eq!(error.status(), 404);
    assert!(
        error.to_string().contains("synchronous provider export"),
        "{error:?}"
    );
}

#[test]
fn s443_version_compatible_sync_provider_is_refused_for_async_caller() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let mods = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
    let result = host.install_folders(
        &[
            mods.join("async-provider-sync-next"),
            mods.join("async-page"),
        ],
        0,
    );
    let error = result.expect_err("a compatible newer sync provider export was admitted");
    assert_eq!(error.code(), "no_function", "{error:?}");
    assert_eq!(error.status(), 404);
    assert!(
        error.to_string().contains("synchronous provider export"),
        "{error:?}"
    );
}
