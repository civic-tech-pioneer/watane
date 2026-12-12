#![allow(
    clippy::unwrap_used,
    clippy::disallowed_methods,
    reason = "tests may panic, catch panics, and share lock-only mutexes that guard no data"
)]

use std::fs;
use std::path::Path;
use watane_pkg::{Mod, ModError, Rule, Violation};
use wit_component::{ComponentEncoder, StringEncoding, dummy_module, embed_component_metadata};
use wit_parser::{ManglingAndAbi, Resolve};

const DEFINITIONS: &str = "package mods:hello@0.1.0;
interface api { count: func() -> u32; }
interface changes { changed: func(value: u32); }
interface old { f: func(); }
interface extra { f: func(); }
";
const HOST: &str = "package watane:host@0.1.0;
interface state { get: func(key: string) -> option<list<u8>>; }
interface caller { who: func() -> string; }
interface stream-sink { push: func(item: u32); }
interface stream-producer { signal: func(); }
interface timer-sink { fired: func(id: string); }";

fn put(dir: &Path, file: &str, bytes: impl AsRef<[u8]>) {
    let path = dir.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn folder(items: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "mod.toml",
        "name = 'Hello'\nsummary = 'Counts.'\n",
    );
    put(dir.path(), "logic/Cargo.toml", "");
    put(
        dir.path(),
        "wit/world.wit",
        format!("{DEFINITIONS} world hello {{ {items} }}"),
    );
    put(dir.path(), "wit/deps/watane-host/host.wit", HOST);
    dir
}

// Independent producer: WIT literals -> dummy core module -> component, never pkg.
fn component(items: &str, dependencies: &[&str]) -> Vec<u8> {
    let mut resolve = Resolve::default();
    resolve.push_str("host.wit", HOST).unwrap();
    for dep in dependencies {
        resolve.push_str("dep.wit", dep).unwrap();
    }
    let package = resolve
        .push_str(
            "world.wit",
            &format!("{DEFINITIONS} world hello {{ {items} }}"),
        )
        .unwrap();
    let world = resolve.select_world(&[package], None).unwrap();
    let mut module = dummy_module(&resolve, world, ManglingAndAbi::Standard32);
    embed_component_metadata(&mut module, &resolve, world, StringEncoding::UTF8).unwrap();
    ComponentEncoder::default()
        .module(&module)
        .unwrap()
        .validate(true)
        .encode()
        .unwrap()
}

fn violations(m: &Mod) -> Vec<Violation> {
    let Err(ModError::Invalid(v)) = m.check_component() else {
        panic!("expected component violations")
    };
    for violation in &v {
        assert_eq!(violation.rule, Rule::Component);
        assert_eq!(violation.file, "logic.wasm");
    }
    v
}

#[test]
fn s452_component_refuses_legacy_outlet_after_undeclared_wasi_makes_it_async() {
    let stdout = "package wasi:cli@0.3.0; interface stdout { f: func(); }";
    let declared = "import changes; export api;";
    let dir = folder(declared);
    put(
        dir.path(),
        "logic.wasm",
        component(
            &format!("import wasi:cli/stdout@0.3.0; {declared}"),
            &[stdout],
        ),
    );
    let m = Mod::read(dir.path()).unwrap();
    let v = violations(&m);
    assert!(
        v.iter().any(|v| v.message
            == "logic.wasm uses the async model with legacy outlet `mods:hello/changes@0.1.0`"),
        "{v:?}"
    );
}

#[test]
fn ac1_page_only_passes() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hello");
    Mod::read(&path).unwrap().check_component().unwrap();
}

#[test]
fn ac2_declared_host_and_own_imports_pass() {
    let items = "import watane:host/state@0.1.0; import changes; export api;";
    let dir = folder(items);
    put(dir.path(), "logic.wasm", component(items, &[]));
    Mod::read(dir.path()).unwrap().check_component().unwrap();
}

#[test]
fn s443_async_world_rejects_sync_component_export_abi() {
    let dir = folder("export api;");
    put(dir.path(), "logic.wasm", component("export api;", &[]));
    put(
        dir.path(),
        "wit/world.wit",
        "package mods:hello@0.1.0;
interface api { count: async func() -> u32; }
world hello { export api; }",
    );
    let m = Mod::read(dir.path()).unwrap();
    let v = violations(&m);
    assert!(
        v.iter().any(|v| v.message == "logic.wasm export `mods:hello/api@0.1.0.count` has a different async ABI from wit/world.wit"),
        "{v:?}"
    );
}

#[test]
fn s443_nested_call_rejects_sync_component_import_abi() {
    let dir = folder("export api;");
    let sync_provider = "package mods:provider@0.1.0;
interface api { send: func() -> u32; }
world provider { export api; }";
    put(
        dir.path(),
        "logic.wasm",
        component(
            "import mods:provider/api@0.1.0; export api;",
            &[sync_provider],
        ),
    );
    put(
        dir.path(),
        "wit/deps/provider/world.wit",
        "package mods:provider@0.1.0;
interface api { send: async func() -> u32; }
world provider { export api; }",
    );
    put(dir.path(), "deps.json", "{\"mods:provider\":null}");
    put(
        dir.path(),
        "wit/world.wit",
        "package mods:hello@0.1.0;
interface api { count: async func() -> u32; }
world hello { import mods:provider/api@0.1.0; export api; }",
    );
    let m = Mod::read(dir.path()).unwrap();
    let v = violations(&m);
    assert!(
        v.iter().any(|v| v.message == "logic.wasm import `mods:provider/api@0.1.0.send` has a different async ABI from wit/world.wit"),
        "{v:?}"
    );
}

#[test]
fn s443_real_async_provider_component_matches_wit() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/async-provider");
    Mod::read(&path).unwrap().check_component().unwrap();
}

#[test]
fn adv_s449_undeclared_wasi_0_3_makes_legacy_agent_world_async() {
    let host = "package watane:host@0.1.0;
interface state { get: func(key: string) -> option<list<u8>>; }
interface caller { who: func() -> string; }
interface stream-sink { push: func(item: u32); }
interface claude-session { say: func(id: string, text: string); }";
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "mod.toml",
        "name = 'Hello'\nsummary = 'Counts.'\n",
    );
    put(dir.path(), "logic/Cargo.toml", "");
    let items = "import watane:host/claude-session@0.1.0; export api;";
    put(
        dir.path(),
        "wit/world.wit",
        format!("{DEFINITIONS} world hello {{ {items} }}"),
    );
    put(dir.path(), "wit/deps/watane-host/host.wit", host);
    let m = Mod::read(dir.path()).unwrap();
    let stdout = "package wasi:cli@0.3.0; interface stdout { f: func(); }";
    let mut resolve = Resolve::default();
    resolve.push_str("host.wit", host).unwrap();
    resolve.push_str("dep.wit", stdout).unwrap();
    let package = resolve
        .push_str(
            "world.wit",
            &format!("{DEFINITIONS} world hello {{ import wasi:cli/stdout@0.3.0; {items} }}"),
        )
        .unwrap();
    let world = resolve.select_world(&[package], None).unwrap();
    let mut module = dummy_module(&resolve, world, ManglingAndAbi::Standard32);
    embed_component_metadata(&mut module, &resolve, world, StringEncoding::UTF8).unwrap();
    let bytes = ComponentEncoder::default()
        .module(&module)
        .unwrap()
        .validate(true)
        .encode()
        .unwrap();
    put(dir.path(), "logic.wasm", bytes);
    let v = violations(&m);
    assert!(
        v.iter()
            .any(|v| v.message.contains("watane:host/claude-session@0.1.0")),
        "{v:?}"
    );
}

#[test]
fn s449_component_refuses_legacy_sink_after_undeclared_wasi_makes_it_async() {
    let stdout = "package wasi:cli@0.3.0; interface stdout { f: func(); }";
    for sink in ["stream-sink", "stream-producer", "timer-sink"] {
        let declared = format!("export watane:host/{sink}@0.1.0;");
        let dir = folder(&declared);
        put(
            dir.path(),
            "logic.wasm",
            component(
                &format!("import wasi:cli/stdout@0.3.0; {declared}"),
                &[stdout],
            ),
        );
        let m = Mod::read(dir.path()).unwrap();
        let v = violations(&m);
        assert!(
            v.iter()
                .any(|v| v.message.contains(&format!("watane:host/{sink}@0.1.0"))),
            "{sink}: {v:?}"
        );
    }
}

#[test]
fn ac3_size_and_file_type_are_checked_before_decode() {
    let dir = folder("export api;");
    let path = dir.path().join("logic.wasm");
    fs::File::create(&path)
        .unwrap()
        .set_len(67_108_865)
        .unwrap();
    let m = Mod::read(dir.path()).unwrap();
    let v = violations(&m);
    assert_eq!(v.len(), 1);
    assert!(
        v[0].message.contains("67108864") || v[0].message.contains("64 MiB"),
        "{v:?}"
    );
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    let v = violations(&Mod::read(dir.path()).unwrap());
    assert_eq!(v.len(), 1);
    assert!(v[0].message.contains("regular file"), "{v:?}");
}

#[test]
fn ac3_core_module_and_random_bytes_are_not_components() {
    let dir = folder("export api;");
    for bytes in [b"\0asm\x01\0\0\0".as_slice(), b"random bytes"] {
        put(dir.path(), "logic.wasm", bytes);
        let v = violations(&Mod::read(dir.path()).unwrap());
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].message, "logic.wasm is not a WebAssembly component");
    }
}

#[test]
fn ac4_undeclared_interface_function_and_plain_imports_are_refused_pkg_f_9() {
    // PKG-F-9 (part): checks extra imports; the base WASI allowance is in ac4_base_wasi_packages_at_0_2_x_pass.
    // PKG-F-9 (part): does not check missing or extra exports.

    let dir = folder("export api;");
    let m = Mod::read(dir.path()).unwrap();
    for (items, deps, name) in [
        (
            "import mods:other/x@0.1.0; export api;",
            vec!["package mods:other@0.1.0; interface x { f: func(); }"],
            "mods:other/x@0.1.0",
        ),
        ("import surprise: func(); export api;", vec![], "surprise"),
        (
            "import alias: interface { f: func(); } export api;",
            vec![],
            "alias",
        ),
        (
            "import watane:host/caller@0.1.0; export api;",
            vec![],
            "watane:host/caller@0.1.0",
        ),
        (
            "import wasi:http/types@0.2.7; export api;",
            vec!["package wasi:http@0.2.7; interface types { f: func(); }"],
            "wasi:http/types@0.2.7",
        ),
    ] {
        put(dir.path(), "logic.wasm", component(items, &deps));
        let v = violations(&m);
        assert_eq!(v.len(), 1);
        assert_eq!(
            v[0].message,
            format!("logic.wasm imports `{name}`, which wit/world.wit does not declare")
        );
    }
}

#[test]
fn ac4_base_wasi_packages_at_0_2_x_pass() {
    let dir = folder("export api;");
    let m = Mod::read(dir.path()).unwrap();
    for package in ["random", "cli", "clocks", "filesystem", "io", "sockets"] {
        for (minor, patch) in [(2, 0), (2, 7)] {
            let interface = if package == "random" {
                "random"
            } else {
                "anything"
            };
            let dep = format!(
                "package wasi:{package}@0.{minor}.{patch}; interface {interface} {{ f: func(); }}"
            );
            let items = format!("import wasi:{package}/{interface}@0.{minor}.{patch}; export api;");
            put(dir.path(), "logic.wasm", component(&items, &[&dep]));
            assert!(m.check_component().is_ok(), "{package}@0.{minor}.{patch}");
        }
    }
}

#[test]
fn s443_exact_base_wasip3_imports_pass() {
    let dir = folder("export api;");
    let m = Mod::read(dir.path()).unwrap();
    for (package, interfaces) in [
        (
            "cli",
            &[
                "environment",
                "exit",
                "stderr",
                "stdin",
                "stdout",
                "terminal-input",
                "terminal-output",
                "terminal-stderr",
                "terminal-stdin",
                "terminal-stdout",
                "types",
            ][..],
        ),
        ("clocks", &["monotonic-clock", "system-clock", "types"][..]),
    ] {
        for interface in interfaces {
            let dep =
                format!("package wasi:{package}@0.3.0; interface {interface} {{ f: func(); }}");
            let items = format!("import wasi:{package}/{interface}@0.3.0; export api;");
            put(dir.path(), "logic.wasm", component(&items, &[&dep]));
            m.check_component().unwrap();
        }
    }
}

#[test]
fn ac4_other_wasi_versions_and_packages_are_refused() {
    let dir = folder("export api;");
    let m = Mod::read(dir.path()).unwrap();
    for name in [
        "wasi:random/random@1.0.0",
        "wasi:random/random@0.3.0",
        "wasi:cli/unlisted@0.3.0",
        "wasi:cli/stdin@0.3.7",
        "wasi:cli/run@1.2.0",
        "wasi:keyvalue/store@0.2.0",
    ] {
        let (package_interface, version) = name.split_once('@').unwrap();
        let (package, interface) = package_interface.split_once('/').unwrap();
        let dep = format!("package {package}@{version}; interface {interface} {{ f: func(); }}");
        put(
            dir.path(),
            "logic.wasm",
            component(&format!("import {name}; export api;"), &[&dep]),
        );
        let v = violations(&m);
        assert_eq!(v.len(), 1);
        assert_eq!(
            v[0].message,
            format!("logic.wasm imports `{name}`, which wit/world.wit does not declare")
        );
    }
}

#[test]
fn ac5_missing_and_extra_exports_each_have_one_violation_pkg_f_9() {
    // PKG-F-9 (part): checks exports, not the base WASI import allowance.
    // PKG-F-9 (part): does not check undeclared imports.

    let dir = folder("export api; export old;");
    put(
        dir.path(),
        "logic.wasm",
        component("export api; export extra;", &[]),
    );
    let v = violations(&Mod::read(dir.path()).unwrap());
    assert_eq!(v.len(), 2, "{v:?}");
    for name in ["mods:hello/old@0.1.0", "mods:hello/extra@0.1.0"] {
        assert_eq!(
            v.iter().filter(|v| v.message.contains(name)).count(),
            1,
            "{v:?}"
        );
    }
}

#[test]
fn ac6_truncated_components_never_panic() {
    let dir = folder("export api;");
    let m = Mod::read(dir.path()).unwrap();
    let bytes = component("export api;", &[]);
    // Force a truncated custom section after a complete component header.
    let malformed = [b"\0asm\x0d\0\x01\0".as_slice(), b"\0\x80"].concat();
    for truncated in [&bytes[..7], &bytes[..bytes.len() - 1], &malformed] {
        put(dir.path(), "logic.wasm", truncated);
        let result = std::panic::catch_unwind(|| violations(&m));
        let v = result.expect("malformed component must not panic");
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].message, "logic.wasm is not a WebAssembly component");
    }
}

#[test]
fn subscriptions_are_expected_exports() {
    let other = "package mods:other@0.1.0; interface events { tick: func(); } world other { import events; }";
    let items = "export api; export mods:other/events@0.1.0;";
    let dir = folder(items);
    put(dir.path(), "wit/deps/other/events.wit", other);
    put(dir.path(), "deps.json", r#"{"mods:other": null}"#);
    put(dir.path(), "logic.wasm", component(items, &[other]));
    let m = Mod::read(dir.path()).unwrap();
    m.check_component().unwrap();
    put(dir.path(), "logic.wasm", component("export api;", &[]));
    let v = violations(&m);
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].message.contains("mods:other/events@0.1.0"), "{v:?}");
}

#[test]
fn host_exports_are_expected_exports() {
    let items = "export watane:host/stream-sink@0.1.0;";
    let dir = folder(items);
    put(dir.path(), "logic.wasm", component(items, &[]));
    let m = Mod::read(dir.path()).unwrap();
    m.check_component().unwrap();
    put(dir.path(), "logic.wasm", component("export api;", &[]));
    let v = violations(&m);
    assert_eq!(v.len(), 2, "{v:?}");
    assert!(
        v.iter().any(|v| v.message
            == "logic.wasm does not export `watane:host/stream-sink@0.1.0`, which wit/world.wit declares"),
        "{v:?}"
    );
}

#[test]
fn s443_exports_from_two_instances_are_refused() {
    let dir = folder("export api; export extra;");
    let component = wat::parse_str(
        r#"(component
          (type $function (func (result u32)))
          (core module $module
            (func (export "f") (result i32) i32.const 1))
          (core instance $first (instantiate $module))
          (core instance $second (instantiate $module))
          (alias core export $first "f" (core func $first-f))
          (alias core export $second "f" (core func $second-f))
          (func $count (type $function) (canon lift (core func $first-f)))
          (func $other (type $function) (canon lift (core func $second-f)))
          (instance $api (export "count" (func $count)))
          (instance $extra (export "f" (func $other)))
          (export "mods:hello/api@0.1.0" (instance $api))
          (export "mods:hello/extra@0.1.0" (instance $extra))
        )"#,
    )
    .unwrap();
    put(dir.path(), "logic.wasm", component);
    let v = violations(&Mod::read(dir.path()).unwrap());
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(
        v[0].message,
        "logic.wasm exports come from more than one instance; build one component with wit-bindgen"
    );
}

#[test]
fn s443_nested_component_with_its_own_core_instance_is_refused() {
    let dir = folder("export api; export extra;");
    let component = wat::parse_str(
        r#"(component
          (type $function (func (result u32)))
          (core module $module
            (func (export "f") (result i32) i32.const 1))
          (core instance $first (instantiate $module))
          (alias core export $first "f" (core func $first-f))
          (func $count (type $function) (canon lift (core func $first-f)))
          (component $nested
            (type $function (func (result u32)))
            (import "origin" (func $origin (type $function)))
            (core module $second-module
              (func (export "f") (result i32) i32.const 2))
            (core instance $second (instantiate $second-module))
            (alias core export $second "f" (core func $second-f))
            (func $other (type $function) (canon lift (core func $second-f)))
            (instance $extra (export "f" (func $other)))
            (export "mods:hello/extra@0.1.0" (instance $extra)))
          (instance $nested-instance (instantiate $nested (with "origin" (func $count))))
          (alias export $nested-instance "mods:hello/extra@0.1.0" (instance $extra))
          (instance $api (export "count" (func $count)))
          (export "mods:hello/api@0.1.0" (instance $api))
          (export "mods:hello/extra@0.1.0" (instance $extra))
        )"#,
    )
    .unwrap();
    put(dir.path(), "logic.wasm", component);
    let v = violations(&Mod::read(dir.path()).unwrap());
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(
        v[0].message,
        "logic.wasm exports come from more than one instance; build one component with wit-bindgen"
    );
}

#[test]
fn unbuilt_logic_is_a_component_violation() {
    let dir = folder("export api;");
    let v = violations(&Mod::read(dir.path()).unwrap());
    assert_eq!(v.len(), 1, "{v:?}");
}

fn two_instance_violation(wat_text: &str) {
    let dir = folder("export api; export extra;");
    put(dir.path(), "logic.wasm", wat::parse_str(wat_text).unwrap());
    let v = violations(&Mod::read(dir.path()).unwrap());
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(
        v[0].message,
        "logic.wasm exports come from more than one instance; build one component with wit-bindgen"
    );
}
const EVIL: &str = r#"
  (type $function (func (result u32)))
  (core module $module (func (export "f") (result i32) i32.const 1))
  (core instance $first (instantiate $module))
  (alias core export $first "f" (core func $first-f))
  (func $count (type $function) (canon lift (core func $first-f)))
  (component $evil
    (core module $second-module (func (export "f") (result i32) i32.const 2))
    (core instance $second (instantiate $second-module))
    (alias core export $second "f" (core func $second-f))
    (func $other (result u32) (canon lift (core func $second-f)))
    (export "f" (func $other)))"#;
const TAIL: &str = r#"
  (alias export $w "mods:hello/extra@0.1.0" (instance $extra))
  (instance $api (export "count" (func $count)))
  (export "mods:hello/api@0.1.0" (instance $api))
  (export "mods:hello/extra@0.1.0" (instance $extra)))"#;

#[test]
fn s443_wrapper_instantiating_a_component_argument_is_refused() {
    two_instance_violation(&format!(
        r#"(component {EVIL}
  (component $wrapper
    (import "origin" (func $origin (result u32)))
    (import "c" (component $c (export "f" (func (result u32)))))
    (instance $i (instantiate $c))
    (alias export $i "f" (func $f))
    (instance $extra (export "f" (func $f)))
    (export "mods:hello/extra@0.1.0" (instance $extra)))
  (instance $w (instantiate $wrapper (with "origin" (func $count)) (with "c" (component $evil)))) {TAIL}"#
    ));
}

#[test]
fn s443_wrapper_aliasing_an_outer_component_is_refused() {
    two_instance_violation(&format!(
        r#"(component $root {EVIL}
  (component $wrapper
    (import "origin" (func $origin (result u32)))
    (alias outer $root $evil (component $c))
    (instance $i (instantiate $c))
    (alias export $i "f" (func $f))
    (instance $extra (export "f" (func $f)))
    (export "mods:hello/extra@0.1.0" (instance $extra)))
  (instance $w (instantiate $wrapper (with "origin" (func $count)))) {TAIL}"#
    ));
}

#[test]
fn s443_wrapper_given_an_instance_of_a_nested_component_is_refused() {
    two_instance_violation(&format!(
        r#"(component {EVIL}
  (instance $evil-instance (instantiate $evil))
  (component $wrapper
    (import "origin" (func $origin (result u32)))
    (import "i" (instance $i (export "f" (func (result u32)))))
    (alias export $i "f" (func $f))
    (instance $extra (export "f" (func $f)))
    (export "mods:hello/extra@0.1.0" (instance $extra)))
  (instance $w (instantiate $wrapper (with "origin" (func $count)) (with "i" (instance $evil-instance)))) {TAIL}"#
    ));
}
