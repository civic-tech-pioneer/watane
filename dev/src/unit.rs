//! Unit tests of a mod: built for Wasm and run in Wasmtime, never natively, with
//! the libtest output read back into failures (TECHNICAL 7).

use crate::builder::{self, BuildCtx};
use crate::outcome::{Code, Problem};
use serde::Serialize;
use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;
use wasmtime::component::types::ComponentItem;
use wasmtime::component::{Component, Linker, ResourceTable, ResourceType};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder, Trap};
use wasmtime_wasi::p2::bindings::Command;
use wasmtime_wasi::p2::pipe::MemoryOutputPipe;
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};
use watane_pkg::Slug;

#[derive(Default, Serialize, Debug)]
pub struct UnitReport {
    pub passed: u32,
    pub failed: u32,
    pub ignored: u32,
    pub not_run: u32,
    pub failures: Vec<UnitFailure>,
}
#[derive(Serialize, Debug)]
pub struct UnitFailure {
    pub test: String,
    pub message: String,
    pub file: Option<String>,
    pub line: Option<u32>,
    #[serde(skip)]
    code: Code,
}
impl UnitReport {
    pub(crate) fn problems(&self) -> Vec<Problem> {
        self.failures
            .iter()
            .map(|f| {
                let message = if f.code == Code::TestUnitLimit {
                    f.message.clone()
                } else {
                    format!("{}: {}", f.test, f.message)
                };
                let fix = if f.test == "<unit runner>" {
                    "The unit runner could not link an import; check the imported interface, then run: watane-dev test --json".to_owned()
                } else {
                    format!(
                        "Fix the unit test {}, then run: watane-dev test --json",
                        f.test
                    )
                };
                let mut problem = Problem::new(f.code, message).fix(fix);
                problem.file = f.file.clone();
                problem.line = f.line;
                problem
            })
            .collect()
    }
}

fn location(text: &str, slug: &str) -> (Option<String>, Option<u32>) {
    let mut parts = text.trim_end_matches(':').rsplitn(3, ':');
    let _column = parts.next();
    let line = parts.next().and_then(|s| s.parse().ok());
    let Some(path) = parts.next().filter(|_| line.is_some()) else {
        return (None, None);
    };
    #[cfg(windows)]
    let path = &path.replace('\\', "/");
    let remapped = format!("/watane-dev/build/{slug}/");
    let path = path.strip_prefix(&remapped).unwrap_or(path);
    let path = if path.starts_with("src/") {
        format!("logic/{path}")
    } else {
        path.into()
    };
    (Some(path), line)
}

/// Read both completed libtest output and a binary aborted in its current test.
pub fn parse_libtest(stdout: &str, stderr: &str, slug: &str) -> UnitReport {
    let mut report = UnitReport::default();
    let mut total: u32 = 0;
    let mut current = None;
    for line in stdout.lines() {
        if let Some(count) = line
            .strip_prefix("running ")
            .and_then(|s| s.split_whitespace().next())
        {
            total = count.parse().unwrap_or(0);
        }
        let status = if let Some((name, status)) = line
            .strip_prefix("test ")
            .and_then(|s| s.split_once(" ... "))
        {
            current = Some(name);
            status.trim()
        } else if current.is_some() {
            line.trim()
        } else {
            continue;
        };
        match status {
            "ok" => {
                report.passed += 1;
                current = None;
            }
            s if s.starts_with("ignored") => {
                report.ignored += 1;
                current = None;
            }
            "FAILED" => {
                report.failed += 1;
                report.failures.push(UnitFailure {
                    test: current.take().expect("a status line names its test").into(),
                    message: "unit test failed".into(),
                    file: None,
                    line: None,
                    code: Code::TestUnit,
                });
            }
            _ => {}
        }
    }
    if let Some(name) = current {
        report.failed += 1;
        report.failures.push(UnitFailure {
            test: name.into(),
            message: "unit test aborted".into(),
            file: None,
            line: None,
            code: Code::TestUnit,
        });
    }
    let combined = format!("{stdout}\n{stderr}");
    let lines: Vec<_> = combined.lines().collect();
    for (index, line) in lines.iter().enumerate() {
        let Some((thread, at)) = line.split_once(" panicked at ") else {
            continue;
        };
        let name = thread.split('\'').nth(1);
        let failure = if report.failures.len() == 1 {
            report.failures.first_mut()
        } else {
            report
                .failures
                .iter_mut()
                .find(|f| Some(f.test.as_str()) == name)
        };
        if let Some(failure) = failure {
            (failure.file, failure.line) = location(at, slug);
            let end = lines[index + 1..]
                .iter()
                .position(|s| {
                    s.starts_with("note:")
                        || s.starts_with("stack backtrace:")
                        || s.starts_with("---- ")
                        || s.starts_with("failures:")
                        || s.starts_with("test result:")
                })
                .map_or(lines.len(), |n| index + 1 + n);
            failure.message = lines[index + 1..end].join("\n").trim().to_string();
            if failure.message.is_empty() {
                failure.message = (*line).into();
            }
        }
    }
    report.not_run = total.saturating_sub(report.passed + report.failed + report.ignored);
    report
}

struct State {
    wasi: WasiCtx,
    table: ResourceTable,
    limits: StoreLimits,
}
struct UnknownResource;
impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

fn run(
    engine: &Engine,
    component: &Component,
    slug: &Slug,
    seconds: u64,
) -> wasmtime::Result<UnitReport> {
    let stdout = MemoryOutputPipe::new(1 << 20);
    let stderr = MemoryOutputPipe::new(1 << 20);
    let mut wasi = WasiCtx::builder();
    wasi.args(&["test", "--test-threads=1", "--nocapture"])
        .stdout(stdout.clone())
        .stderr(stderr.clone())
        .allow_tcp(false)
        .allow_udp(false)
        .allow_ip_name_lookup(false);
    let mut store = Store::new(
        engine,
        State {
            wasi: wasi.build(),
            table: ResourceTable::new(),
            limits: StoreLimitsBuilder::new()
                .memory_size(512 << 20)
                .trap_on_grow_failure(true)
                .build(),
        },
    );
    store.limiter(|s| &mut s.limits);
    store.set_epoch_deadline(seconds.saturating_mul(10));
    store.epoch_deadline_trap();
    let mut linker = Linker::new(engine);
    wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;
    wasmtime_wasi::p3::add_to_linker(&mut linker)?;
    // Keep p2 and p3's typed resources. The unit runner supplies trapping stubs
    // for mod/provider imports and wasi:http 0.3, which neither linker provides.
    for (interface, item) in component.component_type().imports(engine) {
        let http_0_3 = interface.starts_with("wasi:http/")
            && interface
                .rsplit_once('@')
                .is_some_and(|(_, version)| version.starts_with("0.3."));
        if interface.starts_with("wasi:") && !http_0_3 {
            continue;
        }
        let ComponentItem::ComponentInstance(instance) = item.ty else {
            return Err(wasmtime::Error::msg(format!(
                "unsupported unit import {interface}"
            )));
        };
        let mut imported = linker.instance(interface)?;
        for (name, item) in instance.exports(engine) {
            let message = format!("unknown import: {interface}#{name}");
            match item.ty {
                ComponentItem::ComponentFunc(func) if func.async_() => {
                    imported.func_new_concurrent(name, move |_, _, _, _| {
                        let message = message.clone();
                        Box::pin(async move { Err(wasmtime::Error::msg(message)) })
                    })?;
                }
                ComponentItem::ComponentFunc(_) => {
                    imported.func_new(name, move |_, _, _, _| {
                        Err(wasmtime::Error::msg(message.clone()))
                    })?;
                }
                ComponentItem::Resource(_) => {
                    imported.resource(
                        name,
                        ResourceType::host::<UnknownResource>(),
                        move |_, _| Err(wasmtime::Error::msg(message.clone())),
                    )?;
                }
                _ => {}
            }
        }
    }
    let (stop, stopped) = mpsc::channel();
    let clock_engine = engine.clone();
    let clock = thread::spawn(move || {
        while stopped.recv_timeout(Duration::from_millis(100))
            == Err(mpsc::RecvTimeoutError::Timeout)
        {
            clock_engine.increment_epoch();
        }
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (result, link_failed) =
        match runtime.block_on(Command::instantiate_async(&mut store, component, &linker)) {
            Ok(command) => (
                runtime.block_on(command.wasi_cli_run().call_run(&mut store)),
                false,
            ),
            Err(error) => {
                let link_failed = error.downcast_ref::<Trap>().is_none();
                (Err(error), link_failed)
            }
        };
    let _ = stop.send(());
    let _ = clock.join();
    let out = String::from_utf8_lossy(&stdout.contents()).into_owned();
    let err = String::from_utf8_lossy(&stderr.contents()).into_owned();
    let mut report = parse_libtest(&out, &err, slug.as_str());
    let error = match result {
        Ok(Ok(())) => None,
        Ok(Err(())) => Some((
            Code::TestUnit,
            "unit binary exited unsuccessfully".to_string(),
        )),
        Err(error) => {
            let detail = format!("{error:#}");
            let test = report.failures.last().map_or("<unit binary>", |f| &f.test);
            if error.downcast_ref::<Trap>() == Some(&Trap::Interrupt) {
                Some((
                    Code::TestUnitLimit,
                    format!("unit tests stopped at {test} after {seconds} s"),
                ))
            } else if detail.contains("forcing trap when growing memory")
                || detail.contains("memory growth failure")
                || err.contains("memory allocation of")
            {
                Some((
                    Code::TestUnitLimit,
                    format!("unit tests stopped at {test}: used more than 512 MiB"),
                ))
            } else {
                Some((
                    Code::TestUnit,
                    if link_failed {
                        format!("unit runner could not link import: {detail}")
                    } else {
                        detail
                    },
                ))
            }
        }
    };
    if let Some((code, message)) = error {
        if let Some(failure) = report.failures.last_mut() {
            failure.code = code;
            if code == Code::TestUnitLimit || failure.file.is_none() {
                failure.message = if code == Code::TestUnitLimit {
                    message
                } else {
                    format!("{message}\n{err}").trim().into()
                };
            }
        } else {
            report.failed += 1;
            report.failures.push(UnitFailure {
                test: if link_failed {
                    "<unit runner>"
                } else {
                    "<unit binary>"
                }
                .into(),
                message,
                file: None,
                line: None,
                code,
            });
        }
    }
    Ok(report)
}

/// The caller checks the mod before invoking this function. Mod code runs only in Wasmtime.
pub fn unit_tests(dir: &Path, slug: &Slug, ctx: &BuildCtx<'_>) -> Result<UnitReport, Vec<Problem>> {
    let _lock = builder::build_lock(slug, ctx)?;
    let (copy, _) = builder::prepare(dir, slug, ctx)?;
    let binaries = builder::compile(
        ctx,
        dir,
        &copy,
        slug,
        &[
            "test",
            "--locked",
            "--no-run",
            "--target",
            "wasm32-wasip2",
            "--message-format",
            "json",
        ],
    )
    .inspect_err(|errors| {
        if errors.iter().any(|e| e.code == Code::BuildReadsOutside) {
            let _ = std::fs::remove_file(dir.join("logic.wasm"));
        }
    })?;
    let seconds = ctx.env.unit_seconds;
    let mut config = Config::new();
    config
        .epoch_interruption(true)
        .wasm_component_model(true)
        .wasm_component_model_async(true)
        .wasm_threads(false);
    let engine = Engine::new(&config).map_err(|e| vec![Problem::internal(e)])?;
    let mut report = UnitReport::default();
    for binary in binaries {
        let component =
            Component::from_file(&engine, binary).map_err(|e| vec![Problem::internal(e)])?;
        let result =
            run(&engine, &component, slug, seconds).map_err(|e| vec![Problem::internal(e)])?;
        report.passed += result.passed;
        report.failed += result.failed;
        report.ignored += result.ignored;
        report.not_run += result.not_run;
        report.failures.extend(result.failures);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regress_s603_unit_links_wasi_random_0_3() {
        let mut config = Config::new();
        config.epoch_interruption(true);
        config.wasm_component_model_async(true);
        let engine = Engine::new(&config).unwrap();
        let component = Component::new(
            &engine,
            r#"
            (component
                (import "wasi:random/random@0.3.0" (instance
                    (export "get-random-bytes" (func (param "max-len" u64) (result (list u8))))
                    (export "get-random-u64" (func (result u64)))))
                (core module $m (func (export "run") (result i32) i32.const 0))
                (core instance $i (instantiate $m))
                (func $run (result (result)) (canon lift (core func $i "run")))
                (instance (export "wasi:cli/run@0.2.6") (export "run" (func $run))))
        "#,
        )
        .unwrap();
        let report = run(&engine, &component, &"acc".parse().unwrap(), 60).unwrap();
        assert_eq!(report.failed, 0, "{:?}", report.problems());
    }

    #[test]
    fn s603_unit_random_0_3_draws_real_values() {
        let mut config = Config::new();
        config.epoch_interruption(true);
        config.wasm_component_model_async(true);
        let engine = Engine::new(&config).unwrap();
        let component = Component::new(
            &engine,
            r#"
            (component
                (import "wasi:random/random@0.3.0" (instance $random
                    (export "get-random-u64" (func (result u64)))))
                (import "wasi:random/insecure@0.3.0" (instance
                    (export "get-insecure-random-u64" (func (result u64)))))
                (import "wasi:random/insecure-seed@0.3.0" (instance
                    (export "get-insecure-seed" (func (result (tuple u64 u64))))))
                (core func $draw (canon lower (func $random "get-random-u64")))
                (core module $m
                    (import "random" "draw" (func $draw (result i64)))
                    (func (export "run") (result i32)
                        call $draw
                        call $draw
                        i64.eq))
                (core instance $i (instantiate $m
                    (with "random" (instance (export "draw" (func $draw))))))
                (func $run (result (result)) (canon lift (core func $i "run")))
                (instance (export "wasi:cli/run@0.2.6") (export "run" (func $run))))
        "#,
        )
        .unwrap();
        let report = run(&engine, &component, &"acc".parse().unwrap(), 60).unwrap();
        assert_eq!(report.failed, 0, "{:?}", report.problems());
    }

    #[test]
    fn regress_s449_unit_links_imported_host_resource() {
        let mut config = Config::new();
        config.epoch_interruption(true);
        config.wasm_component_model_async(true);
        let engine = Engine::new(&config).unwrap();
        let component = Component::new(&engine, r#"
            (component
                (import "watane:host/agent-tools@0.2.0" (instance $t (export "toolset" (type (sub resource)))))
                (core module $m (func (export "run") (result i32) i32.const 0))
                (core instance $i (instantiate $m))
                (func $run (result (result)) (canon lift (core func $i "run")))
                (instance (export "wasi:cli/run@0.2.6") (export "run" (func $run))))
        "#).unwrap();
        let report = run(&engine, &component, &"tbx".parse().unwrap(), 60).unwrap();
        assert_eq!(report.failed, 0, "{:?}", report.problems());
    }

    #[test]
    fn regress_s449_unit_links_wasi_http_0_3_types() {
        let mut config = Config::new();
        config.epoch_interruption(true);
        config.wasm_component_model_async(true);
        let engine = Engine::new(&config).unwrap();
        let component = Component::new(&engine, r#"
            (component
                (import "wasi:http/types@0.3.0" (instance $h (export "response" (type (sub resource)))))
                (core module $m (func (export "run") (result i32) i32.const 0))
                (core instance $i (instantiate $m))
                (func $run (result (result)) (canon lift (core func $i "run")))
                (instance (export "wasi:cli/run@0.2.6") (export "run" (func $run))))
        "#).unwrap();
        let report = run(&engine, &component, &"acc".parse().unwrap(), 60).unwrap();
        assert_eq!(report.failed, 0, "{:?}", report.problems());
    }

    #[test]
    fn regress_s449_unit_link_failure_names_runner_and_import() {
        let mut config = Config::new();
        config.epoch_interruption(true);
        let engine = Engine::new(&config).unwrap();
        let component = Component::new(
            &engine,
            r#"(component
                (import "wasi:cli/mystery@0.9.9" (instance (export "f" (func))))
                (core module $m (func (export "run") (result i32) i32.const 0))
                (core instance $i (instantiate $m))
                (func $run (result (result)) (canon lift (core func $i "run")))
                (instance (export "wasi:cli/run@0.2.6") (export "run" (func $run))))"#,
        )
        .unwrap();
        let report = run(&engine, &component, &"acc".parse().unwrap(), 60).unwrap();
        let problem = &report.problems()[0];
        assert!(
            problem
                .message
                .contains("unit runner could not link import")
        );
        assert!(problem.message.contains("wasi:cli/mystery@0.9.9"));
        assert!(
            problem
                .fix
                .as_deref()
                .unwrap()
                .contains("unit runner could not link an import")
        );
        assert!(!problem.message.contains("<unit binary>"));
    }

    #[test]
    fn regress_s449_guest_start_trap_keeps_unit_binary_diagnostic() {
        let mut config = Config::new();
        config.epoch_interruption(true);
        let engine = Engine::new(&config).unwrap();
        let component = Component::new(
            &engine,
            r#"(component
                (core module $m
                    (func $start unreachable)
                    (start $start)
                    (func (export "run") (result i32) i32.const 0))
                (core instance $i (instantiate $m))
                (func $run (result (result)) (canon lift (core func $i "run")))
                (instance (export "wasi:cli/run@0.2.6") (export "run" (func $run))))"#,
        )
        .unwrap();
        let report = run(&engine, &component, &"acc".parse().unwrap(), 60).unwrap();
        let problem = &report.problems()[0];
        assert_eq!(report.failed, 1);
        assert!(problem.message.contains("<unit binary>"), "{problem:?}");
        assert!(
            !problem
                .message
                .contains("unit runner could not link import")
        );
        assert_eq!(
            problem.fix.as_deref(),
            Some("Fix the unit test <unit binary>, then run: watane-dev test --json")
        );
    }

    #[test]
    fn regress_s449_unit_wasi_http_stub_traps_on_call() {
        let mut config = Config::new();
        config.epoch_interruption(true);
        config.wasm_component_model_async(true);
        let engine = Engine::new(&config).unwrap();
        let component = Component::new(
            &engine,
            r#"(component
                (import "wasi:http/client@0.3.0" (instance $http (export "send" (func))))
                (core func $send (canon lower (func $http "send")))
                (core module $m
                    (import "http" "send" (func $send))
                    (func (export "run") (result i32) call $send i32.const 0))
                (core instance $i (instantiate $m
                    (with "http" (instance (export "send" (func $send))))))
                (func $run (result (result)) (canon lift (core func $i "run")))
                (instance (export "wasi:cli/run@0.2.6") (export "run" (func $run))))"#,
        )
        .unwrap();
        let report = run(&engine, &component, &"acc".parse().unwrap(), 60).unwrap();
        assert_eq!(report.failed, 1);
        assert!(
            report.problems()[0]
                .message
                .contains("unknown import: wasi:http/client@0.3.0#send")
        );
    }

    #[test]
    fn ac1_parse_passing_and_ignored_tests() {
        let report = parse_libtest(
            "running 3 tests\ntest a ... ok\ntest b ... ignored, later\ntest c ... ok\n",
            "",
            "x",
        );
        assert_eq!(
            (report.passed, report.failed, report.ignored, report.not_run),
            (2, 0, 1, 0)
        );
        assert!(report.failures.is_empty());
    }

    #[test]
    fn ac1_parse_uncaptured_test_output() {
        let report = parse_libtest(
            "running 2 tests\ntest a ... diagnostic\nmore output\nok\ntest b ... ok\n",
            "",
            "x",
        );
        assert_eq!((report.passed, report.failed, report.not_run), (2, 0, 0));
    }

    #[test]
    fn ac2_parse_abort_after_test_output() {
        let report = parse_libtest(
            "running 2 tests\ntest a ... diagnostic\n",
            "thread 'main' panicked at src/lib.rs:9:1:\nwrong value\n",
            "x",
        );
        assert_eq!((report.passed, report.failed, report.not_run), (0, 1, 1));
        assert_eq!(report.failures[0].test, "a");
        assert_eq!(report.failures[0].line, Some(9));
    }

    #[test]
    fn ac2_parse_completed_failure() {
        let report = parse_libtest(
            "running 2 tests\ntest a ... FAILED\ntest b ... ok\n",
            "thread 'a' panicked at src/lib.rs:9:1:\nwrong value\nnote: details\n",
            "x",
        );
        assert_eq!((report.passed, report.failed, report.not_run), (1, 1, 0));
        assert_eq!(report.failures[0].test, "a");
        assert_eq!(report.failures[0].message, "wrong value");
        assert_eq!(report.failures[0].file.as_deref(), Some("logic/src/lib.rs"));
        assert_eq!(report.failures[0].line, Some(9));
    }

    #[test]
    fn ac2_parse_aborted_run_and_remapped_panic() {
        let report = parse_libtest(
            "running 4 tests\ntest a ... ok\ntest b ... ",
            "thread 'main' panicked at /watane-dev/build/x/logic/src/lib.rs:40:9:\nassertion failed\n",
            "x",
        );
        assert_eq!(
            (report.passed, report.failed, report.ignored, report.not_run),
            (1, 1, 0, 2)
        );
        assert_eq!(report.failures[0].test, "b");
        assert_eq!(report.failures[0].file.as_deref(), Some("logic/src/lib.rs"));
        assert_eq!(report.failures[0].line, Some(40));
    }

    #[test]
    fn ac3_panic_classification_counts_location_and_fix() {
        let report = parse_libtest(
            "running 4 tests\ntest fails_on_purpose ... ",
            "thread 'main' panicked at /watane-dev/build/counter/logic/src/lib.rs:71:9:\nassertion `left == right` failed\n  left: 1\n right: 2\nnote: backtrace\n",
            "counter",
        );
        assert_eq!(
            (report.passed, report.failed, report.ignored, report.not_run),
            (0, 1, 0, 3)
        );
        assert_eq!(
            serde_json::to_value(report.problems()).unwrap(),
            serde_json::json!([{
                "code":"test.unit", "message":"fails_on_purpose: assertion `left == right` failed\n  left: 1\n right: 2",
                "file":"logic/src/lib.rs", "line":71, "column":null,
                "fix":"Fix the unit test fails_on_purpose, then run: watane-dev test --json"
            }])
        );
    }

    #[test]
    fn ac3_wasm_exit_trap_and_limit_classifications() {
        // Tiny literal WASI commands exercise the real classifier without Cargo or a mod build.
        for (body, seconds, code, message) in [
            (
                "i32.const 1",
                60,
                Code::TestUnit,
                "unit binary exited unsuccessfully",
            ),
            (
                "loop br 0 end i32.const 0",
                0,
                Code::TestUnitLimit,
                "unit tests stopped at <unit binary> after 0 s",
            ),
            (
                "i32.const 8193 memory.grow drop i32.const 0",
                60,
                Code::TestUnitLimit,
                "unit tests stopped at <unit binary>: used more than 512 MiB",
            ),
            (
                "unreachable",
                60,
                Code::TestUnit,
                "wasm `unreachable` instruction executed",
            ),
        ] {
            let mut config = Config::new();
            config.epoch_interruption(true);
            let engine = Engine::new(&config).unwrap();
            let component = Component::new(
                &engine,
                format!(
                    r#"
                (component
                    (core module $m
                        (memory (export "memory") 1)
                        (func (export "run") (result i32) {body}))
                    (core instance $i (instantiate $m))
                    (func $run (result (result)) (canon lift (core func $i "run")))
                    (instance (export "wasi:cli/run@0.2.6") (export "run" (func $run))))
            "#
                ),
            )
            .unwrap();
            let report = run(&engine, &component, &"counter".parse().unwrap(), seconds).unwrap();
            assert_eq!((report.passed, report.failed, report.not_run), (0, 1, 0));
            let problems = report.problems();
            assert_eq!(problems[0].code, code);
            assert!(
                problems[0].message.contains(message),
                "{}",
                problems[0].message
            );
            assert_eq!(report.failures[0].test, "<unit binary>");
            assert_eq!(
                problems[0].fix.as_deref(),
                Some("Fix the unit test <unit binary>, then run: watane-dev test --json")
            );
        }
    }

    #[test]
    fn ac3_unit_host_imports_are_unknown_import_traps() {
        let mut config = Config::new();
        config.epoch_interruption(true);
        let engine = Engine::new(&config).unwrap();
        let component = Component::new(
            &engine,
            r#"
            (component
                (import "mods:counter/api@0.1.0" (instance $api
                    (export "ping" (func))))
                (core func $ping (canon lower (func $api "ping")))
                (core module $m
                    (import "api" "ping" (func $ping))
                    (func (export "run") (result i32) call $ping i32.const 0))
                (core instance $i (instantiate $m
                    (with "api" (instance (export "ping" (func $ping))))))
                (func $run (result (result)) (canon lift (core func $i "run")))
                (instance (export "wasi:cli/run@0.2.6") (export "run" (func $run))))
        "#,
        )
        .unwrap();
        let report = run(&engine, &component, &"counter".parse().unwrap(), 60).unwrap();
        assert_eq!(report.failed, 1);
        let errors = report.problems();
        assert_eq!(errors[0].code, Code::TestUnit);
        assert!(
            errors[0]
                .message
                .contains("unknown import: mods:counter/api@0.1.0#ping")
        );
    }

    #[test]
    fn regress_s446_f1_1_unit_stubs_async_imports() {
        let mut config = Config::new();
        config.epoch_interruption(true);
        config.wasm_component_model_async(true);
        let engine = Engine::new(&config).unwrap();
        let component = Component::new(&engine, r#"
            (component
                (import "mods:prov/api@0.1.0" (instance $api (export "add" (func async (result u32)))))
                (core module $m (func (export "run") (result i32) i32.const 0))
                (core instance $i (instantiate $m))
                (func $run (result (result)) (canon lift (core func $i "run")))
                (instance (export "wasi:cli/run@0.2.6") (export "run" (func $run))))
        "#).unwrap();
        let report = run(&engine, &component, &"cons".parse().unwrap(), 60).unwrap();
        assert_eq!(report.failed, 0, "{:?}", report.problems());
    }

    #[test]
    fn regress_s446_unit_runs_with_lowered_async_import() {
        let mut config = Config::new();
        config.epoch_interruption(true);
        config.wasm_component_model_async(true);
        let engine = Engine::new(&config).unwrap();
        let wat = r#"
            (component
                (import "mods:prov/api@0.1.0" (instance $api (export "ping" (func async))))
                (core func $ping (canon lower (func $api "ping") async))
                (core module $m
                    (import "api" "ping" (func (result i32)))
                    (func (export "run") (result i32) i32.const 0))
                (core instance $i (instantiate $m
                    (with "api" (instance (export "ping" (func $ping))))))
                (func $run (result (result)) (canon lift (core func $i "run")))
                (instance (export "wasi:cli/run@0.2.6") (export "run" (func $run))))
        "#;
        let component = Component::new(&engine, wat).unwrap();
        let report = run(&engine, &component, &"cons".parse().unwrap(), 60).unwrap();
        assert_eq!(report.failed, 0, "{:?}", report.problems());
        let calling = wat.replace(
            "(func (export \"run\") (result i32) i32.const 0)",
            "(func (export \"run\") (result i32) call 0 drop i32.const 0)",
        );
        let component = Component::new(&engine, calling).unwrap();
        let report = run(&engine, &component, &"cons".parse().unwrap(), 60).unwrap();
        assert_eq!(report.failed, 1, "{:?}", report.problems());
        assert!(
            report.failures[0]
                .message
                .contains("unknown import: mods:prov/api@0.1.0#ping"),
            "{:?}",
            report.problems()
        );
    }
}
