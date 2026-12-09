//! Manager details must show overlapping Env grants in visible text.

#[test]
fn env_overlap_is_visible_in_manager_details() {
    let result = std::process::Command::new("node")
        .args(["tests/support/manager_dom.mjs", "s431-env-details"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run manager DOM check");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn scope_change_shows_both_scopes_in_manager_and_updates() {
    let result = std::process::Command::new("node")
        .args(["tests/support/manager_dom.mjs", "s431-scope-update"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run manager DOM check");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn scope_change_across_interface_version_is_visible_and_stacked() {
    let result = std::process::Command::new("node")
        .args(["tests/support/manager_dom.mjs", "regress-s431-scope-bump"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run manager DOM check");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
// #561 and #544: manager details and update cards show scope controls as code points.
fn request_scope_controls_are_visible_in_manager() {
    let result = std::process::Command::new("node")
        .args(["tests/support/manager_dom.mjs", "s445-scope-controls"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run manager DOM check");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
