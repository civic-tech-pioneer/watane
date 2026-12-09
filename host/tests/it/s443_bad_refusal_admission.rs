//! A component may bundle a locally altered copy of watane:host WIT.
//! The host must reject an incompatible refusal result before execution.

use std::path::Path;
use watane_host::{Host, Limits, Mode};

#[test]
fn altered_state_put_error_type_is_rejected_at_admission() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods/async-bad-refusal");
    let result = host.install_folders(&[fixture], 0);
    assert!(
        result.is_err(),
        "incompatible 0.2.0 state.put error type was admitted"
    );
}
