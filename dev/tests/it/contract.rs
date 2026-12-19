#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::in_process;

use crate::support;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// `contract_tests` without its warnings: these tests rewrite the fixture's steps and are not
/// about the `test.uncovered` warning of the functions their steps leave out (DEV-F-24).
fn run_contract(
    dir: &std::path::Path,
    slug: &watane_pkg::Slug,
) -> Result<
    (
        watane_dev::contract::ContractReport,
        Vec<watane_dev::outcome::Problem>,
    ),
    Vec<watane_dev::outcome::Problem>,
> {
    watane_dev::contract::contract_tests(dir, slug).map(|(report, mut problems)| {
        problems.retain(|p| p.code != watane_dev::outcome::Code::TestUncovered);
        (report, problems)
    })
}

struct Fixture {
    _temp: tempfile::TempDir,
    dir: PathBuf,
    cache: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("counter");
        let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
            .args(["new", "counter", "--json", "--dir"])
            .arg(&dir)
            .output()
            .unwrap();
        assert!(output.status.success());
        Self {
            _temp: temp,
            dir,
            cache: support::cache().to_path_buf(),
        }
    }
    fn run(&self, name: &str) -> (i32, Value) {
        in_process::dev(
            &self.dir,
            &[name, "--json"],
            &[
                ("WATANE_DEV_CACHE", Some(self.cache.as_os_str())),
                ("WATANE_DEV_UNIT_SECONDS", None),
            ],
        )
    }
    fn steps(&self, steps: Value) {
        fs::write(
            self.dir.join("tests/counter.json"),
            json!({"steps":steps}).to_string(),
        )
        .unwrap();
    }
}

#[test]
#[ignore = "slow: full template pipeline verifies unit counts and compiled component export"]
fn ac1_template_counts_and_component_export() {
    let f = Fixture::new();
    let steps: usize = fs::read_dir(f.dir.join("tests"))
        .unwrap()
        .map(|entry| {
            let value: Value =
                serde_json::from_slice(&fs::read(entry.unwrap().path()).unwrap()).unwrap();
            value["steps"].as_array().unwrap().len()
        })
        .sum();
    let counted = Command::new("grep")
        .args(["-Ec", r"#\[test\]"])
        .arg(f.dir.join("logic/src/lib.rs"))
        .output()
        .unwrap();
    assert!(counted.status.success());
    let units: u64 = String::from_utf8(counted.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let (code, v) = f.run("test");
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["result"]["contract"]["passed"], steps);
    assert_eq!(v["result"]["contract"]["files"], 1);
    assert_eq!(v["result"]["contract"]["failed"], 0);
    assert_eq!(v["result"]["unit"]["passed"], units);
    // The template's contract calls every function it exports (DEV-F-24).
    assert_eq!(v["warnings"], json!([]), "{v}");
    let engine = wasmtime::Engine::default();
    let component =
        wasmtime::component::Component::from_file(&engine, f.dir.join("logic.wasm")).unwrap();
    assert!(
        component
            .component_type()
            .exports(&engine)
            .any(|(name, _)| name == "mods:counter/api@0.1.0")
    );
}

#[test]
#[ignore = "slow: compiles a real async component to test the linker hook and Harness warning drain"]
fn s564_dev_f_62_state_write_after_await_warns_only_for_stale_read() {
    let f = Fixture::new();
    fs::create_dir_all(f.dir.join("wit/deps/peer")).unwrap();
    fs::write(
        f.dir.join("wit/deps/peer/world.wit"),
        r#"package mods:peer@0.1.0;
interface api { tick: async func() -> u32; }
world peer { export api; }
"#,
    )
    .unwrap();
    fs::write(f.dir.join("deps.json"), r#"{"mods:peer":null}"#).unwrap();
    fs::write(
        f.dir.join("wit/world.wit"),
        r#"package mods:counter@0.1.0;
interface api {
    stale: async func() -> u32;
    committed: async func() -> u32;
    fresh: async func() -> u32;
    overlaid: async func() -> u32;
    commit-then-read: async func() -> u32;
}
world counter {
    import watane:host/state@0.2.0;
    import mods:peer/api@0.1.0;
    export api;
}
"#,
    )
    .unwrap();
    fs::write(
        f.dir.join("logic/src/lib.rs"),
        r#"//! Contract state observation fixture (TECHNICAL 8).
wit_bindgen::generate!({ path: "../wit", world: "counter", generate_all });
use exports::mods::counter::api::Guest;
use watane::host::state;
struct Mod;
impl Guest for Mod {
    async fn stale() -> u32 {
        let value = state::get("count").unwrap();
        mods::peer::api::tick().await;
        state::put("count", value.as_deref().unwrap_or(b"1")).unwrap();
        7
    }
    async fn committed() -> u32 {
        let value = state::get("count").unwrap();
        state::put("count", value.as_deref().unwrap_or(b"1")).unwrap();
        state::commit().unwrap();
        mods::peer::api::tick().await;
        state::put("count", b"2").unwrap();
        7
    }
    async fn fresh() -> u32 {
        let _ = state::get("count").unwrap();
        mods::peer::api::tick().await;
        let value = state::get("count").unwrap();
        state::put("count", value.as_deref().unwrap_or(b"1")).unwrap();
        7
    }
    async fn commit_then_read() -> u32 {
        let _ = state::get("count").unwrap();
        mods::peer::api::tick().await;
        state::commit().unwrap();
        let value = state::get("count").unwrap();
        state::put("count", value.as_deref().unwrap_or(b"1")).unwrap();
        7
    }
    async fn overlaid() -> u32 {
        let value = state::get("count").unwrap();
        state::put("count", value.as_deref().unwrap_or(b"1")).unwrap();
        mods::peer::api::tick().await;
        let value = state::get("count").unwrap();
        state::put("count", value.as_deref().unwrap_or(b"1")).unwrap();
        7
    }
}
export!(Mod);
"#,
    )
    .unwrap();
    fs::write(
        f.dir.join("tests/counter.json"),
        "{\n  \"fakes\": {\"mods:peer/api\": {\"tick\": 7}},\n  \"steps\": [\n    {\"call\": \"api.stale\", \"returns\": 7},\n    {\"call\": \"api.stale\", \"returns\": 7},\n    {\"call\": \"api.committed\", \"returns\": 7},\n    {\"call\": \"api.fresh\", \"returns\": 7},\n    {\"call\": \"api.overlaid\", \"returns\": 7},\n    {\"call\": \"api.commit-then-read\", \"returns\": 7}\n  ]\n}\n",
    )
    .unwrap();
    let (code, report) = f.run("test");
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["result"]["contract"]["passed"], 6, "{report}");
    let warnings = report["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 4, "{report}");
    for (warning, handler, line) in [
        (&warnings[0], "api.stale", 4),
        (&warnings[1], "api.stale", 5),
        (&warnings[2], "api.fresh", 7),
    ] {
        assert_eq!(warning["code"], "test.state_await_write");
        assert_eq!(
            warning["message"],
            format!(
                "{handler} reads state key `count` before awaiting `mods:peer/api.tick` and writes it afterward"
            )
        );
        assert_eq!(
            warning["fix"],
            "Write `count` and commit before awaiting `mods:peer/api.tick`, or commit, then read `count` again after it"
        );
        assert_eq!(warning["file"], "tests/counter.json");
        assert_eq!(warning["line"], line);
    }
    assert_eq!(warnings[3]["code"], "test.state_await_write");
    assert_eq!(
        warnings[3]["message"],
        "api.overlaid reads state key `count` before awaiting `mods:peer/api.tick` and writes it afterward"
    );
    assert_eq!(
        warnings[3]["fix"],
        "Write `count` and commit before awaiting `mods:peer/api.tick`"
    );
    assert_eq!(warnings[3]["file"], "tests/counter.json");
    assert_eq!(warnings[3]["line"], 8);
}

#[test]
#[cfg_attr(
    windows,
    ignore = "slow: S457 full pipeline repairs changed logic after unit and contract failures"
)]
fn ac2_broken_add_reports_step_and_can_be_fixed_dev_f_18() {
    // DEV-F-18 (part): checks that one `test` run reports both the failing unit test (in
    // `next`) and the failing contract step; not the counts of a passing run.
    let f = Fixture::new();
    let path = f.dir.join("logic/src/lib.rs");
    let original = fs::read_to_string(&path).unwrap();
    assert_eq!(original.matches("count.saturating_add(1)").count(), 1);
    fs::write(
        &path,
        original.replace("count.saturating_add(1)", "count.saturating_add(2)"),
    )
    .unwrap();
    let (code, v) = f.run("test");
    assert_eq!(code, 1, "{v}");
    let error = v["errors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["code"] == "test.contract")
        .expect("contract error");
    assert_eq!(
        error["message"],
        "tests/counter.json step 2 (api.add): expected 1, got 2"
    );
    assert_eq!(error["file"], "tests/counter.json");
    let failure = &v["result"]["contract"]["failures"][0];
    for (key, expected) in [
        ("file", json!("tests/counter.json")),
        ("step", json!(2)),
        ("call", json!("api.add")),
        ("expected", json!(1)),
        ("got", json!(2)),
    ] {
        assert_eq!(failure[key], expected, "{v}");
    }
    assert_eq!(
        v["next"],
        "Fix the unit test tests::counts_up_and_stays_at_the_maximum, then run: watane-dev test --json"
    );
    fs::write(path, original).unwrap();
    assert_eq!(f.run("test").0, 0);
}

#[test]
#[ignore = "slow: full template pipeline proves contract failure wiring through the test command"]
fn ac3_literal_fresh_counter_failure_and_fresh_state_per_file_dev_f_20() {
    // DEV-F-20 (part): checks that each contract file starts from fresh state; not that the
    // host holds only the mod under test, nor that it is the runtime of an installed mod.
    let f = Fixture::new();
    f.steps(json!([{ "call": "api.add", "returns": 2 }]));
    // Runs before counter.json, and must not change its initial state.
    fs::write(
        f.dir.join("tests/a.json"),
        r#"{"steps":[{"call":"api.add","returns":1}]}"#,
    )
    .unwrap();
    let (code, v) = f.run("test");
    assert_eq!(code, 1, "{v}");
    assert_eq!(
        v["errors"][0]["message"],
        "tests/counter.json step 1 (api.add): expected 2, got 1"
    );
    assert_eq!(v["result"]["contract"]["files"], 2);
    assert_eq!(v["result"]["contract"]["passed"], 1);
    assert_eq!(v["result"]["contract"]["failed"], 1);
}

#[test]
fn ac6_bad_contract_file_names_file() {
    let f = prebuilt_recommendations();
    fs::write(f.dir.join("tests/counter.json"), "{").unwrap();
    let (_, errors) = run_contract(&f.dir, &"recommendations".parse().unwrap()).unwrap();
    assert_eq!(errors[0].code.as_str(), "test.contract_file");
    assert_eq!(errors[0].file.as_deref(), Some("tests/counter.json"));
}

#[cfg(unix)] // This tests the Unix preview pipeline.
#[test]
#[ignore = "slow: full serve pipeline gates preview creation on contracts"]
fn ac8_serve_does_not_start_preview_for_failed_or_absent_contracts_dev_f_25() {
    // DEV-F-25 (part): checks that `serve` tests the mod first and starts no preview when a
    // contract fails or is missing; not a started preview or its report.
    let f = Fixture::new();
    let hash = blake3::hash(f.dir.canonicalize().unwrap().as_os_str().as_encoded_bytes()).to_hex();
    let preview = f.cache.join(format!("previews/counter-{}", &hash[..8]));
    f.steps(json!([{"call":"api.add","returns":2}]));
    let (code, v) = f.run("serve");
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["errors"][0]["code"], "test.contract");
    assert!(!preview.exists());
    fs::remove_file(f.dir.join("tests/counter.json")).unwrap();
    let (code, v) = f.run("serve");
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["errors"][0]["code"], "mod.no_contract_tests");
    assert!(!preview.exists());
}

fn prebuilt_recommendations() -> Fixture {
    fn copy(from: &std::path::Path, to: &std::path::Path) {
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
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("recommendations");
    copy(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/recommendations"),
        &dir,
    );
    Fixture {
        cache: temp.path().join("cache"),
        _temp: temp,
        dir,
    }
}

#[test]
fn s270_importer_reemit_contract_runs_with_watane_dev_test() {
    let temp = tempfile::tempdir().unwrap();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/follow");
    let (code, report) = in_process::dev(
        &dir,
        &["test", "--json"],
        &[("WATANE_DEV_CACHE", Some(temp.path().as_os_str()))],
    );
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["result"]["contract"]["files"], 1);
    assert_eq!(report["result"]["contract"]["passed"], 1);
    assert_eq!(report["result"]["contract"]["failed"], 0);
}

#[test]
fn ac1_s11_fake_answers_provider_call_dev_f_21() {
    // DEV-F-21 (part): checks that the file's fake answers a call to another package's
    // interface; not a call with no fake.

    let f = prebuilt_recommendations();
    let path = f.dir.join("tests/books.json");
    fs::write(&path, json!({"fakes":{"mods:reading-list/books":{"all":["Dune"]}},"steps":[{"call":"api.all","returns":["Dune"]}]}).to_string()).unwrap();
    let m = watane_pkg::Mod::read(&f.dir).unwrap();
    let (report, problems) = run_contract(&f.dir, m.slug()).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(report.passed, 1);
    assert_eq!(report.failed, 0);
    assert!(report.failures.is_empty());
}

#[test]
fn ac6_contract_recovery_names_file_step_and_call() {
    let f = prebuilt_recommendations();
    fs::write(
        f.dir.join("tests/books.json"),
        r#"{"steps":[{"call":"api.all","returns":["Dune"]}]}"#,
    )
    .unwrap();
    let (_, errors) = run_contract(&f.dir, &"recommendations".parse().unwrap()).unwrap();
    assert_eq!(
        errors[0].fix.as_deref(),
        Some("Fix tests/books.json step 1 (api.all), then run: watane-dev test --json")
    );
}

#[test]
fn ac1_s11_missing_fake_fails_dev_f_21() {
    // DEV-F-21 (part): checks that a call with no fake fails its step with "no fake"; not a
    // fake's answer.

    let f = prebuilt_recommendations();
    let path = f.dir.join("tests/books.json");
    fs::write(path, r#"{"steps":[{"call":"api.all","returns":["Dune"]}]}"#).unwrap();
    let m = watane_pkg::Mod::read(&f.dir).unwrap();
    let (report, problems) = run_contract(&f.dir, m.slug()).unwrap();
    assert_eq!(report.passed, 0);
    assert_eq!(report.failed, 1);
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].code.as_str(), "test.contract");
    assert!(problems[0].message.contains("no fake"), "{problems:?}");
    assert!(
        report.failures[0]
            .got
            .as_ref()
            .unwrap()
            .as_str()
            .unwrap()
            .contains("no fake")
    );
}

#[test]
fn ac2_s11_deliver_retains_state_and_emits() {
    let f = prebuilt_recommendations();
    let m = watane_pkg::Mod::read(&f.dir).unwrap();
    let (report, problems) = run_contract(&f.dir, m.slug()).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(report.passed, 3);
    assert_eq!(report.failed, 0);
    assert!(report.failures.is_empty());
}

#[test]
fn ac2_s11_deliver_compares_emitted_events_dev_f_22() {
    // DEV-F-22 (part): checks that a step fails when the events it names differ from the
    // emitted ones; not the comparison of a result or a failure.
    let f = prebuilt_recommendations();
    let path = f.dir.join("tests/books.json");
    fs::write(
        &path,
        r#"{"steps":[{"deliver":"events.added","args":{"title":"Emma"},"emits":[]}]}"#,
    )
    .unwrap();
    let m = watane_pkg::Mod::read(&f.dir).unwrap();
    let (report, problems) = run_contract(&f.dir, m.slug()).unwrap();
    assert_eq!(report.passed, 0);
    assert_eq!(report.failed, 1);
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].code.as_str(), "test.contract");
    assert_eq!(
        report.failures[0].got,
        Some(json!([{"event":"mods:recommendations/changes.received","args":{"title":"Emma"}}]))
    );
}

#[test]
fn ac4_misspelled_deliver_lists_the_real_function_names() {
    let f = prebuilt_recommendations();
    fs::write(
        f.dir.join("tests/books.json"),
        json!({"steps":[{"deliver":"events.addd"}]}).to_string(),
    )
    .unwrap();
    let m = watane_pkg::Mod::read(&f.dir).unwrap();
    let (_, problems) = run_contract(&f.dir, m.slug()).unwrap();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0]
            .message
            .contains("; the subscription functions: events.added\""),
        "{problems:?}"
    );
}

#[test]
fn ac2_s11_deliver_rejects_non_subscription() {
    let f = prebuilt_recommendations();
    let path = f.dir.join("tests/books.json");
    fs::write(
        &path,
        json!({"steps":[{"deliver":"api.received"}]}).to_string(),
    )
    .unwrap();
    let m = watane_pkg::Mod::read(&f.dir).unwrap();
    let (report, problems) = run_contract(&f.dir, m.slug()).unwrap();
    assert_eq!(report.passed, 0);
    assert_eq!(report.failed, 1);
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].code.as_str(), "test.contract");
    assert!(problems[0].message.contains("no_function"), "{problems:?}");
    // The mod's own api is an export but not a subscription, so it is not listed.
    assert!(
        problems[0]
            .message
            .contains("; the subscription functions: events.added\""),
        "{problems:?}"
    );
}

#[test]
#[ignore = "slow: builds two provider WIT exports to prove qualified delivery and per-provider coverage through watane-dev test"]
fn regress_s588_qualified_deliver_selects_each_provider_in_cli() {
    let f = Fixture::new();
    for provider in ["alpha", "beta"] {
        let dep = f.dir.join(format!("wit/deps/{provider}"));
        fs::create_dir_all(&dep).unwrap();
        fs::write(
            dep.join("world.wit"),
            format!(
                "package mods:{provider}@0.1.0;\ninterface events {{ added: func() -> string; }}\nworld {provider} {{ import events; }}\n"
            ),
        )
        .unwrap();
    }
    fs::write(
        f.dir.join("deps.json"),
        r#"{"mods:alpha":null,"mods:beta":null}"#,
    )
    .unwrap();
    let world = f.dir.join("wit/world.wit");
    fs::write(
        &world,
        fs::read_to_string(&world).unwrap().replace(
            "  export api;",
            "  export mods:alpha/events@0.1.0;\n  export mods:beta/events@0.1.0;\n  export api;",
        ),
    )
    .unwrap();
    let logic = f.dir.join("logic/src/lib.rs");
    fs::write(
        &logic,
        fs::read_to_string(&logic).unwrap().replace(
            "export!(Mod);",
            "impl exports::mods::alpha::events::Guest for Mod {\n    fn added() -> String { \"from alpha\".into() }\n}\nimpl exports::mods::beta::events::Guest for Mod {\n    fn added() -> String { \"from beta\".into() }\n}\nexport!(Mod);",
        ),
    )
    .unwrap();

    f.steps(json!([
        {"deliver":"mods:alpha/events@0.1.0.added","returns":"from alpha"},
        {"deliver":"mods:beta/events@0.1.0.added","returns":"from beta"}
    ]));
    let (code, result) = f.run("test");
    assert_eq!(code, 0, "{result}");
    assert_eq!(result["result"]["contract"]["passed"], 2, "{result}");
    let uncovered: Vec<_> = result["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|warning| warning["code"] == "test.uncovered")
        .filter_map(|warning| warning["message"].as_str())
        .filter(|message| message.contains("added is exported"))
        .collect();
    assert!(uncovered.is_empty(), "{uncovered:?}");

    f.steps(json!([{"deliver":"mods:alpha/events@0.1.0.added","returns":"from alpha"}]));
    let (code, result) = f.run("test");
    assert_eq!(code, 0, "{result}");
    let uncovered: Vec<_> = result["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|warning| warning["code"] == "test.uncovered")
        .filter_map(|warning| warning["message"].as_str())
        .filter(|message| message.contains("added is exported"))
        .collect();
    assert_eq!(
        uncovered,
        ["mods:beta/events@0.1.0.added is exported and no contract step calls it"],
        "{result}"
    );

    f.steps(json!([{"deliver":"events.added"}]));
    let (code, result) = f.run("test");
    assert_eq!(code, 1, "{result}");
    let message = result["errors"][0]["message"].as_str().unwrap();
    assert!(message.contains("no_function"), "{result}");
    assert!(message.contains("ambiguous"), "{result}");
    assert!(
        message.contains("mods:alpha/events@0.1.0.added"),
        "{result}"
    );
    assert!(message.contains("mods:beta/events@0.1.0.added"), "{result}");
}

#[test]
#[ignore = "slow: builds a real component to check the CLI rename advice for a long subscription provider slug"]
fn regress_s588_deliver_long_provider_slug_names_error_in_cli() {
    let temp = tempfile::tempdir().unwrap();
    let slug = "household-shopping-list-offers";
    let provider = temp.path().join(slug);
    watane_dev::template::new_mod(&provider, slug).unwrap();
    let provider_world = provider.join("wit/world.wit");
    let world = fs::read_to_string(&provider_world).unwrap();
    fs::write(
        &provider_world,
        world.replace(
            &format!("world {slug} {{"),
            &format!(
                "interface offers {{ use watane:host/refusal@0.2.0.{{code}}; proposed: func(id: string) -> result<_, code>; }}\nworld {slug} {{\n  import offers;"
            ),
        ),
    )
    .unwrap();

    let dir = temp.path().join("sub");
    watane_dev::template::new_mod(&dir, "sub").unwrap();
    let (code, added) = in_process::dev(&dir, &["add", provider.to_str().unwrap(), "--json"], &[]);
    assert_eq!(code, 0, "{added}");
    let world = dir.join("wit/world.wit");
    fs::write(
        &world,
        fs::read_to_string(&world).unwrap().replace(
            "  export api;",
            &format!("  export api;\n  export mods:{slug}/offers@0.1.0;"),
        ),
    )
    .unwrap();
    let logic = dir.join("logic/src/lib.rs");
    fs::write(
        &logic,
        fs::read_to_string(&logic).unwrap().replace(
            "export!(Mod);",
            "impl exports::mods::household_shopping_list_offers::offers::Guest for Mod {\n    fn proposed(_id: String) -> Result<(), watane::host::refusal::Code> { Ok(()) }\n}\n\nexport!(Mod);",
        ),
    )
    .unwrap();
    fs::write(
        dir.join("tests/counter.json"),
        json!({"steps":[{"deliver":"offers.proposed","args":{"id":"x"}}]}).to_string(),
    )
    .unwrap();
    let cache = support::cache();
    let (code, result) = in_process::dev(
        &dir,
        &["test", "--json"],
        &[("WATANE_DEV_CACHE", Some(cache.as_os_str()))],
    );
    assert_eq!(code, 1, "{result}");
    let error = &result["errors"][0];
    assert_eq!(error["code"], "test.contract", "{result}");
    assert!(
        error["message"].as_str().unwrap().contains("bad_request"),
        "{result}"
    );
    assert!(
        error["message"].as_str().unwrap().contains(slug),
        "{result}"
    );
    assert!(
        error["fix"]
            .as_str()
            .unwrap()
            .contains("Rename the provider slug to at most 24 bytes"),
        "{result}"
    );
    assert!(
        !error["message"].as_str().unwrap().contains("internal"),
        "{result}"
    );
}

#[test]
fn ac5_s47_test_accepts_prebuilt_wasm_without_manifest() {
    let f = prebuilt_recommendations();
    assert!(!f.dir.join("logic/Cargo.toml").exists());
    let expected = fs::read(f.dir.join("logic.wasm")).unwrap();
    let (code, value) = f.run("test");
    assert_eq!(code, 0, "{value}");
    assert!(value["result"]["contract"].is_object(), "{value}");
    assert_eq!(value["result"]["contract"]["passed"], 3, "{value}");
    assert_eq!(value["result"]["contract"]["failed"], 0, "{value}");
    assert!(value["result"]["build"].is_null(), "{value}");
    assert!(value["result"]["unit"].is_null(), "{value}");
    assert_eq!(fs::read(f.dir.join("logic.wasm")).unwrap(), expected);
    assert!(!f.cache.join("previews").exists());
}

#[test]
fn ac4_uncovered_functions_are_warnings_that_leave_ok_and_exit_alone() {
    let f = prebuilt_recommendations();
    fs::write(
        f.dir.join("tests/books.json"),
        json!({"fakes":{"mods:reading-list/books":{"all":["Dune"]}},"steps":[{"call":"api.all","returns":["Dune"]}]}).to_string(),
    )
    .unwrap();
    let (code, v) = f.run("test");
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(v["errors"], json!([]), "{v}");
    let messages: Vec<_> = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| {
            assert_eq!(w["code"], "test.uncovered", "{v}");
            w["message"].as_str().unwrap()
        })
        .collect();
    assert_eq!(
        messages,
        [
            "events.added is exported and no contract step calls it",
            "api.list is exported and no contract step calls it",
            "api.received is exported and no contract step calls it"
        ],
        "{v}"
    );
    assert_eq!(v["next"], "watane-dev serve --json", "{v}");
}

#[test]
fn ac6_contract_problem_reports_failing_step_object_line() {
    let f = prebuilt_recommendations();
    fs::write(
        f.dir.join("tests/books.json"),
        "{\n  \"steps\": [\n    {\"call\":\"api.all\",\"returns\":[\"Dune\"]}\n  ]\n}\n",
    )
    .unwrap();
    let m = watane_pkg::Mod::read(&f.dir).unwrap();
    let (_, problems) = run_contract(&f.dir, m.slug()).unwrap();
    assert_eq!(problems[0].code.as_str(), "test.contract");
    assert_eq!(problems[0].line, Some(3));
    assert_eq!(problems[0].file.as_deref(), Some("tests/books.json"));
}

#[test]
fn ac3_each_contract_file_starts_from_fresh_state() {
    let f = prebuilt_recommendations();
    // Runs before books.json; if its state leaked, books.json would receive ["Emma","Emma"].
    fs::write(
        f.dir.join("tests/a.json"),
        r#"{"steps":[{"deliver":"events.added","args":{"title":"Emma"},"emits":[{"event":"changes.received","args":{"title":"Emma"}}]}]}"#,
    )
    .unwrap();
    let m = watane_pkg::Mod::read(&f.dir).unwrap();
    let (report, problems) = run_contract(&f.dir, m.slug()).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!((report.files, report.passed, report.failed), (2, 4, 0));
}

fn copy_fixture(name: &str, to: &std::path::Path) {
    fn copy(from: &std::path::Path, to: &std::path::Path) {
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
    copy(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
        to,
    );
}

fn test_in(dir: &std::path::Path, contract: Value) -> (i32, Value) {
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(dir.join("tests/c.json"), contract.to_string()).unwrap();
    in_process::dev(
        dir,
        &["test", "--json"],
        &[
            ("WATANE_DEV_CACHE", Some(support::cache().as_os_str())),
            ("WATANE_DEV_UNIT_SECONDS", None),
        ],
    )
}

#[test]
fn dev_f_61_provider_contract_runs_named_scoped_calls() {
    let temp = tempfile::tempdir().unwrap();
    let source =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/scope-shelf");
    let dir = temp.path().join("shelf");
    fs::create_dir_all(dir.join("wit/deps/watane-host")).unwrap();
    for file in [
        "mod.toml",
        "logic.wasm",
        "wit/world.wit",
        "wit/deps/watane-host/host.wit",
    ] {
        fs::copy(source.join(file), dir.join(file)).unwrap();
    }
    let (code, result) = test_in(
        &dir,
        json!({"steps":[
            {"call":"items.who","caller":"recs","scope":"jev.key","returns":"mod:recs"},
            {"call":"items.scope","caller":"recs","scope":"jev.key","returns":"jev.key"},
            {"call":"items.scope","caller":"recs","returns":null},
            {"call":"items.scope","returns":null},
            {"call":"items.who","returns":"page"}
        ]}),
    );
    assert_eq!(code, 0, "{result}");
    assert_eq!(result["result"]["contract"]["passed"], 5, "{result}");
    assert_eq!(result["result"]["contract"]["failed"], 0, "{result}");
}

#[test]
#[cfg_attr(
    windows,
    ignore = "slow: S457 runs a full collector contract with fake responses"
)]
fn ac_collect_fake_and_answer_dev_f_48() {
    let temp = tempfile::tempdir().unwrap();
    let (menu, item) = (temp.path().join("menu"), temp.path().join("item"));
    copy_fixture("menu", &menu);
    copy_fixture("item", &item);
    for (dir, contract) in [
        (&menu, json!({"steps":[{"call":"api.items","returns":[]}]})),
        (
            &menu,
            json!({"fakes":{"mods:menu/menu":{"ask":["x","y"]}},
                   "steps":[{"call":"api.items","returns":["x","y"]}]}),
        ),
        (
            &item,
            json!({"steps":[{"deliver":"menu.ask","returns":["a"]}]}),
        ),
    ] {
        let (code, v) = test_in(dir, contract);
        assert_eq!(code, 0, "{v}");
        assert_eq!(v["result"]["contract"]["passed"], 1, "{v}");
        assert_eq!(v["result"]["contract"]["failed"], 0, "{v}");
    }
    // The answer is checked, not only that the deliver ran.
    let (code, v) = test_in(
        &item,
        json!({"steps":[{"deliver":"menu.ask","returns":["b"]}]}),
    );
    assert_eq!(code, 1, "{v}");
    assert_eq!(
        v["result"]["contract"]["failures"][0]["got"],
        json!(["a"]),
        "{v}"
    );
}

#[test]
fn ac2_own_outlet_fake_key_is_accepted_and_at_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let menu = temp.path().join("menu");
    copy_fixture("menu", &menu);
    fs::create_dir_all(menu.join("tests")).unwrap();
    let path = menu.join("tests/c.json");
    let slug: watane_pkg::Slug = "menu".parse().unwrap();
    fs::write(
        &path,
        r#"{"fakes":{"mods:menu/menu":{"ask":["x"]}},"steps":[{"call":"api.items","returns":["x"]}]}"#,
    )
    .unwrap();
    let (report, problems) = run_contract(&menu, &slug).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(report.passed, 1);
    fs::write(
        &path,
        r#"{"fakes":{"mods:menu/menu@0.1.0":{}},"steps":[{"call":"api.items"}]}"#,
    )
    .unwrap();
    let (_, problems) = run_contract(&menu, &slug).unwrap();
    assert_eq!(problems[0].code.as_str(), "test.contract_file");
}

#[test]
#[ignore = "slow: S457 tests a prebuilt menu contract with an invalid fake function"]
fn ac3_fake_of_a_function_the_interface_lacks_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let menu = temp.path().join("menu");
    copy_fixture("menu", &menu);
    let (code, v) = test_in(
        &menu,
        json!({"fakes":{"mods:menu/menu":{"asks":["x"]}},
               "steps":[{"call":"api.items","returns":[]}]}),
    );
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["errors"][0]["code"], "test.contract_file", "{v}");
    assert_eq!(v["errors"][0]["file"], "tests/c.json", "{v}");
    assert_eq!(
        v["errors"][0]["message"],
        "tests/c.json: fakes mods:menu/menu has no function asks; its functions: ask, clicked",
        "{v}"
    );
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let destination = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &destination);
        } else {
            fs::copy(entry.path(), destination).unwrap();
        }
    }
}

/// Host's prebuilt `manager` fixture: logic.wasm, mod.toml and wit.
fn copy_manager(to: &std::path::Path) {
    copy_dir(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/manager"),
        to,
    );
}

#[test]
#[ignore = "slow: S457 runs a full manager contract twice for manage records"]
fn ac_manage_fake_and_records_dev_f_49() {
    // DEV-F-49 (part): checks that the manage fake answers `mods` and that each step's one
    // reduction or request must equal what the step names (one the step does not name
    // fails); not the order of several from one call.
    let temp = tempfile::tempdir().unwrap();
    let manager = temp.path().join("manager");
    copy_manager(&manager);
    let w = json!({
        "local": "weather", "identity": "weather-id", "slug": "weather", "name": "Weather",
        "summary": "Shows the weather.", "version": "0.1.0", "publisher": "alice",
        "release": "weather@0.1.0", "origin": "https://example.org/weather",
        "enabled": true, "has-page": true, "has-logic": true,
        "grants": [{"grant": "storage", "granted": true}],
        "links": [], "binds": [], "error": null
    });
    let disable = json!({"call":"api.disable","args":{"local":"weather"},
        "returns":{"ok":null},
        "manages":[{"fn":"disable","args":{"local":"weather"}}]});
    let first = json!({
        "fakes": {"watane:host/manage": {"mods": [w]}},
        "steps": [
            {"call":"api.mods","returns":[w]},
            disable,
            {"call":"api.request-remove","args":{"local":"notes","delete-data":true},
             "returns":{"ok":"r1"},
             "manages":[{"fn":"request-remove","args":{"local":"notes","delete-data":true}}]}
        ]
    });
    let (code, v) = test_in(&manager, first);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["result"]["contract"]["passed"], 3, "{v}");
    let mut wrong = disable.clone();
    wrong["manages"] = json!([]);
    let (code, v) = test_in(&manager, json!({"steps":[wrong]}));
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["errors"][0]["code"], "test.contract", "{v}");
    let failure = &v["result"]["contract"]["failures"][0];
    assert_eq!(failure["step"], 1, "{v}");
    assert_eq!(failure["call"], "api.disable", "{v}");
    assert_eq!(failure["expected"], json!([]), "{v}");
    assert_eq!(
        failure["got"],
        json!([{"fn":"disable","args":{"local":"weather"}}]),
        "{v}"
    );
}

#[test]
#[ignore = "slow: S457 tests a prebuilt manager contract with an invalid fake function"]
fn ac3_fake_of_a_function_manage_lacks_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let manager = temp.path().join("manager");
    copy_manager(&manager);
    let (code, v) = test_in(
        &manager,
        json!({"fakes":{"watane:host/manage":{"modz":[]}},"steps":[{"call":"api.mods","returns":[]}]}),
    );
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["errors"][0]["code"], "test.contract_file", "{v}");
    let message = v["errors"][0]["message"].as_str().unwrap();
    assert!(
        message.contains("fakes watane:host/manage has no function modz; its functions: ")
            && message.contains("request-remove"),
        "{message}"
    );
}

#[test]
#[ignore = "slow: S457 runs a full manager contract twice for open-page records"]
fn ac1_open_page_manage_record_passes_and_missing_record_fails() {
    let temp = tempfile::tempdir().unwrap();
    let manager = temp.path().join("manager");
    copy_manager(&manager);
    let mut step = json!({"call":"api.open-page","args":{"local":"weather"},
        "returns":{"ok":null},
        "manages":[{"fn":"open-page","args":{"local":"weather"}}]});
    let (code, v) = test_in(&manager, json!({"steps":[step]}));
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["result"]["contract"]["passed"], 1, "{v}");
    step["manages"] = json!([]);
    let (code, v) = test_in(&manager, json!({"steps":[step]}));
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["errors"][0]["code"], "test.contract", "{v}");
    let failure = &v["result"]["contract"]["failures"][0];
    assert_eq!(failure["step"], 1, "{v}");
    assert_eq!(failure["call"], "api.open-page", "{v}");
    assert_eq!(failure["expected"], json!([]), "{v}");
    assert_eq!(
        failure["got"],
        json!([{"fn":"open-page","args":{"local":"weather"}}]),
        "{v}"
    );
}

#[test]
fn ac2_fixture_host_wit_matches_host() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut checked = 0;
    for entry in fs::read_dir(fixtures).unwrap() {
        let path = entry.unwrap().path().join("wit/deps/watane-host/host.wit");
        if path.exists() {
            let wit = fs::read_to_string(&path).unwrap();
            let expected = watane_host::ASYNC_HOST_WIT;
            assert_eq!(wit, expected, "{}", path.display());
            checked += 1;
        }
    }
    assert!(checked > 0);
}
