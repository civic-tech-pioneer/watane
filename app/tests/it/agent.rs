//! Real Settings journeys for agent accounts (TECHNICAL 19.6).

#![cfg(all(feature = "driver", unix))]
#![allow(
    clippy::unwrap_used,
    clippy::disallowed_methods,
    reason = "test fixtures and the shared lock-only GUI mutex"
)]

#[allow(
    dead_code,
    reason = "the issuer fault fixtures are exercised in unit tests"
)]
#[path = "../support/issuer.rs"]
mod issuer;

use crate::support::GUI;
use crate::support::driver::App;
use crate::support::journey::{
    TIMEOUT, active_mods, approve, begin_install, copy_dir, deny, fixture, installed, invoke, open,
    until,
};
use crate::support::manage::host_fixture;
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn settings(home: &Path, env: &[(&str, &str)]) -> App {
    let app = App::start(home, env);
    assert!(app.wait("main", TIMEOUT));
    until(&app, "main", "document.body.dataset.ready === 'true'");
    app.menu("settings");
    until(
        &app,
        "main",
        "location.hash === '#settings' && !document.querySelector('#settings').hidden",
    );
    app
}

fn click(app: &App, selector: &str) {
    app.eval(
        "main",
        &format!("document.querySelector({}).click(); null", json!(selector)),
    );
}

fn text_is(app: &App, selector: &str, expected: &str) {
    until(
        app,
        "main",
        &format!(
            "document.querySelector({}).textContent.trim() === {}",
            json!(selector),
            json!(expected)
        ),
    );
}

fn stand_in_browser(app: &App) -> String {
    let end = Instant::now() + TIMEOUT;
    loop {
        let url = app.open_url();
        if let Some(url) = url.as_str() {
            return url.to_owned();
        }
        assert_eq!(url, Value::Null);
        assert!(Instant::now() < end, "the app opened no browser URL");
        std::thread::yield_now();
    }
}

#[test]
#[ignore = "slow: the installed webview command and callback change the visible Settings account"]
// APP-F-80 (part): checks the browser URL opened at the issuer, a second attempt refused while one waits, `Signed in with ChatGPT · plus` and `Not signed in` in Settings, and the account file kept in the app home with mode 0600; not the loopback listener, the refusal cause, the browser page or the signed-out text after a restart.
// APP-F-81 (part): checks the sign-out button in Settings (`Not signed in`, tokens gone from the kept file); not that the sessions of the account end, that no mod can use it, or the cause of a sign-in that cannot be renewed.
// APP-F-87 (part): checks that `status`, the driver log and the app's log hold no token, client id or host id after a sign-in and a sign-out; not the judge key, the `claude` path or the commands of a mod page (see s67_no_mod_page_reaches_an_agent_setting_app_f_87).
fn ac1_ac2_ac4_s54_s57_chatgpt_sign_in_and_out_in_settings_app_f_80_app_f_81_app_f_87() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let issuer = issuer::Issuer::start();
    let home = tempfile::tempdir().unwrap();
    let app = settings(home.path(), &[("WATANE_APP_OPENAI_ISSUER", &issuer.url)]);
    let account = home.path().join("app/accounts/openai.json");
    text_is(&app, "#chatgpt-status", "Not signed in");
    click(&app, "#chatgpt-sign-in");
    let url = stand_in_browser(&app);
    assert!(url.starts_with(&format!("{}/", issuer.url)), "{url}");
    app.eval(
        "main",
        "window.__secondSignIn = null; window.__TAURI_INTERNALS__.invoke('chatgpt_sign_in').then(() => window.__secondSignIn = 'success', error => window.__secondSignIn = error.code); null",
    );
    until(&app, "main", "window.__secondSignIn !== null");
    assert_eq!(app.eval("main", "window.__secondSignIn"), "unavailable");
    issuer.follow(&url);
    text_is(&app, "#chatgpt-status", "Signed in with ChatGPT · plus");
    let saved: Value = serde_json::from_slice(&fs::read(&account).unwrap()).unwrap();
    assert_eq!(saved["version"], 2);
    assert_eq!(saved["tokens"]["plan"], "plus");
    let client_id = saved["client_id"].as_str().unwrap().to_owned();
    let host_id = saved["host_id"].as_str().unwrap().to_owned();
    assert!(client_id.starts_with("oaiapp_"));
    assert!(host_id.starts_with("urn:uuid:"));
    assert_eq!(
        fs::metadata(&account).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let status = invoke(&app, "status", json!({}));
    assert_eq!(
        status["chatgpt"],
        json!({"signedIn": true, "plan": "plus", "error": null})
    );
    for (field, token) in [
        ("access_token", "stand-in-access"),
        ("refresh_token", "stand-in-refresh"),
    ] {
        assert_eq!(saved["tokens"][field], token);
        assert!(!status.to_string().contains(token));
    }
    for secret in [&client_id, &host_id] {
        assert!(!status.to_string().contains(secret.as_str()));
    }

    click(&app, "#chatgpt-sign-out");
    text_is(&app, "#chatgpt-status", "Not signed in");
    let kept: Value = serde_json::from_slice(&fs::read(&account).unwrap()).unwrap();
    assert_eq!(kept["tokens"], Value::Null);
    assert_eq!(kept["client_id"], client_id);
    assert_eq!(kept["host_id"], host_id);
    let status = invoke(&app, "status", json!({}));
    assert_eq!(
        status["chatgpt"],
        json!({"signedIn": false, "plan": null, "error": null})
    );
    for secret in [&client_id, &host_id] {
        assert!(!status.to_string().contains(secret.as_str()));
    }
    // AC7: the driver log and the app's own log hold no token and no client or host id.
    let logs = format!("{}\n{}", app.log(), app.stderr());
    for secret in [
        "stand-in-access",
        "stand-in-refresh",
        client_id.as_str(),
        host_id.as_str(),
    ] {
        assert!(!logs.contains(secret), "{secret} in the logs");
    }
    assert!(app.quit().success());
}

#[test]
#[ignore = "slow: the refusal words reach Settings through the installed webview"]
// APP-F-80 (part): checks that a refused sign-in shows its cause in Settings, leaves `Not signed in` and writes no file; not the browser page, that the cause never shows beside the waiting line, the loopback listener or the signed-out text after a restart.
fn ac3_s68_a_refused_sign_in_shows_its_words_and_writes_nothing_app_f_80() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let issuer = issuer::Issuer::with_fault(issuer::TokenFault::MissingScope);
    let home = tempfile::tempdir().unwrap();
    let app = settings(home.path(), &[("WATANE_APP_OPENAI_ISSUER", &issuer.url)]);
    let account = home.path().join("app/accounts/openai.json");
    click(&app, "#chatgpt-sign-in");
    let url = stand_in_browser(&app);
    issuer.follow(&url);
    text_is(
        &app,
        "#chatgpt-error",
        "ChatGPT did not allow watane to use your plan.",
    );
    text_is(&app, "#chatgpt-status", "Not signed in");
    assert!(!account.exists());
    assert!(app.quit().success());
}

fn fake_claude(directory: &Path, version: &str) -> PathBuf {
    let file = directory.join(format!("claude-{version}"));
    fs::write(
        &file,
        format!("#!/bin/sh\n[ \"$#\" = 1 ] && [ \"$1\" = --version ] || exit 1\nprintf '%s\\n' '{version} (Claude Code)'\n"),
    )
    .unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
    file.canonicalize().unwrap()
}

#[test]
#[ignore = "slow: the installed webview command connects the picker and the visible Settings choice"]
// APP-F-85
fn ac3_s61_claude_picker_refuses_old_version_and_keeps_valid_choice_app_f_85() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let home = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let old = fake_claude(bin.path(), "2.1.294");
    let minimum = fake_claude(bin.path(), "2.1.295");
    let app = settings(home.path(), &[]);
    let path = home.path().join("app/claude.json");
    let error = "Claude Code 2.1.294 is too old; watane needs 2.1.295 or later.";
    app.pick(std::slice::from_ref(&old));
    click(&app, "#claude-choose");
    text_is(&app, "#claude-error", error);
    assert!(!path.exists());
    assert!(invoke(&app, "status", json!({}))["claude"].is_null());

    app.pick(std::slice::from_ref(&minimum));
    click(&app, "#claude-choose");
    text_is(&app, "#claude-path", minimum.to_str().unwrap());
    text_is(&app, "#claude-status", "Claude Code 2.1.295");
    text_is(&app, "#claude-error", "");
    let stored: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(stored, json!({"version": 1, "path": minimum}));

    app.pick(std::slice::from_ref(&old));
    click(&app, "#claude-choose");
    text_is(&app, "#claude-error", error);
    text_is(&app, "#claude-path", minimum.to_str().unwrap());
    assert_eq!(
        invoke(&app, "status", json!({}))["claude"],
        json!({"path": minimum, "version": "2.1.295"})
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap(),
        stored
    );
    assert!(app.quit().success());

    let app = settings(home.path(), &[]);
    text_is(&app, "#claude-path", minimum.to_str().unwrap());
    text_is(&app, "#claude-status", "Claude Code 2.1.295");
    click(&app, "#claude-clear");
    text_is(&app, "#claude-status", "No program chosen");
    assert!(!path.exists());
    assert!(app.quit().success());
}

const INIT: &str = r#"{"type":"system","subtype":"init","tools":[],"mcp_servers":[],"agents":[],"permissionMode":"default","plugins":[{"name":"watane-run"}]}"#;
const GRANT_CLAUDE: &str = "Can start Claude Code with your Claude account, to read and change files in folders you choose. Not checked by watane.";
const GRANT_SHELL: &str = "Can start Claude Code with your stored Claude login and let it run programs in the workspace folders, inside Claude's sandbox. Shell reads stay in those folders, needed system files and Claude's own folders in ~/.claude. Programs and WebFetch reach only domains you allow, and WebFetch also asks claude.ai whether a domain is safe; those domains may lead to local network addresses. WebSearch runs on Anthropic's servers. Not checked by watane.";

/// A running app with host's fake `claude` chosen and host's `claude` (with a page added) and
/// `claude-front` fixtures installed, the page of `claude` open.
struct Claude {
    app: App,
    home: tempfile::TempDir,
    _work: tempfile::TempDir,
}
fn claude_app() -> Claude {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let (fake, claude) = (work.path().join("bin"), work.path().join("mods/claude"));
    fs::create_dir(&fake).unwrap();
    let program = fake.join("claude");
    let script = host_fixture("../fake-claude/claude");
    fs::copy(script, &program).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(fake.join("init"), format!("{INIT}\n")).unwrap();
    copy_dir(&host_fixture("claude"), &claude);
    fs::create_dir(claude.join("ui")).unwrap();
    let page = r#"<!doctype html><title>Claude</title><script src="/watane.js"></script>"#;
    fs::write(claude.join("ui/index.html"), page).unwrap();
    let app = App::start(home.path(), &[]);
    assert!(app.wait("main", TIMEOUT));
    until(&app, "main", "document.body.dataset.ready === 'true'");
    app.pick(&[program.canonicalize().unwrap()]);
    invoke(&app, "claude_binary_pick", json!({}));
    begin_install(&app, &[claude, host_fixture("claude-front")]);
    // The consent view reads both grants to start Claude Code in words (S60).
    let words = app.eval("consent", "document.body.textContent");
    for grant in [GRANT_CLAUDE, GRANT_SHELL] {
        assert!(words.as_str().unwrap().contains(grant), "{words}");
    }
    // The plan of the consumer of a Claude Code provider says so (S60).
    assert_eq!(
        app.eval(
            "consent",
            "[...document.querySelectorAll('section p')].map(e => e.textContent).filter(t => t.startsWith('Uses Claude Code'))"
        ),
        json!(["Uses Claude Code through claude (local)."])
    );
    approve(&app);
    installed(&app, "claude");
    installed(&app, "claude-front");
    open(&app, "claude");
    Claude {
        app,
        home,
        _work: work,
    }
}
impl Claude {
    fn page(&self, function: &str, args: Value) -> Value {
        self.app.eval(
            "mod-claude",
            &format!("window.__r = null; watane.call({}, {args}).then(v => window.__r = {{ok: v}}, e => window.__r = {{error: String(e.message || e)}}); null", json!(function)),
        );
        until(&self.app, "mod-claude", "window.__r !== null");
        let result = self.app.eval("mod-claude", "window.__r");
        assert!(result.get("error").is_none(), "{function}: {result}");
        result["ok"].clone()
    }
    fn start(&self, folder: &str) -> String {
        self.app.eval("mod-claude", r#"
            if (!window.__claudeStreams) {
                window.__claudeStreams = {};
                watane.on(message => {
                    if (message.type !== 'stream' && message.type !== 'stream-end') return;
                    const stream = window.__claudeStreams[message.stream] ||= {items: [], end: null};
                    if (message.type === 'stream-end') return;
                    const line = new TextDecoder().decode(Uint8Array.from(message.value));
                    if (line.startsWith('end:')) stream.end = line.slice(4);
                    else stream.items.push(line);
                });
            }
            null
        "#);
        let launch = json!({"version": 1, "workspace": folder, "profile": "coder"}).to_string();
        let s = self.page("api.start", json!({"launch": launch}));
        let id = s["stream"].as_str().expect("no stream id");
        assert_eq!(id.len(), 32, "no stream id: {s}");
        id.to_owned()
    }
    fn items(&self, s: &str) -> Vec<String> {
        serde_json::from_value(self.app.eval(
            "mod-claude",
            &format!("window.__claudeStreams[{}]?.items || []", json!(s)),
        ))
        .unwrap()
    }
    fn ended(&self) -> Vec<String> {
        serde_json::from_value(self.app.eval(
            "mod-claude",
            "Object.entries(window.__claudeStreams || {}).filter(([, v]) => v.end).map(([id, v]) => id + ' ' + v.end)",
        ))
        .unwrap()
    }
    fn until_items(&self, s: &str, what: &str, test: impl Fn(&[String]) -> bool) {
        let end = Instant::now() + TIMEOUT;
        while !test(&self.items(s)) {
            assert!(Instant::now() < end, "{what}: {:?}", self.items(s));
            std::thread::yield_now();
        }
    }
    fn until_ended(&self, line: &str) {
        let end = Instant::now() + TIMEOUT;
        while !self.ended().iter().any(|e| e == line) {
            assert!(Instant::now() < end, "{line}: {:?}", self.ended());
            std::thread::yield_now();
        }
    }
    /// The consent view shows `question` (the call that began it has returned).
    fn view(&self, title: &str, question: &str) {
        assert!(
            self.app.wait("consent", TIMEOUT),
            "no consent view; {}",
            self.app.stderr()
        );
        until(
            &self.app,
            "consent",
            "document.body.dataset.ready === 'true'",
        );
        assert_eq!(
            self.app
                .eval("consent", "document.querySelector('h1').textContent"),
            title
        );
        assert_eq!(
            self.app.eval(
                "consent",
                "[...document.querySelector('main').children].map(e => e.textContent)"
            ),
            json!([question])
        );
        assert_eq!(
            self.app
                .eval("consent", "document.querySelector('#stop').hidden"),
            true
        );
    }
    fn consents(&self) -> Value {
        // The catalog sits beside the active generation's mods (S404).
        let catalog = active_mods(self.home.path())
            .parent()
            .unwrap()
            .join("installed.json");
        let text = fs::read_to_string(catalog).unwrap();
        let all: Value = serde_json::from_str(&text).unwrap();
        let m = all["mods"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["local"] == "claude")
            .unwrap();
        m.get("consents").cloned().unwrap_or_else(|| json!([]))
    }
}
fn new_folder() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap().display().to_string();
    (dir, path)
}
fn pending(folder: &str) -> String {
    format!("consent-pending:workspace:local/claude:{folder}")
}
fn question(folder: &str) -> String {
    format!("Let claude (local) have agents work in {folder} (coder, through claude (local))?")
}

#[test]
#[ignore = "slow: the real app, host and fake claude: the consent view, a returned call, deny and approve"]
// APP-F-82 (part): checks the workspace question with a profile, the call returning before the view is answered, a denial keeping nothing and the next ask showing the view again; not the no-profile wording or the ChatGPT-plan and toolset questions (those are asserted by s58_consent_words_of_every_agent_question_app_f_82).
fn s58_consent_for_agents_in_a_new_folder_deny_keeps_nothing_approve_starts_app_f_82() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let c = claude_app();
    let (_dir, folder) = new_folder();
    let first = c.start(&folder);
    c.view("Agents in a folder", &question(&folder));
    // The call has returned: its stream holds `consent-pending` while the view waits.
    c.until_items(&first, "consent-pending", |i| i == [pending(&folder)]);
    deny(&c.app);
    c.until_ended(&format!(
        "{first} consent-refused(workspace:local/claude:{folder})"
    ));
    assert_eq!(c.consents(), json!([]));
    // The next ask shows the view again; approving lets the stream start.
    let second = c.start(&folder);
    c.view("Agents in a folder", &question(&folder));
    c.until_items(&second, "consent-pending", |i| i == [pending(&folder)]);
    approve(&c.app);
    c.until_items(&second, "initialized", |i| {
        i.iter().any(|l| l.contains("\"initialized\""))
    });
    assert_eq!(
        c.consents(),
        json!([{"kind": "workspace", "via": "local/claude", "folder": folder}])
    );
    assert!(c.app.quit().success());
}

#[test]
#[ignore = "slow: the real app, host and fake claude: the details, the switch and the next ask"]
// APP-F-83 (part): checks the workspace consent listed in the details in the words of its question, its switch withdrawing it (the file agrees, the stream ends `gone`, the next ask shows the view); not the ChatGPT-plan and toolset consents.
// APP-F-84
fn s60_consent_in_the_details_and_its_withdrawal_app_f_83_app_f_84() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let c = claude_app();
    let (_dir, folder) = new_folder();
    let s = c.start(&folder);
    c.view("Agents in a folder", &question(&folder));
    approve(&c.app);
    c.until_items(&s, "initialized", |i| {
        i.iter().any(|l| l.contains("\"initialized\""))
    });
    let row = |key: &str| {
        format!(
            "section[data-local=claude] .grant-row[data-key={}]",
            json!(key)
        )
    };
    let text = |selector: &str| {
        format!(
            "(document.querySelector({}) || {{textContent: null}}).textContent",
            json!(selector)
        )
    };
    let line = format!("Let claude have agents work in {folder} (through claude (local))?");
    let consent_row = "section[data-local=claude] .consent-row .grant-text";
    until(
        &c.app,
        "main",
        &format!("{} === {}", text(consent_row), json!(line)),
    );
    assert_eq!(
        c.app.eval(
            "main",
            "document.querySelector('section[data-local=claude] .agents .label').textContent"
        ),
        "Agents"
    );
    for (key, words) in [
        ("claude-code", GRANT_CLAUDE),
        ("claude-code-shell", GRANT_SHELL),
    ] {
        assert_eq!(
            c.app
                .eval("main", &text(&format!("{} .grant-text", row(key)))),
            words
        );
    }
    // A key that does not parse is `bad_input` and takes nothing back.
    c.app.eval("main", "window.__result = null; window.__TAURI_INTERNALS__.invoke('consent_withdraw', {local: 'claude', key: 'nonsense'}).then(v => window.__result = {ok: v}, error => window.__result = {error}); null");
    until(&c.app, "main", "window.__result !== null");
    assert_eq!(
        c.app.eval("main", "window.__result.error.code"),
        "bad_input"
    );
    assert_eq!(c.consents().as_array().unwrap().len(), 1);
    // The switch withdraws: the line goes, the file agrees, the stream ends `gone`.
    c.app.eval(
        "main",
        "document.querySelector('section[data-local=claude] .consent-row .sw').click(); null",
    );
    until(
        &c.app,
        "main",
        "!document.querySelector('section[data-local=claude] .consent-row')",
    );
    assert_eq!(c.consents(), json!([]));
    c.until_ended(&format!("{s} gone"));
    // The next start asks again.
    c.start(&folder);
    c.view("Agents in a folder", &question(&folder));
    deny(&c.app);
    assert!(c.app.quit().success());
}

#[test]
#[ignore = "slow: real manager window with installed provider fixtures and an app restart"]
// APP-F-86
// APP-F-87 (part): checks that the kept key is absent from the mods view and from the driver log; not the sign-in, the `claude` path or the commands of a mod page (see s67_no_mod_page_reaches_an_agent_setting_app_f_87).
fn ac1_ac2_ac3_ac4_s63_s64_s66_judge_key_in_provider_details_app_f_86_app_f_87() {
    let _gui = GUI.lock().unwrap_or_else(|error| error.into_inner());
    let home = tempfile::tempdir().unwrap();
    let app = App::start(home.path(), &[]);
    assert!(app.wait("main", TIMEOUT));
    until(&app, "main", "document.body.dataset.ready === 'true'");
    begin_install(&app, &[fixture("judge-provider"), host_fixture("claude")]);
    approve(&app);
    installed(&app, "claude");
    installed(&app, "judge-provider");
    let query = "s => document.querySelector('section[data-local=judge-provider] .judge ' + s)";
    click(&app, "[data-tile=judge-provider]");
    let evaluate = |script: &str| app.eval("main", &format!("(q => {script})({query})"));
    assert_eq!(evaluate("q('.label').textContent"), "Judge key");
    assert_eq!(evaluate("q('.judge-origin').value"), "");
    assert_eq!(evaluate("q('.judge-key').type"), "password");
    assert_eq!(evaluate("q('.judge-key').autocomplete"), "off");
    assert_eq!(
        app.eval(
            "main",
            "!!document.querySelector('section[data-local=claude] .judge')"
        ),
        false
    );
    let enter = |field: &str, value: &str| {
        app.eval("main", &format!(
            "(q => {{const i = q({}); i.value = {}; i.dispatchEvent(new Event('input')); return null}})({query})",
            json!(field), json!(value)
        ));
    };
    let refuse_save = |local: &str, origin: &str| {
        let args = json!({"local":local,"key":"test-key-only","origin":origin});
        app.eval("main", &format!("window.__badJudge = null; window.__TAURI_INTERNALS__.invoke('judge_set', {args}).then(() => window.__badJudge = 'success', error => window.__badJudge = error); null"));
        until(&app, "main", "window.__badJudge !== null");
        app.eval("main", "window.__badJudge")
    };
    assert_eq!(
        refuse_save("judge-provider", "https://judge.test/v1")["code"],
        "bad_request"
    );
    let refusal = refuse_save("judge-provider", "https://unlisted.test");
    assert_eq!(refusal["code"], "bad_input");
    assert_eq!(
        refusal["message"],
        "This mod cannot reach https://unlisted.test. Choose one of the addresses this mod can reach (judge.test). The port must match too."
    );
    assert_eq!(
        refuse_save("claude", "https://judge.test")["code"],
        "bad_input"
    );
    let http = json!({"local":"judge-provider","key":"http judge.test"});
    invoke(&app, "grant_withdraw", http.clone());
    assert_eq!(
        refuse_save("judge-provider", "https://judge.test")["code"],
        "bad_input"
    );
    assert!(
        !home
            .path()
            .join("app/accounts/judge/local__judge-provider.json")
            .exists()
    );
    invoke(&app, "grant_give", http);
    until(&app, "main", &format!("!!({query})('.judge-save')"));
    assert_eq!(evaluate("q('.judge-save').disabled"), true);
    assert_eq!(
        evaluate("q('.judge-save-hint').textContent"),
        "Enter a judge origin."
    );
    enter(".judge-origin", "https://judge.test");
    until(
        &app,
        "main",
        &format!("({query})('.judge-save-hint').textContent === 'Enter a judge key.'"),
    );
    assert_eq!(evaluate("q('.judge-save').disabled"), true);
    enter(".judge-key", "test-key-only");
    enter(".judge-origin", "https://judge.test/v1");
    until(
        &app,
        "main",
        &format!(
            "({query})('.judge-feedback').textContent.includes('any path, query or fragment')"
        ),
    );
    assert_eq!(evaluate("q('.judge-save').disabled"), true);
    enter(".judge-origin", "https://judge.test:8443");
    until(
        &app,
        "main",
        &format!(
            "({query})('.judge-feedback').textContent === 'This mod cannot reach https://judge.test:8443. Choose one of the addresses this mod can reach (judge.test). The port must match too.'"
        ),
    );
    assert_eq!(evaluate("q('.judge-save').disabled"), true);
    enter(".judge-key", "");
    enter(".judge-origin", "https://Judge.Test:443/");
    until(
        &app,
        "main",
        &format!(
            "({query})('.judge-feedback').textContent === 'The key will go only to https://judge.test.'"
        ),
    );
    assert_eq!(evaluate("q('.judge-save').disabled"), true);
    assert_eq!(
        evaluate("q('.judge-save-hint').textContent"),
        "Enter a judge key."
    );
    enter(".judge-key", "test-key-only");
    assert_eq!(evaluate("q('.judge-save').disabled"), false);
    click(&app, "section[data-local=judge-provider] .judge-save");
    until(&app, "main", &format!("!!({query})('.judge-replace')"));
    let directory = home.path().join("app/accounts/judge");
    let path = directory.join("local__judge-provider.json");
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap(),
        json!({"version":1,"key":"test-key-only","origin":"https://judge.test"})
    );
    let view = invoke(&app, "mods_list", json!({}));
    assert!(!view.to_string().contains("test-key-only"));
    let log = app.log();
    assert!(!log.to_string().contains("test-key-only"));
    assert!(log["commands"].as_array().unwrap().contains(&json!({
        "label":"main","cmd":"judge_set","args":{"key":"<redacted>"}
    })));
    assert!(app.quit().success());

    let stray = directory.join("local__absent.json");
    fs::copy(&path, &stray).unwrap();
    let app = App::start(home.path(), &[]);
    assert!(app.wait("main", TIMEOUT));
    until(&app, "main", &format!("!!({query})('.judge-replace')"));
    assert!(path.exists());
    assert!(!stray.exists());
    click(&app, "[data-tile=judge-provider]");
    click(
        &app,
        "section[data-local=judge-provider] [data-key=claude-code] .sw",
    );
    until(
        &app,
        "main",
        "document.querySelector('section[data-local=judge-provider] [data-key=claude-code] .sw').getAttribute('aria-checked') === 'false'",
    );
    assert_eq!(
        app.eval("main", &format!("({query})('.judge-kept')?.textContent")),
        "A key is kept for https://judge.test."
    );
    assert_eq!(
        app.eval("main", &format!("!!({query})('.judge-editor')")),
        false
    );
    assert_eq!(
        app.eval("main", &format!("!!({query})('.judge-replace')")),
        false
    );
    assert_eq!(
        invoke(&app, "mods_list", json!({}))
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["local"] == "judge-provider")
            .unwrap()["judge"],
        json!({"kept":true,"origin":"https://judge.test","hosts":[],"declared":false})
    );
    let missing = |permission: &str| {
        until(
            &app,
            "main",
            &format!(
                "({query})('.hint')?.textContent === {}",
                json!(format!("To replace the key, this mod needs {permission}."))
            ),
        );
    };
    missing("a judge mark (judge = true in its mod.toml) or permission to use Claude Code");
    click(
        &app,
        r#"section[data-local=judge-provider] [data-key="http judge.test"] .sw"#,
    );
    missing(
        "a judge mark (judge = true in its mod.toml) or permission to use Claude Code and permission to connect to a judge",
    );
    click(
        &app,
        "section[data-local=judge-provider] [data-key=claude-code] .sw",
    );
    missing("permission to connect to a judge");
    click(&app, "section[data-local=judge-provider] .judge-remove");
    until(
        &app,
        "main",
        "!document.querySelector('section[data-local=judge-provider] .judge')",
    );
    assert!(!path.exists());
    invoke(
        &app,
        "grant_give",
        json!({"local":"judge-provider","key":"http judge.test"}),
    );
    invoke(
        &app,
        "judge_set",
        json!({"local":"judge-provider","key":"fresh","origin":"https://judge.test"}),
    );
    assert!(path.exists());
    invoke(
        &app,
        "mod_remove",
        json!({"local":"judge-provider","deleteData":false}),
    );
    assert!(!path.exists());
    assert!(app.quit().success());
}

#[test]
#[ignore = "slow: real manager window with a declared-judge fixture and one without the mark"]
// APP-F-86 (part): checks the Judge key section of a declared judge mod, a kept key staying visible with `Http` withdrawn and the mod views never holding the key; not the page of a Claude Code provider or the removal of the provider.
fn ac5_s63b_judge_key_for_a_declared_judge_app_f_86() {
    let _gui = GUI.lock().unwrap_or_else(|error| error.into_inner());
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let plain = work.path().join("plain");
    copy_dir(&fixture("judge-mod"), &plain);
    fs::write(
        plain.join("mod.toml"),
        "name = \"Plain mod\"\nsummary = \"S241 fixture without the mark.\"\n\n[http]\nhosts = [\"judge.test\"]\n",
    )
    .unwrap();
    let app = App::start(home.path(), &[]);
    assert!(app.wait("main", TIMEOUT));
    until(&app, "main", "document.body.dataset.ready === 'true'");
    begin_install(&app, &[fixture("judge-mod")]);
    approve(&app);
    installed(&app, "https");
    let package_id = watane_host::watane_pkg::pack(&fixture("judge-mod"), false)
        .unwrap()
        .id()
        .to_string();
    let section = |local: &str| format!("section[data-local={local}] .judge");
    let present = |local: &str| {
        app.eval(
            "main",
            &format!("!!document.querySelector({})", json!(section(local))),
        )
    };
    let text = |local: &str, selector: &str| {
        app.eval(
            "main",
            &format!(
                "document.querySelector({})?.textContent",
                json!(format!("{} {selector}", section(local)))
            ),
        )
    };
    click(&app, "[data-tile=https]");
    assert_eq!(text("https", ".label"), "Judge key");
    assert_eq!(text("https", ".hint"), "This mod can reach: judge.test.");
    assert_eq!(
        app.eval(
            "main",
            &format!(
                "document.querySelector({} + ' .judge-origin').value + document.querySelector({} + ' .judge-key').value",
                json!(section("https")),
                json!(section("https"))
            )
        ),
        ""
    );
    invoke(
        &app,
        "judge_set",
        json!({"local":"https","key":"declared-key","origin":"https://judge.test"}),
    );
    // The whole ModView of a declared, non-Claude judge mod with a kept key (S241-3 AC4),
    // as the manager receives it: no field holds the key.
    let mods = invoke(&app, "mods_list", json!({}));
    let row = mods
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["local"] == "https")
        .unwrap();
    assert_eq!(
        *row,
        json!({
            "main": false, "proposesMain": false, "links": [],
            "summary": "S241 fixture: a mod that declares a judge and has no Claude Code import.",
            "local": "https", "name": "Judge mod", "slug": "https", "version": "0.1.0",
            "release": null, "publisher": null, "enabled": true, "page": null,
            "package": package_id,
            "derivedFrom": null, "derivedFromLabel": null, "error": null,
            "grants": [
                {"granted": true, "key": "storage", "kind": "storage", "new": false,
                 "short": "Keep its own data on this device",
                 "text": "Keep its own data on this device"},
                {"granted": true, "key": "http judge.test", "kind": "http", "new": false,
                 "short": "Send data to judge.test and receive from it; requests can carry your data there", "text": "Send data to judge.test and receive from it; requests can carry your data there"}
            ],
            "consents": [],
            "judge": {"kept": true, "origin": "https://judge.test", "hosts": ["judge.test"],
                      "declared": true},
            "notice": null, "offer": null, "offerGrants": []
        })
    );
    assert!(!mods.to_string().contains("declared-key"));
    click(&app, "[data-tile=https]");
    click(
        &app,
        r#"section[data-local=https] [data-key="http judge.test"] .sw"#,
    );
    until(
        &app,
        "main",
        "document.querySelector('section[data-local=https] [data-key=\"http judge.test\"] .sw').getAttribute('aria-checked') === 'false'",
    );
    until(
        &app,
        "main",
        "document.querySelector('section[data-local=https] .judge .hint')?.textContent === 'To replace the key, this mod needs permission to connect to a judge.'",
    );
    assert_eq!(
        text("https", ".judge-kept"),
        "A key is kept for https://judge.test."
    );
    assert_eq!(
        app.eval(
            "main",
            &format!(
                "!!document.querySelector({})",
                json!(format!("{} .judge-remove", section("https")))
            )
        ),
        true
    );
    assert_eq!(
        app.eval(
            "main",
            "document.querySelector('section[data-local=https] .judge').textContent.includes('permission to use Claude Code')"
        ),
        false
    );
    click(&app, "section[data-local=https] .judge-remove");
    until(
        &app,
        "main",
        "!document.querySelector('section[data-local=https] .judge')",
    );
    // The same fixture without the mark, with `Http` and no key: no section. Its local name
    // comes from its component, so it replaces the first install.
    invoke(
        &app,
        "mod_remove",
        json!({"local":"https","deleteData":false}),
    );
    begin_install(&app, &[plain]);
    approve(&app);
    until(
        &app,
        "main",
        "document.querySelector('section[data-local=https]')?.textContent.includes('Plain mod')",
    );
    installed(&app, "https");
    click(&app, "[data-tile=https]");
    assert_eq!(present("https"), false);
    // `judge_set` reads the mark from the installed mod.toml, as the view does: no mark, no key.
    app.eval("main", "window.__result = null; window.__TAURI_INTERNALS__.invoke('judge_set', {local:'https',key:'k',origin:'https://judge.test'}).then(value => window.__result = {ok:value}, error => window.__result = {error}); null");
    until(&app, "main", "window.__result !== null");
    assert!(app.eval("main", "window.__result").get("error").is_some());
    assert!(
        !home
            .path()
            .join("app/accounts/judge/local__https.json")
            .exists()
    );
    assert!(app.quit().success());
}

#[test]
#[ignore = "slow: the installed webview command reaches Core::judge_set"]
fn ac3_s247_judge_set_saves_for_a_declared_mod_and_refuses_without_http() {
    // S247-2 AC3 through the `judge_set` command (Core::judge_set), not the helper.
    let _gui = GUI.lock().unwrap_or_else(|error| error.into_inner());
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("app/accounts/judge/local__https.json");
    let app = App::start(home.path(), &[]);
    assert!(app.wait("main", TIMEOUT));
    until(&app, "main", "document.body.dataset.ready === 'true'");
    begin_install(&app, &[fixture("judge-mod")]);
    approve(&app);
    installed(&app, "https");
    let set = || {
        let args = json!({"local":"https","key":"declared-key","origin":"https://judge.test"});
        app.eval("main", &format!("window.__judge = null; window.__TAURI_INTERNALS__.invoke('judge_set', {args}).then(value => window.__judge = {{ok:value}}, error => window.__judge = {{error}}); null"));
        until(&app, "main", "window.__judge !== null");
        app.eval("main", "window.__judge")
    };
    // Eligible: `judge = true`, Http granted, no Claude Code grant.
    assert_eq!(set(), json!({"ok": null}));
    assert!(file.exists());
    invoke(&app, "judge_remove", json!({"local":"https"}));
    assert!(!file.exists());
    invoke(
        &app,
        "grant_withdraw",
        json!({"local":"https","key":"http judge.test"}),
    );
    assert_eq!(
        set(),
        json!({"error": {"code": "bad_input",
            "message": "This mod cannot use a judge key: it needs permission to connect to a judge."}})
    );
    assert!(!file.exists());
    assert!(app.quit().success());
}

#[test]
#[ignore = "slow: the installed webview command answers the sign-in"]
// APP-F-80 (part): checks the answer of the sign-in command, the plan or null; not the Settings text, the browser, the loopback listener or any refusal.
fn ac5_s247_chatgpt_sign_in_command_answers_the_plan_or_null_app_f_80() {
    // S247-2 AC5 through the `chatgpt_sign_in` command's own response.
    for (fault, expected) in [
        (issuer::TokenFault::None, json!({"plan": "plus"})),
        (issuer::TokenFault::NoPlan, json!({"plan": null})),
    ] {
        let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
        let issuer = issuer::Issuer::with_fault(fault);
        let home = tempfile::tempdir().unwrap();
        let app = settings(home.path(), &[("WATANE_APP_OPENAI_ISSUER", &issuer.url)]);
        app.eval(
            "main",
            "window.__signIn = null; window.__TAURI_INTERNALS__.invoke('chatgpt_sign_in').then(value => window.__signIn = {ok:value}, error => window.__signIn = {error}); null",
        );
        let url = stand_in_browser(&app);
        issuer.follow(&url);
        until(&app, "main", "window.__signIn !== null");
        assert_eq!(app.eval("main", "window.__signIn"), json!({"ok": expected}));
        assert!(app.quit().success());
    }
}

#[test]
#[ignore = "slow: only the real consent window shows the agent words as literal text"]
// APP-F-82 (part): checks the words of the four questions as text in the consent view (a workspace with and without a profile, the ChatGPT plan, a toolset), naming the mod that began the call and no stop button; not the call returning before the view is answered or a denial asking again (see s58_consent_for_agents_in_a_new_folder_deny_keeps_nothing_approve_starts_app_f_82).
fn s58_consent_words_of_every_agent_question_app_f_82() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let home = tempfile::tempdir().unwrap();
    let app = App::start(home.path(), &[]);
    let origin = json!({"local":"desk","name":"Desk","publisher":null});
    let functions = ["a_b", "c_d"];
    let cases = [
        (
            json!({"kind":"workspace","folder":"/w","profile":"coder","provider":"claude (local)"}),
            "Let Desk (local) have agents work in /w (coder, through claude (local))?".to_owned(),
        ),
        (
            json!({"kind":"workspace","folder":"/w","profile":null,"provider":"claude (local)"}),
            "Let Desk (local) have agents work in /w (through claude (local))?".to_owned(),
        ),
        (
            json!({"kind":"account"}),
            "Let Desk (local) use your ChatGPT plan?".to_owned(),
        ),
        (
            json!({"kind":"toolset","name":"t","functions":functions}),
            "Let Desk (local)'s agents call: a_b, c_d?".to_owned(),
        ),
    ];
    for (what, question) in cases {
        let ask = app.ask(json!({"kind":"agent","what":what,"origin":origin}));
        assert!(app.wait("consent", TIMEOUT));
        until(&app, "consent", "document.body.dataset.ready === 'true'");
        assert_eq!(
            app.eval(
                "consent",
                "[...document.querySelector('main').children].map(e => e.textContent)"
            ),
            json!([question])
        );
        assert_eq!(
            app.eval("consent", "document.querySelector('#stop').hidden"),
            true
        );
        app.close("consent");
        assert_eq!(ask.wait(TIMEOUT), Some(json!({"answer":"deny"})));
    }
    assert!(app.quit().success());
}

#[test]
#[ignore = "slow: the real consent window renders an untrusted skill summary"]
// APP-F-94: skill store and remove words and plain-text summary in the consent view.
fn s580_skill_consent_words_and_plain_summary() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let home = tempfile::tempdir().unwrap();
    let app = App::background(home.path(), &[]);
    let origin = json!({"local":"agent","name":"Agents","publisher":null});
    for (what, children) in [
        (
            json!({"kind":"skill_change","name":"research","summary":"<script>window.pwned=1</script>"}),
            json!([
                "Save Agents (local)'s skill \"research\"?",
                "Summary supplied by the agent:",
                "<script>window.pwned=1</script>"
            ]),
        ),
        (
            json!({"kind":"skill_change","name":"research","summary":"x".repeat(4096)}),
            json!([
                "Save Agents (local)'s skill \"research\"?",
                "Summary supplied by the agent:",
                "x".repeat(4096)
            ]),
        ),
        (
            json!({"kind":"skill_change","name":"research","summary":"line\n".repeat(800)}),
            json!([
                "Save Agents (local)'s skill \"research\"?",
                "Summary supplied by the agent:",
                "line\n".repeat(800)
            ]),
        ),
        (
            json!({"kind":"skill_change","name":"research","summary":null}),
            json!(["Delete Agents (local)'s skill \"research\"?"]),
        ),
    ] {
        let ask = app.ask(json!({"kind":"agent","what":what,"origin":origin}));
        assert!(app.wait("consent", TIMEOUT));
        until(&app, "consent", "document.body.dataset.ready === 'true'");
        assert_eq!(
            app.eval(
                "consent",
                "[...document.querySelector('main').children].map(e => e.textContent)"
            ),
            children
        );
        if what["summary"].as_str().is_some_and(|s| s.len() > 100) {
            until(
                &app,
                "consent",
                "document.documentElement.clientWidth > 0 && document.querySelector('main pre').clientWidth > 0",
            );
            assert_eq!(
                app.eval(
                    "consent",
                    "document.documentElement.scrollWidth <= document.documentElement.clientWidth"
                ),
                true
            );
            assert_eq!(
                app.eval(
                    "consent",
                    "(() => { const p = document.querySelector('main pre'); return p.scrollWidth <= p.clientWidth; })()"
                ),
                true
            );
            assert_eq!(
                app.eval(
                    "consent",
                    "getComputedStyle(document.querySelector('main pre')).unicodeBidi"
                ),
                "isolate"
            );
            assert_eq!(
                app.eval("consent", "document.querySelector('main pre').dir"),
                "ltr"
            );
            assert_eq!(app.eval("consent", "document.querySelector('main pre').scrollHeight > document.querySelector('main pre').clientHeight"), true);
            assert_eq!(app.eval("consent", "document.querySelector('#approve').getBoundingClientRect().bottom <= innerHeight && document.querySelector('#deny').getBoundingClientRect().bottom <= innerHeight"), true);
        }
        assert_eq!(app.eval("consent", "window.pwned || 0"), 0);
        assert_eq!(
            app.eval("consent", "document.querySelector('#stop').hidden"),
            true
        );
        app.close("consent");
        assert_eq!(ask.wait(TIMEOUT), Some(json!({"answer":"deny"})));
    }
    assert!(app.quit().success());
}

#[test]
#[ignore = "slow: the real app, host and fake claude with a mod page that calls the commands"]
// APP-F-87 (part): checks that a mod page's call of each sign-in, sign-out, `claude` path, judge key, consent and status command is refused and that no command is logged under the mod window; not the mod views and logs holding no secret (see ac1_ac2_ac4_s54_s57_chatgpt_sign_in_and_out_in_settings_app_f_80_app_f_81_app_f_87 and ac1_ac2_ac3_ac4_s63_s64_s66_judge_key_in_provider_details_app_f_86_app_f_87).
fn s67_no_mod_page_reaches_an_agent_setting_app_f_87() {
    let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let c = claude_app();
    // The page can call the invoke bridge, so each refusal below is the app's.
    assert_eq!(
        c.app
            .eval("mod-claude", "typeof window.__TAURI_INTERNALS__?.invoke"),
        "function"
    );
    for command in [
        "status",
        "chatgpt_sign_in",
        "chatgpt_sign_out",
        "claude_binary_pick",
        "claude_binary_clear",
        "judge_origin",
        "judge_set",
        "judge_remove",
        "consent_withdraw",
    ] {
        c.app.eval(
            "mod-claude",
            &format!("window.__r = null; Promise.resolve().then(() => window.__TAURI_INTERNALS__.invoke({}, {{local:'claude', key:'k', origin:'https://judge.test'}})).then(() => window.__r = 'allowed', e => window.__r = 'refused'); null", json!(command)),
        );
        until(&c.app, "mod-claude", "window.__r !== null");
        assert_eq!(
            c.app.eval("mod-claude", "window.__r"),
            "refused",
            "{command}"
        );
    }
    assert!(
        c.app.log()["commands"]
            .as_array()
            .unwrap()
            .iter()
            .all(|command| command["label"] != "mod-claude")
    );
    assert!(c.app.quit().success());
}
