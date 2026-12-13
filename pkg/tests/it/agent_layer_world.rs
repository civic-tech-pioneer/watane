#![allow(clippy::unwrap_used, reason = "tests may panic")]

use std::fs;
use std::path::Path;
use watane_pkg::*;

const HOST: &str = "package watane:host@0.1.0;
interface state { get: func(key: string) -> option<list<u8>>; }
interface streams { open: func() -> u32; }
interface claude-types { type id = u32; }
interface claude-session { say: func(text: string); }
interface agent-tools { open: func() -> u32; }
interface timers { now: func() -> u32; }
interface caller { identity: func() -> string; }
interface https-stream { start: func() -> u32; }
interface unknown { f: func(); }
interface host-info { generation: func() -> u64; }
interface host-infos { f: func(); }
interface agent-access { ask: func() -> u32; }
interface stream-sink { push: func(); }
interface stream-producer { signal: func(); }
interface timer-sink { fired: func(); }";

fn put(dir: &Path, file: &str, bytes: &str) {
    let path = dir.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}
fn build(items: &str, toml: &str, page: bool, own_export: bool) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "mod.toml",
        &format!("name = 'Hello'\nsummary = 'Agent.'\n{toml}"),
    );
    if page {
        put(dir.path(), "ui/index.html", "<p>hi</p>\n");
    }
    put(dir.path(), "logic/Cargo.toml", "");
    let own = if own_export { "export api; " } else { "" };
    put(
        dir.path(),
        "wit/world.wit",
        &format!(
            "package mods:hello@0.1.0;\ninterface api {{ count: func() -> u32; }}\nworld hello {{ {items} {own} }}"
        ),
    );
    put(dir.path(), "wit/deps/watane-host/host.wit", HOST);
    dir
}
fn rules(dir: &Path) -> Vec<Rule> {
    match Mod::read(dir) {
        Err(ModError::Invalid(v)) => v.into_iter().map(|v| v.rule).collect(),
        Ok(_) => vec![],
        Err(e) => panic!("{e}"),
    }
}
fn i(s: &str) -> InterfaceName {
    s.parse().unwrap()
}

fn build_http_v2(import: &str, version: &str, hosts: &str) -> tempfile::TempDir {
    let dir = build("", hosts, true, true);
    put(
        dir.path(),
        "wit/world.wit",
        &format!(
            "package mods:hello@0.1.0; interface api {{ count: func() -> u32; }} world hello {{ import {import}; export api; }}"
        ),
    );
    let package = if import.starts_with("wasi:http/") {
        "wasi:http"
    } else {
        "watane:host"
    };
    let interface = import.split('/').nth(1).unwrap().split('@').next().unwrap();
    put(
        dir.path(),
        if package == "wasi:http" {
            "wit/deps/http/http.wit"
        } else {
            "wit/deps/watane-host/host.wit"
        },
        &format!("package {package}@{version}; interface {interface} {{ send: func(); }}"),
    );
    dir
}

#[test]
fn ac1_http_v2_imports_derive_exact_host_grants() {
    for (import, version) in [
        ("watane:host/accounts@0.2.0", "0.2.0"),
        ("wasi:http/outgoing-handler@0.3.0", "0.3.0"),
        ("wasi:http/outgoing-handler@0.3.1", "0.3.1"),
        ("wasi:http/types@0.3.0", "0.3.0"),
    ] {
        let dir = build_http_v2(
            import,
            version,
            "[http]\nhosts = ['b.example', 'a.example']\n",
        );
        let m = Mod::read(dir.path()).unwrap_or_else(|e| panic!("{import}: {e}"));
        assert!(m.world().http, "{import}");
        assert_eq!(
            m.grants(),
            vec![
                Grant::Http {
                    host: "a.example".parse().unwrap()
                },
                Grant::Http {
                    host: "b.example".parse().unwrap()
                },
            ],
            "{import}"
        );
    }
}

#[test]
fn ac2_http_v2_imports_and_hosts_must_pair_and_old_http_is_refused() {
    for (import, version) in [
        ("watane:host/accounts@0.2.0", "0.2.0"),
        ("wasi:http/outgoing-handler@0.3.0", "0.3.0"),
    ] {
        assert_eq!(
            rules(build_http_v2(import, version, "").path()),
            vec![Rule::Http]
        );
    }
    let none = build(
        "import watane:host/state@0.1.0;",
        "[http]\nhosts = ['a.example']\n",
        true,
        true,
    );
    assert_eq!(rules(none.path()), vec![Rule::Http]);
    let old = build_http_v2(
        "wasi:http/outgoing-handler@0.2.7",
        "0.2.7",
        "[http]\nhosts = ['a.example']\n",
    );
    assert!(rules(old.path()).contains(&Rule::Import));
    let future = build_http_v2(
        "wasi:http/outgoing-handler@0.4.0",
        "0.4.0",
        "[http]\nhosts = ['a.example']\n",
    );
    assert!(rules(future.path()).contains(&Rule::Import));
}

#[test]
fn s481_any_host_is_separate_and_only_wasi_http_can_request_it() {
    let wasi = "wasi:http/outgoing-handler@0.3.0";
    let any = build_http_v2(wasi, "0.3.0", "[http]\nany_host = true\n");
    assert_eq!(
        Mod::read(any.path()).unwrap().grants(),
        vec![Grant::HttpAny]
    );
    let empty_named = build_http_v2(wasi, "0.3.0", "[http]\nhosts = []\nany_host = true\n");
    assert_eq!(
        Mod::read(empty_named.path()).unwrap().grants(),
        vec![Grant::HttpAny]
    );
    let optional = build_http_v2(
        wasi,
        "0.3.0",
        "optional_grants = ['http-any']\n[http]\nany_host = true\n",
    );
    assert_eq!(
        Mod::read(optional.path()).unwrap().optional_grants(),
        &["http-any"]
    );

    let both = build_http_v2(
        wasi,
        "0.3.0",
        "[http]\nhosts = ['b.example', 'a.example']\nany_host = true\n",
    );
    assert_eq!(
        Mod::read(both.path()).unwrap().grants(),
        vec![
            Grant::Http {
                host: "a.example".parse().unwrap()
            },
            Grant::Http {
                host: "b.example".parse().unwrap()
            },
            Grant::HttpAny,
        ]
    );
    let named_only = build_http_v2(
        wasi,
        "0.3.0",
        "[http]\nhosts = ['a.example']\nany_host = false\n",
    );
    assert_eq!(
        Mod::read(named_only.path()).unwrap().grants(),
        vec![Grant::Http {
            host: "a.example".parse().unwrap()
        }]
    );
    for form in [
        "[http]\nany_host = false\n",
        "[http]\nhosts = []\n",
        "[http]\nhosts = []\nany_host = false\n",
    ] {
        assert!(rules(build_http_v2(wasi, "0.3.0", form).path()).contains(&Rule::Http));
    }
    for import in [
        "watane:host/accounts@0.2.0",
        "watane:host/https-stream@0.1.0",
    ] {
        let version = if import.contains("accounts") {
            "0.2.0"
        } else {
            "0.1.0"
        };
        assert!(
            rules(build_http_v2(import, version, "[http]\nany_host = true\n").path())
                .contains(&Rule::Http)
        );
    }
    let no_import = build("", "[http]\nany_host = true\n", true, true);
    assert!(rules(no_import.path()).contains(&Rule::Http));
    let wildcard = build_http_v2(wasi, "0.3.0", "[http]\nhosts = ['*']\n");
    assert!(!rules(wildcard.path()).is_empty());
    for form in [
        "[http]\nany_host = 'yes'\n",
        "[http]\nany_host = true\nunknown = 1\n",
    ] {
        assert!(rules(build_http_v2(wasi, "0.3.0", form).path()).contains(&Rule::ModToml));
    }
}

#[test]
fn s449_wasi_http_patch_version_selects_async_model() {
    let dir = build_http_v2(
        "wasi:http/outgoing-handler@0.3.1",
        "0.3.1",
        "[http]\nhosts = ['a.example']\n",
    );
    put(
        dir.path(),
        "wit/world.wit",
        "package mods:hello@0.1.0; interface events { tick: func(); } interface api { count: func() -> u32; } world hello { import wasi:http/outgoing-handler@0.3.1; import events; export api; }",
    );
    let Err(ModError::Invalid(v)) = Mod::read(dir.path()) else {
        panic!("expected async-model refusal")
    };
    assert!(
        v.iter().any(|v| v.rule == Rule::Import
            && v.message
                .contains("an outlet in the async model returns result<_, code>")),
        "{v:?}"
    );
}

#[test]
fn s449_async_model_refuses_legacy_https_stream() {
    let dir = build(
        "import watane:host/https-stream@0.1.0;",
        "[http]\nhosts = ['a.example']\n",
        true,
        true,
    );
    put(
        dir.path(),
        "wit/world.wit",
        "package mods:hello@0.1.0; interface api { count: async func() -> u32; } world hello { import watane:host/https-stream@0.1.0; export api; }",
    );
    let Err(ModError::Invalid(v)) = Mod::read(dir.path()) else {
        panic!("expected a refusal for the legacy import")
    };
    assert!(v.iter().any(|v| v.rule == Rule::Import
        && v.message == "watane:host/https-stream@0.1.0: a 0.1.0 agent import cannot be used in the async model"), "{v:?}");
}

#[test]
fn ac2_full_agent_world_gives_storage_only() {
    let items = "import watane:host/state@0.1.0; import watane:host/streams@0.1.0;
        import watane:host/claude-types@0.1.0; import watane:host/claude-session@0.1.0;
        import watane:host/agent-tools@0.1.0; import watane:host/timers@0.1.0;
        import watane:host/caller@0.1.0; export watane:host/stream-sink@0.1.0;
        export watane:host/stream-producer@0.1.0; export watane:host/timer-sink@0.1.0;";
    let dir = build(items, "", true, true);
    let m = Mod::read(dir.path()).unwrap();
    assert_eq!(m.grants(), vec![Grant::Storage]);
    assert_eq!(
        m.world().host_exports,
        vec![
            i("watane:host/stream-producer@0.1.0"),
            i("watane:host/stream-sink@0.1.0"),
            i("watane:host/timer-sink@0.1.0"),
        ]
    );
    assert_eq!(m.world().exports, vec![i("mods:hello/api@0.1.0")]);
}

#[test]
fn ac2_https_stream_falls_under_http() {
    let items = "import watane:host/state@0.1.0; import watane:host/https-stream@0.1.0;";
    let dir = build(items, "[http]\nhosts = [\"api.openai.com\"]\n", true, true);
    let m = Mod::read(dir.path()).unwrap();
    assert_eq!(
        m.grants(),
        vec![
            Grant::Storage,
            Grant::Http {
                host: "api.openai.com".parse().unwrap()
            }
        ]
    );
    assert_eq!(rules(build(items, "", true, true).path()), vec![Rule::Http]);
    let no_import = build(
        "import watane:host/state@0.1.0;",
        "[http]\nhosts = [\"api.openai.com\"]\n",
        true,
        true,
    );
    assert_eq!(rules(no_import.path()), vec![Rule::Http]);
}

#[test]
fn ac2_wrong_direction_and_unknown_are_refused() {
    for item in [
        "export watane:host/state@0.1.0;",
        "export watane:host/timers@0.1.0;",
    ] {
        assert_eq!(
            rules(build(item, "", true, true).path()),
            vec![Rule::Export]
        );
    }
    let dir = build("import watane:host/unknown@0.1.0;", "", true, true);
    assert_eq!(rules(dir.path()), vec![Rule::Import]);
}

#[test]
fn ac2_host_exports_alone_are_a_logic_part() {
    let imports = "import watane:host/state@0.1.0; import watane:host/streams@0.1.0;";
    let items = format!(
        "{imports} export watane:host/stream-sink@0.1.0; export watane:host/timer-sink@0.1.0;"
    );
    let dir = build(&items, "", false, false);
    let m = Mod::read(dir.path()).unwrap();
    assert_eq!(
        m.world().host_exports,
        vec![
            i("watane:host/stream-sink@0.1.0"),
            i("watane:host/timer-sink@0.1.0")
        ]
    );
    assert!(m.world().exports.is_empty());
    assert!(m.page().is_none());
    fs::remove_dir_all(dir.path().join("logic")).unwrap();
    assert!(rules(dir.path()).iter().all(|r| *r == Rule::Parts));
    assert!(!rules(dir.path()).is_empty());
    let none = build(imports, "", false, false);
    assert!(rules(none.path()).iter().all(|r| *r == Rule::Parts));
    assert!(!rules(none.path()).is_empty());
}

#[test]
fn ac1_host_info_import_needs_no_grant() {
    let items = "import watane:host/state@0.1.0; import watane:host/host-info@0.1.0;";
    let dir = build(items, "", true, true);
    let m = Mod::read(dir.path()).unwrap();
    assert_eq!(m.grants(), vec![Grant::Storage]);
}

#[test]
fn ac2_other_host_info_names_are_refused() {
    let infos = build("import watane:host/host-infos@0.1.0;", "", true, true);
    assert_eq!(rules(infos.path()), vec![Rule::Import]);
    let next = build("import watane:host/host-info@0.2.0;", "", true, true);
    match Mod::read(next.path()) {
        Err(ModError::Invalid(v)) => assert!(v[0].message.contains("host-info@0.2.0"), "{v:?}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn ac1_s172_only_agent_may_import_agent_access() {
    let item = "import watane:host/agent-access@0.1.0;";
    let other = build(item, "", true, true);
    assert_eq!(rules(other.path()), vec![Rule::Import]);

    put(
        other.path(),
        "wit/world.wit",
        "package mods:agent@0.1.0; interface api { count: func() -> u32; } world agent { import watane:host/agent-access@0.1.0; export api; }",
    );
    let agent = Mod::read(other.path()).unwrap();
    assert!(agent.grants().is_empty());
}
