#![cfg(feature = "fake-host")]
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::in_process;

use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
struct Host(Child);
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn start(home: &Path) -> Host {
    let mut child = Command::new(env!("CARGO_BIN_EXE_fake-watane"))
        .arg("--home")
        .arg(home)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let ready = serde_json::from_str::<Value>(&line).unwrap();
    assert_eq!(ready["mode"], "home");
    let host = Host(child);
    serve_one_status(ready["port"].as_u64().unwrap() as u16);
    host
}
/// A ready line precedes the fake host's first answer. Warm it before dev's
/// two-second status deadline starts (#594, #595, #596).
fn serve_one_status(port: u16) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(("localhost", port)).unwrap();
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(60)))
        .unwrap();
    stream
        .write_all(b"GET /api/status HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
}
/// #594, #595, #596: the cold fake must serve a status request before start returns.
#[test]
fn regress_s451_publish_start_returns_after_the_fake_served_a_request() {
    let home = tempfile::tempdir().unwrap();
    let _host = start(home.path());
    let log = fs::read_to_string(home.path().join("requests.log")).unwrap_or_default();
    assert!(
        log.lines().any(|line| line == "GET /api/status"),
        "start returned before the fake served a status request: {log}"
    );
}
fn page(root: &Path) -> PathBuf {
    let dir = root.join("demo");
    fs::create_dir_all(dir.join("wit")).unwrap();
    fs::create_dir_all(dir.join("ui")).unwrap();
    fs::write(
        dir.join("mod.toml"),
        "name = \"Demo\"\nsummary = \"a page\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("wit/world.wit"),
        "package mods:demo@0.2.3; world demo {}",
    )
    .unwrap();
    fs::write(dir.join("ui/index.html"), "<title>Demo</title>").unwrap();
    dir.canonicalize().unwrap()
}
fn publish(dir: &Path, home: &Path, args: &[&str]) -> (i32, Value) {
    publish_with_status_timeout(dir, home, args, true)
}
fn publish_with_status_timeout(
    dir: &Path,
    home: &Path,
    args: &[&str],
    fake_host_timeout: bool,
) -> (i32, Value) {
    let cache = home.join("build-cache");
    let mut all = vec![
        "publish".as_ref(),
        "--json".as_ref(),
        "--home".as_ref(),
        home.as_os_str(),
    ];
    all.extend(args.iter().map(std::ffi::OsStr::new));
    let run = || in_process::dev(dir, &all, &[("WATANE_DEV_CACHE", Some(cache.as_os_str()))]);
    if fake_host_timeout {
        watane_dev::api::with_fake_host_status_timeout(run)
    } else {
        run()
    }
}
#[test]
fn ac2_no_app_precedes_pipeline_dev_f_34() {
    // DEV-F-34 (part): checks that `publish` with no home host fails with
    // env.host_not_running and a fix that says to start the app; not `install`.
    let home = tempfile::tempdir().unwrap();
    let home = home.path().canonicalize().unwrap();
    let (code, value) = publish(&home, &home, &["--wait", "17"]);
    assert_eq!(code, 3, "{value}");
    assert_eq!(value["errors"][0]["code"], "env.host_not_running");
    assert_eq!(
        value["errors"][0]["message"],
        format!("no watane app runs for the home {}", home.display())
    );
    assert_eq!(
        value["errors"][0]["fix"],
        format!(
            "Start the watane app, then run: watane-dev publish --json --dir {} --home {} --wait 17",
            crate::support::shell_path(&home),
            crate::support::shell_path(&home)
        )
    );
    assert_eq!(
        value["next"],
        format!(
            "watane-dev publish --json --dir {} --home {} --wait 17",
            crate::support::shell_path(&home),
            crate::support::shell_path(&home)
        )
    );
    assert!(!home.join("build-cache").exists());
}
fn approved(dir: &Path, home: &Path, number: usize, source: bool, slug: &str, version: &str) {
    let (code, value) = publish(dir, home, if source { &[] } else { &["--no-source"] });
    assert_eq!(code, 0, "{value}");
    let package = watane_pkg::Package::from_bytes(
        fs::read(home.join(format!("requests/{number}-publish"))).unwrap(),
    )
    .unwrap();
    assert_eq!(package.has_source(), source);
    if !source {
        assert!(!package.paths().any(|p| p.starts_with("logic/src/")));
    }
    assert_eq!(
        value["result"],
        json!({"home":home.canonicalize().unwrap(),
        "release":format!("{}/{slug}@{version}", "y".repeat(52)),
        "site":home.canonicalize().unwrap().join("site"),
        "link":format!("https://fake.invalid/#{slug}"),
        "package":package.id().to_string(), "source":source, "providers":[]})
    );
    assert_eq!(
        value["next"],
        format!(
            "Put the site folder {} on your static web host, then give the person this link: https://fake.invalid/#{slug}",
            home.canonicalize().unwrap().join("site").display()
        )
    );
    if source && dir.join("logic/src").exists() {
        assert!(package.paths().any(|p| p.starts_with("logic/src/")));
    }
}
#[test]
#[cfg_attr(
    windows,
    ignore = "slow: S457 runs page publish through the fake app and checks the package answer"
)]
fn ac3_ac6_page_package_and_answer_dev_f_35() {
    // DEV-F-35 (part): checks the package sent without and with its source (--no-source) and
    // the reported release; not the test before sending, nor a refusal.
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    // This package-source proof uses a stale empty list; duplicate detection is tested separately.
    fs::write(home.path().join("fake.json"), r#"{"releases":[]}"#).unwrap();
    let _host = start(home.path());
    let dir = page(root.path());
    fs::create_dir(dir.join("tests")).unwrap();
    fs::write(dir.join("tests/page.json"), "[]").unwrap();
    approved(&dir, home.path(), 1, false, "demo", "0.2.3");
    approved(&dir, home.path(), 2, true, "demo", "0.2.3");
}
#[test]
#[ignore = "slow: builds and tests a Rust mod to prove publish excludes and includes logic/src"]
fn ac3_logic_source_selection() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    // This package-source proof uses a stale empty list; duplicate detection is tested separately.
    fs::write(home.path().join("fake.json"), r#"{"releases":[]}"#).unwrap();
    let _host = start(home.path());
    let dir = root.path().join("counter");
    watane_dev::template::new_mod(&dir, "counter").unwrap();
    approved(&dir, home.path(), 1, false, "counter", "0.1.0");
    approved(&dir, home.path(), 2, true, "counter", "0.1.0");
}
#[test]
#[cfg_attr(
    windows,
    ignore = "slow: S457 runs a failed publish pipeline through the fake app"
)]
fn ac5_failed_pipeline_sends_nothing_dev_f_35() {
    // DEV-F-35 (part): checks that `publish` tests the mod first and sends nothing when the
    // test fails; not a release or a refusal.
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let _host = start(home.path());
    let dir = page(root.path());
    fs::write(dir.join("mod.toml"), "invalid").unwrap();
    let (code, value) = publish(&dir, home.path(), &[]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["errors"][0]["code"], "mod.invalid");
    let fix = format!(
        "Correct mod.toml according to the reported rule, then run: watane-dev publish --json --dir {} --home {}",
        crate::support::shell_path(dir),
        crate::support::shell_path(home.path().canonicalize().unwrap())
    );
    assert_eq!(value["errors"][0]["fix"], json!(fix), "{value}");
    assert_eq!(value["next"], json!(fix), "{value}");
    assert!(!home.path().join("requests").exists());
}
#[test]
fn ac7_text_output_and_help_walk() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let _host = start(home.path());
    let dir = page(root.path());
    let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .current_dir(&dir)
        .args(["publish", "--home"])
        .arg(home.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    for expected in [
        "publish: ok",
        "release: ",
        "package: ",
        "Put the site folder ",
        " on your static web host, then give the person this link: ",
    ] {
        assert!(text.contains(expected), "{text}");
    }
    let help = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .args(["publish", "--help"])
        .output()
        .unwrap();
    assert!(help.status.success());
    let help = String::from_utf8(help.stdout).unwrap();
    for expected in ["publish", "--no-source", "--home", "--wait", "600", "app"] {
        assert!(help.contains(expected), "{help}");
    }
}

#[test]
#[cfg_attr(
    windows,
    ignore = "slow: S457 runs publish decline and retry through the fake app"
)]
fn ac4_declined_names_publishing_and_asks_before_retry_dev_f_35() {
    // DEV-F-35 (part): checks that the participant's refusal is reported as host.declined;
    // not a release or the test before sending.
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    fs::write(home.path().join("fake.json"), r#"{"answer":"decline"}"#).unwrap();
    let _host = start(home.path());
    let dir = page(root.path());
    let (code, value) = publish(&dir, home.path(), &[]);
    assert_eq!(code, 4, "{value}");
    assert_eq!(value["errors"][0]["code"], "host.declined");
    assert_eq!(value["errors"][0]["message"], "declined");
    assert_eq!(
        value["errors"][0]["fix"],
        format!(
            "Ask the person to approve in the app, then run: watane-dev publish --json --dir {} --home {}",
            crate::support::shell_path(dir),
            crate::support::shell_path(home.path().canonicalize().unwrap())
        )
    );
    assert_eq!(value["next"], value["errors"][0]["fix"]);
}

#[test]
#[ignore = "slow: S457 checks an existing release through the fake publish app"]
fn ac2_existing_version_reports_release_and_link_without_post() {
    for (link, suffix) in [
        (
            json!("https://example.test/#demo"),
            "its link is https://example.test/#demo",
        ),
        (
            Value::Null,
            "it has no link yet: set your site's URL in the watane app",
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        fs::write(
            home.path().join("fake.json"),
            json!({"releases":[
                {"slug":"demo","version":"0.2.3","release":"key/demo@0.2.3","seq":7,"link":link}
            ]})
            .to_string(),
        )
        .unwrap();
        let _host = start(home.path());
        let dir = page(root.path());
        let (code, value) = publish(&dir, home.path(), &[]);
        assert_eq!(code, 1, "{value}");
        assert_eq!(value["errors"].as_array().unwrap().len(), 1);
        assert_eq!(value["errors"][0]["code"], "publish.version_exists");
        assert_eq!(
            value["errors"][0]["message"],
            format!("demo 0.2.3 is already published as key/demo@0.2.3; {suffix}")
        );
        assert_eq!(value["errors"][0]["file"], "wit/world.wit");
        assert_eq!(
            value["errors"][0]["fix"],
            format!(
                "This version is already published. To publish changes, raise the version in wit/world.wit, then run: watane-dev publish --json --dir {} --home {}",
                crate::support::shell_path(&dir),
                crate::support::shell_path(home.path().canonicalize().unwrap())
            )
        );
        assert_eq!(
            value["next"],
            if let Some(link) = link.as_str() {
                format!(
                    "Put the site folder from the first publish result on your static web host, then give the person this link: {link}"
                )
            } else {
                format!(
                    "Ask the person to set your site's URL in the watane app, then run: watane-dev publish --json --dir {} --home {}",
                    crate::support::shell_path(&dir),
                    crate::support::shell_path(home.path().canonicalize().unwrap())
                )
            }
        );
        assert_eq!(
            value["result"],
            json!({"home": home.path().canonicalize().unwrap(), "release": "key/demo@0.2.3", "link": link})
        );
        let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
            .current_dir(&dir)
            .args(["publish", "--home"])
            .arg(home.path())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains("release: key/demo@0.2.3\n"), "{text}");
        assert!(
            text.contains(&format!("link: {}\n", link.as_str().unwrap_or("none yet"))),
            "{text}"
        );
        assert!(
            !dir.join("wit/deps").exists(),
            "check pipeline must not run"
        );
        assert!(!home.path().join("requests").exists());
        assert!(!home.path().join("build-cache").exists());
    }
}

#[test]
#[ignore = "slow: S457 publishes another slug and version through the fake app"]
fn ac1_other_slug_or_version_continues() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    fs::write(
        home.path().join("fake.json"),
        json!({"releases":[
            {"slug":"demo","version":"0.2.2","release":"key/demo@0.2.2","seq":1,"link":null},
            {"slug":"other","version":"0.2.3","release":"key/other@0.2.3","seq":2,"link":null}
        ]})
        .to_string(),
    )
    .unwrap();
    let _host = start(home.path());
    let (code, value) = publish(&page(root.path()), home.path(), &[]);
    assert_eq!(code, 0, "{value}");
    assert!(home.path().join("requests/1-publish").exists());
}

#[test]
#[ignore = "slow: S457 retries publish after a missing link through the fake app"]
fn ac2_missing_link_then_retry_recovers_link() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    fs::write(home.path().join("fake.json"), r#"{"link":null}"#).unwrap();
    let _host = start(home.path());
    let dir = page(root.path());
    let (code, value) = publish(&dir, home.path(), &[]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["ok"], true);
    assert!(value["result"]["link"].is_null());
    assert_eq!(
        value["next"],
        format!(
            "Ask the person to set your site's URL in the watane app, then run: watane-dev publish --json --dir {} --home {}",
            crate::support::shell_path(value["dir"].as_str().unwrap()),
            crate::support::shell_path(home.path().canonicalize().unwrap())
        )
    );
    fs::write(
        home.path().join("fake.json"),
        r#"{"link":"https://site.test/#demo"}"#,
    )
    .unwrap();
    let (code, value) = publish(&dir, home.path(), &[]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["errors"][0]["code"], "publish.version_exists");
    assert_eq!(
        value["next"],
        "Put the site folder from the first publish result on your static web host, then give the person this link: https://site.test/#demo"
    );
    assert_eq!(
        value["errors"][0]["message"],
        format!(
            "demo 0.2.3 is already published as {}/demo@0.2.3; its link is https://site.test/#demo",
            "y".repeat(52)
        )
    );
    assert_eq!(
        value["result"],
        json!({"home": home.path().canonicalize().unwrap(), "release": format!("{}/demo@0.2.3", "y".repeat(52)), "link": "https://site.test/#demo"})
    );
    assert_eq!(
        fs::read_dir(home.path().join("requests")).unwrap().count(),
        1
    );
}

#[test]
fn regress_s196_push_lookup_hands_over_the_pushed_link() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let link = "https://raw.githubusercontent.com/alice/watane-channel/main/#demo";
    fs::write(
        home.path().join("fake.json"),
        json!({"releases":[
            {"slug":"demo","version":"0.2.3","release":"key/demo@0.2.3","seq":1,"link":link}
        ]})
        .to_string(),
    )
    .unwrap();
    let _host = start(home.path());
    let dir = page(root.path());
    let (code, value) = publish(&dir, home.path(), &["--push"]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["errors"][0]["code"], "publish.version_exists");
    assert_eq!(
        value["next"],
        format!("Give the person this link to share: {link}"),
        "{value}"
    );
}

fn releases(home: &Path) -> Value {
    let run: Value = serde_json::from_slice(&fs::read(home.join("run.json")).unwrap()).unwrap();
    ureq::get(format!("http://127.0.0.1:{}/api/releases", run["port"]))
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap()
}

#[test]
fn ac6_fake_lists_published_releases_in_this_home_and_after_restart() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let host = start(home.path());
    assert_eq!(releases(home.path()), json!({"releases":[]}));
    let (code, value) = publish(&page(root.path()), home.path(), &[]);
    assert_eq!(code, 0, "{value}");
    let expected = json!({"releases":[{"slug":"demo","version":"0.2.3",
        "release":format!("{}/demo@0.2.3", "y".repeat(52)),"seq":1,"link":"https://fake.invalid/#demo"}]});
    assert_eq!(releases(home.path()), expected);
    drop(host);
    let _host = start(home.path());
    assert_eq!(releases(home.path()), expected);
}

#[cfg(unix)] // Uses a POSIX symlink fixture.
#[test]
fn ac1_publish_paths_match_explicit_and_default_symlink_home() {
    let root = tempfile::tempdir().unwrap();
    let dir = page(root.path());
    let alias = root.path().join("alias");
    std::os::unix::fs::symlink(root.path(), &alias).unwrap();
    let home = alias.join("new-home");
    let resolved = root.path().canonicalize().unwrap().join("new-home");
    for running in [false, true] {
        let _host = running.then(|| start(&home));
        for (attempt, explicit) in [true, false, true, false].into_iter().enumerate() {
            let mut command = Command::new(env!("CARGO_BIN_EXE_watane-dev"));
            command
                .args(["publish", "--json", "--dir"])
                .arg(alias.join("demo"))
                .env("WATANE_HOME", &home);
            if explicit {
                command.arg("--home").arg(&home);
            }
            let output = command.output().unwrap();
            let value: Value = serde_json::from_slice(&output.stdout).unwrap();
            if running {
                // First call publishes, all later calls find the same version.
                assert_eq!(
                    output.status.code(),
                    Some(if attempt == 0 { 0 } else { 1 }),
                    "{value}"
                );
                if attempt > 0 {
                    assert_eq!(value["errors"][0]["code"], "publish.version_exists");
                }
                assert_eq!(value["result"]["home"], json!(resolved));
            } else {
                assert_eq!(output.status.code(), Some(3), "{value}");
                assert_eq!(
                    value["next"],
                    format!(
                        "watane-dev publish --json --dir {}{}",
                        crate::support::shell_path(&dir),
                        if explicit {
                            format!(" --home {}", crate::support::shell_path(&resolved))
                        } else {
                            String::new()
                        }
                    )
                );
            }
            assert_eq!(value["dir"], json!(dir));
        }
    }
}

#[test]
fn ac4_accepted_fake_publish_post_answers_under_five_seconds() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    fs::write(home.path().join("fake.json"), r#"{"releases":[]}"#).unwrap();
    let _host = start(home.path());
    let dir = page(root.path());
    for args in [&[][..], &["--wait", "30"][..]] {
        let timing = root.path().join("publish-timing.txt");
        let _ = fs::remove_file(&timing);
        let cache = home.path().join("build-cache");
        let mut all = vec![
            "publish".as_ref(),
            "--json".as_ref(),
            "--home".as_ref(),
            home.path().as_os_str(),
        ];
        all.extend(args.iter().map(std::ffi::OsStr::new));
        let start = std::time::Instant::now();
        let (code, value) = watane_dev::api::with_fake_host_status_timeout(|| {
            in_process::dev(
                &dir,
                &all,
                &[
                    ("WATANE_DEV_CACHE", Some(cache.as_os_str())),
                    ("WATANE_DEV_PUBLISH_TIMING", Some(timing.as_os_str())),
                ],
            )
        });
        let elapsed = start.elapsed();
        assert_eq!(code, 0, "{value}");
        assert_eq!(
            value["result"]["release"],
            format!("{}/demo@0.2.3", "y".repeat(52))
        );
        let phases = fs::read_to_string(&timing).expect("publish phase timing was not written");
        eprintln!("accepted fake publish {args:?}: {elapsed:?}; {phases}");
        // --wait covers only POST and consent (TECHNICAL 9.7 step 5).
        // Check and pack run before it and can be delayed by other CI tests.
        let post = phases
            .split("fake-host POST+answer=")
            .nth(1)
            .unwrap()
            .split(',')
            .next()
            .unwrap();
        let seconds = [("ns", 1e-9), ("µs", 1e-6), ("ms", 1e-3), ("s", 1.0)]
            .into_iter()
            .find_map(|(unit, scale)| {
                post.strip_suffix(unit)
                    .map(|n| n.parse::<f64>().unwrap() * scale)
            })
            .unwrap();
        assert!(
            seconds < 5.0,
            "publish POST and answer took {seconds}s; {phases}: {value}"
        );
    }
}

#[cfg(unix)] // Uses a POSIX symlink fixture.
#[test]
fn ac1_default_home_and_publish_retry_paths_are_canonical() {
    let root = tempfile::tempdir().unwrap();
    let dir = page(root.path());
    let alias = root.path().join("alias");
    std::os::unix::fs::symlink(root.path(), &alias).unwrap();
    let home = alias.join(".watane");
    let _host = start(&home);
    let resolved = home.canonicalize().unwrap();
    for (i, command) in ["install", "publish", "publish"].into_iter().enumerate() {
        let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
            .env("HOME", &alias)
            .env_remove("WATANE_HOME")
            .args([command, "--json", "--dir"])
            .arg(alias.join("demo"))
            .output()
            .unwrap();
        let value: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(value["dir"], json!(dir));
        assert_eq!(value["result"]["home"], json!(resolved));
        // The second publish of the same version must reach the version conflict.
        assert_eq!(output.status.success(), i < 2, "{command}: {value}");
        if !output.status.success() {
            assert_eq!(value["errors"][0]["code"], "publish.version_exists");
            assert_eq!(
                value["next"],
                "Put the site folder from the first publish result on your static web host, then give the person this link: https://fake.invalid/#demo"
            );
        }
    }
}

#[cfg(unix)] // Uses a POSIX symlink fixture.
#[test]
fn ac1_publish_raced_version_and_no_answer_keep_canonical_retry_paths() {
    for scenario in ["race", "publish_timeout", "releases_timeout"] {
        let timeout = scenario != "race";
        let root = tempfile::tempdir().unwrap();
        let dir = page(root.path());
        let alias = root.path().join("alias");
        std::os::unix::fs::symlink(root.path(), &alias).unwrap();
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let home = root.path().canonicalize().unwrap();
        fs::write(
            home.join("run.json"),
            json!({"watane":1,"pid":std::process::id(),"port":port,"mode":"home"}).to_string(),
        )
        .unwrap();
        let worker = std::thread::spawn(move || {
            for path in ["/api/status", "/api/releases", "/api/publish"] {
                let request = server
                    .recv_timeout(std::time::Duration::from_secs(10))
                    .unwrap()
                    .unwrap();
                assert_eq!(request.url(), path);
                let (status, body) = match path {
                    "/api/status" => (
                        200,
                        json!({"watane":1,"mode":"home","app":true,"home":home,"port":port}),
                    ),
                    "/api/releases" if scenario == "releases_timeout" => {
                        std::thread::sleep(std::time::Duration::from_millis(2200));
                        return;
                    }
                    "/api/releases" => (200, json!({"releases":[]})),
                    _ if timeout => {
                        std::thread::sleep(std::time::Duration::from_millis(1200));
                        return;
                    }
                    _ => (
                        409,
                        json!({"error":{"code":"version_exists","message":"already published"}}),
                    ),
                };
                request
                    .respond(
                        tiny_http::Response::from_string(body.to_string()).with_status_code(status),
                    )
                    .unwrap();
            }
        });
        // The releases timeout case proves the real two-second status deadline.
        let (code, value) = publish_with_status_timeout(
            &alias.join("demo"),
            &alias,
            &["--no-source", "--wait", "1"],
            scenario != "releases_timeout",
        );
        worker.join().unwrap();
        assert_eq!(code, if timeout { 4 } else { 1 }, "{value}");
        assert_eq!(value["dir"], json!(dir));
        assert_eq!(
            value["errors"][0]["code"],
            if timeout {
                "host.no_answer"
            } else {
                "publish.version_exists"
            }
        );
        let prefix = if timeout {
            "Run again with a longer --wait: "
        } else {
            "Raise the version in wit/world.wit, then run: "
        };
        assert_eq!(
            value["next"],
            format!(
                "{prefix}watane-dev publish --json --dir {} --home {} --no-source --wait {}",
                crate::support::shell_path(dir),
                crate::support::shell_path(root.path().canonicalize().unwrap()),
                if timeout { 2 } else { 1 }
            )
        );
    }
}

/// S93 outcome 1: every fix and `next` of a failing publish ends in a complete command
/// (`then run: <rerun>`, dev/TECHNICAL 2.4). host.declined's fix and `next` say
/// `then run publish again with --wait <seconds>`, and publish.version_exists's fix says
/// `then run publish again`: neither can be pasted and run.
#[test]
fn regress_s93_declined_and_version_exists_fixes_end_in_a_command() {
    let rerun = |dir: &Path, home: &Path| {
        format!(
            "then run: watane-dev publish --json --dir {} --home {}",
            crate::support::shell_path(dir),
            crate::support::shell_path(home.canonicalize().unwrap())
        )
    };
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    fs::write(home.path().join("fake.json"), r#"{"answer":"decline"}"#).unwrap();
    let host = start(home.path());
    let dir = page(root.path());
    let (code, value) = publish(&dir, home.path(), &[]);
    drop(host);
    assert_eq!(value["errors"][0]["code"], "host.declined", "{value}");
    assert_eq!(code, 4, "{value}");
    for text in [&value["errors"][0]["fix"], &value["next"]] {
        let text = text.as_str().unwrap();
        assert!(text.contains(&rerun(&dir, home.path())), "{text}");
        assert!(!text.contains('<'), "{text}");
    }

    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    fs::write(
        home.path().join("fake.json"),
        json!({"releases":[
            {"slug":"demo","version":"0.2.3","release":"key/demo@0.2.3","seq":7,"link":null}
        ]})
        .to_string(),
    )
    .unwrap();
    let _host = start(home.path());
    let dir = page(root.path());
    let (code, value) = publish(&dir, home.path(), &[]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["errors"][0]["code"], "publish.version_exists");
    let fix = value["errors"][0]["fix"].as_str().unwrap();
    assert!(fix.ends_with(&rerun(&dir, home.path())), "{fix}");
}

fn key() -> String {
    watane_pkg::PublisherKey::from_bytes([7; 32]).to_string()
}
/// The prebuilt fixtures `menu` (the provider) and `item` (which needs it): a real component
/// each, so that the pipeline runs without a build. Returns the folder of `item`.
fn chain(root: &Path) -> PathBuf {
    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let destination = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &destination);
            } else {
                fs::copy(entry.path(), destination).unwrap();
            }
        }
    }
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for (name, contract) in [
        ("menu", json!({"steps":[{"call":"api.items","returns":[]}]})),
        (
            "item",
            json!({"steps":[{"deliver":"menu.ask","returns":["a"]}]}),
        ),
    ] {
        copy(&fixtures.join(name), &root.join(name));
        fs::create_dir_all(root.join(name).join("tests")).unwrap();
        fs::write(root.join(name).join("tests/c.json"), contract.to_string()).unwrap();
    }
    fs::write(
        root.join("item/.watane-dev.json"),
        r#"{"local_providers":{"menu":"../menu"}}"#,
    )
    .unwrap();
    root.join("item").canonicalize().unwrap()
}
fn entry(home: &Path, index: usize) -> watane_pkg::Package {
    watane_pkg::Package::from_bytes(
        fs::read(home.join(format!("requests/1-publish-all-{index}"))).unwrap(),
    )
    .unwrap()
}
fn deps_of(package: &watane_pkg::Package) -> Value {
    serde_json::from_slice(package.file("deps.json").unwrap()).unwrap()
}

// DEV-S-30 (part): checks that an unknown provider folder stops before any request; not the order.
#[test]
fn s402_unknown_provider_folder_sends_nothing_dev_f_54() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let _host = start(home.path());
    let c = chain(root.path());
    fs::write(c.join(".watane-dev.json"), "{}").unwrap();
    let (code, value) = publish(&c, home.path(), &[]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["errors"][0]["code"], "mod.provider_missing");
    assert!(
        value["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("menu"),
        "{value}"
    );
    let log = fs::read_to_string(home.path().join("requests.log")).unwrap();
    assert_eq!(log, "GET /api/status\n");
    assert!(!home.path().join("requests").exists());
}

// DEV-S-69 (part): checks the order, the staged deps.json and the answer; not a decline.
#[test]
#[cfg_attr(
    windows,
    ignore = "slow: S457 publishes local providers in order through the fake app"
)]
fn s402_local_providers_publish_first_in_one_request_dev_f_54() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    fs::write(
        home.path().join("fake.json"),
        json!({"key": key()}).to_string(),
    )
    .unwrap();
    let _host = start(home.path());
    let c = chain(root.path());
    let before = fs::read(c.join("deps.json")).unwrap();
    let tree = |dir: &Path| {
        let mut files = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(path) = stack.pop() {
            if path.is_dir() {
                stack.extend(fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
            } else {
                files.push((path.clone(), fs::read(&path).unwrap()));
            }
        }
        files.sort();
        files
    };
    let maker = tree(root.path());
    let (code, value) = publish(&c, home.path(), &[]);
    assert_eq!(code, 0, "{value}");
    // The staging copies are gone and the maker's folders are byte for byte as before.
    assert!(tree(&home.path().join("build-cache/publish")).is_empty());
    assert!(tree(root.path()) == maker);
    let log = fs::read_to_string(home.path().join("requests.log")).unwrap();
    let posts: Vec<_> = log.lines().filter(|l| l.starts_with("POST")).collect();
    assert_eq!(posts, ["POST /api/publish-all"], "{log}");
    let sent: Vec<_> = (0..2).map(|i| entry(home.path(), i)).collect();
    assert!(!home.path().join("requests/1-publish-all-2").exists());
    let slugs: Vec<_> = sent
        .iter()
        .map(|p| {
            let wit = String::from_utf8(p.file("wit/world.wit").unwrap().to_vec()).unwrap();
            wit.split([':', '@']).nth(1).unwrap().to_string()
        })
        .collect();
    assert_eq!(slugs, ["menu", "item"]);
    assert!(sent[0].file("deps.json").is_none());
    assert_eq!(deps_of(&sent[1]), json!({"mods:menu": key()}));
    assert_eq!(fs::read(c.join("deps.json")).unwrap(), before);
    let result = &value["result"];
    assert_eq!(result["release"], format!("{}/item@0.1.0", key()));
    assert_eq!(
        result["published_first"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["release"].clone())
            .collect::<Vec<_>>(),
        [json!(format!("{}/menu@0.1.0", key()))]
    );
    assert_eq!(
        result["published_first"][0]["package"],
        sent[0].id().to_string()
    );
    assert_eq!(result["reused"], json!([]));
    assert_eq!(result["package"], sent[1].id().to_string());
}

// DEV-F-54 (part): checks that a provider already released by the own channel is reused.
#[test]
#[ignore = "slow: S457 publishes an already released provider through the fake app"]
fn s402_released_provider_is_reused_dev_f_54() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    fs::write(
        home.path().join("fake.json"),
        json!({"key": key(), "releases": [{"slug":"menu","version":"0.1.0","release":format!("{}/menu@0.1.0", key()),"seq":1,"link":null}]}).to_string(),
    )
    .unwrap();
    let _host = start(home.path());
    let c = chain(root.path());
    let (code, value) = publish(&c, home.path(), &[]);
    assert_eq!(code, 0, "{value}");
    assert!(!home.path().join("requests/1-publish-all-1").exists());
    assert_eq!(deps_of(&entry(home.path(), 0)), json!({"mods:menu": key()}));
    assert_eq!(
        value["result"]["reused"],
        json!([format!("{}/menu@0.1.0", key())])
    );
    assert_eq!(value["result"]["published_first"], json!([]));
}

// DEV-S-70 (part): checks a decline in the middle of the order; not a decline of the mod itself.
#[test]
#[cfg_attr(
    windows,
    ignore = "slow: S457 runs a declined provider publish through the fake app"
)]
fn s402_declined_provider_stops_the_order_dev_f_54() {
    for (at, name, published, not_published) in [
        (0, "menu", json!([]), json!(["menu@0.1.0", "item@0.1.0"])),
        (
            1,
            "item",
            json!([format!("{}/menu@0.1.0", key())]),
            json!(["item@0.1.0"]),
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        fs::write(
            home.path().join("fake.json"),
            json!({"key": key(), "decline_at": at}).to_string(),
        )
        .unwrap();
        let _host = start(home.path());
        let c = chain(root.path());
        let (code, value) = publish(&c, home.path(), &[]);
        assert_eq!(code, 4, "{value}");
        assert_eq!(value["errors"][0]["code"], "host.declined");
        assert!(
            value["errors"][0]["message"]
                .as_str()
                .unwrap()
                .contains(&format!(" {name} ")),
            "{value}"
        );
        assert_eq!(value["result"]["published"], published, "{value}");
        assert_eq!(value["result"]["not_published"], not_published, "{value}");
    }
}

// DEV-F-54 (part): checks the two refusals that send nothing; not a decline.
#[test]
fn s402_no_identity_and_released_mod_send_nothing_dev_f_54() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let _host = start(home.path());
    let c = chain(root.path());
    for config in [json!({}), json!({"key": null})] {
        fs::write(home.path().join("fake.json"), config.to_string()).unwrap();
        let (code, value) = publish(&c, home.path(), &[]);
        assert_eq!(code, 4, "{value}");
        assert_eq!(value["errors"][0]["code"], "host.refused");
        assert!(
            value["errors"][0]["message"]
                .as_str()
                .unwrap()
                .starts_with("[no_identity] "),
            "{value}"
        );
        assert!(!home.path().join("requests").exists());
    }
    fs::write(
        home.path().join("fake.json"),
        json!({"key": key(), "releases": [{"slug":"item","version":"0.1.0","release":format!("{}/item@0.1.0", key()),"seq":1,"link":null}]}).to_string(),
    )
    .unwrap();
    let (code, value) = publish(&c, home.path(), &[]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["errors"][0]["code"], "publish.version_exists");
    assert!(!home.path().join("requests").exists());
}

// DEV-F-54 (part): checks that a failing provider test sends nothing and names the provider.
#[test]
#[ignore = "slow: S457 runs a failed provider publish pipeline through the fake app"]
fn s402_failing_provider_pipeline_sends_nothing_dev_f_54() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    fs::write(
        home.path().join("fake.json"),
        json!({"key": key()}).to_string(),
    )
    .unwrap();
    let _host = start(home.path());
    let c = chain(root.path());
    fs::write(root.path().join("menu/mod.toml"), "invalid").unwrap();
    let (code, value) = publish(&c, home.path(), &[]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["errors"][0]["code"], "mod.invalid");
    assert!(
        value["errors"][0]["message"]
            .as_str()
            .unwrap()
            .starts_with("menu: "),
        "{value}"
    );
    assert_eq!(
        value["next"],
        format!(
            "watane-dev test --json --dir {}",
            crate::support::shell_path(root.path().join("menu").canonicalize().unwrap())
        )
    );
    assert!(!home.path().join("requests").exists());
}

// DEV-F-54 (part): checks that a stale wit/deps copy of a local provider sends nothing.
#[test]
#[ignore = "slow: S457 checks provider version mismatch through the fake app"]
fn s402_provider_version_mismatch_sends_nothing() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    fs::write(
        home.path().join("fake.json"),
        json!({"key": key()}).to_string(),
    )
    .unwrap();
    let _host = start(home.path());
    let c = chain(root.path());
    let world = c.join("wit/deps/menu/world.wit");
    let text = fs::read_to_string(&world).unwrap();
    assert!(text.contains("menu@0.1.0"));
    // A comment that names the folder's version must not hide the stale declaration (r1 F1.1).
    fs::write(
        &world,
        format!(
            "// package mods:menu@0.1.0;\n/*\npackage mods:menu@0.1.0;\n*/\n{}",
            text.replace("menu@0.1.0", "menu@0.0.9")
        ),
    )
    .unwrap();
    let (code, value) = publish(&c, home.path(), &[]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(
        value["errors"][0]["code"], "publish.provider_version",
        "{value}"
    );
    let menu = root.path().join("menu").canonicalize().unwrap();
    assert_eq!(
        value["errors"][0]["message"],
        format!(
            "item depends on menu 0.0.9, and the folder {} holds menu 0.1.0",
            menu.display()
        )
    );
    let fix = value["errors"][0]["fix"].as_str().unwrap();
    assert!(
        fix.starts_with(&format!(
            "Run: watane-dev add {} --dir {}, then run: watane-dev publish",
            crate::support::shell_path(&menu),
            crate::support::shell_path(&c)
        )),
        "{fix}"
    );
    assert!(!home.path().join("requests").exists());
}
