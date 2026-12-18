//! DEV-F-48: kernel-shaped async offers contract through Harness fakes (TECHNICAL 8.1).
#![allow(clippy::unwrap_used, reason = "test fixtures may panic")]

use crate::{in_process, support};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let destination = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_folder(&entry.path(), &destination);
        } else {
            fs::copy(entry.path(), destination).unwrap();
        }
    }
    // The host fixture is kept on its original 0.2.0 WIT for package-hash
    // oracles. A maker working with a current template refreshes this copy.
    let host_wit = to.join("wit/deps/watane-host/host.wit");
    if host_wit.exists() {
        fs::write(host_wit, watane_host::ASYNC_HOST_WIT).unwrap();
    }
}

fn run(dir: &Path, contract: Value) -> (i32, Value) {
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
fn ac4_dev_f_6_async_world_accepts_error_bearing_event_and_collect_outlets() {
    // DEV-F-6 (part): both outlets use result<_, code>; check and test accept
    // them on an async 0.2.0 world. The template's no-outlet case is elsewhere.
    let temp = tempfile::tempdir().unwrap();
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/s452-offers");
    let dir = temp.path().join("s452-offers");
    copy_folder(&source, &dir);
    let world = fs::read_to_string(dir.join("wit/world.wit")).unwrap();
    assert!(world.contains("proposed: func(id: string) -> result<_, code>"));
    assert!(world.contains("collect: func() -> result<list<string>, code>"));
    let contract = json!({"steps":[{"call":"api.bump","returns":1}]});
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(dir.join("tests/c.json"), contract.to_string()).unwrap();
    let (check_code, checked) = in_process::dev(&dir, &["check", "--json"], &[]);
    assert_eq!(check_code, 0, "{checked}");
    let (test_code, tested) = in_process::dev(
        &dir,
        &["test", "--json"],
        &[("WATANE_DEV_CACHE", Some(support::cache().as_os_str()))],
    );
    assert_eq!(test_code, 0, "{tested}");
}

#[test]
fn regress_s535_test_names_subscriber_mismatch_with_edited_provider_copy() {
    let temp = tempfile::tempdir().unwrap();
    let provider = temp.path().join("s452-offers");
    copy_folder(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/s452-offers"),
        &provider,
    );
    let dir = temp.path().join("sub");
    watane_dev::template::new_mod(&dir, "sub").unwrap();
    let (code, added) = in_process::dev(&dir, &["add", provider.to_str().unwrap(), "--json"], &[]);
    assert_eq!(code, 0, "{added}");
    let world = dir.join("wit/world.wit");
    fs::write(
        &world,
        fs::read_to_string(&world).unwrap().replace(
            "  export api;",
            "  export api;\n  export mods:s452-offers/offers@0.1.0;",
        ),
    )
    .unwrap();
    let copy = dir.join("wit/deps/s452-offers/world.wit");
    fs::write(
        &copy,
        fs::read_to_string(&copy)
            .unwrap()
            .replace("proposed: func(id: string)", "proposed: func(id: u32)"),
    )
    .unwrap();
    let lib = dir.join("logic/src/lib.rs");
    fs::write(&lib, fs::read_to_string(&lib).unwrap().replace(
        "export!(Mod);",
        "impl exports::mods::s452_offers::offers::Guest for Mod {\n    fn proposed(_id: u32) -> Result<(), watane::host::refusal::Code> { Ok(()) }\n    fn collect() -> Result<Vec<String>, watane::host::refusal::Code> { Ok(vec![]) }\n}\n\nexport!(Mod);",
    )).unwrap();
    let (code, tested) = in_process::dev(
        &dir,
        &["test", "--json", "--dir", dir.to_str().unwrap()],
        &[
            ("WATANE_DEV_CACHE", Some(support::cache().as_os_str())),
            ("WATANE_DEV_UNIT_SECONDS", None),
        ],
    );
    assert_eq!(code, 1, "{tested}");
    assert!(
        tested["result"]["contract"]["passed"].as_u64().unwrap_or(0) > 0,
        "{tested}"
    );
    assert_eq!(tested["result"]["contract"]["failed"], 0, "{tested}");
    let fix = tested["errors"][0]["fix"].as_str().unwrap();
    let canonical_dir = support::shell_path(dir.canonicalize().unwrap());
    let canonical_provider = support::shell_path(provider.canonicalize().unwrap());
    assert!(
        fix.contains(&format!(
            "watane-dev add {canonical_provider} --dir {canonical_dir}"
        )),
        "{tested}"
    );
    assert!(
        fix.ends_with(&format!(
            "then run: watane-dev test --json --dir {canonical_dir}"
        )),
        "{tested}"
    );
    assert!(
        tested["errors"][0]["code"]
            .as_str()
            .unwrap()
            .starts_with("mod."),
        "{tested}"
    );
    assert!(
        tested["errors"][0]["fix"]
            .as_str()
            .unwrap()
            .contains("watane-dev add"),
        "{tested}"
    );
    assert!(
        tested["errors"].to_string().contains("s452-offers"),
        "{tested}"
    );
    assert!(
        tested["errors"].to_string().contains("watane-dev add"),
        "{tested}"
    );
}

#[test]
fn regress_s535_test_accepts_compatible_outlet_growth() {
    let temp = tempfile::tempdir().unwrap();
    let provider = temp.path().join("s452-offers");
    copy_folder(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/s452-offers"),
        &provider,
    );
    let dir = temp.path().join("sub");
    watane_dev::template::new_mod(&dir, "sub").unwrap();
    let (code, added) = in_process::dev(&dir, &["add", provider.to_str().unwrap(), "--json"], &[]);
    assert_eq!(code, 0, "{added}");
    let world = dir.join("wit/world.wit");
    fs::write(
        &world,
        fs::read_to_string(&world).unwrap().replace(
            "  export api;",
            "  export api;\n  export mods:s452-offers/offers@0.1.0;",
        ),
    )
    .unwrap();
    let copy = dir.join("wit/deps/s452-offers/world.wit");
    fs::write(
        &copy,
        fs::read_to_string(&copy)
            .unwrap()
            .replace("  collect: func() -> result<list<string>, code>;\n", ""),
    )
    .unwrap();
    let lib = dir.join("logic/src/lib.rs");
    fs::write(&lib, fs::read_to_string(&lib).unwrap().replace(
        "export!(Mod);",
        "impl exports::mods::s452_offers::offers::Guest for Mod {\n    fn proposed(_id: String) -> Result<(), watane::host::refusal::Code> { Ok(()) }\n}\n\nexport!(Mod);",
    )).unwrap();
    let (code, tested) = in_process::dev(
        &dir,
        &["test", "--json"],
        &[
            ("WATANE_DEV_CACHE", Some(support::cache().as_os_str())),
            ("WATANE_DEV_UNIT_SECONDS", None),
        ],
    );
    assert_eq!(code, 0, "compatible outlet growth was refused: {tested}");
}

#[test]
fn regress_s535_test_names_mismatch_with_provider_slug_over_21_chars() {
    let temp = tempfile::tempdir().unwrap();
    let slug = "household-shopping-list-offers";
    let provider = temp.path().join(slug);
    watane_dev::template::new_mod(&provider, slug).unwrap();
    let world = provider.join("wit/world.wit");
    fs::write(&world, fs::read_to_string(&world).unwrap().replace(
        &format!("world {slug} {{"),
        &format!("interface offers {{\n  use watane:host/refusal@0.2.0.{{code}};\n  proposed: func(id: string) -> result<_, code>;\n}}\n\nworld {slug} {{\n  import watane:host/caller@0.2.0;\n  import offers;"),
    )).unwrap();
    let lib = provider.join("logic/src/lib.rs");
    fs::write(&lib, fs::read_to_string(&lib).unwrap().replacen(
        "    async fn add() -> u32 {\n",
        "    async fn add() -> u32 {\n        let _ = mods::household_shopping_list_offers::offers::proposed(\"x\");\n",
        1,
    )).unwrap();
    let env = [
        ("WATANE_DEV_CACHE", Some(support::cache().as_os_str())),
        ("WATANE_DEV_UNIT_SECONDS", None),
    ];
    let (code, built) = in_process::dev(&provider, &["test", "--json"], &env);
    assert_eq!(code, 0, "{built}");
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
    // Keep the subscriber's copied string interface, but edit the provider
    // after its first build. test must replace the stale provider logic.wasm.
    fs::write(
        provider.join("wit/world.wit"),
        fs::read_to_string(provider.join("wit/world.wit"))
            .unwrap()
            .replace("proposed: func(id: string)", "proposed: func(id: u32)"),
    )
    .unwrap();
    fs::write(
        provider.join("logic/src/lib.rs"),
        fs::read_to_string(provider.join("logic/src/lib.rs"))
            .unwrap()
            .replace("offers::proposed(\"x\")", "offers::proposed(1)"),
    )
    .unwrap();
    let lib = dir.join("logic/src/lib.rs");
    fs::write(&lib, fs::read_to_string(&lib).unwrap().replace(
        "export!(Mod);",
        "impl exports::mods::household_shopping_list_offers::offers::Guest for Mod {\n    fn proposed(_id: String) -> Result<(), watane::host::refusal::Code> { Ok(()) }\n}\n\nexport!(Mod);",
    )).unwrap();
    let (code, tested) = in_process::dev(&dir, &["test", "--json"], &env);
    assert_eq!(code, 1, "{tested}");
    assert!(
        tested["errors"][0]["code"]
            .as_str()
            .unwrap()
            .starts_with("mod."),
        "{tested}"
    );
    assert!(
        tested["errors"][0]["fix"]
            .as_str()
            .unwrap()
            .contains("watane-dev add"),
        "{tested}"
    );
    assert!(
        tested["errors"][0]["fix"].as_str().unwrap().contains(slug),
        "{tested}"
    );
    assert!(
        tested["errors"][0]["fix"]
            .as_str()
            .unwrap()
            .ends_with("then run: watane-dev test --json"),
        "{tested}"
    );
}

#[test]
fn regress_s541_same_slug_local_folders_name_both_paths() {
    let temp = tempfile::tempdir().unwrap();
    let first = temp.path().join("notes");
    let second = temp.path().join("other/notes");
    let mid = temp.path().join("mid");
    let amb = temp.path().join("amb");
    fs::create_dir_all(second.parent().unwrap()).unwrap();
    for (path, slug) in [
        (&first, "notes"),
        (&second, "notes"),
        (&mid, "mid"),
        (&amb, "amb"),
    ] {
        watane_dev::template::new_mod(path, slug).unwrap();
    }
    let page = second.join("ui/index.html");
    fs::write(
        &page,
        format!(
            "{}\n<!-- distinct local copy -->\n",
            fs::read_to_string(&page).unwrap()
        ),
    )
    .unwrap();

    let add = |consumer: &Path, provider: &Path| {
        let (code, value) = in_process::dev(
            consumer,
            &["add", provider.to_str().unwrap(), "--json"],
            &[],
        );
        assert_eq!(code, 0, "{value}");
    };
    let import = |dir: &Path, lines: &str| {
        let world = dir.join("wit/world.wit");
        fs::write(
            &world,
            fs::read_to_string(&world)
                .unwrap()
                .replace("  export api;", lines),
        )
        .unwrap();
    };
    add(&mid, &second);
    import(&mid, "  import mods:notes/api@0.1.0;\n  export api;");
    add(&amb, &first);
    add(&amb, &mid);
    import(
        &amb,
        "  import mods:notes/api@0.1.0;\n  import mods:mid/api@0.1.0;\n  export api;",
    );
    for (dir, calls, fakes) in [
        (
            &mid,
            "        let _ = mods::notes::api::add().await;\n",
            json!({"mods:notes/api": {"add": 0}}),
        ),
        (
            &amb,
            "        let _ = mods::notes::api::add().await;\n        let _ = mods::mid::api::add().await;\n",
            json!({"mods:notes/api": {"add": 0}, "mods:mid/api": {"add": 0}}),
        ),
    ] {
        let lib = dir.join("logic/src/lib.rs");
        fs::write(
            &lib,
            fs::read_to_string(&lib).unwrap().replacen(
                "    async fn add() -> u32 {\n",
                &format!("    async fn add() -> u32 {{\n{calls}"),
                1,
            ),
        )
        .unwrap();
        let contract = dir.join("tests/counter.json");
        let mut steps: Value = serde_json::from_slice(&fs::read(&contract).unwrap()).unwrap();
        steps["fakes"] = fakes;
        fs::write(&contract, steps.to_string()).unwrap();
    }
    let env = [
        ("WATANE_DEV_CACHE", Some(support::cache().as_os_str())),
        ("WATANE_DEV_UNIT_SECONDS", None),
    ];
    for command in ["test", "serve"] {
        if command == "serve" && cfg!(windows) {
            continue;
        }
        let (code, value) = in_process::dev(&amb, &[command, "--json"], &env);
        assert_eq!(code, 1, "{value}");
        assert_eq!(value["errors"][0]["code"], "mod.invalid", "{value}");
        let fix = value["errors"][0]["fix"].as_str().unwrap();
        assert!(fix.contains("Keep one local provider"), "{value}");
        assert!(
            fix.contains(&support::shell_path(first.canonicalize().unwrap())),
            "{value}"
        );
        assert!(
            fix.contains(&support::shell_path(second.canonicalize().unwrap())),
            "{value}"
        );
        if command == "serve" {
            assert!(
                fix.ends_with("then run: watane-dev serve --json"),
                "{value}"
            );
        }
    }
}

#[test]
fn regress_s535_test_names_edited_imported_interface_copy() {
    let temp = tempfile::tempdir().unwrap();
    let provider = temp.path().join("s452-offers");
    copy_folder(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/s452-offers"),
        &provider,
    );
    let dir = temp.path().join("sub");
    watane_dev::template::new_mod(&dir, "sub").unwrap();
    let (code, added) = in_process::dev(&dir, &["add", provider.to_str().unwrap(), "--json"], &[]);
    assert_eq!(code, 0, "{added}");
    let world = dir.join("wit/world.wit");
    fs::write(
        &world,
        fs::read_to_string(&world).unwrap().replace(
            "  export api;",
            "  import mods:s452-offers/api@0.1.0;\n  export api;",
        ),
    )
    .unwrap();
    let copy = dir.join("wit/deps/s452-offers/world.wit");
    fs::write(
        &copy,
        fs::read_to_string(&copy)
            .unwrap()
            .replace("bump: async func() -> u32", "bump: async func() -> u64"),
    )
    .unwrap();
    let lib = dir.join("logic/src/lib.rs");
    fs::write(
        &lib,
        fs::read_to_string(&lib).unwrap().replacen(
            "    async fn add() -> u32 {\n",
            "    async fn add() -> u32 {\n        let _ = mods::s452_offers::api::bump().await;\n",
            1,
        ),
    )
    .unwrap();
    let contract = dir.join("tests/counter.json");
    let mut steps: Value = serde_json::from_slice(&fs::read(&contract).unwrap()).unwrap();
    steps["fakes"] = json!({"mods:s452-offers/api": {"bump": 0}});
    fs::write(&contract, steps.to_string()).unwrap();
    let env = [
        ("WATANE_DEV_CACHE", Some(support::cache().as_os_str())),
        ("WATANE_DEV_UNIT_SECONDS", None),
    ];
    let (code, tested) = in_process::dev(&dir, &["test", "--json"], &env);
    assert_eq!(code, 1, "{tested}");
    assert!(
        tested["errors"][0]["code"]
            .as_str()
            .unwrap()
            .starts_with("mod."),
        "{tested}"
    );
    assert!(
        tested["errors"][0]["fix"]
            .as_str()
            .unwrap()
            .contains("watane-dev add"),
        "{tested}"
    );
    assert!(
        tested["errors"][0]["fix"]
            .as_str()
            .unwrap()
            .contains("s452-offers"),
        "{tested}"
    );
}

#[test]
fn dev_f_48_async_agent_collects_offered_profiles_from_contract_fake() {
    // DEV-F-48 (part): the fake is a bare list and no fake gives an empty list.
    let temp = tempfile::tempdir().unwrap();
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/s452-kernel");
    let kernel = temp.path().join("s452-kernel");
    copy_folder(&source, &kernel);
    let offer = json!({"name":"p","description":"Profile","profile":"# p"});
    for contract in [
        json!({"steps":[{"call":"api.profiles","returns":[]}]}),
        json!({"fakes":{"mods:agent/offers":{"profiles":[offer.clone()]}},
               "steps":[{"call":"api.profiles","returns":[offer.clone()]}]}),
    ] {
        let (code, result) = run(&kernel, contract);
        assert_eq!(code, 0, "{result}");
        assert_eq!(result["result"]["contract"]["passed"], 1, "{result}");
    }
    let (code, result) = run(
        &kernel,
        json!({"fakes":{"mods:agent/offers":{"profiles":{"ok":[offer]}}},
               "steps":[{"call":"api.profiles","fails":"$.ok: expected list"}]}),
    );
    assert_eq!(code, 0, "{result}");
    assert_eq!(result["result"]["contract"]["passed"], 1, "{result}");
}
