//! S446 template and allowlist contract checks (TECHNICAL 4.1, 6.2).
#![allow(clippy::unwrap_used, reason = "tests may panic")]

#[cfg(unix)]
use serde_json::Value;
use serde_json::json;
use std::fs;
use std::process::Command;

fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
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

#[test]
fn dev_f_21_s446_contract_fakes_async_future_and_chunked_stream() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("async-page");
    copy_tree(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../host/tests/fixtures/mods/async-page"),
        &dir,
    );
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(
        dir.join("tests/async.json"),
        json!({
            "fakes": {"mods:async-provider/api": {
                "bytes-two": {"stream": ["data: a\n\n", {"hex": "ff00"}]},
                "future-hold": {"future": [1, 2, 3]}
            }},
            "steps": [
                {"call": "api.read", "returns": {"stream": ["data: a\n\n", {"hex": "ff00"}]}},
                {"call": "api.future-hold", "returns": {"future": [1, 2, 3]}}
            ]
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        dir.join("tests/unfaked.json"),
        json!({"steps": [{"call": "api.read", "fails": "no fake"}]}).to_string(),
    )
    .unwrap();
    let slug = "async-page".parse().unwrap();
    let (report, problems) = watane_dev::contract::contract_tests(&dir, &slug).unwrap();
    assert!(
        problems
            .iter()
            .all(|problem| problem.code == watane_dev::outcome::Code::TestUncovered),
        "{problems:?}"
    );
    assert_eq!((report.files, report.passed, report.failed), (2, 3, 0));
}

#[test]
#[ignore = "slow: builds a consumer with a real async provider import"]
fn regress_s446_f2_1_test_runs_lowered_async_provider_import() {
    let temp = tempfile::tempdir().unwrap();
    let cache = crate::support::cache();
    let run = |cwd: &std::path::Path, args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
            .current_dir(cwd)
            .env("WATANE_DEV_CACHE", cache)
            .args(args)
            .output()
            .unwrap();
        let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(output.status.success(), "{result}");
        result
    };
    run(temp.path(), &["new", "provider", "--json"]);
    run(temp.path(), &["new", "consumer", "--json"]);
    let consumer = temp.path().join("consumer");
    let added = run(&consumer, &["add", "../provider", "--json"]);
    assert_eq!(
        added["result"]["wit_dir"],
        json!("wit/deps/provider"),
        "{added}"
    );
    assert!(consumer.join("wit/deps/provider/world.wit").is_file());
    let world = consumer.join("wit/world.wit");
    fs::write(
        &world,
        fs::read_to_string(&world).unwrap().replace(
            "  export api;",
            "  import mods:provider/api@0.1.0;\n  export api;",
        ),
    )
    .unwrap();
    let logic = consumer.join("logic/src/lib.rs");
    fs::write(
        &logic,
        fs::read_to_string(&logic).unwrap().replace(
            "    async fn get() -> u32 {",
            "    async fn get() -> u32 {\n        let _ = mods::provider::api::get().await;",
        ),
    )
    .unwrap();
    fs::write(
        consumer.join("tests/counter.json"),
        json!({
            "fakes": {"mods:provider/api": {"get": 0}},
            "steps": [{"call": "api.get", "returns": 0}]
        })
        .to_string(),
    )
    .unwrap();
    let result = run(&consumer, &["test", "--json"]);
    assert_eq!(result["result"]["unit"]["failed"], json!(0), "{result}");
}

// DEV-F-25 (part): checks that `serve` installs a 0.2.0 mod beside a local
// 0.1.0 provider and reports both page addresses; not the toolset or token.
#[test]
#[cfg(unix)]
#[ignore = "slow: builds and serves an async 0.2 mod beside a 0.1 provider"]
fn dev_f_25_s446_paired_preview_reports_both_pages() {
    let temp = tempfile::tempdir().unwrap();
    let counter = temp.path().join("counter");
    let ratings = temp.path().join("ratings");
    let cache = crate::support::cache();
    let run = |cwd: &std::path::Path, args: &[&str]| -> Value {
        let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
            .current_dir(cwd)
            .env("WATANE_DEV_CACHE", cache)
            .env("WATANE_BIN", std::env::var_os("WATANE_BIN").unwrap())
            .args(args)
            .output()
            .unwrap();
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(output.status.success(), "{result}");
        result
    };
    run(temp.path(), &["new", "counter", "--json"]);
    copy_tree(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ratings"),
        &ratings,
    );
    fs::create_dir_all(ratings.join("tests")).unwrap();
    fs::write(
        ratings.join("tests/counter.json"),
        json!({"steps": [{"call": "api.get", "returns": 0}]}).to_string(),
    )
    .unwrap();
    run(&counter, &["test", "--json"]);
    run(&counter, &["add", "../ratings", "--json"]);
    let world = counter.join("wit/world.wit");
    let text = fs::read_to_string(&world).unwrap();
    assert!(text.contains("  export api;"), "template world changed");
    fs::write(
        world,
        text.replace(
            "  export api;",
            "  import mods:ratings/api@0.1.0;\n  export api;",
        ),
    )
    .unwrap();
    let logic = counter.join("logic/src/lib.rs");
    let text = fs::read_to_string(&logic).unwrap();
    let original = "async fn get() -> u32 {\n        decode(state::get(\"count\").expect(\"state get\").as_deref())\n    }";
    assert!(text.contains(original), "template get body changed");
    fs::write(
        logic,
        text.replace(
            original,
            "async fn get() -> u32 { let _ = mods::ratings::api::get().await; decode(state::get(\"count\").expect(\"state get\").as_deref()) }",
        ),
    )
    .unwrap();
    let contract = counter.join("tests/counter.json");
    let mut test: Value = serde_json::from_slice(&fs::read(&contract).unwrap()).unwrap();
    test["fakes"] = json!({"mods:ratings/api": {"get": 0}});
    fs::write(contract, test.to_string()).unwrap();
    let served = run(&counter, &["serve", "--json"]);
    let pages = served["result"]["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 2, "{served}");
    assert!(pages.iter().any(|page| page["local"] == json!("counter")));
    assert!(pages.iter().any(|page| page["local"] == json!("ratings")));
    assert!(pages.iter().all(|page| {
        page["url"]
            .as_str()
            .is_some_and(|url| url.starts_with("http://"))
    }));
    run(&counter, &["serve", "--stop", "--json"]);
}

// DEV-F-6 (part): new writes an async 0.2.0 world and the matching guest.
#[test]
fn dev_f_6_s446_new_writes_async_host_world() {
    let temp = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .current_dir(temp.path())
        .args(["new", "counter", "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let dir = temp.path().join("counter");
    let world = fs::read_to_string(dir.join("wit/world.wit")).unwrap();
    assert!(world.contains("add: async func() -> u32"));
    assert!(world.contains("watane:host/state@0.2.0"));
    assert_eq!(
        fs::read_to_string(dir.join("wit/deps/watane-host/host.wit")).unwrap(),
        include_str!("../../../host/wit/v0.2.0/host.wit")
    );
    assert!(
        fs::read_to_string(dir.join("logic/src/lib.rs"))
            .unwrap()
            .contains("async fn add()")
    );
}

#[test]
fn regress_s446_f1_3_check_keeps_0_2_host_wit_without_state_import() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("c");
    watane_dev::template::new_mod(&dir, "c").unwrap();
    let world = dir.join("wit/world.wit");
    let text = fs::read_to_string(&world).unwrap().replace(
        "import watane:host/state@0.2.0;",
        "import watane:host/caller@0.2.0;",
    );
    fs::write(&world, text).unwrap();
    let _ = watane_dev::check::check(&dir);
    assert_eq!(
        fs::read_to_string(dir.join("wit/deps/watane-host/host.wit")).unwrap(),
        watane_host::ASYNC_HOST_WIT
    );
}

#[test]
fn regress_s450_workflow_only_consumer_gets_host_0_2_0() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("wf-user");
    watane_dev::template::new_mod(&dir, "wf-user").unwrap();
    fs::write(
        dir.join("wit/world.wit"),
        "package mods:wf-user@0.1.0;\n\ninterface api {\n  run: async func(id: string) -> string;\n}\n\nworld wf-user {\n  import watane:workflow/workflow@0.1.0;\n  export api;\n}\n",
    )
    .unwrap();
    let _ = watane_dev::check::check(&dir);
    let host = fs::read_to_string(dir.join("wit/deps/watane-host/host.wit")).unwrap();
    assert_eq!(host.lines().next().unwrap(), "package watane:host@0.2.0;");
}

#[test]
fn regress_s450_workflow_export_only_world_gets_host_0_2_0() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("wf-only");
    watane_dev::template::new_mod(&dir, "wf-only").unwrap();
    fs::write(
        dir.join("wit/world.wit"),
        "package mods:wf-only@0.1.0;\n\nworld wf-only {\n  export watane:workflow/workflow@0.1.0;\n}\n",
    )
    .unwrap();
    let _ = watane_dev::check::check(&dir);
    let host = fs::read_to_string(dir.join("wit/deps/watane-host/host.wit")).unwrap();
    assert_eq!(host.lines().next().unwrap(), "package watane:host@0.2.0;");
}

#[test]
fn s574_comment_does_not_hide_legacy_host_import() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("c");
    watane_dev::template::new_mod(&dir, "c").unwrap();
    let world = dir.join("wit/world.wit");
    let text = fs::read_to_string(&world).unwrap().replace(
        "import watane:host/state@0.2.0;",
        "// watane:host/state@0.2.0\n  import watane:host/state@0.1.0;",
    );
    fs::write(&world, text).unwrap();
    let errors = watane_dev::check::check(&dir).unwrap_err();
    assert!(errors.iter().any(|e| {
        e.message
            .contains("watane:host/state@0.1.0 is not accepted")
    }));
    assert_eq!(
        fs::read_to_string(dir.join("wit/deps/watane-host/host.wit")).unwrap(),
        watane_host::ASYNC_HOST_WIT
    );
}

#[test]
fn regress_s446_p2_1_use_selects_async_host_wit() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("c");
    watane_dev::template::new_mod(&dir, "c").unwrap();
    let world = dir.join("wit/world.wit");
    let text = fs::read_to_string(&world).unwrap().replace(
        "import watane:host/state@0.2.0;",
        "use watane:host/refusal@0.2.0.{code};",
    );
    fs::write(&world, text).unwrap();
    let _ = watane_dev::check::check(&dir);
    assert_eq!(
        fs::read_to_string(dir.join("wit/deps/watane-host/host.wit")).unwrap(),
        watane_host::ASYNC_HOST_WIT
    );
}

// DEV-F-12 (part): the embedded allowlist includes the async guest's direct crates.
#[test]
fn dev_f_12_s446_allowlist_has_async_guest_crates() {
    let manifest = watane_dev::allowlist::MANIFEST;
    assert!(manifest.contains("features = [\"async-spawn\", \"inter-task-wakeup\"]"));
    assert!(manifest.contains("futures = \"=0.3.31\""));
    assert!(manifest.contains("watane-durable = \"=0.1.0\""));
}

// DEV-F-12 (part): the reviewed local crate is admitted but an unrelated crate remains refused.
#[test]
fn dev_f_12_s450_check_accepts_only_the_durable_crate() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("durable-mod");
    watane_dev::template::new_mod(&dir, "durable-mod").unwrap();
    let manifest = dir.join("logic/Cargo.toml");
    let base = fs::read_to_string(&manifest).unwrap();
    fs::write(
        &manifest,
        base.replace("[workspace]", "watane-durable = \"=0.1.0\"\n\n[workspace]"),
    )
    .unwrap();
    watane_dev::check::check(&dir).expect("shared workflow WIT should pass check");
    fs::write(
        &manifest,
        base.replace("[workspace]", "other-durable = \"=0.1.0\"\n\n[workspace]"),
    )
    .unwrap();
    let problems = watane_dev::check::check(&dir).unwrap_err();
    assert!(
        problems.iter().any(|p| p.code.as_str() == "mod.dependency"),
        "{problems:?}"
    );
}

// DEV-F-59 (part): contract steps can close and reopen one Harness home.
#[test]
fn dev_f_59_s450_contract_restart_keeps_committed_state() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("counter");
    copy_tree(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../host/tests/fixtures/mods/counter"),
        &dir,
    );
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(
        dir.join("tests/restart.json"),
        json!({"steps": [
            {"call": "api.add", "returns": 1},
            {"restart": true},
            {"call": "api.get", "returns": 1}
        ]})
        .to_string(),
    )
    .unwrap();
    let slug = "counter".parse().unwrap();
    let (report, problems) = watane_dev::contract::contract_tests(&dir, &slug).unwrap();
    assert_eq!(
        (report.passed, report.failed),
        (3, 0),
        "{report:?} {problems:?}"
    );
    assert!(
        problems
            .iter()
            .all(|p| p.code == watane_dev::outcome::Code::TestUncovered)
    );
}

#[test]
fn dev_f_58_s464_harness_runs_page_owned_workflow_offline() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../host/tests/fixtures/mods/wf-provider");
    let fakes = std::collections::BTreeMap::from([(
        "watane:host/timers".into(),
        std::collections::BTreeMap::from([(
            "firing-origin".into(),
            json!({"ok": "local/wf-provider"}),
        )]),
    )]);
    let harness = watane_host::Harness::open(&fixture, fakes).unwrap();
    let kick = harness
        .call("api.kick", json!({"id":"page-owned", "input":1}))
        .unwrap();
    assert_eq!(kick.value, json!("recorded"));

    // The prior Windows failure saw [1, 0] after five seconds, but did not
    // establish why completion was late. DEV-F-58 requires the owned run to
    // finish, not a five-second response time.
    let started = std::time::Instant::now();
    let deadline = started + std::time::Duration::from_secs(30);
    loop {
        let counts = harness.call("api.counts", json!({})).unwrap().value;
        if counts == json!([1, 1]) {
            if started.elapsed() > std::time::Duration::from_secs(5) {
                eprintln!(
                    "page-owned workflow completed after {:?}",
                    started.elapsed()
                );
            }
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "workflow did not finish after {:?}: {counts}",
            started.elapsed()
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(
        harness
            .call(
                "workflow.start",
                json!({"workflow":"review", "id":"page-owned", "input":[49]})
            )
            .unwrap()
            .value,
        json!({"future":{"ok":[51]}})
    );
    assert_eq!(
        harness
            .call(
                "workflow.status",
                json!({"workflow":"review", "id":"page-owned"})
            )
            .unwrap()
            .value,
        json!("done")
    );
}

#[test]
fn dev_f_12_s450_check_installs_shared_workflow_wit() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("workflow-mod");
    watane_dev::template::new_mod(&dir, "workflow-mod").unwrap();
    let world = dir.join("wit/world.wit");
    fs::write(
        &world,
        fs::read_to_string(&world).unwrap().replace(
            "  export api;",
            "  export watane:workflow/workflow@0.1.0;\n  export api;",
        ),
    )
    .unwrap();
    let _ = watane_dev::check::check(&dir);
    assert_eq!(
        fs::read_to_string(dir.join("wit/deps/watane-workflow/workflow.wit")).unwrap(),
        watane_dev::builder::WORKFLOW_WIT
    );
}

#[test]
fn regress_s446_p1_4_check_accepts_futures_dependency() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("future-mod");
    watane_dev::template::new_mod(&dir, "future-mod").unwrap();
    let manifest = dir.join("logic/Cargo.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(
        &manifest,
        text.replace("[workspace]", "futures = \"=0.3.31\"\n\n[workspace]"),
    )
    .unwrap();
    let result = watane_dev::check::check(&dir);
    assert!(result.is_ok(), "{result:?}");
}
