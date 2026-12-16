#![allow(clippy::unwrap_used, reason = "tests may panic")]
//! Stage A2, first slice (TECHNICAL 19.3, 19.9; FUNCTIONAL S63, S64, S67, S69): `claude-code`
//! on host's own fake `claude` (`tests/fixtures/fake-claude/claude`). The S100 tests at the end
//! cover asks, checks, `answer` and `interrupt`.

use crate::streams::{call_as, fixture, local, wait};
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;
use watane_host::{Caller, Host, Limits, Mode, TestClock};

pub(crate) const INIT: &str = r#"{"type":"system","subtype":"init","tools":[],"mcp_servers":[],"agents":[],"permissionMode":"default","plugins":[{"name":"watane-run"}]}"#;
pub(crate) const LAUNCH: &str = r#"{"version":1,"workspace":"scratch"}"#;

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn regress_s220_not_protected_names_local_addresses_of_the_shell_allowlist() {
    let doc =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/TECHNICAL.md")).unwrap();
    let claude =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/claude/TECHNICAL.md"))
            .unwrap();
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s14 = &doc[doc.find("## 14. Security properties").unwrap()..doc.find("## 16. ").unwrap()];
    assert!(
        !flat(&s14[s14.find("Not protected (spec §6)").unwrap()..])
            .contains("whether that sandbox blocks loopback is not yet probed")
    );
    let s193 = flat(&claude[claude.find("## 19.3 Claude Code").unwrap()..]);
    assert!(s193.contains("local address"));
}

/// A preview home with the `claude` fixture, and a folder with the fake `claude` and its files.
pub(crate) struct Rig {
    pub home: TempDir,
    pub fake: TempDir,
    pub host: Option<Arc<Host>>,
}
impl Rig {
    /// `files`: the files beside the fake (`init`, `lines`, ...). `init` defaults to `INIT`.
    pub fn new(files: &[(&str, &[u8])]) -> Self {
        let home = tempfile::tempdir().unwrap();
        let fake = tempfile::tempdir().unwrap();
        let program = fake.path().join("claude");
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-claude/claude"),
            &program,
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut rig = Self {
            home,
            fake,
            host: None,
        };
        if !files.iter().any(|(n, _)| *n == "init") {
            rig.put("init", format!("{INIT}\n").as_bytes());
        }
        for (name, body) in files {
            rig.put(name, body);
        }
        rig.open();
        rig
    }
    pub fn put(&self, name: &str, body: &[u8]) {
        std::fs::write(self.fake.path().join(name), body).unwrap();
    }
    pub fn program(&self) -> PathBuf {
        self.fake.path().join("claude")
    }
    pub fn open(&mut self) {
        let host = Host::open(self.home.path(), Mode::Preview, Limits::default()).unwrap();
        host.set_fake_claude(&self.program()).unwrap();
        if host.mods().is_empty() {
            host.install_folders(
                &[
                    fixture("claude"),
                    fixture("claude-b"),
                    fixture("claude-front"),
                ],
                0,
            )
            .unwrap();
        }
        self.host = Some(host);
    }
    pub fn host(&self) -> &Arc<Host> {
        self.host.as_ref().unwrap()
    }
    /// Closes the host and waits until its workers have let go of the state database.
    pub fn close(&mut self) {
        self.host = None;
        let path = self.home.path().join("state/state.redb");
        wait("the state database", Duration::from_secs(10), || {
            redb::Database::open(&path).is_ok()
        });
    }
    pub fn call(&self, function: &str, args: Value) -> Value {
        self.call_as(Caller::Page, "claude", function, args)
            .unwrap()
    }
    pub fn call_as(
        &self,
        caller: Caller,
        target: &str,
        function: &str,
        args: Value,
    ) -> Result<Value, watane_host::CallError> {
        call_as(self.host(), caller, target, function, args)
    }
    /// `api.start`: the stream id, or the error text.
    pub fn start(&self, launch: &str) -> String {
        self.call("api.start", json!({"launch": launch}))
            .as_str()
            .unwrap()
            .to_owned()
    }
    pub fn start_ok(&self, launch: &str) -> String {
        let s = self.start(launch);
        assert_eq!(s.len(), 32, "no stream id: {s}");
        s
    }
    pub fn items(&self, s: &str) -> Vec<String> {
        serde_json::from_value(self.call("api.items", json!({"s": s}))).unwrap()
    }
    pub fn wait_items(&self, s: &str, n: usize) -> Vec<String> {
        wait("items", Duration::from_secs(20), || {
            self.items(s).len() >= n
        });
        self.items(s)
    }
    pub fn ended(&self) -> Vec<String> {
        serde_json::from_value(self.call("api.ended", Value::Null)).unwrap()
    }
    pub fn wait_ended(&self, n: usize) -> Vec<String> {
        wait("ended", Duration::from_secs(20), || self.ended().len() >= n);
        self.ended()
    }
    /// The fake's log, one entry per line.
    pub fn log(&self) -> Vec<String> {
        std::fs::read_to_string(self.fake.path().join("claude.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
    pub fn wait_log(&self, what: &str, check: impl Fn(&[String]) -> bool) -> Vec<String> {
        wait(what, Duration::from_secs(20), || check(&self.log()));
        self.log()
    }
    /// The entries of one kind: `ARG`, `ENV`, `IN`, `PID`, `CHILD`, `CWD`.
    pub fn entries(&self, kind: &str) -> Vec<String> {
        let prefix = format!("{kind} ");
        self.log()
            .iter()
            .filter_map(|l| l.strip_prefix(&prefix).map(str::to_owned))
            .collect()
    }
}

/// The scratch id from the `initialized` item.
pub(crate) fn workspace_of(item: &str) -> String {
    let v: Value = serde_json::from_str(item).unwrap();
    assert_eq!(v["type"], "initialized");
    v["workspace"].as_str().unwrap().to_owned()
}
/// The owner of a scratch id in the `scratch` table; the host must be closed.
pub(crate) fn scratch_owner(rig: &Rig, id: &str) -> Option<String> {
    let db = redb::Database::open(rig.home.path().join("state/state.redb")).unwrap();
    let read = redb::ReadableDatabase::begin_read(&db).unwrap();
    let table = read
        .open_table(redb::TableDefinition::<&str, &str>::new("scratch"))
        .unwrap();
    let owner = redb::ReadableTable::get(&table, id).unwrap();
    owner.map(|v| v.value().to_owned())
}
/// Adds a `scratch` row; the host must be closed.
pub(crate) fn add_scratch(rig: &Rig, id: &str, owner: &str) {
    let db = redb::Database::open(rig.home.path().join("state/state.redb")).unwrap();
    let txn = db.begin_write().unwrap();
    txn.open_table(redb::TableDefinition::<&str, &str>::new("scratch"))
        .unwrap()
        .insert(id, owner)
        .unwrap();
    txn.commit().unwrap();
}
/// The `generation` row of the `host` table; the host must be closed.
pub(crate) fn stored_generation(rig: &Rig) -> u64 {
    let db = redb::Database::open(rig.home.path().join("state/state.redb")).unwrap();
    let read = redb::ReadableDatabase::begin_read(&db).unwrap();
    let table = read
        .open_table(redb::TableDefinition::<&str, u64>::new("host"))
        .unwrap();
    let value = redb::ReadableTable::get(&table, "generation").unwrap();
    value.unwrap().value()
}
fn alive(pid: i32) -> bool {
    // A zombie is gone for this purpose. `ps` works on Linux and macOS alike.
    let out = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    out.status.success() && !String::from_utf8_lossy(&out.stdout).trim().starts_with('Z')
}

#[test]
// HOST-F-66 (part): checks a scratch launch runs the program with the arguments and environment the host fixes (a 0700 scratch folder, literal first 8 arguments); not the grant, the closed grammar or the workspace consent (siblings).
fn ac5_a_scratch_launch_runs_the_fake_with_the_fixed_arguments_and_environment_host_f_66() {
    let rig = Rig::new(&[]);
    let s =
        rig.start_ok(r#"{"version":1,"workspace":"scratch","model":"sonnet","tools":["Read"]}"#);
    let items = rig.wait_items(&s, 2);
    let workspace = workspace_of(&items[0]);
    let id = workspace.strip_prefix("scratch:").unwrap();
    assert_eq!(id.len(), 32);
    let home = rig.host().home().to_path_buf();
    let scratch = home.join("scratch").join(id);
    assert_eq!(
        std::fs::metadata(&scratch).unwrap().permissions().mode() & 0o777,
        0o700
    );
    let args = rig.entries("ARG");
    assert_eq!(
        args[..8],
        [
            "-p",
            "--input-format=stream-json",
            "--output-format=stream-json",
            "--verbose",
            "--restricted",
            "--strict-mcp-config",
            "--system-prompt-snapshot=off",
            "--setting-sources="
        ]
    );
    assert!(args[8].starts_with("--settings={"));
    assert_eq!(
        args[9..12],
        [
            "--model=sonnet",
            "--tools=Read",
            "--permission-prompts=none"
        ]
    );
    let plugin = args[12].strip_prefix("--plugin-dir=").unwrap();
    let plugin = Path::new(plugin);
    assert_eq!(plugin.file_name().unwrap(), "watane-run");
    assert!(plugin.starts_with(home.join("runs")));
    assert!(plugin.join(".claude-plugin/plugin.json").is_file());
    assert_eq!(args.len(), 13);
    // The program's own working folder, the group and its pid record.
    assert_eq!(
        rig.entries("CWD"),
        [scratch.canonicalize().unwrap().display().to_string()]
    );
    let pid = rig.entries("PID")[0].clone();
    let record = std::fs::read_to_string(home.join("runs/pids")).unwrap();
    let fields: Vec<&str> = record.split_whitespace().collect();
    assert_eq!(fields.len(), 3, "pgid boot-id start-time: {record:?}");
    assert_eq!(fields[0], pid);
    // The group: the program is its own leader.
    let pgid = std::process::Command::new("ps")
        .args(["-o", "pgid=", "-p", &pid])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&pgid.stdout).trim(),
        pid,
        "process group differs from the pid"
    );
    // The environment: only the variables of 19.3.
    let env = rig.entries("ENV");
    let names: Vec<&str> = env.iter().map(|e| e.split('=').next().unwrap()).collect();
    for name in &names {
        assert!(
            matches!(
                *name,
                "HOME"
                    | "USER"
                    | "LOGNAME"
                    | "LANG"
                    | "TMPDIR"
                    | "SHELL"
                    | "PATH"
                    | "PWD"
                    | "OLDPWD"
                    | "SHLVL"
                    | "_"
                    | "CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH"
                    | "CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS"
                    | "CLAUDE_CODE_OAUTH_TOKEN"
            ) || name.starts_with("LC_"),
            "the environment holds {name}"
        );
    }
    assert!(env.contains(
        &"PATH=/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin".to_owned()
    ));
    assert!(env.contains(&"CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH=1".to_owned()));
    assert!(env.contains(&"CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS=1".to_owned()));
    assert!(!names.contains(&"CARGO_MANIFEST_DIR"));
}

#[test]
// HOST-F-74 (part): checks the `--settings` deny rules hold the protected write paths and the credential reads of the watane home and the user's home for every file tool, and no unsandboxed commands; not the sandbox's read block, the refusal of a bare allow rule or of an `allow` answer outside the workspaces (siblings).
fn ac6_the_settings_hold_the_protected_paths_the_protected_reads_and_no_unsandboxed_commands_host_f_74()
 {
    let rig = Rig::new(&[]);
    let s = rig.start_ok(LAUNCH);
    rig.wait_items(&s, 2);
    let args = rig.entries("ARG");
    let settings = args
        .iter()
        .find_map(|a| a.strip_prefix("--settings="))
        .unwrap();
    let v: Value = serde_json::from_str(settings).unwrap();
    assert_eq!(v["sandbox"], json!({"allowUnsandboxedCommands": false}));
    let deny: Vec<String> = v["permissions"]["deny"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r.as_str().unwrap().to_owned())
        .collect();
    for tool in ["Edit", "Write", "NotebookEdit"] {
        for p in [
            ".git/**",
            ".claude/**",
            ".agents/**",
            ".codex/**",
            "**/.aws/**",
            "**/CLAUDE.md",
            "**/AGENTS.md",
            ".mcp.json",
            ".envrc",
            "**/.github/workflows/**",
            "build.rs",
            "package.json",
            "Makefile",
            ".husky/**",
        ] {
            assert!(deny.contains(&format!("{tool}({p})")), "{tool}({p})");
        }
    }
    let home = rig.host().home().canonicalize().unwrap();
    let user = PathBuf::from(std::env::var("HOME").unwrap())
        .canonicalize()
        .unwrap();
    let mut reads: Vec<String> = [
        "app/**",
        "dist/**",
        "log/**",
        "net/**",
        "state/**",
        "folders",
        "folders/**",
        "installed.json",
        "generations",
        "generations/**",
        "staging",
        "staging/**",
        "configurations",
        "configurations/**",
        "catalog.current",
        "toolsets.json",
    ]
    .iter()
    .map(|p| format!("/{}", home.join(p).display()))
    .collect();
    reads.extend(
        [
            ".claude/**",
            ".claude.json",
            ".codex/**",
            ".ssh/**",
            ".aws/**",
            ".gnupg/**",
            ".netrc",
            ".git-credentials",
            ".config/gh/**",
            ".docker/**",
            ".kube/**",
            "Library/Keychains/**",
        ]
        .iter()
        .map(|p| format!("/{}", user.join(p).display())),
    );
    for path in reads {
        assert!(path.starts_with("//"), "{path}");
        for tool in ["Read", "Glob", "Grep", "Edit", "Write", "NotebookEdit"] {
            assert!(deny.contains(&format!("{tool}({path})")), "{tool}({path})");
        }
    }
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn ac7_initialized_comes_first_and_lines_are_items_or_wrapped() {
    let lines: Vec<u8> = [
        &br#"{"type":"assistant","n":1}"#[..],
        br#"{"type":"ask","id":"x"}"#,
        b"{\"type\":\"x\",\"t\":\"\xff\"}",
        b"not json",
        br#"{"a":1,"a":2}"#,
        br#"{"type":"system","subtype":"session_state_changed","state":"idle"}"#,
    ]
    .iter()
    .flat_map(|l| l.iter().copied().chain(std::iter::once(b'\n')))
    .collect();
    let rig = Rig::new(&[("lines", &lines)]);
    let s = rig.start_ok(LAUNCH);
    let items = rig.wait_items(&s, 8);
    let ws = workspace_of(&items[0]);
    assert_eq!(
        items[0],
        format!(r#"{{"type":"initialized","workspace":"{ws}"}}"#)
    );
    assert_eq!(items[1], INIT);
    assert_eq!(items[2], r#"{"type":"assistant","n":1}"#);
    let wrapped = |i: usize| -> Value { serde_json::from_str(&items[i]).unwrap() };
    assert_eq!(
        wrapped(3),
        json!({"type":"wrapped","line":r#"{"type":"ask","id":"x"}"#})
    );
    assert_eq!(
        wrapped(4),
        json!({"type":"wrapped","line":"{\"type\":\"x\",\"t\":\"\u{fffd}\"}"})
    );
    assert_eq!(wrapped(5), json!({"type":"wrapped","line":"not json"}));
    assert_eq!(
        wrapped(6),
        json!({"type":"wrapped","line":r#"{"a":1,"a":2}"#})
    );
    assert_eq!(
        items[7],
        r#"{"type":"system","subtype":"session_state_changed","state":"idle"}"#
    );
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn ac7_an_init_that_differs_from_the_launch_kills_the_group_and_ends_mismatch() {
    let cases = [
        (
            "tools",
            r#"{"type":"system","subtype":"init","tools":["Bash"],"mcp_servers":[],"agents":[],"permissionMode":"default","plugins":[]}"#,
        ),
        (
            "mcp_servers",
            r#"{"type":"system","subtype":"init","tools":[],"mcp_servers":[{"name":"x","status":"connected"}],"agents":[],"permissionMode":"default","plugins":[]}"#,
        ),
        (
            "agents",
            r#"{"type":"system","subtype":"init","tools":[],"mcp_servers":[],"agents":["spy"],"permissionMode":"default","plugins":[]}"#,
        ),
        (
            "plugins",
            r#"{"type":"system","subtype":"init","tools":[],"mcp_servers":[],"agents":[],"permissionMode":"default","plugins":[{"name":"evil"}]}"#,
        ),
        (
            "permissionMode",
            r#"{"type":"system","subtype":"init","tools":[],"mcp_servers":[],"agents":[],"permissionMode":"acceptEdits","plugins":[]}"#,
        ),
    ];
    for (field, init) in cases {
        let rig = Rig::new(&[("init", format!("{init}\n").as_bytes()), ("spawn", b"")]);
        let s = rig.start_ok(LAUNCH);
        assert_eq!(rig.wait_ended(1), [format!("{s} mismatch({field})")]);
        let pid: i32 = rig.entries("PID")[0].parse().unwrap();
        wait("the group to die", Duration::from_secs(10), || !alive(pid));
        let child: i32 = rig.entries("CHILD")[0].parse().unwrap();
        wait("the child to die", Duration::from_secs(10), || {
            !alive(child)
        });
    }
}

#[test]
fn ac7_a_plugin_of_claude_codes_own_and_the_mode_dont_ask_match() {
    let init = r#"{"type":"system","subtype":"init","tools":["Read"],"mcp_servers":[],"agents":["general-purpose","rev","Explore"],"permissionMode":"dontAsk","plugins":[{"name":"watane-run"},{"name":"cc-plugin-x"}]}"#;
    let rig = Rig::new(&[("init", format!("{init}\n").as_bytes())]);
    let launch = r#"{"version":1,"workspace":"scratch","mode":"dont-ask","tools":["Read"],"subagents":[{"name":"rev","description":"d","prompt":"p","tools":["Read"],"model":"sonnet"}]}"#;
    let s = rig.start_ok(launch);
    let items = rig.wait_items(&s, 2);
    assert_eq!(items[1], init);
    assert!(rig.ended().is_empty());
    let args = rig.entries("ARG");
    assert!(args.contains(&"--permission-mode=dontAsk".to_owned()));
    assert!(args.contains(
        &r#"--agents={"rev":{"description":"d","model":"sonnet","prompt":"p","tools":["Read"]}}"#
            .to_owned()
    ));
}

#[test]
fn ac8_without_ask_or_check_in_the_launch_a_request_is_denied_at_once_and_pushes_no_item() {
    // Well-formed requests that the launch did not ask for (no `ask`, no `pre-tool-check`).
    let lines = br#"{"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"Read","input":{},"tool_use_id":"t1"}}
{"type":"control_request","request_id":"r2","request":{"subtype":"hook_callback","callback_id":"c","tool_use_id":"t2","input":{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{}}}}
{"type":"assistant","n":1}
"#;
    let rig = Rig::new(&[("lines", lines)]);
    let s = rig.start_ok(LAUNCH);
    let items = rig.wait_items(&s, 3);
    assert_eq!(items[2], r#"{"type":"assistant","n":1}"#);
    assert_eq!(items.len(), 3);
    let log = rig.wait_log("the denies", |l| {
        l.iter().filter(|e| e.contains("control_response")).count() >= 2
    });
    let ins: Vec<Value> = log
        .iter()
        .filter_map(|l| l.strip_prefix("IN "))
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(ins[1]["response"]["response"]["behavior"], "deny");
    assert_eq!(ins[1]["response"]["request_id"], "r1");
    assert_eq!(ins[2]["response"]["request_id"], "r2");
    assert_eq!(
        ins[2]["response"]["response"]["hookSpecificOutput"]["permissionDecision"],
        "deny"
    );
}

#[test]
// HOST-F-67 (part): checks the only lines written to stdin are initialize, the accepted `say`, `interrupt` and `/compact` (four lines in all), and that a `say` of a call that fails writes nothing; not the refusal of a `/` say or of an `allow` answer to a check (siblings).
fn ac9_say_interrupt_and_compact_write_to_stdin_after_the_commit_host_f_67() {
    let rig = Rig::new(&[]);
    let s = rig.start_ok(LAUNCH);
    rig.wait_items(&s, 2);
    assert_eq!(
        rig.call("api.say", json!({"s": s, "text": "hello"})),
        json!("ok")
    );
    let log = rig.wait_log("the user line", |l| {
        l.iter().any(|e| e.contains(r#""type":"user""#))
    });
    let user: Vec<&String> = log
        .iter()
        .filter(|l| l.contains(r#""type":"user""#))
        .collect();
    assert_eq!(user.len(), 1);
    let v: Value = serde_json::from_str(user[0].strip_prefix("IN ").unwrap()).unwrap();
    assert_eq!(
        v,
        json!({"type":"user","message":{"role":"user","content":"hello"}})
    );
    // A call that traps after `say` writes nothing.
    let failed = rig.call_as(
        Caller::Page,
        "claude",
        "api.say-then-fail",
        json!({"s": s, "text": "lost"}),
    );
    failed.unwrap_err();
    assert_eq!(rig.call("api.interrupt", json!({"s": s})), json!("ok"));
    assert_eq!(rig.call("api.compact", json!({"s": s})), json!("ok"));
    // stdin is one queue: a written "lost" would be in the log before `/compact`.
    let log = rig.wait_log("compact", |l| l.iter().any(|e| e.contains("/compact")));
    assert!(!log.iter().any(|l| l.contains("lost")));
    let ins: Vec<Value> = log
        .iter()
        .filter_map(|l| l.strip_prefix("IN "))
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(ins[0]["request"], json!({"subtype":"initialize"}));
    assert_eq!(ins[2]["request"], json!({"subtype":"interrupt"}));
    assert_eq!(ins[2]["type"], "control_request");
    assert_eq!(
        ins[3],
        json!({"type":"user","message":{"role":"user","content":"/compact"}})
    );
    assert_eq!(ins.len(), 4);
}

#[test]
// HOST-F-67 (part): checks a `say` that begins with `/`, also after a space, a BOM or a zero-width space, is `slash-command` and `a /x` is accepted, and only that one `say` reached the program; not the refusal of an `allow` answer to a check or of a changed input (a sibling checks them).
fn ac9_say_refuses_slash_commands_strangers_and_unknown_streams_host_f_67() {
    let rig = Rig::new(&[]);
    let s = rig.start_ok(LAUNCH);
    rig.wait_items(&s, 2);
    for text in [" /x", "\u{feff}/x", "\u{200b}/x", "/x"] {
        assert_eq!(
            rig.call("api.say", json!({"s": s, "text": text})),
            json!("slash-command"),
            "{text:?}"
        );
    }
    let b = rig
        .call_as(
            Caller::Page,
            "claude-b",
            "api.say",
            json!({"s": s, "text": "hi"}),
        )
        .unwrap();
    assert_eq!(b, json!("not-yours"));
    let zero = "0".repeat(32);
    assert_eq!(
        rig.call("api.say", json!({"s": zero, "text": "hi"})),
        json!("unknown-stream")
    );
    assert_eq!(
        rig.call("api.answer", json!({"s": s, "ask": "1"})),
        json!("unknown-ask")
    );
    assert_eq!(
        rig.call("api.say", json!({"s": s, "text": "a /x"})),
        json!("ok")
    );
    // Stdin is one queue. Wait for this last line so any earlier unexpected
    // writes are in the log before cancel can kill the child.
    rig.wait_log("the accepted user line", |lines| {
        lines.iter().any(|line| {
            line.starts_with("IN ")
                && line.contains(r#""type":"user""#)
                && line.contains(r#""content":"a /x""#)
        })
    });
    rig.call("api.cancel", json!({"s": s}));
    rig.wait_ended(1);
    assert_eq!(
        rig.call("api.say", json!({"s": s, "text": "hi"})),
        json!("unknown-stream")
    );
    // Only the one `say` reached the program.
    let says = rig
        .entries("IN")
        .iter()
        .filter(|l| l.contains(r#""type":"user""#))
        .count();
    assert_eq!(says, 1);
}

#[test]
// HOST-F-71 (part): checks a preview with no fake program ends a `claude-code` start `no-binary` and runs nothing; not the refusal of the two accounts (siblings in https_stream.rs).
fn ac10_no_fake_gives_no_binary_and_an_old_version_gives_version_host_f_71() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("claude")], 0).unwrap();
    let s = call_as(
        &host,
        Caller::Page,
        "claude",
        "api.start",
        json!({"launch": LAUNCH}),
    )
    .unwrap();
    let s = s.as_str().unwrap().to_owned();
    wait("no-binary", Duration::from_secs(10), || {
        call_as(&host, Caller::Page, "claude", "api.ended", Value::Null).unwrap()
            == json!([format!("{s} no-binary")])
    });
    assert!(!home.path().join("scratch").exists());
    let rig = Rig::new(&[("version", b"2.1.294 (Claude Code)\n")]);
    let s = rig.start_ok(LAUNCH);
    assert_eq!(
        rig.wait_ended(1),
        [format!("{s} version(2.1.294 need 2.1.295)")]
    );
    assert!(rig.log().is_empty(), "the program ran");
    assert!(!rig.home.path().join("scratch").exists());

    let shell = Rig::new(&[("version", b"2.1.300 (Claude Code)\n")]);
    let launch = r#"{"version":1,"workspace":"scratch","sandbox":{"enabled":true}}"#;
    let s = shell.call("api.start-shell", json!({"launch": launch}));
    let s = s.as_str().unwrap();
    assert_eq!(
        shell.wait_ended(1),
        [format!("{s} version(2.1.300 need 2.1.330)")]
    );
    assert!(shell.log().is_empty(), "the shell program ran");
}

#[test]
// HOST-F-71 (part): checks the fake program can be set only in a preview, so a participant home cannot run another program through it; not a start in a preview or the accounts (siblings).
fn ac10_set_fake_claude_outside_a_preview_is_bad_request_host_f_71() {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path(), Mode::Home { app: None }, Limits::default()).unwrap();
    let e = host.set_fake_claude(Path::new("/bin/true")).unwrap_err();
    assert_eq!(e.code(), "bad_request");
}

/// A home with an app that approves every install, and the given accounts.
struct App(Option<Arc<dyn watane_host::AccountSource>>);
impl watane_host::Confirm for App {
    fn install(
        &self,
        request: watane_host::InstallRequest,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = watane_host::Answer> + Send>> {
        let digest = request.digest;
        Box::pin(async move {
            watane_host::Answer::Approve {
                digest,
                withhold: vec![],
            }
        })
    }
    fn accounts(&self) -> Option<Arc<dyn watane_host::AccountSource>> {
        self.0.clone()
    }
}
struct Accounts(Result<PathBuf, watane_host::AccountError>);
impl watane_host::AccountSource for Accounts {
    fn openai_token(
        &self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<String, watane_host::AccountError>> + Send>,
    > {
        Box::pin(async { Err(watane_host::AccountError::NoAccount) })
    }
    fn judge(&self, _: &str) -> Result<watane_host::JudgeAccount, watane_host::AccountError> {
        Err(watane_host::AccountError::NoAccount)
    }
    fn claude_binary(&self) -> Result<PathBuf, watane_host::AccountError> {
        self.0.clone()
    }
}
async fn home_with(accounts: Option<Accounts>) -> (TempDir, Arc<Host>) {
    let dir = tempfile::tempdir().unwrap();
    let app = App(accounts.map(|a| Arc::new(a) as Arc<dyn watane_host::AccountSource>));
    let host = Host::open(
        dir.path(),
        Mode::Home {
            app: Some(Arc::new(app)),
        },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(vec![watane_host::Source::Folder(fixture("claude"))])
        .unwrap();
    host.install(plan, watane_host::Requester::App)
        .await
        .unwrap();
    (dir, host)
}
fn ended_of(host: &Arc<Host>) -> Vec<String> {
    serde_json::from_value(call_as(host, Caller::Page, "claude", "api.ended", Value::Null).unwrap())
        .unwrap()
}
async fn start_in(host: &Arc<Host>) -> String {
    let host = Arc::clone(host);
    tokio::task::spawn_blocking(move || {
        let s = call_as(
            &host,
            Caller::Page,
            "claude",
            "api.start",
            json!({"launch": LAUNCH}),
        )
        .unwrap();
        let s = s.as_str().unwrap().to_owned();
        wait("an end", Duration::from_secs(20), || {
            !ended_of(&host).is_empty()
        });
        s
    })
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
async fn ac10_a_home_without_accounts_ends_no_app_and_a_missing_pick_ends_no_binary() {
    let (_dir, host) = home_with(None).await;
    let s = start_in(&host).await;
    assert_eq!(ended_of(&host), [format!("{s} no-app")]);
    let (_dir, host) = home_with(Some(Accounts(Err(watane_host::AccountError::NoAccount)))).await;
    let s = start_in(&host).await;
    assert_eq!(ended_of(&host), [format!("{s} no-binary")]);
    let (_dir, host) = home_with(Some(Accounts(Err(watane_host::AccountError::Unavailable(
        "offline".into(),
    )))))
    .await;
    let s = start_in(&host).await;
    assert_eq!(
        ended_of(&host),
        [format!("{s} failed(account unavailable: offline)")]
    );
}

#[tokio::test]
async fn ac10_a_home_runs_the_program_that_the_account_source_names() {
    let rig = Rig::new(&[("exit", b"0")]);
    let (_dir, host) = home_with(Some(Accounts(Ok(rig.program())))).await;
    let s = start_in(&host).await;
    assert_eq!(ended_of(&host), [format!("{s} closed")]);
    assert_eq!(rig.entries("ARG")[0], "-p");
}

#[test]
// HOST-F-66 (part): checks a shell start refuses a launch without a sandbox, with `ask` or with `WebFetch` as `bad-launch`, then runs a valid one with the sandbox settings; not the grant or the workspace consent (siblings).
// HOST-F-74 (part): checks the sandbox of a shell start denies reads of `~/.gitconfig` and Claude's credential and session files and allows no extra reads; not the `--settings` deny rules, a bare allow rule or an `allow` answer (siblings).
fn ac10_the_shell_grant_checks_its_launch_then_runs_with_a_read_block_host_f_66_host_f_74() {
    let rig = Rig::new(&[("exit", b"0")]);
    let s = rig.call("api.start-shell", json!({"launch": LAUNCH}));
    assert!(
        s.as_str().unwrap().starts_with("bad-launch:sandbox:"),
        "{s}"
    );
    for rejected in [
        r#"{"version":1,"workspace":"scratch","sandbox":{"enabled":true},"ask":true}"#,
        r#"{"version":1,"workspace":"scratch","sandbox":{"enabled":true},"allow":["WebFetch"]}"#,
        r#"{"version":1,"workspace":"scratch","sandbox":{"enabled":true},"allow":["WebFetch(domain:elsewhere.test)"]}"#,
    ] {
        assert!(
            rig.call("api.start-shell", json!({"launch": rejected}))
                .as_str()
                .unwrap()
                .starts_with("bad-launch:")
        );
    }
    let launch = r#"{"version":1,"workspace":"scratch","sandbox":{"enabled":true,"network":{"allowedDomains":["Example.COM","docs.example.org","example.com"]}},"allow":["Bash(ls:*)","Bash(npm test)"]}"#;
    let s = rig
        .call("api.start-shell", json!({"launch": launch}))
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(rig.wait_ended(1), [format!("{s} closed")]);
    let settings: Value = serde_json::from_str(
        rig.entries("ARG")
            .iter()
            .find_map(|a| a.strip_prefix("--settings="))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(settings["sandbox"]["enabled"], true);
    assert_eq!(settings["sandbox"]["failIfUnavailable"], true);
    assert_eq!(settings["sandbox"]["allowUnsandboxedCommands"], false);
    assert_eq!(
        settings["permissions"]["blockReadsOutsideWorkingDirectories"],
        true
    );
    assert!(
        settings["sandbox"]["filesystem"]["denyRead"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p == "~/.gitconfig")
    );
    for path in [
        "~/.claude/.credentials.json",
        "~/.claude/shell-snapshots",
        "~/.claude/session-env",
        "~/.claude/plugins/data",
    ] {
        assert!(
            settings["sandbox"]["filesystem"]["denyRead"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p == path)
        );
    }
    assert!(settings["sandbox"]["filesystem"].get("allowRead").is_none());
    assert_eq!(
        settings["sandbox"]["network"]["allowedDomains"],
        json!(["example.com", "docs.example.org"])
    );
    assert_eq!(
        settings["permissions"]["allow"],
        json!([
            "WebFetch(domain:example.com)",
            "WebFetch(domain:docs.example.org)"
        ])
    );
    let fetch_denies: Vec<_> = settings["permissions"]["deny"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|rule| rule.starts_with("WebFetch(domain:"))
        .collect();
    assert_eq!(fetch_denies.len(), 93);
    assert!(fetch_denies.contains(&"WebFetch(domain:docs.python.org)"));
    assert!(!fetch_denies.contains(&"WebFetch(domain:example.com)"));
    assert!(
        !rig.entries("ARG")
            .iter()
            .any(|a| a.starts_with("--allowedTools=WebFetch"))
    );
    assert!(
        rig.entries("ARG")
            .iter()
            .any(|a| a == "--permission-prompts=none")
    );
    assert!(
        !rig.entries("ENV")
            .iter()
            .any(|v| v.starts_with("CLAUDE_CODE_OAUTH_TOKEN="))
    );
    assert!(
        !rig.entries("ENV")
            .iter()
            .any(|v| v.starts_with("CLAUDE_CODE_EVAL_CONFINED="))
    );
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn ac11_the_program_exiting_ends_the_stream_closed_and_deletes_the_run_folder() {
    let rig = Rig::new(&[
        ("exit", b"0"),
        ("lines", b"{\"type\":\"assistant\",\"n\":1}\n"),
    ]);
    let s = rig.start_ok(LAUNCH);
    assert_eq!(rig.wait_ended(1), [format!("{s} closed")]);
    // The last line came first.
    assert_eq!(
        rig.items(&s).last().unwrap(),
        r#"{"type":"assistant","n":1}"#
    );
    let runs = rig.host().home().join("runs");
    assert!(
        std::fs::read_dir(&runs)
            .unwrap()
            .all(|e| e.unwrap().file_name() == "pids")
    );
    assert_eq!(std::fs::read_to_string(runs.join("pids")).unwrap(), "");
    let ws = workspace_of(&rig.items(&s)[0]);
    assert!(
        rig.host()
            .home()
            .join("scratch")
            .join(ws.strip_prefix("scratch:").unwrap())
            .is_dir()
    );
}

#[test]
fn ac11_a_non_zero_exit_ends_failed_naming_the_status() {
    let rig = Rig::new(&[("exit", b"3")]);
    let s = rig.start_ok(LAUNCH);
    assert_eq!(
        rig.wait_ended(1),
        [format!("{s} failed(claude exited with status 3)")]
    );
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn ac11_cancel_and_disable_kill_the_group_and_keep_the_scratch_folder() {
    let rig = Rig::new(&[("spawn", b"")]);
    let s = rig.start_ok(LAUNCH);
    let ws = workspace_of(&rig.wait_items(&s, 2)[0]);
    let scratch = rig
        .host()
        .home()
        .join("scratch")
        .join(ws.strip_prefix("scratch:").unwrap());
    let pid: i32 = rig.entries("PID")[0].parse().unwrap();
    let child: i32 = rig.entries("CHILD")[0].parse().unwrap();
    assert!(alive(pid) && alive(child));
    rig.call("api.cancel", json!({"s": s}));
    assert_eq!(rig.wait_ended(1), [format!("{s} cancelled")]);
    wait("the group to die", Duration::from_secs(10), || {
        !alive(pid) && !alive(child)
    });
    assert!(scratch.is_dir());
    wait("the run folder to go", Duration::from_secs(10), || {
        std::fs::read_dir(rig.host().home().join("runs"))
            .unwrap()
            .all(|e| e.unwrap().file_name() == "pids")
    });
    // Disabling the mod: the same, `gone`.
    std::fs::remove_file(rig.fake.path().join("claude.log")).unwrap();
    let s2 = rig.start_ok(&format!(r#"{{"version":1,"workspace":"{ws}"}}"#));
    rig.wait_items(&s2, 2);
    let pid2: i32 = rig.entries("PID")[0].parse().unwrap();
    rig.host().disable(&local("claude")).unwrap();
    wait("the group to die", Duration::from_secs(10), || !alive(pid2));
    assert!(scratch.is_dir());
}

/// The `runs/pids` line of a live group leader: `pgid boot-id start-time` (19.3, The run).
fn record(pid: i32) -> String {
    let underscored = |text: String| text.trim().replace(char::is_whitespace, "_");
    let tool = |program: &str, args: &[&str]| {
        let out = std::process::Command::new(program)
            .args(args)
            .output()
            .unwrap();
        underscored(String::from_utf8(out.stdout).unwrap())
    };
    if cfg!(target_os = "linux") {
        let boot = underscored(std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap());
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
        let rest = &stat[stat.rfind(')').unwrap() + 1..];
        format!("{pid} {boot} {}", rest.split_whitespace().nth(19).unwrap())
    } else {
        let boot = tool("sysctl", &["-n", "kern.boottime"]);
        let start = tool("ps", &["-o", "lstart=", "-p", &pid.to_string()]);
        format!("{pid} {boot} {start}")
    }
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn ac11_open_kills_the_recorded_leaders_and_empties_runs() {
    let mut rig = Rig::new(&[]);
    rig.close();
    let runs = rig.home.path().join("runs");
    std::fs::create_dir_all(runs.join("old")).unwrap();
    use std::os::unix::process::CommandExt;
    let child = std::process::Command::new("sleep")
        .arg("300")
        .process_group(0)
        .spawn()
        .unwrap();
    let pid = i32::try_from(child.id()).unwrap();
    std::fs::write(runs.join("pids"), format!("{}\n", record(pid))).unwrap();
    assert!(alive(pid));
    rig.open();
    if cfg!(target_os = "linux") {
        // Through its pidfd: the leader only, never the group's number (3.1 step 3).
        wait("the leader to die", Duration::from_secs(10), || !alive(pid));
    } else {
        // No pidfd on macOS: the group is left alone and logged (3.1 step 3).
        std::thread::sleep(Duration::from_millis(300));
        assert!(alive(pid));
        let _ = std::process::Command::new("kill")
            .args(["-9", &format!("-{pid}")])
            .status();
    }
    assert!(!runs.join("old").exists());
    assert!(
        !runs.join("pids").exists()
            || std::fs::read_to_string(runs.join("pids"))
                .unwrap()
                .is_empty()
    );
    let mut child = child;
    let _ = child.wait();
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn ac11_removing_the_owner_deletes_its_scratch_folders() {
    let rig = Rig::new(&[("exit", b"0")]);
    let s = rig.start_ok(LAUNCH);
    let ws = workspace_of(&rig.wait_items(&s, 1)[0]);
    let scratch = rig
        .host()
        .home()
        .join("scratch")
        .join(ws.strip_prefix("scratch:").unwrap());
    assert!(scratch.is_dir());
    rig.wait_ended(1);
    rig.host().remove(&local("claude"), true).unwrap();
    assert!(!scratch.exists());
}

#[test]
fn ac12_a_second_launch_on_a_held_scratch_id_runs_in_the_same_folder_also_after_a_restart() {
    let mut rig = Rig::new(&[("exit", b"0")]);
    let s = rig.start_ok(LAUNCH);
    let ws = workspace_of(&rig.wait_items(&s, 1)[0]);
    rig.wait_ended(1);
    let launch = format!(r#"{{"version":1,"workspace":"{ws}"}}"#);
    let s2 = rig.start_ok(&launch);
    assert_eq!(workspace_of(&rig.wait_items(&s2, 1)[0]), ws);
    let cwd = rig.entries("CWD");
    assert_eq!(cwd.len(), 2);
    assert_eq!(cwd[0], cwd[1]);
    rig.close();
    // The row names the origin client.
    assert_eq!(
        scratch_owner(&rig, ws.strip_prefix("scratch:").unwrap()).as_deref(),
        Some("local/claude")
    );
    std::fs::remove_file(rig.fake.path().join("claude.log")).unwrap();
    rig.open();
    let s3 = rig.start_ok(&launch);
    assert_eq!(workspace_of(&rig.wait_items(&s3, 1)[0]), ws);
    assert_eq!(rig.entries("CWD"), [cwd[0].clone()]);
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn limits_a_fifth_process_of_one_origin_client_ends_failed() {
    // 4 processes per origin client (19.2, Limits): the fifth ends failed.
    let rig = Rig::new(&[]);
    let ids: Vec<String> = (0..5).map(|_| rig.start_ok(LAUNCH)).collect();
    let ended = rig.wait_ended(1);
    assert_eq!(
        ended,
        [format!("{} failed(too many claude processes)", ids[4])]
    );
}

/// Adversarial (S99): the owner is removed while its start waits on the version probe. The run
/// goes on after the stream ended `gone`: it makes a scratch folder and its row for the removed
/// identity, though 19.3 (Folders, Lifetime) says the remove of the owner deletes its rows and
/// folders; a later install of the same identity inherits them.
#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn adv_s99_a_start_in_its_version_probe_makes_a_scratch_folder_after_the_owners_remove() {
    let rig = Rig::new(&[]);
    rig.put(
        "claude",
        b"#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then sleep 2; echo '2.1.295 (Claude Code)'; exit 0; fi\nprintf 'ARG %s\\n' \"$1\" >> \"$(dirname \"$0\")/claude.log\"\ncat >/dev/null\n",
    );
    let s = rig.start_ok(LAUNCH);
    std::thread::sleep(Duration::from_millis(500));
    rig.host().remove(&local("claude"), true).unwrap();
    std::thread::sleep(Duration::from_secs(4));
    let scratch = rig.home.path().join("scratch");
    let left: Vec<_> = std::fs::read_dir(&scratch)
        .map(|d| d.filter_map(Result::ok).map(|e| e.file_name()).collect())
        .unwrap_or_default();
    assert!(
        left.is_empty(),
        "{s}: scratch folders after the remove: {left:?}"
    );
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn ac3_a_non_utf8_or_duplicate_key_init_line_ends_mismatch_init() {
    let dup = format!(
        r#"{{"type":"system","subtype":"init","tools":[],"tools":["Bash"],"mcp_servers":[],"agents":[],"permissionMode":"default","plugins":[]}}{}"#,
        "\n"
    );
    let mut non_utf8 = INIT
        .replace(r#""plugins""#, "\"plugins\u{1}\"")
        .into_bytes();
    non_utf8.extend_from_slice(b"\xff\n");
    // A plain line before the init, the init right after it: not wrapped, still not the init.
    let plain = format!("{}\n{INIT}\n", r#"{"type":"assistant","message":{}}"#).into_bytes();
    for init in [dup.into_bytes(), non_utf8, plain] {
        let rig = Rig::new(&[("init", &init), ("spawn", b"")]);
        let s = rig.start_ok(LAUNCH);
        assert_eq!(rig.wait_ended(1), [format!("{s} mismatch(init)")]);
        let pid: i32 = rig.entries("PID")[0].parse().unwrap();
        wait("the group to die", Duration::from_secs(10), || !alive(pid));
    }
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn ac1_a_plain_line_before_the_answer_to_initialize_pushes_nothing_and_ends_mismatch_init() {
    // A plain line, and a `system/init` that comes before the answer.
    for before in [r#"{"type":"assistant","message":{}}"#, INIT] {
        let rig = Rig::new(&[("before", format!("{before}\n").as_bytes()), ("spawn", b"")]);
        let s = rig.start_ok(LAUNCH);
        assert_eq!(rig.wait_ended(1), [format!("{s} mismatch(init)")]);
        assert!(rig.items(&s).is_empty(), "{:?}", rig.items(&s));
        let pid: i32 = rig.entries("PID")[0].parse().unwrap();
        wait("the group to die", Duration::from_secs(10), || !alive(pid));
        let child: i32 = rig.entries("CHILD")[0].parse().unwrap();
        wait("the child to die", Duration::from_secs(10), || {
            !alive(child)
        });
    }
}

#[test]
fn ac2_a_control_request_before_the_answer_is_denied_and_nothing_is_held() {
    // A control response of another id and an unknown control request are dropped, not pushed.
    let before = concat!(
        r#"{"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{}}}"#,
        "\n",
        r#"{"type":"control_response","response":{"subtype":"success","request_id":"other"}}"#,
        "\n",
        r#"{"type":"control_request","request_id":"r2","request":{"subtype":"unknown_one"}}"#,
        "\n",
    );
    let rig = Rig::new(&[("before", before.as_bytes())]);
    let s = rig.start_ok(LAUNCH);
    let items = rig.wait_items(&s, 2);
    assert!(items[0].contains("initialized"), "{items:?}");
    assert!(items[1].contains(r#""subtype":"init""#), "{items:?}");
    assert_eq!(items.len(), 2, "{items:?}");
    rig.wait_log("the deny", |l| {
        l.iter().any(|e| e.starts_with("IN ") && e.contains("r1"))
    });
}

// ---- S99 fix 3: a stream started in a chain is that chain's at once (TECHNICAL 19.2, Commit) ----

impl Rig {
    fn front(&self, function: &str, args: Value) -> Value {
        self.call_as(Caller::Page, "claude-front", function, args)
            .unwrap()
    }
    fn front_items(&self, s: &str) -> Vec<String> {
        serde_json::from_value(self.front("api.items", json!({"s": s}))).unwrap()
    }
    fn front_ended(&self) -> Vec<String> {
        serde_json::from_value(self.front("api.ended", Value::Null)).unwrap()
    }
    fn scratch_folders(&self) -> usize {
        std::fs::read_dir(self.home.path().join("scratch")).map_or(0, Iterator::count)
    }
}

#[test]
fn ac1_start_then_hand_off_in_one_call_makes_the_caller_the_consumer() {
    let rig = Rig::new(&[("lines", b"{\"type\":\"assistant\"}\n")]);
    let s = rig
        .front("api.run", json!({"launch": LAUNCH}))
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(s.len(), 32, "no stream id: {s}");
    wait("items of the front", Duration::from_secs(20), || {
        rig.front_items(&s).len() >= 3
    });
    let items = rig.front_items(&s);
    assert_eq!(items[0].matches("\"initialized\"").count(), 1);
    assert_eq!(items[2], r#"{"type":"assistant"}"#);
    // The provider is not the consumer: its own items stay empty.
    assert!(rig.items(&s).is_empty());
    assert_eq!(
        rig.front("api.say", json!({"s": s, "text": "hi"})),
        json!("ok")
    );
    wait("the say", Duration::from_secs(20), || {
        rig.entries("IN")
            .iter()
            .any(|l| l.contains(r#""content":"hi""#))
    });
    assert_eq!(
        rig.call("api.say", json!({"s": s, "text": "no"})),
        json!("not-yours")
    );
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn ac1_the_caller_of_the_chain_can_say_at_once_after_the_hand_off() {
    let rig = Rig::new(&[]);
    let answer = rig
        .front("api.run-say", json!({"launch": LAUNCH, "text": "hello"}))
        .as_str()
        .unwrap()
        .to_owned();
    let (s, said) = answer.split_once(' ').unwrap();
    assert_eq!(s.len(), 32, "{answer}");
    assert_eq!(said, "ok");
    rig.wait_log("the say", |l| {
        l.iter().any(|e| e.contains(r#""content":"hello""#))
    });
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn ac2_a_say_between_start_and_hand_off_reaches_stdin_once_after_initialize() {
    let rig = Rig::new(&[]);
    let answer = rig
        .front("api.run-say-first", json!({"launch": LAUNCH, "text": "hi"}))
        .as_str()
        .unwrap()
        .to_owned();
    // The stream, the first say, the hand-off, and the old consumer's late say.
    let parts: Vec<&str> = answer.split(' ').collect();
    assert_eq!(parts[0].len(), 32, "{answer}");
    assert_eq!(parts[1..], ["ok", "ok", "not-yours"], "{answer}");
    let log = rig.wait_log("the say", |l| {
        l.iter().any(|e| e.contains(r#""content":"hi""#))
    });
    let inputs = rig.entries("IN");
    assert!(
        inputs[0].contains(r#""subtype":"initialize""#),
        "{inputs:?}"
    );
    let says: Vec<_> = inputs
        .iter()
        .filter(|l| l.contains(r#""type":"user""#))
        .collect();
    assert_eq!(says.len(), 1, "{log:?}");
    assert!(says[0].contains(r#""content":"hi""#));
    // The consumer after the commit is the hand-off target: the provider is refused.
    assert_eq!(
        rig.call("api.say", json!({"s": parts[0], "text": "no"})),
        json!("not-yours")
    );
    assert_eq!(
        rig.front("api.say", json!({"s": parts[0], "text": "yes"})),
        json!("ok")
    );
}

#[test]
fn ac3_start_then_cancel_in_one_chain_starts_no_process_and_ends_cancelled() {
    let rig = Rig::new(&[]);
    let s = rig
        .front("api.run-cancel", json!({"launch": LAUNCH}))
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(s.len(), 32, "{s}");
    wait("cancelled", Duration::from_secs(20), || {
        rig.front_ended().contains(&format!("{s} cancelled"))
    });
    std::thread::sleep(Duration::from_millis(500));
    assert!(rig.log().is_empty(), "a process started: {:?}", rig.log());
    assert_eq!(rig.scratch_folders(), 0);
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn ac3_the_starting_mod_cancels_its_own_stream_in_the_chain() {
    let rig = Rig::new(&[]);
    let s = rig
        .call("api.start-cancel", json!({"launch": LAUNCH}))
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(s.len(), 32, "{s}");
    wait("cancelled", Duration::from_secs(20), || {
        rig.ended().contains(&format!("{s} cancelled"))
    });
    std::thread::sleep(Duration::from_millis(500));
    assert!(rig.log().is_empty(), "a process started: {:?}", rig.log());
    assert_eq!(rig.scratch_folders(), 0);
}

#[test]
// HOST-F-63 (part): checks a chain that starts `claude`, hands the stream off and then fails starts no process, makes no scratch folder and opens no stream; not timers, pushes, defer or the durable commit (siblings check the first three).
fn ac4_a_chain_that_starts_hands_off_and_fails_applies_nothing_host_f_63() {
    let rig = Rig::new(&[]);
    let result = rig.call_as(
        Caller::Page,
        "claude-front",
        "api.run-fail",
        json!({"launch": LAUNCH}),
    );
    assert!(result.is_err(), "{result:?}");
    std::thread::sleep(Duration::from_millis(500));
    assert!(rig.log().is_empty(), "a process started: {:?}", rig.log());
    assert_eq!(rig.scratch_folders(), 0);
    assert!(rig.front_ended().is_empty());
    assert!(rig.ended().is_empty());
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn ac5_disable_of_running_hand_off_rolls_back_and_starts_no_process() {
    // 19.6 (At apply): the hand-off target is checked again, as for any hand-off. A `remove`
    // would wait for the chain (it takes the mod's call lock); `disable` does not.
    let rig = Rig::new(&[]);
    let host = Arc::clone(rig.host());
    let chain = std::thread::spawn(move || {
        call_as(
            &host,
            // Not `page`: the origin client is then `claude-b`, which stays live, so only the
            // target's check can end the stream.
            Caller::Mod(local("claude-b")),
            "claude-front",
            "api.run-then-sleep",
            json!({"launch": LAUNCH, "ms": 1000}),
        )
    });
    std::thread::sleep(Duration::from_millis(400));
    rig.host().disable(&local("claude-front")).unwrap();
    chain.join().unwrap().unwrap_err();
    std::thread::sleep(Duration::from_millis(500));
    assert!(rig.log().is_empty(), "a process started: {:?}", rig.log());
    assert_eq!(rig.scratch_folders(), 0);
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn ac5_a_say_on_a_mod_stream_of_the_chain_is_not_yours() {
    // 19.3: the session functions act on a `claude-code` stream only, also inside the chain.
    let rig = Rig::new(&[]);
    assert_eq!(
        rig.front("api.open-say", json!({"text": "hi"})),
        json!("not-yours")
    );
}

#[test]
fn ac5_a_say_on_another_id_than_the_stream_of_the_chain_is_unknown_stream() {
    let rig = Rig::new(&[]);
    let zero = "0".repeat(32);
    let answer = rig.front(
        "api.run-say-to",
        json!({"launch": LAUNCH, "other": zero, "text": "hi"}),
    );
    assert!(
        answer.as_str().unwrap().ends_with(" unknown-stream"),
        "{answer}"
    );
}

/// Adversary S99 (third pass): a `say` made in the chain of its `claude-code.start` reaches
/// stdin before the process has answered `initialize` (s99-fix3 AC5: "the say of AC2 reaches
/// stdin only after the process has answered initialize"). This fake reads a second line before
/// it answers: it gets one only when the host wrote past the answer it has not seen yet.
#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn adv_s99_say_in_the_start_chain_reaches_stdin_before_the_answer_to_initialize() {
    let rig = Rig::new(&[]);
    rig.put(
        "claude",
        br#"#!/bin/sh
dir=$(dirname "$0")
log="$dir/claude.log"
if [ "$1" = "--version" ]; then echo "2.1.295 (Claude Code)"; exit 0; fi
printf 'PID %s\n' "$$" >> "$log"
IFS= read -r line
printf 'IN %s\n' "$line" >> "$log"
rid=$(printf '%s' "$line" | sed 's/.*"request_id":"\([^"]*\)".*/\1/')
IFS= read -r early
printf 'EARLY %s\n' "$early" >> "$log"
printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s","response":{"hook_on_failure_supported":true}}}\n' "$rid"
cat "$dir/init"
while IFS= read -r line; do printf 'IN %s\n' "$line" >> "$log"; done
"#,
    );
    let answer = rig.front("api.run-say", json!({"launch": LAUNCH, "text": "early"}));
    assert!(answer.as_str().unwrap().ends_with(" ok"), "{answer}");
    rig.wait_log("the process", |l| l.iter().any(|e| e.starts_with("IN ")));
    std::thread::sleep(Duration::from_secs(2));
    let early = rig.entries("EARLY");
    assert!(
        early.is_empty(),
        "written to stdin before the answer to initialize: {early:?}"
    );
}

/// A `say` queued behind `initialize` is not written when the process ends before it answers
/// (19.3, step 5: none if step 2 fails). A reader outside the group keeps stdin open after the
/// process exits (`OUT`) and logs each line, then `EOF` when the host closes stdin; the process
/// exits only once the `say` is queued (`go`).
#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn a_say_queued_behind_initialize_is_not_written_when_the_process_exits_unanswered() {
    let rig = Rig::new(&[]);
    rig.put(
        "claude",
        br#"#!/bin/sh
dir=$(dirname "$0")
log="$dir/claude.log"
if [ "$1" = "--version" ]; then echo "2.1.295 (Claude Code)"; exit 0; fi
IFS= read -r line
printf 'IN %s\n' "$line" >> "$log"
exec 3<&0
perl -e 'sub put { open my $f, ">>", $ARGV[0]; print $f @_; close $f }
setpgrp(0, 0); put("OUT \n"); while (<STDIN>) { put("IN $_") } put("EOF \n")' "$log" <&3 >/dev/null &
until grep -q '^OUT' "$log"; do sleep 0.05; done
until [ -e "$dir/go" ]; do sleep 0.05; done
exit 0
"#,
    );
    let answer = rig.front("api.run-say", json!({"launch": LAUNCH, "text": "early"}));
    assert!(answer.as_str().unwrap().ends_with(" ok"), "{answer}");
    rig.put("go", b"");
    rig.wait_log("stdin closed", |l| l.iter().any(|e| e.starts_with("EOF")));
    let written = rig.entries("IN");
    assert_eq!(written.len(), 1, "only initialize is written: {written:?}");
    assert!(written[0].contains("initialize"), "{written:?}");
}

// ---- S100: asks, checks, answer, interrupt (TECHNICAL 19.3, steps 4 and 5) ---------------

const ASKING: &str =
    r#"{"version":1,"workspace":"scratch","ask":true,"pre-tool-check":{"timeout-s":30}}"#;

fn can_use(rid: &str, tuid: &str, tool: &str, input: Value) -> String {
    json!({"type":"control_request","request_id":rid,"request":{
        "subtype":"can_use_tool","tool_name":tool,"input":input,"tool_use_id":tuid}})
    .to_string()
}
fn hook(rid: &str, tuid: &str, tool: &str, input: Value) -> String {
    json!({"type":"control_request","request_id":rid,"request":{
        "subtype":"hook_callback","callback_id":"cb","tool_use_id":tuid,
        "input":{"hook_event_name":"PreToolUse","tool_name":tool,"tool_input":input}}})
    .to_string()
}
fn lines_of(lines: &[String]) -> Vec<u8> {
    format!("{}\n", lines.join("\n")).into_bytes()
}
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// The deny at once of a request that the host does not open (19.3, step 4), as written.
const REFUSED: &str =
    "the host refused: the launch did not ask for this, or the request is malformed";
/// The whole `control_response` line to a request of `claude`.
fn envelope(rid: &str, body: Value) -> Value {
    json!({"type":"control_response","response":{
        "subtype":"success","request_id":rid,"response":body}})
}
fn deny_body(message: &str) -> Value {
    json!({"behavior":"deny","message":message})
}
fn check_deny_body(reason: &str) -> Value {
    json!({"hookSpecificOutput":{"hookEventName":"PreToolUse",
        "permissionDecision":"deny","permissionDecisionReason":reason}})
}
/// An item is exactly `head` and `"expires-at":<ms>}` (the key order is part of the item).
fn whole(item: &str, head: &str, ttl: u64, window: (u64, u64)) {
    let open = head.strip_suffix('}').unwrap();
    let tail = item
        .strip_prefix(open)
        .and_then(|t| t.strip_prefix(r#","expires-at":"#))
        .and_then(|t| t.strip_suffix('}'))
        .unwrap_or_else(|| panic!("{item} is not {head} and an expiry"));
    let at: u64 = tail.parse().unwrap_or_else(|_| panic!("{item}"));
    assert!(
        at >= window.0 + ttl && at <= window.1 + ttl,
        "{at} for {item}"
    );
}

impl Rig {
    pub(crate) fn decide(&self, s: &str, ask: &str, decision: &str) -> String {
        self.call(
            "api.decide",
            json!({"s": s, "ask": ask, "decision": decision}),
        )
        .as_str()
        .unwrap()
        .to_owned()
    }
    /// Waits until no process holds the read end of the pipe that was the fake's stdin (Linux:
    /// the fake logged its inode as `STDIN pipe:[n]`; elsewhere it logged none and this returns).
    fn wait_stdin_unread(&self) {
        let Some(pipe) = self.entries("STDIN").pop() else {
            return;
        };
        wait(
            "no reader on the fake's stdin pipe",
            Duration::from_secs(20),
            || !pipe_has_reader(&pipe),
        );
    }
    /// The lines the fake read from stdin, parsed.
    fn ins(&self) -> Vec<Value> {
        self.entries("IN")
            .iter()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }
    /// The `control_response` lines for one request id.
    fn responses_to(&self, rid: &str) -> Vec<Value> {
        self.ins()
            .into_iter()
            .filter(|v| v["type"] == "control_response" && v["response"]["request_id"] == rid)
            .collect()
    }
    fn wait_response(&self, rid: &str) -> Value {
        wait("a response", Duration::from_secs(20), || {
            !self.responses_to(rid).is_empty()
        });
        self.responses_to(rid).remove(0)
    }
    /// The scratch folder of the first `initialized` item.
    fn workspace_dir(&self, s: &str) -> PathBuf {
        let id = workspace_of(&self.wait_items(s, 1)[0]);
        self.home
            .path()
            .join("scratch")
            .join(id.strip_prefix("scratch:").unwrap())
    }
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn s100_ac2_a_can_use_tool_and_a_hook_callback_become_ask_and_check_items() {
    let mut stray = can_use("r3", "t3", "Write", json!({"type":"ask","file_path":"w"}));
    stray = stray.replace(
        r#""tool_use_id":"t3""#,
        r#""tool_use_id":"t3","permission_suggestions":[{"x":1}],"type":"ask""#,
    );
    let lines = lines_of(&[
        can_use("r1", "t1", "Bash", json!({"command":"ls"})),
        hook("r2", "t2", "Bash", json!({"command":"ls"})),
        stray,
        can_use("r4", "", "Read", json!({})),
        can_use("r5", "t5", "Read", json!([1])),
        r#"{"type":"control_request","request_id":"r6","request":{"subtype":"can_use_tool","tool_name":"Read","input":{}}}"#.into(),
        r#"{"type":"control_request","request_id":"r7","request":{"subtype":"can_use_tool","tool_name":5,"input":{},"tool_use_id":"t7"}}"#.into(),
        r#"{"type":"control_request","request_id":"r8","request":{"subtype":"can_use_tool","tool_name":"Read","input":{},"tool_use_id":5}}"#.into(),
        r#"{"type":"assistant","n":1}"#.into(),
    ]);
    let rig = Rig::new(&[("lines", &lines)]);
    let before = now_ms();
    let s = rig.start_ok(ASKING);
    let items = rig.wait_items(&s, 6);
    let after = now_ms();
    assert_eq!(items.len(), 6, "{items:?}");
    assert_eq!(items[5], r#"{"type":"assistant","n":1}"#);
    let ws = rig.workspace_dir(&s).canonicalize().unwrap();
    let w = (before, after);
    whole(
        &items[2],
        r#"{"type":"ask","id":"1","tool_use_id":"t1","tool":"Bash","input":{"command":"ls"}}"#,
        600_000,
        w,
    );
    whole(
        &items[3],
        r#"{"type":"check","id":"2","tool_use_id":"t2","tool":"Bash","input":{"command":"ls"}}"#,
        30_000,
        w,
    );
    // The stray `type` and the suggestions stay out of the top level; `input` keeps its own.
    // A `Write` ask also carries the path it reaches (the working folder's `w`).
    whole(
        &items[4],
        &format!(
            r#"{{"type":"ask","id":"3","tool_use_id":"t3","tool":"Write","input":{{"file_path":"w","type":"ask"}},"path":"{}/w"}}"#,
            ws.display()
        ),
        600_000,
        w,
    );
    for rid in ["r4", "r5", "r6", "r7", "r8"] {
        assert_eq!(
            rig.wait_response(rid),
            envelope(rid, deny_body(REFUSED)),
            "{rid}"
        );
        assert_eq!(rig.responses_to(rid).len(), 1, "{rid}");
    }
    for rid in ["r1", "r2", "r3"] {
        assert!(rig.responses_to(rid).is_empty(), "{rid}");
    }
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn s100_fix4_ac2_a_file_tool_ask_or_check_carries_the_path_it_reaches() {
    let rig = Rig::new(&[]);
    let s = rig.start_ok(ASKING);
    rig.wait_items(&s, 2);
    let work = rig.workspace_dir(&s).canonicalize().unwrap();
    std::fs::write(work.join("real.txt"), "r").unwrap();
    std::os::unix::fs::symlink(work.join("real.txt"), work.join("link.txt")).unwrap();
    let lines = lines_of(&[
        can_use("r1", "t1", "Read", json!({"file_path":"link.txt"})),
        hook("r2", "t2", "Read", json!({"file_path":"link.txt"})),
        can_use("r3", "t3", "Read", json!({"file_path":"/etc/passwd"})),
        can_use("r4", "t4", "Grep", json!({"pattern":"x"})),
        can_use("r5", "t5", "Bash", json!({"command":"ls"})),
        can_use("r6", "t6", "Glob", json!({"pattern":"/etc/*"})),
    ]);
    rig.put("after.2", &lines);
    let before = now_ms();
    assert_eq!(
        rig.call("api.say", json!({"s": s, "text": "go"})),
        json!("ok")
    );
    let items = rig.wait_items(&s, 8);
    let w = (before, now_ms());
    let ws = work.display();
    let expect = [
        format!(
            r#"{{"type":"ask","id":"1","tool_use_id":"t1","tool":"Read","input":{{"file_path":"link.txt"}},"path":"{ws}/real.txt"}}"#
        ),
        format!(
            r#"{{"type":"check","id":"2","tool_use_id":"t2","tool":"Read","input":{{"file_path":"link.txt"}},"path":"{ws}/real.txt"}}"#
        ),
        r#"{"type":"ask","id":"3","tool_use_id":"t3","tool":"Read","input":{"file_path":"/etc/passwd"}}"#.to_owned(),
        format!(
            r#"{{"type":"ask","id":"4","tool_use_id":"t4","tool":"Grep","input":{{"pattern":"x"}},"path":"{ws}"}}"#
        ),
        r#"{"type":"ask","id":"5","tool_use_id":"t5","tool":"Bash","input":{"command":"ls"}}"#.to_owned(),
        r#"{"type":"ask","id":"6","tool_use_id":"t6","tool":"Glob","input":{"pattern":"/etc/*"}}"#.to_owned(),
    ];
    for (item, head) in items[2..].iter().zip(&expect) {
        let ttl = if head.contains(r#""type":"check""#) {
            30_000
        } else {
            600_000
        };
        whole(item, head, ttl, w);
    }
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn s100_fix4_ac3_nothing_is_opened_before_system_init_passed() {
    let early = lines_of(&[
        can_use("r1", "t1", "Read", json!({"file_path":"a"})),
        hook("r2", "t2", "Bash", json!({"command":"ls"})),
        INIT.into(),
    ]);
    let lines = lines_of(&[
        can_use("r3", "t3", "Bash", json!({"command":"ls"})),
        hook("r4", "t4", "Bash", json!({"command":"ls"})),
    ]);
    let rig = Rig::new(&[("init", &early), ("lines", &lines)]);
    let s = rig.start_ok(ASKING);
    let items = rig.wait_items(&s, 4);
    assert_eq!(items.len(), 4, "{items:?}");
    assert!(items[0].contains("initialized"), "{items:?}");
    assert!(items[1].contains(r#""subtype":"init""#), "{items:?}");
    assert!(items[2].starts_with(r#"{"type":"ask","id":"1","tool_use_id":"t3""#));
    assert!(items[3].starts_with(r#"{"type":"check","id":"2","tool_use_id":"t4""#));
    assert_eq!(rig.wait_response("r1"), envelope("r1", deny_body(REFUSED)));
    assert_eq!(
        rig.wait_response("r2"),
        envelope("r2", check_deny_body(REFUSED))
    );
    assert!(rig.responses_to("r3").is_empty());
    assert!(rig.responses_to("r4").is_empty());
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn s100_fix4_ac4_an_answer_at_the_instant_of_expires_at_is_unknown_ask() {
    let lines = lines_of(&[
        can_use("r1", "t1", "Bash", json!({"command":"ls"})),
        hook("r2", "t2", "Bash", json!({"command":"ls"})),
    ]);
    let rig = Rig::new(&[("lines", &lines)]);
    let clock = TestClock::new();
    rig.host().set_test_clock(clock.clone());
    let s = rig.start_ok(ASKING);
    rig.wait_items(&s, 4);
    // At once after the clock moved: before or after the sweep, the ask and the check are closed.
    clock.advance(Duration::from_secs(600));
    assert_eq!(rig.decide(&s, "1", "allow"), "unknown-ask");
    assert_eq!(rig.decide(&s, "2", "none"), "unknown-ask");
    rig.wait_items(&s, 6);
    assert_eq!(
        rig.wait_response("r1"),
        envelope("r1", deny_body("the ask expired"))
    );
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(rig.responses_to("r1").len(), 1);
    assert!(rig.responses_to("r2").is_empty());
    assert_eq!(rig.ins().len(), 2, "initialize and the one deny");
}

/// Whether any process has the pipe `pipe` (`pipe:[inode]`) open for reading.
fn pipe_has_reader(pipe: &str) -> bool {
    let Ok(procs) = std::fs::read_dir("/proc") else {
        return false;
    };
    for process in procs.flatten() {
        let Ok(fds) = std::fs::read_dir(process.path().join("fd")) else {
            continue;
        };
        for fd in fds.flatten() {
            if std::fs::read_link(fd.path()).is_ok_and(|l| l.to_str() == Some(pipe)) {
                let info = process.path().join("fdinfo").join(fd.file_name());
                // `flags: <octal>`; the low two bits are the access mode, 0 = read only.
                let flags = std::fs::read_to_string(info).ok().and_then(|text| {
                    let (_, value) = text.lines().find_map(|l| l.split_once("flags:"))?;
                    u32::from_str_radix(value.trim(), 8).ok()
                });
                if flags.is_some_and(|f| f & 3 != 1) {
                    return true;
                }
            }
        }
    }
    false
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn s100_fix4_ac5_no_answered_is_pushed_when_the_answer_cannot_be_written() {
    let lines = lines_of(&[can_use("r1", "t1", "Bash", json!({"command":"ls"}))]);
    let rig = Rig::new(&[("lines", &lines), ("closein", b"")]);
    let s = rig.start_ok(ASKING);
    rig.wait_items(&s, 3);
    rig.wait_log("stdin closed", |l| l.iter().any(|e| e == "CLOSEDIN"));
    // A write fails only when no process holds the read end. A child that another test of this
    // binary forked while the pipe was new keeps a copy until its own exec, which under load can
    // come after the fake closed its copy: wait until the last one is gone.
    rig.wait_stdin_unread();
    // The fake has closed its stdin: the answer is accepted at the call, its write fails.
    assert_eq!(rig.decide(&s, "1", "allow"), "ok");
    // Let the fake exit so the failed write and its stream cleanup have completed.
    rig.put("go", b"");
    rig.wait_ended(1);
    let items = rig.items(&s);
    assert_eq!(items.len(), 3, "{items:?}");
    assert!(rig.responses_to("r1").is_empty());
}

#[test]
// HOST-F-67 (part): checks an `allow` answer to a check, and a changed input for a tool other than `AskUserQuestion` and `ExitPlanMode`, are `not-allowed-here` with nothing written, the allowed answers write one whole control response each and no `updatedPermissions`; not the refusal of a `say` that begins with `/` (a sibling checks it).
fn s100_ac3_answers_write_the_control_response_and_close_the_ask_host_f_67() {
    let lines = lines_of(&[
        can_use("r1", "t1", "Read", json!({"file_path":"a.txt"})),
        hook("r2", "t2", "Bash", json!({"command":"ls"})),
        can_use("r3", "t3", "Write", json!({"file_path":"w"})),
        can_use("r4", "t4", "AskUserQuestion", json!({"q":1})),
        can_use("r5", "t5", "Read", json!({"file_path":"b"})),
        hook("r6", "t6", "Bash", json!({"command":"rm"})),
        can_use("r7", "t7", "ExitPlanMode", json!({"plan":"p"})),
    ]);
    let rig = Rig::new(&[("lines", &lines)]);
    let s = rig.start_ok(ASKING);
    rig.wait_items(&s, 9);
    // Refused at the call: nothing is written, the ask stays open.
    assert_eq!(
        rig.call("api.answer", json!({"s": s, "ask": "1"})),
        json!("not-allowed-here")
    );
    assert_eq!(
        rig.decide(&s, "5", "allow:{\"file_path\":\"c\"}"),
        "not-allowed-here"
    );
    assert_eq!(rig.decide(&s, "2", "allow"), "not-allowed-here");
    assert_eq!(rig.decide(&s, "4", "allow:not json"), "not-allowed-here");
    assert_eq!(rig.decide(&s, "9", "allow"), "unknown-ask");
    // Answered.
    assert_eq!(rig.decide(&s, "1", "allow"), "ok");
    assert_eq!(rig.decide(&s, "3", "deny:no"), "ok");
    assert_eq!(
        rig.decide(&s, "4", "allow:{\"answers\":{\"a\":\"b\"}}"),
        "ok"
    );
    assert_eq!(rig.decide(&s, "2", "none"), "ok");
    assert_eq!(rig.decide(&s, "6", "deny:stop"), "ok");
    assert_eq!(rig.decide(&s, "7", "allow:{\"plan\":\"q\"}"), "ok");
    let items = rig.wait_items(&s, 15);
    assert_eq!(
        items[9..],
        [
            r#"{"type":"ask-resolved","id":"1","by":"answered","outcome":"allow"}"#,
            r#"{"type":"ask-resolved","id":"3","by":"answered","outcome":"deny"}"#,
            r#"{"type":"ask-resolved","id":"4","by":"answered","outcome":"allow"}"#,
            r#"{"type":"ask-resolved","id":"2","by":"answered","outcome":"none"}"#,
            r#"{"type":"ask-resolved","id":"6","by":"answered","outcome":"deny"}"#,
            r#"{"type":"ask-resolved","id":"7","by":"answered","outcome":"allow"}"#,
        ]
    );
    let body = |rid: &str| {
        let whole = rig.wait_response(rid);
        let inner = whole["response"]["response"].clone();
        assert_eq!(
            whole,
            envelope(rid, inner.clone()),
            "{rid}: a whole envelope"
        );
        inner
    };
    assert_eq!(
        body("r7"),
        json!({"behavior":"allow","updatedInput":{"plan":"q"}})
    );
    assert_eq!(
        body("r1"),
        json!({"behavior":"allow","updatedInput":{"file_path":"a.txt"}})
    );
    assert_eq!(body("r3"), json!({"behavior":"deny","message":"no"}));
    assert_eq!(
        body("r4"),
        json!({"behavior":"allow","updatedInput":{"answers":{"a":"b"}}})
    );
    assert_eq!(body("r2"), json!({}));
    assert_eq!(
        body("r6"),
        json!({"hookSpecificOutput":{"hookEventName":"PreToolUse",
            "permissionDecision":"deny","permissionDecisionReason":"stop"}})
    );
    assert!(rig.responses_to("r5").is_empty());
    // A second answer, and an answer to a closed id.
    assert_eq!(rig.decide(&s, "1", "deny:late"), "unknown-ask");
    assert_eq!(rig.decide(&s, "2", "none"), "unknown-ask");
    assert!(!rig.log().iter().any(|l| l.contains("updatedPermissions")));
    // An answer in a call that fails writes nothing and closes nothing.
    rig.call_as(
        Caller::Page,
        "claude",
        "api.decide-then-fail",
        json!({"s": s, "ask": "5", "decision": "deny:lost"}),
    )
    .unwrap_err();
    assert_eq!(rig.decide(&s, "5", "deny:kept"), "ok");
    let r5 = rig.wait_response("r5");
    assert_eq!(r5["response"]["response"]["message"], "kept");
    assert_eq!(rig.responses_to("r5").len(), 1);
    assert!(!rig.log().iter().any(|l| l.contains("lost")));
}

#[test]
// HOST-F-74 (part): checks an `allow` answer to a file tool whose path or pattern reaches the watane home, `~/.ssh`, `/etc`, `..`, or a symlink out of the workspace is `not-allowed-here`, the ask stays open and is denied at its `expires-at`, and a path inside the workspace is answered; not the refusal of a bare allow rule or the settings deny rules (siblings).
fn s100_ac4_an_allow_that_leaves_the_workspaces_is_refused_and_the_ask_stays_open_host_f_74() {
    let rig = Rig::new(&[]);
    let home = rig.home.path().display().to_string();
    let user_home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    let lines = lines_of(&[
        can_use(
            "r1",
            "t1",
            "Read",
            json!({"file_path": format!("{home}/app/accounts/openai.json")}),
        ),
        can_use(
            "r2",
            "t2",
            "Grep",
            json!({"pattern":"x","path": format!("{user_home}/.ssh")}),
        ),
        can_use("r3", "t3", "Glob", json!({"pattern":"/etc/*"})),
        can_use("r4", "t4", "Glob", json!({"pattern":"../x"})),
        can_use("r5", "t5", "Read", json!({"file_path":"link"})),
        can_use("r6", "t6", "Read", json!({"file_path":"dir/secret"})),
        can_use("r7", "t7", "Write", json!({"file_path":"dir/new.txt"})),
        can_use("r8", "t8", "Read", json!({"file_path":"a.txt"})),
        can_use("r9", "t9", "Grep", json!({"pattern":"x"})),
    ]);
    rig.put("lines", &lines);
    let clock = TestClock::new();
    rig.host().set_test_clock(clock.clone());
    let s = rig.start_ok(ASKING);
    rig.wait_items(&s, 11);
    let work = rig.workspace_dir(&s);
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret"), "s").unwrap();
    std::os::unix::fs::symlink(outside.path().join("secret"), work.join("link")).unwrap();
    std::os::unix::fs::symlink(outside.path(), work.join("dir")).unwrap();
    std::fs::write(work.join("a.txt"), "a").unwrap();
    for ask in 1..=7 {
        assert_eq!(
            rig.decide(&s, &ask.to_string(), "allow"),
            "not-allowed-here",
            "{ask}"
        );
    }
    assert_eq!(rig.decide(&s, "8", "allow"), "ok");
    assert_eq!(rig.decide(&s, "9", "allow"), "ok");
    rig.wait_response("r9");
    for rid in ["r1", "r2", "r3", "r4", "r5", "r6", "r7"] {
        assert!(rig.responses_to(rid).is_empty(), "{rid}");
    }
    // They stay open until their `expires-at`: each is denied once and closes `expired`.
    clock.advance(Duration::from_secs(601));
    let items = rig.wait_items(&s, 11 + 2 + 7);
    for ask in 1..=7 {
        assert_eq!(
            items[12 + ask],
            format!(r#"{{"type":"ask-resolved","id":"{ask}","by":"expired"}}"#)
        );
        let rid = format!("r{ask}");
        assert_eq!(
            rig.wait_response(&rid),
            envelope(&rid, deny_body("the ask expired"))
        );
    }
    std::thread::sleep(Duration::from_millis(200));
    for ask in 1..=7 {
        assert_eq!(rig.responses_to(&format!("r{ask}")).len(), 1, "{ask}");
    }
    assert!(
        !rig.log()
            .iter()
            .any(|l| l.contains(r#""subtype":"interrupt""#)),
        "ended by expiry, not interrupt"
    );
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn s100_ac5_an_ask_is_denied_and_a_check_is_dropped_at_its_expires_at() {
    let lines = lines_of(&[
        can_use("r1", "t1", "Read", json!({"file_path":"a.txt"})),
        hook("r2", "t2", "Bash", json!({"command":"ls"})),
    ]);
    let rig = Rig::new(&[("lines", &lines)]);
    let clock = TestClock::new();
    rig.host().set_test_clock(clock.clone());
    let s = rig.start_ok(ASKING);
    rig.wait_items(&s, 4);
    clock.advance(Duration::from_secs(29));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(rig.items(&s).len(), 4);
    clock.advance(Duration::from_secs(2));
    let items = rig.wait_items(&s, 5);
    assert_eq!(
        items[4],
        r#"{"type":"ask-resolved","id":"2","by":"expired"}"#
    );
    assert_eq!(rig.decide(&s, "2", "none"), "unknown-ask");
    clock.advance(Duration::from_secs(580));
    let items = rig.wait_items(&s, 6);
    assert_eq!(
        items[5],
        r#"{"type":"ask-resolved","id":"1","by":"expired"}"#
    );
    let r1 = rig.wait_response("r1");
    assert_eq!(r1["response"]["response"]["behavior"], "deny");
    assert!(rig.responses_to("r2").is_empty());
    assert_eq!(rig.decide(&s, "1", "deny:late"), "unknown-ask");
    assert_eq!(rig.responses_to("r1").len(), 1);
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn s100_fix4_ac5_a_written_answer_gets_its_answered_before_the_stream_ends() {
    let lines = lines_of(&[can_use("r1", "t1", "Bash", json!({"command":"ls"}))]);
    // The fake exits as soon as it has read the answer (its second stdin line).
    let rig = Rig::new(&[("lines", &lines), ("exitafter", b"2")]);
    let s = rig.start_ok(ASKING);
    rig.wait_items(&s, 3);
    assert_eq!(rig.decide(&s, "1", "allow"), "ok");
    let items = rig.wait_items(&s, 4);
    assert_eq!(
        items[3],
        r#"{"type":"ask-resolved","id":"1","by":"answered","outcome":"allow"}"#
    );
    assert!(rig.wait_ended(1)[0].ends_with(" closed"));
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn s100_ac6_a_cancel_request_closes_its_ask_and_is_never_pushed() {
    let lines = lines_of(&[
        can_use("r1", "t1", "Read", json!({"file_path":"a.txt"})),
        r#"{"type":"control_cancel_request","request_id":"r9"}"#.into(),
        r#"{"type":"control_cancel_request","request_id":"r1"}"#.into(),
        r#"{"type":"assistant","n":1}"#.into(),
    ]);
    let rig = Rig::new(&[("lines", &lines)]);
    let s = rig.start_ok(ASKING);
    let items = rig.wait_items(&s, 5);
    assert_eq!(items.len(), 5, "{items:?}");
    assert!(items[2].starts_with(r#"{"type":"ask","id":"1""#));
    assert_eq!(
        items[3],
        r#"{"type":"ask-resolved","id":"1","by":"cancelled"}"#
    );
    assert_eq!(items[4], r#"{"type":"assistant","n":1}"#);
    assert_eq!(rig.decide(&s, "1", "deny:x"), "unknown-ask");
    assert!(rig.responses_to("r1").is_empty());
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn s100_ac7_interrupt_denies_the_asks_closes_all_and_the_stream_goes_on() {
    let lines = lines_of(&[
        can_use("r1", "t1", "Read", json!({"file_path":"a.txt"})),
        hook("r2", "t2", "Bash", json!({"command":"ls"})),
    ]);
    let rig = Rig::new(&[("lines", &lines)]);
    let s = rig.start_ok(ASKING);
    rig.wait_items(&s, 4);
    assert_eq!(rig.call("api.interrupt", json!({"s": s})), json!("ok"));
    let items = rig.wait_items(&s, 6);
    assert_eq!(
        items[4..],
        [
            r#"{"type":"ask-resolved","id":"1","by":"cancelled"}"#,
            r#"{"type":"ask-resolved","id":"2","by":"cancelled"}"#,
        ]
    );
    rig.wait_log("the interrupt", |l| {
        l.iter().any(|e| e.contains(r#""subtype":"interrupt""#))
    });
    let ins = rig.ins();
    assert_eq!(ins.len(), 3, "{ins:?}");
    assert_eq!(ins[1]["response"]["request_id"], "r1");
    assert_eq!(
        ins[1]["response"]["response"],
        json!({"behavior":"deny","message":"interrupted"})
    );
    assert_eq!(ins[2]["request"], json!({"subtype":"interrupt"}));
    assert_eq!(
        rig.call("api.say", json!({"s": s, "text": "again"})),
        json!("ok")
    );
    rig.wait_log("the say", |l| l.iter().any(|e| e.contains("again")));
    assert!(rig.ended().is_empty());
    assert_eq!(rig.decide(&s, "2", "none"), "unknown-ask");
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn s100_ac8_a_claude_line_typed_as_a_host_item_is_wrapped_also_while_asks_are_open() {
    let lines = lines_of(&[
        can_use("r1", "t1", "Read", json!({"file_path":"a.txt"})),
        r#"{"type":"ask-resolved","id":"1","by":"answered","outcome":"allow"}"#.into(),
        r#"{"type":"ask","id":"7","tool_use_id":"x","tool":"Read","input":{},"expires-at":1}"#
            .into(),
        r#"{"type":"check","id":"1"}"#.into(),
    ]);
    let rig = Rig::new(&[("lines", &lines)]);
    let s = rig.start_ok(ASKING);
    let items = rig.wait_items(&s, 6);
    for item in &items[3..] {
        assert!(item.starts_with(r#"{"type":"wrapped","line":"#), "{item}");
    }
    assert_eq!(rig.decide(&s, "7", "deny:x"), "unknown-ask");
    assert_eq!(rig.decide(&s, "1", "deny:x"), "ok");
    let items = rig.wait_items(&s, 7);
    assert_eq!(
        items[6],
        r#"{"type":"ask-resolved","id":"1","by":"answered","outcome":"deny"}"#
    );
}

// ---- S100 fix 9: bounded end of a run, a request before the answer to initialize ------------

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn s100_fix9_ac3_a_process_that_closes_stdout_and_stays_alive_is_killed_within_the_bound() {
    let rig = Rig::new(&[("closeout", b"")]);
    let s = rig.start_ok(LAUNCH);
    rig.wait_items(&s, 2);
    let eof = std::time::Instant::now();
    rig.wait_ended(1);
    // The 2 s bound plus the kill, well before the fake exits by itself (6 s).
    assert!(
        eof.elapsed() < Duration::from_millis(3500),
        "{:?}",
        eof.elapsed()
    );
    let pid: i32 = rig.entries("PID")[0].parse().unwrap();
    wait("the group to die", Duration::from_secs(5), || !alive(pid));
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn s100_fix9_ac5_a_request_before_the_answer_gets_its_deny_written_first_once_initialize_passed() {
    let before = lines_of(&[
        can_use("r1", "t1", "Read", json!({"file_path":"a"})),
        hook("r2", "t2", "Bash", json!({"command":"ls"})),
    ]);
    let rig = Rig::new(&[("before", &before), ("holdbefore", b"")]);
    let s = rig.start_ok(ASKING);
    // A `say` queued by the mod before the requests come must not pass their denies.
    rig.call("api.say", json!({"s": s, "text": "hello"}));
    rig.put("go", b"");
    let items = rig.wait_items(&s, 2);
    assert!(items[0].contains("initialized"), "{items:?}");
    assert!(items[1].contains(r#""subtype":"init""#), "{items:?}");
    let ins = rig
        .wait_log("the denies and the say", |l| {
            l.iter().filter(|e| e.starts_with("IN ")).count() >= 4
        })
        .iter()
        .filter_map(|l| l.strip_prefix("IN "))
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ins[1], envelope("r1", deny_body(REFUSED)));
    assert_eq!(ins[2], envelope("r2", check_deny_body(REFUSED)));
    assert_eq!(ins[3]["message"]["content"], "hello", "{ins:?}");
    assert_eq!(
        rig.items(&s),
        items,
        "no item for a request before the answer"
    );
}

#[test]
#[ignore = "slow: S457 real Claude process and host lifecycle"]
fn s100_fix9_ac5_an_initialize_answer_that_fails_step_2_leaves_no_line_after_initialize() {
    let before = lines_of(&[can_use("r1", "t1", "Read", json!({"file_path":"a"}))]);
    // The answer lacks the hook support that the launch's check needs.
    let rig = Rig::new(&[("before", &before), ("reply", b"{}")]);
    let s = rig.start_ok(ASKING);
    let ended = rig.wait_ended(1);
    assert!(ended[0].contains("mismatch"), "{ended:?}");
    let _ = s;
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(rig.entries("IN").len(), 1, "{:?}", rig.log());
}
