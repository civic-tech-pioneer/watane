//! P22 consent and manager scope display (TECHNICAL 4, 9.5).
#[test]
fn scope_escaped_in_consent_and_manager() {
    let result = std::process::Command::new("node")
        .args(["tests/support/consent_dom.mjs", "s431_env_scope"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run consent DOM check");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
