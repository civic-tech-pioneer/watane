//! The ChatGPT group of Settings, run as the shipped script against a stand-in page (TECHNICAL 5.3, 19.1).

#[test]
fn ac2_sign_in_error_never_sits_beside_the_waiting_line() {
    let run = std::process::Command::new("node")
        .arg("tests/support/settings_dom.mjs")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
}
