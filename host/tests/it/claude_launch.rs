#![allow(clippy::unwrap_used, reason = "tests may panic")]
//! The launch grammar at the call (TECHNICAL 19.3): `bad-launch {field, reason}`, no stream and
//! no process. Handles, skills and the sandbox name the check that builds them.

use crate::claude::Rig;
use serde_json::{Value, json};
use std::time::Duration;

#[test]
// HOST-F-66 (part): checks a shell sandbox record outside its grammar is `bad-launch` with no process; not the grant, the arguments the host fixes or the workspace consent (siblings).
fn s220_ac1_a_shell_sandbox_record_outside_its_grammar_is_bad_launch_with_no_process_host_f_66() {
    let rig = Rig::new(&[]);
    let sb = |sandbox: Value| launch(json!({"sandbox": sandbox}));
    let many: Vec<String> = (0..65).map(|i| format!("d{i}.example.com")).collect();
    for sandbox in [
        json!([]),
        json!({}),
        json!({"enabled": false}),
        json!({"enabled": "true"}),
        json!({"enabled": true, "allowUnsandboxedCommands": true}),
        json!({"enabled": true, "filesystem": {"allowRead": ["/"]}}),
        json!({"enabled": true, "network": []}),
        json!({"enabled": true, "network": {}}),
        json!({"enabled": true, "network": {"allowedDomains": "example.com"}}),
        json!({"enabled": true, "network": {"allowedDomains": [], "allowLocalBinding": true}}),
        json!({"enabled": true, "network": {"allowedDomains": [1]}}),
        json!({"enabled": true, "network": {"allowedDomains": many}}),
    ] {
        bad(&rig, "api.start-shell", &sb(sandbox), "sandbox");
    }
    for domain in [
        "",
        "1.2.3.4",
        "::1",
        "*.example.com",
        ".example.com",
        "example.com.",
        "-a.com",
        "a..com",
        "example.com:443",
        "ex_ample.com",
        "127.1",
        "2130706433",
        "0x7f.1",
        "0X7F000001",
        "127.0.0.0X1",
    ] {
        bad(
            &rig,
            "api.start-shell",
            &sb(json!({"enabled": true, "network": {"allowedDomains": [domain]}})),
            "sandbox",
        );
    }
    let root = tempfile::tempdir().unwrap();
    for name in ["a*b", "a?b", "a[b", "a]b"] {
        let dir = root.path().join(name);
        std::fs::create_dir(&dir).unwrap();
        let path = dir.canonicalize().unwrap().display().to_string();
        bad(
            &rig,
            "api.start-shell",
            &launch(json!({"workspace": path, "sandbox": {"enabled": true}})),
            "workspace",
        );
        bad(
            &rig,
            "api.start-shell",
            &launch(json!({"extra-workspaces": [path], "sandbox": {"enabled": true}})),
            "extra-workspaces",
        );
    }
    std::thread::sleep(Duration::from_millis(300));
    assert!(rig.log().is_empty(), "a process ran");
}

fn launch(extra: Value) -> String {
    let mut doc = json!({"version": 1, "workspace": "scratch"});
    for (k, v) in extra.as_object().unwrap() {
        doc[k] = v.clone();
    }
    doc.to_string()
}
fn bad(rig: &Rig, function: &str, text: &str, field: &str) {
    let r = rig.call(function, json!({"launch": text}));
    let r = r.as_str().unwrap();
    assert!(
        r.starts_with(&format!("bad-launch:{field}:")),
        "{text}\n  gave {r}, wanted field {field}"
    );
}

#[test]
// HOST-F-66 (part): checks each field of the launch document outside the closed grammar (mode, allow, tools, version, an unknown field, and more) is `bad-launch` naming the field with no stream, no process and no scratch folder; not the grant, the arguments the host fixes or the workspace consent (siblings).
// HOST-F-74 (part): checks a file-tool allow rule that is bare (`Read`, `Write`) or not relative (`/etc/**`, `~/x`, `//x`, `../x`) is `bad-launch` naming `allow`; not the empty or star argument, the protected paths in the settings or the refusal of an `allow` answer (siblings).
fn ac4_each_field_outside_its_grammar_is_bad_launch_with_no_stream_and_no_process_host_f_66_host_f_74()
 {
    let rig = Rig::new(&[]);
    let long = "x".repeat(65 * 1024);
    let agent = |extra: Value| {
        let mut a =
            json!({"name":"rev","description":"d","prompt":"p","tools":["Read"],"model":"sonnet"});
        for (k, v) in extra.as_object().unwrap() {
            a[k] = v.clone();
        }
        launch(json!({"tools":["Read"],"subagents":[a]}))
    };
    let cases: Vec<(String, &str)> = vec![
        (
            r#"{"version":1,"workspace":"scratch","bogus":1}"#.into(),
            "bogus",
        ),
        (r#"{"version":2,"workspace":"scratch"}"#.into(), "version"),
        (r#"{"workspace":"scratch"}"#.into(), "version"),
        (launch(json!({"model":"bad model"})), "model"),
        (launch(json!({"model":""})), "model"),
        (
            launch(json!({"fallback-models":["a","b","c","d","e"]})),
            "fallback-models",
        ),
        (launch(json!({"effort":"extreme"})), "effort"),
        (launch(json!({"tools":["Bash"]})), "tools"),
        (launch(json!({"tools":["Nope"]})), "tools"),
        (launch(json!({"allow":["Read"]})), "allow"),
        (launch(json!({"allow":["Write"]})), "allow"),
        (launch(json!({"allow":["Read(/etc/**)"]})), "allow"),
        (launch(json!({"allow":["Read(~/x)"]})), "allow"),
        (launch(json!({"allow":["Read(//x)"]})), "allow"),
        (launch(json!({"allow":["Glob(../x)"]})), "allow"),
        (launch(json!({"allow":["Bash(ls)"]})), "allow"),
        (launch(json!({"allow":["Read(a\nb)"]})), "allow"),
        (launch(json!({"allow":["Read(a(b))"]})), "allow"),
        (launch(json!({"deny":["Bad Name"]})), "deny"),
        (launch(json!({"mode":"auto"})), "mode"),
        (launch(json!({"mode":"bypassPermissions"})), "mode"),
        (agent(json!({"permissionMode":"auto"})), "subagents"),
        (agent(json!({"tools":["Write"]})), "subagents"),
        (agent(json!({"name":"Bad Name"})), "subagents"),
        (launch(json!({"subagent-depth":4})), "subagent-depth"),
        (launch(json!({"max-turns":0})), "max-turns"),
        (launch(json!({"max-turns":1001})), "max-turns"),
        (launch(json!({"max-budget-usd":0})), "max-budget-usd"),
        (launch(json!({"session":{"new":"x"}})), "session"),
        (
            launch(
                json!({"session":{"new":"7b1f1b7e-8c4a-4b9e-9d0a-2f5d6c1a3e4f","at":"7b1f1b7e-8c4a-4b9e-9d0a-2f5d6c1a3e4f"}}),
            ),
            "session",
        ),
        (launch(json!({"profile":"a b"})), "profile"),
        (
            launch(json!({"system-prompt":{"replace":long}})),
            "system-prompt",
        ),
        (
            launch(json!({"system-prompt":{"replace":"a","append":"b"}})),
            "system-prompt",
        ),
        (
            launch(json!({"json-schema":{"type":"nonsense"}})),
            "json-schema",
        ),
        (launch(json!({"ask":"yes"})), "ask"),
        (
            launch(json!({"pre-tool-check":{"timeout-s":4}})),
            "pre-tool-check",
        ),
        (
            launch(json!({"pre-tool-check":{"timeout-s":121}})),
            "pre-tool-check",
        ),
        (launch(json!({"pre-tool-check":{}})), "pre-tool-check"),
        (
            launch(json!({"pre-tool-check":{"timeout-s":5,"x":1}})),
            "pre-tool-check",
        ),
        // Built by S103 (19.5): a value that is no handle, and a handle the origin client does
        // not hold, are `bad-launch {field: "agent-handle"}`; neither names a stage.
        (launch(json!({"agent-handle":"h"})), "agent-handle"),
        (launch(json!({"agent-handle":7})), "agent-handle"),
        (
            launch(json!({"agent-handle":"A".repeat(32)})),
            "agent-handle",
        ),
        (
            launch(json!({"agent-handle":"a".repeat(32)})),
            "agent-handle",
        ),
        (
            launch(json!({"skills":[{"name":"s","files":{}}]})),
            "skills",
        ),
        (launch(json!({"sandbox":{"enabled":true}})), "sandbox"),
        (launch(json!({"workspace":"/tmp/x"})), "workspace"),
        (launch(json!({"workspace":"scratch:xyz"})), "workspace"),
        (
            launch(json!({"workspace":format!("scratch:{}", "a".repeat(32))})),
            "workspace",
        ),
        (
            launch(json!({"extra-workspaces":["scratch"]})),
            "extra-workspaces",
        ),
        (
            launch(json!({"extra-workspaces":[format!("scratch:{}", "b".repeat(32))]})),
            "extra-workspaces",
        ),
    ];
    for (text, field) in &cases {
        bad(&rig, "api.start", text, field);
    }
    let stages = ["skills"];
    for (text, field) in cases.iter().filter(|(_, f)| stages.contains(f)) {
        let r = rig.call("api.start", json!({"launch": text}));
        assert!(
            r.as_str().unwrap().contains("stage")
                || r.as_str().unwrap().contains("slice")
                || r.as_str().unwrap().contains("section 18"),
            "{field}: {r}"
        );
    }
    std::thread::sleep(Duration::from_millis(300));
    assert!(rig.ended().is_empty());
    assert!(rig.log().is_empty(), "a process ran");
    assert!(!rig.home.path().join("runs").exists());
    assert!(!rig.home.path().join("scratch").exists());
}

#[test]
// HOST-F-66 (part): checks a scratch id that another identity owns is `bad-launch` naming `workspace` or `extra-workspaces`; not other fields, the grant or the workspace consent (siblings).
fn ac4_a_scratch_id_that_another_identity_owns_is_bad_launch_host_f_66() {
    let mut rig = Rig::new(&[]);
    rig.close();
    let id = "c".repeat(32);
    crate::claude::add_scratch(&rig, &id, "local/other");
    rig.open();
    let text = launch(json!({"workspace": format!("scratch:{id}")}));
    bad(&rig, "api.start", &text, "workspace");
    let text = launch(json!({"extra-workspaces": [format!("scratch:{id}")]}));
    bad(&rig, "api.start", &text, "extra-workspaces");
}

#[test]
// HOST-F-66 (part): checks the `Bash` allow grammar of a shell start refuses the listed rules that run other commands with `bad-launch` naming `allow` and accepts plain ones; not the other fields, the grant or the workspace consent (siblings).
fn ac4_the_bash_grammar_refuses_what_runs_other_commands_and_allows_plain_ones_host_f_66() {
    let rig = Rig::new(&[]);
    let shell = |rule: &str| {
        let text = launch(json!({"sandbox":{"enabled":true},"allow":[rule]}));
        rig.call("api.start-shell", json!({"launch": text}))
            .as_str()
            .unwrap()
            .to_owned()
    };
    for rule in [
        "Bash",
        "Bash()",
        "Bash(:*)",
        "Bash(python3 x)",
        "Bash(python3.12:*)",
        "Bash(node x)",
        "Bash(sh -c x)",
        "Bash(ls; rm x)",
        "Bash(ls | wc)",
        "Bash(ls $HOME)",
        "Bash(/bin/ls)",
        "Bash(ls:x)",
        "Bash(~/x)",
        "Bash(find . -exec rm {} +)",
        "Bash(find . -ok x)",
        "Bash(find * -name x)",
        "Bash(npm run x)",
        "Bash(npm test:*)",
        "Bash(npm install -g x)",
        "Bash(npm)",
        "Bash(yarn ls)",
        "Bash(env x)",
        "Bash(xargs rm)",
        "Bash(ls é)",
    ] {
        let r = shell(rule);
        assert!(r.starts_with("bad-launch:allow:"), "{rule} gave {r}");
    }
    for rule in [
        "Bash(ls:*)",
        "Bash(npm test)",
        "Bash(git status)",
        "Bash(find . -name x)",
        "Bash(uv sync)",
    ] {
        let r = shell(rule);
        assert_eq!(r.len(), 32, "{rule} gave {r}");
    }
    // Deny rules are not held to the grammar.
    let text = launch(json!({"sandbox":{"enabled":true},"deny":["Bash(python3:*)"]}));
    assert_eq!(
        rig.call("api.start-shell", json!({"launch": text}))
            .as_str()
            .unwrap()
            .len(),
        32
    );
}

/// Adversarial (S99): Claude Code 2.1.330's rule parser (`Ur`) drops a content of `""` or `"*"`
/// and keeps the bare tool name, so `Write(*)` and `Read()` are the bare `Write` and `Read`,
/// which match every path; 19.3 (Protected reads) refuses a bare file-tool allow.
#[test]
// HOST-F-74 (part): checks a file-tool allow rule with an empty or `*` argument (the bare tool name) is `bad-launch` naming `allow`; not other bare or absolute forms, the protected paths in the settings or the refusal of an `allow` answer (siblings).
fn adv_s99_file_allow_with_an_empty_or_star_argument_is_a_bare_name_host_f_74() {
    let rig = Rig::new(&[]);
    for rule in [
        "Write(*)",
        "Read(*)",
        "Edit(*)",
        "NotebookEdit(*)",
        "Glob(*)",
        "Grep(*)",
        "Read()",
        "Write()",
    ] {
        let text = launch(json!({
            "tools": ["Read", "Write", "Edit", "Glob", "Grep", "NotebookEdit"],
            "allow": [rule],
        }));
        bad(&rig, "api.start", &text, "allow");
    }
}

#[test]
// HOST-F-74 (part): checks a relative file-tool allow pattern that holds a star (`Read(**)`, `Edit(src/*)`) is accepted; not the refusal of a bare or absolute rule (siblings).
fn ac1_s99_a_file_allow_with_a_relative_pattern_that_holds_a_star_is_kept_host_f_74() {
    let rig = Rig::new(&[]);
    for rule in [
        "Read(**)",
        "Write(*.rs)",
        "Edit(src/*)",
        "Glob(**/*)",
        "Grep(**)",
    ] {
        let text = launch(json!({
            "tools": ["Read", "Write", "Edit", "Glob", "Grep"],
            "allow": [rule],
        }));
        let r = rig.call("api.start", json!({"launch": text}));
        assert_eq!(r.as_str().unwrap().len(), 32, "{rule} gave {r}");
    }
}

// ---- S100 AC1: ask and pre-tool-check ----------------------------------------------------

#[test]
// HOST-F-66 (part): checks `ask: true` makes the host fix `--permission-prompts=host` and `--permission-prompt-tool=stdio` in place of `none`; not other arguments, the grammar, the grant or the workspace consent (siblings).
fn s100_ac1_ask_true_gives_the_host_prompt_flags_in_the_place_of_none_host_f_66() {
    let rig = Rig::new(&[]);
    let s = rig.start_ok(&launch(json!({"ask":true,"mode":"manual"})));
    rig.wait_items(&s, 2);
    let args = rig.entries("ARG");
    let at = |a: &str| {
        args.iter()
            .position(|x| x == a)
            .unwrap_or_else(|| panic!("{a}"))
    };
    assert_eq!(
        at("--permission-prompts=host"),
        at("--permission-mode=default") + 1
    );
    assert_eq!(
        at("--permission-prompt-tool=stdio"),
        at("--permission-prompts=host") + 1
    );
    assert!(!args.contains(&"--permission-prompts=none".to_owned()));
}

#[test]
// HOST-F-66 (part): checks a `pre-tool-check` of 5 and of 120 seconds puts the host's PreToolUse hook in `initialize`; not the refusal of 4 or 121 (the grammar sibling), the grant or the workspace consent.
fn s100_ac1_pre_tool_check_puts_the_hook_in_initialize_for_5_to_120_seconds_host_f_66() {
    let rig = Rig::new(&[]);
    for t in [5, 120] {
        let s = rig.start_ok(&launch(json!({"pre-tool-check":{"timeout-s":t}})));
        rig.wait_items(&s, 2);
    }
    let inits: Vec<Value> = rig
        .entries("IN")
        .iter()
        .filter(|l| l.contains(r#""subtype":"initialize""#))
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(inits.len(), 2);
    let mut timeouts: Vec<u64> = vec![];
    for init in &inits {
        let hook = &init["request"]["hooks"]["PreToolUse"];
        assert_eq!(hook.as_array().unwrap().len(), 1);
        assert_eq!(hook[0]["matcher"], "*");
        assert_eq!(hook[0]["onFailure"], "block");
        assert_eq!(hook[0]["hookCallbackIds"].as_array().unwrap().len(), 1);
        timeouts.push(hook[0]["timeout"].as_u64().unwrap());
    }
    timeouts.sort_unstable();
    assert_eq!(timeouts, [5, 120]);
}

#[test]
fn s100_ac1_a_callback_needs_hook_support_in_the_answer_to_initialize() {
    for reply in [
        r#"{"hooks_applied":true}"#,
        r#"{"hook_on_failure_supported":true,"hooks_applied":false}"#,
        r#"{"hook_on_failure_supported":false}"#,
    ] {
        let rig = Rig::new(&[("reply", reply.as_bytes())]);
        let s = rig.start_ok(&launch(json!({"pre-tool-check":{"timeout-s":5}})));
        let ended = rig.wait_ended(1);
        assert_eq!(ended, [format!("{s} mismatch(hooks)")], "{reply}");
        assert!(rig.items(&s).is_empty(), "{reply}");
    }
    // Without a callback the answer is not read for it.
    let rig = Rig::new(&[("reply", br#"{}"#)]);
    let s = rig.start_ok(LAUNCH_PLAIN);
    rig.wait_items(&s, 2);
}

const LAUNCH_PLAIN: &str = r#"{"version":1,"workspace":"scratch"}"#;

#[test]
// HOST-F-66 (part): checks that with `claude-code` withdrawn a start and a shell start are refused `not_granted`, with no process and no scratch folder; not the `claude-code-shell` grant (`regress_s383_a_shell_start_without_only_the_shell_grant_is_not_granted_host_f_66` checks it), the grammar, the fixed arguments or the workspace consent (siblings).
fn s57_without_the_grant_start_is_not_granted_host_f_66() {
    use watane_host::watane_pkg::Grant;
    let rig = Rig::new(&[]);
    let claude = crate::streams::local("claude");
    rig.host().revoke(&claude, &Grant::ClaudeCode).unwrap();
    let e = rig
        .call_as(
            watane_host::Caller::Page,
            "claude",
            "api.start",
            json!({"launch": crate::claude::LAUNCH}),
        )
        .unwrap_err();
    assert_eq!(e.code, watane_host::CallCode::NotGranted, "{e:?}");
    let shell = r#"{"version":1,"workspace":"scratch","sandbox":{"enabled":true}}"#;
    rig.host().revoke(&claude, &Grant::ClaudeCodeShell).unwrap();
    let e = rig
        .call_as(
            watane_host::Caller::Page,
            "claude",
            "api.start-shell",
            json!({"launch": shell}),
        )
        .unwrap_err();
    assert_eq!(e.code, watane_host::CallCode::NotGranted, "{e:?}");
    std::thread::sleep(Duration::from_millis(300));
    assert!(rig.log().is_empty(), "the program ran");
    assert!(!rig.home.path().join("scratch").exists());
}

/// S383 acceptance: the s57 pin withdraws `claude-code` before it withdraws `claude-code-shell`,
/// so it cannot tell that the shell start checks its own grant. Here only `claude-code-shell` is
/// withdrawn; `claude-code` stays granted.
#[test]
// HOST-F-66 (part): checks that with only `claude-code-shell` withdrawn a shell start is refused `not_granted`, with no process and no scratch folder; not the `claude-code` grant for a plain start (`s57_without_the_grant_start_is_not_granted_host_f_66`), the grammar, the fixed arguments or the workspace consent (siblings).
fn regress_s383_a_shell_start_without_only_the_shell_grant_is_not_granted_host_f_66() {
    use watane_host::watane_pkg::Grant;
    let rig = Rig::new(&[]);
    let claude = crate::streams::local("claude");
    rig.host().revoke(&claude, &Grant::ClaudeCodeShell).unwrap();
    let shell = r#"{"version":1,"workspace":"scratch","sandbox":{"enabled":true}}"#;
    let e = rig
        .call_as(
            watane_host::Caller::Page,
            "claude",
            "api.start-shell",
            json!({"launch": shell}),
        )
        .unwrap_err();
    assert_eq!(e.code, watane_host::CallCode::NotGranted, "{e:?}");
    std::thread::sleep(Duration::from_millis(300));
    assert!(rig.log().is_empty(), "the program ran");
    assert!(!rig.home.path().join("scratch").exists());
}
