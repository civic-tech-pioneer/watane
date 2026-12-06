//! Followed-read install consent starts withheld (TECHNICAL 17.2).

#[test]
fn followed_read_words() {
    let result = std::process::Command::new("node")
        .args([
            "tests/support/consent_dom.mjs",
            "regress_s400_followed_read_new_unchecked",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run consent DOM check");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
