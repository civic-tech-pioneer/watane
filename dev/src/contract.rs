//! Contract tests: reads a mod's contract test files and runs their steps on
//! the host `Harness` (TECHNICAL 8).

use crate::json_eq::json_eq;
use crate::outcome::{Code, Problem};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct ContractFile {
    pub fakes: watane_host::Fakes,
    pub steps: Vec<Step>,
}
#[derive(Debug)]
pub struct Step {
    pub target: Target,
    pub args: Value,
    pub expect: Expect,
    pub emits: Option<Vec<ExpectedEvent>>,
    pub manages: Option<Vec<ExpectedManage>>,
}
#[derive(Debug)]
pub enum Target {
    Call(String),
    Deliver(String),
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

pub fn parse(text: &str) -> Result<ContractFile, String> {
    let mut file = object(serde_json::from_str(text).map_err(|e| e.to_string())?)?;
    let fakes: watane_host::Fakes = match file.remove("fakes") {
        Some(value) => serde_json::from_value(value).map_err(|e| e.to_string())?,
        None => Default::default(),
    };
    if let Some(key) = fakes.keys().find(|key| key.contains('@')) {
        return Err(format!("fakes key `{key}` must have no @version"));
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
    let mut passed = 0;
    let mut failures = vec![];
    for (index, step) in steps.iter().enumerate() {
        let outcome = call(&step.target, step.args.clone());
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
            let (Target::Call(name) | Target::Deliver(name)) = &step.target;
            let number = index as u32 + 1;
            failures.push(ContractFailure {
                file: file.into(),
                step: number,
                call: name.clone(),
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
    let mut found = wit_functions(dir);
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

/// The functions of each interface the mod's own `wit/` folder declares, keyed `<package>/<interface>`
/// without version. A word scan, not a parse: `pkg` already checked the files. The component lacks
/// an interface the mod imports but never calls, so a fake of one is checked against its WIT.
fn wit_functions(dir: &Path) -> std::collections::BTreeMap<String, Vec<String>> {
    fn files(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                files(&entry.path(), out);
            } else if kind.is_file() && entry.path().extension().is_some_and(|e| e == "wit") {
                out.push(entry.path());
            }
        }
    }
    let mut paths = Vec::new();
    files(&dir.join("wit"), &mut paths);
    let mut found = std::collections::BTreeMap::new();
    for path in paths {
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        let text: String = text
            .lines()
            .map(|line| line.split("//").next().unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\n");
        let mut tokens = Vec::new();
        let mut word = String::new();
        let chars: Vec<char> = text.chars().chain(Some(' ')).collect();
        for (i, &c) in chars.iter().enumerate() {
            // A `:` inside `mods:name` joins the word; one after `name` (`name: func`, `name:func`)
            // does not: `func` and `async` are keywords, never a package or interface name.
            let joins = c == ':' && {
                let next: String = chars[i + 1..]
                    .iter()
                    .take_while(|n| n.is_alphanumeric() || **n == '-')
                    .collect();
                !next.is_empty() && next != "func" && next != "async"
            };
            if c.is_alphanumeric() || "-_%@.".contains(c) || joins {
                word.push(c);
                continue;
            }
            if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
            }
            if !c.is_whitespace() {
                tokens.push(c.to_string());
            }
        }
        let mut package = String::new();
        let (mut depth, mut interface) = (0, None::<String>);
        for (at, token) in tokens.iter().enumerate() {
            match token.as_str() {
                "{" => depth += 1,
                "}" => depth -= 1,
                "package" if depth == 0 => {
                    package = tokens
                        .get(at + 1)
                        .and_then(|t| t.split('@').next())
                        .unwrap_or_default()
                        .to_string();
                }
                "interface" if depth == 0 && tokens.get(at + 2).is_some_and(|t| t == "{") => {
                    interface = tokens.get(at + 1).map(|name| format!("{package}/{name}"));
                    if let Some(name) = &interface {
                        found.entry(name.clone()).or_insert_with(Vec::new);
                    }
                }
                ":" if depth == 1
                    && tokens
                        .get(at + 1)
                        .is_some_and(|t| t == "func" || t == "async") =>
                {
                    if let (Some(interface), Some(name)) =
                        (&interface, at.checked_sub(1).map(|i| &tokens[i]))
                    {
                        found
                            .entry(interface.clone())
                            .or_insert_with(Vec::new)
                            .push(name.trim_start_matches('%').to_string());
                    }
                }
                _ => {}
            }
            if depth == 0 && token == "}" {
                interface = None;
            }
        }
    }
    found
}

/// The `<interface>.<function>` names a `deliver` step may use: the functions of the interfaces
/// the built component exports from another mod's package (the subscriptions). Empty when there is
/// no readable logic.wasm.
fn subscription_names(dir: &Path, slug: &str) -> Vec<String> {
    use wasmtime::component::Component;
    use wasmtime::component::types::ComponentItem;
    let engine = wasmtime::Engine::default();
    let Ok(component) = Component::from_file(&engine, dir.join("logic.wasm")) else {
        return Vec::new();
    };
    let own = format!("mods:{slug}/");
    let mut names = Vec::new();
    for (interface, item) in component.component_type().exports(&engine) {
        let interface = interface.split('@').next().unwrap_or(interface);
        if let ComponentItem::ComponentInstance(instance) = item.ty
            && !interface.starts_with(&own)
        {
            let short = interface.rsplit('/').next().unwrap_or(interface);
            for (function, item) in instance.exports(&engine) {
                if matches!(item.ty, ComponentItem::ComponentFunc(_)) {
                    names.push(format!("{short}.{function}"));
                }
            }
        }
    }
    names
}

/// The first fake of a function that its (imported) interface does not have.
fn unknown_fake(
    file: &str,
    fakes: &watane_host::Fakes,
    interfaces: &std::collections::BTreeMap<String, Vec<String>>,
) -> Option<String> {
    fakes.iter().find_map(|(interface, answers)| {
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
            errors.push(
                Problem::new(Code::TestContractFile, message)
                    .at(&file, None, None)
                    .fix("Fake only functions of the interface; see its wit/world.wit or wit/deps"),
            );
            continue;
        }
        let failures = match watane_host::Harness::open(dir, contract.fakes) {
            Ok(harness) => {
                let (passed, failures) = run_steps(
                    &file,
                    &contract.steps,
                    slug.as_str(),
                    &mut |target, args| match target {
                        Target::Call(name) => harness.call(name, args),
                        Target::Deliver(name) => {
                            harness.deliver(name, args).map_err(|mut error| {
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
                            })
                        }
                    },
                );
                report.passed += passed;
                failures
            }
            Err(error) => {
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
            errors.push(
                Problem::new(Code::TestContract, &failure.message)
                    .at(&file, lines.get(failure.step as usize - 1).copied(), None)
                    .fix(format!(
                        "Fix {file} step {} ({}), then run: watane-dev test --json",
                        failure.step, failure.call
                    )),
            );
            report.failed += 1;
            report.failures.push(failure);
        }
    }
    Ok((report, errors))
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn ac7_run_steps_uses_closure_arguments_and_continues_after_failures() {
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
    fn ac5_run_steps_fails_boolean_and_substring_and_unexpected_results() {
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
    fn ac4_fake_of_an_uncalled_import_is_checked_against_its_wit() {
        let temp = tempfile::tempdir().unwrap();
        let deps = temp.path().join("wit/deps/func-list");
        fs::create_dir_all(&deps).unwrap();
        fs::write(
            deps.join("world.wit"),
            "package mods:func-list@0.1.0;\ninterface books {\n  /// all: func() -> u8;\n  all: func() -> list<string>;\n  %list: func() -> list<string>;\n  tight:func();\n  record r { a: func-ish }\n  resource shelf { get: func(); }\n  later: async func();\n}\ninterface more { one: func(); }\nworld w { import books; }\n",
        )
        .unwrap();
        // Only `.wit` files are read.
        fs::write(
            deps.join("notes.md"),
            "package mods:func-list@0.1.0;\ninterface books { stray: func(); }\n",
        )
        .unwrap();
        // No logic.wasm: the component adds nothing, the WIT is enough.
        let interfaces = imported_functions(temp.path());
        assert_eq!(
            interfaces["mods:func-list/books"],
            ["all", "list", "tight", "later"]
        );
        assert_eq!(interfaces["mods:func-list/more"], ["one"]);
        let bad =
            parse(r#"{"fakes":{"mods:func-list/books":{"al":["x"]}},"steps":[{"call":"a.b"}]}"#)
                .unwrap()
                .fakes;
        assert_eq!(
            unknown_fake("tests/x.json", &bad, &interfaces).unwrap(),
            "tests/x.json: fakes mods:func-list/books has no function al; its functions: all, list, tight, later"
        );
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
}
