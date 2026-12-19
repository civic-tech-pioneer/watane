#![allow(clippy::unwrap_used, reason = "test fixtures may panic")]

use std::fs;
use watane_pkg::{Mod, ModError, Rule};

const HOST: &str = "package watane:host@0.2.0;
interface refusal { enum code { bad-request, no-mod, no-function, disabled, not-granted, conflict, cancelled, trap, internal, limit-memory, limit-handles, limit-inbound, limit-depth, limit-state-size, limit-state-quota, limit-call-buffer, limit-tool-calls } }
interface state { use refusal.{code}; type label = string; get: func(key: string) -> option<list<u8>>; commit: func() -> result<_, code>; }
interface caller { cancelled: func() -> bool; on-cancel: async func(); }
interface timer-sink { fired: async func(id: string); }
interface agent-tools { resource toolset; resource session-tools; }
interface claude-session { resource session; }
interface claude-types { type id = u32; }
interface claude-code { use claude-session.{session}; record identified-session { session: session, identity: string } start: async func() -> u32; }
interface claude-code-shell { start: async func() -> u32; }
interface identity-sign { own-public-key: func() -> string; }
interface agent-access { ask: async func() -> stream<list<u8>>; }
";

fn read(main: &str, host: bool, provider: Option<&str>) -> Result<Mod, ModError> {
    read_with_host(main, host.then_some(HOST), provider)
}

fn read_with_host(main: &str, host: Option<&str>, provider: Option<&str>) -> Result<Mod, ModError> {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("wit")).unwrap();
    fs::create_dir_all(dir.path().join("logic")).unwrap();
    fs::write(
        dir.path().join("mod.toml"),
        "name = 'Async'\nsummary = 'A mod.'\n",
    )
    .unwrap();
    fs::write(dir.path().join("logic/Cargo.toml"), "").unwrap();
    fs::write(dir.path().join("wit/world.wit"), main).unwrap();
    if let Some(host) = host {
        fs::create_dir_all(dir.path().join("wit/deps/watane-host")).unwrap();
        fs::write(dir.path().join("wit/deps/watane-host/host.wit"), host).unwrap();
    }
    if let Some(provider) = provider {
        fs::create_dir_all(dir.path().join("wit/deps/provider")).unwrap();
        fs::write(dir.path().join("wit/deps/provider/world.wit"), provider).unwrap();
        fs::write(dir.path().join("deps.json"), "{\"mods:provider\":null}").unwrap();
    }
    Mod::read(dir.path())
}

fn refused(main: &str, host: bool, provider: Option<&str>, rule: Rule, message: &str) {
    let Err(ModError::Invalid(v)) = read(main, host, provider) else {
        panic!("expected refusal")
    };
    assert!(
        v.iter().any(|v| v.rule == rule && v.message == message),
        "{v:?}"
    );
}

#[test]
fn s574_legacy_host_import_and_export_name_the_move() {
    let host = "package watane:host@0.1.0; interface state { get: func(); }";
    for (direction, rule) in [("import", Rule::Import), ("export", Rule::Export)] {
        let world = format!(
            "package mods:asyncmod@0.1.0; world asyncmod {{ {direction} watane:host/state@0.1.0; }}"
        );
        let Err(ModError::Invalid(violations)) = read_with_host(&world, Some(host), None) else {
            panic!("legacy host interface must be refused")
        };
        assert!(
            violations.iter().any(|v| {
                v.rule == rule
                    && v.message
                        == "watane:host/state@0.1.0 is not accepted; move to watane:host@0.2.0"
            }),
            "{violations:?}"
        );
    }
}

#[test]
fn s574_unused_legacy_host_package_is_refused() {
    let main = "package mods:asyncmod@0.1.0; interface api { run: async func(); } world asyncmod { export api; }";
    let host = "package watane:host@0.1.0; interface state { get: func(); }";
    let Err(ModError::Invalid(v)) = read_with_host(main, Some(host), None) else {
        panic!("unused legacy host WIT must be refused")
    };
    assert!(
        v.iter().any(|v| v.rule == Rule::Wit
            && v.message == "watane:host@0.1.0 is not accepted; move to watane:host@0.2.0"),
        "{v:?}"
    );
}

#[test]
fn regress_s574_mixed_legacy_host_export_names_the_move() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("wit/deps/watane-host")).unwrap();
    fs::create_dir_all(dir.path().join("wit/deps/watane-host-old")).unwrap();
    fs::create_dir_all(dir.path().join("logic")).unwrap();
    fs::write(
        dir.path().join("mod.toml"),
        "name = 'Mixed'\nsummary = 'A mod.'\n",
    )
    .unwrap();
    fs::write(dir.path().join("logic/Cargo.toml"), "").unwrap();
    fs::write(dir.path().join("wit/deps/watane-host/host.wit"), HOST).unwrap();
    fs::write(
        dir.path().join("wit/deps/watane-host-old/host.wit"),
        "package watane:host@0.1.0; interface timer-sink { fired: func(id: string); }",
    )
    .unwrap();
    fs::write(
        dir.path().join("wit/world.wit"),
        "package mods:mixed@0.1.0; interface api { run: async func(); } world mixed { import watane:host/state@0.2.0; export api; export watane:host/timer-sink@0.1.0; }",
    ).unwrap();
    let Err(ModError::Invalid(v)) = Mod::read(dir.path()) else {
        panic!("mixed host versions must be refused")
    };
    assert!(
        v.iter().any(|v| v.rule == Rule::Export
            && v.message
                == "watane:host/timer-sink@0.1.0 is not accepted; move to watane:host@0.2.0"),
        "{v:?}"
    );
}

fn read_http(main: &str) -> Result<Mod, ModError> {
    read_http_with_provider(main, None)
}

fn read_http_with_provider(main: &str, provider: Option<&str>) -> Result<Mod, ModError> {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("wit/deps/wasi-http")).unwrap();
    fs::create_dir_all(dir.path().join("logic")).unwrap();
    fs::write(
        dir.path().join("mod.toml"),
        "name = 'HTTP relay'\nsummary = 'Moves requests.'\n[http]\nhosts = ['upstream.test']\n",
    )
    .unwrap();
    fs::write(dir.path().join("logic/Cargo.toml"), "").unwrap();
    fs::write(dir.path().join("wit/world.wit"), main).unwrap();
    fs::write(
        dir.path().join("wit/deps/wasi-http/http.wit"),
        "package wasi:http@0.3.0; interface types { resource request; resource response; resource fields; }",
    )
    .unwrap();
    if let Some(provider) = provider {
        fs::create_dir_all(dir.path().join("wit/deps/provider")).unwrap();
        fs::write(dir.path().join("wit/deps/provider/world.wit"), provider).unwrap();
        fs::write(dir.path().join("deps.json"), "{\"mods:provider\":null}").unwrap();
    }
    Mod::read(dir.path())
}

#[test]
fn s525_owned_http_resources_cross_links_but_borrowed_handles_do_not() {
    let world = |parameter: &str| {
        format!(
            "package mods:asyncmod@0.1.0;
interface api {{ use wasi:http/types@0.3.0.{{request, response}};
  forward: async func(req: {parameter}) -> result<response, string>; }}
world asyncmod {{ import wasi:http/types@0.3.0; export api; }}"
        )
    };
    read_http(&world("request")).unwrap();
    read_http(&world("option<request>")).unwrap();
    read_http(&world("list<request>")).unwrap();
    let alongside_stream = "package mods:asyncmod@0.1.0;
interface api { use wasi:http/types@0.3.0.{request, response};
  forward: async func(req: request, body: stream<u8>) -> result<response, string>; }
world asyncmod { import wasi:http/types@0.3.0; export api; }";
    let Err(ModError::Invalid(violations)) = read_http(alongside_stream) else {
        panic!("an HTTP request next to a stream must be refused")
    };
    assert!(violations.iter().any(|violation| {
        violation.rule == Rule::Export
            && violation.message == "api.forward: a resource link holds no future or stream"
    }));
    let Err(ModError::Invalid(violations)) = read_http(&world("borrow<request>")) else {
        panic!("a borrowed request must be refused")
    };
    assert!(violations.iter().any(|violation| {
        violation.rule == Rule::Export
            && violation.message == "api.forward: a borrowed HTTP resource cannot cross a link"
    }));
    let imported = "package mods:asyncmod@0.1.0;
interface api { run: async func(); }
world asyncmod { import wasi:http/types@0.3.0; import mods:provider/api@0.1.0; export api; }";
    let provider = "package mods:provider@0.1.0;
interface api { use wasi:http/types@0.3.0.{response};
  forward: async func(reply: borrow<response>); }
world provider { export api; }";
    let Err(ModError::Invalid(violations)) = read_http_with_provider(imported, Some(provider))
    else {
        panic!("an imported borrowed response must be refused")
    };
    assert!(
        violations.iter().any(|violation| {
            violation.rule == Rule::Import
                && violation.message == "api.forward: a borrowed HTTP resource cannot cross a link"
        }),
        "{violations:?}"
    );

    let other = "package mods:asyncmod@0.1.0;
interface api { use wasi:http/types@0.3.0.{fields};
  forward: async func(headers: fields); }
world asyncmod { import wasi:http/types@0.3.0; export api; }";
    let Err(ModError::Invalid(violations)) = read_http(other) else {
        panic!("a non-request HTTP resource must be refused")
    };
    assert!(violations.iter().any(|violation| {
        violation.rule == Rule::Export
            && violation.message
                == "api.forward: host resource may cross a link only as a provider result<session,E>"
    }));
}

#[test]
fn s466_async_outlet_and_subscription_payloads_refuse_pipes() {
    let main = "package mods:asyncmod@0.1.0;
interface events { use watane:host/refusal@0.2.0.{code};
  tick: async func(x: future<list<u8>>) -> result<_, code>; }
interface api { run: async func(); }
world asyncmod { import watane:host/state@0.2.0; import events; export api; }";
    refused(
        main,
        true,
        None,
        Rule::Import,
        "events.tick: an event or a collect has no future, stream or resource",
    );
    let provider = "package mods:provider@0.1.0;
interface events { use watane:host/refusal@0.2.0.{code};
  tick: async func(x: stream<u8>) -> result<_, code>; }
world provider { import watane:host/state@0.2.0; import events; }";
    let main = "package mods:asyncmod@0.1.0;
interface api { run: async func(); }
world asyncmod { export api; export mods:provider/events@0.1.0; }";
    refused(
        main,
        true,
        Some(provider),
        Rule::Export,
        "events.tick: a subscription has no future, stream or resource",
    );
}

const WORKFLOW: &str = include_str!("../../wit/workflow.wit");

fn workflow_mod(import: bool, providers: usize, workflow: &str) -> Result<Mod, ModError> {
    workflow_mod_with_worlds(import, providers, workflow, false)
}

fn workflow_mod_with_worlds(
    import: bool,
    providers: usize,
    workflow: &str,
    two_worlds: bool,
) -> Result<Mod, ModError> {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("wit/deps/watane-workflow")).unwrap();
    fs::create_dir_all(dir.path().join("logic")).unwrap();
    fs::write(
        dir.path().join("mod.toml"),
        "name = 'Workflow'\nsummary = 'A mod.'\n",
    )
    .unwrap();
    fs::write(dir.path().join("logic/Cargo.toml"), "").unwrap();
    fs::write(
        dir.path().join("wit/deps/watane-workflow/workflow.wit"),
        workflow,
    )
    .unwrap();
    let main = if import {
        "package mods:asyncmod@0.1.0; interface local { run: async func(); } world asyncmod { import watane:workflow/workflow@0.1.0; export local; }"
    } else {
        "package mods:asyncmod@0.1.0; world asyncmod { export watane:workflow/workflow@0.1.0; }"
    };
    fs::write(dir.path().join("wit/world.wit"), main).unwrap();
    if providers > 0 {
        let mut deps = Vec::new();
        for n in 0..providers {
            let slug = format!("provider{n}");
            fs::create_dir_all(dir.path().join("wit/deps").join(&slug)).unwrap();
            fs::write(dir.path().join("wit/deps").join(&slug).join("world.wit"),
                format!("package mods:{slug}@0.1.0; world provider {{ export watane:workflow/workflow@0.1.0; }}{}",
                    if two_worlds { " world second {}" } else { "" })).unwrap();
            deps.push(format!("\"mods:{slug}\":null"));
        }
        fs::write(
            dir.path().join("deps.json"),
            format!("{{{}}}", deps.join(",")),
        )
        .unwrap();
    }
    Mod::read(dir.path())
}

#[test]
fn s450_workflow_export_is_admitted() {
    let m = workflow_mod(false, 0, WORKFLOW).unwrap();
    assert_eq!(
        m.world().exports[0].to_string(),
        "watane:workflow/workflow@0.1.0"
    );
}

#[test]
fn s450_workflow_provider_must_have_one_world() {
    let Err(ModError::Invalid(v)) = workflow_mod_with_worlds(true, 1, WORKFLOW, true) else {
        panic!("expected a provider refusal for two worlds")
    };
    assert!(
        v.iter().any(|v| v.rule == Rule::Provider
            && v.message == "mods:provider0 must have exactly one world"),
        "{v:?}"
    );
}

#[test]
fn s450_workflow_contract_rejects_changed_methods() {
    for changed in [
        WORKFLOW.replace("status: func", "status: async func"),
        WORKFLOW.replace("option<run-status>", "option<string>"),
        WORKFLOW.replace("cancel: async func", "cancel: func"),
        WORKFLOW.replace("result<_, failure>", "result<list<u8>, failure>"),
        WORKFLOW.replace(
            "  cancel: async func",
            "  extra: func();\n  cancel: async func",
        ),
    ] {
        let Err(ModError::Invalid(v)) = workflow_mod(false, 0, &changed) else {
            panic!("expected changed workflow contract to be refused")
        };
        assert!(
            v.iter().any(|v| v.rule == Rule::Export
                && v.message
                    == "watane:workflow/workflow@0.1.0 must match the shared workflow contract"),
            "{v:?}"
        );
    }
}

#[test]
fn s450_workflow_import_selects_one_provider_and_grant() {
    let m = workflow_mod(true, 1, WORKFLOW).unwrap();
    assert_eq!(
        m.world().calls[0].to_string(),
        "watane:workflow/workflow@0.1.0"
    );
    assert_eq!(
        m.grants()[0].to_string(),
        "call watane:workflow/workflow@0.1.0 from local/provider0"
    );
    for count in [0, 2] {
        let Err(ModError::Invalid(v)) = workflow_mod(true, count, WORKFLOW) else {
            panic!("expected a provider refusal with {count} providers")
        };
        assert!(v.iter().any(|v| v.rule == Rule::Provider &&
            v.message == "watane:workflow/workflow@0.1.0 needs exactly one provider in deps.json whose world exports it"), "{v:?}");
    }
}

#[test]
fn s450_workflow_future_shape_does_not_open_other_payloads() {
    let wrong = WORKFLOW.replace("future<result<list<u8>, failure>>", "future<string>");
    let Err(ModError::Invalid(v)) = workflow_mod(true, 1, &wrong) else {
        panic!("expected invalid future payload")
    };
    assert!(
        v.iter().any(|v| v.rule == Rule::Import
            && v.message
                == "workflow.start: a future carries list<u8> and a stream carries u8 or list<u8>"),
        "{v:?}"
    );
}

#[test]
fn s443_host_0_2_async_and_byte_stream_are_accepted() {
    let main = "package mods:asyncmod@0.1.0;
interface api { load: async func() -> future<list<u8>>; bytes: async func() -> stream<u8>; }
world asyncmod { import watane:host/state@0.2.0; import watane:host/caller@0.2.0;
export watane:host/timer-sink@0.2.0; export api; }";
    let m = read(main, true, None).unwrap();
    assert!(m.world().storage);
    assert_eq!(m.world().host_exports.len(), 1);
    assert!(m.grants().iter().any(|g| g.to_string() == "storage"));
}

#[test]
fn s460_reader_stream_import_is_additive_and_grant_free_pkg_f_31() {
    let host = "package watane:host@0.2.0;
interface refusal { enum code { cancelled } }
interface reader-stream {
  use refusal.{code};
  variant error { bad-key, unknown, not-page, too-large, timed-out, reader-gone, replaced, refused(code) }
  enum end { reader-gone, replaced }
  record attachment { reader: u64, body: stream<list<u8>> }
  open: func(key: string) -> result<_, error>;
  attach: func(key: string) -> result<attachment, error>;
  write: async func(key: string, reader: u64, bytes: list<u8>, timeout-ms: u32) -> result<_, error>;
  reader-ended: async func(key: string, reader: u64) -> result<end, error>;
  close: func(key: string) -> result<_, error>;
}";
    let main = "package mods:asyncmod@0.1.0;
interface api {
  use watane:host/reader-stream@0.2.0.{attachment, error};
  record owned-attachment { reader: u64, body: stream<list<u8>> }
  attach: async func() -> result<attachment, error>;
  attach-owned: async func() -> owned-attachment;
}
world asyncmod { import watane:host/reader-stream@0.2.0; export api; }";
    let mod_ = read_with_host(main, Some(host), None).unwrap();
    assert!(mod_.grants().is_empty());
    assert_eq!(mod_.world().exports.len(), 1);

    for (version, rule, file, message) in [
        (
            "0.1.0",
            Rule::Import,
            "wit/world.wit",
            "watane:host/reader-stream@0.1.0 is not accepted; move to watane:host@0.2.0",
        ),
        (
            "0.3.0",
            Rule::Wit,
            "wit/deps/watane-host/host.wit",
            "invalid, unversioned or repeated package watane:host@0.3.0",
        ),
    ] {
        let host = host.replace("@0.2.0", &format!("@{version}"));
        let main = main.replace("@0.2.0", &format!("@{version}"));
        let Err(ModError::Invalid(violations)) = read_with_host(&main, Some(&host), None) else {
            panic!("expected import refusal for {version}")
        };
        assert!(
            violations
                .iter()
                .any(|v| v.rule == rule && v.file == file && v.message == message),
            "{violations:?}"
        );
    }
}

#[test]
fn s574_legacy_agent_imports_are_refused_in_every_world() {
    for (name, body) in [
        ("streams", "open: func() -> u32;"),
        ("claude-session", "say: func(text: string);"),
        ("claude-types", "type id = u32;"),
        ("claude-code", "run: func();"),
        ("claude-code-shell", "run: func();"),
        ("agent-tools", "open: func() -> u32;"),
        ("timers", "after: func() -> u32;"),
        ("host-info", "generation: func() -> u64;"),
    ] {
        let host = format!("package watane:host@0.1.0; interface {name} {{ {body} }}");
        let legacy = format!(
            "package mods:asyncmod@0.1.0; interface api {{ run: func(); }} world asyncmod {{ import watane:host/{name}@0.1.0; export api; }}"
        );
        for world in [
            legacy.clone(),
            legacy.replace("run: func()", "run: async func()"),
        ] {
            let Err(ModError::Invalid(v)) = read_with_host(&world, Some(&host), None) else {
                panic!("expected a refusal for {name}")
            };
            assert!(
                v.iter().any(|v| v.rule == Rule::Import
                    && v.message
                        == format!(
                            "watane:host/{name}@0.1.0 is not accepted; move to watane:host@0.2.0"
                        )),
                "{name}: {v:?}"
            );
        }
    }
}

#[test]
fn s574_legacy_host_sink_exports_are_refused() {
    for sink in ["stream-sink", "stream-producer", "timer-sink"] {
        let host = format!("package watane:host@0.1.0; interface {sink} {{ f: func(); }}");
        let main = format!(
            "package mods:asyncmod@0.1.0; interface api {{ run: async func(); }} world asyncmod {{ export watane:host/{sink}@0.1.0; export api; }}"
        );
        let Err(ModError::Invalid(v)) = read_with_host(&main, Some(&host), None) else {
            panic!("expected a refusal for {sink}")
        };
        assert!(
            v.iter().any(|v| v.rule == Rule::Export
                && v.message
                    == format!(
                        "watane:host/{sink}@0.1.0 is not accepted; move to watane:host@0.2.0"
                    )),
            "{sink}: {v:?}"
        );
    }
}

#[test]
fn s574_non_agent_legacy_host_imports_are_refused() {
    let host = "package watane:host@0.1.0;
interface state { get: func(key: string) -> option<list<u8>>; }
interface caller { identity: func() -> string; }";
    let main = "package mods:asyncmod@0.1.0;
interface api { run: async func(); }
world asyncmod { import watane:host/state@0.1.0; import watane:host/caller@0.1.0; export api; }";
    let Err(ModError::Invalid(v)) = read_with_host(main, Some(host), None) else {
        panic!("expected legacy host imports to be refused")
    };
    for name in ["state", "caller"] {
        assert!(
            v.iter().any(|v| v.message
                == format!("watane:host/{name}@0.1.0 is not accepted; move to watane:host@0.2.0")),
            "{v:?}"
        );
    }
}

#[test]
fn s443_type_only_host_refusal_is_allowed_but_callable_refusal_is_not() {
    let main = "package mods:asyncmod@0.1.0;
interface api { run: async func(); }
world asyncmod { import watane:host/state@0.2.0; export api; }";
    read(main, true, None).unwrap();

    let main = "package mods:asyncmod@0.1.0;
interface api { run: async func(); }
world asyncmod { import watane:host/refusal@0.2.0; export api; }";
    let host = "package watane:host@0.2.0;
interface refusal { ask: func(); }";
    let Err(ModError::Invalid(v)) = read_with_host(main, Some(host), None) else {
        panic!("expected callable refusal import to be refused")
    };
    assert!(
        v.iter().any(|v| v.rule == Rule::Import
            && v.message == "remove the unsupported interface watane:host/refusal@0.2.0"),
        "{v:?}"
    );
}

#[test]
fn s443_async_nested_import_activates_model_without_host_or_wasi() {
    let provider = "package mods:provider@0.1.0;
interface api { send: async func() -> u32; }
world provider { export api; }";
    let main = "package mods:asyncmod@0.1.0;
interface local { run: func() -> u32; }
world asyncmod { import mods:provider/api@0.1.0; export local; }";
    refused(
        main,
        false,
        Some(provider),
        Rule::Export,
        "mods:asyncmod/local@0.1.0.run: a nested-call caller in the async model must expose only async entry functions",
    );

    let provider = "package mods:provider@0.1.0;
interface api { send: async func() -> u32; old: func() -> u32; }
world provider { export api; }";
    let main = "package mods:asyncmod@0.1.0;
interface local { run: async func() -> u32; }
world asyncmod { import mods:provider/api@0.1.0; export local; }";
    refused(
        main,
        false,
        Some(provider),
        Rule::Import,
        "mods:provider/api@0.1.0.old: a nested call in the async model must import an async function targeting an async provider export",
    );
}

#[test]
fn s452_async_model_refuses_legacy_outlets_but_legacy_accepts_them() {
    let main = "package mods:asyncmod@0.1.0;
interface events { tick: func(); }
interface api { run: async func(); }
world asyncmod { import watane:host/caller@0.2.0; import events; export api; }";
    refused(
        main,
        true,
        None,
        Rule::Import,
        "mods:asyncmod/events@0.1.0.tick: an outlet in the async model returns result<_, code> or result<list<T>, code>",
    );

    let main = "package mods:asyncmod@0.1.0;
interface collects { take: func() -> list<u8>; }
interface api { run: async func(); }
world asyncmod { import collects; export api; }";
    refused(
        main,
        false,
        None,
        Rule::Import,
        "mods:asyncmod/collects@0.1.0.take: an outlet in the async model returns result<_, code> or result<list<T>, code>",
    );

    let main = "package mods:asyncmod@0.1.0;
interface events { tick: func(); }
interface api { run: func(); }
world asyncmod { import events; export api; }";
    read(main, false, None).unwrap();
}

#[test]
fn s452_async_outlet_result_forms_are_admitted() {
    let main = "package mods:asyncmod@0.1.0;
interface offers {
  use watane:host/refusal@0.2.0.{code};
  proposed: func(id: string) -> result<_, code>;
  collect: func() -> result<list<string>, code>;
}
interface api { run: async func(); }
world asyncmod { import watane:host/caller@0.2.0; import offers; export api; }";
    let m = read(main, true, None).unwrap();
    assert_eq!(
        m.world().events[0].to_string(),
        "mods:asyncmod/offers@0.1.0"
    );
    assert_eq!(m.world().collects, m.world().events);
    assert!(m.grants().is_empty());

    let events_only = main.replace("  collect: func() -> result<list<string>, code>;\n", "");
    let m = read(&events_only, true, None).unwrap();
    assert_eq!(m.world().events.len(), 1);
    assert!(m.world().collects.is_empty(), "{:?}", m.world().collects);

    let alias = main.replace(
        "proposed: func(id: string) -> result<_, code>;",
        "type r = result<_, code>; proposed: func(id: string) -> r;",
    );
    read(&alias, true, None).unwrap();

    let bad_ok = main.replace("result<list<string>, code>", "result<string, code>");
    refused(
        &bad_ok,
        true,
        None,
        Rule::Import,
        "mods:asyncmod/offers@0.1.0.collect: an outlet in the async model returns result<_, code> or result<list<T>, code>",
    );

    let bad = main.replace("result<list<string>, code>", "result<list<string>, string>");
    refused(
        &bad,
        true,
        None,
        Rule::Import,
        "mods:asyncmod/offers@0.1.0.collect: an outlet in the async model returns result<_, code> or result<list<T>, code>",
    );
    let local_code = main.replace(
        "use watane:host/refusal@0.2.0.{code};",
        "enum code { bad-request, no-mod, no-function, disabled, not-granted, conflict, cancelled, trap, internal, limit-memory, limit-handles, limit-inbound, limit-depth, limit-state-size, limit-state-quota, limit-call-buffer, limit-tool-calls }",
    );
    refused(
        &local_code,
        true,
        None,
        Rule::Import,
        "mods:asyncmod/offers@0.1.0.proposed: an outlet in the async model returns result<_, code> or result<list<T>, code>",
    );
    let changed_host = HOST.replace("limit-call-buffer", "limit-other");
    let Err(ModError::Invalid(violations)) = read_with_host(main, Some(&changed_host), None) else {
        panic!("a changed refusal code must be refused")
    };
    assert!(violations.iter().any(|v| v.rule == Rule::Import && v.message == "mods:asyncmod/offers@0.1.0.proposed: an outlet in the async model returns result<_, code> or result<list<T>, code>"), "{violations:?}");
}

#[test]
fn s443_nested_async_call_requires_async_provider_function() {
    let provider = "package mods:provider@0.1.0;
interface api { send: func() -> u32; }
world provider { export api; }";
    let main = "package mods:asyncmod@0.1.0;
interface local { run: async func() -> u32; }
world asyncmod { import watane:host/caller@0.2.0;
import mods:provider/api@0.1.0; export local; }";
    refused(
        main,
        true,
        Some(provider),
        Rule::Import,
        "mods:provider/api@0.1.0.send: a nested call in the async model must import an async function targeting an async provider export",
    );
}

#[test]
fn s443_nested_async_call_rejects_sync_caller_entry() {
    let provider = "package mods:provider@0.1.0;
interface api { send: async func() -> u32; }
world provider { export api; }";
    let main = "package mods:asyncmod@0.1.0;
interface local { run: func() -> u32; }
world asyncmod { import watane:host/caller@0.2.0;
import mods:provider/api@0.1.0; export local; }";
    refused(
        main,
        true,
        Some(provider),
        Rule::Export,
        "mods:asyncmod/local@0.1.0.run: a nested-call caller in the async model must expose only async entry functions",
    );
}

#[test]
fn s443_nested_async_call_accepts_all_async_entries_and_legacy_sync_calls() {
    let provider = "package mods:provider@0.1.0;
interface api { send: async func() -> u32; }
world provider { export api; }";
    let main = "package mods:asyncmod@0.1.0;
interface local { run: async func() -> u32; }
world asyncmod { import watane:host/caller@0.2.0;
import mods:provider/api@0.1.0; export local; }";
    read(main, true, Some(provider)).unwrap();

    let provider = "package mods:provider@0.1.0;
interface api { send: func() -> u32; }
world provider { export api; }";
    let main = "package mods:asyncmod@0.1.0;
interface local { run: func() -> u32; }
world asyncmod { import mods:provider/api@0.1.0; export local; }";
    read(main, false, Some(provider)).unwrap();
}

#[test]
fn s443_sync_outlets_and_subscriptions_refuse_async_types() {
    let main = "package mods:asyncmod@0.1.0;
interface events { tick: async func(); }
interface api { run: func(); }
world asyncmod { import events; export api; }";
    refused(
        main,
        false,
        None,
        Rule::Import,
        "mods:asyncmod/events@0.1.0.tick: an outlet in the async model returns result<_, code> or result<list<T>, code>",
    );

    let provider = "package mods:provider@0.1.0;
interface events { tick: func(x: future<list<u8>>); }
world provider { import events; }";
    let main = "package mods:asyncmod@0.1.0;
interface api { run: func(); }
world asyncmod { export api; export mods:provider/events@0.1.0; }";
    refused(
        main,
        false,
        Some(provider),
        Rule::Export,
        "events.tick: a subscription has no future, stream or resource",
    );
}

#[test]
fn s466_async_nested_caller_with_subscription_is_admitted() {
    let provider = "package mods:provider@0.1.0;
interface api { read: async func() -> u32; }
interface changes { use watane:host/refusal@0.2.0.{code};
  added: async func(value: u32) -> result<_, code>; }
world provider { import watane:host/state@0.2.0; export api; import changes; }";
    let main = "package mods:asyncmod@0.1.0;
interface api { read: async func() -> u32; }
world asyncmod { import watane:host/caller@0.2.0;
import mods:provider/api@0.1.0;
export mods:provider/changes@0.1.0; export api; }";
    let m = read(main, true, Some(provider)).unwrap();
    assert_eq!(
        m.world().subscriptions[0].to_string(),
        "mods:provider/changes@0.1.0"
    );

    let source = provider.replace("mods:provider", "mods:asyncmod");
    let source = source.replace("world provider", "world asyncmod");
    read(&source, true, None).unwrap();
    refused(
        &source.replace("read: async func", "read: func"),
        true,
        None,
        Rule::Export,
        "mods:asyncmod/api@0.1.0.read: a mod with an async outlet must expose only async entry functions",
    );

    refused(
        &main.replace("added: async func", "added: func"),
        true,
        Some(&provider.replace("added: async func", "added: func")),
        Rule::Export,
        "mods:provider/changes@0.1.0.added: a nested-call caller in the async model must expose only async entry functions",
    );
}

#[test]
fn s443_link_pipe_payloads_are_limited_to_bytes() {
    let provider = "package mods:provider@0.1.0;
interface api { send: async func() -> stream<list<u8>>; }
world provider { export api; }";
    let main = "package mods:asyncmod@0.1.0;
interface local { run: async func(); }
world asyncmod { import mods:provider/api@0.1.0; export local; }";
    read(main, false, Some(provider)).unwrap();

    let provider = "package mods:provider@0.1.0;
interface api { send: async func() -> stream<string>; }
world provider { export api; }";
    let main = "package mods:asyncmod@0.1.0;
interface local { run: async func(); }
world asyncmod { import mods:provider/api@0.1.0; export local; }";
    refused(
        main,
        false,
        Some(provider),
        Rule::Import,
        "api.send: a future carries list<u8> and a stream carries u8 or list<u8>",
    );
    let main = "package mods:asyncmod@0.1.0;
interface api { send: async func() -> stream<string>; }
world asyncmod { export api; }";
    refused(
        main,
        false,
        None,
        Rule::Export,
        "api.send: a future carries list<u8> and a stream carries u8 or list<u8>",
    );
}

#[test]
fn s443_host_owned_alias_is_not_a_pipe_payload() {
    let main = "package mods:asyncmod@0.1.0;
interface api { use watane:host/state@0.2.0.{label}; get: async func() -> future<label>; }
world asyncmod { export api; }";
    refused(
        main,
        true,
        None,
        Rule::Export,
        "api.get: a future carries list<u8> and a stream carries u8 or list<u8>",
    );
}

#[test]
fn s443_f1_8_forged_host_alias_cannot_be_a_pipe_payload() {
    let host = "package watane:host@0.2.0;
interface refusal { type blob = list<string>; variant code { denied } }";
    let main = "package mods:asyncmod@0.1.0;
interface api { use watane:host/refusal@0.2.0.{blob}; send: async func() -> stream<blob>; }
world asyncmod { export api; }";
    let Err(ModError::Invalid(v)) = read_with_host(main, Some(host), None) else {
        panic!("forged host pipe alias was admitted")
    };
    assert!(
        v.iter().any(|v| v.rule == Rule::Export
            && v.message
                == "api.send: a future carries list<u8> and a stream carries u8 or list<u8>"),
        "{v:?}"
    );
}

#[test]
fn s443_f1_8_nested_wrapped_stream_is_refused_at_admission() {
    let main = "package mods:asyncmod@0.1.0;
interface local { run: async func(); }
world asyncmod { import mods:provider/api@0.1.0; export local; }";
    for (definition, function, result) in [
        ("", "opt", "option<stream<list<u8>>>"),
        ("", "out", "result<stream<list<u8>>, string>"),
        (
            "record wrapped { item: stream<list<u8>> }",
            "recorded",
            "wrapped",
        ),
    ] {
        let provider = format!(
            "package mods:provider@0.1.0;
interface api {{ {definition} {function}: async func() -> {result}; }}
world provider {{ export api; }}"
        );
        refused(
            main,
            false,
            Some(&provider),
            Rule::Import,
            &format!("api.{function}: a nested-call result holds no wrapped future or stream"),
        );
    }
}

#[test]
fn s443_f1_8_nested_stream_parameter_is_refused_at_admission() {
    let provider = "package mods:provider@0.1.0;
interface api { take: async func(input: stream<list<u8>>) -> u32; }
world provider { export api; }";
    let main = "package mods:asyncmod@0.1.0;
interface local { run: async func(); }
world asyncmod { import mods:provider/api@0.1.0; export local; }";
    refused(
        main,
        false,
        Some(provider),
        Rule::Import,
        "api.take: a nested-call parameter holds no future or stream",
    );
}

#[test]
fn s443_f1_8_other_unsupported_pipe_payloads_are_refused() {
    for (definition, result) in [
        ("", "future<u8>"),
        ("record item { name: string }", "stream<item>"),
    ] {
        let main = format!(
            "package mods:asyncmod@0.1.0;
interface api {{ {definition} send: async func() -> {result}; }}
world asyncmod {{ export api; }}"
        );
        refused(
            &main,
            false,
            None,
            Rule::Export,
            "api.send: a future carries list<u8> and a stream carries u8 or list<u8>",
        );
    }
    let host = "package watane:host@0.2.0;
interface state { type blob = list<u8>; }";
    let main = "package mods:asyncmod@0.1.0;
interface api { use watane:host/state@0.2.0.{blob}; send: async func() -> stream<blob>; }
world asyncmod { export api; }";
    let Err(ModError::Invalid(v)) = read_with_host(main, Some(host), None) else {
        panic!("expected refusal")
    };
    assert!(
        v.iter().any(|v| v.rule == Rule::Export
            && v.message
                == "api.send: a future carries list<u8> and a stream carries u8 or list<u8>"),
        "{v:?}"
    );

    let provider = "package mods:provider@0.1.0;
interface events { resource private; tick: func(x: private); }
world provider { import events; }";
    let main = "package mods:asyncmod@0.1.0;
interface api { run: func(); }
world asyncmod { export api; export mods:provider/events@0.1.0; }";
    refused(
        main,
        false,
        Some(provider),
        Rule::Export,
        "events.tick: a subscription has no future, stream or resource",
    );
}

#[test]
fn s448_toolset_result_is_refused_but_linkable_session_is_admitted() {
    let main = "package mods:asyncmod@0.1.0;
interface api { use watane:host/agent-tools@0.2.0.{toolset}; give: func() -> option<toolset>; }
world asyncmod { export api; }";
    refused(
        main,
        true,
        None,
        Rule::Export,
        "api.give: a toolset never crosses a link",
    );

    let main = "package mods:asyncmod@0.1.0;
interface api { use watane:host/claude-session@0.2.0.{session}; give: func() -> result<session, string>; }
world asyncmod { export api; }";
    let provider = read(main, true, None).unwrap();
    assert_eq!(provider.world().exports.len(), 1);
}

#[test]
fn s596_identified_session_is_the_only_new_resource_handoff_shape() {
    let admitted = "package mods:provider@0.1.0;
interface api { use watane:host/claude-session@0.2.0.{session};
record identified-session { session: session, identity: string }
give: async func() -> result<identified-session, string>; }
world provider { export api; }";
    assert_eq!(read(admitted, true, None).unwrap().world().exports.len(), 1);
    for record in [
        "record identified-session { identity: string, session: session }",
        "record identified-session { session: session, identity: u32 }",
        "record identified-session { session: session, identity: string, other: string }",
    ] {
        let main = format!(
            "package mods:provider@0.1.0;\ninterface api {{ use watane:host/claude-session@0.2.0.{{session}};\n{record}\ngive: async func() -> result<identified-session, string>; }}\nworld provider {{ export api; }}"
        );
        refused(
            &main,
            true,
            None,
            Rule::Export,
            "api.give: host resource may cross a link only as a provider result<session,E>",
        );
    }
}

#[test]
fn s596_identified_session_aliases_consumer_and_depth() {
    let provider = "package mods:provider@0.1.0;
interface api { use watane:host/claude-code@0.2.0.{identified-session};
type answer = identified-session;
give: async func() -> result<answer, string>; }
world provider { export api; }";
    assert_eq!(read(provider, true, None).unwrap().world().exports.len(), 1);
    let consumer = "package mods:asyncmod@0.1.0;
interface local { run: async func(); }
world asyncmod { import mods:provider/api@0.1.0; export local; }";
    assert_eq!(
        read(consumer, true, Some(provider))
            .unwrap()
            .world()
            .calls
            .len(),
        1
    );

    let mut aliases = String::new();
    aliases.push_str("type a0 = identified-session;\n");
    for i in 1..=80 {
        aliases.push_str(&format!("type a{i} = a{};\n", i - 1));
    }
    let deep = format!(
        "package mods:provider@0.1.0;\ninterface api {{ use watane:host/claude-code@0.2.0.{{identified-session}};\n{aliases} give: async func() -> result<a80, string>; }}\nworld provider {{ export api; }}"
    );
    refused(
        &deep,
        true,
        None,
        Rule::Export,
        "api.give: type aliases exceed the 64-level signature scan limit",
    );
    refused(
        consumer,
        true,
        Some(&deep),
        Rule::Import,
        "api.give: type aliases exceed the 64-level signature scan limit",
    );
}

#[test]
fn s596_identified_session_wrappers_and_session_tools_refused() {
    for (definition, label) in [
        ("take: async func(value: identified-session);", "api.take"),
        (
            "wrong: async func() -> result<string, identified-session>;",
            "api.wrong",
        ),
        (
            "wrapped: async func() -> option<identified-session>;",
            "api.wrapped",
        ),
        ("bare: async func() -> identified-session;", "api.bare"),
    ] {
        let provider = format!(
            "package mods:provider@0.1.0;\ninterface api {{ use watane:host/claude-code@0.2.0.{{identified-session}}; {definition} }}\nworld provider {{ export api; }}"
        );
        refused(
            &provider,
            true,
            None,
            Rule::Export,
            &format!(
                "{label}: host resource may cross a link only as a provider result<session,E>"
            ),
        );
        let consumer = "package mods:asyncmod@0.1.0; interface local { run: async func(); } world asyncmod { import mods:provider/api@0.1.0; export local; }";
        refused(
            consumer,
            true,
            Some(&provider),
            Rule::Import,
            &format!(
                "{label}: host resource may cross a link only as a provider result<session,E>"
            ),
        );
    }
    let provider = "package mods:provider@0.1.0;
interface api { use watane:host/agent-tools@0.2.0.{session-tools}; give: async func() -> result<session-tools, string>; }
world provider { export api; }";
    refused(
        provider,
        true,
        None,
        Rule::Export,
        "api.give: host resource may cross a link only as a provider result<session,E>",
    );
    let consumer = "package mods:asyncmod@0.1.0; interface local { run: async func(); } world asyncmod { import mods:provider/api@0.1.0; export local; }";
    refused(
        consumer,
        true,
        Some(provider),
        Rule::Import,
        "api.give: host resource may cross a link only as a provider result<session,E>",
    );
}

#[test]
fn s448_agent_imports_derive_only_the_two_claude_grants() {
    let main = "package mods:asyncmod@0.1.0;
interface api { run: async func(); }
world asyncmod { import watane:host/claude-types@0.2.0;
import watane:host/claude-session@0.2.0;
import watane:host/agent-tools@0.2.0;
import watane:host/claude-code@0.2.0;
import watane:host/claude-code-shell@0.2.0;
export api; }";
    let mod_ = read(main, true, None).unwrap();
    assert_eq!(
        mod_.grants(),
        vec![
            watane_pkg::Grant::ClaudeCode,
            watane_pkg::Grant::ClaudeCodeShell,
        ]
    );

    for (interface, expected) in [
        ("claude-code", vec![watane_pkg::Grant::ClaudeCode]),
        (
            "claude-code-shell",
            vec![watane_pkg::Grant::ClaudeCodeShell],
        ),
        ("agent-tools", vec![]),
    ] {
        let single = format!(
            "package mods:asyncmod@0.1.0;\ninterface api {{ run: async func(); }}\nworld asyncmod {{ import watane:host/{interface}@0.2.0; export api; }}"
        );
        assert_eq!(read(&single, true, None).unwrap().grants(), expected);
    }
}

#[test]
fn s448_agent_access_is_only_for_mods_agent() {
    let other = "package mods:asyncmod@0.1.0;
interface api { run: async func(); }
world asyncmod { import watane:host/agent-access@0.2.0; export api; }";
    refused(
        other,
        true,
        None,
        Rule::Import,
        "remove the unsupported interface watane:host/agent-access@0.2.0",
    );

    let agent = "package mods:agent@0.1.0;
interface api { run: async func(); }
world agent { import watane:host/agent-access@0.2.0; export api; }";
    assert!(read(agent, true, None).unwrap().grants().is_empty());
}

#[test]
fn s448_session_alias_is_treated_as_a_host_resource() {
    let main = "package mods:asyncmod@0.1.0;
interface api { use watane:host/claude-session@0.2.0.{session};
give: async func() -> result<session, string>; }
world asyncmod { import watane:host/claude-session@0.2.0; export api; }";
    assert_eq!(read(main, true, None).unwrap().world().exports.len(), 1);

    let provider = "package mods:provider@0.1.0;
interface api { use watane:host/claude-session@0.2.0.{session};
give: async func() -> result<session, string>; }
world provider { export api; }";
    let consumer = "package mods:asyncmod@0.1.0;
interface local { run: async func(); }
world asyncmod { import mods:provider/api@0.1.0; export local; }";
    let mod_ = read(consumer, true, Some(provider)).unwrap();
    assert_eq!(mod_.world().calls.len(), 1);
}

#[test]
fn s448_r1_linked_session_shapes_refuse_before_runtime() {
    let provider = "package mods:provider@0.1.0;
interface api { use watane:host/claude-session@0.2.0.{session};
begin: async func() -> result<session, string>; }
world provider { export api; }";
    let cases = [
        ("opt: async func() -> option<session>;", "api.opt"),
        ("lst: async func() -> list<session>;", "api.lst"),
        (
            "record item { value: list<own<session>> } rec: async func() -> item;",
            "api.rec",
        ),
        ("take: async func(s: session) -> u32;", "api.take"),
        ("peek: async func(s: borrow<session>) -> u32;", "api.peek"),
        (
            "wrong: async func() -> result<string, session>;",
            "api.wrong",
        ),
    ];
    for (definition, label) in cases {
        let main = format!(
            "package mods:provider@0.1.0;\ninterface api {{ use watane:host/claude-session@0.2.0.{{session}}; {definition} }}\nworld provider {{ export api; }}"
        );
        refused(
            &main,
            true,
            None,
            Rule::Export,
            &format!(
                "{label}: host resource may cross a link only as a provider result<session,E>"
            ),
        );
    }
    // The same declared call shape is checked on the importing side.
    let consumer = "package mods:asyncmod@0.1.0;
interface local { run: async func(); }
world asyncmod { import mods:provider/api@0.1.0; export local; }";
    assert_eq!(
        read(consumer, true, Some(provider))
            .unwrap()
            .world()
            .calls
            .len(),
        1
    );
    for (definition, label) in [
        ("opt: async func() -> option<session>;", "api.opt"),
        ("take: async func(s: session) -> u32;", "api.take"),
    ] {
        let provider = format!(
            "package mods:provider@0.1.0;\ninterface api {{ use watane:host/claude-session@0.2.0.{{session}}; {definition} }}\nworld provider {{ export api; }}"
        );
        refused(
            consumer,
            true,
            Some(&provider),
            Rule::Import,
            &format!(
                "{label}: host resource may cross a link only as a provider result<session,E>"
            ),
        );
    }
}

#[test]
fn s448_r2_alias_scan_refuses_past_64_levels() {
    // The result, imported handle and defining resource count toward the
    // signature walk; a59 is the last admitted chain, a60 the first refused.
    for (last, accepted) in [(59, true), (60, false)] {
        let mut chain = String::new();
        chain.push_str("type a0 = session;\n");
        for i in 1..=last {
            chain.push_str(&format!("type a{i} = a{};\n", i - 1));
        }
        let wit = format!(
            "package mods:provider@0.1.0;\ninterface api {{ use watane:host/claude-session@0.2.0.{{session}};\n{chain} give: async func() -> result<a{last}, string>; }}\nworld provider {{ export api; }}"
        );
        if accepted {
            read(&wit, true, None).unwrap();
        } else {
            refused(
                &wit,
                true,
                None,
                Rule::Export,
                "api.give: type aliases exceed the 64-level signature scan limit",
            );
        }
    }
    let mut aliases = String::new();
    aliases.push_str("type a0 = session;\n");
    for i in 1..=66 {
        aliases.push_str(&format!("type a{i} = a{};\n", i - 1));
    }
    let main = format!(
        "package mods:provider@0.1.0;\ninterface api {{ use watane:host/claude-session@0.2.0.{{session}};\n{aliases} give: async func() -> result<a66, string>; }}\nworld provider {{ export api; }}"
    );
    refused(
        &main,
        true,
        None,
        Rule::Export,
        "api.give: type aliases exceed the 64-level signature scan limit",
    );

    let mut err_aliases = String::new();
    err_aliases.push_str("type e0 = string;\n");
    for i in 1..=66 {
        err_aliases.push_str(&format!("type e{i} = e{};\n", i - 1));
    }
    let err_arm = format!(
        "package mods:provider@0.1.0;\ninterface api {{ use watane:host/claude-session@0.2.0.{{session}};\n{err_aliases} give: async func() -> result<session, e66>; }}\nworld provider {{ export api; }}"
    );
    refused(
        &err_arm,
        true,
        None,
        Rule::Export,
        "api.give: type aliases exceed the 64-level signature scan limit",
    );
}

#[test]
fn s448_r2_link_result_alias_and_resource_origin() {
    let wrapped = "package mods:provider@0.1.0;
interface api { use watane:host/claude-session@0.2.0.{session};
give: async func() -> result<option<session>, string>; }
world provider { export api; }";
    refused(
        wrapped,
        true,
        None,
        Rule::Export,
        "api.give: host resource may cross a link only as a provider result<session,E>",
    );

    let other_host = format!("{HOST}\ninterface other-session {{ resource session; }}\n");
    let wrong_origin = "package mods:provider@0.1.0;
interface api { use watane:host/other-session@0.2.0.{session};
give: async func() -> result<session, string>; }
world provider { export api; }";
    let Err(ModError::Invalid(v)) = read_with_host(wrong_origin, Some(&other_host), None) else {
        panic!("expected refusal of a session owned by another host interface")
    };
    assert!(
        v.iter().any(|v| v.rule == Rule::Export
            && v.message
                == "api.give: host resource may cross a link only as a provider result<session,E>"),
        "{v:?}"
    );

    let twice_aliased = "package mods:provider@0.1.0;
interface api { use watane:host/claude-session@0.2.0.{session};
type first = result<session, string>; type second = first;
give: async func() -> second; }
world provider { export api; }";
    read(twice_aliased, true, None).unwrap();
}

#[test]
fn s448_r1_identity_sign_v2_derives_only_its_grant() {
    let main = "package mods:asyncmod@0.1.0;
interface api { run: async func(); }
world asyncmod { import watane:host/identity-sign@0.2.0; export api; }";
    assert_eq!(
        read(main, true, None).unwrap().grants(),
        vec![watane_pkg::Grant::IdentitySign]
    );
}

#[test]
fn s448_r1_reexported_session_alias_and_nested_toolset() {
    let allowed = "package mods:provider@0.1.0;
interface api { use watane:host/claude-code@0.2.0.{session};
type local-session = session;
begin: async func() -> result<local-session, string>; }
world provider { export api; }";
    assert_eq!(read(allowed, true, None).unwrap().world().exports.len(), 1);

    let denied = "package mods:provider@0.1.0;
interface api { use watane:host/agent-tools@0.2.0.{toolset};
record item { values: list<own<toolset>> }
give: async func() -> result<item, string>; }
world provider { export api; }";
    refused(
        denied,
        true,
        None,
        Rule::Export,
        "api.give: a toolset never crosses a link",
    );
}

#[test]
fn s524_guest_resource_crosses_link_and_lists_plain_methods() {
    let main = "package mods:asyncmod@0.1.0;
interface api {
  enum gone-error { gone, other }
  resource private {
    plain: func() -> u32;
    checked: func() -> result<u32, gone-error>;
  }
  give: func() -> option<list<private>>;
}
world asyncmod { export api; }";
    let m = read(main, false, None).unwrap();
    assert_eq!(
        m.object_methods_without_gone(),
        &["mods:asyncmod/api@0.1.0.private.plain".to_owned()]
    );
}

#[test]
fn s524_gone_with_payload_still_warns() {
    let main = "package mods:asyncmod@0.1.0;
interface api {
  variant failure { gone(string), other }
  resource private { checked: func() -> result<u32, failure>; }
  give: func() -> private;
}
world asyncmod { export api; }";
    let m = read(main, false, None).unwrap();
    assert_eq!(
        m.object_methods_without_gone(),
        &["mods:asyncmod/api@0.1.0.private.checked".to_owned()]
    );
}

#[test]
fn s524_object_shapes_and_sorted_gone_list() {
    let main = "package mods:asyncmod@0.1.0;
interface api {
  enum gone-error { gone, other }
  type alias-error = gone-error;
  resource private {
    z-last: func() -> u32;
    a-checked: func() -> result<u32, alias-error>;
    b-first: func() -> u32;
  }
  record bundle { item: private }
  variant choice { item(bundle), empty }
  pass: func(item: borrow<private>) -> option<list<choice>>;
}
world asyncmod { export api; }";
    let m = read(main, false, None).unwrap();
    assert_eq!(
        m.object_methods_without_gone(),
        &[
            "mods:asyncmod/api@0.1.0.private.b-first".to_owned(),
            "mods:asyncmod/api@0.1.0.private.z-last".to_owned(),
        ]
    );
}

#[test]
fn s524_object_signature_refuses_stream_even_when_top_level() {
    let main = "package mods:asyncmod@0.1.0;
interface api {
  resource private { get: func() -> u32; }
  pipe: func(item: private) -> stream<u8>;
}
world asyncmod { export api; }";
    refused(
        main,
        false,
        None,
        Rule::Export,
        "api.pipe: a resource link holds no future or stream",
    );
}
