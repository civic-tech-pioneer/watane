//! S443: real async component page in the Tauri window, with a linked provider.

#![cfg(feature = "driver")]
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::support;
use crate::support::GUI;
use serde_json::json;
use support::driver::App;
use support::journey::{
    TIMEOUT, approve, begin_install, installed, invoke, open, until, until_within,
};
use support::manage::host_fixture;

const PAGE: &str = "mod-async-page";

#[test]
// HOST-F-62 (part): checks that the real Tauri page can call an async export, receive a linked provider's byte stream in order, and see an active stream end on grant withdrawal; provider on-cancel is checked by the host runtime test.
#[ignore = "slow: S457 starts a real app, async page and provider stream"]
fn s443_real_async_page_provider_stream_host_f_62() {
    let _gui = GUI.lock().unwrap();
    let home = tempfile::tempdir().unwrap();
    let app = App::start(home.path(), &[]);
    begin_install(
        &app,
        &[host_fixture("async-provider"), host_fixture("async-page")],
    );
    approve(&app);
    installed(&app, "async-provider");
    installed(&app, "async-page");
    open(&app, "async-page");
    until(
        &app,
        PAGE,
        "!!document.querySelector('#start') && !!window.watane",
    );
    app.eval(PAGE, "document.querySelector('#start').click(); null");
    until_within(
        &app,
        PAGE,
        "document.querySelector('#chunks').textContent === 'first,second' && document.querySelector('#end').textContent === 'ended'",
        TIMEOUT,
    );
    assert_eq!(
        app.eval(PAGE, "document.querySelector('#chunks').textContent"),
        json!("first,second")
    );
    assert_eq!(
        app.eval(PAGE, "document.querySelector('#end').textContent"),
        json!("ended")
    );

    app.eval(PAGE, "document.querySelector('#hold').click(); null");
    until(
        &app,
        PAGE,
        "document.querySelector('#hold-chunks').textContent === 'first'",
    );
    let mods = invoke(&app, "mods_list", json!({}));
    let page = mods
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["local"] == "async-page")
        .unwrap();
    let key = page["grants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["kind"] == "call")
        .unwrap()["key"]
        .clone();
    invoke(
        &app,
        "grant_withdraw",
        json!({"local":"async-page", "key":key.clone()}),
    );
    until_within(
        &app,
        PAGE,
        "document.querySelector('#hold-end').textContent === 'ended'",
        TIMEOUT,
    );

    // Close the page with another live handle. The host runtime test checks
    // that this also signals the provider's on-cancel hook.
    invoke(&app, "grant_give", json!({"local":"async-page", "key":key}));
    app.eval(PAGE, "document.querySelector('#hold').click(); null");
    until(
        &app,
        PAGE,
        "document.querySelector('#hold-chunks').textContent === 'first' && document.querySelector('#hold-end').textContent === ''",
    );
    app.close(PAGE);
    let deadline = std::time::Instant::now() + TIMEOUT;
    while app.windows().iter().any(|w| w["label"] == PAGE) {
        assert!(std::time::Instant::now() < deadline, "page did not close");
        std::thread::yield_now();
    }
    open(&app, "async-page");
    until(
        &app,
        PAGE,
        "!!document.querySelector('#start') && !!window.watane",
    );
    // Reopening creates a fresh page DOM after the previous window closes.
    assert_eq!(
        app.eval(PAGE, "document.querySelector('#hold-end').textContent"),
        json!("")
    );
    assert!(app.quit().success());
}
