//! Regressions found in the S193 review of the driver's lost-eval reply (TECHNICAL 10).

#![cfg(feature = "driver")]
#![allow(
    clippy::unwrap_used,
    clippy::disallowed_methods,
    reason = "tests may panic and catch panics to read a driver reply"
)]

use crate::support::GUI;
use crate::support::driver::App;
use serde_json::{Value, json};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(30);
const ROUNDS: usize = 5;

/// An eval that closes its own window can lose its callback: that is a close race, and
/// the reply must not read the webview as reachable on a loaded page (PR #204, review r1).
/// Best effort: the assertion on the reply only runs when an eval loses its callback, and
/// under Xvfb on Linux none did (0 lost in 20 rounds, 6 runs), so a pass may not have
/// exercised the close race. The test prints the lost count. The formatter's unit test in
/// `driver.rs` is the real coverage of the reply.
#[test]
#[ignore = "slow: only the real binary shows how its event loop answers a window closed mid-eval"]
fn regress_s193_close_race_eval_is_not_reported_alive() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let home = tempfile::tempdir().unwrap();
    let app = App::start(home.path(), &[]);
    let request: Value = json!({"kind":"install","by_program":false,"mods":[{"local":"books",
        "name":"Books","slug":"books","version":"1.2.3","release":null,"publisher":null,
        "replaces":null,"grants":[],"uses":[]}]});
    let mut lost = 0;
    for _ in 0..ROUNDS {
        let ask = app.ask(request.clone());
        assert!(app.wait("consent", TIMEOUT));
        crate::support::journey::until(&app, "consent", "document.body.dataset.ready === 'true'");
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            app.eval_raw("consent", "document.querySelector('#deny').click(); null")
        }));
        if let Err(panic) = outcome {
            lost += 1;
            let said = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_default();
            assert!(
                !(said.contains("webview reachable") && said.contains("page loaded: true")),
                "a close race was reported alive: {said}"
            );
        }
        assert_eq!(ask.wait(TIMEOUT), Some(json!({"answer":"deny"})));
        let end = std::time::Instant::now() + TIMEOUT;
        while app.windows().iter().any(|w| w["label"] == "consent") {
            assert!(std::time::Instant::now() < end, "consent window never went");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    eprintln!("lost callbacks: {lost}");
    assert!(app.quit().success());
}
