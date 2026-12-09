//! Trace each component export to its core instance (TECHNICAL 4.9).
//!
//! WIT decoding checks names and types, but erases which instance supplies a
//! function. This pass reads only the already bounded, valid component bytes.

use std::collections::BTreeSet;
use wasmparser::{
    CanonicalFunction, ComponentAlias, ComponentExternalKind, ComponentInstance, ComponentTypeRef,
    ExternalKind, Instance, Parser, Payload,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Origin {
    Core(usize),
    Imported(usize),
    Builtin,
}

type Sources = BTreeSet<Origin>;

fn one(origin: Origin) -> Sources {
    BTreeSet::from([origin])
}

fn source(sources: &[Sources], index: u32) -> Sources {
    sources
        .get(index as usize)
        .cloned()
        .unwrap_or_else(|| one(Origin::Builtin))
}

/// A component's callable exports must originate in one guest instance.
/// Wit-bindgen's interface wrapper instances inherit the origin of the core
/// functions passed to them. An opaque nested instance proves no origin.
pub(super) fn one_instance(
    bytes: &[u8],
    callable: &BTreeSet<String>,
) -> Result<bool, wasmparser::BinaryReaderError> {
    let (mut depth, mut core_instances, mut core_funcs, mut instances, mut funcs) = (
        0usize,
        Vec::<Sources>::new(),
        Vec::<Sources>::new(),
        Vec::<Sources>::new(),
        Vec::<Sources>::new(),
    );
    let mut exported = Sources::new();
    for payload in Parser::new(0).parse_all(bytes) {
        let payload = payload?;
        if matches!(
            payload,
            Payload::ModuleSection { .. } | Payload::ComponentSection { .. }
        ) {
            depth += 1;
            continue;
        }
        if matches!(payload, Payload::End(_)) {
            depth = depth.saturating_sub(1);
            continue;
        }
        if depth != 0 {
            continue;
        }
        match payload {
            Payload::ComponentImportSection(section) => {
                for import in section {
                    match import?.ty {
                        ComponentTypeRef::Func(_) => funcs.push(one(Origin::Imported(funcs.len()))),
                        ComponentTypeRef::Instance(_) => {
                            instances.push(one(Origin::Imported(instances.len())))
                        }
                        _ => {}
                    }
                }
            }
            Payload::InstanceSection(section) => {
                for instance in section {
                    let origins = match instance? {
                        Instance::Instantiate { .. } => one(Origin::Core(core_instances.len())),
                        Instance::FromExports(exports) => exports
                            .iter()
                            .filter(|item| item.kind == ExternalKind::Func)
                            .flat_map(|item| source(&core_funcs, item.index))
                            .collect(),
                    };
                    core_instances.push(origins);
                }
            }
            Payload::ComponentInstanceSection(section) => {
                for instance in section {
                    let origins = match instance? {
                        ComponentInstance::Instantiate { args, .. } => {
                            let sources: Sources = args
                                .iter()
                                .flat_map(|arg| match arg.kind {
                                    ComponentExternalKind::Func => source(&funcs, arg.index),
                                    ComponentExternalKind::Instance => {
                                        source(&instances, arg.index)
                                    }
                                    _ => Sources::new(),
                                })
                                .filter(|origin| !matches!(origin, Origin::Imported(_)))
                                .collect();
                            if sources.is_empty() {
                                one(Origin::Builtin)
                            } else {
                                sources
                            }
                        }
                        ComponentInstance::FromExports(exports) => exports
                            .iter()
                            .flat_map(|item| match item.kind {
                                ComponentExternalKind::Func => source(&funcs, item.index),
                                ComponentExternalKind::Instance => source(&instances, item.index),
                                _ => Sources::new(),
                            })
                            .collect(),
                    };
                    instances.push(origins);
                }
            }
            Payload::ComponentAliasSection(section) => {
                for alias in section {
                    match alias? {
                        ComponentAlias::CoreInstanceExport {
                            kind: ExternalKind::Func,
                            instance_index,
                            ..
                        } => core_funcs.push(source(&core_instances, instance_index)),
                        ComponentAlias::InstanceExport {
                            kind: ComponentExternalKind::Func,
                            instance_index,
                            ..
                        } => funcs.push(source(&instances, instance_index)),
                        ComponentAlias::InstanceExport {
                            kind: ComponentExternalKind::Instance,
                            instance_index,
                            ..
                        } => instances.push(source(&instances, instance_index)),
                        _ => {}
                    }
                }
            }
            Payload::ComponentCanonicalSection(section) => {
                for function in section {
                    match function? {
                        CanonicalFunction::Lift {
                            core_func_index, ..
                        } => {
                            funcs.push(source(&core_funcs, core_func_index));
                        }
                        CanonicalFunction::Lower { func_index, .. } => {
                            core_funcs.push(source(&funcs, func_index));
                        }
                        _ => core_funcs.push(one(Origin::Builtin)),
                    }
                }
            }
            Payload::ComponentExportSection(section) => {
                for item in section {
                    let item = item?;
                    let origins = match item.kind {
                        ComponentExternalKind::Instance => source(&instances, item.index),
                        ComponentExternalKind::Func => source(&funcs, item.index),
                        _ => Sources::new(),
                    };
                    if callable.contains(item.name.name) {
                        exported.extend(origins.clone());
                    }
                    // Export adds an alias to the same index space. Later sections
                    // may instantiate and export another interface through it.
                    match item.kind {
                        ComponentExternalKind::Instance => instances.push(origins),
                        ComponentExternalKind::Func => funcs.push(origins),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    Ok(exported.is_empty()
        || matches!(exported.iter().next(), Some(Origin::Core(_))) && exported.len() == 1)
}
