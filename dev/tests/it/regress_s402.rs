//! S402 user-sim regressions: the fixes of a publish order of local providers must be runnable as given (dev TECHNICAL 2.4, 9.7.1).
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
    fs::write(
        home.join("fake.json"),
        json!({"key": watane_pkg::PublisherKey::from_bytes([7; 32]).to_string()}).to_string(),
    )
    .unwrap();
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
/// Complete the fake host's first status answer before exercising dev (#594-#596).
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
fn dev(cwd: &Path, args: &[&str], home: &Path) -> (i32, Value) {
    let cache = home.join("build-cache");
    in_process::dev(cwd, args, &[("WATANE_DEV_CACHE", Some(cache.as_os_str()))])
}
fn publish(dir: &Path, home: &Path) -> (i32, Value) {
    dev(
        dir,
        &["publish", "--json", "--home", home.to_str().unwrap()],
        home,
    )
}
fn ok(result: (i32, Value)) -> Value {
    assert_eq!(result.0, 0, "{}", result.1);
    result.1
}
/// Imports `provider`'s api at `version` in the world of `dir`, or moves the import to `version`.
fn import(dir: &Path, provider: &str, version: &str) {
    let world = dir.join("wit/world.wit");
    let text = fs::read_to_string(&world).unwrap();
    let line = format!("  import mods:{provider}/api@{version};\n");
    let text = match text.find(&format!("  import mods:{provider}/api@")) {
        Some(at) => {
            let end = at + text[at..].find('\n').unwrap() + 1;
            format!("{}{line}{}", &text[..at], &text[end..])
        }
        None => text.replace("  export api;", &format!("{line}  export api;")),
    };
    fs::write(world, text).unwrap();
    let logic = dir.join("logic/src/lib.rs");
    let text = fs::read_to_string(&logic).unwrap();
    let original = "async fn get() -> u32 {\n        decode(state::get(\"count\").expect(\"state get\").as_deref())\n    }";
    if text.contains(original) {
        fs::write(
            logic,
            text.replace(
                original,
                &format!("async fn get() -> u32 {{ let _ = mods::{provider}::api::get().await; decode(state::get(\"count\").expect(\"state get\").as_deref()) }}"),
            ),
        )
        .unwrap();
    } else {
        assert!(
            text.contains(&format!("mods::{provider}::api::get().await")),
            "template get body changed"
        );
    }
    let contract = dir.join("tests/counter.json");
    let mut test: Value = serde_json::from_slice(&fs::read(&contract).unwrap()).unwrap();
    test["fakes"] = json!({(format!("mods:{provider}/api")): {"get": 0}});
    fs::write(contract, test.to_string()).unwrap();
}
fn bump(dir: &Path, slug: &str) {
    let world = dir.join("wit/world.wit");
    let text = fs::read_to_string(&world).unwrap();
    fs::write(
        world,
        text.replace(
            &format!("package mods:{slug}@0.1.0;"),
            &format!("package mods:{slug}@0.2.0;"),
        ),
    )
    .unwrap();
}
/// `c` needs local `b`, `b` needs local `a`, all made with `new` and `add` as a maker does.
fn three(root: &Path, home: &Path) -> [PathBuf; 3] {
    for slug in ["a", "b", "c"] {
        ok(dev(root, &["new", slug, "--json"], home));
    }
    let [a, b, c] = ["a", "b", "c"].map(|s| root.join(s).canonicalize().unwrap());
    let path = |d: &PathBuf| d.to_str().unwrap().to_owned();
    ok(dev(
        root,
        &["add", &path(&a), "--dir", &path(&b), "--json"],
        home,
    ));
    import(&b, "a", "0.1.0");
    ok(dev(
        root,
        &["add", &path(&b), "--dir", &path(&c), "--json"],
        home,
    ));
    import(&c, "b", "0.1.0");
    [a, b, c]
}

#[test]
#[ignore = "slow: checks three-provider publish order and test rerun"]
fn regress_s419_three_provider_publish_order_and_test_rerun_dev_f_54() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let home = home.path().canonicalize().unwrap();
    let _host = start(&home);
    let [_a, b, c] = three(root.path(), &home);
    ok(dev(root.path(), &["new", "d", "--json"], &home));
    let d = root.path().join("d").canonicalize().unwrap();
    ok(dev(
        root.path(),
        &[
            "add",
            c.to_str().unwrap(),
            "--dir",
            d.to_str().unwrap(),
            "--json",
        ],
        &home,
    ));
    import(&d, "c", "0.1.0");

    let contract = b.join("tests/counter.json");
    let passing = fs::read_to_string(&contract).unwrap();
    fs::write(
        &contract,
        r#"{"fakes":{"mods:a/api":{"get":0}},"steps":[{"call":"api.add","returns":99}]}"#,
    )
    .unwrap();
    let (code, failed) = publish(&d, &home);
    assert_eq!(code, 1, "{failed}");
    assert_eq!(failed["errors"][0]["code"], "test.contract", "{failed}");
    let rerun = format!(
        "watane-dev test --json --dir {}",
        crate::support::shell_path(&b)
    );
    assert!(
        failed["next"].as_str().unwrap().ends_with(&rerun),
        "{failed}"
    );
    assert!(
        failed["errors"][0]["fix"]
            .as_str()
            .unwrap()
            .contains(&rerun),
        "{failed}"
    );
    assert!(!home.join("requests/1-publish-all-0").exists());

    fs::write(contract, passing).unwrap();
    let (code, value) = publish(&d, &home);
    assert_eq!(code, 0, "{value}");
    let log = fs::read_to_string(home.join("requests.log")).unwrap();
    assert_eq!(
        log.lines()
            .filter(|line| line.starts_with("POST /api/publish-all"))
            .count(),
        1,
        "{log}"
    );
    let sent: Vec<_> = (0..4)
        .map(|i| {
            watane_pkg::Package::from_bytes(
                fs::read(home.join(format!("requests/1-publish-all-{i}"))).unwrap(),
            )
            .unwrap()
        })
        .collect();
    assert!(!home.join("requests/1-publish-all-4").exists());
    let slugs: Vec<_> = sent
        .iter()
        .map(|package| {
            let world = String::from_utf8(package.file("wit/world.wit").unwrap().to_vec()).unwrap();
            world.split([':', '@']).nth(1).unwrap().to_owned()
        })
        .collect();
    assert_eq!(slugs, ["a", "b", "c", "d"]);
    assert_eq!(
        value["result"]["published_first"].as_array().unwrap().len(),
        3,
        "{value}"
    );
    assert_eq!(
        value["result"]["release"],
        format!("{}/d@0.1.0", watane_pkg::PublisherKey::from_bytes([7; 32]))
    );
}
/// The command between `Run: ` and `, then run: ` of a fix, split as a shell would split plain words.
fn first_command(fix: &str) -> Vec<String> {
    let rest = fix.strip_prefix("Run: ").unwrap_or_else(|| panic!("{fix}"));
    let command = &rest[..rest.find(", then run: ").unwrap_or_else(|| panic!("{fix}"))];
    command
        .split(' ')
        .map(|w| w.trim_matches('\'').to_owned())
        .collect()
}

// DEV-F-54, 9.7.1 step 2 (publish.provider_version): after a maker raises the version of every
// mod of a chain, publish's fix for the middle provider (`watane-dev add <b> --dir <c>`) must
// run. It fails: c's wit/deps/a still holds a 0.1.0, b's holds a 0.2.0, and add refuses with
// `[provider] provider dependency differs` and a fix with a placeholder.
#[test]
fn regress_s402_provider_version_fix_runs_in_a_chain() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let home = home.path().canonicalize().unwrap();
    let host = start(&home);
    let [a, b, c] = three(root.path(), &home);
    for (dir, slug) in [(&a, "a"), (&b, "b"), (&c, "c")] {
        bump(dir, slug);
    }
    // Both version errors are local. A busy or unavailable home must not
    // replace their actionable fixes with host.no_answer.
    drop(host);
    // The maker's agent follows publish's first fix for b, as the add result says.
    let (code, value) = publish(&c, &home);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["errors"][0]["code"], "publish.provider_version");
    let fix = value["errors"][0]["fix"].as_str().unwrap();
    assert!(
        fix.ends_with(&format!(
            ", then run: watane-dev publish --json --dir {} --home {}",
            crate::support::shell_path(&c),
            crate::support::shell_path(&home)
        )),
        "{fix}"
    );
    let words = first_command(fix);
    assert_eq!(words[..2], ["watane-dev", "add"], "{fix}");
    let args: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    ok(dev(root.path(), &[&*args, &["--json"]].concat(), &home));
    import(&b, "a", "0.2.0");
    // Then publish names c's copy of b; its fix is the command the agent runs next.
    let (code, value) = publish(&c, &home);
    assert_eq!(code, 1, "{value}");
    assert_eq!(
        value["errors"][0]["code"], "publish.provider_version",
        "{value}"
    );
    let fix = value["errors"][0]["fix"].as_str().unwrap();
    assert!(
        fix.contains(&format!("--dir {}", crate::support::shell_path(&c))),
        "{fix}"
    );
    let words = first_command(fix);
    let args: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    let (code, value) = dev(root.path(), &[&*args, &["--json"]].concat(), &home);
    assert_eq!(
        code, 0,
        "publish.provider_version's fix `{fix}` does not run: {value}"
    );
}

// DEV-S-30 with DEV-F-54: when the folder of the deepest provider `a` of the chain c -> b -> a
// is gone, publish in `c` fails naming `a` (holds), but its fix `Run: watane-dev add <folder of a>`
// names neither the mod that needs `a` (b, not c where the agent stands) nor the rerun that 2.4
// requires of a publish that fails before any build.
#[test]
fn regress_s402_provider_missing_fix_names_the_user_folder() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let home = home.path().canonicalize().unwrap();
    let _host = start(&home);
    let [a, b, c] = three(root.path(), &home);
    fs::rename(&a, root.path().join("a-moved")).unwrap();
    let (code, value) = publish(&c, &home);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["errors"][0]["code"], "mod.provider_missing");
    let fix = value["errors"][0]["fix"].as_str().unwrap();
    assert!(
        fix.contains(&format!("--dir {}", crate::support::shell_path(&b))),
        "the fix must say which mod folder needs the provider a: {fix}"
    );
    assert!(
        fix.ends_with(&format!(
            "then run: watane-dev publish --json --dir {}",
            crate::support::shell_path(&c)
        )) || fix.contains(&format!(
            "then run: watane-dev publish --json --dir {} ",
            crate::support::shell_path(&c)
        )),
        "the fix must end with publish's rerun (TECHNICAL 2.4): {fix}"
    );
}
