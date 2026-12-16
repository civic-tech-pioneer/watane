//! Reading the WIT (TECHNICAL 4.4, 4.5): parses a mod's world and classifies its
//! imports and exports into `World`.

use crate::folder::read_file;
use crate::{InterfaceName, ModError, Rule, Slug, Version, Violation};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use wit_parser::{
    Handle, Resolve, SourceMap, Type, TypeDefKind, TypeId, TypeOwner, UnresolvedPackageGroup,
    WorldItem, WorldKey,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct World {
    pub exports: Vec<InterfaceName>,
    pub events: Vec<InterfaceName>,
    pub collects: Vec<InterfaceName>,
    pub calls: Vec<InterfaceName>,
    pub subscriptions: Vec<InterfaceName>,
    pub host_exports: Vec<InterfaceName>,
    pub storage: bool,
    pub manage: bool,
    pub http: bool,
}
#[derive(Clone, Debug)]
pub(crate) struct Contract {
    pub slug: Slug,
    pub version: Version,
    pub world: World,
    pub has_imports: bool,
    pub imports: BTreeSet<String>,
    pub import_functions: BTreeMap<String, BTreeMap<String, bool>>,
    pub export_functions: BTreeMap<String, BTreeMap<String, bool>>,
    pub async_model: bool,
    pub nested_calls: bool,
    pub providers: BTreeMap<Slug, ProviderWorld>,
    pub own_package_copy: bool,
    pub object_methods_without_gone: Vec<String>,
}
#[derive(Clone, Debug)]
pub(crate) struct ProviderWorld {
    pub version: Version,
    pub exports: BTreeSet<InterfaceName>,
    pub events: BTreeSet<InterfaceName>,
    pub one_world: bool,
}
fn violation(v: &mut Vec<Violation>, rule: Rule, file: &str, message: impl Into<String>) {
    v.push(Violation {
        rule,
        file: file.into(),
        message: message.into(),
    });
}

fn functions(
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
                resolve.name_world_key(key),
                resolve.interfaces[*id]
                    .functions
                    .iter()
                    .map(|(name, f)| (name.clone(), f.kind.is_async()))
                    .collect(),
            ))
        })
        .collect()
}

fn is_list(resolve: &Resolve, t: &Type) -> bool {
    let mut t = *t;
    // Follow `type x = y` aliases; the chain is finite because WIT forbids cycles.
    while let Type::Id(id) = t {
        match &resolve.types[id].kind {
            TypeDefKind::List(_) => return true,
            TypeDefKind::Type(next) => t = *next,
            _ => return false,
        }
    }
    false
}

fn refusal_code(resolve: &Resolve, ty: Type) -> bool {
    const CASES: [&str; 17] = [
        "bad-request",
        "no-mod",
        "no-function",
        "disabled",
        "not-granted",
        "conflict",
        "cancelled",
        "trap",
        "internal",
        "limit-memory",
        "limit-handles",
        "limit-inbound",
        "limit-depth",
        "limit-state-size",
        "limit-state-quota",
        "limit-call-buffer",
        "limit-tool-calls",
    ];
    let Type::Id(id) = ty else { return false };
    let def = &resolve.types[id];
    match &def.kind {
        TypeDefKind::Type(inner) => refusal_code(resolve, *inner),
        TypeDefKind::Enum(enumeration) => {
            def.name.as_deref() == Some("code")
                && matches!(def.owner, TypeOwner::Interface(interface)
                    if resolve.id_of(interface).as_deref()
                        == Some("watane:host/refusal@0.2.0"))
                && enumeration
                    .cases
                    .iter()
                    .map(|case| case.name.as_str())
                    .eq(CASES)
        }
        _ => false,
    }
}

fn typed_outlet_result(resolve: &Resolve, ty: Type) -> Option<bool> {
    let Type::Id(id) = ty else { return None };
    match &resolve.types[id].kind {
        TypeDefKind::Type(inner) => typed_outlet_result(resolve, *inner),
        TypeDefKind::Result(result) if result.err.is_some_and(|err| refusal_code(resolve, err)) => {
            match result.ok {
                None => Some(false),
                Some(ok) if is_list(resolve, &ok) => Some(true),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Base WASI that a 0.2 or `wasm32-wasip3` guest may import without a grant.
/// The 0.3 list is the actual decoded import set of S443's p3 test mods.
pub(crate) fn base_wasi(text: &str) -> bool {
    let Ok(name) = text.parse::<InterfaceName>() else {
        return false;
    };
    if name.namespace() != "wasi" || name.version().major != 0 {
        return false;
    }
    match (name.version().minor, name.version().patch) {
        (2, _) => matches!(
            name.package(),
            "cli" | "clocks" | "filesystem" | "io" | "random" | "sockets"
        ),
        (3, 0) => matches!(
            (name.package(), name.interface()),
            (
                "cli",
                "environment"
                    | "exit"
                    | "stderr"
                    | "stdin"
                    | "stdout"
                    | "terminal-input"
                    | "terminal-output"
                    | "terminal-stderr"
                    | "terminal-stdin"
                    | "terminal-stdout"
                    | "types",
            ) | ("clocks", "monotonic-clock" | "system-clock" | "types")
        ),
        _ => false,
    }
}

/// A decoded import that selects the component-model async actor.
pub(crate) fn async_model_interface(name: &str) -> bool {
    name.starts_with("watane:host/") && name.ends_with("@0.2.0")
        || name == "watane:workflow/workflow@0.1.0"
        || name.starts_with("wasi:") && name.ends_with("@0.3.0")
        || name.starts_with("wasi:http/")
            && name
                .rsplit_once('@')
                .is_some_and(|(_, version)| version.starts_with("0.3."))
}

pub(crate) fn legacy_agent_import(name: &str) -> bool {
    name.strip_prefix("watane:host/")
        .and_then(|name| name.strip_suffix("@0.1.0"))
        .is_some_and(|name| {
            matches!(
                name,
                "streams"
                    | "claude-types"
                    | "claude-code"
                    | "claude-code-shell"
                    | "claude-session"
                    | "agent-tools"
                    | "agent-access"
                    | "https-stream"
                    | "timers"
                    | "host-info"
            )
        })
}

pub(crate) fn legacy_sink_export(name: &str) -> bool {
    matches!(
        name,
        "watane:host/stream-sink@0.1.0"
            | "watane:host/stream-producer@0.1.0"
            | "watane:host/timer-sink@0.1.0"
    )
}

#[derive(Default)]
struct SignatureShape {
    async_value: bool,
    bad_pipe_payload: bool,
    toolset: bool,
    guest_resource: bool,
    host_resource: bool,
    borrowed_http_resource: bool,
    overdeep: bool,
}

fn host_type(resolve: &Resolve, id: TypeId) -> bool {
    let TypeOwner::Interface(interface) = resolve.types[id].owner else {
        return false;
    };
    resolve.id_of(interface).is_some_and(|name| {
        name.starts_with("watane:host/") && name.ends_with("@0.2.0")
            || name.starts_with("watane:workflow/") && name.ends_with("@0.1.0")
    })
}

fn http_type(resolve: &Resolve, id: TypeId) -> bool {
    http_type_inner(resolve, id, 0)
}

fn http_type_inner(resolve: &Resolve, id: TypeId, depth: usize) -> bool {
    if depth >= 64 {
        return false;
    }
    match &resolve.types[id].kind {
        TypeDefKind::Type(Type::Id(next))
        | TypeDefKind::Handle(Handle::Own(next) | Handle::Borrow(next)) => {
            return http_type_inner(resolve, *next, depth + 1);
        }
        TypeDefKind::Resource => {}
        _ => return false,
    }
    matches!(
        resolve.types[id].name.as_deref(),
        Some("request" | "response")
    ) && wasi_http_resource(resolve, id)
}

fn wasi_http_resource(resolve: &Resolve, id: TypeId) -> bool {
    let TypeOwner::Interface(interface) = resolve.types[id].owner else {
        return false;
    };
    resolve
        .id_of(interface)
        .is_some_and(|name| name.starts_with("wasi:http/types@0.3."))
}

fn byte_pipe_payload(resolve: &Resolve, ty: Type, stream: bool, depth: usize) -> bool {
    if depth > 64 {
        return false;
    }
    match ty {
        Type::U8 if stream => true,
        Type::Id(id) => match &resolve.types[id].kind {
            // A mod's copy of watane:host is not an authority for pipe formats.
            // Until A4, the host carries only the two literal byte shapes.
            _ if matches!(resolve.types[id].owner, TypeOwner::Interface(interface)
                if resolve.id_of(interface).is_some_and(|name|
                    name.starts_with("watane:host/") || name.starts_with("watane:workflow/"))) =>
            {
                false
            }
            TypeDefKind::Type(inner) => byte_pipe_payload(resolve, *inner, stream, depth + 1),
            TypeDefKind::List(Type::U8) => true,
            _ => false,
        },
        _ => false,
    }
}

fn top_level_pipe(resolve: &Resolve, ty: Type, depth: usize) -> bool {
    if depth > 64 {
        return false;
    }
    let Type::Id(id) = ty else { return false };
    match &resolve.types[id].kind {
        TypeDefKind::Future(_) | TypeDefKind::Stream(_) => true,
        TypeDefKind::Type(inner) => top_level_pipe(resolve, *inner, depth + 1),
        _ => false,
    }
}

fn workflow_start_future(resolve: &Resolve, ty: Type, depth: usize) -> bool {
    if depth > 64 {
        return false;
    }
    let Type::Id(id) = ty else { return false };
    match &resolve.types[id].kind {
        TypeDefKind::Type(inner) => workflow_start_future(resolve, *inner, depth + 1),
        TypeDefKind::Future(Some(Type::Id(result))) => {
            match &resolve.types[*result].kind {
                TypeDefKind::Result(result) => result
                    .ok
                    .is_some_and(|ok| byte_pipe_payload(resolve, ok, false, 0))
                    && result.err.is_some_and(|err| match err {
                        Type::Id(id) => {
                            resolve.types[id].name.as_deref() == Some("failure")
                                && matches!(resolve.types[id].owner, TypeOwner::Interface(interface)
                                if resolve.id_of(interface).as_deref()
                                    == Some("watane:workflow/workflow@0.1.0"))
                        }
                        _ => false,
                    }),
                _ => false,
            }
        }
        _ => false,
    }
}

fn workflow_interface_exact(resolve: &Resolve, id: wit_parser::InterfaceId) -> bool {
    let interface = &resolve.interfaces[id];
    if interface.types.len() != 2 || interface.functions.len() != 3 {
        return false;
    }
    let (Some(&failure), Some(&status)) = (
        interface.types.get("failure"),
        interface.types.get("run-status"),
    ) else {
        return false;
    };
    let variant = |id| match &resolve.types[id].kind {
        TypeDefKind::Variant(v) => Some(v),
        _ => None,
    };
    let (Some(failure_variant), Some(status_variant)) = (variant(failure), variant(status)) else {
        return false;
    };
    let cases_match = |cases: &[wit_parser::Case], names: &[&str], payloads: &[Option<Type>]| {
        cases.len() == names.len()
            && cases
                .iter()
                .zip(names)
                .zip(payloads)
                .all(|((case, name), payload)| case.name == *name && case.ty == *payload)
    };
    if !cases_match(
        &failure_variant.cases,
        &[
            "unknown-workflow",
            "bad-input",
            "id-reused",
            "not-yours",
            "failed",
            "cancelled",
        ],
        &[
            None,
            Some(Type::String),
            None,
            None,
            Some(Type::String),
            None,
        ],
    ) || !cases_match(
        &status_variant.cases,
        &[
            "running",
            "waiting-for-owner",
            "done",
            "failed",
            "cancelled",
        ],
        &[Some(Type::U32), None, None, Some(Type::String), None],
    ) {
        return false;
    }
    let (Some(start), Some(read_status), Some(cancel)) = (
        interface.functions.get("start"),
        interface.functions.get("status"),
        interface.functions.get("cancel"),
    ) else {
        return false;
    };
    let params = |function: &wit_parser::Function, names: &[&str]| {
        function.params.len() == names.len()
            && function
                .params
                .iter()
                .zip(names)
                .all(|(param, name)| param.name == *name)
            && function
                .params
                .iter()
                .take(2)
                .all(|param| param.ty == Type::String)
    };
    if !start.kind.is_async()
        || read_status.kind.is_async()
        || !cancel.kind.is_async()
        || !params(start, &["workflow", "id", "input"])
        || !params(read_status, &["workflow", "id"])
        || !params(cancel, &["workflow", "id"])
        || !start.params.get(2).is_some_and(|param| {
            matches!(param.ty, Type::Id(type_id)
                if matches!(&resolve.types[type_id].kind, TypeDefKind::List(Type::U8)))
        })
    {
        return false;
    }
    let is_failure_result = |ty: Type, has_bytes: bool| {
        matches!(ty, Type::Id(type_id)
            if matches!(&resolve.types[type_id].kind, TypeDefKind::Result(result)
                if result.err == Some(Type::Id(failure))
                    && if has_bytes { result.ok.is_some_and(|ok| byte_pipe_payload(resolve, ok, false, 0)) }
                        else { result.ok.is_none() }))
    };
    start.result.is_some_and(|ty| {
        matches!(ty, Type::Id(type_id)
            if matches!(&resolve.types[type_id].kind, TypeDefKind::Future(Some(inner))
                if is_failure_result(*inner, true)))
    }) && read_status.result.is_some_and(|ty| {
        matches!(ty, Type::Id(type_id)
            if matches!(&resolve.types[type_id].kind, TypeDefKind::Option(inner)
                if *inner == Type::Id(status)))
    }) && cancel.result.is_some_and(|ty| is_failure_result(ty, false))
}

fn owned_link_session(resolve: &Resolve, ty: Type, depth: usize) -> bool {
    if depth > 64 {
        return false;
    }
    let Type::Id(id) = ty else { return false };
    let def = &resolve.types[id];
    match &def.kind {
        TypeDefKind::Type(inner) => owned_link_session(resolve, *inner, depth + 1),
        TypeDefKind::Handle(Handle::Own(target)) => {
            owned_link_session(resolve, Type::Id(*target), depth + 1)
        }
        TypeDefKind::Resource => {
            def.name.as_deref() == Some("session")
                && matches!(def.owner, TypeOwner::Interface(interface)
                    if resolve.id_of(interface).as_deref()
                        == Some("watane:host/claude-session@0.2.0"))
        }
        _ => false,
    }
}

fn linked_session_result(resolve: &Resolve, ty: Type, depth: usize) -> bool {
    if depth > 64 {
        return false;
    }
    let Type::Id(id) = ty else { return false };
    match &resolve.types[id].kind {
        TypeDefKind::Type(inner) => linked_session_result(resolve, *inner, depth + 1),
        TypeDefKind::Result(result) => {
            result
                .ok
                .is_some_and(|ok| owned_link_session(resolve, ok, 0))
                && result.err.is_none_or(|err| {
                    let mut shape = SignatureShape::default();
                    scan_signature(resolve, err, &mut shape, &mut Vec::new());
                    !shape.host_resource && !shape.overdeep
                })
        }
        _ => false,
    }
}

fn gone_error(resolve: &Resolve, ty: Type, depth: usize) -> bool {
    if depth >= 64 {
        return false;
    }
    let Type::Id(id) = ty else { return false };
    match &resolve.types[id].kind {
        TypeDefKind::Type(inner) => gone_error(resolve, *inner, depth + 1),
        TypeDefKind::Enum(e) => e.cases.iter().any(|case| case.name == "gone"),
        TypeDefKind::Variant(v) => v
            .cases
            .iter()
            .any(|case| case.name == "gone" && case.ty.is_none()),
        _ => false,
    }
}

fn method_reports_gone(resolve: &Resolve, ty: Type, depth: usize) -> bool {
    if depth >= 64 {
        return false;
    }
    let Type::Id(id) = ty else { return false };
    match &resolve.types[id].kind {
        TypeDefKind::Type(inner) => method_reports_gone(resolve, *inner, depth + 1),
        TypeDefKind::Result(result) => result.err.is_some_and(|err| gone_error(resolve, err, 0)),
        _ => false,
    }
}

fn scan_signature(
    resolve: &Resolve,
    ty: Type,
    shape: &mut SignatureShape,
    stack: &mut Vec<TypeId>,
) {
    let Type::Id(id) = ty else { return };
    if stack.len() >= 64 {
        shape.overdeep = true;
        return;
    }
    if stack.contains(&id) {
        return;
    }
    stack.push(id);
    let def = &resolve.types[id];
    if def.name.as_deref() == Some("toolset") && host_type(resolve, id) {
        shape.toolset = true;
    }
    match &def.kind {
        TypeDefKind::Resource => {
            if host_type(resolve, id) || wasi_http_resource(resolve, id) && !http_type(resolve, id)
            {
                shape.host_resource = true;
            } else {
                shape.guest_resource = true;
            }
        }
        TypeDefKind::Handle(Handle::Own(target) | Handle::Borrow(target)) => {
            if matches!(&def.kind, TypeDefKind::Handle(Handle::Borrow(_)))
                && http_type(resolve, *target)
            {
                shape.borrowed_http_resource = true;
            }
            scan_signature(resolve, Type::Id(*target), shape, stack);
        }
        TypeDefKind::Future(payload) | TypeDefKind::Stream(payload) => {
            shape.async_value = true;
            let stream = matches!(&def.kind, TypeDefKind::Stream(_));
            if !payload.is_some_and(|ty| byte_pipe_payload(resolve, ty, stream, 0)) {
                shape.bad_pipe_payload = true;
            }
            if let Some(ty) = payload {
                scan_signature(resolve, *ty, shape, stack);
            }
        }
        TypeDefKind::Record(record) => {
            for field in &record.fields {
                scan_signature(resolve, field.ty, shape, stack);
            }
        }
        TypeDefKind::Tuple(tuple) => {
            for ty in &tuple.types {
                scan_signature(resolve, *ty, shape, stack);
            }
        }
        TypeDefKind::Variant(variant) => {
            for case in &variant.cases {
                if let Some(ty) = case.ty {
                    scan_signature(resolve, ty, shape, stack);
                }
            }
        }
        TypeDefKind::Option(ty) | TypeDefKind::List(ty) | TypeDefKind::Type(ty) => {
            scan_signature(resolve, *ty, shape, stack);
        }
        TypeDefKind::Result(result) => {
            for ty in [result.ok, result.err].into_iter().flatten() {
                scan_signature(resolve, ty, shape, stack);
            }
        }
        TypeDefKind::Map(key, value) => {
            scan_signature(resolve, *key, shape, stack);
            scan_signature(resolve, *value, shape, stack);
        }
        TypeDefKind::FixedLengthList(ty, _) => {
            scan_signature(resolve, *ty, shape, stack);
        }
        TypeDefKind::Flags(_) | TypeDefKind::Enum(_) | TypeDefKind::Unknown => {}
    }
    stack.pop();
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PlainPayload {
    Outlet,
    Subscription,
}

fn validate_mod_interface(
    resolve: &Resolve,
    id: wit_parser::InterfaceId,
    rule: Rule,
    plain_payload: Option<PlainPayload>,
    nested_result: bool,
    workflow: bool,
    violations: &mut Vec<Violation>,
) {
    let interface = &resolve.interfaces[id];
    let short = interface.name.as_deref().unwrap_or("<anonymous>");
    for (name, function) in &interface.functions {
        let label = format!("{short}.{name}");
        let mut shape = SignatureShape::default();
        for param in &function.params {
            scan_signature(resolve, param.ty, &mut shape, &mut Vec::new());
        }
        if let Some(result) = function.result {
            scan_signature(resolve, result, &mut shape, &mut Vec::new());
        }
        if let Some(resource) = function.kind.resource() {
            scan_signature(resolve, Type::Id(resource), &mut shape, &mut Vec::new());
        }
        if shape.overdeep {
            violation(
                violations,
                rule,
                "wit/world.wit",
                format!("{label}: type aliases exceed the 64-level signature scan limit"),
            );
            continue;
        }
        if nested_result
            && function.params.iter().any(|param| {
                let mut parameter = SignatureShape::default();
                scan_signature(resolve, param.ty, &mut parameter, &mut Vec::new());
                parameter.async_value
            })
        {
            violation(
                violations,
                rule,
                "wit/world.wit",
                format!("{label}: a nested-call parameter holds no future or stream"),
            );
            continue;
        }
        if nested_result && let Some(result) = function.result {
            let mut result_shape = SignatureShape::default();
            scan_signature(resolve, result, &mut result_shape, &mut Vec::new());
            if result_shape.async_value && !top_level_pipe(resolve, result, 0) {
                violation(
                    violations,
                    rule,
                    "wit/world.wit",
                    format!("{label}: a nested-call result holds no wrapped future or stream"),
                );
                continue;
            }
        }
        if shape.guest_resource && shape.async_value {
            violation(
                violations,
                rule,
                "wit/world.wit",
                format!("{label}: a resource link holds no future or stream"),
            );
            continue;
        }
        if plain_payload.is_some()
            && (shape.async_value || shape.host_resource || shape.guest_resource)
        {
            violation(
                violations,
                rule,
                "wit/world.wit",
                format!(
                    "{label}: {}",
                    if plain_payload == Some(PlainPayload::Subscription) {
                        "a subscription has no future, stream or resource"
                    } else {
                        "an event or a collect has no future, stream or resource"
                    }
                ),
            );
            continue;
        }
        if shape.borrowed_http_resource {
            violation(
                violations,
                rule,
                "wit/world.wit",
                format!("{label}: a borrowed HTTP resource cannot cross a link"),
            );
        } else if shape.toolset {
            violation(
                violations,
                rule,
                "wit/world.wit",
                format!("{label}: a toolset never crosses a link"),
            );
        } else if shape.host_resource
            && (function.params.iter().any(|param| {
                let mut param_shape = SignatureShape::default();
                scan_signature(resolve, param.ty, &mut param_shape, &mut Vec::new());
                param_shape.host_resource
            }) || !function
                .result
                .is_some_and(|result| linked_session_result(resolve, result, 0)))
        {
            violation(
                violations,
                rule,
                "wit/world.wit",
                format!(
                    "{label}: host resource may cross a link only as a provider result<session,E>"
                ),
            );
        } else if shape.bad_pipe_payload
            && !(workflow
                && name == "start"
                && function
                    .result
                    .is_some_and(|result| workflow_start_future(resolve, result, 0)))
        {
            violation(
                violations,
                rule,
                "wit/world.wit",
                format!("{label}: a future carries list<u8> and a stream carries u8 or list<u8>"),
            );
        }
    }
}

// This scan runs before handing any WIT to the parser. Comments may nest.
pub(crate) fn too_deep(bytes: &[u8]) -> bool {
    let (mut i, mut depth, mut comments) = (0, 0usize, 0usize);
    while i < bytes.len() {
        let pair = bytes.get(i..i + 2);
        if comments > 0 {
            if pair == Some(b"/*") {
                comments += 1;
                i += 2;
            } else if pair == Some(b"*/") {
                comments -= 1;
                i += 2;
            } else {
                i += 1;
            }
        } else if pair == Some(b"//") {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if pair == Some(b"/*") {
            comments = 1;
            i += 2;
        } else if pair == Some(b"->") {
            i += 2;
        } else {
            match bytes[i] {
                b'<' | b'(' | b'{' => {
                    depth += 1;
                    if depth > 32 {
                        return true;
                    }
                }
                b'>' | b')' | b'}' => depth = depth.saturating_sub(1),
                _ => (),
            }
            i += 1;
        }
    }
    false
}

// Parse just the package declaration independently: local interfaces may live in other files.
fn package_header(text: &str) -> &str {
    let bytes = text.as_bytes();
    let (mut i, mut comments) = (0, 0usize);
    while i < bytes.len() {
        let pair = bytes.get(i..i + 2);
        if comments > 0 {
            if pair == Some(b"/*") {
                comments += 1;
                i += 2;
            } else if pair == Some(b"*/") {
                comments -= 1;
                i += 2;
            } else {
                i += 1;
            }
        } else if pair == Some(b"/*") {
            comments = 1;
            i += 2;
        } else if pair == Some(b"//") {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if bytes[i] == b';' {
            return &text[..i + 1];
        } else {
            i += 1;
        }
    }
    text
}

pub(crate) fn read(
    dir: &Path,
    files: &[String],
    violations: &mut Vec<Violation>,
) -> Result<Option<Contract>, ModError> {
    let mut total = 0usize;
    let mut world_bytes = Vec::new();
    let mut checked = BTreeMap::new();
    let mut safe = true;
    if !files.iter().any(|f| f == "wit/world.wit") {
        violation(
            violations,
            Rule::Wit,
            "wit/world.wit",
            "add wit/world.wit with a package line and one world",
        );
        safe = false;
    }
    for file in files {
        let bytes = match read_file(dir, file, 1_048_576, Rule::Limit, false) {
            Ok(Some(b)) => b,
            Ok(None) => continue,
            Err(ModError::Invalid(v)) => {
                violations.extend(v);
                safe = false;
                continue;
            }
            Err(e) => return Err(e),
        };
        total += bytes.len();
        if total > 4_194_304 {
            violation(
                violations,
                Rule::Limit,
                file,
                "all WIT files must total at most 4 MiB",
            );
            safe = false;
        }
        if file == "wit/world.wit" {
            world_bytes.clone_from(&bytes);
        }
        checked.insert(file.clone(), bytes.clone());
        if too_deep(&bytes) {
            violation(
                violations,
                Rule::Limit,
                file,
                "WIT nesting must be at most 32",
            );
            safe = false;
        }
    }
    if !safe {
        return Ok(None);
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "defense in depth: wit-parser may panic on untrusted WIT"
    )]
    let parsed = std::panic::catch_unwind(|| -> Result<_, String> {
        // Feed only bytes read and bounded above to the parser, never a path to reopen.
        let text = std::str::from_utf8(&world_bytes).unwrap_or("");
        let own_name =
            UnresolvedPackageGroup::parse(dir.join("wit/world.wit"), package_header(text))
                .map_err(|(map, e)| e.render(&map))?
                .main
                .name;
        let mut maps: BTreeMap<std::path::PathBuf, SourceMap> = BTreeMap::new();
        for (file, bytes) in &checked {
            let path = dir.join(file);
            let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
            // As push_dir: each wit/deps/<s>.wit is its own package; a directory is one.
            let parent = path.parent().unwrap_or(dir);
            let key = if parent == dir.join("wit/deps") {
                path.clone()
            } else {
                parent.to_path_buf()
            };
            maps.entry(key).or_default().push(&path, text);
        }
        let mut groups = Vec::new();
        let mut sources = BTreeMap::new();
        let mut main = None;
        let mut own_package_copy = false;
        for (parent, map) in maps {
            let paths: Vec<_> = map.source_names().map(std::path::PathBuf::from).collect();
            let group = map.parse().map_err(|(map, e)| {
                format!(
                    "failed to parse package: {}: {}",
                    parent.display(),
                    e.render(&map)
                )
            })?;
            // Diagnose the own-provider copy before resolution can obscure it
            // with a duplicate-package error. Its checked bytes were parsed above.
            if own_name.namespace == "mods"
                && parent == dir.join("wit/deps").join(&own_name.name)
                && group.main.name.namespace == own_name.namespace
                && group.main.name.name == own_name.name
            {
                own_package_copy = true;
                continue;
            }
            for package in std::iter::once(&group.main).chain(&group.nested) {
                sources.insert(package.name.to_string(), paths.clone());
            }
            if parent == dir.join("wit") {
                main = Some(group);
            } else {
                groups.push(group);
            }
        }
        let mut resolve = Resolve::default();
        let main = resolve
            .push_groups(main.ok_or("missing WIT package")?, groups)
            .map_err(|e| e.render(&resolve.source_map))?;
        Ok((resolve, main, sources, own_package_copy))
    });
    let (resolve, main, sources, own_package_copy) = match parsed {
        Ok(Ok(value)) => value,
        Ok(Err(e)) => {
            let message = fix_message(&format!("{e:#}"), dir, &checked);
            let file = files
                .iter()
                .find(|f| message.contains(&dir.join(f).to_string_lossy().to_string()))
                .map_or("wit/world.wit", String::as_str);
            let message = cap_message(&escape_message(&message));
            violation(violations, Rule::Wit, file, message);
            return Ok(None);
        }
        Err(_) => {
            violation(
                violations,
                Rule::Wit,
                "wit/world.wit",
                "WIT parser panicked; simplify or repair the contract",
            );
            return Ok(None);
        }
    };
    let mut packages_valid = true;
    let mut seen = BTreeSet::new();
    for (id, package) in resolve.packages.iter() {
        let name = &package.name;
        let file = sources
            .get(&name.to_string())
            .and_then(|p| p.first())
            .and_then(|p| p.strip_prefix(dir).ok())
            .and_then(Path::to_str)
            .unwrap_or("wit/world.wit");
        let version = name
            .version
            .as_ref()
            .and_then(|v| v.to_string().parse::<Version>().ok());
        let allowed = match name.namespace.as_str() {
            "mods" => name.name.parse::<Slug>().is_ok(),
            "wasi" => true,
            "watane" => {
                (name.name == "workflow"
                    && version
                        .as_ref()
                        .is_some_and(|v| v.major == 0 && v.minor == 1 && v.patch == 0))
                    || name.name == "host"
                        && version.as_ref().is_some_and(|v| {
                            v.major == 0 && (v.minor == 1 || v.minor == 2) && v.patch == 0
                        })
            }
            _ => false,
        };
        if !allowed
            || version.is_none()
            || !seen.insert((name.namespace.clone(), name.name.clone()))
        {
            violation(
                violations,
                Rule::Wit,
                file,
                format!("invalid, unversioned or repeated package {name}"),
            );
            packages_valid = false;
        }
        if name.namespace == "mods" && id != main {
            let parent = dir.join("wit/deps").join(&name.name);
            if sources
                .get(&name.to_string())
                .is_none_or(|paths| !paths.iter().all(|p| p.parent() == Some(parent.as_path())))
            {
                violation(
                    violations,
                    Rule::Wit,
                    file,
                    format!("put mods:{} in wit/deps/{}/", name.name, name.name),
                );
                packages_valid = false;
            }
        }
    }
    let main_package = &resolve.packages[main];
    let name = &main_package.name;
    if name.namespace != "mods" || main_package.worlds.len() != 1 {
        violation(
            violations,
            Rule::Wit,
            "wit/world.wit",
            "use package mods:<slug>@<version> and exactly one world",
        );
        return Ok(None);
    }
    if !packages_valid {
        return Ok(None);
    }
    let (Ok(slug), Some(Ok(version)), Some(&world_id)) = (
        name.name.parse::<Slug>(),
        name.version
            .as_ref()
            .map(|v| v.to_string().parse::<Version>()),
        main_package.worlds.values().next(),
    ) else {
        return Ok(None);
    };
    let wit_world = &resolve.worlds[world_id];
    let mut world = World {
        exports: vec![],
        events: vec![],
        collects: vec![],
        calls: vec![],
        subscriptions: vec![],
        host_exports: vec![],
        storage: false,
        manage: false,
        http: false,
    };
    let mut identity_sign = None;
    for (import, items) in [(true, &wit_world.imports), (false, &wit_world.exports)] {
        for (key, item) in items {
            if matches!(item, WorldItem::Type { .. }) {
                continue;
            }
            let (WorldKey::Interface(_), WorldItem::Interface { id, .. }) = (key, item) else {
                violation(
                    violations,
                    Rule::Wit,
                    "wit/world.wit",
                    "use package-qualified interfaces, not world functions or plain-named interfaces",
                );
                continue;
            };
            let Some(text) = resolve.id_of(*id) else {
                violation(
                    violations,
                    Rule::Wit,
                    "wit/world.wit",
                    "interface must belong to a named, versioned package",
                );
                continue;
            };
            let interface: InterfaceName = match text.parse() {
                Ok(i) => i,
                Err(e) => {
                    violation(violations, Rule::Wit, "wit/world.wit", e.to_string());
                    continue;
                }
            };
            let (ns, pkg) = (interface.namespace(), interface.package());
            if text == "watane:workflow/workflow@0.1.0" {
                if !workflow_interface_exact(&resolve, *id) {
                    violation(
                        violations,
                        if import { Rule::Import } else { Rule::Export },
                        "wit/world.wit",
                        "watane:workflow/workflow@0.1.0 must match the shared workflow contract",
                    );
                }
                validate_mod_interface(
                    &resolve,
                    *id,
                    if import { Rule::Import } else { Rule::Export },
                    None,
                    import,
                    true,
                    violations,
                );
                if import {
                    world.calls.push(interface);
                } else {
                    world.exports.push(interface);
                }
                continue;
            }
            if ns == "mods" {
                let plain_payload = if import && pkg == slug.as_str() {
                    Some(PlainPayload::Outlet)
                } else if !import && pkg != slug.as_str() {
                    Some(PlainPayload::Subscription)
                } else {
                    None
                };
                // Own imports are outlets; exports of another mod's interface are subscriptions.
                // Outlet imports and matching subscription exports may be async.
                validate_mod_interface(
                    &resolve,
                    *id,
                    if import { Rule::Import } else { Rule::Export },
                    plain_payload,
                    import && pkg != slug.as_str(),
                    false,
                    violations,
                );
                match (import, pkg == slug.as_str()) {
                    (true, true) => {
                        let mut collect = false;
                        for f in resolve.interfaces[*id].functions.values() {
                            match &f.result {
                                None => {}
                                Some(t) if is_list(&resolve, t) => collect = true,
                                Some(t) => {
                                    collect |= typed_outlet_result(&resolve, *t).unwrap_or(false);
                                }
                            }
                        }
                        if collect {
                            world.collects.push(interface.clone());
                        }
                        world.events.push(interface);
                    }
                    (true, false) => world.calls.push(interface),
                    (false, true) => world.exports.push(interface),
                    (false, false) => world.subscriptions.push(interface),
                }
                continue;
            }
            if !import
                && matches!(
                    text.as_str(),
                    "watane:host/stream-sink@0.1.0"
                        | "watane:host/stream-producer@0.1.0"
                        | "watane:host/timer-sink@0.1.0"
                        | "watane:host/timer-sink@0.2.0"
                )
            {
                world.host_exports.push(interface);
                continue;
            }
            let accepted = import
                && match ns {
                    "watane" => match text.as_str() {
                        "watane:host/state@0.1.0" => {
                            world.storage = true;
                            true
                        }
                        "watane:host/state@0.2.0" => {
                            world.storage = true;
                            true
                        }
                        "watane:host/manage@0.1.0" => {
                            world.manage = true;
                            true
                        }
                        "watane:host/manage@0.2.0" => {
                            world.manage = true;
                            true
                        }
                        "watane:host/https-stream@0.1.0" => {
                            world.http = true;
                            true
                        }
                        "watane:host/accounts@0.2.0" => {
                            world.http = true;
                            true
                        }
                        "watane:host/identity-sign@0.1.0" => {
                            identity_sign = Some(text.clone());
                            true
                        }
                        "watane:host/identity-sign@0.2.0" => {
                            identity_sign = Some(text.clone());
                            true
                        }
                        "watane:host/agent-access@0.1.0" | "watane:host/agent-access@0.2.0" => {
                            slug.as_str() == "agent"
                        }
                        "watane:host/caller@0.1.0"
                        | "watane:host/claude-code@0.1.0"
                        | "watane:host/claude-code-shell@0.1.0"
                        | "watane:host/followed-keys@0.1.0"
                        | "watane:host/followed-read@0.1.0"
                        | "watane:host/env@0.1.0"
                        | "watane:host/picked-folder@0.1.0"
                        | "watane:host/streams@0.1.0"
                        | "watane:host/claude-types@0.1.0"
                        | "watane:host/claude-session@0.1.0"
                        | "watane:host/agent-tools@0.1.0"
                        | "watane:host/timers@0.1.0"
                        | "watane:host/host-info@0.1.0" => true,
                        "watane:host/caller@0.2.0"
                        | "watane:host/claude-types@0.2.0"
                        | "watane:host/claude-code@0.2.0"
                        | "watane:host/claude-code-shell@0.2.0"
                        | "watane:host/claude-session@0.2.0"
                        | "watane:host/agent-tools@0.2.0"
                        | "watane:host/followed-keys@0.2.0"
                        | "watane:host/followed-read@0.2.0"
                        | "watane:host/env@0.2.0"
                        | "watane:host/picked-folder@0.2.0"
                        | "watane:host/timers@0.2.0"
                        | "watane:host/reader-stream@0.2.0"
                        | "watane:host/host-info@0.2.0" => true,
                        "watane:host/refusal@0.2.0" => resolve.interfaces[*id].functions.is_empty(),
                        _ => false,
                    },
                    "wasi"
                        if interface.package() == "http"
                            && interface.version().major == 0
                            && interface.version().minor == 3 =>
                    {
                        world.http = true;
                        true
                    }
                    "wasi" => base_wasi(&text),
                    _ => false,
                };
            if !accepted {
                violation(
                    violations,
                    if import { Rule::Import } else { Rule::Export },
                    "wit/world.wit",
                    format!("remove the unsupported interface {text}"),
                );
            }
        }
    }
    if world.manage
        && let Some(interface) = identity_sign
    {
        violation(
            violations,
            Rule::Import,
            "wit/world.wit",
            format!(
                "remove {interface}: a world that imports manage cannot also import identity-sign"
            ),
        );
    }
    for list in [
        &mut world.exports,
        &mut world.events,
        &mut world.collects,
        &mut world.calls,
        &mut world.subscriptions,
        &mut world.host_exports,
    ] {
        list.sort();
        list.dedup();
        if list.len() > 32 {
            violation(
                violations,
                Rule::Limit,
                "wit/world.wit",
                "each world interface list is limited to 32",
            );
        }
    }
    let import_functions = functions(&resolve, world_id, true);
    let export_functions = functions(&resolve, world_id, false);
    let async_model = import_functions
        .keys()
        .chain(export_functions.keys())
        .any(|name| async_model_interface(name))
        || export_functions
            .values()
            .chain(import_functions.values())
            .any(|functions| functions.values().any(|is_async| *is_async));
    let nested_calls = !world.calls.is_empty();
    // An async collect outlet can wait for a subscriber's nested call. Like a
    // direct nested import, it cannot be entered from a synchronous export.
    let async_outlet = world.events.iter().any(|outlet| {
        import_functions
            .get(&outlet.to_string())
            .is_some_and(|functions| functions.values().any(|is_async| *is_async))
    });
    if async_model {
        for name in import_functions.keys() {
            if legacy_agent_import(name) {
                violation(
                    violations,
                    Rule::Import,
                    "wit/world.wit",
                    format!("{name}: a 0.1.0 agent import cannot be used in the async model"),
                );
            }
        }
        for name in export_functions.keys() {
            if legacy_sink_export(name) {
                violation(
                    violations,
                    Rule::Export,
                    "wit/world.wit",
                    format!("{name}: a 0.1.0 sink export cannot be used in the async model"),
                );
            }
        }
    }
    for (key, item) in &wit_world.imports {
        let (WorldKey::Interface(_), WorldItem::Interface { id, .. }) = (key, item) else {
            continue;
        };
        let Some(name) = resolve.id_of(*id) else {
            continue;
        };
        if !name.starts_with(&format!("mods:{slug}/")) {
            continue;
        }
        for (function, f) in &resolve.interfaces[*id].functions {
            let valid = if async_model {
                f.result
                    .and_then(|ty| typed_outlet_result(&resolve, ty))
                    .is_some()
            } else {
                // Defensive for a malformed mixed world: importing the
                // refusal enum of a typed outlet already selects async.
                f.result.as_ref().is_none_or(|ty| is_list(&resolve, ty))
            };
            if !valid {
                violation(
                    violations,
                    Rule::Import,
                    "wit/world.wit",
                    format!(
                        "{name}.{function}: {}",
                        if async_model {
                            "an outlet in the async model returns result<_, code> or result<list<T>, code>"
                        } else {
                            "a legacy outlet returns nothing or a list"
                        }
                    ),
                );
            }
        }
    }
    if async_model && (nested_calls || async_outlet) {
        for call in &world.calls {
            if let Some(functions) = import_functions.get(&call.to_string()) {
                // Mod::read's provider check verifies that its world exports it;
                // the resolved interface identity is checked below.
                for (function, is_async) in functions {
                    if !is_async
                        && !(call.to_string() == "watane:workflow/workflow@0.1.0"
                            && function == "status")
                    {
                        violation(
                            violations,
                            Rule::Import,
                            "wit/world.wit",
                            format!(
                                "{call}.{function}: a nested call in the async model must import an async function targeting an async provider export"
                            ),
                        );
                    }
                }
            }
        }
        for (interface, functions) in &export_functions {
            for (function, is_async) in functions {
                if !is_async
                    && !(interface == "watane:workflow/workflow@0.1.0" && function == "status")
                {
                    violation(
                        violations,
                        Rule::Export,
                        "wit/world.wit",
                        format!(
                            "{interface}.{function}: {}",
                            if nested_calls {
                                "a nested-call caller in the async model must expose only async entry functions"
                            } else {
                                "a mod with an async outlet must expose only async entry functions"
                            }
                        ),
                    );
                }
            }
        }
    }
    let mut providers = BTreeMap::new();
    let mut provider_export_ids = BTreeMap::new();
    for (id, package) in resolve.packages.iter() {
        if id == main || package.name.namespace != "mods" {
            continue;
        }
        let Ok(slug) = package.name.name.parse() else {
            continue;
        };
        let Some(Ok(version)) = package.name.version.as_ref().map(|v| v.to_string().parse()) else {
            continue;
        };
        let mut provider = ProviderWorld {
            version,
            exports: BTreeSet::new(),
            events: BTreeSet::new(),
            one_world: package.worlds.len() == 1,
        };
        if let Some(w) = package.worlds.values().next() {
            let w = &resolve.worlds[*w];
            for item in w.exports.values() {
                if let WorldItem::Interface { id, .. } = item
                    && let Some(name) = resolve.id_of(*id)
                {
                    provider_export_ids.insert(name, *id);
                }
            }
            for (set, items) in [
                (&mut provider.exports, &w.exports),
                (&mut provider.events, &w.imports),
            ] {
                for (key, item) in items {
                    if !matches!(key, WorldKey::Interface(_)) {
                        continue;
                    }
                    if let WorldItem::Interface { id, .. } = item
                        && let Some(Ok(name)) =
                            resolve.id_of(*id).map(|s| s.parse::<InterfaceName>())
                    {
                        set.insert(name);
                    }
                }
            }
        }
        providers.insert(slug, provider);
    }
    for item in wit_world.imports.values() {
        if let WorldItem::Interface { id, .. } = item
            && let Some(name) = resolve.id_of(*id)
            && world.calls.iter().any(|call| call.to_string() == name)
            && let Some(provider_id) = provider_export_ids.get(&name)
            && id != provider_id
        {
            violation(
                violations,
                Rule::Provider,
                "wit/world.wit",
                format!(
                    "provider export {name} resolves to a different interface than the caller import"
                ),
            );
        }
    }
    let mut object_methods_without_gone = BTreeSet::new();
    for (key, item) in wit_world.imports.iter().chain(&wit_world.exports) {
        let WorldItem::Interface { id, .. } = item else {
            continue;
        };
        let name = resolve.name_world_key(key);
        if !name.starts_with("mods:") {
            continue;
        }
        for (method, function) in &resolve.interfaces[*id].functions {
            if !method.starts_with("[method]") || function.kind.resource().is_none() {
                continue;
            }
            if !function
                .result
                .is_some_and(|result| method_reports_gone(&resolve, result, 0))
            {
                let display = method
                    .strip_prefix("[method]")
                    .expect("method prefix checked");
                object_methods_without_gone.insert(format!("{name}.{display}"));
            }
        }
    }
    Ok(Some(Contract {
        slug,
        version,
        world,
        has_imports: !wit_world.imports.is_empty(),
        imports: wit_world
            .imports
            .keys()
            .map(|key| resolve.name_world_key(key))
            .collect(),
        import_functions,
        export_functions,
        async_model,
        nested_calls,
        providers,
        own_package_copy,
        object_methods_without_gone: object_methods_without_gone.into_iter().collect(),
    }))
}

/// Characters that are Unicode Default_Ignorable_Code_Point or general category Cf
/// (DerivedCoreProperties and DerivedGeneralCategory of Unicode 16.0), the Hangul
/// fillers and the line and paragraph separators, as sorted inclusive ranges.
const INVISIBLE: &[(u32, u32)] = &[
    (0xad, 0xad),
    (0x34f, 0x34f),
    (0x600, 0x605),
    (0x61c, 0x61c),
    (0x6dd, 0x6dd),
    (0x70f, 0x70f),
    (0x890, 0x891),
    (0x8e2, 0x8e2),
    (0x115f, 0x1160),
    (0x17b4, 0x17b5),
    (0x180b, 0x180f),
    (0x200b, 0x200f),
    (0x2028, 0x202e),
    (0x2060, 0x206f),
    (0x3164, 0x3164),
    (0xfe00, 0xfe0f),
    (0xfeff, 0xfeff),
    (0xffa0, 0xffa0),
    (0xfff0, 0xfffb),
    (0x110bd, 0x110bd),
    (0x110cd, 0x110cd),
    (0x13430, 0x1343f),
    (0x1bca0, 0x1bca3),
    (0x1d173, 0x1d17a),
    (0xe0000, 0xe0fff),
];

pub(crate) fn is_invisible(c: char) -> bool {
    let c = c as u32;
    INVISIBLE.iter().any(|&(lo, hi)| (lo..=hi).contains(&c))
}

/// Write every control character other than `\n`, and every invisible character
/// (default-ignorable, format, Hangul filler, line or paragraph separator) of `message`
/// in its escaped form (TECHNICAL 4).
fn escape_message(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    for c in message.chars() {
        if c == '\n' {
            out.push(c);
        } else if c.is_control() {
            out.extend(c.escape_debug());
        } else if is_invisible(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

/// Make wit-parser's rendered message exact for a person (TECHNICAL 4): its
/// `EscapeUnicode(EscapeIterInner('\u{..}'))` debug text becomes the escaped char,
/// and the byte column of its `path:line:col` location becomes a char column.
/// The source snippet after the location is left as written, except that its caret
/// stands under the character column.
fn fix_message(message: &str, dir: &Path, sources: &BTreeMap<String, Vec<u8>>) -> String {
    const OPEN: &str = "EscapeUnicode(EscapeIterInner('";
    let (head, snippet) = message.split_at(message.find("\n      |").unwrap_or(message.len()));
    let mut text = String::with_capacity(message.len());
    let mut rest = head;
    while let Some(at) = rest.find(OPEN) {
        text.push_str(&rest[..at]);
        let inner = &rest[at + OPEN.len()..];
        match inner.find("'))") {
            Some(end) => {
                text.push_str(&inner[..end]);
                rest = &inner[end + 3..];
            }
            None => {
                rest = &rest[at..];
                break;
            }
        }
    }
    text.push_str(rest);
    for (file, bytes) in sources {
        let path = format!("{}:", dir.join(file).to_string_lossy());
        let Some(at) = text.find(&path).map(|at| at + path.len()) else {
            continue;
        };
        if let Some((len, location)) = char_column(&text[at..], bytes) {
            text.replace_range(at..at + len, &location);
        }
    }
    text + &fix_caret(snippet)
}

/// The snippet's marker line (`      | <spaces>^`) has wit-parser's byte offset as leading
/// spaces; make it the number of characters of the source line as shown (escaped).
fn fix_caret(snippet: &str) -> String {
    let mut lines: Vec<String> = snippet.split('\n').map(str::to_string).collect();
    for i in 1..lines.len() {
        let Some(marker) = lines[i].strip_prefix("      | ") else {
            continue;
        };
        let spaces = marker.len() - marker.trim_start_matches(' ').len();
        let Some((_, source)) = lines[i - 1].split_once(" | ") else {
            continue;
        };
        if !marker[spaces..].starts_with('^') {
            continue;
        }
        let Some(before) = source.get(..spaces) else {
            continue;
        };
        let shown = escape_message(before).chars().count();
        lines[i] = format!("      | {}{}", " ".repeat(shown), &marker[spaces..]);
    }
    lines.join("\n")
}

/// `text` starts with wit-parser's `<line>:<byte column>`: its length and
/// `<line>:<char column>` counted in `source`.
fn char_column(text: &str, source: &[u8]) -> Option<(usize, String)> {
    let (row, rest) = text.split_once(':')?;
    let col = &rest[..rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len())];
    let (line, byte): (usize, usize) = (row.parse().ok()?, col.parse().ok()?);
    let before = std::str::from_utf8(source)
        .ok()?
        .split('\n')
        .nth(line.checked_sub(1)?)?
        .get(..byte.checked_sub(1)?)?;
    Some((
        row.len() + 1 + col.len(),
        format!("{row}:{}", before.chars().count() + 1),
    ))
}

/// Cut `message` at a UTF-8 boundary to at most 2000 bytes, keeping the
/// wit-parser ` --> path:line:col` line (TECHNICAL 4).
fn cap_message(message: &str) -> String {
    fn cut(text: &str, max: usize) -> &str {
        let mut end = max.min(text.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        &text[..end]
    }
    if message.len() <= 2000 {
        return message.to_string();
    }
    let Some(arrow) = message.lines().find(|l| l.contains("--> ")) else {
        return cut(message, 2000).to_string();
    };
    let kept = cut(message, 2000);
    if kept.contains(arrow) {
        return kept.to_string();
    }
    if arrow.len() >= 2000 {
        return cut(arrow, 2000).to_string();
    }
    let head = message.replacen(arrow, "", 1);
    format!("{}\n{arrow}", cut(head.trim_end(), 1999 - arrow.len()))
}

#[cfg(test)]
mod tests {
    use super::{cap_message, escape_message, read};
    use crate::{Rule, Violation};

    fn wit_message(world: &str) -> String {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("wit")).unwrap();
        std::fs::write(dir.path().join("wit/world.wit"), world).unwrap();
        let mut violations: Vec<Violation> = Vec::new();
        let files = vec!["wit/world.wit".to_string()];
        read(dir.path(), &files, &mut violations).unwrap();
        let v = violations.iter().find(|v| v.rule == Rule::Wit).unwrap();
        v.message
            .replace(&dir.path().to_string_lossy().to_string(), "<dir>")
            .replace(r"<dir>\wit", "<dir>/wit")
    }

    #[test]
    fn ac1_s93_wit_column_counts_chars_not_bytes() {
        let m = wit_message("package a:b;\n/* é€ */ bad-token-here\n");
        assert!(m.contains("\n     --> <dir>/wit/world.wit:2:10\n"), "{m}");
    }

    /// S93 outcome 3: the `-->` column counts chars, but the caret under the snippet still
    /// stands at the byte column: after `é€` (5 bytes, 2 chars) it points 3 places right of the
    /// token a person is told about.
    #[test]
    fn regress_s93_caret_under_the_char_column() {
        let m = wit_message("package a:b;\n/* é€ */ bad-token-here\n");
        assert!(m.contains("\n     --> <dir>/wit/world.wit:2:10\n"), "{m}");
        assert!(
            m.contains("    2 | /* é€ */ bad-token-here\n      |          ^"),
            "{m}"
        );
        assert!(!m.contains("      |             ^"), "{m}");
    }

    #[test]
    fn s93_caret_counts_escaped_chars_before_it() {
        // `\u{ad}` is shown as 6 chars: the caret moves past all of them.
        let m = wit_message("package a:b;\n/* \u{ad} */ bad-token-here\n");
        assert!(
            m.contains("    2 | /* \\u{ad} */ bad-token-here\n      |              ^"),
            "{m}"
        );
    }

    #[test]
    fn ac2_s93_wit_message_has_no_rust_debug_text() {
        let m = wit_message("package a:b;\nworld w {\n  import a\u{202e}b: func();\n}\n");
        assert!(m.contains("\\u{202e}"), "{m}");
        assert!(!m.contains("EscapeUnicode"), "{m}");
        assert!(m.contains("codepoint \\u{202e}\n"), "{m}");
    }

    #[test]
    fn ac1_s93_long_line_location_counts_chars() {
        // A line over 500 bytes: wit-parser writes `path:line:col: message`, no snippet.
        let m = wit_message(&format!(
            "package a:b;\n/* {} */ bad\n",
            "\u{e9}".repeat(300)
        ));
        assert!(m.contains("<dir>/wit/world.wit:2:308: expected"), "{m}");
    }

    #[test]
    fn ac2_s93_snippet_keeps_source_as_written() {
        let m = wit_message("package a:b;\nworld w { @ } // EscapeUnicode(EscapeIterInner('x'))\n");
        assert!(
            m.contains("| world w { @ } // EscapeUnicode(EscapeIterInner('x'))"),
            "{m}"
        );
    }

    #[test]
    fn ac3_s93_escape_message_covers_soft_hyphen_mongolian_hangul_filler() {
        assert_eq!(
            escape_message("a\u{ad}b\u{180e}c\u{3164}d"),
            "a\\u{ad}b\\u{180e}c\\u{3164}d"
        );
    }

    /// Adversary S93: the other Hangul fillers (siblings of U+3164), the invisible math
    /// operators, the deprecated format characters, the combining grapheme joiner and the
    /// Khmer inherent vowels are invisible too; a WIT comment on the error line carries them
    /// raw into the snippet of the `wit` message.
    #[test]
    fn adv_s93_wit_message_other_invisible_chars() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("wit")).unwrap();
        let hidden = "\u{115f}\u{1160}\u{ffa0}\u{2061}\u{2062}\u{2063}\u{2064}\u{206a}\u{206f}\u{34f}\u{17b4}\u{17b5}";
        std::fs::write(
            dir.path().join("wit/world.wit"),
            format!("package a:b;\nworld w {{ @ }} // x{hidden}y\n"),
        )
        .unwrap();
        let mut violations: Vec<Violation> = Vec::new();
        read(dir.path(), &["wit/world.wit".to_string()], &mut violations).unwrap();
        let m = &violations
            .iter()
            .find(|v| v.rule == Rule::Wit)
            .unwrap()
            .message;
        let raw: Vec<char> = m.chars().filter(|c| hidden.contains(*c)).collect();
        assert!(
            raw.is_empty(),
            "raw invisible chars in the message: {raw:?}"
        );
    }

    /// Both ends of every range of the set (Unicode 16.0 Default_Ignorable_Code_Point, Cf,
    /// Hangul fillers, U+2028/U+2029) are escaped; the character just outside each is not.
    #[test]
    fn s93_fix1_invisible_table_boundaries() {
        let inside: &[u32] = &[
            0xad, 0x34f, 0x600, 0x605, 0x61c, 0x6dd, 0x70f, 0x890, 0x891, 0x8e2, 0x115f, 0x1160,
            0x17b4, 0x17b5, 0x180b, 0x180f, 0x200b, 0x200f, 0x2028, 0x202e, 0x2060, 0x2065, 0x206f,
            0x3164, 0xfe00, 0xfe0f, 0xfeff, 0xffa0, 0xfff0, 0xfffb, 0x110bd, 0x110cd, 0x13430,
            0x1343f, 0x1bca0, 0x1bca3, 0x1d173, 0x1d17a, 0xe0000, 0xe0fff,
        ];
        let outside: &[u32] = &[
            0xac, 0xae, 0x34e, 0x350, 0x5ff, 0x606, 0x61b, 0x61d, 0x6dc, 0x6de, 0x70e, 0x710,
            0x88f, 0x892, 0x8e1, 0x8e3, 0x115e, 0x1161, 0x17b3, 0x17b6, 0x180a, 0x1810, 0x200a,
            0x2010, 0x2027, 0x202f, 0x205f, 0x2070, 0x3163, 0x3165, 0xfdff, 0xfe10, 0xfefe, 0xff00,
            0xff9f, 0xffa1, 0xffef, 0xfffc, 0x110bc, 0x110be, 0x110cc, 0x110ce, 0x1342f, 0x13440,
            0x1bc9f, 0x1bca4, 0x1d172, 0x1d17b, 0xdffff, 0xe1000,
        ];
        for &u in inside {
            let c = char::from_u32(u).unwrap();
            assert_eq!(
                escape_message(&c.to_string()),
                format!("\\u{{{u:x}}}"),
                "{u:#x}"
            );
        }
        for &u in outside {
            let c = char::from_u32(u).unwrap();
            assert_eq!(escape_message(&c.to_string()), c.to_string(), "{u:#x}");
        }
    }

    #[test]
    fn ac3_s93_visible_text_passes_through() {
        let text = "é€日本 😀 مرحبا";
        assert_eq!(escape_message(text), text);
    }

    #[test]
    fn ac3_s86_long_message_keeps_arrow_and_utf8_boundary() {
        // "x" then two-byte chars: every limit below falls inside a char.
        let tail = format!("x{}", "é".repeat(3000));
        let arrow = "     --> /m/wit/world.wit:4:3";
        let message = format!("{tail}\n{arrow}\n      |\n    4 | @");
        let cut = cap_message(&message);
        assert!((1998..=2000).contains(&cut.len()), "{}", cut.len());
        assert!(cut.starts_with("xé") && cut.contains(arrow), "{cut}");
        assert_eq!(cap_message(&tail), tail[..1999]);
        // An arrow inside the first 2000 bytes keeps wit-parser's order.
        let early = format!("error\n{arrow}\n{tail}");
        let cut = cap_message(&early);
        assert_eq!(cut, early[..1999]);
    }

    #[test]
    fn ac1_s86_escape_message_covers_every_listed_char() {
        // Oracle written by hand, not via escape_debug/escape_unicode.
        let raw = "a\tb\rc\u{1b}d\u{7}e\u{7f}f\u{85}g\n --> /m/w.wit:1:2\n\
                   \u{61c}\u{200e}\u{200f}\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}\
                   \u{2066}\u{2067}\u{2068}\u{2069}é\\";
        let want = "a\\tb\\rc\\u{1b}d\\u{7}e\\u{7f}f\\u{85}g\n --> /m/w.wit:1:2\n\
                    \\u{61c}\\u{200e}\\u{200f}\\u{202a}\\u{202b}\\u{202c}\\u{202d}\\u{202e}\
                    \\u{2066}\\u{2067}\\u{2068}\\u{2069}é\\";
        assert_eq!(escape_message(raw), want);
    }

    #[test]
    fn ac1_s86_fix3_escape_message_covers_invisible_chars() {
        let raw = "a\u{2028}b\u{2029}c\u{200b}\u{200c}\u{200d}\u{2060}\u{feff}\u{e0000}\u{e0041}\u{e007f}\u{1b}é\\\n --> /m/w.wit:1:2";
        let want = "a\\u{2028}b\\u{2029}c\\u{200b}\\u{200c}\\u{200d}\\u{2060}\\u{feff}\\u{e0000}\\u{e0041}\\u{e007f}\\u{1b}é\\\n --> /m/w.wit:1:2";
        assert_eq!(escape_message(raw), want);
    }
}
