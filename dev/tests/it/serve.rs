#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::support;
use serde_json::Value;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
struct Mod {
    temp: tempfile::TempDir,
    dir: PathBuf,
    host: PathBuf,
    cache: PathBuf,
}
impl Mod {
    fn new(real: bool) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("hello");
        let host = if real {
            std::env::var_os("WATANE_BIN")
                .expect("set WATANE_BIN")
                .into()
        } else {
            temp.path().join("missing")
        };
        let cache = if real {
            support::cache().to_path_buf()
        } else {
            temp.path().join("cache")
        };
        fs::create_dir_all(&cache).unwrap();
        let m = Self {
            temp,
            dir,
            host,
            cache,
        };
        assert_eq!(m.run(&["new", "hello", "--json"]).0, 0);
        m
    }
    fn run(&self, args: &[&str]) -> (i32, Value) {
        let o = self.output(args);
        (
            o.status.code().unwrap(),
            serde_json::from_slice(&o.stdout).unwrap(),
        )
    }
    fn output(&self, args: &[&str]) -> std::process::Output {
        let cwd = if self.dir.exists() {
            &self.dir
        } else {
            self.temp.path()
        };
        Command::new(env!("CARGO_BIN_EXE_watane-dev"))
            .current_dir(cwd)
            .env("WATANE_DEV_CACHE", &self.cache)
            .env("WATANE_BIN", &self.host)
            .args(args)
            .output()
            .unwrap()
    }
    fn serve(&self) -> Value {
        let (c, v) = self.run(&["serve", "--json"]);
        assert_eq!(c, 0, "{v}");
        v["result"].clone()
    }
}
impl Drop for Mod {
    fn drop(&mut self) {
        if self.dir.exists() {
            let _ = self.run(&["serve", "--stop", "--json"]);
        }
    }
}
fn legacy(dir: &std::path::Path) {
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
fn port(v: &Value) -> u16 {
    v["api"]
        .as_str()
        .unwrap()
        .split(':')
        .nth(2)
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .parse()
        .unwrap()
}
fn get(v: &Value, path: &str) -> (String, Vec<u8>) {
    let mut s = TcpStream::connect(("127.0.0.1", port(v))).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    write!(
        s,
        "GET /{path} HTTP/1.1\r\nHost: hello.localhost:{}\r\nConnection: close\r\n\r\n",
        port(v)
    )
    .unwrap();
    let mut bytes = Vec::new();
    s.read_to_end(&mut bytes).unwrap();
    let split = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    (
        String::from_utf8(bytes[..split].to_vec()).unwrap(),
        bytes[split + 4..].to_vec(),
    )
}
#[test]
#[ignore = "slow: needs WATANE_BIN; preview life cycle: ac4 real preview serves page and csp"]
fn ac4_real_preview_serves_page_and_csp_dev_f_25() {
    // DEV-F-25 (part): checks that `serve` starts `watane` on a preview home in dev's cache,
    // that the mod's page is served at the reported address, and the reported toolset address
    // and token; not that the mod and its local providers are tested first, nor that local
    // providers are installed.
    let m = Mod::new(true);
    let v = m.serve();
    assert_eq!(v["reused"], false);
    assert_eq!(
        v["mcp"]["url"],
        format!("http://localhost:{}/mcp/preview", port(&v))
    );
    assert_eq!(v["mcp"]["toolset"], "preview");
    assert!(v["mcp"]["token"].as_str().unwrap().starts_with("wt_"));
    let hash = blake3::hash(m.dir.canonicalize().unwrap().to_str().unwrap().as_bytes()).to_hex();
    let folder = m
        .cache
        .canonicalize()
        .unwrap()
        .join(format!("previews/hello-{}/", &hash[..8]));
    assert_eq!(v["home"], folder.join("home").to_str().unwrap());
    assert_eq!(v["log"], folder.join("watane.log").to_str().unwrap());
    assert_eq!(
        v["pages"][0]["url"],
        format!("http://hello.localhost:{}/", port(&v))
    );
    let (headers, body) = get(&v, "");
    assert!(headers.starts_with("HTTP/1.1 200"));
    assert_eq!(body, fs::read(m.dir.join("ui/index.html")).unwrap());
    let csp = format!(
        "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; media-src 'self' blob:; connect-src 'self' ws://hello.localhost:{}; worker-src 'self'; manifest-src 'self'; form-action 'self'; base-uri 'none'; frame-src 'none'; frame-ancestors 'none'; object-src 'none'",
        port(&v)
    );
    let line = headers
        .lines()
        .find(|l| l.to_lowercase().starts_with("content-security-policy:"))
        .unwrap_or_else(|| panic!("no CSP header in:\n{headers}"));
    assert_eq!(
        line.split_once(':').unwrap().1.trim(),
        csp,
        "headers:\n{headers}"
    );
    let html = String::from_utf8(body).unwrap();
    assert!(html.contains("<script src=\"app.js\"></script>"));
    assert!(html.contains("<script src=\"/watane.js\"></script>"));
    assert_eq!(html.matches("<script").count(), 2);
    assert_eq!(
        get(&v, "app.js").1,
        fs::read(m.dir.join("ui/app.js")).unwrap()
    );
}
#[test]
#[ignore = "slow: needs WATANE_BIN; preview life cycle: ac5 serve reuses preview and updates page"]
fn ac5_serve_reuses_preview_and_updates_page_dev_f_27() {
    // DEV-F-27 (part): checks that a second `serve` reuses the running preview on the same
    // port and serves the edited page; not that the preview's data is kept.

    let m = Mod::new(true);
    let first = m.serve();
    fs::write(
        m.dir.join("ui/index.html"),
        b"<!doctype html><h1>Edited</h1>",
    )
    .unwrap();
    let second = m.serve();
    assert_eq!(second["reused"], true);
    assert_eq!(port(&first), port(&second));
    assert_eq!(get(&second, "").1, b"<!doctype html><h1>Edited</h1>");
}
#[test]
#[ignore = "slow: needs WATANE_BIN; preview life cycle: ac6 stop closes port and removes preview"]
fn ac6_stop_closes_port_and_removes_preview_dev_f_28() {
    let m = Mod::new(true);
    let v = m.serve();
    let (c, stopped) = m.run(&["serve", "--stop", "--json"]);
    assert_eq!(c, 0);
    assert_eq!(
        stopped["next"],
        "The preview and its data are gone. To start a new one, run: watane-dev serve --json"
    );
    assert_eq!(
        stopped["result"],
        serde_json::json!({"stopped":true,"home":v["home"]})
    );
    TcpStream::connect(("127.0.0.1", port(&v))).unwrap_err();
    assert!(
        !PathBuf::from(v["home"].as_str().unwrap())
            .parent()
            .unwrap()
            .exists()
    );
    let (c, v) = m.run(&["serve", "--stop", "--json"]);
    assert_eq!(c, 0);
    assert_eq!(v["result"]["stopped"], false);
}
#[test]
#[ignore = "slow: needs WATANE_BIN; preview life cycle: the preview holds nothing of the participant's home"]
fn preview_home_holds_nothing_of_the_participants_home_dev_f_26() {
    // DEV-F-26 (part): checks that the preview home is dev's own folder in its cache, that the
    // participant's home (WATANE_HOME) is left as it was and one complete marker string,
    // written to two of its files, is found in no file of the preview folder, and that the
    // declared storage grant works; not that no other byte of the participant's home reaches
    // the preview folder, nor that an undeclared grant is refused.
    fn files(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files(root, &path, out);
            } else {
                out.push(path.strip_prefix(root).unwrap().display().to_string());
            }
        }
    }
    let m = Mod::new(true);
    let participant = m.temp.path().join("participant");
    fs::create_dir_all(participant.join("data")).unwrap();
    let marker = b"S371-participant-bytes-never-in-a-preview-5521";
    fs::write(participant.join("identity.key"), marker).unwrap();
    fs::write(participant.join("data/notes.json"), marker).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .current_dir(&m.dir)
        .env("WATANE_DEV_CACHE", &m.cache)
        .env("WATANE_BIN", &m.host)
        .env("WATANE_HOME", &participant)
        .args(["serve", "--json"])
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{v}");
    let v = &v["result"];
    let hash = blake3::hash(m.dir.canonicalize().unwrap().to_str().unwrap().as_bytes()).to_hex();
    let folder = m
        .cache
        .canonicalize()
        .unwrap()
        .join(format!("previews/hello-{}", &hash[..8]));
    assert_eq!(v["home"], folder.join("home").to_str().unwrap());
    let mut listed = Vec::new();
    files(&participant, &participant, &mut listed);
    listed.sort();
    assert_eq!(listed, ["data/notes.json", "identity.key"]);
    assert_eq!(fs::read(participant.join("identity.key")).unwrap(), marker);
    assert_eq!(
        fs::read(participant.join("data/notes.json")).unwrap(),
        marker
    );
    let mut previewed = Vec::new();
    files(&folder, &folder, &mut previewed);
    assert!(!previewed.is_empty());
    for file in previewed {
        let path = folder.join(&file);
        if !path.is_file() {
            continue;
        }
        let bytes = fs::read(&path).unwrap();
        assert!(
            !bytes.windows(marker.len()).any(|w| w == marker),
            "{file} holds the participant's bytes"
        );
    }
    assert_eq!(call(v, "api.add"), serde_json::json!({"value":1}));
}
#[test]
fn ac7b_missing_host_has_environment_error_and_doctor_next_dev_f_29() {
    // DEV-F-29 (part): checks that a missing `watane` is reported as env.watane_missing with
    // its fix; not a preview that does not start, nor the end of its log.

    let m = Mod::new(false);
    fs::remove_dir_all(m.dir.join("logic")).unwrap();
    fs::write(
        m.dir.join("wit/world.wit"),
        "package mods:hello@0.1.0;\nworld hello {}\n",
    )
    .unwrap();

    let (c, v) = m.run(&["serve", "--json"]);
    assert_eq!(c, 3);
    assert_eq!(v["errors"][0]["code"], "env.watane_missing");
    assert_eq!(
        v["errors"][0]["fix"],
        "Install watane, or set WATANE_BIN to the program"
    );
    // The tests passed, so `next` must not send the agent back to them.
    assert_eq!(v["next"], "watane-dev doctor --json", "{v}");
}
#[test]
fn stop_with_unreadable_run_json_is_not_running() {
    let m = Mod::new(false);
    let hash = blake3::hash(m.dir.canonicalize().unwrap().to_str().unwrap().as_bytes()).to_hex();
    let folder = m
        .cache
        .canonicalize()
        .unwrap()
        .join(format!("previews/hello-{}", &hash[..8]));
    fs::create_dir_all(folder.join("home")).unwrap();
    fs::write(folder.join("home/run.json"), "not json").unwrap();
    let (c, v) = m.run(&["serve", "--stop", "--json"]);
    assert_eq!(c, 0, "{v}");
    assert_eq!(v["result"]["stopped"], false);
    assert!(!folder.exists());
}

#[test]
#[ignore = "slow: needs WATANE_BIN; preview life cycle: ac6 stop works after mod files are broken"]
fn ac6_stop_works_after_mod_files_are_broken() {
    for file in ["mod.toml", "wit/world.wit"] {
        let m = Mod::new(true);
        let preview = m.serve();
        let original = fs::read(m.dir.join(file)).unwrap();
        fs::write(m.dir.join(file), "broken [").unwrap();
        let (code, value) = m.run(&["serve", "--stop", "--json"]);
        // Restore for cleanup even if this regression assertion fails.
        fs::write(m.dir.join(file), original).unwrap();
        assert_eq!(code, 0, "{value}");
        assert_eq!(
            value["result"],
            serde_json::json!({"stopped":true,"home":preview["home"]})
        );
        TcpStream::connect(("127.0.0.1", port(&preview))).unwrap_err();
        assert!(
            !PathBuf::from(preview["home"].as_str().unwrap())
                .parent()
                .unwrap()
                .exists()
        );
    }
}

#[test]
fn ac6_stop_finishes_when_process_exits_with_run_json_left() {
    use std::net::TcpListener;
    use std::process::Stdio;
    use std::time::Instant;
    let m = Mod::new(false);
    let hash = blake3::hash(m.dir.canonicalize().unwrap().as_os_str().as_encoded_bytes()).to_hex();
    let folder = m
        .cache
        .canonicalize()
        .unwrap()
        .join(format!("previews/hello-{}", &hash[..8]));
    let home = folder.join("home");
    fs::create_dir_all(&home).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut child = Command::new("/bin/sleep")
        .arg("30")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    fs::write(
        home.join("run.json"),
        serde_json::to_vec(
            &serde_json::json!({"watane":1,"pid":child.id(),"port":port,"mode":"preview"}),
        )
        .unwrap(),
    )
    .unwrap();
    let reaper = std::thread::spawn(move || child.wait().unwrap());
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte).unwrap();
            request.push(byte[0]);
        }
        assert!(request.starts_with(b"GET /api/status "));
        let body =
            serde_json::json!({"watane":1,"mode":"preview","home":home,"port":port,"app":false})
                .to_string();
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
    });
    let started = Instant::now();
    let (code, value) = m.run(&["serve", "--stop", "--json"]);
    server.join().unwrap();
    reaper.join().unwrap();
    assert_eq!(code, 0, "{value}");
    assert_eq!(
        value["next"],
        "The preview and its data are gone. To start a new one, run: watane-dev serve --json"
    );
    // Hang guard only: waiting out the 10 s stop deadline already fails `code == 0`.
    assert!(started.elapsed() < Duration::from_secs(30));
    assert_eq!(value["result"]["stopped"], true);
    assert!(!folder.exists());
}

#[test]
fn stop_works_after_mod_folder_is_deleted() {
    let m = Mod::new(false);
    let dir = m.dir.canonicalize().unwrap();
    let hash = blake3::hash(dir.as_os_str().as_encoded_bytes()).to_hex();
    let folder = m
        .cache
        .canonicalize()
        .unwrap()
        .join(format!("previews/hello-{}", &hash[..8]));
    fs::create_dir_all(folder.join("home")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    let (code, value) = m.run(&["--dir", dir.to_str().unwrap(), "serve", "--stop", "--json"]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["result"]["stopped"], false);
    assert!(!folder.exists());
}

fn call(v: &Value, function: &str) -> Value {
    let page = v["pages"][0]["url"].as_str().unwrap();
    let origin = page.trim_end_matches('/');
    let authority = origin.strip_prefix("http://").unwrap();
    let body = serde_json::json!({"fn": function, "args": null}).to_string();
    let mut stream = TcpStream::connect(("127.0.0.1", port(v))).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(stream, "POST /call HTTP/1.1\r\nHost: {authority}\r\nOrigin: {origin}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    let split = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let headers = String::from_utf8_lossy(&bytes[..split]);
    assert!(
        headers.starts_with("HTTP/1.1 200"),
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    serde_json::from_slice(&bytes[split + 4..]).unwrap()
}

#[test]
#[ignore = "slow: needs WATANE_BIN; preview life cycle: ac9 real counter page calls logic"]
fn ac9_real_counter_page_calls_logic() {
    let m = Mod::new(true);
    let first = m.serve();
    let html = String::from_utf8(get(&first, "").1).unwrap();
    assert!(html.contains("<script src=\"/watane.js\"></script>"));
    assert!(html.contains("<script src=\"app.js\"></script>"));
    assert_eq!(call(&first, "api.add"), serde_json::json!({"value":1}));
    assert_eq!(call(&first, "api.add"), serde_json::json!({"value":2}));
    assert_eq!(call(&first, "api.get"), serde_json::json!({"value":2}));
    let second = m.serve();
    assert_eq!(second["reused"], true);
    assert_eq!(call(&second, "api.get"), serde_json::json!({"value":2}));
}

fn edited_counter() -> (Mod, Value, Vec<u8>) {
    let m = Mod::new(true);
    let first = m.serve();
    assert_eq!(call(&first, "api.add"), serde_json::json!({"value": 1}));
    assert_eq!(call(&first, "api.add"), serde_json::json!({"value": 2}));

    let logic = m.dir.join("logic/src/lib.rs");
    let source = fs::read_to_string(&logic).unwrap();
    assert_eq!(source.matches("count.saturating_add(1)").count(), 1);
    fs::write(
        &logic,
        source.replace("count.saturating_add(1)", "count.saturating_add(10)"),
    )
    .unwrap();
    // As a maker would, update the unit and contract tests to the new logic.
    let source = fs::read_to_string(&logic).unwrap();
    assert_eq!(source.matches("assert_eq!(next(0), 1);").count(), 1);
    fs::write(
        &logic,
        source.replace("assert_eq!(next(0), 1);", "assert_eq!(next(0), 10);"),
    )
    .unwrap();
    fs::write(
        m.dir.join("tests/counter.json"),
        r#"{"steps":[{"call":"api.get","returns":0},{"call":"api.add","returns":10},{"call":"api.add","returns":20}]}"#,
    )
    .unwrap();
    let html = fs::read_to_string(m.dir.join("ui/index.html")).unwrap();
    assert!(html.contains("<h1>Hello</h1>"));
    let edited = html
        .replace("<h1>Hello</h1>", "<h1>Add ten</h1>")
        .into_bytes();
    fs::write(m.dir.join("ui/index.html"), &edited).unwrap();

    let second = m.serve();
    assert_eq!(second["reused"], true);
    assert_eq!(second["api"], first["api"]);
    assert_eq!(second["home"], first["home"]);
    assert_eq!(second["pages"][0]["local"], first["pages"][0]["local"]);
    let (headers, body) = get(&second, "");
    assert!(headers.starts_with("HTTP/1.1 200"));
    assert_eq!(body, edited);
    assert_eq!(call(&second, "api.get"), serde_json::json!({"value": 2}));
    assert_eq!(call(&second, "api.add"), serde_json::json!({"value": 12}));
    (m, second, edited)
}

#[test]
#[ignore = "slow: needs WATANE_BIN; preview life cycle: ac2 edit keeps data and updates logic and page"]
fn ac2_edit_keeps_data_and_updates_logic_and_page_dev_f_27() {
    let (_m, _, _) = edited_counter();
}

#[test]
#[ignore = "slow: needs WATANE_BIN; preview life cycle: ac3 broken build leaves running revision and count"]
fn ac3_broken_build_leaves_running_revision_and_count() {
    let (m, preview, previous_html) = edited_counter();
    fs::write(m.dir.join("logic/src/lib.rs"), "fn broken( {").unwrap();
    fs::write(m.dir.join("ui/index.html"), "<h1>Unbuilt revision</h1>").unwrap();
    let (code, value) = m.run(&["serve", "--json"]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["ok"], false);
    assert_eq!(value["errors"][0]["code"], "build.compile");
    let (headers, body) = get(&preview, "");
    assert!(headers.starts_with("HTTP/1.1 200"));
    assert_eq!(body, previous_html);
    assert_eq!(call(&preview, "api.get"), serde_json::json!({"value": 12}));
}

#[test]
#[ignore = "slow: needs WATANE_BIN; preview life cycle: ac8 failed contract keeps running preview bytes"]
fn ac8_failed_contract_keeps_running_preview_bytes() {
    let m = Mod::new(true);
    let preview = m.serve();
    let old_bytes = fs::read(m.dir.join("ui/index.html")).unwrap();
    fs::write(m.dir.join("ui/index.html"), "<h1>Rejected revision</h1>").unwrap();
    fs::write(
        m.dir.join("tests/counter.json"),
        r#"{"steps":[{"call":"api.add","returns":2}]}"#,
    )
    .unwrap();
    let (code, v) = m.run(&["serve", "--json"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["errors"][0]["code"], "test.contract");
    assert_eq!(get(&preview, "").1, old_bytes);
    fs::remove_file(m.dir.join("tests/counter.json")).unwrap();
    let (code, v) = m.run(&["serve", "--json"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["errors"][0]["code"], "mod.no_contract_tests");
    assert_eq!(get(&preview, "").1, old_bytes);
}

#[test]
#[ignore = "slow: full serve pipeline forwards failed contract to test"]
fn ac3_failed_contract_reports_test_next() {
    let mut m = Mod::new(false);
    m.cache = support::cache().to_path_buf();
    fs::write(
        m.dir.join("tests/counter.json"),
        r#"{"steps":[{"call":"api.add","returns":2}]}"#,
    )
    .unwrap();
    let (code, v) = m.run(&["serve", "--json"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["errors"][0]["code"], "test.contract");
    assert_eq!(
        v["next"],
        "Fix tests/counter.json step 1 (api.add), then run: watane-dev serve --json"
    );
}

#[test]
#[ignore = "slow: failed serve keeps a provider's uncovered warning"]
fn regress_s419_failed_serve_keeps_provider_uncovered_warning() {
    let mut m = Mod::new(false);
    legacy(&m.dir);
    m.cache = support::cache().to_path_buf();
    let provider = m.temp.path().join("provider");
    watane_dev::template::new_mod(&provider, "provider").unwrap();
    legacy(&provider);
    watane_dev::deps::add_local(&m.dir, &provider).unwrap();
    let world = m.dir.join("wit/world.wit");
    fs::write(
        &world,
        fs::read_to_string(&world).unwrap().replace(
            "world hello {",
            "world hello {\n  import mods:provider/api@0.1.0;",
        ),
    )
    .unwrap();
    fs::write(
        provider.join("tests/counter.json"),
        r#"{"steps":[{"call":"api.get","returns":0}]}"#,
    )
    .unwrap();
    fs::write(
        m.dir.join("tests/counter.json"),
        r#"{"steps":[{"call":"api.add","returns":99}]}"#,
    )
    .unwrap();
    let (code, value) = m.run(&["serve", "--json"]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["errors"][0]["code"], "test.contract", "{value}");
    assert!(
        value["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["code"] == "test.uncovered"
                && w["message"].as_str().unwrap().starts_with("provider: ")),
        "{value}"
    );
}

fn mcp_request(v: &Value, method: &str, params: Value) -> Value {
    let url = v["mcp"]["url"].as_str().unwrap();
    assert_eq!(url, format!("http://localhost:{}/mcp/preview", port(v)));
    let token = v["mcp"]["token"].as_str().unwrap();
    let body =
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string();
    let mut stream = TcpStream::connect(("127.0.0.1", port(v))).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(stream, "POST /mcp/preview HTTP/1.1\r\nHost: localhost:{}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", port(v), body.len()).unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    let split = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    assert!(
        bytes.starts_with(b"HTTP/1.1 200"),
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    let response: Value = serde_json::from_slice(&bytes[split + 4..]).unwrap();
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["id"], 1);
    assert!(response.get("error").is_none(), "{response}");
    response["result"].clone()
}

#[test]
#[ignore = "slow: needs WATANE_BIN; preview life cycle: ac1 preview mcp lists and calls counter"]
fn ac1_preview_mcp_lists_and_calls_counter() {
    let m = Mod::new(true);
    let v = m.serve();
    assert_eq!(
        v["mcp"]["url"],
        format!("http://localhost:{}/mcp/preview", port(&v))
    );
    assert_eq!(v["mcp"]["toolset"], "preview");
    assert!(v["mcp"]["token"].as_str().unwrap().starts_with("wt_"));
    let slug = "hello";
    let add = format!("{slug}_api_add");
    let get = format!("{slug}_api_get");
    let listed = mcp_request(&v, "tools/list", serde_json::json!({}));
    let names: Vec<_> = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&add.as_str()), "{listed}");
    assert!(names.contains(&get.as_str()), "{listed}");
    let called = mcp_request(
        &v,
        "tools/call",
        serde_json::json!({"name":add,"arguments":{}}),
    );
    assert_eq!(
        called,
        serde_json::json!({"content":[{"type":"text","text":"1"}],"isError":false})
    );
    assert_eq!(call(&v, "api.get"), serde_json::json!({"value":1}));
}

#[test]
#[ignore = "slow: needs WATANE_BIN; preview life cycle: ac2 reused preview keeps mcp"]
fn ac2_reused_preview_keeps_mcp() {
    let m = Mod::new(true);
    let first = m.serve();
    assert!(first["mcp"].is_object());
    let second = m.serve();
    assert_eq!(second["reused"], true);
    assert_eq!(second["mcp"], first["mcp"]);
}

#[test]
#[ignore = "slow: needs WATANE_BIN; preview life cycle: ac3 refused serve warns about previous preview"]
fn ac3_refused_serve_warns_about_previous_preview() {
    let m = Mod::new(true);
    let preview = m.serve();
    let old_bytes = fs::read(m.dir.join("ui/index.html")).unwrap();
    fs::write(m.dir.join("ui/index.html"), "<h1>Rejected revision</h1>").unwrap();
    fs::write(
        m.dir.join("tests/counter.json"),
        r#"{"steps":[{"call":"api.add","returns":2}]}"#,
    )
    .unwrap();
    let (code, v) = m.run(&["serve", "--json"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["ok"], false);
    assert_eq!(v["errors"][0]["code"], "test.contract");
    assert_eq!(
        v["next"],
        "Fix tests/counter.json step 1 (api.add), then run: watane-dev serve --json"
    );
    assert_eq!(
        v["warnings"],
        serde_json::json!([{
            "code": "test.uncovered",
            "message": "api.get is exported and no contract step calls it",
            "file": null, "line": null, "column": null,
            "fix": "Add a step that calls api.get to a file in tests/"
        }, {
            "code": "preview.previous",
            "message": format!("the preview at {} still serves the previous build", preview["pages"][0]["url"].as_str().unwrap()),
            "file": null, "line": null, "column": null,
            "fix": "Fix the errors, then run: watane-dev serve --json"
        }])
    );
    assert_eq!(get(&preview, "").1, old_bytes);
}

#[test]
#[ignore = "slow: full serve pipeline emits no previous warning without preview"]
fn ac4_refused_serve_without_preview_has_no_previous_warning() {
    let mut m = Mod::new(false);
    m.cache = support::cache().to_path_buf();
    fs::write(
        m.dir.join("tests/counter.json"),
        r#"{"steps":[{"call":"api.add","returns":2}]}"#,
    )
    .unwrap();
    let (code, v) = m.run(&["serve", "--json"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["errors"][0]["code"], "test.contract");
    assert!(
        v["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .all(|w| w["code"] != "preview.previous")
    );
}

#[test]
#[ignore = "slow: needs WATANE_BIN; preview life cycle: ac5 refused serve prints previous preview warning"]
fn ac5_refused_serve_prints_previous_preview_warning() {
    let m = Mod::new(true);
    let preview = m.serve();
    fs::write(
        m.dir.join("tests/counter.json"),
        r#"{"steps":[{"call":"api.add","returns":2}]}"#,
    )
    .unwrap();
    let output = m.output(&["serve"]);
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.lines().any(|line| line
            == format!(
                "warning[preview.previous]: the preview at {} still serves the previous build",
                preview["pages"][0]["url"].as_str().unwrap()
            )),
        "{text}"
    );
    assert!(
        text.contains("  fix: Fix the errors, then run: watane-dev serve"),
        "{text}"
    );
    assert!(!text.contains(" --json"), "{text}");
}

#[test]
fn ac5_provider_failure_is_prefixed_absolute_and_starts_no_preview() {
    let m = Mod::new(false);
    let out = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .current_dir(m.temp.path())
        .args(["new", "provider", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let (code, v) = m.run(&["add", "../provider", "--json"]);
    assert_eq!(code, 0, "{v}");
    fs::write(
        m.temp.path().join("provider/logic/build.rs"),
        "fn main() {}",
    )
    .unwrap();
    // The consumer also fails: traversal must report the provider first.
    fs::write(m.dir.join("logic/build.rs"), "fn main() {}").unwrap();
    let (code, v) = m.run(&["serve", "--json"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["errors"][0]["code"], "mod.logic_file");
    assert!(
        v["errors"][0]["message"]
            .as_str()
            .unwrap()
            .starts_with("provider: ")
    );
    assert_eq!(
        v["errors"][0]["file"],
        m.temp
            .path()
            .canonicalize()
            .unwrap()
            .join("provider/logic/build.rs")
            .to_str()
            .unwrap()
    );
    assert!(!m.cache.join("previews").exists());
}
#[test]
#[ignore = "slow: needs WATANE_BIN; preview life cycle: ac7a successful serve gives own page or null"]
fn ac7a_successful_serve_gives_own_page_or_null() {
    let m = Mod::new(true);
    let (code, v) = m.run(&["serve", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["result"]["reused"], false);
    assert_eq!(
        v["next"],
        format!(
            "The MCP url and token are new. Set or update your agent's MCP config with result.mcp.url and result.mcp.token (see AGENTS.md, \"MCP tools for your agent\"). Give the person this page: {}",
            v["result"]["pages"][0]["url"].as_str().unwrap()
        )
    );
    fs::remove_dir_all(m.dir.join("ui")).unwrap();
    let (code, v) = m.run(&["serve", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert!(v["next"].is_null());
}

/// S11: a refused `serve` for a provider's failure must give a `next` that,
/// run where the agent stands, shows the failure again; `test --json` in the
/// consumer passes and sends the agent back to `serve`, a loop.
#[test]
#[ignore = "slow: S11 full consumer pipeline and reproducible provider next command"]
fn regress_s11_provider_failure_next_reproduces_it_dev_f_25() {
    // DEV-F-25 (part): checks that `serve` tests a local provider and refuses on its failure;
    // not a started preview or its report.
    let mut m = Mod::new(false);
    legacy(&m.dir);
    m.cache = support::cache().to_path_buf();
    let out = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .current_dir(m.temp.path())
        .args(["new", "provider", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    legacy(&m.temp.path().join("provider"));
    let (code, v) = m.run(&["add", "../provider", "--json"]);
    assert_eq!(code, 0, "{v}");
    let world = m.dir.join("wit/world.wit");
    let text = fs::read_to_string(&world).unwrap().replace(
        "world hello {",
        "world hello {\n  import mods:provider/api@0.1.0;",
    );
    fs::write(world, text).unwrap();
    let (code, v) = m.run(&["test", "--json"]);
    assert_eq!(code, 0, "the consumer alone passes: {v}");
    fs::write(
        m.temp.path().join("provider/logic/build.rs"),
        "fn main() {}",
    )
    .unwrap();
    let (code, served) = m.run(&["serve", "--json"]);
    assert_eq!(code, 1, "{served}");
    let next = served["next"].as_str().expect("a next command");
    let args: Vec<&str> = next
        .strip_prefix("watane-dev ")
        .expect("next is a watane-dev command")
        .split_whitespace()
        .collect();
    let (code, v) = m.run(&args);
    assert_ne!(
        code, 0,
        "serve said next `{next}`, which passes here: {v}\nserve: {served}"
    );
    assert_eq!(v["ok"], false, "{v}");
}

/// S143 r1: a local provider that cargo cannot resolve (an unknown feature of an allowlisted
/// crate) gives `serve` a `next` that, run as emitted where the agent stands, is one command
/// that reaches that provider's `build.resolve` again.
#[cfg(unix)] // Runs `next` through a POSIX shell, as an agent would.
#[test]
#[ignore = "slow: S143 r1 builds a provider and executes serve's next as emitted"]
fn regress_s143_provider_resolve_next_runs_as_emitted() {
    let mut m = Mod::new(false);
    m.cache = support::cache().to_path_buf();
    let out = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .current_dir(m.temp.path())
        .args(["new", "provider", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let (code, v) = m.run(&["add", "../provider", "--json"]);
    assert_eq!(code, 0, "{v}");
    let manifest = m.temp.path().join("provider/logic/Cargo.toml");
    let text = fs::read_to_string(&manifest).unwrap().replace(
        "serde_json = \"1\"",
        "serde_json = { version = \"1\", features = [\"no-such-feature\"] }",
    );
    fs::write(&manifest, text).unwrap();
    let (code, served) = m.run(&["serve", "--json"]);
    assert_eq!(code, 1, "{served}");
    assert_eq!(served["errors"][0]["code"], "build.resolve", "{served}");
    let next = served["next"].as_str().expect("a next command");
    let bin = std::path::Path::new(env!("CARGO_BIN_EXE_watane-dev"))
        .parent()
        .unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let out = Command::new("sh")
        .arg("-c")
        .arg(next)
        .current_dir(&m.dir)
        .env("PATH", path)
        .env("WATANE_DEV_CACHE", &m.cache)
        .env("WATANE_BIN", &m.host)
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "next `{next}` printed no JSON ({e}): {}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    assert_eq!(out.status.code(), Some(1), "next `{next}`: {v}");
    assert_eq!(
        v["errors"][0]["code"], "build.resolve",
        "next `{next}`: {v}"
    );
    assert!(
        v["dir"]
            .as_str()
            .is_some_and(|dir| dir.ends_with("/provider")),
        "next `{next}` must test the provider: {v}"
    );
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let target = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &target);
        } else {
            fs::copy(e.path(), target).unwrap();
        }
    }
}

/// One JSON POST to the preview host as `authority`; a page call sends its own origin.
fn post(v: &Value, path: &str, authority: &str, origin: bool, body: &Value) -> Value {
    let body = body.to_string();
    let origin = if origin {
        format!("Origin: http://{authority}\r\n")
    } else {
        String::new()
    };
    let mut stream = TcpStream::connect(("127.0.0.1", port(v))).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    write!(stream, "POST {path} HTTP/1.1\r\nHost: {authority}\r\n{origin}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    let split = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&bytes[..split]).to_string();
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    serde_json::from_slice(&bytes[split + 4..]).unwrap()
}

#[test]
#[ignore = "slow: needs WATANE_BIN; S205 disabled preview mod comes back on serve"]
fn ac1_s205_a_disabled_preview_mod_comes_back_on_serve() {
    let m = Mod::new(true);
    let first = m.serve();
    let local = first["pages"][0]["local"].as_str().unwrap().to_string();
    assert_eq!(call(&first, "api.add"), serde_json::json!({"value": 1}));

    // A manager and a second mod, installed into the same preview but not served.
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let other = m.temp.path().join("other");
    let manager = m.temp.path().join("manager");
    copy_dir(&fixtures.join("ratings"), &other);
    copy_dir(&fixtures.join("manager"), &manager);
    let installed = post(
        &first,
        "/api/install",
        &format!("localhost:{}", port(&first)),
        false,
        &serde_json::json!({"folders": [other, manager]}),
    );
    let local_of = |slug: &str| -> String {
        installed["installed"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["slug"] == slug)
            .unwrap()["local"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let (other_local, manager_local) = (local_of("ratings"), local_of("manager"));
    let manager_page = first["pages"][0]["url"]
        .as_str()
        .unwrap()
        .replace(&format!("{local}."), &format!("{manager_local}."));
    let authority = manager_page
        .trim_end_matches('/')
        .strip_prefix("http://")
        .unwrap()
        .to_string();
    for target in [&local, &other_local] {
        let out = post(
            &first,
            "/call",
            &authority,
            true,
            &serde_json::json!({"fn": "api.disable", "args": {"local": target}}),
        );
        // A failed `manage.disable` answers 200 with `{"value": {"err": ...}}`.
        assert_eq!(out, serde_json::json!({"value": {"ok": null}}), "{out}");
    }
    let (headers, _) = get(&first, "");
    assert!(!headers.starts_with("HTTP/1.1 200"), "disabled: {headers}");

    let second = m.serve();
    assert_eq!(second["reused"], true);
    let (headers, _) = get(&second, "");
    assert!(headers.starts_with("HTTP/1.1 200"), "{headers}");
    assert_eq!(call(&second, "api.get"), serde_json::json!({"value": 1}));

    // AC2: the mod outside the served set stays disabled.
    let status = post(
        &second,
        "/call",
        &authority,
        true,
        &serde_json::json!({"fn": "api.mods", "args": null}),
    );
    let enabled = |name: &str| -> bool {
        status["value"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["local"] == name)
            .unwrap()["enabled"]
            .as_bool()
            .unwrap()
    };
    assert!(enabled(&local), "{status}");
    assert!(!enabled(&other_local), "{status}");
}
