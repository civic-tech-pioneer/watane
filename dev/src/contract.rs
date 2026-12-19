//! Contract tests: reads a mod's contract test files and runs their steps on
//! the host `Harness` (TECHNICAL 8).

use crate::json_eq::json_eq;
use crate::outcome::{Code, Problem};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::Path;

#[derive(Debug)]
pub struct ContractFile {
    pub fakes: watane_host::Fakes,
    pub steps: Vec<Step>,
}
#[derive(Debug)]
pub struct Step {
    pub target: Target,
    pub args: Value,
    pub caller: Option<String>,
    pub scope: Option<String>,
    pub expect: Expect,
    pub emits: Option<Vec<ExpectedEvent>>,
    pub manages: Option<Vec<ExpectedManage>>,
}
#[derive(Debug)]
pub enum Target {
    Call(String),
    Deliver(String),
    Restart,
}
#[derive(Debug)]
pub enum Expect {
    Success,
    Returns(Value),
    Fails(Option<String>),
}
#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct ExpectedEvent {
    pub event: String,
    pub args: Value,
}
/// A reduction or request of `watane:host/manage`: `fn` is the WIT function name.
#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct ExpectedManage {
    #[serde(rename = "fn")]
    pub function: String,
    pub args: Value,
}
#[derive(Default, Serialize, Debug)]
pub struct ContractReport {
    pub files: u32,
    pub passed: u32,
    pub failed: u32,
    pub failures: Vec<ContractFailure>,
}
#[derive(Debug, Serialize)]
pub struct ContractFailure {
    pub file: String,
    pub step: u32,
    pub call: String,
    pub message: String,
    pub expected: Option<Value>,
    pub got: Option<Value>,
}

fn object(value: Value) -> Result<Map<String, Value>, String> {
    match value {
        Value::Object(map) => Ok(map),
        _ => Err("expected an object".into()),
    }
}

fn no_unknown(map: &Map<String, Value>) -> Result<(), String> {
    if let Some(key) = map.keys().next() {
        Err(format!("unknown field `{key}`"))
    } else {
        Ok(())
    }
}

/// The two forms of the host's `reader-stream.write` result (host WIT 0.2.0).
/// Reject bad contract data before a Wasm import produces a trap backtrace.
fn valid_reader_write_fake(value: &Value) -> bool {
    let Some(result) = value.as_object().filter(|result| result.len() == 1) else {
        return false;
    };
    if result.get("ok") == Some(&Value::Null) {
        return true;
    }
    match result.get("err") {
        Some(Value::String(case)) => matches!(
            case.as_str(),
            "bad-key"
                | "unknown"
                | "not-page"
                | "too-large"
                | "timed-out"
                | "reader-gone"
                | "replaced"
        ),
        Some(Value::Object(case)) if case.len() == 1 => case
            .get("refused")
            .and_then(Value::as_str)
            .is_some_and(|code| {
                matches!(
                    code,
                    "bad-request"
                        | "no-mod"
                        | "no-function"
                        | "disabled"
                        | "not-granted"
                        | "conflict"
                        | "cancelled"
                        | "trap"
                        | "internal"
                        | "limit-memory"
                        | "limit-handles"
                        | "limit-inbound"
                        | "limit-depth"
                        | "limit-state-size"
                        | "limit-state-quota"
                        | "limit-call-buffer"
                        | "limit-tool-calls"
                )
            }),
        _ => false,
    }
}

pub fn parse(text: &str) -> Result<ContractFile, String> {
    let mut file = object(serde_json::from_str(text).map_err(|e| e.to_string())?)?;
    let fakes: watane_host::Fakes = match file.remove("fakes") {
        Some(value) => serde_json::from_value(value).map_err(|e| e.to_string())?,
        None => Default::default(),
    };
    if let Some(key) = fakes.keys().find(|key| key.contains('@')) {
        return Err(format!("fakes key `{key}` must have no @version"));
    }
    if let Some(write) = fakes
        .get("watane:host/reader-stream")
        .and_then(|functions| functions.get("write"))
        && !valid_reader_write_fake(write)
    {
        return Err("bad_request: watane:host/reader-stream.write fake: expected variant { bad-key, unknown, not-page, too-large, timed-out, reader-gone, replaced, refused(code) }".into());
    }
    let steps = match file.remove("steps") {
        Some(Value::Array(steps)) if !steps.is_empty() => steps,
        _ => return Err("steps must be a nonempty array".into()),
    };
    no_unknown(&file)?;
    let steps = steps
        .into_iter()
        .enumerate()
        .map(|(index, value)| parse_step(value).map_err(|e| format!("step {}: {e}", index + 1)))
        .collect::<Result<_, _>>()?;
    Ok(ContractFile { fakes, steps })
}

fn parse_step(value: Value) -> Result<Step, String> {
    let mut step = object(value)?;
    if let Some(restart) = step.remove("restart") {
        if restart != Value::Bool(true) || !step.is_empty() {
            return Err("restart must be true and the only field in its step".into());
        }
        return Ok(Step {
            target: Target::Restart,
            args: json!({}),
            caller: None,
            scope: None,
            expect: Expect::Success,
            emits: None,
            manages: None,
        });
    }
    let call = step.remove("call");
    let deliver = step.remove("deliver");
    if call.is_some() && deliver.is_some() {
        return Err("exactly one of call and deliver is required".into());
    }
    let target = match (call, deliver) {
        (Some(Value::String(name)), None) if !name.is_empty() => Target::Call(name),
        (None, Some(Value::String(name))) if !name.is_empty() => Target::Deliver(name),
        _ => return Err("call or deliver must name an export function".into()),
    };
    let args = step.remove("args").unwrap_or_else(|| json!({}));
    if !args.is_object() && !args.is_array() {
        return Err("args must be an object or array".into());
    }
    let caller = match step.remove("caller") {
        Some(Value::String(name)) if name.parse::<watane_pkg::Slug>().is_ok() => Some(name),
        Some(_) => return Err("caller must be a mod slug".into()),
        None => None,
    };
    let scope = match step.remove("scope") {
        Some(Value::String(text)) if caller.is_some() => Some(text),
        Some(_) => return Err("scope must be a string and requires caller".into()),
        None => None,
    };
    if caller.is_some() && !matches!(target, Target::Call(_)) {
        return Err("caller applies only to a call step".into());
    }
    let returns = step.remove("returns");
    let fails = step.remove("fails");
    if returns.is_some() && fails.is_some() {
        return Err("returns and fails cannot both be set".into());
    }
    let expect = match (returns, fails) {
        (Some(value), None) => Expect::Returns(value),
        (None, Some(Value::Bool(true))) => Expect::Fails(None),
        (None, Some(Value::String(text))) => Expect::Fails(Some(text)),
        (None, None) => Expect::Success,
        _ => return Err("fails must be true or a string".into()),
    };
    let emits: Option<Vec<ExpectedEvent>> = step
        .remove("emits")
        .map(|value| serde_json::from_value(value).map_err(|e| e.to_string()))
        .transpose()?;
    if emits
        .as_ref()
        .is_some_and(|events| events.iter().any(|e| !e.args.is_object()))
    {
        return Err("event args must be an object".into());
    }
    let manages: Option<Vec<ExpectedManage>> = step
        .remove("manages")
        .map(|value| serde_json::from_value(value).map_err(|e| e.to_string()))
        .transpose()?;
    if manages
        .as_ref()
        .is_some_and(|records| records.iter().any(|m| !m.args.is_object()))
    {
        return Err("manages args must be an object".into());
    }
    no_unknown(&step)?;
    Ok(Step {
        target,
        args,
        caller,
        scope,
        expect,
        emits,
        manages,
    })
}

pub fn run_steps(
    file: &str,
    steps: &[Step],
    slug: &str,
    call: &mut dyn FnMut(&Target, Value) -> Result<watane_host::Outcome, watane_host::CallError>,
) -> (u32, Vec<ContractFailure>) {
    run_steps_with_caller(file, steps, slug, &mut |step| {
        call(&step.target, step.args.clone())
    })
}

fn run_steps_with_caller(
    file: &str,
    steps: &[Step],
    slug: &str,
    call: &mut dyn FnMut(&Step) -> Result<watane_host::Outcome, watane_host::CallError>,
) -> (u32, Vec<ContractFailure>) {
    let mut passed = 0;
    let mut failures = vec![];
    for (index, step) in steps.iter().enumerate() {
        let outcome = call(step);
        let mismatch = match (&step.expect, &outcome) {
            (Expect::Returns(expected), Ok(outcome)) if !json_eq(expected, &outcome.value) => {
                Some((expected.clone(), outcome.value.clone()))
            }
            (Expect::Fails(expected), Ok(outcome)) => Some((
                json!(expected.as_deref().unwrap_or("failure")),
                outcome.value.clone(),
            )),
            (expect, Err(error)) => {
                // Use the host's serialized code instead of duplicating its enum mapping.
                let encoded = serde_json::to_value(error).expect("CallError serializes");
                let got = format!(
                    "{}: {}",
                    encoded["code"].as_str().expect("error code"),
                    error.message
                );
                match expect {
                    Expect::Fails(text) if text.as_ref().is_none_or(|s| got.contains(s)) => None,
                    Expect::Fails(text) => Some((json!(text), json!(got))),
                    Expect::Returns(value) => Some((value.clone(), json!(got))),
                    Expect::Success => Some((json!("success"), json!(got))),
                }
            }
            _ => None,
        };
        // A failed call has no events. Omitted emits makes no assertion about events.
        let mismatch = mismatch.or_else(|| {
            let expected = step.emits.as_ref()?;
            let got: Vec<ExpectedEvent> = outcome
                .as_ref()
                .ok()
                .map(|o| {
                    o.events
                        .iter()
                        .map(|e| {
                            let interface = e.interface.to_string();
                            ExpectedEvent {
                                event: format!(
                                    "{}.{}",
                                    interface
                                        .split('@')
                                        .next()
                                        .expect("split always yields a first part"),
                                    e.function
                                ),
                                args: e.args.clone(),
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            let same = expected.len() == got.len()
                && expected.iter().zip(&got).all(|(a, b)| {
                    let name = if a.event.starts_with("mods:") {
                        a.event.clone()
                    } else {
                        format!("mods:{slug}/{}", a.event)
                    };
                    name == b.event && json_eq(&a.args, &b.args)
                });
            (!same).then(|| (json!(expected), json!(got)))
        });
        // A failed call makes none. Omitted manages makes no assertion.
        let mismatch = mismatch.or_else(|| {
            let expected = step.manages.as_ref()?;
            let got: Vec<ExpectedManage> = outcome
                .as_ref()
                .ok()
                .map(|o| {
                    o.manages
                        .iter()
                        .map(|m| ExpectedManage {
                            function: m.function.clone(),
                            args: m.args.clone(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let same = expected.len() == got.len()
                && expected
                    .iter()
                    .zip(&got)
                    .all(|(a, b)| a.function == b.function && json_eq(&a.args, &b.args));
            (!same).then(|| (json!(expected), json!(got)))
        });
        if let Some((expected, got)) = mismatch {
            let name = match &step.target {
                Target::Call(name) | Target::Deliver(name) => name.as_str(),
                Target::Restart => "restart",
            };
            let number = index as u32 + 1;
            failures.push(ContractFailure {
                file: file.into(),
                step: number,
                call: name.to_owned(),
                message: format!("{file} step {number} ({name}): expected {expected}, got {got}"),
                expected: Some(expected),
                got: Some(got),
            });
        } else {
            passed += 1;
        }
    }
    (passed, failures)
}

// Called only after JSON validation; skip structural bytes inside strings.
fn step_lines(text: &str) -> Vec<u32> {
    let (mut depth, mut line, mut string, mut escaped) = (0, 1, None, false);
    let (mut steps, mut lines) = (false, vec![]);
    for (i, byte) in text.bytes().enumerate() {
        if byte == b'\n' {
            line += 1;
        }
        if let Some(start) = string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                string = None;
                if depth == 1 {
                    steps = serde_json::from_str::<String>(&text[start..=i])
                        .is_ok_and(|s| s == "steps");
                }
            }
            continue;
        }
        match byte {
            b'"' => string = Some(i),
            b'{' | b'[' => {
                if steps && depth == 2 && byte == b'{' {
                    lines.push(line);
                }
                depth += 1;
            }
            b'}' | b']' => {
                depth -= 1;
                if depth == 1 {
                    steps = false;
                }
            }
            _ => {}
        }
    }
    lines
}

/// The functions of each interface the built component imports, keyed by
/// the interface name without its version. Empty when there is no readable
/// logic.wasm: the harness then reports the real problem.
fn imported_functions(dir: &Path) -> std::collections::BTreeMap<String, Vec<String>> {
    use wasmtime::component::Component;
    use wasmtime::component::types::ComponentItem;
    let mut found = std::collections::BTreeMap::new();
    let engine = wasmtime::Engine::default();
    let Ok(component) = Component::from_file(&engine, dir.join("logic.wasm")) else {
        return found;
    };
    for (interface, item) in component.component_type().imports(&engine) {
        if let ComponentItem::ComponentInstance(instance) = item.ty {
            let name = interface.split('@').next().unwrap_or(interface);
            let functions = instance
                .exports(&engine)
                .filter(|(_, item)| matches!(item.ty, ComponentItem::ComponentFunc(_)))
                .map(|(name, _)| name.to_string())
                .collect();
            found.insert(name.to_string(), functions);
        }
    }
    found
}

/// Usable names for subscription functions exported by the built component. A short name is
/// listed only when it selects one provider; duplicates use their full provider-qualified names.
/// Empty when there is no readable logic.wasm.
fn subscription_names(dir: &Path, slug: &str) -> Vec<String> {
    use wasmtime::component::Component;
    use wasmtime::component::types::ComponentItem;
    let engine = wasmtime::Engine::default();
    let Ok(component) = Component::from_file(&engine, dir.join("logic.wasm")) else {
        return Vec::new();
    };
    let own = format!("mods:{slug}/");
    let mut exports = Vec::new();
    for (interface, item) in component.component_type().exports(&engine) {
        let unversioned = interface.split('@').next().unwrap_or(interface);
        if let ComponentItem::ComponentInstance(instance) = item.ty
            && !unversioned.starts_with(&own)
        {
            let short = unversioned.rsplit('/').next().unwrap_or(unversioned);
            for (function, item) in instance.exports(&engine) {
                if matches!(item.ty, ComponentItem::ComponentFunc(_)) {
                    exports.push((
                        format!("{short}.{function}"),
                        format!("{interface}.{function}"),
                    ));
                }
            }
        }
    }
    exports
        .iter()
        .map(|(short, qualified)| {
            if exports
                .iter()
                .filter(|(candidate, _)| candidate == short)
                .count()
                == 1
            {
                short.clone()
            } else {
                qualified.clone()
            }
        })
        .collect()
}

/// A subscription provider is installed under its slug, which has the host's 24-byte local-name
/// limit even though a package slug may be longer. Recover a named error when Harness turns
/// that local-name parse failure into an internal call error.
fn deliver_provider_name_error(
    dir: &Path,
    own_slug: &str,
    requested: &str,
) -> Option<watane_host::CallError> {
    let engine = wasmtime::Engine::default();
    let component =
        wasmtime::component::Component::from_file(&engine, dir.join("logic.wasm")).ok()?;
    deliver_provider_name_error_in(&component, &engine, own_slug, requested)
}

fn deliver_provider_name_error_in(
    component: &wasmtime::component::Component,
    engine: &wasmtime::Engine,
    own_slug: &str,
    requested: &str,
) -> Option<watane_host::CallError> {
    use wasmtime::component::types::ComponentItem;
    let own = format!("mods:{own_slug}/");
    let mut matching = Vec::new();
    let ty = component.component_type();
    for (interface, item) in ty.exports(engine) {
        let short = interface.split('@').next().unwrap_or(interface);
        let Some(slug) = short
            .strip_prefix("mods:")
            .and_then(|s| s.split_once('/'))
            .map(|(slug, _)| slug)
        else {
            continue;
        };
        if interface.starts_with(&own) {
            continue;
        }
        let ComponentItem::ComponentInstance(instance) = item.ty else {
            continue;
        };
        let iface = short.rsplit('/').next().unwrap_or(short);
        if instance.exports(engine).any(|(function, item)| {
            matches!(item.ty, ComponentItem::ComponentFunc(_))
                && (format!("{iface}.{function}") == requested
                    || format!("{interface}.{function}") == requested)
        }) {
            matching.push(slug);
        }
    }
    if matching.len() == 1 && watane_host::LocalName::parse(matching[0]).is_err() {
        let slug = matching[0];
        Some(watane_host::CallError {
            code: watane_host::CallCode::BadRequest,
            message: format!(
                "subscription provider `{slug}` exceeds the host's 24-byte local-name limit; rename the provider slug to at most 24 bytes, then update the dependency and contract"
            ),
        })
    } else {
        None
    }
}

/// Each built export's usable contract name and full alias. Shared subscription short names use
/// their provider-qualified form; unique and own exports use the short form. None without logic.wasm.
fn exported_names(dir: &Path, slug: &str) -> Option<Vec<(String, String)>> {
    use wasmtime::component::Component;
    use wasmtime::component::types::ComponentItem;
    let engine = wasmtime::Engine::default();
    let component = Component::from_file(&engine, dir.join("logic.wasm")).ok()?;
    let mut exports = Vec::new();
    let own = format!("mods:{slug}/");
    for (interface, item) in component.component_type().exports(&engine) {
        let unversioned = interface.split('@').next().unwrap_or(interface);
        if let ComponentItem::ComponentInstance(instance) = item.ty {
            let short = unversioned.rsplit('/').next().unwrap_or(unversioned);
            for (function, item) in instance.exports(&engine) {
                if matches!(item.ty, ComponentItem::ComponentFunc(_)) {
                    exports.push((
                        format!("{short}.{function}"),
                        format!("{interface}.{function}"),
                        unversioned.starts_with(&own),
                    ));
                }
            }
        }
    }
    Some(
        exports
            .iter()
            .map(|(short, qualified, is_own)| {
                let duplicate_subscription = !is_own
                    && exports
                        .iter()
                        .filter(|(candidate, _, own)| !own && candidate == short)
                        .count()
                        > 1;
                (
                    if duplicate_subscription {
                        qualified.clone()
                    } else {
                        short.clone()
                    },
                    qualified.clone(),
                )
            })
            .collect(),
    )
}

/// The first fake of a function that its (imported) interface does not have.
fn unknown_fake(
    file: &str,
    fakes: &watane_host::Fakes,
    interfaces: &std::collections::BTreeMap<String, Vec<String>>,
) -> Option<String> {
    fakes.iter().find_map(|(interface, answers)| {
        if interface == "watane:host/reader-stream"
            && let Some(function) = answers
                .keys()
                .find(|function| !matches!(function.as_str(), "write" | "reader-ended"))
        {
            return Some(format!(
                "{file}: fakes {interface} has no fakeable function {function}; fakeable functions: reader-ended, write"
            ));
        }
        let functions = interfaces.get(interface)?;
        let function = answers.keys().find(|f| !functions.contains(f))?;
        Some(format!(
            "{file}: fakes {interface} has no function {function}; its functions: {}",
            functions.join(", ")
        ))
    })
}

pub fn contract_tests(
    dir: &Path,
    slug: &watane_pkg::Slug,
) -> Result<(ContractReport, Vec<Problem>), Vec<Problem>> {
    let entries = fs::read_dir(dir.join("tests")).map_err(|e| vec![Problem::internal(e)])?;
    let mut paths = vec![];
    for entry in entries {
        let entry = entry.map_err(|e| vec![Problem::internal(e)])?;
        if entry.path().extension().is_some_and(|e| e == "json")
            && entry
                .file_type()
                .map_err(|e| vec![Problem::internal(e)])?
                .is_file()
        {
            paths.push(entry.path());
        }
    }
    paths.sort();
    let mut report = ContractReport::default();
    let mut errors = vec![];
    // Compiled once, and only when a file has fakes to check.
    let mut imported = None;
    // The step set is known only when every file parsed and opened.
    let mut known = true;
    let mut named = std::collections::BTreeSet::new();
    for path in paths {
        report.files += 1;
        let file = format!(
            "tests/{}",
            path.file_name()
                .expect("a test file path has a file name")
                .to_string_lossy()
        );
        let text = fs::read_to_string(&path)
            .map_err(|e| vec![Problem::internal(e).at(&file, None, None)])?;
        let contract = match parse(&text) {
            Ok(contract) => contract,
            Err(message) => {
                known = false;
                let location = serde_json::from_str::<Value>(&text).err();
                errors.push(
                    Problem::new(Code::TestContractFile, format!("{file}: {message}"))
                        .at(
                            &file,
                            location.as_ref().map(|e| e.line() as u32),
                            location.as_ref().map(|e| e.column() as u32),
                        )
                        .fix("See the contract test form in AGENTS.md"),
                );
                continue;
            }
        };
        if !contract.fakes.is_empty()
            && let Some(message) = unknown_fake(
                &file,
                &contract.fakes,
                imported.get_or_insert_with(|| imported_functions(dir)),
            )
        {
            known = false;
            errors.push(
                Problem::new(Code::TestContractFile, message)
                    .at(&file, None, None)
                    .fix("Fake only functions of the interface; see its wit/world.wit or wit/deps"),
            );
            continue;
        }
        for step in &contract.steps {
            if let Target::Call(name) | Target::Deliver(name) = &step.target {
                named.insert(name.clone());
            }
        }
        let failures = match watane_host::Harness::open(dir, contract.fakes) {
            Ok(harness) => {
                let mut harness = Some(harness);
                let mut await_warnings = Vec::new();
                let lines = step_lines(&text);
                let mut step_index = 0;
                let (passed, failures) =
                    run_steps_with_caller(&file, &contract.steps, slug.as_str(), &mut |step| {
                        let line = lines.get(step_index).copied();
                        step_index += 1;
                        let result = match &step.target {
                            Target::Call(name) => {
                                let harness = harness.as_ref().expect("harness open");
                                match &step.caller {
                                    Some(caller) => harness.call_as(
                                        name,
                                        step.args.clone(),
                                        caller,
                                        step.scope.as_deref(),
                                    ),
                                    None => harness.call(name, step.args.clone()),
                                }
                            }
                            Target::Deliver(name) => harness
                                .as_ref()
                                .expect("harness open")
                                .deliver(name, step.args.clone())
                                .map_err(|mut error| {
                                    if matches!(error.code, watane_host::CallCode::Internal)
                                        && error.message.starts_with("invalid name ")
                                        && let Some(named) =
                                            deliver_provider_name_error(dir, slug.as_str(), name)
                                    {
                                        error = named;
                                    }
                                    if matches!(error.code, watane_host::CallCode::NoFunction) {
                                        let names = subscription_names(dir, slug.as_str());
                                        error.message = format!(
                                            "{}; the subscription functions: {}",
                                            error.message,
                                            if names.is_empty() {
                                                "none".into()
                                            } else {
                                                names.join(", ")
                                            }
                                        );
                                    }
                                    error
                                }),
                            Target::Restart => {
                                let previous = harness.take().expect("harness open");
                                harness = Some(previous.restart().map_err(|error| {
                                    watane_host::CallError {
                                        code: watane_host::CallCode::Internal,
                                        message: error.to_string(),
                                    }
                                })?);
                                Ok(watane_host::Outcome {
                                    value: Value::Null,
                                    events: vec![],
                                    manages: vec![],
                                    requests: vec![],
                                })
                            }
                        };
                        if let Some(harness) = &harness {
                            let handler = match &step.target {
                                Target::Call(name) | Target::Deliver(name) => name.as_str(),
                                Target::Restart => "restart",
                            };
                            await_warnings.extend(
                                harness
                                    .take_state_await_warnings()
                                    .into_iter()
                                    .map(|warning| (handler.to_owned(), line, warning)),
                            );
                        }
                        result
                    });
                for (handler, line, warning) in await_warnings {
                    errors.push(Problem::new(Code::TestStateAwaitWrite, format!(
                        "{handler} reads state key `{}` before awaiting `{}` and writes it afterward",
                        warning.key, warning.awaited_call
                    )).at(&file, line, None).fix(if warning.commit_only {
                        format!("Write `{}` and commit before awaiting `{}`", warning.key, warning.awaited_call)
                    } else {
                        format!("Write `{}` and commit before awaiting `{}`, or commit, then read `{}` again after it", warning.key, warning.awaited_call, warning.key)
                    }));
                }
                report.passed += passed;
                failures
            }
            Err(error) => {
                known = false;
                errors.push(
                    Problem::new(
                        Code::TestContract,
                        format!("{file}: cannot open contract host: {error}"),
                    )
                    .at(&file, None, None)
                    .fix("Correct the mod, then run: watane-dev test --json"),
                );
                continue;
            }
        };
        let lines = step_lines(&text);
        for failure in failures {
            let fix = if failure
                .got
                .as_ref()
                .and_then(Value::as_str)
                .is_some_and(|got| got.starts_with("bad_request: subscription provider `"))
            {
                "Rename the provider slug to at most 24 bytes, update the dependency and contract, then run: watane-dev test --json".to_owned()
            } else {
                format!(
                    "Fix {file} step {} ({}), then run: watane-dev test --json",
                    failure.step, failure.call
                )
            };
            errors.push(
                Problem::new(Code::TestContract, &failure.message)
                    .at(&file, lines.get(failure.step as usize - 1).copied(), None)
                    .fix(fix),
            );
            report.failed += 1;
            report.failures.push(failure);
        }
    }
    if known && let Some(exported) = exported_names(dir, slug.as_str()) {
        for (name, _qualified) in exported
            .into_iter()
            .filter(|(name, qualified)| !named.contains(name) && !named.contains(qualified))
        {
            errors.push(
                Problem::new(
                    Code::TestUncovered,
                    format!("{name} is exported and no contract step calls it"),
                )
                .fix(format!("Add a step that calls {name} to a file in tests/")),
            );
        }
    }
    Ok((report, errors))
}

#[cfg(test)]
mod tests {
    #[test]
    fn dev_f_61_contract_step_names_caller_and_optional_scope() {
        let scoped = super::parse(r#"{"steps":[{"call":"items.scope","caller":"recs","scope":"jev.key","returns":"jev.key"}]}"#).unwrap();
        assert_eq!(scoped.steps[0].caller.as_deref(), Some("recs"));
        assert_eq!(scoped.steps[0].scope.as_deref(), Some("jev.key"));
        let empty =
            super::parse(r#"{"steps":[{"call":"items.scope","caller":"recs","returns":null}]}"#)
                .unwrap();
        assert_eq!(empty.steps[0].scope, None);
        for invalid in [
            r#"{"steps":[{"call":"items.scope","scope":"x"}]}"#,
            r#"{"steps":[{"deliver":"events.added","caller":"recs"}]}"#,
            r#"{"steps":[{"call":"items.scope","caller":"bad/name"}]}"#,
        ] {
            assert!(super::parse(invalid).is_err(), "{invalid}");
        }
    }
    use super::*;

    #[test]
    fn regress_s588_long_subscription_provider_has_named_error() {
        let engine = wasmtime::Engine::default();
        let component = wasmtime::component::Component::new(
            &engine,
            r#"(component
                (core module $m (func (export "added")))
                (core instance $c (instantiate $m))
                (alias core export $c "added" (core func $added))
                (type $f (func))
                (func $lifted (type $f) (canon lift (core func $added)))
                (instance $i (export "added" (func $lifted)))
                (export "mods:provider-with-a-very-long-slug/events@0.1.0" (instance $i)))"#,
        )
        .unwrap();
        let error = deliver_provider_name_error_in(&component, &engine, "consumer", "events.added")
            .expect("a provider slug too long for a host local name");
        assert_eq!(error.code, watane_host::CallCode::BadRequest);
        assert!(error.message.contains("provider-with-a-very-long-slug"));
        assert!(error.message.contains("24-byte"));
    }

    #[test]
    fn regress_s588_qualified_long_provider_has_named_error() {
        let engine = wasmtime::Engine::default();
        let component = wasmtime::component::Component::new(
            &engine,
            r#"(component
            (core module $m (func (export "added")))
            (core instance $c (instantiate $m))
            (alias core export $c "added" (core func $added))
            (type $f (func))
            (func $lifted (type $f) (canon lift (core func $added)))
            (instance $i (export "added" (func $lifted)))
            (export "mods:provider-with-a-very-long-slug/events@0.1.0" (instance $i)))"#,
        )
        .unwrap();
        let error = deliver_provider_name_error_in(
            &component,
            &engine,
            "consumer",
            "mods:provider-with-a-very-long-slug/events@0.1.0.added",
        )
        .expect("the qualified form names the same too-long provider slug");
        assert_eq!(error.code, watane_host::CallCode::BadRequest);
        assert!(error.message.contains("provider-with-a-very-long-slug"));
    }

    #[test]
    fn regress_s588_24_byte_provider_name_is_valid() {
        let slug = "abcdefghijklmnopqrstuvwx";
        let engine = wasmtime::Engine::default();
        let component = wasmtime::component::Component::new(
            &engine,
            format!(
                r#"(component
            (core module $m (func (export "added")))
            (core instance $c (instantiate $m))
            (alias core export $c "added" (core func $added))
            (type $f (func))
            (func $lifted (type $f) (canon lift (core func $added)))
            (instance $i (export "added" (func $lifted)))
            (export "mods:{slug}/events@0.1.0" (instance $i)))"#
            ),
        )
        .unwrap();
        assert!(
            deliver_provider_name_error_in(&component, &engine, "consumer", "events.added")
                .is_none()
        );
    }
    use serde_json::json;
    use watane_host::{CallError, EventRecord, Outcome};

    #[test]
    fn ac6_step_lines_skip_nested_values_and_escaped_strings() {
        let text = r#"{
          "fakes": {"mods:books/api":{"steps": ["{\"}"]}},
          "steps": [
            {"call":"api.get", "returns":{"steps":[{}]}},
            {"call":"api.get", "returns":"}\"["}
          ]
        }"#;
        parse(text).unwrap();
        assert_eq!(step_lines(text), vec![4, 5]);
    }

    #[test]
    fn ac3_parse_accepts_deliver_and_run_steps_dispatches_it() {
        let file = parse(r#"{"steps":[{"deliver":"events.added","args":{"title":"Emma"},"emits":[]},{"call":"api.received","returns":["Emma"]}]}"#).unwrap();
        for invalid in [
            json!({"deliver":""}),
            json!({"deliver":null}),
            json!({"deliver":3}),
            json!({"call":"api.get","deliver":"events.added"}),
        ] {
            parse(&json!({"steps":[invalid]}).to_string()).unwrap_err();
        }
        let mut delivered = false;
        let (passed, failures) = run_steps(
            "tests/recs.json",
            &file.steps,
            "recommendations",
            &mut |target, args| {
                // Deliver must remain distinct from a page call.
                if args == json!({"title":"Emma"}) {
                    assert!(matches!(target, Target::Deliver(name) if name == "events.added"));
                    delivered = true;
                    Ok(Outcome {
                        value: Value::Null,
                        events: vec![],
                        manages: vec![],
                        requests: vec![],
                    })
                } else {
                    assert!(matches!(target, Target::Call(name) if name == "api.received"));
                    assert!(delivered);
                    Ok(Outcome {
                        value: json!(["Emma"]),
                        events: vec![],
                        manages: vec![],
                        requests: vec![],
                    })
                }
            },
        );
        assert_eq!(passed, 2, "{failures:?}");
        assert!(failures.is_empty());
    }

    #[test]
    fn ac2_deliver_compares_events_and_no_function_errors() {
        for (emits, passes) in [
            (
                json!([{"event":"changes.received","args":{"title":"Emma"}}]),
                true,
            ),
            (json!([]), false),
        ] {
            let steps = parse(&json!({"steps":[{"deliver":"events.added","args":{"title":"Emma"},"emits":emits}]}).to_string()).unwrap().steps;
            let (passed, failures) = run_steps(
                "tests/recs.json",
                &steps,
                "recommendations",
                &mut |target, args| {
                    assert!(matches!(target, Target::Deliver(name) if name == "events.added"));
                    Ok(Outcome {
                        value: Value::Null,
                        events: vec![EventRecord {
                            interface: "mods:recommendations/changes@0.1.0".parse().unwrap(),
                            function: "received".into(),
                            args,
                        }],
                        manages: vec![],
                        requests: vec![],
                    })
                },
            );
            assert_eq!(passed, u32::from(passes));
            assert_eq!(failures.len(), usize::from(!passes));
        }
        let steps = parse(r#"{"steps":[{"deliver":"api.received"}]}"#)
            .unwrap()
            .steps;
        let (passed, failures) =
            run_steps("tests/recs.json", &steps, "recommendations", &mut |_, _| {
                Err(CallError {
                    code: watane_host::CallCode::NoFunction,
                    message: "no subscription function api.received".into(),
                })
            });
        assert_eq!(passed, 0);
        assert_eq!(failures[0].call, "api.received");
        assert!(failures[0].message.contains("no_function"));
    }

    #[test]
    fn ac1_fake_answer_and_missing_fake_are_compared_by_run_steps() {
        let file = parse(r#"{"fakes":{"mods:reading-list/books":{"all":["Dune"]}},"steps":[{"call":"api.all","returns":["Dune"]}]}"#).unwrap();
        let (passed, failures) = run_steps(
            "tests/recs.json",
            &file.steps,
            "recommendations",
            &mut |_, _| {
                Ok(Outcome {
                    value: file.fakes["mods:reading-list/books"]["all"].clone(),
                    events: vec![],
                    manages: vec![],
                    requests: vec![],
                })
            },
        );
        assert_eq!(passed, 1);
        assert!(failures.is_empty());
        let (passed, failures) = run_steps(
            "tests/recs.json",
            &file.steps,
            "recommendations",
            &mut |_, _| {
                Err(CallError {
                    code: watane_host::CallCode::Trap,
                    message: "no fake for mods:reading-list/books.all".into(),
                })
            },
        );
        assert_eq!(passed, 0);
        assert!(failures[0].message.contains("no fake"));
    }

    #[test]
    fn ac6_parse_rejects_literal_invalid_files() {
        for text in [
            "{",
            "[]",
            "{}",
            r#"{"steps":[]}"#,
            r#"{"steps":[{"call":"api.get"}],"extra":true}"#,
            r#"{"steps":[{"call":"api.get","extra":true}]}"#,
            r#"{"steps":[{"call":"api.get","deliver":"changes.counted"}]}"#,
            r#"{"steps":[{"restart":false}]}"#,
            r#"{"steps":[{"restart":true,"call":"api.get"}]}"#,
            r#"{"steps":[{"call":"api.get","returns":null,"fails":true}]}"#,
            r#"{"steps":[{}]}"#,
            r#"{"steps":[{"call":1}]}"#,
            r#"{"steps":[{"call":"api.get","fails":false}]}"#,
            r#"{"steps":[{"call":"api.get","args":1}]}"#,
            r#"{"steps":[{"call":"api.get","emits":[{"event":"changes.counted","args":{},"extra":0}]}]}"#,
            r#"{"steps":[{"call":"api.get","emits":[{"event":"changes.counted"}]}]}"#,
            r#"{"fakes":{"mods:books/api@0.1.0":{}},"steps":[{"call":"api.get"}]}"#,
        ] {
            assert!(parse(text).is_err(), "accepted {text}");
        }
        let file = parse(r#"{"steps":[{"deliver":"events.added"}]}"#).unwrap();
        assert!(matches!(&file.steps[0].target, Target::Deliver(name) if name == "events.added"));
    }

    #[test]
    fn ac6_parse_accepts_all_s4_field_forms_and_fakes() {
        let file = parse(
            r#"{"fakes":{"mods:books/api":{"all":["Dune"]}},"steps":[
            {"call":"api.get","returns":null},
            {"call":"api.add","args":[1],"fails":true},
            {"call":"api.add","args":{"count":1},"fails":"trap"},
            {"call":"api.get","emits":[{"event":"changes.counted","args":{"count":1}}]},
            {"call":"api.get"}
        ]}"#,
        )
        .unwrap();
        assert_eq!(file.fakes["mods:books/api"]["all"], json!(["Dune"]));
        assert_eq!(file.steps.len(), 5);
        assert_eq!(file.steps[0].args, json!({}));
        assert!(matches!(file.steps[0].expect, Expect::Returns(Value::Null)));
        assert!(matches!(file.steps[1].expect, Expect::Fails(None)));
        assert!(matches!(&file.steps[2].expect, Expect::Fails(Some(s)) if s == "trap"));
        assert!(matches!(file.steps[4].expect, Expect::Success));
    }

    #[test]
    fn ac7_run_steps_uses_closure_arguments_and_continues_after_failures_dev_f_22() {
        // DEV-F-22 (part): checks that a step passes only when its result equals the expected
        // one; not failures or events.
        let steps = parse(
            r#"{"steps":[
            {"call":"api.add","args":{"count":3},"returns":1},
            {"call":"api.get","returns":2},
            {"call":"api.get","returns":{"a":[1.0]}},
            {"call":"api.get"}
        ]}"#,
        )
        .unwrap()
        .steps;
        let mut calls = 0;
        let (passed, failures) = run_steps(
            "tests/literal.json",
            &steps,
            "counter",
            &mut |target, args| {
                calls += 1;
                let Target::Call(name) = target else {
                    panic!("expected call")
                };
                if calls == 1 {
                    assert_eq!(name, "api.add");
                    assert_eq!(args, json!({"count":3}));
                } else {
                    assert_eq!(name, "api.get");
                    assert_eq!(args, json!({}));
                }
                Ok(Outcome {
                    value: if calls == 3 {
                        json!({"a":[1]})
                    } else {
                        json!(1)
                    },
                    events: vec![],
                    manages: vec![],
                    requests: vec![],
                })
            },
        );
        assert_eq!(calls, 4);
        assert_eq!(passed, 3);
        assert_eq!(failures.len(), 1);
        let failure = &failures[0];
        assert_eq!(failure.file, "tests/literal.json");
        assert_eq!(failure.step, 2);
        assert_eq!(failure.call, "api.get");
        assert_eq!(failure.expected, Some(json!(2)));
        assert_eq!(failure.got, Some(json!(1)));
        assert_eq!(
            failure.message,
            "tests/literal.json step 2 (api.get): expected 2, got 1"
        );
    }

    #[test]
    fn ac5_run_steps_fails_boolean_and_substring_and_unexpected_results_dev_f_22() {
        // DEV-F-22 (part): checks that a step expecting a failure passes only on a failure
        // whose text holds the named part, and fails on a success or an unexpected failure;
        // not the comparison of two results, nor events.
        for (expect, succeeds, passes) in [
            (Expect::Fails(None), false, true),
            (Expect::Fails(Some("trap: deliberate".into())), false, true),
            (Expect::Fails(Some("absent".into())), false, false),
            (Expect::Fails(None), true, false),
            (Expect::Success, false, false),
            (Expect::Returns(json!(1)), false, false),
        ] {
            let step = Step {
                target: Target::Call("api.add".into()),
                args: json!({}),
                caller: None,
                scope: None,
                expect,
                emits: None,
                manages: None,
            };
            let (passed, failures) =
                run_steps("tests/counter.json", &[step], "counter", &mut |_, _| {
                    if succeeds {
                        Ok(Outcome {
                            value: json!(1),
                            events: vec![],
                            manages: vec![],
                            requests: vec![],
                        })
                    } else {
                        Err(CallError {
                            code: watane_host::CallCode::Trap,
                            message: "deliberate failure".into(),
                        })
                    }
                });
            assert_eq!(passed, u32::from(passes));
            assert_eq!(failures.len(), usize::from(!passes));
        }
    }

    #[test]
    fn ac4_run_steps_events_exact_order_names_and_failed_calls() {
        for (emits, fails, passes) in [
            (
                json!([{"event":"changes.counted","args":{"count":1.0}}, {"event":"mods:counter/changes.counted","args":{"count":2}}]),
                false,
                true,
            ),
            (
                json!([{"event":"changes.counted","args":{"count":2}}, {"event":"changes.counted","args":{"count":1}}]),
                false,
                false,
            ),
            (
                json!([{"event":"mods:other/changes.counted","args":{"count":1}}]),
                false,
                false,
            ),
            (json!([]), true, true),
            (
                json!([{"event":"changes.counted","args":{"count":1}}]),
                true,
                false,
            ),
        ] {
            let mut step = json!({"call":"api.add", "emits":emits});
            if fails {
                step["fails"] = json!(true);
            }
            let steps = parse(&json!({"steps":[step]}).to_string()).unwrap().steps;
            let (passed, failures) =
                run_steps("tests/counter.json", &steps, "counter", &mut |_, _| {
                    if fails {
                        return Err(CallError {
                            code: watane_host::CallCode::Trap,
                            message: "failed".into(),
                        });
                    }
                    Ok(Outcome {
                        value: json!(2),
                        events: [1, 2]
                            .into_iter()
                            .map(|count| EventRecord {
                                interface: "mods:counter/changes@0.1.0".parse().unwrap(),
                                function: "counted".into(),
                                args: json!({"count":count}),
                            })
                            .collect(),
                        manages: vec![],
                        requests: vec![],
                    })
                });
            assert_eq!(passed, u32::from(passes), "{failures:?}");
            assert_eq!(failures.len(), usize::from(!passes));
            if !passes {
                assert!(failures[0].expected.as_ref().unwrap().is_array());
                assert!(failures[0].got.as_ref().unwrap().is_array());
            }
        }
    }

    #[test]
    fn ac3_unknown_fake_function_names_the_real_ones() {
        let interfaces = std::collections::BTreeMap::from([(
            "mods:menu/menu".to_string(),
            vec!["ask".to_string(), "clicked".to_string()],
        )]);
        let fakes = |text| parse(text).unwrap().fakes;
        let bad = fakes(r#"{"fakes":{"mods:menu/menu":{"asks":["x"]}},"steps":[{"call":"a.b"}]}"#);
        assert_eq!(
            unknown_fake("tests/x.json", &bad, &interfaces).unwrap(),
            "tests/x.json: fakes mods:menu/menu has no function asks; its functions: ask, clicked"
        );
        let good = fakes(
            r#"{"fakes":{"mods:menu/menu":{"ask":["x"]},"mods:other/o":{"z":1}},"steps":[{"call":"a.b"}]}"#,
        );
        assert!(unknown_fake("tests/x.json", &good, &interfaces).is_none());
    }

    #[test]
    fn s460_reader_stream_only_accepts_result_fakes() {
        let interfaces = std::collections::BTreeMap::from([(
            "watane:host/reader-stream".to_string(),
            ["open", "attach", "write", "reader-ended", "close"]
                .into_iter()
                .map(str::to_string)
                .collect(),
        )]);
        for function in ["open", "attach", "close"] {
            let fakes = std::collections::BTreeMap::from([(
                "watane:host/reader-stream".to_string(),
                std::collections::BTreeMap::from([(function.to_string(), Value::Null)]),
            )]);
            assert_eq!(
                unknown_fake("tests/reader.json", &fakes, &interfaces).as_deref(),
                Some(format!("tests/reader.json: fakes watane:host/reader-stream has no fakeable function {function}; fakeable functions: reader-ended, write").as_str())
            );
        }
        let valid = std::collections::BTreeMap::from([(
            "watane:host/reader-stream".to_string(),
            std::collections::BTreeMap::from([
                ("reader-ended".to_string(), json!({"ok":"reader-gone"})),
                ("write".to_string(), json!({"err":"timed-out"})),
            ]),
        )]);
        assert!(unknown_fake("tests/reader.json", &valid, &interfaces).is_none());
    }

    #[test]
    fn ac6_open_error_is_one_file_problem_without_a_synthetic_step() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir(temp.path().join("tests")).unwrap();
        fs::write(
            temp.path().join("tests/a.json"),
            r#"{"steps":[{"call":"api.get"},{"call":"api.add"}]}"#,
        )
        .unwrap();
        let (report, errors) = contract_tests(temp.path(), &"counter".parse().unwrap()).unwrap();
        assert_eq!(report.files, 1);
        assert_eq!(report.failed, 0);
        assert!(report.failures.is_empty());
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, Code::TestContract);
        assert_eq!(errors[0].file.as_deref(), Some("tests/a.json"));
    }

    #[test]
    fn ac3_single_event_equality_and_failure_payloads() {
        for (expected, passes) in [
            (
                json!([{"event":"changes.counted","args":{"count":1}}]),
                true,
            ),
            (
                json!([{"event":"mods:counter/changes.counted","args":{"count":1.0}}]),
                true,
            ),
            (
                json!([{"event":"changes.counted","args":{"count":2}}]),
                false,
            ),
            (json!([]), false),
            (
                json!([{"event":"changes.counted","args":{"count":1}},{"event":"changes.counted","args":{"count":1}}]),
                false,
            ),
        ] {
            let steps = parse(&json!({"steps":[{"call":"api.add","emits":expected}]}).to_string())
                .unwrap()
                .steps;
            let (passed, failures) =
                run_steps("tests/counter.json", &steps, "counter", &mut |_, _| {
                    Ok(Outcome {
                        value: json!(1),
                        events: vec![EventRecord {
                            interface: "mods:counter/changes@0.1.0".parse().unwrap(),
                            function: "counted".into(),
                            args: json!({"count":1}),
                        }],
                        manages: vec![],
                        requests: vec![],
                    })
                });
            assert_eq!(passed, u32::from(passes));
            if !passes {
                assert_eq!(failures[0].step, 1);
                assert_eq!(failures[0].expected, Some(expected));
                assert_eq!(
                    failures[0].got,
                    Some(json!([{"event":"mods:counter/changes.counted","args":{"count":1}}]))
                );
            }
        }
    }

    #[test]
    fn events_are_compared_only_where_the_step_names_them_dev_f_22() {
        // DEV-F-22 (part): checks that a step naming no events passes whatever the call emits,
        // and still fails on a different result; not failures.
        let steps =
            parse(r#"{"steps":[{"call":"api.add","returns":1},{"call":"api.add","returns":2}]}"#)
                .unwrap()
                .steps;
        let (passed, failures) = run_steps("tests/counter.json", &steps, "counter", &mut |_, _| {
            Ok(Outcome {
                value: json!(1),
                events: vec![EventRecord {
                    interface: "mods:counter/changes@0.1.0".parse().unwrap(),
                    function: "counted".into(),
                    args: json!({"count":1}),
                }],
                manages: vec![],
                requests: vec![],
            })
        });
        assert_eq!(passed, 1);
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].step, 2);
        assert_eq!(failures[0].expected, Some(json!(2)));
    }

    #[test]
    fn manages_are_compared_in_order_dev_f_49() {
        // DEV-F-49 (part): checks that a call's reductions and requests must come in the order
        // the step names; not the manage fake.
        use watane_host::ManageRecord;
        let disable = json!({"fn":"disable","args":{"local":"weather"}});
        let remove = json!({"fn":"request-remove","args":{"local":"notes","delete-data":true}});
        for (expected, passes) in [
            (json!([disable, remove]), true),
            (json!([remove, disable]), false),
        ] {
            let steps =
                parse(&json!({"steps":[{"call":"api.tidy","manages":expected}]}).to_string())
                    .unwrap()
                    .steps;
            let (passed, failures) = run_steps("tests/m.json", &steps, "manager", &mut |_, _| {
                Ok(Outcome {
                    value: json!({"ok":null}),
                    events: vec![],
                    manages: vec![
                        ManageRecord {
                            function: "disable".into(),
                            args: json!({"local":"weather"}),
                        },
                        ManageRecord {
                            function: "request-remove".into(),
                            args: json!({"local":"notes","delete-data":true}),
                        },
                    ],
                    requests: vec![],
                })
            });
            assert_eq!(passed, u32::from(passes), "{failures:?}");
            if !passes {
                assert_eq!(failures[0].got, Some(json!([disable, remove])));
            }
        }
    }

    #[test]
    fn manages_mismatch_report() {
        use watane_host::ManageRecord;
        let made = |function: &str, args: Value| ManageRecord {
            function: function.into(),
            args,
        };
        let disable = json!({"fn":"disable","args":{"local":"weather"}});
        for (expected, passes) in [
            (json!([disable]), true),
            (json!([]), false),
            (json!([{"fn":"disable","args":{"local":"notes"}}]), false),
            (json!([{"fn":"withdraw","args":{"local":"weather"}}]), false),
            (json!([disable, disable]), false),
        ] {
            let steps = parse(
                &json!({"steps":[{"call":"api.disable","args":{"local":"weather"},"manages":expected}]})
                    .to_string(),
            )
            .unwrap()
            .steps;
            let (passed, failures) = run_steps("tests/m.json", &steps, "manager", &mut |_, _| {
                Ok(Outcome {
                    value: json!({"ok":null}),
                    events: vec![],
                    manages: vec![made("disable", json!({"local":"weather"}))],
                    requests: vec![],
                })
            });
            assert_eq!(passed, u32::from(passes), "{failures:?}");
            if !passes {
                assert_eq!(failures[0].step, 1);
                assert_eq!(failures[0].expected, Some(expected.clone()));
                assert_eq!(failures[0].got, Some(json!([disable])));
                assert_eq!(
                    failures[0].message,
                    format!(
                        "tests/m.json step 1 (api.disable): expected {expected}, got {}",
                        json!([disable])
                    )
                );
            }
        }
        // A failed call makes none.
        let steps = parse(r#"{"steps":[{"call":"api.disable","fails":true,"manages":[]}]}"#)
            .unwrap()
            .steps;
        let (passed, _) = run_steps("tests/m.json", &steps, "manager", &mut |_, _| {
            Err(CallError {
                code: watane_host::CallCode::Trap,
                message: "x".into(),
            })
        });
        assert_eq!(passed, 1);
    }

    fn copy_ratings(to: &Path) {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ratings");
        fn copy(from: &Path, to: &Path) {
            fs::create_dir_all(to).unwrap();
            for entry in fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                let target = to.join(entry.file_name());
                if entry.file_type().unwrap().is_dir() {
                    copy(&entry.path(), &target);
                } else {
                    fs::copy(entry.path(), target).unwrap();
                }
            }
        }
        copy(&from, to);
        fs::create_dir_all(to.join("tests")).unwrap();
    }

    #[test]
    fn exported_function_no_step_calls_warns_dev_f_24() {
        // DEV-F-24: checks that an exported function that no contract step calls gets one
        // `test.uncovered` warning naming it; not the exit status or the CLI shape.
        let temp = tempfile::tempdir().unwrap();
        copy_ratings(temp.path());
        fs::write(
            temp.path().join("tests/a.json"),
            r#"{"steps":[{"call":"api.get","returns":0}]}"#,
        )
        .unwrap();
        let (report, problems) = contract_tests(temp.path(), &"ratings".parse().unwrap()).unwrap();
        assert_eq!((report.passed, report.failed), (1, 0));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].code, Code::TestUncovered);
        assert_eq!(
            problems[0].message,
            "api.add is exported and no contract step calls it"
        );
        assert_eq!(
            problems[0].fix.as_deref(),
            Some("Add a step that calls api.add to a file in tests/")
        );
    }

    #[test]
    fn ac2_covered_by_any_file_gets_no_warning() {
        let temp = tempfile::tempdir().unwrap();
        copy_ratings(temp.path());
        fs::write(
            temp.path().join("tests/a.json"),
            r#"{"steps":[{"call":"api.get","returns":0}]}"#,
        )
        .unwrap();
        fs::write(
            temp.path().join("tests/b.json"),
            r#"{"steps":[{"call":"api.add","returns":1}]}"#,
        )
        .unwrap();
        let (_, problems) = contract_tests(temp.path(), &"ratings".parse().unwrap()).unwrap();
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn ac3_unknown_step_set_gives_no_uncovered_warning() {
        let temp = tempfile::tempdir().unwrap();
        copy_ratings(temp.path());
        fs::write(
            temp.path().join("tests/a.json"),
            r#"{"steps":[{"call":"api.get","returns":0}]}"#,
        )
        .unwrap();
        fs::write(temp.path().join("tests/b.json"), "{").unwrap();
        let (_, problems) = contract_tests(temp.path(), &"ratings".parse().unwrap()).unwrap();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].code, Code::TestContractFile);
        // No readable logic.wasm: no warning either.
        fs::remove_file(temp.path().join("tests/b.json")).unwrap();
        fs::remove_file(temp.path().join("logic.wasm")).unwrap();
        let (_, problems) = contract_tests(temp.path(), &"ratings".parse().unwrap()).unwrap();
        assert!(
            problems.iter().all(|p| p.code != Code::TestUncovered),
            "{problems:?}"
        );
    }
}
