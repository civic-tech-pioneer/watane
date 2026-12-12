#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::in_process;

use serde_json::Value;
use std::process::Command;

#[test]
fn ac1_no_host_precedes_pipeline_dev_f_34() {
    // DEV-F-34 (part): checks that `install` with no home host fails with
    // env.host_not_running and a fix that says to start the app; not `publish`.

    let home = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .current_dir(home.path())
        .args(["install", "--json", "--home"])
        .arg(home.path())
        .output()
        .unwrap();
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(3), "{value}");
    assert_eq!(value["errors"][0]["code"], "env.host_not_running");
    assert!(
        value["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains(home.path().canonicalize().unwrap().to_str().unwrap())
    );
    let (dir, home) = (
        home.path().canonicalize().unwrap(),
        home.path().canonicalize().unwrap(),
    );
    assert_eq!(
        value["errors"][0]["fix"],
        format!(
            "Start the watane app, then run: watane-dev install --json --dir {} --home {}",
            crate::support::shell_path(dir),
            crate::support::shell_path(home)
        )
    );
}

/// With no app, install's `next` sends the agent to `doctor --json`, which takes no `--home`,
/// reports `ok: true` about another home and then says `watane-dev new <slug> --json`.
/// The useful next step is to run install again once the person has started the app.
#[test]
fn regress_s12b_no_host_next_repeats_install() {
    let home = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .current_dir(home.path())
        .args(["install", "--json", "--home"])
        .arg(home.path())
        .output()
        .unwrap();
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        value["errors"][0]["code"], "env.host_not_running",
        "{value}"
    );
    let next = value["next"].as_str().unwrap_or("");
    assert!(
        next.contains("watane-dev install"),
        "next should repeat the install once the app runs, got {next:?}"
    );
    assert_eq!(
        next,
        format!(
            "watane-dev install --json --dir {} --home {}",
            crate::support::shell_path(home.path().canonicalize().unwrap()),
            crate::support::shell_path(home.path().canonicalize().unwrap())
        )
    );
}

/// With no app and `--dir`, install's `next` drops the `--dir`: run from where the agent was,
/// it fails with `usage.not_a_mod` instead of installing the mod once the app runs.
#[test]
fn regress_s12b_no_host_next_keeps_dir() {
    let home = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let mod_dir = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .current_dir(elsewhere.path())
        .args(["install", "--json", "--home"])
        .arg(home.path())
        .arg("--dir")
        .arg(mod_dir.path())
        .output()
        .unwrap();
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        value["errors"][0]["code"], "env.host_not_running",
        "{value}"
    );
    let next = value["next"].as_str().unwrap_or("");
    let dir = mod_dir.path().canonicalize().unwrap();
    assert!(
        next.contains(&format!("--dir {}", crate::support::shell_path(&dir))),
        "next should keep --dir {} so it runs from any folder, got {next:?}",
        crate::support::shell_path(&dir)
    );
    assert_eq!(
        next,
        format!(
            "watane-dev install --json --dir {} --home {}",
            crate::support::shell_path(dir),
            crate::support::shell_path(home.path().canonicalize().unwrap())
        )
    );
}

#[cfg(feature = "fake-host")]
mod fake {
    use super::*;
    use serde_json::json;
    use std::fs;
    use std::io::{BufRead, BufReader};
    use std::path::{Path, PathBuf};
    use std::process::Stdio;
    #[test]
    fn ac2_fake_help_and_wrong_arguments() {
        for args in [
            vec!["--help"],
            vec!["-h"],
            vec![],
            vec!["--unknown"],
            vec!["--home"],
        ] {
            let output = Command::new(env!("CARGO_BIN_EXE_fake-watane"))
                .args(&args)
                .output()
                .unwrap();
            let help = args == ["--help"] || args == ["-h"];
            assert_eq!(output.status.success(), help, "{args:?}: {output:?}");
            let text = String::from_utf8(if help { output.stdout } else { output.stderr }).unwrap();
            assert!(text.starts_with("Usage:"), "{text}");
            assert!(text.contains("--preview <dir>"), "{text}");
            assert!(text.contains("--home <dir>"), "{text}");
            assert!(text.contains("preview host"), "{text}");
            assert!(text.contains("home host"), "{text}");
        }
    }
    fn start(home: &Path, mode: &str) -> (Host, Value) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_fake-watane"))
            .args([mode])
            .arg(home)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let ready: Value = serde_json::from_str(&line).unwrap();
        (Host(child), ready)
    }
    fn page(root: &Path, slug: &str) -> PathBuf {
        let dir = root.join(slug);
        fs::create_dir_all(dir.join("wit")).unwrap();
        fs::create_dir_all(dir.join("ui")).unwrap();
        fs::write(
            dir.join("mod.toml"),
            format!("name = \"{slug}\"\nsummary = \"a page\"\n"),
        )
        .unwrap();
        fs::write(
            dir.join("wit/world.wit"),
            format!("package mods:{slug}@0.1.0;\nworld {slug} {{}}\n"),
        )
        .unwrap();
        fs::write(
            dir.join("ui/index.html"),
            "<!doctype html><title>Page</title>",
        )
        .unwrap();
        dir.canonicalize().unwrap()
    }
    fn install(dir: &Path, home: &Path) -> (i32, Value) {
        let cache = home.join("build-cache");
        super::in_process::dev(
            dir,
            &[
                "install".as_ref(),
                "--json".as_ref(),
                "--home".as_ref(),
                home.as_os_str(),
            ],
            &[("WATANE_DEV_CACHE", Some(cache.as_os_str()))],
        )
    }
    #[cfg(unix)] // Uses a POSIX symlink fixture.
    #[test]
    fn ac1_install_result_home_matches_explicit_and_default_symlink() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let alias = root.path().join("alias");
        fs::create_dir(&home).unwrap();
        std::os::unix::fs::symlink(&home, &alias).unwrap();
        let (_host, _) = start(&home, "--home");
        let dir = page(root.path(), "demo");
        for explicit in [true, false] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_watane-dev"));
            command
                .current_dir(&dir)
                .args(["install", "--json"])
                .env("WATANE_HOME", &alias);
            if explicit {
                command.arg("--home").arg(&alias);
            }
            let output = command.output().unwrap();
            let value: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert!(output.status.success(), "{value}");
            assert_eq!(value["result"]["home"], json!(home.canonicalize().unwrap()));
        }
    }

    #[test]
    fn ac2_pipeline_environment_errors_keep_doctor_next() {
        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let (_host, _) = start(home.path(), "--home");
        let dir = root.path().join("counter");
        watane_dev::template::new_mod(&dir, "counter").unwrap();
        for (variable, code) in [
            ("WATANE_DEV_TOOLCHAIN", "env.toolchain"),
            ("WATANE_DEV_VENDOR", "env.allowlist"),
        ] {
            let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
                .current_dir(&dir)
                .env_remove("WATANE_DEV_TOOLCHAIN")
                .env(variable, root.path().join("missing"))
                .env("WATANE_DEV_CACHE", root.path().join("cache"))
                .args(["install", "--json", "--home"])
                .arg(home.path())
                .output()
                .unwrap();
            let value: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(output.status.code(), Some(3), "{value}");
            assert_eq!(value["errors"][0]["code"], code, "{value}");
            assert_eq!(value["next"], "watane-dev doctor --json");
        }
    }

    #[test]
    fn ac3_declined_dev_f_33() {
        // DEV-F-33 (part): checks that the participant's decline is reported as host.declined
        // with exit 4; not a successful answer, the test before the request, or local providers.

        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join("fake.json"), r#"{"answer":"decline"}"#).unwrap();
        let (_host, _) = start(home.path(), "--home");
        let (code, value) = install(&page(root.path(), "counter"), home.path());
        assert_eq!(code, 4, "{value}");
        assert_eq!(value["errors"][0]["code"], "host.declined");
        assert_eq!(
            value["errors"][0]["message"],
            "The person declined installing counter in their watane app"
        );
    }
    #[test]
    fn ac3_never_answer_is_no_answer() {
        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join("fake.json"), r#"{"answer":"never"}"#).unwrap();
        let (_host, _) = start(home.path(), "--home");
        let dir = page(root.path(), "counter");
        let started = std::time::Instant::now();
        let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
            .current_dir(&dir)
            .env("WATANE_DEV_CACHE", home.path().join("build-cache"))
            .args(["install", "--json", "--wait", "1", "--home"])
            .arg(home.path())
            .output()
            .unwrap();
        assert!(started.elapsed().as_secs() < 10);
        let value: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.code(), Some(4), "{value}");
        assert_eq!(value["errors"][0]["code"], "host.no_answer");
        assert_eq!(
            value["errors"][0]["message"],
            "no answer from the home host in 1 s"
        );
        let fix = format!(
            "Run again with a longer --wait: watane-dev install --json --dir {} --home {} --wait 2",
            crate::support::shell_path(dir.canonicalize().unwrap()),
            crate::support::shell_path(home.path().canonicalize().unwrap())
        );
        assert_eq!(value["errors"][0]["fix"], json!(fix), "{value}");
        assert_eq!(value["next"], fix, "{value}");
    }
    /// S93 AC4: a parked install does not park the fake: a later request is answered.
    #[test]
    fn s93_ac4_never_mode_parks_only_the_unanswered_request() {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join("fake.json"), r#"{"answer":"never"}"#).unwrap();
        let (_host, ready) = start(home.path(), "--home");
        let port = ready["port"].as_u64().unwrap();
        let agent = |seconds| -> ureq::Agent {
            ureq::Agent::config_builder()
                .proxy(None)
                .timeout_global(Some(std::time::Duration::from_secs(seconds)))
                .http_status_as_error(false)
                .build()
                .into()
        };
        // Keep the install's connection open until both status replies arrive.
        // A client timeout would make this test a race on a loaded runner.
        use std::io::Write;
        let mut parked = std::net::TcpStream::connect(("localhost", port as u16)).unwrap();
        let body = r#"{"folders":[]}"#;
        write!(
            parked,
            "POST /api/install HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        // The fake records the install just before parking it. A fixed sleep can
        // start the status probes before the install even reaches the fake (#565).
        let received = home.path().join("requests/1-install");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !received.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(received.exists(), "install never reached the fake");
        for _ in 0..2 {
            let mut status = agent(2)
                .get(format!("http://localhost:{port}/api/status"))
                .call()
                .unwrap();
            let status: Value = status.body_mut().read_json().unwrap();
            assert_eq!(status["watane"], 1, "{status}");
        }
        parked.set_nonblocking(true).unwrap();
        let mut byte = [0];
        assert!(
            matches!(parked.peek(&mut byte), Err(ref error) if error.kind() == std::io::ErrorKind::WouldBlock),
            "the parked install got an answer"
        );
        drop(parked);
    }
    #[test]
    fn ac5_declined_next_is_first_fix() {
        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join("fake.json"), r#"{"answer":"decline"}"#).unwrap();
        let (_host, _) = start(home.path(), "--home");
        let (code, value) = install(&page(root.path(), "counter"), home.path());
        assert_eq!(code, 4, "{value}");
        assert_eq!(value["errors"][0]["code"], "host.declined");
        assert_eq!(value["next"], value["errors"][0]["fix"]);
    }
    /// S93 outcome 1: host.declined's fix and `next` for install end in a complete command
    /// (dev/TECHNICAL 2.4), not `then run install again with --wait <seconds>`.
    #[test]
    fn regress_s93_install_declined_next_is_a_command() {
        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join("fake.json"), r#"{"answer":"decline"}"#).unwrap();
        let (_host, _) = start(home.path(), "--home");
        let dir = page(root.path(), "counter");
        let (code, value) = install(&dir, home.path());
        assert_eq!(code, 4, "{value}");
        assert_eq!(value["errors"][0]["code"], "host.declined");
        let next = value["next"].as_str().unwrap();
        assert!(
            next.contains(&format!(
                "then run: watane-dev install --json --dir {} --home {}",
                crate::support::shell_path(dir),
                crate::support::shell_path(home.path().canonicalize().unwrap())
            )),
            "{next}"
        );
        assert!(!next.contains('<'), "{next}");
    }
    #[test]
    fn ac4_page_only_result_and_failed_pipeline_dev_f_33() {
        // DEV-F-33 (part): checks that the host's successful answer is reported (home, the
        // installed entry, its page) and that a failed check sends no request; not local
        // providers or a decline.

        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let (_host, ready) = start(home.path(), "--home");
        let dir = page(root.path(), "counter");
        let (code, value) = install(&dir, home.path());
        assert_eq!(code, 0, "{value}");
        let page = format!("http://counter.localhost:{}/", ready["port"]);
        assert_eq!(
            value["result"]["home"],
            json!(home.path().canonicalize().unwrap())
        );
        let entry = &value["result"]["installed"][0];
        assert_eq!(value["result"]["installed"].as_array().unwrap().len(), 1);
        assert_eq!(entry.as_object().unwrap().len(), 6, "{entry}");
        assert_eq!(entry["folder_grant_withheld"], false);
        assert_eq!(entry["slug"], "counter");
        assert_eq!(entry["local"], "counter");
        assert_eq!(entry["version"], "0.1.0");
        assert_eq!(entry["page"], page);
        assert_eq!(entry["package"].as_str().unwrap().len(), 64);
        assert_eq!(value["next"], format!("Give the person this page: {page}"));
        fs::write(dir.join("mod.toml"), "invalid").unwrap();
        let (code, value) = install(&dir, home.path());
        assert_eq!(code, 1, "{value}");
        let fix = format!(
            "Correct mod.toml according to the reported rule, then run: watane-dev install --json --dir {} --home {}",
            crate::support::shell_path(dir.canonicalize().unwrap()),
            crate::support::shell_path(home.path().canonicalize().unwrap())
        );
        assert_eq!(value["errors"][0]["fix"], json!(fix), "{value}");
        assert_eq!(value["next"], json!(fix), "{value}");
        let requests = fs::read_dir(home.path().join("requests")).unwrap().count();
        assert_eq!(requests, 1, "a failed pipeline sends no request");
    }
    #[test]
    fn uncovered_function_warning_reaches_install() {
        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let (_host, _) = start(home.path(), "--home");
        let dir = root.path().join("ratings");
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ratings");
        for file in [
            "mod.toml",
            "logic.wasm",
            "ui/index.html",
            "ui/app.js",
            "wit/world.wit",
        ] {
            fs::create_dir_all(dir.join(file).parent().unwrap()).unwrap();
            fs::copy(from.join(file), dir.join(file)).unwrap();
        }
        let host = "wit/deps/watane-host/host.wit";
        fs::create_dir_all(dir.join(host).parent().unwrap()).unwrap();
        fs::copy(from.join(host), dir.join(host)).unwrap();
        fs::create_dir(dir.join("tests")).unwrap();
        fs::write(
            dir.join("tests/a.json"),
            r#"{"steps":[{"call":"api.get","returns":0}]}"#,
        )
        .unwrap();
        let (code, value) = install(&dir, home.path());
        assert_eq!(code, 0, "{value}");
        assert_eq!(value["warnings"][0]["code"], "test.uncovered", "{value}");
        assert_eq!(value["warnings"].as_array().unwrap().len(), 1, "{value}");
    }
    #[test]
    #[ignore = "slow: builds and tests two dependent Rust mods before installing them"]
    fn ac4_provider_order_result_and_failed_pipeline_dev_f_33() {
        // DEV-F-33 (part): checks that the mod and its local provider are sent in provider
        // order in one request and both reported, and that a failing provider is reported and
        // sends nothing; not a decline.

        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let (_host, ready) = start(home.path(), "--home");
        let a = root.path().canonicalize().unwrap().join("a");
        let b = root.path().canonicalize().unwrap().join("b");
        watane_dev::template::new_mod(&a, "a").unwrap();
        watane_dev::template::new_mod(&b, "b").unwrap();
        for dir in [&a, &b] {
            let world = dir.join("wit/world.wit");
            let text = fs::read_to_string(&world).unwrap();
            fs::write(
                world,
                text.replace("state@0.2.0", "state@0.1.0")
                    .replace("add: async func", "add: func")
                    .replace("get: async func", "get: func"),
            )
            .unwrap();
            fs::write(
                dir.join("wit/deps/watane-host/host.wit"),
                watane_host::HOST_WIT,
            )
            .unwrap();
            let logic = dir.join("logic/src/lib.rs");
            let text = fs::read_to_string(&logic).unwrap();
            fs::write(
                logic,
                text.replace("async fn add()", "fn add()")
                    .replace("async fn get()", "fn get()")
                    .replace(".expect(\"state get\")", "")
                    .replace(".expect(\"state put\")", ""),
            )
            .unwrap();
        }
        watane_dev::deps::add_local(&b, &a).unwrap();
        let world = fs::read_to_string(b.join("wit/world.wit")).unwrap();
        fs::write(
            b.join("wit/world.wit"),
            world.replace("world b {", "world b {\n    import mods:a/api@0.1.0;"),
        )
        .unwrap();
        let (code, value) = install(&b, home.path());
        assert_eq!(code, 0, "{value}");
        let requests: Vec<_> = fs::read_dir(home.path().join("requests"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].file_name().unwrap(), "1-install");
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(&requests[0]).unwrap()).unwrap(),
            json!({"folders":[a,b]})
        );
        assert_eq!(
            value["result"]["home"],
            json!(home.path().canonicalize().unwrap())
        );
        for (entry, slug) in value["result"]["installed"]
            .as_array()
            .unwrap()
            .iter()
            .zip(["a", "b"])
        {
            assert_eq!(
                entry
                    .as_object()
                    .unwrap()
                    .keys()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                [
                    "folder_grant_withheld",
                    "local",
                    "package",
                    "page",
                    "slug",
                    "version"
                ]
            );
            assert_eq!(entry["folder_grant_withheld"], false);
            assert_eq!(entry["slug"], slug);
            assert_eq!(entry["local"], slug);
            assert_eq!(entry["version"], "0.1.0");
            assert_eq!(
                entry["page"],
                format!("http://{slug}.localhost:{}/", ready["port"])
            );
            assert_eq!(entry["package"].as_str().unwrap().len(), 64);
        }
        assert_eq!(value["result"]["installed"].as_array().unwrap().len(), 2);
        assert_eq!(
            value["next"],
            format!(
                "Give the person this page: http://b.localhost:{}/",
                ready["port"]
            )
        );
        // #428: warnings from a passing provider survive the consumer's failed contract.
        fs::write(
            a.join("tests/counter.json"),
            r#"{"steps":[{"call":"api.get","returns":0}]}"#,
        )
        .unwrap();
        fs::write(
            b.join("tests/counter.json"),
            r#"{"steps":[{"call":"api.get","returns":99}]}"#,
        )
        .unwrap();
        let (code, failed) = install(&b, home.path());
        assert_eq!(code, 1, "{failed}");
        assert_eq!(failed["errors"][0]["code"], "test.contract", "{failed}");
        assert!(
            failed["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|w| w["code"] == "test.uncovered"
                    && w["message"].as_str().unwrap().starts_with("a: ")),
            "{failed}"
        );
        fs::write(a.join("mod.toml"), "invalid").unwrap();
        let (code, value) = install(&b, home.path());
        assert_eq!(code, 1, "{value}");
        assert_eq!(
            value["next"],
            format!(
                "watane-dev test --json --dir {}",
                crate::support::shell_path(a)
            )
        );
        assert_eq!(value["errors"][0]["fix"], value["next"]);
        assert_eq!(
            fs::read_dir(home.path().join("requests")).unwrap().count(),
            1
        );
    }
    #[test]
    fn ac6_fake_preview_status_publish_and_ready() {
        let home = tempfile::tempdir().unwrap();
        let (_host, ready) = start(home.path(), "--preview");
        assert_eq!(ready["token"], "wt_fake");
        let _: watane_host::Ready = serde_json::from_value(ready.clone()).unwrap();
        let run = watane_host::RunInfo::read(home.path()).unwrap().unwrap();
        assert_eq!(run.mode, "preview");
        let status =
            watane_dev::api::Client::home_status(&home.path().canonicalize().unwrap()).unwrap();
        assert_eq!(status["app"], false);
        let root = tempfile::tempdir().unwrap();
        let package = watane_pkg::pack(&page(root.path(), "counter"), false).unwrap();
        let mut response = ureq::post(format!("http://127.0.0.1:{}/api/publish", ready["port"]))
            .send(package.as_bytes())
            .unwrap();
        let value: Value = response.body_mut().read_json().unwrap();
        assert_eq!(
            value["release"],
            format!("{}/counter@0.1.0", "y".repeat(52))
        );
        assert_eq!(value["link"], "https://fake.invalid/#counter");
        assert_eq!(
            value["site"],
            json!(home.path().canonicalize().unwrap().join("site"))
        );
        assert_eq!(
            fs::read(home.path().join("requests/1-publish")).unwrap(),
            package.as_bytes()
        );
    }
    #[test]
    fn ac7_text_output() {
        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let (_host, _) = start(home.path(), "--home");
        let dir = page(root.path(), "counter");
        let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
            .current_dir(&dir)
            .args(["install", "--home"])
            .arg(home.path())
            .output()
            .unwrap();
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains("install: ok"));
        assert!(text.contains("installed.0.slug: counter\n"));
        assert!(text.contains("Give the person this page:"));
    }
    // S402-fix3 (TECHNICAL 2.2): an unknown local provider's fix names the user folder and
    // ends in install's own rerun, once.
    #[test]
    fn s402_provider_missing_fix_ends_in_install_rerun() {
        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let home = home.path().canonicalize().unwrap();
        let (_host, _) = start(&home, "--home");
        let dir = page(root.path(), "demo");
        fs::write(dir.join("deps.json"), r#"{"mods:a":null}"#).unwrap();
        let (code, value) = install(&dir, &home);
        assert_eq!(code, 1, "{value}");
        assert_eq!(value["errors"][0]["code"], "mod.provider_missing");
        let dir = crate::support::shell_path(&dir);
        let expected = format!(
            "Run: watane-dev add <folder of a> --dir {dir}, then run: watane-dev install --json --dir {dir} --home {}",
            crate::support::shell_path(&home)
        );
        assert_eq!(value["errors"][0]["fix"], expected.as_str());
        assert_eq!(value["next"], expected.as_str());
    }
}

struct Host(std::process::Child);
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[test]
#[ignore = "slow: proves real home host without an app is refused before the pipeline"]
fn ac2_real_home_without_app() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    let home = tempfile::tempdir().unwrap();
    let mut child = Command::new(std::env::var_os("WATANE_BIN").expect("set WATANE_BIN"))
        .arg("--home")
        .arg(home.path())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let _host = Host(child);
    let mut line = String::new();
    BufReader::new(stdout).read_line(&mut line).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .current_dir(home.path())
        .args(["install", "--json", "--home"])
        .arg(home.path())
        .output()
        .unwrap();
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(
        value["errors"][0]["message"],
        format!(
            "the host of {} runs without the app",
            home.path().canonicalize().unwrap().display()
        )
    );
}

#[test]
fn ac2_no_host_next_preserves_explicit_wait_and_given_home() {
    let root = tempfile::tempdir().unwrap();
    for wait in ["17", "600"] {
        let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
            .current_dir(root.path())
            .args([
                "install",
                "--json",
                "--home",
                "missing-home",
                "--wait",
                wait,
            ])
            .output()
            .unwrap();
        let value: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(value["errors"][0]["code"], "env.host_not_running");
        assert_eq!(
            value["next"],
            format!(
                "watane-dev install --json --dir {} --home {} --wait {wait}",
                crate::support::shell_path(root.path().canonicalize().unwrap()),
                crate::support::shell_path(
                    root.path().canonicalize().unwrap().join("missing-home")
                )
            )
        );
    }
}

#[test]
fn ac2_no_host_next_quotes_home_for_the_shell() {
    let root = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .current_dir(root.path())
        .args(["install", "--json", "--home", "Alice's home"])
        .output()
        .unwrap();
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        value["errors"][0]["code"], "env.host_not_running",
        "{value}"
    );
    assert_eq!(
        value["next"],
        format!(
            "watane-dev install --json --dir {} --home {}",
            crate::support::shell_path(root.path().canonicalize().unwrap()),
            crate::support::shell_path(root.path().canonicalize().unwrap().join("Alice's home"))
        )
    );
}

#[test]
fn ac1_no_host_next_quotes_dir_for_the_shell() {
    let root = tempfile::tempdir().unwrap();
    let mod_dir = root.path().join("Alice's mod");
    std::fs::create_dir(&mod_dir).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .current_dir(root.path())
        .args(["install", "--json", "--home", "missing-home", "--dir"])
        .arg(&mod_dir)
        .output()
        .unwrap();
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        value["errors"][0]["code"], "env.host_not_running",
        "{value}"
    );
    assert_eq!(
        value["next"],
        format!(
            "watane-dev install --json --dir {} --home {}",
            crate::support::shell_path(mod_dir.canonicalize().unwrap()),
            crate::support::shell_path(root.path().canonicalize().unwrap().join("missing-home"))
        )
    );
}

#[cfg(unix)] // Uses a POSIX symlink fixture.
#[test]
fn ac1_install_next_matches_explicit_and_default_missing_symlink_home() {
    let root = tempfile::tempdir().unwrap();
    let alias = root.path().join("alias");
    std::os::unix::fs::symlink(root.path(), &alias).unwrap();
    for exists in [false, true] {
        let home = alias.join("home");
        if exists {
            std::fs::create_dir(&home).unwrap();
        }
        for explicit in [true, false] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_watane-dev"));
            command
                .args(["install", "--json", "--dir"])
                .arg(&alias)
                .env("WATANE_HOME", &home);
            if explicit {
                command.arg("--home").arg(&home);
            }
            let output = command.output().unwrap();
            let value: Value = serde_json::from_slice(&output.stdout).unwrap();
            let resolved = root.path().canonicalize().unwrap();
            assert_eq!(output.status.code(), Some(3), "{value}");
            assert_eq!(
                value["next"],
                format!(
                    "watane-dev install --json --dir {}{}",
                    crate::support::shell_path(&resolved),
                    if explicit {
                        format!(
                            " --home {}",
                            crate::support::shell_path(resolved.join("home"))
                        )
                    } else {
                        String::new()
                    }
                )
            );
            assert_eq!(value["dir"], serde_json::json!(resolved));
        }
    }
}

#[test]
fn ac2_missing_home_component_before_parent_is_environment_error() {
    let root = tempfile::tempdir().unwrap();
    for command in ["install", "publish", "search"] {
        let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
            .current_dir(root.path())
            .args([command, "--json", "--home", "x/../h"])
            .output()
            .unwrap();
        let value: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.code(), Some(3), "{value}");
        assert_eq!(value["errors"][0]["code"], "env.host_not_running");
        assert_eq!(
            value["errors"][0]["message"],
            "no watane app runs for the home x/../h (x does not exist)"
        );
        let again = match command {
            "search" => "watane-dev search --json --home <folder>".to_string(),
            _ => format!(
                "watane-dev {command} --json --dir {} --home <folder>",
                crate::support::shell_path(root.path().canonicalize().unwrap())
            ),
        };
        assert_eq!(
            value["errors"][0]["fix"],
            format!(
                "Pass --home the folder that the watane app uses (x does not exist), then run: {again}"
            )
        );
    }
}
