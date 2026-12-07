//! Toolsets and tokens for agents through the real Settings page (TECHNICAL 11, S11).

#![cfg(feature = "driver")]
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::support;
use serde_json::{Value, json};
use support::driver::App;
use support::journey::*;

const ENTRY: &str = "reading-list:books.list";
const TOOL: &str = "reading-list_books_list";

#[test]
// Regress S416 (#446): wait for the install action before switching to Settings.
fn regress_s416_install_action_ends_before_switching_to_settings() {
    let (_home, app) = reading_list_app(true);
    // The note appears only after action() routes to #mods. If the helper
    // switches to Settings early, this wait exposes the later route change.
    until(
        &app,
        "main",
        "!!document.querySelector('#installed-note strong')",
    );
    assert_eq!(app.eval("main", "location.hash"), "#settings");
    assert!(app.quit().success());
}

fn app_with_reading_list() -> (tempfile::TempDir, App) {
    reading_list_app(false)
}

fn reading_list_app(delay_tools_list: bool) -> (tempfile::TempDir, App) {
    let home = tempfile::tempdir().unwrap();
    let app = App::start(home.path(), &[]);
    if delay_tools_list {
        app.eval(
            "main",
            "const i = window.__TAURI_INTERNALS__.invoke; window.__TAURI_INTERNALS__.invoke = (c, a, o) => c === 'tools_list' ? new Promise(r => setTimeout(r, 2000)).then(() => i(c, a, o)) : i(c, a, o); null",
        );
    }
    begin_install(&app, &[fixture("reading-list")]);
    approve(&app);
    installed(&app, "reading-list");
    // This first install adds a mod and produces an installed note only after
    // action() has finished refresh and its final #mods route.
    until(
        &app,
        "main",
        "!!document.querySelector('#installed-note strong')",
    );
    area(&app, "#settings");
    until(
        &app,
        "main",
        &format!("!!document.querySelector('input[value=\"{ENTRY}\"]')"),
    );
    (home, app)
}
fn save_toolset(app: &App, name: &str) {
    app.eval(
        "main",
        &format!("document.querySelector('#toolset-name').value = {}; document.querySelector('input[value=\"{ENTRY}\"]').checked = true; document.querySelector('#save-toolset').click(); null", json!(name)),
    );
    until(
        app,
        "main",
        &format!(
            "Array.from(document.querySelectorAll('#toolsets p')).some(p => p.textContent.startsWith({}))",
            json!(format!("{name}:"))
        ),
    );
}
fn issue(app: &App, toolset: &str, handle: &str) -> (String, String) {
    app.eval(
        "main",
        &format!("document.querySelector('#token-toolset').value = {}; document.querySelector('#handle').value = {}; document.querySelector('#issue-token').click(); null", json!(toolset), json!(handle)),
    );
    until(
        app,
        "main",
        "!!document.querySelector('#token-secret').textContent",
    );
    let token = app.eval(
        "main",
        "document.querySelector('#token-secret').textContent",
    );
    let url = app.eval("main", "document.querySelector('#mcp-url').textContent");
    (
        token.as_str().unwrap().to_owned(),
        url.as_str().unwrap().to_owned(),
    )
}

#[test]
// APP-F-25
fn s11_a_toolset_names_its_calls_by_mcp_tool_name_and_can_be_removed_app_f_25() {
    let (_home, app) = app_with_reading_list();
    // The call is offered by its MCP tool name, derived in Rust.
    assert_eq!(
        app.eval(
            "main",
            &format!(
                "document.querySelector('input[value=\"{ENTRY}\"]').parentElement.textContent"
            )
        ),
        TOOL
    );
    let tools = invoke(&app, "tools_list", json!({}));
    assert_eq!(
        tools
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["entry"] == ENTRY)
            .unwrap()["tool"],
        TOOL
    );
    save_toolset(&app, "reader");
    assert_eq!(
        invoke(&app, "toolsets_list", json!({})),
        json!([{"name":"reader","entries":[ENTRY],"tools":[TOOL]}])
    );
    // A saved entry keeps its tool name when its mod is disabled or unavailable.
    invoke(
        &app,
        "toolset_save",
        json!({"name":"ghost","entries":["ghost-mod:api.run"]}),
    );
    invoke(&app, "mod_disable", json!({"local":"reading-list"}));
    let sets = invoke(&app, "toolsets_list", json!({}));
    for (name, tool) in [("reader", TOOL), ("ghost", "ghost-mod_api_run")] {
        let row = sets
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["name"] == name)
            .unwrap_or_else(|| panic!("{sets}"));
        assert_eq!(row["tools"], json!([tool]), "{sets}");
    }
    until(
        &app,
        "main",
        &format!(
            "document.querySelector('#toolsets').textContent.includes({})",
            json!(TOOL)
        ),
    );
    // A bound token stays when its toolset is removed; the row and the choice go.
    let (_token, _url) = issue(&app, "reader", "claude");
    app.eval(
        "main",
        "document.querySelector('#close-token').click(); null",
    );
    app.eval("main", "Array.from(document.querySelectorAll('#toolsets p')).find(row => row.textContent.startsWith('reader:')).querySelector('.remove-toolset').click(); null");
    until(
        &app,
        "main",
        "!document.querySelector('#toolsets').textContent.includes('reader:') && !Array.from(document.querySelectorAll('#token-toolset option')).some(o => o.value === 'reader')",
    );
    let sets = invoke(&app, "toolsets_list", json!({}));
    assert_eq!(sets.as_array().unwrap().len(), 1, "{sets}");
    let tokens = invoke(&app, "tokens_list", json!({}));
    assert_eq!(tokens.as_array().unwrap().len(), 1, "{tokens}");
    assert_eq!(tokens[0]["toolset"], "reader");
    assert!(app.quit().success());
}

#[test]
// APP-F-26
// APP-F-27
fn s11_a_token_shows_once_is_listed_without_its_secret_and_ends_app_f_26_app_f_27() {
    let (_home, app) = app_with_reading_list();
    save_toolset(&app, "reader");
    let (token, url) = issue(&app, "reader", "claude");
    assert!(url.ends_with("/mcp/reader"), "{url}");
    assert!(!token.is_empty());
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(TIMEOUT)
        .build()
        .unwrap();
    let call = || {
        client
            .post(&url)
            .bearer_auth(&token)
            .json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":TOOL,"arguments":{}}}))
            .send()
            .unwrap()
    };
    let answer = call();
    assert_eq!(answer.status(), 200);
    let answer: Value = answer.json().unwrap();
    assert_eq!(answer["result"]["isError"], false, "{answer}");
    // Shown once: closing the dialog leaves the secret nowhere on the page.
    app.eval(
        "main",
        "document.querySelector('#close-token').click(); null",
    );
    until(
        &app,
        "main",
        "document.querySelector('#token-secret').textContent === ''",
    );
    // Listed with its toolset and handle, never with the secret.
    until(&app, "main", "!!document.querySelector('#tokens button')");
    let page = app.eval("main", "document.querySelector('#agents').textContent");
    assert!(!page.as_str().unwrap().contains(&token));
    let tokens = invoke(&app, "tokens_list", json!({}));
    assert_eq!(tokens.as_array().unwrap().len(), 1, "{tokens}");
    assert_eq!(tokens[0]["toolset"], "reader");
    assert_eq!(tokens[0]["handle"], "claude");
    assert!(!tokens.to_string().contains(&token));
    assert!(
        app.eval("main", "document.querySelector('#tokens').textContent")
            .as_str()
            .unwrap()
            .contains("claude")
    );
    // Ending it makes the same call unauthorized.
    app.eval(
        "main",
        "document.querySelector('#tokens button').click(); null",
    );
    until(&app, "main", "!document.querySelector('#tokens button')");
    assert_eq!(invoke(&app, "tokens_list", json!({})), json!([]));
    assert_eq!(call().status(), 401);
    assert!(app.quit().success());
}
