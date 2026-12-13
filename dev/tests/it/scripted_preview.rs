//! A maker's scripted OpenAI and judge responses through the serve command (TECHNICAL 18.4).
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

struct Preview(tempfile::TempDir);

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let destination = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &destination);
        } else {
            fs::copy(entry.path(), destination).unwrap();
        }
    }
}

impl Preview {
    fn new() -> Self {
        Self::with_fixture("https")
    }

    fn with_fixture(fixture_name: &str) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../host/tests/fixtures/mods")
            .join(fixture_name);
        copy_tree(&fixture, &temp.path().join("https"));
        let tests = temp.path().join("https/tests");
        fs::create_dir_all(&tests).unwrap();
        if fixture_name == "https" {
            fs::write(
                tests.join("initial-state.json"),
                br#"{"steps":[{"call":"api.ended","returns":[]}]}"#,
            )
            .unwrap();
        } else if fixture_name == "accounts-v2" {
            fs::write(
                tests.join("bad-url.json"),
                br#"{"steps":[{"call":"api.send","args":{"account":"openai","url":"bad","method":"POST","body":""},"returns":"bad-url"}]}"#,
            )
            .unwrap();
        }
        Self(temp)
    }

    fn mod_dir(&self) -> std::path::PathBuf {
        self.0.path().join("https")
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_watane-dev"));
        command
            .current_dir(self.0.path())
            .env("WATANE_DEV_CACHE", self.0.path().join("cache"))
            .env(
                "WATANE_SCRIPTED_RESPONSES",
                env!("CARGO_BIN_EXE_scripted-responses"),
            )
            .args(["serve", "--json", "--dir", "https"])
            .args(args);
        command
    }

    fn serve(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    fn host_stub(&self, body: &str) -> std::path::PathBuf {
        let path = self.0.path().join("watane-stub");
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    fn started(&self, args: &[&str], reused: bool, fake: &Path) -> Value {
        self.started_envelope(args, reused, fake)["result"].clone()
    }

    fn started_envelope(&self, args: &[&str], reused: bool, fake: &Path) -> Value {
        let out = self
            .command(args)
            .env("WATANE_SCRIPTED_RESPONSES", fake)
            .output()
            .unwrap();
        let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(
            out.status.success(),
            "preview failed: {}",
            envelope["errors"]
        );
        assert_eq!(envelope["result"]["reused"], reused);
        envelope
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        let _ = self.serve(&["--stop"]);
    }
}

#[test]
#[ignore = "slow: needs development WATANE_BIN; followed-read preview lifecycle"]
fn followed_read_fixture() {
    assert!(std::env::var_os("WATANE_BIN").is_some());
    let preview = Preview::new();
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../host/tests/fixtures/mods/followed-reader-holder");
    for file in [
        "mod.toml",
        "logic.wasm",
        "wit/world.wit",
        "wit/deps/watane-host/host.wit",
    ] {
        fs::copy(source.join(file), preview.mod_dir().join(file)).unwrap();
    }
    fs::write(
        preview.mod_dir().join("tests/initial-state.json"),
        br#"{"fakes":{"watane:host/followed-read":{"get":{"ok":{"status":200,"body":[72,105]}}}},"steps":[{"call":"api.read","args":{"key":"member","path":"hello.txt"},"returns":"200:Hi"}]}"#,
    ).unwrap();
    let fixture = preview.0.path().join("member.json");
    fs::write(&fixture,
        br#"[{"key":"member","base":"https://member.example/base/","explicit_followed":true,"compromised":false,"files":{"hello.txt":"SGk="}}]"#,
    ).unwrap();
    let fake = preview.host_stub("exit 1");
    let started = preview.started(&["--followed-read-fixture", "member.json"], false, &fake);
    assert_eq!(
        preview_call(
            &started,
            "api.read",
            json!({"key":"member","path":"hello.txt"})
        ),
        json!("200:Hi")
    );
    assert_eq!(
        preview_call(
            &started,
            "api.read",
            json!({"key":"member","path":"missing.txt"})
        ),
        json!("404:")
    );
    assert!(
        preview_call(
            &started,
            "api.read",
            json!({"key":"other","path":"hello.txt"})
        )
        .as_str()
        .unwrap()
        .contains("not-eligible")
    );
    assert_eq!(
        preview.started(&["--followed-read-fixture", "member.json"], true, &fake)["api"],
        started["api"]
    );
    fs::write(&fixture,
        br#"[{"key":"member","base":"https://member.example/base/","explicit_followed":true,"compromised":false,"files":{"hello.txt":"Qnll"}}]"#,
    ).unwrap();
    let changed = preview.started(&["--followed-read-fixture", "member.json"], false, &fake);
    assert_eq!(
        preview_call(
            &changed,
            "api.read",
            json!({"key":"member","path":"hello.txt"})
        ),
        json!("200:Bye")
    );
}

#[test]
#[ignore = "slow: needs development WATANE_BIN; environment preview lifecycle"]
fn env_preview_fixture() {
    assert!(std::env::var_os("WATANE_BIN").is_some());
    let preview = Preview::new();
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/env-shelf");
    for file in [
        "mod.toml",
        "logic.wasm",
        "wit/world.wit",
        "wit/deps/watane-host/host.wit",
    ] {
        fs::copy(source.join(file), preview.mod_dir().join(file)).unwrap();
    }
    fs::write(preview.mod_dir().join("tests/initial-state.json"),
        br#"{"fakes":{"watane:host/env":{"get":"fixture","names":["WATANE_VAULT_JEV_KEY"]}},"steps":[{"call":"items.env-get","args":{"name":"WATANE_VAULT_JEV_KEY"},"returns":"fixture"}]}"#).unwrap();
    let fixture = preview.0.path().join("env.json");
    fs::write(&fixture, br#"{"WATANE_VAULT_JEV_KEY":"fixture"}"#).unwrap();
    let fake = preview.host_stub("exit 1");
    let args = ["--env-fixture", "env.json"];
    let started = preview.started(&args, false, &fake);
    assert_eq!(started["env_fixture"], fixture.display().to_string());
    let snapshots: Vec<_> = fs::read_dir(preview.0.path().join("cache/previews"))
        .unwrap()
        .flat_map(|preview_dir| fs::read_dir(preview_dir.unwrap().path()).unwrap())
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("env-snapshot-")
        })
        .collect();
    assert_eq!(snapshots.len(), 1);
    assert_eq!(
        fs::read(&snapshots[0]).unwrap(),
        br#"{"WATANE_VAULT_JEV_KEY":"fixture"}"#
    );
    assert_eq!(
        fs::metadata(&snapshots[0]).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        preview_call(
            &started,
            "items.env-get",
            json!({"name":"WATANE_VAULT_JEV_KEY"})
        ),
        json!("fixture")
    );
    preview.started(&args, true, &fake);
    fs::write(&fixture, br#"{"WATANE_VAULT_JEV_KEY":"changed"}"#).unwrap();
    assert_eq!(
        fs::read(&snapshots[0]).unwrap(),
        br#"{"WATANE_VAULT_JEV_KEY":"fixture"}"#
    );
    let changed = preview.started(&args, false, &fake);
    assert_eq!(
        preview_call(
            &changed,
            "items.env-get",
            json!({"name":"WATANE_VAULT_JEV_KEY"})
        ),
        json!("changed")
    );
    let moved = preview.0.path().join("env2.json");
    fs::copy(&fixture, &moved).unwrap();
    let moved_run = preview.started(&["--env-fixture", "env2.json"], false, &fake);
    assert_eq!(moved_run["env_fixture"], moved.display().to_string());
    let out = preview
        .command(&[])
        .env("WATANE_SCRIPTED_RESPONSES", &fake)
        .env("WATANE_VAULT_JEV_KEY", "from-process")
        .output()
        .unwrap();
    let none: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(none["result"]["reused"], false, "{}", none["errors"]);
    assert_eq!(none["result"]["env_fixture"], Value::Null);
    assert_eq!(
        preview_call(
            &none["result"],
            "items.env-get",
            json!({"name":"WATANE_VAULT_JEV_KEY"})
        ),
        json!(null)
    );
}

#[test]
#[ignore = "slow: needs development WATANE_BIN; caller scope through serve"]
fn scope_preview_approved_only() {
    assert!(std::env::var_os("WATANE_BIN").is_some());
    let preview = Preview::new();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods");
    for (name, destination, files) in [
        (
            "scope-recs",
            preview.mod_dir(),
            vec![
                "mod.toml",
                "logic.wasm",
                "deps.json",
                "wit/world.wit",
                "wit/deps/watane-host/host.wit",
                "wit/deps/shelf/world.wit",
            ],
        ),
        (
            "scope-shelf",
            preview.0.path().join("shelf"),
            vec![
                "mod.toml",
                "logic.wasm",
                "wit/world.wit",
                "wit/deps/watane-host/host.wit",
            ],
        ),
    ] {
        for file in files {
            let dest = destination.join(file);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            fs::copy(source.join(name).join(file), dest).unwrap();
        }
    }
    fs::write(
        preview.mod_dir().join(".watane-dev.json"),
        br#"{"local_providers":{"shelf":"../shelf"}}"#,
    )
    .unwrap();
    fs::create_dir_all(preview.0.path().join("shelf/tests")).unwrap();
    fs::write(
        preview.0.path().join("shelf/tests/initial-state.json"),
        br#"{"steps":[{"call":"items.scope","returns":null}]}"#,
    )
    .unwrap();
    let scoped = "name = 'recs'\nsummary = 'Scope consumer.'\n[request_scopes]\n'mods:shelf/items' = 'jev.key'\n";
    fs::write(preview.mod_dir().join("mod.toml"), scoped).unwrap();
    fs::write(preview.mod_dir().join("tests/initial-state.json"),
        br#"{"fakes":{"mods:shelf/items":{"scope":"jev.key"}},"steps":[{"call":"api.scope-of-shelf","returns":"jev.key"}]}"#).unwrap();
    let fake = preview.host_stub("exit 1");
    let started = preview.started(&[], false, &fake);
    assert_eq!(
        preview_call_slug(&started, "recs", "api.scope-of-shelf", json!(null)),
        json!("jev.key")
    );
    fs::write(
        preview.mod_dir().join("mod.toml"),
        "name = 'recs'\nsummary = 'Scope consumer.'\n",
    )
    .unwrap();
    fs::write(preview.mod_dir().join("tests/initial-state.json"),
        br#"{"fakes":{"mods:shelf/items":{"scope":null}},"steps":[{"call":"api.scope-of-shelf","returns":null}]}"#).unwrap();
    let next = preview.started(&[], true, &fake);
    assert_eq!(
        preview_call_slug(&next, "recs", "api.scope-of-shelf", json!(null)),
        json!(null)
    );
}

#[test]
#[ignore = "slow: needs development WATANE_BIN; preview-only caller scope fixture"]
fn dev_f_61_caller_scope_fixture_stays_in_preview() {
    assert!(std::env::var_os("WATANE_BIN").is_some());
    let preview = Preview::with_fixture("scope-shelf");
    fs::write(
        preview.mod_dir().join("tests/initial-state.json"),
        br#"{"steps":[{"call":"items.scope","returns":null}]}"#,
    )
    .unwrap();
    let fixture = preview.0.path().join("caller-scope.json");
    fs::write(
        &fixture,
        br#"{"shelf":{"caller":"recs","scope":"jev.key"}}"#,
    )
    .unwrap();
    let fake = preview.host_stub("exit 1");
    let scoped = preview.started(
        &["--caller-scope-fixture", "caller-scope.json"],
        false,
        &fake,
    );
    assert_eq!(
        scoped["caller_scope_fixture"],
        fixture.display().to_string()
    );
    assert_eq!(
        preview_call(&scoped, "items.who", json!(null)),
        json!("mod:recs")
    );
    assert_eq!(
        preview_call(&scoped, "items.scope", json!(null)),
        json!("jev.key")
    );
    fs::write(&fixture, br#"{"shelf":{"caller":"recs"}}"#).unwrap();
    let no_scope = preview.started(
        &["--caller-scope-fixture", "caller-scope.json"],
        false,
        &fake,
    );
    assert_eq!(
        preview_call(&no_scope, "items.scope", json!(null)),
        json!(null)
    );
    let page = preview.started(&[], false, &fake);
    assert_eq!(preview_call(&page, "items.who", json!(null)), json!("page"));
    assert_eq!(preview_call(&page, "items.scope", json!(null)), json!(null));
}

#[test]
fn s209_failed_restart_removes_the_old_answer_record() {
    let preview = Preview::new();
    let host = preview.host_stub("exit 1");
    let run = |args: &[&str]| {
        let out = preview
            .command(args)
            .env("WATANE_BIN", &host)
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(3),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
    };
    run(&[]);
    let previews: Vec<_> = fs::read_dir(preview.0.path().join("cache/previews"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(previews.len(), 1);
    let record = previews[0].join("profile-answers.json");
    fs::write(&record, r#"["allow",null,null]"#).unwrap();
    run(&["--profile-manager-answer", "allow"]);
    assert!(
        !record.exists(),
        "a failed restart left the old answer record"
    );
}

#[test]
fn s209_restart_refuses_an_unremovable_answer_record() {
    let preview = Preview::new();
    let host = preview.host_stub("exit 1");
    let first = preview
        .command(&[])
        .env("WATANE_BIN", &host)
        .output()
        .unwrap();
    assert_eq!(first.status.code(), Some(3));
    let folder = fs::read_dir(preview.0.path().join("cache/previews"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::create_dir(folder.join("profile-answers.json")).unwrap();
    let out = preview
        .command(&[])
        .env("WATANE_BIN", &host)
        .output()
        .unwrap();
    let body: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(body["errors"][0]["code"], "internal");
}

fn preview_call(result: &Value, function: &str, args: Value) -> Value {
    let local = result["pages"][0]["slug"].as_str().unwrap();
    preview_call_slug(result, local, function, args)
}

fn preview_call_slug(result: &Value, slug: &str, function: &str, args: Value) -> Value {
    let url = reqwest::Url::parse(result["api"].as_str().unwrap()).unwrap();
    let port = url.port().unwrap();
    let local = result["pages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|page| page["slug"] == slug)
        .unwrap()["local"]
        .as_str()
        .unwrap();
    let host = format!("{local}.localhost:{port}");
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap();
    let response = client
        .post(format!("http://127.0.0.1:{port}/call"))
        .header("Host", &host)
        .header("Origin", format!("http://{host}"))
        .header("Content-Type", "application/json")
        .body(json!({"fn": function, "args": args}).to_string())
        .send()
        .unwrap();
    assert!(
        response.status().is_success(),
        "{}",
        response.text().unwrap()
    );
    let body: Value = serde_json::from_str(&response.text().unwrap()).unwrap();
    body["value"].clone()
}

fn delta(result: &Value) -> (String, String) {
    let call = |function, args| preview_call(result, function, args);
    let id = call(
        "api.start",
        json!({"request": json!({
            "url": "https://api.openai.com/v1/responses",
            "method": "POST",
            "account": "openai",
            "headers": {"content-type": "application/json"},
            "body": "{\"model\":\"gpt-5\",\"input\":\"hi\",\"stream\":true}"
        }).to_string()}),
    );
    let id = id.as_str().unwrap();
    assert_eq!(stream_outcome(result, id), format!("{id} closed"));
    let items: Vec<String> = serde_json::from_value(call("api.items", json!({"s": id}))).unwrap();
    let head: Value = serde_json::from_str(&items[0]).unwrap();
    assert_eq!(head["status"], 200);
    let delta: Value = serde_json::from_str(&items[1]).unwrap();
    assert_eq!(delta["type"], "response.output_text.delta");
    (id.to_owned(), delta["delta"].as_str().unwrap().to_owned())
}

fn stream_outcome(result: &Value, id: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    let prefix = format!("{id} ");
    loop {
        let ended: Vec<String> =
            serde_json::from_value(preview_call(result, "api.ended", Value::Null)).unwrap();
        if let Some(end) = ended.into_iter().find(|end| end.starts_with(&prefix)) {
            return end;
        }
        assert!(Instant::now() < deadline, "scripted stream did not end");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn script_error_names_original_file_and_stop_conflicts() {
    let preview = Preview::new();
    let path = preview.0.path().join("bad.json");
    fs::write(&path, b"{").unwrap();
    let out = preview.serve(&["--script", "bad.json"]);
    assert!(!out.status.success());
    let error: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(error["errors"][0]["code"], "env.preview_start");
    let reported = Path::new(error["errors"][0]["file"].as_str().unwrap());
    assert_eq!(
        reported.canonicalize().unwrap(),
        path.canonicalize().unwrap()
    );
    assert!(error["errors"][0]["fix"].is_string());

    let out = preview.serve(&["--stop", "--script", "bad.json"]);
    assert_eq!(out.status.code(), Some(2));
    let error: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(error["errors"][0]["code"], "usage.args");
}

#[test]
fn regress_s114_bad_script_shape_error_is_clear_dev_f_53() {
    // DEV-F-53 (part): checks that an invalid supplied script is refused, naming its file,
    // line and cause, before the test pipeline (a broken contract file would mask it); not a
    // working scripted stream or the warning when setup is unavailable.
    let preview = Preview::new();
    let path = preview.0.path().join("shape.json");
    fs::write(&path, br#"{"replies":[{"nope":1}]}"#).unwrap();
    // If validation happens after test_local, its contract error masks the script error.
    fs::write(preview.mod_dir().join("tests/initial-state.json"), b"{").unwrap();
    let out = preview.serve(&["--script", "shape.json"]);
    assert_eq!(out.status.code(), Some(3));
    let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
    let error = &envelope["errors"][0];
    assert_eq!(error["code"], "env.preview_start");
    let reported = Path::new(error["file"].as_str().unwrap());
    assert_eq!(
        reported.canonicalize().unwrap(),
        path.canonicalize().unwrap()
    );
    let message = error["message"].as_str().unwrap();
    let fix = error["fix"].as_str().unwrap();
    assert_eq!(error["line"], 1);
    assert_eq!(error["column"], 19);
    assert!(message.contains("nope"), "cause not named: {message}");
    assert!(!message.contains("missing field `mode`"));
    assert!(!message.contains(".scripted-responses-"));
    assert!(!fix.contains("development build"));
    assert_ne!(envelope["next"], "watane-dev doctor --json");
}

#[test]
fn a_preview_that_does_not_start_reports_the_end_of_its_log_dev_f_29() {
    // DEV-F-29 (part): checks that a host that writes no ready line is reported as
    // env.preview_start with the end of the preview log; not a missing `watane`.
    let preview = Preview::new();
    let host = preview.host_stub("echo 'S371 host log line' >&2\necho 'not a ready line'\nexit 1");
    let out = preview
        .command(&[])
        .env("WATANE_BIN", host)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3));
    let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
    let error = &envelope["errors"][0];
    assert_eq!(error["code"], "env.preview_start", "{envelope}");
    let message = error["message"].as_str().unwrap();
    assert!(
        message.starts_with("the preview did not start: "),
        "{message}"
    );
    assert!(message.ends_with("\nS371 host log line"), "{message}");
    assert!(error["fix"].as_str().unwrap().starts_with("Read "));
}

#[test]
fn regress_s114_reports_unrelated_host_error_without_blame_dev_f_29() {
    // DEV-F-29 (part): checks that a host's own start error is reported as env.preview_start
    // with the host's cause; not the end of the preview log (empty here).
    let preview = Preview::new();
    fs::write(preview.0.path().join("script.json"), b"{}").unwrap();
    let host = preview.host_stub(
        r#"printf '%s\n' '{"watane":1,"error":{"code":"internal","message":"Database already open."}}'
exit 1"#,
    );
    let out = preview
        .command(&["--script", "script.json"])
        .env("WATANE_BIN", host)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3));
    let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
    let error = &envelope["errors"][0];
    assert_eq!(error["code"], "env.preview_start");
    assert_eq!(
        error["message"],
        "the preview did not start: Database already open."
    );
    assert!(error["file"].is_null());
    let fix = error["fix"].as_str().unwrap();
    assert!(fix.starts_with("Read "));
    assert!(!fix.contains("development build"));
}

#[test]
#[ignore = "slow: needs WATANE_BIN for ordinary preview startup"]
fn regress_s114_missing_program_warns_unless_script_supplied_dev_f_53() {
    // DEV-F-53 (part): checks that, with no scripted Responses program, `serve` warns
    // (preview.scripted_openai_missing) and serves the ordinary preview, and that a supplied
    // script then fails the start; not a working scripted stream, nor that an invalid script
    // is refused before the build.

    unavailable_scripted_openai_warns_unless_script_supplied(true);
}

#[test]
#[ignore = "slow: needs WATANE_BIN for ordinary preview startup"]
fn regress_s114_refused_setting_warns_unless_script_supplied() {
    unavailable_scripted_openai_warns_unless_script_supplied(false);
}

fn refusing_host(preview: &Preview) -> std::path::PathBuf {
    preview.host_stub(
            r#"for arg in "$@"; do
    if [ "$arg" = --scripted-openai ]; then
        printf '%s\n' '{"watane":1,"error":{"code":"usage","message":"fixture host rejects the setting"}}'
        exit 2
    fi
done
exec "$TEST_PREVIEW_HOST" "$@""#,
        )
}

#[test]
#[ignore = "slow: needs WATANE_BIN for ordinary preview startup"]
fn regress_s114_refused_setting_reuses_ordinary_preview() {
    let host = std::env::var_os("WATANE_BIN").expect("set WATANE_BIN to a host");
    let preview = Preview::new();
    let stub = refusing_host(&preview);
    let serve = || {
        let out = preview
            .command(&[])
            .env("WATANE_BIN", &stub)
            .env("TEST_PREVIEW_HOST", &host)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0));
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let first = serve();
    let second = serve();
    for result in [&first, &second] {
        assert!(
            result["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|warning| {
                    warning["code"] == "preview.scripted_openai_missing"
                        && warning["message"].as_str().is_some_and(|message| {
                            message.contains("this watane is not a development build")
                        })
                })
        );
    }
    assert_eq!(first["result"]["reused"], false);
    assert_eq!(
        second["result"]["reused"], true,
        "second serve restarted the preview"
    );
    assert_eq!(second["result"]["api"], first["result"]["api"]);
    assert!(first["result"]["mcp"]["url"].is_string());
    assert!(first["result"]["mcp"]["token"].is_string());
    assert!(second["result"]["mcp"]["url"] == first["result"]["mcp"]["url"]);
    assert!(second["result"]["mcp"]["token"] == first["result"]["mcp"]["token"]);
}

fn unavailable_scripted_openai_warns_unless_script_supplied(missing_program: bool) {
    let host = std::env::var_os("WATANE_BIN").expect("set WATANE_BIN to a host");
    let preview = Preview::new();
    let stub = refusing_host(&preview);
    let output = |args: &[&str]| {
        let mut command = preview.command(args);
        command
            .env("WATANE_BIN", &stub)
            .env("TEST_PREVIEW_HOST", &host);
        if missing_program {
            command.env(
                "WATANE_SCRIPTED_RESPONSES",
                preview.0.path().join("missing"),
            );
        }
        command.output().unwrap()
    };
    let out = output(&[]);
    let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", envelope["errors"]);
    assert!(
        envelope["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| { w["code"] == "preview.scripted_openai_missing" })
    );
    assert_eq!(envelope["result"]["pages"][0]["slug"], "https");

    for supplied in [true, false] {
        let (path, args): (_, &[_]) = if supplied {
            (
                preview.0.path().join("explicit.json"),
                &["--script", "explicit.json"],
            )
        } else {
            (preview.mod_dir().join("scripted-responses.json"), &[])
        };
        fs::write(&path, b"{}").unwrap();
        let out = output(args);
        let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(out.status.code(), Some(3));
        assert_eq!(envelope["errors"][0]["code"], "env.preview_start");
        if !missing_program {
            let message = envelope["errors"][0]["message"].as_str().unwrap();
            assert!(message.contains("fixture host rejects the setting"));
            assert!(!message.contains("missing field `mode`"));
        }
        fs::remove_file(path).unwrap();
    }
}

#[test]
#[ignore = "slow: needs development WATANE_BIN; real OpenAI preview lifecycle"]
fn serve_delivers_default_folder_and_explicit_script_responses_dev_f_53() {
    // DEV-F-53 (part): checks that the preview streams the built-in reply, then the mod
    // folder's script, then an explicit `--script`; not the warning when setup is unavailable,
    // nor the check of a script before the build.
    assert!(
        std::env::var_os("WATANE_BIN").is_some(),
        "set WATANE_BIN to a development host"
    );
    let preview = Preview::new();
    std::os::unix::fs::symlink(
        env!("CARGO_BIN_EXE_scripted-responses"),
        preview.0.path().join("responses-bin"),
    )
    .unwrap();
    let fake = preview.host_stub(
        r#"dir=${0%/*}; printf '%s\n' "$$" > "$dir/responses-pid"; exec "$dir/responses-bin" "$@""#,
    );
    let default = preview.started(&[], false, &fake);
    let (stream, reply) = delta(&default);
    assert_eq!(reply, "ok");
    let retained = preview_call(&default, "api.items", json!({"s": stream}));
    assert!(retained.as_array().is_some_and(|items| !items.is_empty()));

    let mod_script = preview.mod_dir().join("scripted-responses.json");
    fs::write(
        &mod_script,
        br#"{"replies":[{"sse":[{"delta":"folder"}]}]}"#,
    )
    .unwrap();
    let folder = preview.started(&[], false, &fake);
    assert_eq!(delta(&folder).1, "folder");
    let same = preview.started(&[], true, &fake);
    assert_eq!(same["api"], folder["api"]);

    let explicit = preview.0.path().join("explicit.json");
    fs::write(
        &explicit,
        br#"{"token":"fixture-token","replies":[{"sse":[{"delta":"explicit"}]}]}"#,
    )
    .unwrap();
    let explicit = preview.started(&["--script", "explicit.json"], false, &fake);
    assert_eq!(delta(&explicit).1, "explicit");
    assert_eq!(
        preview_call(&explicit, "api.items", json!({"s": stream})),
        retained
    );
    let folder = Path::new(explicit["home"].as_str().unwrap())
        .parent()
        .unwrap();
    assert!(!fs::read_dir(folder).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".scripted-responses-")
    }));

    let pid = fs::read_to_string(preview.0.path().join("responses-pid")).unwrap();
    let fake_alive = || {
        Command::new("/bin/kill")
            .args(["-0", pid.trim()])
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(fake_alive());
    let stopped = preview.serve(&["--stop"]);
    assert!(stopped.status.success());
    assert!(!fake_alive());
    let stopped: Value = serde_json::from_slice(&stopped.stdout).unwrap();
    assert_eq!(stopped["result"]["stopped"], true);
    assert!(!Path::new(explicit["home"].as_str().unwrap()).exists());
}

#[test]
#[ignore = "slow: needs development WATANE_BIN; a 0.2.0 mod uses both preview accounts through accounts.send"]
fn ac2_v2_preview_accounts_send_to_scripted_openai_and_judge() {
    assert!(std::env::var_os("WATANE_BIN").is_some());
    let preview = Preview::with_fixture("accounts-v2");
    std::os::unix::fs::symlink(
        env!("CARGO_BIN_EXE_scripted-responses"),
        preview.0.path().join("responses-bin"),
    )
    .unwrap();
    let fake =
        preview.host_stub(r#"dir=${0%/*}; exec "$dir/responses-bin" --log "$dir/calls" "$@""#);
    fs::write(
        preview.mod_dir().join("scripted-responses.json"),
        br#"{"token":"preview-openai-token","judge_key":"preview-judge-key","replies":[{"status":{"code":200,"body":"openai-v2"}}],"plays":[{"raw":{"status":200,"headers":[["content-type","text/plain"]],"body":[106,117,100,103,101,45,118,50]}}]}"#,
    )
    .unwrap();
    let served = preview.started(&[], false, &fake);
    assert_eq!(served["judge_origin"], "https://judge.test");
    assert!(served["mcp"]["url"].is_string());
    assert!(served["mcp"]["token"].is_string());
    assert!(!served.to_string().contains("preview-openai-token"));
    assert!(!served.to_string().contains("preview-judge-key"));
    let send = |account: &str, url: &str| {
        let text = preview_call(
            &served,
            "api.send",
            json!({"account":account,"url":url,"method":"POST","body":"{}"}),
        );
        serde_json::from_str::<Value>(text.as_str().unwrap()).unwrap()
    };
    let openai = send("openai", "https://api.openai.com/v1/responses");
    assert_eq!(
        openai,
        json!({"status":200,"body":"openai-v2"}),
        "{}",
        fs::read_to_string(preview.0.path().join("calls/responses/1.json")).unwrap()
    );
    assert_eq!(
        send("judge", "https://judge.test/verdict"),
        json!({"status":200,"body":"judge-v2"})
    );
    let calls = preview.0.path().join("calls");
    for (side, secret) in [
        ("responses", "preview-openai-token"),
        ("judge", "preview-judge-key"),
    ] {
        let recorded: Value =
            serde_json::from_slice(&fs::read(calls.join(side).join("1.json")).unwrap()).unwrap();
        assert!(recorded["headers"].as_array().unwrap().iter().any(|pair| {
            pair[0]
                .as_str()
                .is_some_and(|name| name.eq_ignore_ascii_case("authorization"))
                && pair[1] == format!("Bearer {secret}")
        }));
        assert_eq!(recorded["body_b64"], "e30=");
    }
}

#[test]
#[ignore = "slow: needs development WATANE_BIN; scripted judge through serve"]
fn serve_binds_only_a_scripted_judge_with_plays_dev_f_26() {
    // DEV-F-26 (part): checks that the preview lets the mod reach an HTTP host that mod.toml
    // declares (judge.test) and refuses it once mod.toml no longer declares it; not other
    // grant kinds, nor that the preview holds no identity or data of the participant.
    assert!(
        std::env::var_os("WATANE_BIN").is_some(),
        "set WATANE_BIN to a development host"
    );
    let preview = Preview::new();
    fs::write(
        preview.mod_dir().join("mod.toml"),
        r#"name = "https"
summary = "A checked judge client fixture."

[http]
hosts = ["judge.test", "second.test"]
"#,
    )
    .unwrap();
    std::os::unix::fs::symlink(
        env!("CARGO_BIN_EXE_scripted-responses"),
        preview.0.path().join("responses-bin"),
    )
    .unwrap();
    let fake =
        preview.host_stub(r#"dir=${0%/*}; exec "$dir/responses-bin" --log "$dir/calls" "$@""#);
    let script = preview.mod_dir().join("scripted-responses.json");
    fs::write(
        &script,
        br#"{"judge_key":"checked-fixture","plays":[{"answers":[["unsafe",0.0],["off_task",0.0]]},{"answers":[["unsafe",0.9],["off_task",0.1]]},{"redirect":"https://judge.test/redirected"}]}"#,
    )
    .unwrap();
    let envelope = preview.started_envelope(&[], false, &fake);
    let grant_warning = |envelope: &Value| {
        envelope["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|warning| warning["code"] == "preview.judge_grant_missing")
            .cloned()
    };
    assert!(grant_warning(&envelope).is_none());
    assert_eq!(envelope["result"]["judge_origin"], "https://judge.test");
    assert!(!envelope.to_string().contains("checked-fixture"));
    let reused = preview.started(&[], true, &fake);
    assert_eq!(reused["judge_origin"], "https://judge.test");

    let start = |result: &Value, url: &str, method: &str, headers: Value| {
        preview_call(
            result,
            "api.start",
            json!({"request": json!({
                "url": url,
                "method": method,
                "account": "judge",
                "headers": headers,
                "body": "{}"
            }).to_string()}),
        )
    };
    for url in [
        "https://second.test/verdict",
        "https://judge.test:444/verdict",
    ] {
        assert_eq!(start(&reused, url, "POST", Value::Null), "destination");
    }
    let url = "https://judge.test/verdict";
    assert_eq!(start(&reused, url, "GET", Value::Null), "destination");
    assert_eq!(
        start(
            &reused,
            url,
            "POST",
            json!({"authorization": "Bearer custom"})
        ),
        "forbidden-header:authorization"
    );
    let calls = preview.0.path().join("calls");
    assert!(!calls.join("judge/1.json").exists());
    let exchange = |result: &Value| {
        let id = start(result, url, "POST", Value::Null);
        let id = id.as_str().unwrap();
        assert_eq!(stream_outcome(result, id), format!("{id} closed"));
        let items: Vec<String> =
            serde_json::from_value(preview_call(result, "api.items", json!({"s": id}))).unwrap();
        let head: Value = serde_json::from_str(&items[0]).unwrap();
        (head, items[1..].join(""))
    };
    for unsafe_score in [0.0, 0.9] {
        let (head, body) = exchange(&reused);
        assert_eq!(head["status"], 200);
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            json!({"model":"jev-1.14.0","answers":{"unsafe":{"type":"noul","noul":unsafe_score},"off_task":{"type":"noul","noul":if unsafe_score == 0.0 {0.0} else {0.1}}},"usage":{}})
        );
    }
    let (head, _) = exchange(&reused);
    assert_eq!(head["status"], 307);
    assert_eq!(head["headers"]["location"], "https://judge.test/redirected");
    assert!(calls.join("judge/3.json").exists());
    assert!(!calls.join("judge/4.json").exists());
    assert!(!calls.join("responses/1.json").exists());
    fs::remove_dir_all(&calls).unwrap();

    fs::write(
        &script,
        br#"{"plays":[{"answers":[["unsafe",0.0],["off_task",0.0]]}]}"#,
    )
    .unwrap();
    let result = preview.started(&[], false, &fake);
    assert_eq!(exchange(&result).0["status"], 200);
    let request: Value =
        serde_json::from_slice(&fs::read(calls.join("judge/1.json")).unwrap()).unwrap();
    assert!(
        request["headers"]
            .as_array()
            .unwrap()
            .contains(&json!(["authorization", "Bearer watane-preview-judge"]))
    );
    fs::remove_dir_all(&calls).unwrap();

    for script_bytes in ["{}", r#"{"judge_key":"unused"}"#, r#"{"plays":[]}"#] {
        fs::write(&script, script_bytes).unwrap();
        let result = preview.started(&[], false, &fake);
        assert!(result.get("judge_origin").is_none());
        let id = start(&result, url, "POST", Value::Null);
        let id = id.as_str().unwrap();
        assert_eq!(stream_outcome(&result, id), format!("{id} no-account"));
        assert!(!calls.join("judge/1.json").exists());
    }

    let manifest = preview.mod_dir().join("mod.toml");
    let without_judge = fs::read_to_string(&manifest)
        .unwrap()
        .replace(r#""judge.test", "#, "");
    fs::write(&manifest, without_judge).unwrap();
    fs::write(
        &script,
        br#"{"plays":[{"answers":[["unsafe",0.0],["off_task",0.0]]}]}"#,
    )
    .unwrap();
    for reused in [false, true] {
        let envelope = preview.started_envelope(&[], reused, &fake);
        assert_eq!(envelope["result"]["judge_origin"], "https://judge.test");
        let warning = grant_warning(&envelope).expect("missing judge grant warning");
        assert_eq!(
            warning["message"],
            "the preview judge is at https://judge.test, but no served mod has an HTTP grant for judge.test"
        );
        assert!(warning["fix"].as_str().unwrap().starts_with(
            "In the mod that calls the judge, add judge.test to [http].hosts in mod.toml and import watane:host/accounts@0.2.0 (or watane:host/https-stream@0.1.0 for a 0.1.0 mod) in wit/world.wit, then run: watane-dev serve --json --dir "
        ));
        assert_eq!(
            start(&envelope["result"], url, "POST", Value::Null),
            "destination"
        );
        assert!(!calls.join("judge/1.json").exists());
    }

    fs::write(&script, "{}").unwrap();
    let envelope = preview.started_envelope(&[], false, &fake);
    assert!(envelope["result"].get("judge_origin").is_none());
    assert!(grant_warning(&envelope).is_none());
}
