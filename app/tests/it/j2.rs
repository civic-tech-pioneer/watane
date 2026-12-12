#![cfg(feature = "driver")]
#![allow(
    clippy::unwrap_used,
    clippy::disallowed_methods,
    reason = "tests may panic, catch panics, and share lock-only mutexes that guard no data"
)]

use crate::support;
use crate::support::GUI;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use support::driver::App;
use support::journey::*;
fn both() -> Vec<std::path::PathBuf> {
    vec![fixture("recommendations"), fixture("reading-list")]
}
fn plan(app: &App) {
    let text = app.eval("consent", "document.body.textContent");
    let text = text.as_str().unwrap();
    assert!(text.find("Reading list").unwrap() < text.find("Recommendations").unwrap());
    assert_eq!(app.eval("consent", "Array.from(document.querySelectorAll('main section'), e => e.textContent.includes('local'))"), json!([true, true]));
    for line in [
        "Keep its own data on this device",
        "Call books of reading-list (local)",
        "Call mods:reading-list/books@0.1.0 of reading-list (local)",
        "Receive the mods:reading-list/events@0.1.0 events of reading-list (local)",
        "uses reading-list (local)",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
}
// Count actual IPC calls; allow scheduling delays under a loaded GUI suite.
fn wait_for_library_polls(app: &App) {
    let count = || {
        app.log()["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["label"] == "main" && c["cmd"] == "mods_list")
            .count()
    };
    let target = count() + 2;
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        let actual = count();
        if actual >= target {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "library polling timed out: {actual} calls, expected {target}"
        );
        std::thread::yield_now();
    }
}

fn close_recommendations(app: &App) {
    app.close("mod-recommendations");
    let deadline = Instant::now() + TIMEOUT;
    while app
        .windows()
        .iter()
        .any(|w| w["label"] == "mod-recommendations")
    {
        assert!(
            Instant::now() < deadline,
            "recommendations window did not close"
        );
        std::thread::yield_now();
    }
}

#[test]
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn ac5_s90_hidden_window_still_polls_library() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let home = tempfile::tempdir().unwrap();
    let app = App::start(home.path(), &[]);
    assert!(app.wait("main", TIMEOUT));
    until(&app, "main", "document.body.dataset.ready === 'true'");
    assert_eq!(app.eval("main", "document.hidden"), true);
    wait_for_library_polls(&app);
    assert!(app.quit().success());
}

#[test]
// APP-F-19 (part): checks that the plan lists reading-list before recommendations, both `local`, with the grant words and `uses reading-list (local)`, and that withholding the storage grant leaves it off; not headings, publishers or the `new` mark.
// APP-F-20 (part): checks that chosen folders become one plan installed after approval; not dropped folders.
// APP-F-23 (part): checks that a withheld grant is given back in the library with no consent view; not open, disable, enable, remove or withdraw.
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn ac4_s2_install_order_and_s2b_withhold_storage_app_f_19_app_f_20_app_f_23() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let home = tempfile::tempdir().unwrap();
    let app = App::start(home.path(), &[]);
    begin_install(&app, &both());
    plan(&app);
    app.eval(
        "consent",
        "document.querySelector('input[type=checkbox]').checked = false; null",
    );
    approve(&app);
    for local in ["reading-list", "recommendations"] {
        installed(&app, local);
    }
    assert_eq!(
        std::fs::read_dir(active_mods(home.path())).unwrap().count(),
        2
    );
    until(
        &app,
        "main",
        "document.querySelector('[data-local=reading-list] [data-key=storage] .sw').getAttribute('aria-checked') === 'false'",
    );
    // A withheld grant is given back from the library, with no consent view.
    invoke(
        &app,
        "grant_give",
        json!({"local":"reading-list","key":"storage"}),
    );
    until(
        &app,
        "main",
        "!!document.querySelector('[data-local=reading-list] [data-key=storage] .sw') && document.querySelector('[data-local=reading-list] [data-key=storage] .sw').getAttribute('aria-checked') === 'true'",
    );
    assert!(!app.windows().iter().any(|w| w["label"] == "consent"));
    assert!(app.quit().success());
}
#[test]
// APP-F-23 (part): checks open, disable with its warning and enable in the library; not remove or the grants.
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn ac7_idle_polling_disabled_entry_and_consent_focus_app_f_23() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let home = tempfile::tempdir().unwrap();
    // WebKit reports `document.hidden` for a hidden or occluded window (NOTES S12a-2);
    // the poll gate reads it, so the test declares the main page visible.
    let app = App::start(home.path(), &[]);
    begin_install(&app, &both());
    approve(&app);
    installed(&app, "reading-list");
    open(&app, "reading-list");
    app.eval(
        "main",
        "Object.defineProperty(document, 'hidden', {get: () => false}); null",
    );
    wait_for_library_polls(&app);
    let ask = app.ask(json!({"kind":"install", "mods":[], "by_program":false}));
    assert!(app.wait("consent", TIMEOUT));
    let focus = app
        .windows()
        .into_iter()
        .find(|w| w["label"] == "consent")
        .unwrap()["focused"]
        .clone();
    invoke(&app, "mod_open", json!({"local":"reading-list"}));
    assert_eq!(
        app.windows()
            .into_iter()
            .find(|w| w["label"] == "consent")
            .unwrap()["focused"],
        focus
    );
    app.close("consent");
    assert_eq!(ask.wait(TIMEOUT), Some(json!({"answer":"deny"})));
    app.eval(
        "main",
        "document.querySelector('[data-local=reading-list] button.disable').click(); null",
    );
    until(
        &app,
        "main",
        "!document.querySelector('#confirm-panel').hidden",
    );
    assert!(
        app.eval(
            "main",
            "document.querySelector('#confirm-panel').textContent"
        )
        .as_str()
        .unwrap()
        .contains("Recommendations")
    );
    app.eval(
        "main",
        "document.querySelector('#confirm-continue').click(); null",
    );
    until(
        &app,
        "main",
        "document.querySelector('[data-tile=reading-list] .badge')?.textContent === 'Off' && !!document.querySelector('[data-local=reading-list] button.enable') && !document.querySelector('[data-local=reading-list] button.open')",
    );
    app.eval(
        "main",
        "document.querySelector('[data-local=reading-list] button.enable').click(); null",
    );
    until(
        &app,
        "main",
        "!!document.querySelector('[data-local=reading-list] button.open')",
    );
    assert!(app.quit().success());
}
#[test]
// APP-F-20 (part): checks that dropped paths give one plan of both mods in install order, installed only after approval; not the folder chooser.
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn ac9_s2_dropped_folders_ask_for_one_plan_and_install_after_consent_app_f_20() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let home = tempfile::tempdir().unwrap();
    let app = App::start(home.path(), &[]);
    assert!(app.wait("main", TIMEOUT));
    until(&app, "main", "document.body.dataset.ready === 'true'");
    // The native drop event calls the page's drop handler with the dropped paths (views.rs).
    app.eval(
        "main",
        &format!("window.wataneDropped({}); null", json!(both())),
    );
    assert!(app.wait("consent", TIMEOUT));
    until(&app, "consent", "document.body.dataset.ready === 'true'");
    plan(&app);
    assert!(
        !active_mods(home.path()).exists()
            || std::fs::read_dir(active_mods(home.path()))
                .unwrap()
                .next()
                .is_none(),
        "nothing installs before the participant approves"
    );
    approve(&app);
    for local in ["reading-list", "recommendations"] {
        installed(&app, local);
    }
    assert!(app.quit().success());
}
#[test]
// APP-F-21 (part): checks that one missing provider is named and nothing installs; not several missing providers.
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn ac10_s2_missing_provider_is_named_and_nothing_installs_app_f_21() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let home = tempfile::tempdir().unwrap();
    let app = App::start(home.path(), &[]);
    assert!(app.wait("main", TIMEOUT));
    until(&app, "main", "document.body.dataset.ready === 'true'");
    app.eval(
        "main",
        &format!(
            "window.__result = null; window.__TAURI_INTERNALS__.invoke('install_paths', {{paths: {}}}).then(value => window.__result = {{ok:value}}, error => window.__result = {{error}}); null",
            json!([fixture("recommendations")])
        ),
    );
    until(&app, "main", "window.__result !== null");
    let result = app.eval("main", "window.__result");
    assert_eq!(result["error"]["code"], "missing_providers", "{result}");
    assert!(
        result["error"]["message"]
            .as_str()
            .unwrap()
            .contains("reading-list"),
        "{result}"
    );
    assert!(!app.windows().iter().any(|w| w["label"] == "consent"));
    assert!(
        !active_mods(home.path()).exists()
            || std::fs::read_dir(active_mods(home.path()))
                .unwrap()
                .next()
                .is_none()
    );
    assert!(app.quit().success());
}
#[test]
// APP-F-24
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn ac8_remove_defaults_to_keep_data_and_unknown_keys_fail_app_f_24() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let home = tempfile::tempdir().unwrap();
    let app = App::start(home.path(), &[]);
    begin_install(&app, &both());
    approve(&app);
    installed(&app, "recommendations");
    // Reopen: a consent window that just closed can clear main's focused
    // element in a hidden driver window ~40 ms later (app NOTES, S88).
    assert!(app.quit().success());
    let app = App::start(home.path(), &[]);
    assert!(app.wait("main", TIMEOUT));
    until(&app, "main", "document.body.dataset.ready === 'true'");
    installed(&app, "recommendations");
    app.eval(
        "main",
        "document.querySelector('[data-local=recommendations] button.remove').click(); null",
    );
    until(
        &app,
        "main",
        "!document.querySelector('#confirm-panel').hidden",
    );
    assert_eq!(
        app.eval(
            "main",
            "document.querySelector('#confirm-title').textContent"
        ),
        "Remove Recommendations?"
    );
    assert_eq!(
        app.eval(
            "main",
            "Array.from(document.querySelectorAll('#data-choice label'), b => b.textContent)"
        ),
        json!(["Keep its data", "Delete its data"])
    );
    assert_eq!(
        app.eval("main", "document.querySelector('#keep-data').checked"),
        true
    );
    assert_eq!(
        app.eval("main", "document.activeElement.id"),
        "confirm-cancel"
    );
    app.eval("main", "document.querySelector('#keep-data').click(); document.querySelector('#confirm-continue').click(); null");
    until(
        &app,
        "main",
        "!document.querySelector('[data-local=recommendations]')",
    );
    for cmd in ["grant_give", "grant_withdraw"] {
        app.eval("main", &format!("window.__badKey = null; window.__TAURI_INTERNALS__.invoke({}, {{local:'reading-list',key:'unknown'}}).catch(e => window.__badKey = e.code); null", json!(cmd)));
        until(&app, "main", "window.__badKey === 'not_found'");
    }
    assert!(app.quit().success());
}
fn book(app: &App, title: &str) {
    app.eval("mod-reading-list", &format!("document.querySelector('#title').value = {}; document.querySelector('#add').click(); null", json!(title)));
    until(
        app,
        "mod-reading-list",
        &format!(
            "document.querySelector('#books')?.textContent.includes({})",
            json!(title)
        ),
    );
}
#[test]
#[ignore = "slow: window journey installs, removes and reinstalls to check host storage preservation"]
fn s113_reinstall_after_keep_data_restores_books() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let home = tempfile::tempdir().unwrap();
    let app = App::start(home.path(), &[]);
    let paths = [fixture("reading-list")];
    begin_install(&app, &paths);
    approve(&app);
    installed(&app, "reading-list");
    open(&app, "reading-list");
    book(&app, "Dune");

    app.eval(
        "main",
        "document.querySelector('[data-local=reading-list] button.remove').click(); null",
    );
    until(
        &app,
        "main",
        "document.querySelector('#keep-data').checked && !document.querySelector('#confirm-panel').hidden",
    );
    app.eval(
        "main",
        "document.querySelector('#confirm-continue').click(); null",
    );
    until(
        &app,
        "main",
        "!document.querySelector('[data-tile=reading-list]')",
    );

    begin_install(&app, &paths);
    approve(&app);
    installed(&app, "reading-list");
    open(&app, "reading-list");
    until(
        &app,
        "mod-reading-list",
        "document.querySelector('#books')?.textContent.includes('Dune')",
    );
    assert!(app.quit().success());
}

#[test]
#[ignore = "slow: journey J2"]
// APP-F-23 (part): checks open, disable, enable, remove, withdraw and give back one grant, and that the page shows `not granted` in the host's message; not giving back a withheld grant.
fn ac5_journey_j2_app_f_23() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let home = tempfile::tempdir().unwrap();
    let app = App::start(home.path(), &[]);
    begin_install(&app, &both());
    plan(&app);
    approve(&app);
    for local in ["reading-list", "recommendations"] {
        installed(&app, local);
        open(&app, local);
    }
    book(&app, "Dune");
    until(
        &app,
        "mod-recommendations",
        "document.querySelector('#books')?.textContent.includes('Dune')",
    );
    assert!(app.quit().success());
    let app = App::start(home.path(), &[]);
    for local in ["reading-list", "recommendations"] {
        installed(&app, local);
        open(&app, local);
        until(
            &app,
            &format!("mod-{local}"),
            "document.querySelector('#books')?.textContent.includes('Dune')",
        );
    }
    // S90: a disabled provider's own host reason reaches the page.
    close_recommendations(&app);
    invoke(&app, "mod_disable", json!({"local":"reading-list"}));
    open(&app, "recommendations");
    until(
        &app,
        "mod-recommendations",
        "document.querySelector('#error').textContent.includes('disabled or unavailable')",
    );
    invoke(&app, "mod_enable", json!({"local":"reading-list"}));
    // The consumer stays open: enabling its provider reloads it and reads again.
    assert!(app.wait("mod-recommendations", TIMEOUT));
    until(
        &app,
        "mod-recommendations",
        "document.querySelector('#books')?.textContent.includes('Dune') && document.querySelector('#error').textContent === ''",
    );
    // Disable must refresh the already-open consumer too, without a reopen.
    invoke(&app, "mod_disable", json!({"local":"reading-list"}));
    assert!(app.wait("mod-recommendations", TIMEOUT));
    until(
        &app,
        "mod-recommendations",
        "document.querySelector('#error').textContent.includes('disabled or unavailable')",
    );
    invoke(&app, "mod_enable", json!({"local":"reading-list"}));
    assert!(app.wait("mod-recommendations", TIMEOUT));
    until(
        &app,
        "mod-recommendations",
        "document.querySelector('#books')?.textContent.includes('Dune') && document.querySelector('#error').textContent === ''",
    );
    until(
        &app,
        "main",
        "!!document.querySelector('[data-local=reading-list] button.open')",
    );
    open(&app, "reading-list");
    let key = "call mods:reading-list/books@0.1.0 from local/reading-list";
    invoke(
        &app,
        "grant_withdraw",
        json!({"local":"recommendations","key":key}),
    );
    book(&app, "Foundation");
    until(
        &app,
        "mod-recommendations",
        "document.querySelector('#error').textContent.includes('not granted or no provider is linked')",
    );
    invoke(
        &app,
        "grant_give",
        json!({"local":"recommendations","key":key}),
    );
    assert!(!app.windows().iter().any(|w| w["label"] == "consent"));
    until(
        &app,
        "mod-recommendations",
        "document.querySelector('#books')?.textContent.includes('Foundation') && !document.querySelector('#error')?.textContent",
    );
    // S11 through the agent controls.
    area(&app, "#settings");
    app.eval("main", "document.querySelector('#toolset-name').value = 'reader'; document.querySelector('input[value=\"reading-list:books.list\"]').checked = true; document.querySelector('#save-toolset').click(); null");
    until(
        &app,
        "main",
        "document.querySelector('#toolsets').textContent.includes('reader')",
    );
    // AC2/AC3: labels and saved entries use the same name as tools/call.
    let tool_name = "reading-list_books_list";
    let text = app.eval("main", "document.body.textContent");
    assert!(text.as_str().unwrap().contains(tool_name));
    assert!(!text.as_str().unwrap().contains("reading-list:books.list"));
    assert_eq!(
        app.eval("main", "document.querySelector('input[value=\"reading-list:books.list\"]').parentElement.textContent"),
        tool_name
    );
    assert!(
        app.eval("main", "document.querySelector('#toolsets').textContent")
            .as_str()
            .unwrap()
            .contains(tool_name)
    );
    assert_eq!(
        invoke(&app, "tools_list", json!({}))
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["entry"] == "reading-list:books.list")
            .unwrap()["tool"],
        tool_name
    );
    app.eval("main", "document.querySelector('#token-toolset').value = 'reader'; document.querySelector('#handle').value = 'claude'; document.querySelector('#issue-token').click(); null");
    until(
        &app,
        "main",
        "!!document.querySelector('#token-secret').textContent",
    );
    let token = app.eval(
        "main",
        "document.querySelector('#token-secret').textContent",
    );
    let url = app.eval("main", "document.querySelector('#mcp-url').textContent");
    app.eval(
        "main",
        "document.querySelector('#close-token').click(); null",
    );
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(TIMEOUT)
        .build()
        .unwrap();
    let call = || {
        client.post(url.as_str().unwrap()).bearer_auth(token.as_str().unwrap()).json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":tool_name,"arguments":{}}})).send().unwrap()
    };
    let result: Value = call().json().unwrap();
    assert_eq!(result["result"]["isError"], false);
    assert!(result.to_string().contains("Foundation"));
    until(&app, "main", "!!document.querySelector('#tokens button')");
    app.eval(
        "main",
        "document.querySelector('#tokens button').click(); null",
    );
    until(&app, "main", "!document.querySelector('#tokens button')");
    assert_eq!(call().status(), 401);
    // S58 AC1: remove a second toolset through its saved row.
    app.eval("main", "document.querySelector('#toolset-name').value = 'temporary'; document.querySelector('#save-toolset').click(); null");
    until(
        &app,
        "main",
        "Array.from(document.querySelectorAll('#token-toolset option')).some(o => o.value === 'temporary')",
    );
    app.eval("main", "Array.from(document.querySelectorAll('#toolsets p')).find(row => row.textContent.startsWith('temporary:')).querySelector('.remove-toolset').click(); null");
    until(
        &app,
        "main",
        "!document.querySelector('#toolsets').textContent.includes('temporary') && !Array.from(document.querySelectorAll('#token-toolset option')).some(o => o.value === 'temporary')",
    );
    assert!(
        app.eval(
            "main",
            "document.querySelector('#toolsets').textContent.includes('reader')"
        )
        .as_bool()
        .unwrap()
    );
    app.eval("main", "window.__removeError = null; window.__TAURI_INTERNALS__.invoke('toolset_remove', {name:'missing'}).then(() => window.__removeError = {code:'unexpected_success'}, e => window.__removeError = e); null");
    until(&app, "main", "window.__removeError !== null");
    assert_eq!(app.eval("main", "window.__removeError.code"), "no_toolset");
    area(&app, "#mods");
    // S10: prove recommendations' own received-event state is populated.
    until(
        &app,
        "mod-recommendations",
        "JSON.parse(document.querySelector('#books').textContent)[1].includes('Foundation')",
    );
    app.eval(
        "main",
        "document.querySelector('[data-local=recommendations] button.remove').click(); null",
    );
    until(
        &app,
        "main",
        "!document.querySelector('#confirm-panel').hidden",
    );
    app.eval(
        "main",
        "document.querySelector('#delete-data').click(); document.querySelector('#confirm-continue').click(); null",
    );
    until(
        &app,
        "main",
        "!document.querySelector('[data-local=recommendations]')",
    );
    assert!(!active_mods(home.path()).join("recommendations").exists());
    begin_install(&app, &[fixture("recommendations")]);
    approve(&app);
    installed(&app, "recommendations");
    open(&app, "recommendations");
    until(
        &app,
        "mod-recommendations",
        "document.querySelector('#books')?.textContent.endsWith(',[]]')",
    );
    assert!(app.quit().success());
}
