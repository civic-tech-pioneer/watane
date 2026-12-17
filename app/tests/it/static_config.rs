#![allow(clippy::unwrap_used, reason = "tests may panic")]

use serde_json::{Value, json};
use std::path::Path;
fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}
fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap()
}
#[test]
// APP-F-8 (part): checks that only the `main` and `consent` windows have capability files, with the listed commands and no plugin permission, which is the capability half (every command a mod window is not granted is refused); not a run-time attempt (see ac2_hostile_attacks_are_refused_without_side_effects_app_f_8_app_f_9_app_f_13).
// APP-F-13 (part): checks by a source search that only consent.rs, commands.rs and views.rs call `answer`; not a run-time request from outside.
fn ac8_static_security_configuration_app_f_8_app_f_13() {
    let main = [
        "status",
        "chatgpt_sign_in",
        "chatgpt_sign_out",
        "claude_binary_pick",
        "claude_binary_clear",
        "judge_origin",
        "judge_set",
        "judge_remove",
        "consent_withdraw",
        "mods_list",
        "mod_open",
        "mod_disable",
        "mod_enable",
        "mod_remove",
        "grant_withdraw",
        "grant_give",
        "install_folders",
        "install_paths",
        "main_set",
        "updates_done",
        "tools_list",
        "toolsets_list",
        "toolset_save",
        "toolset_remove",
        "tokens_list",
        "token_issue",
        "token_end",
        "install_link",
        "release_install",
        "release_withdraw",
        "identity_set_name",
        "site_set_url",
        "configuration_save",
        "configuration_import",
        "identity_backup",
        "identity_restore",
        "identity_confirm_own",
        "channel_handoff_configure",
        "channel_handoff_enroll",
        "channel_handoff_take",
        "channel_handoff_return",
        "channels_list",
        "channel_follow",
        "channel_unfollow",
        "channels_refresh",
        "indexes_list",
        "index_choose",
        "index_drop",
        "search",
        "install_release",
        "index_list",
        "index_include",
        "index_unlist",
        "machines",
        "machines_on",
        "pair_code",
        "machine_join",
        "machine_remove",
        "machine_role",
        "machines_expiry",
        "relay_add",
        "relay_remove",
        "dht_set",
        "own_hints",
        "identity_confirm_hint",
        "profile_manager_leases",
        "profile_manager_end",
    ];
    let consent = ["consent_get", "consent_answer"];
    let mut files: Vec<_> = std::fs::read_dir(root().join("capabilities"))
        .unwrap()
        .map(|p| p.unwrap().file_name())
        .collect();
    files.sort();
    assert_eq!(files, ["consent.json", "main.json"]);
    for (label, commands) in [("main", main.as_slice()), ("consent", consent.as_slice())] {
        let cap: Value =
            serde_json::from_str(&read(&format!("capabilities/{label}.json"))).unwrap();
        assert_eq!(
            cap,
            json!({"identifier":label,"windows":[label],"permissions":commands.iter().map(|c| format!("allow-{}", c.replace('_',"-"))).collect::<Vec<_>>()})
        );
    }
    let config: Value = serde_json::from_str(&read("tauri.conf.json")).unwrap();
    assert_eq!(config["build"], json!({"frontendDist":"ui"}));
    assert_eq!(
        config["app"],
        json!({"withGlobalTauri":false,"windows":[],"security":{"csp":"default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src ipc: http://ipc.localhost; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'","freezePrototype":true}})
    );
    let build = read("build.rs");
    let commands = build
        .split(".commands(&[")
        .nth(1)
        .unwrap()
        .split(']')
        .next()
        .unwrap()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_matches('"'))
        .collect::<Vec<_>>();
    assert_eq!(
        commands,
        [
            "status",
            "chatgpt_sign_in",
            "chatgpt_sign_out",
            "claude_binary_pick",
            "claude_binary_clear",
            "judge_origin",
            "judge_set",
            "judge_remove",
            "consent_withdraw",
            "mods_list",
            "mod_open",
            "mod_disable",
            "mod_enable",
            "mod_remove",
            "grant_withdraw",
            "grant_give",
            "install_folders",
            "install_paths",
            "main_set",
            "updates_done",
            "tools_list",
            "toolsets_list",
            "toolset_save",
            "toolset_remove",
            "tokens_list",
            "token_issue",
            "token_end",
            "install_link",
            "release_install",
            "release_withdraw",
            "identity_set_name",
            "site_set_url",
            "configuration_save",
            "configuration_import",
            "identity_backup",
            "identity_restore",
            "identity_confirm_own",
            "channel_handoff_configure",
            "channel_handoff_enroll",
            "channel_handoff_take",
            "channel_handoff_return",
            "channels_list",
            "channel_follow",
            "channel_unfollow",
            "channels_refresh",
            "indexes_list",
            "index_choose",
            "index_drop",
            "search",
            "install_release",
            "index_list",
            "index_include",
            "index_unlist",
            "machines",
            "machines_on",
            "pair_code",
            "machine_join",
            "machine_remove",
            "machine_role",
            "machines_expiry",
            "relay_add",
            "relay_remove",
            "dht_set",
            "own_hints",
            "identity_confirm_hint",
            "profile_manager_leases",
            "profile_manager_end",
            "consent_get",
            "consent_answer"
        ]
    );
    for file in std::fs::read_dir(root().join("src")).unwrap() {
        let file = file.unwrap().path();
        if file.extension().is_some_and(|s| s == "rs")
            && !["consent.rs", "commands.rs", "views.rs"]
                .contains(&file.file_name().unwrap().to_str().unwrap())
        {
            let source = std::fs::read_to_string(file).unwrap();
            assert!(!source.contains(".answer(") && !source.contains("::answer("));
        }
    }
    assert!(read("Info.plist").contains("NSAllowsLocalNetworking</key><true/>"));
    // ATS refuses http://<local>.localhost without this exception (NOTES S10-4).
    let plist = read("Info.plist");
    assert!(plist.contains("<key>localhost</key><dict><key>NSIncludesSubdomains</key><true/><key>NSExceptionAllowsInsecureHTTPLoads</key><true/></dict>"));
    assert!(!plist.contains("NSAllowsArbitraryLoads"));
    for file in ["ui/app.js", "ui/consent.js"] {
        assert!(!read(file).contains("innerHTML"));
    }
}
#[test]
// APP-F-16 (part): checks the 800 ms constant, that deny takes the focus and that the page source has no `approve.focus` and no `autofocus`; not how the gate behaves.
fn ac10_consent_page_gates_approve_for_800_ms_and_focuses_deny_app_f_16() {
    let source = read("ui/consent.js");
    // The gate opens 800 ms after the focus, only if the page still has it.
    assert!(
        source.contains(
            "timer = setTimeout(() => {\n    gateReady = document.hasFocus();\n    updateApprove();\n  }, 800);"
        )
    );
    // The focus lands on deny, never on approve.
    assert!(source.contains("deny.focus();"));
    assert!(!source.contains("approve.focus"));
    assert!(!source.contains("autofocus"));
    assert!(!read("ui/consent.html").contains("autofocus"));
}
#[test]
fn ac9_release_refuses_driver() {
    let source = read("src/lib.rs");
    assert!(source.contains("#[cfg(all(feature = \"driver\", not(debug_assertions)))]"));
    assert!(
        source.contains("compile_error!(\"the driver feature is only for debug test builds\");")
    );
}

#[test]
// APP-F-1 (part): checks the home and port from arguments and environment; not that the app opens the home.
fn ac1_home_and_port_default_and_port_is_validated_app_f_1() {
    use watane_app::Config;
    // The variables are process-wide and every app test shares this binary: run alone in a child.
    if std::env::var_os("WATANE_STATIC_CONFIG_CHILD").is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "static_config::ac1_home_and_port_default_and_port_is_validated_app_f_1",
                "--test-threads=1",
            ])
            .env("WATANE_STATIC_CONFIG_CHILD", "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "child failed: {stdout}");
        assert!(stdout.contains("1 passed"), "child ran no test: {stdout}");
        return;
    }
    // SAFETY: the child runs only this test, on one thread.
    unsafe {
        std::env::remove_var("WATANE_PORT");
        std::env::set_var("WATANE_HOME", "from-env")
    };
    let config = Config::from_args([].into_iter()).unwrap();
    assert_eq!(config.home, Path::new("from-env"));
    assert_eq!(config.port, watane_host::DEFAULT_PORT);
    assert!(
        Config::from_args(
            ["--port", "65536", "--home", "x"]
                .map(Into::into)
                .into_iter()
        )
        .err()
        .unwrap()
        .to_string()
        .contains("bad argument")
    );
    // SAFETY: as above.
    unsafe { std::env::set_var("WATANE_PORT", "4242") };
    let config = Config::from_args(["--home", "example"].map(Into::into).into_iter()).unwrap();
    assert_eq!(config.home, Path::new("example"));
    assert_eq!(config.port, 4242);
    let config = Config::from_args(["--port", "0"].map(Into::into).into_iter()).unwrap();
    assert_eq!(config.port, 0);
    // SAFETY: as above.
    unsafe { std::env::set_var("WATANE_PORT", "nope") };
    Config::from_args([].into_iter()).unwrap_err();
    // SAFETY: as above.
    unsafe {
        std::env::remove_var("WATANE_PORT");
        std::env::remove_var("WATANE_HOME");
    }
}

#[test]
fn ac7_specs_and_notes_record_s44_behavior() {
    let technical = crate::support::app_spec("TECHNICAL.md");
    let functional = crate::support::app_spec("FUNCTIONAL.md");
    for text in [
        "you",
        "No mods found",
        "Could not read <index>: <cause>",
        "give link or release",
        "method_not_allowed",
        "listed by you",
        "Installed",
    ] {
        assert!(technical.contains(text), "TECHNICAL missing {text}");
        assert!(functional.contains(text), "FUNCTIONAL missing {text}");
    }
    assert!(include_str!("../../NOTES.md").contains("S44"));
}

#[test]
fn ac8_specs_record_toolset_removal_and_readable_causes() {
    let technical = crate::support::app_spec("TECHNICAL.md");
    assert!(technical.contains("| `toolset_remove` | main | `name` | `null` |"));
    assert!(technical.contains("tools: [string]"));
    for message in [
        "give link or release: the body must be a JSON object",
        "give link or release: link must be text",
        "give link or release: release must be text",
        "give link or release: unknown field <key>",
        "give link or release: duplicate field <key>",
        "`bad_request` for non-JSON or wrong shape:",
        "both/neither fields keep exactly `give link or release`",
        "give link or release: <serde_json syntax cause>",
    ] {
        assert!(technical.contains(message), "TECHNICAL missing {message}");
    }
    assert!(crate::support::app_spec("FUNCTIONAL.md").contains("remove a saved toolset"));
    for doc in ["../host/TECHNICAL.md", "../host/edge/TECHNICAL.md"] {
        assert!(
            !std::fs::read_to_string(root().join(doc))
                .unwrap()
                .contains("`remove_toolset`, `toolsets`, and `tokens` wait")
        );
    }
    assert!(read("NOTES.md").contains("S58"));
}

#[test]
// S375 acceptance: `// APP-F-56` (whole) sits on a test that adds and removes relays only by
// command, so the pin passes when Settings stops listing relays or loses `Remove relay`
// (checked by blanking the `#relay-list` loop in ui/machines.js). The whole id is "the
// participant shall be able to list, add and remove relays": a whole pin must drive the
// controls in the main window, or the clause must say `(part): …; not the Settings controls.`
fn regress_s375_whole_relay_pin_drives_the_settings_controls() {
    let mut whole = Vec::new();
    for entry in std::fs::read_dir(root().join("tests/it")).unwrap() {
        let path = entry.unwrap().path();
        let source = std::fs::read_to_string(&path).unwrap();
        for (at, _) in source.match_indices("\nfn ") {
            let head = &source[..at];
            let block: Vec<&str> = head
                .lines()
                .rev()
                .take_while(|l| {
                    l.trim_start().starts_with("//") || l.trim_start().starts_with("#[")
                })
                .collect();
            let rest = &source[at + 1..];
            let name = rest[3..].split('(').next().unwrap();
            if !name.contains("app_f_56") || !block.iter().any(|l| l.trim() == "// APP-F-56") {
                continue;
            }
            let body = rest.split("\n#[test]").next().unwrap();
            whole.push((
                name.to_string(),
                body.contains("#relay-list") && body.contains("#relay-add"),
            ));
        }
    }
    for (name, drives) in whole {
        assert!(
            drives,
            "{name} claims all of APP-F-56 but never uses #relay-add or #relay-list in Settings"
        );
    }
}
