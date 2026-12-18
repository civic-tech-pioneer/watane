#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::in_process;

use serde_json::{Value, json};
use std::fs;
use std::path::Path;
fn run(dir: &Path, args: &[&str]) -> (i32, Value) {
    let cache = dir.join("cache");
    in_process::dev(dir, args, &[("WATANE_DEV_CACHE", Some(cache.as_os_str()))])
}

#[test]
fn ac1_check_refuses_cargo_config_and_toolchain_file_dev_f_11() {
    // DEV-F-11 (part): checks that a cargo configuration and a toolchain file are refused and
    // named; not a build script, a procedural macro, a link or a dependency outside the
    // allowlist.
    for file in [
        "logic/.cargo/config.toml",
        "logic/rust-toolchain.toml",
        "logic/rust-toolchain",
    ] {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(run(t.path(), &["new", "hello", "--json"]).0, 0);
        let dir = t.path().join("hello");
        let path = dir.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "").unwrap();
        let (code, value) = run(&dir, &["check", "--json"]);
        assert_eq!(code, 1, "{value}");
        assert!(
            value["errors"]
                .as_array()
                .unwrap()
                .iter()
                .any(|error| { error["code"] == "mod.logic_file" && error["file"] == file }),
            "{value}"
        );
    }
}

#[test]
fn ac1_s206_check_under_hidden_directory_churn_never_reports_internal() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("demo");
    fs::create_dir_all(dir.join("ui")).unwrap();
    fs::create_dir_all(dir.join("wit")).unwrap();
    fs::write(
        dir.join("mod.toml"),
        "name = \"Demo\"\nsummary = \"A page\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("wit/world.wit"),
        "package mods:demo@0.1.0; world demo {}",
    )
    .unwrap();
    fs::write(dir.join("ui/index.html"), "<title>Demo</title>").unwrap();

    let stop = Arc::new(AtomicBool::new(false));
    let churning = Arc::clone(&stop);
    let hidden = dir.join("ui/.editor");
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let churn = std::thread::spawn(move || {
        for turn in 0..100_000 {
            if churning.load(Ordering::Relaxed) {
                break;
            }
            let _ = fs::create_dir(&hidden);
            let _ = fs::remove_dir(&hidden);
            if turn == 0 {
                started_tx.send(()).unwrap();
            }
        }
    });
    started_rx
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    for _ in 0..24 {
        let (code, value) = run(&dir, &["check", "--json"]);
        assert!(code == 0 || code == 1, "{value}");
        if code == 1 {
            assert!(
                value["errors"].as_array().unwrap().iter().all(|error| {
                    error["code"] == "mod.invalid"
                        && error["message"]
                            .as_str()
                            .is_some_and(|s| s.contains("changed"))
                }),
                "{value}"
            );
        }
    }
    stop.store(true, Ordering::Relaxed);
    churn.join().unwrap();
}
#[cfg(unix)] // Uses a POSIX symlink fixture.
#[test]
fn ac2_check_counter_mod_and_rejections_dev_f_9_dev_f_10() {
    // DEV-F-9 (part): checks that a pkg rule (a missing summary) and a builder constraint (a
    // link) are each refused with their file; not several violations in one report.
    // DEV-F-10 (part): checks the grants, exports and events of the template, and its imports
    // as empty lists; not a non-empty import.
    let t = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink("missing", t.path().join("outside-link")).unwrap();
    let (c, v) = run(t.path(), &["check", "--json"]);
    assert_eq!(c, 2);
    assert_eq!(v["errors"][0]["code"], "usage.not_a_mod");
    fs::remove_file(t.path().join("outside-link")).unwrap();
    assert_eq!(run(t.path(), &["new", "hello", "--json"]).0, 0);
    let dir = t.path().join("hello");
    let (c, v) = run(&dir, &["check", "--json"]);
    assert_eq!(c, 0);
    assert_eq!(
        v["result"],
        json!({"slug":"hello","version":"0.1.0","name":"Hello","page":true,"logic":true,"judge":false,"grants":["storage"],"exports":["mods:hello/api@0.1.0"],"events":[],"collects":[],"calls":[],"subscriptions":[],"providers":[]})
    );
    fs::write(dir.join("mod.toml"), "name = \"Hello\"\n").unwrap();
    let (c, v) = run(&dir, &["check", "--json"]);
    assert_eq!(c, 1);
    assert_eq!(v["errors"][0]["code"], "mod.invalid");
    assert_eq!(v["errors"][0]["file"], "mod.toml");
    fs::write(
        dir.join("mod.toml"),
        "name = \"Hello\"\nsummary = \"Hello page\"\n",
    )
    .unwrap();
    std::os::unix::fs::symlink("missing", dir.join("link")).unwrap();
    let (c, v) = run(&dir, &["check", "--json"]);
    assert_eq!(c, 1);
    assert_eq!(v["errors"][0]["code"], "mod.symlink");
    assert_eq!(v["errors"][0]["file"], "link");
    // pkg names the same link too: the maker sees it once, as dev's finding.
    assert_eq!(v["errors"].as_array().unwrap().len(), 1, "{v}");
}
#[cfg(unix)] // Uses a POSIX symlink fixture.
#[test]
fn check_missing_dir_and_git_symlink() {
    let t = tempfile::tempdir().unwrap();
    let (c, v) = run(t.path(), &["--dir", "nowhere", "check", "--json"]);
    assert_eq!(c, 2);
    assert_eq!(v["errors"][0]["code"], "usage.not_a_mod");
    assert_eq!(run(t.path(), &["new", "hello", "--json"]).0, 0);
    let dir = t.path().join("hello");
    fs::create_dir(dir.join(".git")).unwrap();
    std::os::unix::fs::symlink("missing", dir.join(".git/link")).unwrap();
    let (c, v) = run(&dir, &["check", "--json"]);
    assert_eq!(c, 0, "{v}");
}

#[test]
fn ac2_check_repairs_host_wit() {
    let t = tempfile::tempdir().unwrap();
    assert_eq!(run(t.path(), &["new", "hello", "--json"]).0, 0);
    let dir = t.path().join("hello");
    fs::write(dir.join("wit/deps/watane-host/host.wit"), "changed").unwrap();
    let (code, value) = run(&dir, &["check", "--json"]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["ok"], true);
    assert_eq!(
        fs::read_to_string(dir.join("wit/deps/watane-host/host.wit")).unwrap(),
        include_str!("../../../host/wit/v0.2.0/host.wit")
    );
    assert!(watane_host::ASYNC_HOST_WIT.contains("interface manage"));
}

#[test]
fn regress_s588_check_mod_without_host_import_has_no_missing_package_error() {
    let temp = tempfile::tempdir().unwrap();
    for slug in ["hello", "provider"] {
        assert_eq!(run(temp.path(), &["new", slug, "--json"]).0, 0);
    }
    let dir = temp.path().join("hello");
    let provider = temp.path().join("provider");
    assert_eq!(
        run(&dir, &["add", provider.to_str().unwrap(), "--json"]).0,
        0
    );
    let world = dir.join("wit/world.wit");
    let text = fs::read_to_string(&world).unwrap();
    fs::write(
        &world,
        text.replace(
            "  import watane:host/state@0.2.0;",
            "  import mods:provider/api@0.1.0;",
        ),
    )
    .unwrap();
    let (code, value) = run(&dir, &["check", "--json"]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["ok"], true);
}

#[test]
fn regress_s588_add_repairs_host_wit_needed_by_nested_provider() {
    let temp = tempfile::tempdir().unwrap();
    for slug in ["provider", "middle", "consumer"] {
        assert_eq!(run(temp.path(), &["new", slug, "--json"]).0, 0);
    }
    let provider = temp.path().join("provider");
    let middle = temp.path().join("middle");
    let consumer = temp.path().join("consumer");
    assert_eq!(
        run(&middle, &["add", provider.to_str().unwrap(), "--json"]).0,
        0
    );
    let world = middle.join("wit/world.wit");
    let text = fs::read_to_string(&world).unwrap();
    fs::write(
        &world,
        text.replace(
            "  import watane:host/state@0.2.0;",
            "  import mods:provider/api@0.1.0;",
        ),
    )
    .unwrap();
    fs::remove_file(middle.join("wit/deps/watane-host/host.wit")).unwrap();
    let (code, value) = run(&consumer, &["add", middle.to_str().unwrap(), "--json"]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(
        fs::read_to_string(middle.join("wit/deps/watane-host/host.wit")).unwrap(),
        watane_host::ASYNC_HOST_WIT
    );
}

#[test]
fn ac4_unused_provider_message_and_fix_respect_managed_files() {
    let t = tempfile::tempdir().unwrap();
    for slug in ["consumer", "provider"] {
        assert_eq!(run(t.path(), &["new", slug, "--json"]).0, 0);
    }
    let dir = t.path().join("consumer");
    // Absolute: a relative provider is read from the process's folder in-process.
    let provider = t.path().join("provider");
    assert_eq!(
        run(&dir, &["add", provider.to_str().unwrap(), "--json"]).0,
        0
    );
    let (code, value) = run(&dir, &["check", "--json"]);
    assert_eq!(code, 1, "{value}");
    let error = value["errors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|error| error["file"] == "deps.json")
        .unwrap();
    assert_eq!(
        error["message"],
        "[provider] deps.json lists mods:provider but wit/world.wit imports none of its interfaces"
    );
    assert_eq!(
        error["fix"],
        "Import the provider's interface in wit/world.wit, or ask before deleting wit/deps/provider/ and mods:provider from deps.json"
    );
}

#[test]
fn ac4_own_provider_message_does_not_claim_own_events_are_unused() {
    let t = tempfile::tempdir().unwrap();
    assert_eq!(run(t.path(), &["new", "consumer", "--json"]).0, 0);
    let dir = t.path().join("consumer");
    let world = fs::read_to_string(dir.join("wit/world.wit")).unwrap();
    fs::write(
        dir.join("wit/world.wit"),
        world.replace(
            "package mods:",
            "/* package mods:wrong@1.0.0; /* nested */ */\npackage /* identity */ mods:",
        ),
    )
    .unwrap();
    fs::write(dir.join("deps.json"), r#"{"mods:consumer":null}"#).unwrap();
    let (code, value) = run(&dir, &["check", "--json"]);
    assert_eq!(code, 1, "{value}");
    let error = value["errors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|error| error["file"] == "deps.json")
        .unwrap();
    assert_eq!(
        error["message"],
        "[provider] deps.json lists this mod itself as mods:consumer"
    );
    assert_eq!(
        error["fix"],
        "Ask before deleting mods:consumer from deps.json: a mod cannot depend on itself"
    );
}

#[test]
fn ac6_own_package_copy_in_wit_deps_gets_its_own_fix() {
    let t = tempfile::tempdir().unwrap();
    assert_eq!(run(t.path(), &["new", "consumer", "--json"]).0, 0);
    let dir = t.path().join("consumer");
    fs::create_dir(dir.join("wit/deps/consumer")).unwrap();
    fs::copy(
        dir.join("wit/world.wit"),
        dir.join("wit/deps/consumer/world.wit"),
    )
    .unwrap();
    let (code, value) = run(&dir, &["check", "--json"]);
    assert_eq!(code, 1, "{value}");
    let error = value["errors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|error| error["file"] == "wit/deps/consumer")
        .unwrap_or_else(|| panic!("{value}"));
    assert_eq!(
        error["message"],
        "[provider] wit/deps/consumer holds this mod's own package mods:consumer"
    );
    assert_eq!(
        error["fix"],
        "Ask before deleting wit/deps/consumer/: a mod cannot depend on itself"
    );
}

#[test]
fn ac7_deps_only_own_slug_never_suggests_importing_itself() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("consumer");
    watane_dev::template::new_mod(&dir, "consumer").unwrap();
    fs::remove_dir_all(dir.join("logic")).unwrap();
    fs::write(
        dir.join("wit/world.wit"),
        "package mods:consumer@0.1.0; world consumer {}",
    )
    .unwrap();
    fs::write(dir.join("deps.json"), r#"{"mods:consumer":null}"#).unwrap();
    let (code, value) = run(&dir, &["check", "--json"]);
    assert_eq!(code, 1, "{value}");
    let error = value["errors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["file"] == "deps.json")
        .unwrap();
    assert_eq!(
        error["fix"],
        "Ask before deleting mods:consumer from deps.json: a mod cannot depend on itself"
    );
}

#[test]
fn ac7_own_package_in_different_folder_names_actual_folder() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("consumer");
    watane_dev::template::new_mod(&dir, "consumer").unwrap();
    fs::create_dir_all(dir.join("wit/deps/renamed")).unwrap();
    fs::copy(
        dir.join("wit/world.wit"),
        dir.join("wit/deps/renamed/world.wit"),
    )
    .unwrap();
    let (code, value) = run(&dir, &["check", "--json"]);
    assert_eq!(code, 1, "{value}");
    let error = value["errors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["file"] == "wit/deps/renamed")
        .unwrap_or_else(|| panic!("{value}"));
    assert_eq!(
        error["message"],
        "[provider] wit/deps/renamed holds this mod's own package mods:consumer"
    );
    assert_eq!(
        error["fix"],
        "Ask before deleting wit/deps/renamed/: a mod cannot depend on itself"
    );
}

#[test]
fn ac1_ac4_collect_outlet_named_like_slug() {
    let t = tempfile::tempdir().unwrap();
    assert_eq!(run(t.path(), &["new", "menu", "--json"]).0, 0);
    let dir = t.path().join("menu");
    let world = "package mods:menu@0.1.0;\ninterface menu { ask: func() -> list<string>; }\ninterface api { items: func() -> list<string>; }\nworld WORLD { import menu; export api; }\n";
    fs::write(dir.join("wit/world.wit"), world.replace("WORLD", "menu")).unwrap();
    let (c, v) = run(&dir, &["check", "--json"]);
    assert_eq!(c, 1, "{v}");
    assert_eq!(v["errors"][0]["code"], "mod.invalid");
    assert!(
        v["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("duplicate item named `menu`"),
        "{v}"
    );
    let fix = v["errors"][0]["fix"].as_str().unwrap();
    assert!(
        fix.contains("rename the world")
            && fix.contains("world menu-mod")
            && fix.contains("package line keeps the slug"),
        "{fix}"
    );
    fs::write(dir.join("wit/world.wit"), world.replace("WORLD", "shell")).unwrap();
    let (c, v) = run(&dir, &["check", "--json"]);
    assert_eq!(c, 0, "{v}");
    assert_eq!(v["result"]["collects"], json!(["mods:menu/menu@0.1.0"]));
    assert_eq!(v["result"]["events"], json!(["mods:menu/menu@0.1.0"]));
}
#[test]
fn ac2_check_reports_a_providers_imports_dev_f_10() {
    // DEV-F-10 (part): checks the call and subscription imports of a mod that imports a
    // provider; not grants, exports or events.
    let t = tempfile::tempdir().unwrap();
    for slug in ["consumer", "provider"] {
        assert_eq!(run(t.path(), &["new", slug, "--json"]).0, 0);
    }
    let dir = t.path().join("consumer");
    // Absolute: a relative provider is read from the process's folder in-process.
    let provider = t.path().join("provider");
    assert_eq!(
        run(&dir, &["add", provider.to_str().unwrap(), "--json"]).0,
        0
    );
    let world = fs::read_to_string(dir.join("wit/world.wit")).unwrap();
    fs::write(
        dir.join("wit/world.wit"),
        world.replace(
            "world consumer {",
            "world consumer {\n  import mods:provider/api@0.1.0;",
        ),
    )
    .unwrap();
    let (c, v) = run(&dir, &["check", "--json"]);
    assert_eq!(c, 0, "{v}");
    assert_eq!(v["result"]["calls"], json!(["mods:provider/api@0.1.0"]));
    assert_eq!(v["result"]["subscriptions"], json!([]));
}
#[test]
fn ac1_wit_syntax_error_has_file_line_and_column_dev_f_2() {
    // DEV-F-2 (part): checks the code, file, line and column of a WIT syntax error; not its
    // message or fix.
    let t = tempfile::tempdir().unwrap();
    assert_eq!(run(t.path(), &["new", "hello", "--json"]).0, 0);
    let dir = t.path().join("hello");
    fs::write(
        dir.join("wit/world.wit"),
        "package mods:hello@0.1.0;\n\nworld hello {\n  @\n}\n",
    )
    .unwrap();
    let (c, v) = run(&dir, &["check", "--json"]);
    assert_eq!(c, 1, "{v}");
    assert_eq!(v["errors"][0]["code"], "mod.invalid");
    assert_eq!(v["errors"][0]["file"], "wit/world.wit");
    assert_eq!(v["errors"][0]["line"], 5, "{v}");
    assert_eq!(v["errors"][0]["column"], 1, "{v}");
}
#[cfg(unix)] // Uses a POSIX symlink fixture.
#[test]
fn ac1_check_reports_pkg_hidden_rule_and_dev_link_scan_together_dev_f_9_dev_f_11() {
    // DEV-F-9 (part): checks that one report holds two violations, dev's and pkg's, each
    // with its file; not the result of a passing check.
    // DEV-F-11 (part): checks that a symbolic link is refused and named; not the other items.
    let t = tempfile::tempdir().unwrap();
    assert_eq!(run(t.path(), &["new", "hello", "--json"]).0, 0);
    let dir = t.path().join("hello");
    // A hidden folder under ui/ holding a link: pkg's Mod::read refuses it at the hidden folder.
    fs::create_dir(dir.join("ui/.cache")).unwrap();
    std::os::unix::fs::symlink("missing", dir.join("ui/.cache/link")).unwrap();
    let (c, v) = run(&dir, &["check", "--json"]);
    assert_eq!(c, 1, "{v}");
    let errors = v["errors"].as_array().unwrap();
    // dev's link scan names the link itself ...
    assert!(
        errors
            .iter()
            .any(|e| e["code"] == "mod.symlink" && e["file"] == "ui/.cache/link"),
        "{v}"
    );
    // ... and pkg's rule is reported as pkg gives it, at the hidden path, after dev's.
    assert_eq!(errors.len(), 2, "{v}");
    assert_eq!(errors[0]["code"], "mod.symlink", "{v}");
    assert_eq!(errors[1]["code"], "mod.invalid", "{v}");
    assert_eq!(errors[1]["file"], "ui/.cache", "{v}");
    assert!(
        errors[1]["message"]
            .as_str()
            .unwrap()
            .contains("a hidden directory contains a symbolic link"),
        "{v}"
    );
}

/// S181 (#69): a failing `check --dir X` ends its `next` in the rerun with `--dir X`.
#[test]
fn s181_69_check_next_carries_the_given_dir() {
    let t = tempfile::tempdir().unwrap();
    assert_eq!(run(t.path(), &["new", "hello", "--json"]).0, 0);
    let dir = t.path().join("hello").canonicalize().unwrap();
    fs::write(dir.join("mod.toml"), "name = \"Hello\"\n").unwrap();
    let (c, v) = run(t.path(), &["--dir", "hello", "check", "--json"]);
    assert_eq!(c, 1, "{v}");
    let rerun = format!(
        "watane-dev check --json --dir {}",
        crate::support::shell_path(&dir)
    );
    assert_eq!(v["next"], format!("Fix the errors, then run: {rerun}"));
}

/// A mod from `new` with `wit/deps/books/` made ready for a replaced `world.wit`.
#[cfg(unix)]
fn mod_with_deps_folder(root: &Path) -> std::path::PathBuf {
    assert_eq!(run(root, &["new", "hello", "--json"]).0, 0);
    let dir = root.join("hello");
    fs::create_dir_all(dir.join("wit/deps/books")).unwrap();
    dir
}

#[cfg(unix)] // Uses a POSIX symlink fixture.
#[test]
fn ac1_check_reports_deps_world_wit_link_without_reading_it() {
    let t = tempfile::tempdir().unwrap();
    let dir = mod_with_deps_folder(t.path());
    let outside = t.path().join("outside.wit");
    fs::write(&outside, "package mods:leakedpackage@1.0.0;\nworld w {}\n").unwrap();
    std::os::unix::fs::symlink(&outside, dir.join("wit/deps/books/world.wit")).unwrap();
    let (c, v) = run(&dir, &["check", "--json"]);
    assert_eq!(c, 1, "{v}");
    assert!(
        v["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| { e["code"] == "mod.symlink" && e["file"] == "wit/deps/books/world.wit" }),
        "{v}"
    );
    assert!(!v.to_string().contains("leakedpackage"), "{v}");
}

/// Runs `check` on a thread; on a miss unblocks the FIFO so the thread can end.
#[cfg(unix)]
fn check_returns_with_error(dir: &Path, fifo: &Path) {
    use std::os::unix::fs::OpenOptionsExt;
    // O_NONBLOCK: a write open with no reader fails at once (ENXIO) instead of blocking.
    #[cfg(target_os = "linux")]
    const O_NONBLOCK: i32 = 0o4000;
    #[cfg(not(target_os = "linux"))]
    const O_NONBLOCK: i32 = 0x4;
    let (tx, rx) = std::sync::mpsc::channel();
    let d = dir.to_path_buf();
    let worker = std::thread::spawn(move || tx.send(run(&d, &["check", "--json"])).unwrap());
    let returned = rx.recv_timeout(std::time::Duration::from_secs(20));
    if returned.is_err() {
        // A worker blocked opening the FIFO is released; one blocked elsewhere is left
        // running, so the miss panics below instead of hanging in cleanup.
        let opened = fs::OpenOptions::new()
            .write(true)
            .custom_flags(O_NONBLOCK)
            .open(fifo);
        if opened.is_err() {
            panic!("check blocked on a FIFO under wit/deps, and not in its open");
        }
        drop(opened);
    }
    worker.join().unwrap();
    let (c, v) = returned.expect("check blocked on a FIFO under wit/deps");
    assert_ne!(c, 0, "{v}");
    assert_eq!(v["ok"], false, "{v}");
}

#[cfg(unix)] // Uses a POSIX FIFO fixture.
#[test]
fn ac2_check_returns_on_plain_fifo_deps_world_wit() {
    let t = tempfile::tempdir().unwrap();
    let dir = mod_with_deps_folder(t.path());
    let fifo = dir.join("wit/deps/books/world.wit");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    check_returns_with_error(&dir, &fifo);
}

#[cfg(unix)] // Uses POSIX FIFO and symlink fixtures.
#[test]
fn ac2_check_returns_on_link_to_fifo_deps_world_wit() {
    let t = tempfile::tempdir().unwrap();
    let dir = mod_with_deps_folder(t.path());
    let fifo = t.path().join("pipe");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    std::os::unix::fs::symlink(&fifo, dir.join("wit/deps/books/world.wit")).unwrap();
    check_returns_with_error(&dir, &fifo);
}

fn judge_mod(dir: &Path, toml_extra: &str) -> std::path::PathBuf {
    assert_eq!(run(dir, &["new", "rater", "--json"]).0, 0);
    let m = dir.join("rater");
    let deps = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../host/tests/fixtures/mods/accounts-v2/wit/deps");
    for package in [
        "wasi-cli",
        "wasi-clocks",
        "wasi-filesystem",
        "wasi-http",
        "wasi-random",
        "wasi-sockets",
    ] {
        let target = m.join("wit/deps").join(package);
        fs::create_dir_all(&target).unwrap();
        for entry in fs::read_dir(deps.join(package)).unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), target.join(entry.file_name())).unwrap();
        }
    }
    fs::copy(
        deps.join("watane-host/accounts.wit"),
        m.join("wit/deps/watane-host/accounts.wit"),
    )
    .unwrap();
    fs::write(
        m.join("mod.toml"),
        format!("name = \"Rater\"\nsummary = \"Rates\"\n{toml_extra}"),
    )
    .unwrap();
    m
}

#[test]
fn ac1_s241_check_accepts_judge_true_with_http_hosts() {
    let t = tempfile::tempdir().unwrap();
    let m = judge_mod(t.path(), "judge = true\n[http]\nhosts = [\"judge.test\"]\n");
    let world = fs::read_to_string(m.join("wit/world.wit")).unwrap();
    fs::write(
        m.join("wit/world.wit"),
        world.replace(
            "world rater {",
            "world rater {\n    import watane:host/accounts@0.2.0;",
        ),
    )
    .unwrap();
    let (c, v) = run(&m, &["check", "--json"]);
    assert_eq!(c, 0, "{v}");
    assert_eq!(v["ok"], true, "{v}");
    assert!(v["errors"].as_array().is_none_or(Vec::is_empty), "{v}");
    assert_eq!(v["result"]["judge"], true, "{v}");
}

#[test]
fn s574_check_refuses_legacy_host_import() {
    let t = tempfile::tempdir().unwrap();
    let m = judge_mod(t.path(), "");
    let world = m.join("wit/world.wit");
    let text = fs::read_to_string(&world).unwrap();
    fs::write(&world, text.replace("state@0.2.0", "state@0.1.0")).unwrap();
    let (code, value) = run(&m, &["check", "--json"]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["errors"][0]["code"], "mod.invalid");
    assert!(
        value["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("watane:host/state@0.1.0 is not accepted; move to watane:host@0.2.0"),
        "{value}"
    );
}

#[test]
fn regress_s574_specs_describe_no_legacy_host_surface() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for (doc, phrase) in [
        ("dev/TECHNICAL.md", "0.1.0 provider"),
        ("pkg/TECHNICAL.md", "`https-stream`"),
        ("host/claude/TECHNICAL.md", "act on host stream"),
        ("host/claude/FUNCTIONAL.md", "`https-stream.start`"),
        ("host/agent/FUNCTIONAL.md", "Given a host stream"),
        ("host/agent/FUNCTIONAL.md", "`https-stream.start`"),
        ("host/agent/FUNCTIONAL.md", "item call of a host stream"),
        ("host/agent/TECHNICAL.md", "`streams.cancel`"),
        ("host/agent/TECHNICAL.md", "| `streams`, starts |"),
        (
            "host/agent/TECHNICAL.md",
            "`consumer-failed`, `idle-timeout`, `replaced`, `lagging`, `gone` | stream outcomes",
        ),
        (
            "host/agent/TECHNICAL.md",
            "`not-granted`, `unknown-handle`, `unknown-tool`",
        ),
        ("host/agent/TECHNICAL.md", "delivered to Claude on fd 3"),
        (
            "host/agent/TECHNICAL.md",
            "a job of 19.5 or a `tools/call` on `/mcp/agent`",
        ),
        (
            "host/agent/TECHNICAL.md",
            "an `ended` or `ready`, an item call",
        ),
        ("host/agent/TECHNICAL.md", "once on the request's stream"),
        ("host/agent/FUNCTIONAL.md", "the stream's first item is"),
        (
            "host/agent/FUNCTIONAL.md",
            "end every live stream that used that account",
        ),
        (
            "host/claude/TECHNICAL.md",
            "they return a stream id at once",
        ),
        ("host/claude/TECHNICAL.md", "the lag clock bounds"),
        (
            "host/claude/TECHNICAL.md",
            "counts against its origin client's and the host's byte budgets",
        ),
        ("host/TECHNICAL.md", "the host functions of `streams`"),
        ("host/TECHNICAL.md", "MCP tokens on fd 3"),
        (
            "host/TECHNICAL.md",
            "the lag clock and the deferral backstop",
        ),
        ("host/TECHNICAL.md", "job keys and numbered items"),
        (
            "host/TECHNICAL.md",
            "requests and stream effects ride up the chain",
        ),
        ("host/TECHNICAL.md", "kept ask input (up to 64 asks"),
        ("host/TECHNICAL.md", "line takes the host's chains gate"),
        (
            "host/edge/TECHNICAL.md",
            "past it the connection's streams end `lagging`",
        ),
        (
            "host/edge/TECHNICAL.md",
            "there is no page queue and no 16 MiB limit",
        ),
        (
            "host/runtime/TECHNICAL.md",
            "retained only for internal stream accounting",
        ),
        ("spec/TECHNICAL.md", "MCP tokens on fd 3"),
        ("pkg/TECHNICAL.md", "on the stream a mod consumes"),
        (
            "pkg/TECHNICAL.md",
            "open, describe, call and close toolsets",
        ),
        ("dev/fakes/TECHNICAL.md", "supports both interface versions"),
    ] {
        let text = fs::read_to_string(root.join(doc)).unwrap();
        if text.contains(phrase) {
            found.push(format!("{doc}: {phrase}"));
        }
    }
    assert!(found.is_empty(), "0.1.0-only spec lines remain: {found:#?}");
}

#[test]
fn regress_s574_check_names_used_legacy_interface_without_dot() {
    let t = tempfile::tempdir().unwrap();
    let m = judge_mod(t.path(), "");
    let world = m.join("wit/world.wit");
    let text = fs::read_to_string(&world).unwrap();
    fs::write(
        &world,
        text.replace(
            "world rater {",
            "world rater {\n    use watane:host/claude-types@0.1.0.{decision};",
        ),
    )
    .unwrap();
    let (code, value) = run(&m, &["check", "--json"]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(
        value["errors"][0]["message"],
        "[wit] watane:host/claude-types@0.1.0 is not accepted; move to watane:host@0.2.0",
        "{value}"
    );
}

#[test]
fn ac2_s241_wrong_judge_marks_get_pkg_message_and_the_fix() {
    let fix = "Set judge in mod.toml to true only for the mod that keeps the judge key, with its host under [http] hosts; a mod that uses a judge does not carry it: remove the line and import the judge mod's interface (watane-dev add)";
    let t = tempfile::tempdir().unwrap();
    let m = judge_mod(t.path(), "judge = \"yes\"\n");
    for (extra, msg) in [
        (
            "judge = \"yes\"\n",
            "[mod-toml] `judge` must be true or false",
        ),
        ("judge = true\n", "[mod-toml] `judge` needs [http] hosts"),
    ] {
        fs::write(
            m.join("mod.toml"),
            format!("name = \"Rater\"\nsummary = \"Rates\"\n{extra}"),
        )
        .unwrap();
        let (c, v) = run(&m, &["check", "--json"]);
        assert_eq!(c, 1, "{v}");
        let e = &v["errors"][0];
        assert_eq!(e["code"], "mod.invalid", "{v}");
        assert_eq!(e["message"], msg, "{v}");
        assert_eq!(e["fix"], fix, "{v}");
    }
}
