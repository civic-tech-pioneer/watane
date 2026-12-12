//! `Mod::check_component` (TECHNICAL 4.9): checks a mod's `logic.wasm` against
//! its world, after checking its size.

use crate::folder::{invalid, read_file};
use crate::{Mod, ModError, Rule, Violation};
use std::collections::{BTreeMap, BTreeSet};
use wit_parser::decoding::{DecodedWasm, decode};
use wit_parser::{Resolve, WorldItem, WorldKey};

mod origin;

const MAX_COMPONENT_BYTES: u64 = 67_108_864;
const FILE: &str = "logic.wasm";

fn name(resolve: &Resolve, key: &WorldKey) -> String {
    match key {
        WorldKey::Name(name) => name.clone(),
        WorldKey::Interface(id) => resolve
            .id_of(*id)
            .unwrap_or_else(|| "<anonymous interface>".into()),
    }
}

fn base_wasi(name: &str) -> bool {
    crate::world::base_wasi(name)
}

fn actual_functions(
    resolve: &Resolve,
    world: wit_parser::WorldId,
    import: bool,
) -> BTreeMap<String, BTreeMap<String, bool>> {
    let items = if import {
        &resolve.worlds[world].imports
    } else {
        &resolve.worlds[world].exports
    };
    items
        .iter()
        .filter_map(|(key, item)| {
            let WorldItem::Interface { id, .. } = item else {
                return None;
            };
            Some((
                name(resolve, key),
                resolve.interfaces[*id]
                    .functions
                    .iter()
                    .map(|(name, f)| (name.clone(), f.kind.is_async()))
                    .collect(),
            ))
        })
        .collect()
}

impl Mod {
    /// Check the built logic part against the WIT contract, without running it.
    pub fn check_component(&self) -> Result<(), ModError> {
        if self.logic().is_none() {
            return Ok(());
        }
        let bytes = read_file(
            self.dir(),
            FILE,
            MAX_COMPONENT_BYTES,
            Rule::Component,
            false,
        )?
        .ok_or_else(|| invalid(Rule::Component, FILE, "required file is missing"))?;
        // decode() also accepts an empty core module as an empty component world.
        if !bytes.starts_with(b"\0asm\x0d\0\x01\0") {
            return Err(invalid(
                Rule::Component,
                FILE,
                "logic.wasm is not a WebAssembly component",
            ));
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "defense in depth: wit-component may panic on untrusted bytes"
        )]
        let decoded = std::panic::catch_unwind(|| decode(&bytes));
        let Ok(Ok(DecodedWasm::Component(resolve, world))) = decoded else {
            return Err(invalid(
                Rule::Component,
                FILE,
                "logic.wasm is not a WebAssembly component",
            ));
        };
        let actual_import_functions = actual_functions(&resolve, world, true);
        let actual_export_functions = actual_functions(&resolve, world, false);
        let declared = self.component_imports()?;
        let world = &resolve.worlds[world];
        let mut violations = Vec::new();
        let contract = self.component_contract();
        let async_model = contract.async_model
            || actual_import_functions
                .keys()
                .chain(actual_export_functions.keys())
                .any(|name| crate::world::async_model_interface(name))
            || actual_export_functions
                .values()
                .chain(actual_import_functions.values())
                .any(|functions| functions.values().any(|is_async| *is_async));
        if async_model {
            // A sync WIT world can declare only legacy void/list outlets. A
            // compiled component can still select the async model through an
            // undeclared base WASI 0.3 import, so reject those outlets here.
            if !contract.async_model {
                for outlet in &contract.world.events {
                    violations.push(Violation {
                        rule: Rule::Component,
                        file: FILE.into(),
                        message: format!(
                            "logic.wasm uses the async model with legacy outlet `{outlet}`"
                        ),
                    });
                }
            }
            for name in contract
                .import_functions
                .keys()
                .chain(actual_import_functions.keys())
                .collect::<BTreeSet<_>>()
            {
                if crate::world::legacy_agent_import(name) {
                    violations.push(Violation {
                        rule: Rule::Component,
                        file: FILE.into(),
                        message: format!(
                            "logic.wasm uses the async model with 0.1.0 agent import `{name}`"
                        ),
                    });
                }
            }
            for name in contract
                .export_functions
                .keys()
                .chain(actual_export_functions.keys())
                .collect::<BTreeSet<_>>()
            {
                if crate::world::legacy_sink_export(name) {
                    violations.push(Violation {
                        rule: Rule::Component,
                        file: FILE.into(),
                        message: format!(
                            "logic.wasm uses the async model with 0.1.0 sink export `{name}`"
                        ),
                    });
                }
            }
            for (direction, expected, actual) in [
                (
                    "import",
                    &contract.import_functions,
                    &actual_import_functions,
                ),
                (
                    "export",
                    &contract.export_functions,
                    &actual_export_functions,
                ),
            ] {
                for (interface, actual_functions) in actual {
                    let Some(expected_functions) = expected.get(interface) else {
                        continue;
                    };
                    for (function, actual_async) in actual_functions {
                        match expected_functions.get(function) {
                            Some(expected_async) if actual_async == expected_async => {}
                            Some(_) => violations.push(Violation {
                                rule: Rule::Component,
                                file: FILE.into(),
                                message: format!(
                                    "logic.wasm {direction} `{interface}.{function}` has a different async ABI from wit/world.wit"
                                ),
                            }),
                            None => violations.push(Violation {
                                rule: Rule::Component,
                                file: FILE.into(),
                                message: format!(
                                    "logic.wasm {direction}s `{interface}.{function}`, which wit/world.wit does not declare"
                                ),
                            }),
                        }
                    }
                    if direction == "export" {
                        for function in expected_functions.keys() {
                            if !actual_functions.contains_key(function) {
                                violations.push(Violation {
                                    rule: Rule::Component,
                                    file: FILE.into(),
                                    message: format!(
                                        "logic.wasm does not export `{interface}.{function}`, which wit/world.wit declares"
                                    ),
                                });
                            }
                        }
                    }
                }
            }
            if contract.nested_calls {
                for call in &contract.world.calls {
                    if let Some(functions) = actual_import_functions.get(&call.to_string()) {
                        for (function, is_async) in functions {
                            if !is_async
                                && !(call.to_string() == "watane:workflow/workflow@0.1.0"
                                    && function == "status")
                            {
                                violations.push(Violation {
                                    rule: Rule::Component,
                                    file: FILE.into(),
                                    message: format!(
                                        "logic.wasm nested call `{call}.{function}` must be async"
                                    ),
                                });
                            }
                        }
                    }
                }
                for (interface, functions) in &actual_export_functions {
                    for (function, is_async) in functions {
                        if !is_async
                            && !(interface == "watane:workflow/workflow@0.1.0"
                                && function == "status")
                        {
                            violations.push(Violation {
                                rule: Rule::Component,
                                file: FILE.into(),
                                message: format!(
                                    "logic.wasm nested-call caller entry `{interface}.{function}` must be async"
                                ),
                            });
                        }
                    }
                }
            }
        }
        for (key, item) in &world.imports {
            let name = name(&resolve, key);
            if !matches!(
                (key, item),
                (WorldKey::Interface(_), WorldItem::Interface { .. })
            ) || !(declared.contains(&name) || base_wasi(&name))
            {
                violations.push(Violation {
                    rule: Rule::Component,
                    file: FILE.into(),
                    message: format!(
                        "logic.wasm imports `{name}`, which wit/world.wit does not declare"
                    ),
                });
            }
        }
        let actual: BTreeSet<_> = world
            .exports
            .keys()
            .map(|key| name(&resolve, key))
            .collect();
        let callable: BTreeSet<_> = world
            .exports
            .iter()
            .filter_map(|(key, item)| match item {
                WorldItem::Interface { id, .. }
                    if !resolve.interfaces[*id].functions.is_empty() =>
                {
                    Some(name(&resolve, key))
                }
                _ => None,
            })
            .collect();
        let expected: BTreeSet<_> = self
            .world()
            .exports
            .iter()
            .chain(&self.world().subscriptions)
            .chain(&self.world().host_exports)
            .map(ToString::to_string)
            .collect();
        for name in expected.difference(&actual) {
            violations.push(Violation {
                rule: Rule::Component,
                file: FILE.into(),
                message: format!(
                    "logic.wasm does not export `{name}`, which wit/world.wit declares"
                ),
            });
        }
        for name in actual.difference(&expected) {
            violations.push(Violation {
                rule: Rule::Component,
                file: FILE.into(),
                message: format!(
                    "logic.wasm exports `{name}`, which wit/world.wit does not declare"
                ),
            });
        }
        if violations.is_empty() && !origin::one_instance(&bytes, &callable).unwrap_or(false) {
            violations.push(Violation {
                rule: Rule::Component,
                file: FILE.into(),
                message: "logic.wasm exports come from more than one instance; build one component with wit-bindgen".into(),
            });
        }
        if violations.is_empty() {
            Ok(())
        } else {
            Err(ModError::Invalid(violations))
        }
    }
}
