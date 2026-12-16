//! A nested object with incompatible methods is refused at link time.

use std::path::Path;
use watane_host::{Host, Limits, Mode};

#[test]
fn s524_nested_object_method_mismatch_is_no_function() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let mods = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
    let error = host
        .install_folders(&[mods.join("s524-maker"), mods.join("s524-mismatch")], 0)
        .expect_err("nested counter with a mismatched method was linked");
    assert_eq!(error.code(), "no_function", "{error:?}");
    assert_eq!(error.status(), 404);
}
