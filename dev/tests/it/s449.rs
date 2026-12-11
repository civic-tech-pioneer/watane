//! Contract coverage for the 0.2.0 HTTP Harness fake (TECHNICAL 8.1, 15.5).
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use serde_json::json;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

struct StopPreview {
    dir: PathBuf,
    cache: PathBuf,
}
impl Drop for StopPreview {
    fn drop(&mut self) {
        let _ = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
            .current_dir(&self.dir)
            .env("WATANE_DEV_CACHE", &self.cache)
            .args(["serve", "--stop", "--json"])
            .output();
    }
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn ac3_wasi_http_fake_supplies_body_parts_and_a_later_read_error() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("accounts-v2");
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/accounts-v2"),
        &dir,
    );
    fs::write(
        dir.join("mod.toml"),
        "name = \"accounts-v2\"\nsummary = \"Fake HTTP contract fixture.\"\n\n[http]\nhosts = [\"api.example.test\"]\n",
    )
    .unwrap();
    fs::create_dir_all(dir.join("tests")).unwrap();
    let args = json!({
        "url":"https://api.example.test/file",
        "method":"GET",
        "body":""
    });
    fs::write(
        dir.join("tests/parts.json"),
        json!({
            "fakes":{"wasi:http/client":{"send":{
                "status":200,
                "headers":{"content-type":"text/plain"},
                "body":["ab","cd"]
            }}},
            "steps":[{"call":"api.direct","args":args,
                "returns":"{\"status\":200,\"body\":\"abcd\"}"}]
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        dir.join("tests/read-error.json"),
        json!({
            "fakes":{"wasi:http/client":{"send":{
                "status":200,
                "headers":{"content-type":"text/plain"},
                "body":["ab","cd"],
                "read-error":true
            }}},
            "steps":[{"call":"api.direct","args":args,"fails":true}]
        })
        .to_string(),
    )
    .unwrap();
    let slug = "accounts-v2".parse().unwrap();
    let (report, problems) = watane_dev::contract::contract_tests(&dir, &slug).unwrap();
    assert_eq!(
        (report.files, report.passed, report.failed),
        (2, 2, 0),
        "{report:?} {problems:?}"
    );
}

#[test]
#[ignore = "slow: builds source and needs development WATANE_BIN for a preview"]
fn regress_s449_serve_source_mod_with_wasi_http_types_reaches_preview() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("acc");
    watane_dev::template::new_mod(&dir, "acc").unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../host/tests/fixtures/mods/accounts-v2/wit/deps");
    for package in [
        "wasi-http",
        "wasi-clocks",
        "wasi-sockets",
        "wasi-random",
        "wasi-filesystem",
        "wasi-cli",
    ] {
        copy_tree(&fixture.join(package), &dir.join("wit/deps").join(package));
    }
    let world = dir.join("wit/world.wit");
    let text = fs::read_to_string(&world).unwrap();
    fs::write(
        world,
        text.replace(
            "import watane:host/state@0.2.0;",
            "import watane:host/state@0.2.0;\n  import wasi:http/types@0.3.0;",
        ),
    )
    .unwrap();
    fs::write(
        dir.join("mod.toml"),
        "name = \"Acc\"\nsummary = \"Source-built HTTP import preview.\"\n\n[http]\nhosts = [\"api.example.test\"]\n",
    )
    .unwrap();
    let cache = crate::support::cache().to_path_buf();
    let _stop = StopPreview {
        dir: dir.clone(),
        cache: cache.clone(),
    };
    let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .current_dir(&dir)
        .env("WATANE_DEV_CACHE", &cache)
        .args(["serve", "--json"])
        .output()
        .unwrap();
    let envelope: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(output.status.success(), "{envelope}");
    assert!(
        envelope["result"]["mcp"]["url"]
            .as_str()
            .is_some_and(|url| url.starts_with("http://localhost:")),
        "{envelope}"
    );
    assert_eq!(envelope["result"]["mcp"]["toolset"], "preview");
    let page =
        reqwest::Url::parse(envelope["result"]["pages"][0]["url"].as_str().unwrap()).unwrap();
    let port = page.port().unwrap();
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(
        stream,
        "GET / HTTP/1.1\r\nHost: acc.localhost:{port}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();
    let split = response
        .windows(4)
        .position(|bytes| bytes == b"\r\n\r\n")
        .unwrap();
    assert!(response.starts_with(b"HTTP/1.1 200"), "{response:?}");
    assert_eq!(
        &response[split + 4..],
        fs::read(dir.join("ui/index.html")).unwrap()
    );
}
