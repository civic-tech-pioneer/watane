//! The runtime (TECHNICAL 6): the engine, and compiling a mod with the host's
//! own import check (TECHNICAL 5.3), which runs even when pkg already checked.

pub(crate) mod async_instance;
pub(crate) mod call;
pub(crate) mod json;
pub(crate) mod limits;
mod linker;
pub(crate) mod reader_stream;
pub(crate) mod relay;
use crate::{CallCode, CallError, HostError};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use wasmtime::component::types::{ComponentFunc, ComponentItem, Type};
use wasmtime::component::{Component, InstancePre, TaskGroupId};
use wasmtime::{Config, Engine};
use watane_pkg::Mod;

pub(crate) struct Ctx {
    pub(super) host: std::sync::Weak<crate::Host>,
    wasi: wasmtime_wasi::WasiCtx,
    http: wasmtime_wasi_http::WasiHttpCtx,
    http_hooks: crate::agent::http::HttpHooks,
    table: wasmtime::component::ResourceTable,
    limiter: limits::Limiter,
    stderr: wasmtime_wasi::p2::pipe::MemoryOutputPipe,
    interrupt: Arc<crate::CallInterrupt>,
    /// Wakes moved HTTP bodies when this store ends, including after a trap.
    body_stop: tokio::sync::watch::Sender<bool>,
    /// Synchronous calls without a host import still use a private store and one frame.
    legacy: Option<CallFrame>,
    /// Async calls share the store, but not their authority or transaction.
    pub(super) groups: HashMap<TaskGroupId, CallFrame>,
    /// Set by Wasmtime's hook at each task-group entry, before a host import.
    pub(super) current_group: Arc<Mutex<Option<TaskGroupId>>>,
}
pub(super) struct CallFrame {
    /// Keeps the caller/callee argument allowance until the task returns.
    _inbound: Option<limits::InboundGuard>,
    state: crate::state::Transaction,
    caller: String,
    who: call::Who,
    identity: String,
    outbox: Vec<crate::bus::Emission>,
    outbox_bytes: usize,
    manages: Vec<crate::manage::Effect>,
    timer_effects: Vec<crate::agent::Effect>,
    /// Timer requests may have been committed before the export returns.
    timer_requested: bool,
    /// The firing row is consumed by the first committed segment, even when
    /// the guest rearms the same id and due millisecond before it returns.
    firing_consumed: bool,
    invocation: call::Invocation,
    folder_budget: crate::picked_folder::OperationBudget,
    pub(super) cancel: Arc<crate::CallInterrupt>,
    pub(super) refusal: Arc<Refusal>,
}
impl CallFrame {
    pub(super) fn ensure_active(&self) -> Result<(), CallError> {
        if self.cancel.load() {
            return Err(CallError::new(CallCode::Cancelled, "call was cancelled"));
        }
        let host = self.invocation.chain.host()?;
        let catalog = host.catalog.lock().expect("catalog lock poisoned");
        self.invocation.fence_catalog(&catalog)
    }
}
pub(super) struct Refusal {
    signal: tokio::sync::watch::Sender<Option<CallError>>,
    cancel: Arc<crate::CallInterrupt>,
}
impl Refusal {
    pub(super) fn new(cancel: Arc<crate::CallInterrupt>) -> Arc<Self> {
        let (signal, _) = tokio::sync::watch::channel(None);
        Arc::new(Self { signal, cancel })
    }
    pub(super) fn reject(&self, error: CallError) {
        self.signal.send_modify(|current| {
            if current.is_none() {
                *current = Some(error);
            }
        });
        self.cancel.stop();
    }
    pub(super) fn current(&self) -> Option<CallError> {
        self.signal.borrow().clone()
    }
    pub(super) async fn wait(&self) -> CallError {
        let mut signal = self.signal.subscribe();
        loop {
            if let Some(error) = signal.borrow().clone() {
                return error;
            }
            if signal.changed().await.is_err() {
                return CallError::internal("refusal channel closed");
            }
        }
    }
}
impl Ctx {
    pub(super) fn frame(&self) -> &CallFrame {
        let current = *self.current_group.lock().expect("task group lock poisoned");
        match current {
            Some(id) => self.groups.get(&id).expect("missing task-group call frame"),
            None => self.legacy.as_ref().expect("no active call frame"),
        }
    }
    pub(super) fn frame_mut(&mut self) -> &mut CallFrame {
        let current = *self.current_group.lock().expect("task group lock poisoned");
        match current {
            Some(id) => self
                .groups
                .get_mut(&id)
                .expect("missing task-group call frame"),
            None => self.legacy.as_mut().expect("no active call frame"),
        }
    }
}
#[derive(Clone, Debug)]
struct Function {
    interface: String,
    name: String,
    ty: ComponentFunc,
    docs: Option<String>,
    subscription: bool,
    /// A host-only export (19.1): never a function of `/call` or a tool.
    host_only: bool,
}
pub(crate) struct Compiled {
    pre: InstancePre<Ctx>,
    functions: BTreeMap<String, Function>,
    host_exports: Vec<String>,
    /// Mod-defined resource types exported by this component, before any store is entered.
    resource_exports: Vec<(wasmtime::component::ResourceType, String)>,
    /// Async guests run in one concurrent instance; synchronous guests use a per-call store.
    async_model: bool,
}

/// A resource imported from a host interface has a different abstract Wasmtime
/// type in each compiled component. Match its defining interface and name when
/// checking a caller's import against a provider's export.
fn host_resource_name(
    component: &Component,
    resource: wasmtime::component::ResourceType,
) -> Option<String> {
    let engine = component.engine();
    for (interface_name, item) in component.component_type().imports(engine) {
        if !interface_name.starts_with("watane:host/") {
            continue;
        }
        let ComponentItem::ComponentInstance(interface) = item.ty else {
            continue;
        };
        for (name, item) in interface.exports(engine) {
            // A WIT `use` re-exports the same type from the consuming interface.
            // Its spelling there is not its identity. A mod may import only
            // the consumer interface, so normalize these known aliases even
            // when the defining interface is absent from that component.
            let defining_interface = match (interface_name, name) {
                (
                    "watane:host/claude-session@0.2.0"
                    | "watane:host/claude-code@0.2.0"
                    | "watane:host/claude-code-shell@0.2.0",
                    "session",
                ) => "watane:host/claude-session@0.2.0",
                ("watane:host/agent-tools@0.2.0", "toolset") => "watane:host/agent-tools@0.2.0",
                _ => continue,
            };
            let found = match item.ty {
                ComponentItem::Resource(ty) => ty == resource,
                ComponentItem::Type(Type::Own(ty) | Type::Borrow(ty)) => ty == resource,
                _ => false,
            };
            if found {
                return Some(format!("{defining_interface}.{name}"));
            }
        }
    }
    None
}

fn linked_resource_name(
    component: &Component,
    resource: wasmtime::component::ResourceType,
) -> Option<String> {
    if let Some(name) = host_resource_name(component, resource) {
        return Some(name);
    }
    let engine = component.engine();
    let ty = component.component_type();
    for (interface_name, item) in ty.imports(engine) {
        if !interface_name.starts_with("wasi:http/types@0.3.") {
            continue;
        }
        let ComponentItem::ComponentInstance(interface) = item.ty else {
            continue;
        };
        for (name, item) in interface.exports(engine) {
            let found = match item.ty {
                ComponentItem::Resource(found) => found == resource,
                ComponentItem::Type(Type::Own(found) | Type::Borrow(found)) => found == resource,
                _ => false,
            };
            if found {
                return Some(format!("{interface_name}.{name}"));
            }
        }
    }
    for (interface_name, item) in ty.imports(engine).chain(ty.exports(engine)) {
        if !interface_name.starts_with("mods:") {
            continue;
        }
        let ComponentItem::ComponentInstance(interface) = item.ty else {
            continue;
        };
        for (name, item) in interface.exports(engine) {
            if let ComponentItem::Resource(found) = item.ty
                && found == resource
            {
                return Some(format!("{interface_name}.{name}"));
            }
        }
    }
    None
}

/// A host resource can cross a mod link only as the owned Ok value of a
/// provider's top-level `result<session, E>` (6.6, 19.1). Check the type at
/// admission, before Wasmtime attempts to lower a store-local handle.
fn contains_host_resource(ty: &Type, component: &Component) -> bool {
    match ty {
        Type::Own(resource) | Type::Borrow(resource) => {
            if host_resource_name(component, *resource).is_some() {
                return true;
            }
            linked_resource_name(component, *resource).is_some_and(|name| {
                name.starts_with("wasi:http/types@0.3.")
                    && (matches!(ty, Type::Borrow(_))
                        || !name.ends_with(".request") && !name.ends_with(".response"))
            })
        }
        Type::List(list) => contains_host_resource(&list.ty(), component),
        Type::Map(map) => {
            contains_host_resource(&map.key(), component)
                || contains_host_resource(&map.value(), component)
        }
        Type::Record(record) => record
            .fields()
            .any(|field| contains_host_resource(&field.ty, component)),
        Type::Tuple(tuple) => tuple
            .types()
            .any(|field| contains_host_resource(&field, component)),
        Type::Variant(variant) => variant.cases().any(|case| {
            case.ty
                .is_some_and(|field| contains_host_resource(&field, component))
        }),
        Type::Option(option) => contains_host_resource(&option.ty(), component),
        Type::Result(result) => {
            result
                .ok()
                .is_some_and(|field| contains_host_resource(&field, component))
                || result
                    .err()
                    .is_some_and(|field| contains_host_resource(&field, component))
        }
        Type::Future(future) => future
            .ty()
            .is_some_and(|field| contains_host_resource(&field, component)),
        Type::Stream(stream) => stream
            .ty()
            .is_some_and(|field| contains_host_resource(&field, component)),
        Type::FixedLengthList(list) => contains_host_resource(&list.ty(), component),
        _ => false,
    }
}

fn linked_session_result(ty: &Type, component: &Component) -> bool {
    let Type::Result(result) = ty else {
        return false;
    };
    let Some(Type::Own(resource)) = result.ok() else {
        return false;
    };
    host_resource_name(component, resource).as_deref()
        == Some("watane:host/claude-session@0.2.0.session")
        && !result
            .err()
            .is_some_and(|error| contains_host_resource(&error, component))
}
/// The additive C-session handoff carries only the host session and its host-generated
/// opaque identity. Other wrappers and all resource parameters remain forbidden.
fn linked_identified_session_result(ty: &Type, component: &Component) -> bool {
    let Type::Result(result) = ty else {
        return false;
    };
    let Some(Type::Record(record)) = result.ok() else {
        return false;
    };
    let fields: Vec<_> = record.fields().collect();
    fields.len() == 2
        && fields[0].name == "session"
        && matches!(fields[0].ty, Type::Own(resource)
            if host_resource_name(component, resource).as_deref()
                == Some("watane:host/claude-session@0.2.0.session"))
        && fields[1].name == "identity"
        && matches!(fields[1].ty, Type::String)
        && !result
            .err()
            .is_some_and(|error| contains_host_resource(&error, component))
}

fn linked_resource_shape_is_valid(
    expected: &ComponentFunc,
    actual: &ComponentFunc,
    caller: &Component,
    provider: &Component,
) -> bool {
    if expected
        .params()
        .any(|(_, ty)| contains_host_resource(&ty, caller))
        || actual
            .params()
            .any(|(_, ty)| contains_host_resource(&ty, provider))
    {
        return false;
    }
    let expected_results: Vec<_> = expected.results().collect();
    let actual_results: Vec<_> = actual.results().collect();
    let has_resource = expected_results
        .iter()
        .any(|ty| contains_host_resource(ty, caller))
        || actual_results
            .iter()
            .any(|ty| contains_host_resource(ty, provider));
    !has_resource
        || (expected_results.len() == 1
            && actual_results.len() == 1
            && ((linked_session_result(&expected_results[0], caller)
                && linked_session_result(&actual_results[0], provider))
                || (linked_identified_session_result(&expected_results[0], caller)
                    && linked_identified_session_result(&actual_results[0], provider))))
}

/// A relay cannot copy store-bound async handles alongside a mod object.
fn object_link_has_store_values(function: &ComponentFunc, component: &Component) -> bool {
    fn shape(ty: &Type, component: &Component) -> (bool, bool) {
        match ty {
            Type::Own(resource) | Type::Borrow(resource) => {
                (host_resource_name(component, *resource).is_none(), false)
            }
            Type::Future(value) => {
                let (object, _) = value
                    .ty()
                    .map(|ty| shape(&ty, component))
                    .unwrap_or_default();
                (object, true)
            }
            Type::Stream(value) => {
                let (object, _) = value
                    .ty()
                    .map(|ty| shape(&ty, component))
                    .unwrap_or_default();
                (object, true)
            }
            Type::ErrorContext => (false, true),
            Type::List(value) => shape(&value.ty(), component),
            Type::FixedLengthList(value) => shape(&value.ty(), component),
            Type::Option(value) => shape(&value.ty(), component),
            Type::Map(value) => merge(
                shape(&value.key(), component),
                shape(&value.value(), component),
            ),
            Type::Record(value) => value.fields().fold((false, false), |sum, field| {
                merge(sum, shape(&field.ty, component))
            }),
            Type::Tuple(value) => value
                .types()
                .fold((false, false), |sum, ty| merge(sum, shape(&ty, component))),
            Type::Variant(value) => value
                .cases()
                .filter_map(|case| case.ty)
                .fold((false, false), |sum, ty| merge(sum, shape(&ty, component))),
            Type::Result(value) => value
                .ok()
                .into_iter()
                .chain(value.err())
                .fold((false, false), |sum, ty| merge(sum, shape(&ty, component))),
            _ => (false, false),
        }
    }
    fn merge(a: (bool, bool), b: (bool, bool)) -> (bool, bool) {
        (a.0 || b.0, a.1 || b.1)
    }
    let shape = function
        .params()
        .map(|(_, ty)| ty)
        .chain(function.results())
        .fold((false, false), |sum, ty| merge(sum, shape(&ty, component)));
    shape.0 && shape.1
}

fn linked_resource_methods_match(
    caller: &Component,
    provider: &Component,
    resource_name: &str,
    visited: &std::collections::BTreeSet<String>,
    link_interface: Option<&str>,
) -> bool {
    let Some((interface_name, name)) = resource_name.rsplit_once('.') else {
        return false;
    };
    let methods = |component: &Component| {
        let engine = component.engine();
        component
            .component_type()
            .imports(engine)
            .chain(component.component_type().exports(engine))
            .find_map(|(id, item)| {
                if id != interface_name {
                    return None;
                }
                let ComponentItem::ComponentInstance(interface) = item.ty else {
                    return None;
                };
                Some(
                    interface
                        .exports(engine)
                        .filter_map(|(method, item)| {
                            let ComponentItem::ComponentFunc(func) = item.ty else {
                                return None;
                            };
                            let belongs = ["[method]", "[static]", "[constructor]"]
                                .iter()
                                .any(|kind| method.starts_with(&format!("{kind}{name}.")))
                                || method == format!("[constructor]{name}");
                            belongs.then(|| (method.to_string(), func))
                        })
                        .collect::<BTreeMap<_, _>>(),
                )
            })
    };
    let (Some(left), Some(right)) = (methods(caller), methods(provider)) else {
        return false;
    };
    let mut visited = visited.clone();
    visited.insert(resource_name.to_owned());
    left.iter().all(|(name, a)| {
        right.get(name).is_some_and(|b| {
            a.async_() == b.async_()
                && a.params().len() == b.params().len()
                && a.results().len() == b.results().len()
                && a.params().zip(b.params()).all(|((an, at), (bn, bt))| {
                    an == bn
                        && linked_type_matches_inner(
                            &at,
                            &bt,
                            caller,
                            provider,
                            &visited,
                            link_interface,
                        )
                })
                && a.results().zip(b.results()).all(|(at, bt)| {
                    linked_type_matches_inner(&at, &bt, caller, provider, &visited, link_interface)
                })
        })
    })
}

#[cfg(test)]
fn linked_type_matches(a: &Type, b: &Type, caller: &Component, provider: &Component) -> bool {
    linked_type_matches_inner(a, b, caller, provider, &Default::default(), None)
}

fn linked_type_matches_for_link(
    a: &Type,
    b: &Type,
    caller: &Component,
    provider: &Component,
    interface: &str,
) -> bool {
    linked_type_matches_inner(a, b, caller, provider, &Default::default(), Some(interface))
}

fn linked_type_matches_inner(
    a: &Type,
    b: &Type,
    caller: &Component,
    provider: &Component,
    visited: &std::collections::BTreeSet<String>,
    link_interface: Option<&str>,
) -> bool {
    let same_resource = |a, b| {
        let left = linked_resource_name(caller, a);
        left.as_ref().is_some_and(|name| {
            Some(name) == linked_resource_name(provider, b).as_ref()
                && (link_interface != name.rsplit_once('.').map(|(interface, _)| interface)
                    || visited.contains(name)
                    || linked_resource_methods_match(
                        caller,
                        provider,
                        name,
                        visited,
                        link_interface,
                    ))
        })
    };
    let same_optional = |a: Option<Type>, b: Option<Type>| match (a, b) {
        (Some(a), Some(b)) => {
            linked_type_matches_inner(&a, &b, caller, provider, visited, link_interface)
        }
        (None, None) => true,
        _ => false,
    };
    match (a, b) {
        (Type::Own(a), Type::Own(b)) | (Type::Borrow(a), Type::Borrow(b)) => same_resource(*a, *b),
        (Type::List(a), Type::List(b)) => {
            linked_type_matches_inner(&a.ty(), &b.ty(), caller, provider, visited, link_interface)
        }
        (Type::Map(a), Type::Map(b)) => {
            linked_type_matches_inner(
                &a.key(),
                &b.key(),
                caller,
                provider,
                visited,
                link_interface,
            ) && linked_type_matches_inner(
                &a.value(),
                &b.value(),
                caller,
                provider,
                visited,
                link_interface,
            )
        }
        (Type::Record(a), Type::Record(b)) => {
            a.fields().len() == b.fields().len()
                && a.fields().zip(b.fields()).all(|(a, b)| {
                    a.name == b.name
                        && linked_type_matches_inner(
                            &a.ty,
                            &b.ty,
                            caller,
                            provider,
                            visited,
                            link_interface,
                        )
                })
        }
        (Type::Tuple(a), Type::Tuple(b)) => {
            a.types().len() == b.types().len()
                && a.types().zip(b.types()).all(|(a, b)| {
                    linked_type_matches_inner(&a, &b, caller, provider, visited, link_interface)
                })
        }
        (Type::Variant(a), Type::Variant(b)) => {
            a.cases().len() == b.cases().len()
                && a.cases()
                    .zip(b.cases())
                    .all(|(a, b)| a.name == b.name && same_optional(a.ty, b.ty))
        }
        (Type::Option(a), Type::Option(b)) => {
            linked_type_matches_inner(&a.ty(), &b.ty(), caller, provider, visited, link_interface)
        }
        (Type::Result(a), Type::Result(b)) => {
            same_optional(a.ok(), b.ok()) && same_optional(a.err(), b.err())
        }
        (Type::Future(a), Type::Future(b)) => same_optional(a.ty(), b.ty()),
        (Type::Stream(a), Type::Stream(b)) => same_optional(a.ty(), b.ty()),
        (Type::FixedLengthList(a), Type::FixedLengthList(b)) => {
            a.len() == b.len()
                && linked_type_matches_inner(
                    &a.ty(),
                    &b.ty(),
                    caller,
                    provider,
                    visited,
                    link_interface,
                )
        }
        _ => a == b,
    }
}

#[cfg(test)]
fn linked_resource_declaration_matches(
    expected: &ComponentItem,
    actual: &ComponentItem,
    caller: &Component,
    provider: &Component,
) -> bool {
    linked_resource_declaration_matches_inner(expected, actual, caller, provider, None)
}

fn linked_resource_declaration_matches_inner(
    expected: &ComponentItem,
    actual: &ComponentItem,
    caller: &Component,
    provider: &Component,
    link_interface: Option<&str>,
) -> bool {
    match (expected, actual) {
        (ComponentItem::Resource(a), ComponentItem::Resource(b)) => linked_type_matches_inner(
            &Type::Own(*a),
            &Type::Own(*b),
            caller,
            provider,
            &Default::default(),
            link_interface,
        ),
        (ComponentItem::Type(a), ComponentItem::Type(b))
            if matches!(a, Type::Own(_) | Type::Borrow(_)) =>
        {
            linked_type_matches_inner(a, b, caller, provider, &Default::default(), link_interface)
        }
        _ => false,
    }
}
impl std::fmt::Debug for Compiled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Compiled")
            .field("functions", &self.functions)
            .finish_non_exhaustive()
    }
}
pub(crate) fn engine() -> Result<Engine, HostError> {
    let mut config = Config::new();
    config
        .epoch_interruption(true)
        .wasm_component_model(true)
        .wasm_component_model_async(true)
        .concurrency_support(true)
        // ResourceLimiter does not cover shared linear memories.
        .wasm_threads(false)
        .max_wasm_stack(1 << 20);
    Engine::new(&config).map_err(|e| HostError::Internal(e.to_string()))
}
const REFUSAL_CASES: [&str; 17] = [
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

fn has_refusal_code(ty: &Type) -> bool {
    matches!(ty, Type::Enum(cases) if cases.names().eq(REFUSAL_CASES))
}

/// Dynamic linker callbacks accept the component's declared result type.
/// Reject a local 0.2.0 WIT copy that cannot encode every host refusal before
/// any call reaches a callback.
fn check_refusal_shapes(engine: &Engine, component: &Component) -> Result<(), String> {
    for (interface_name, import) in component.component_type().imports(engine) {
        if !interface_name.starts_with("watane:host/")
            || !interface_name.ends_with("@0.2.0")
            || interface_name == "watane:host/refusal@0.2.0"
        {
            continue;
        }
        let ComponentItem::ComponentInstance(instance) = import.ty else {
            return Err(format!("{interface_name} is not an interface"));
        };
        for (function_name, export) in instance.exports(engine) {
            let ComponentItem::ComponentFunc(function) = export.ty else {
                continue;
            };
            if interface_name == "watane:host/caller@0.2.0"
                && matches!(function_name, "cancelled" | "on-cancel")
            {
                continue;
            }
            let mut results = function.results();
            let Some(Type::Result(result)) = results.next() else {
                return Err(format!(
                    "{interface_name}.{function_name} lacks a refusal result"
                ));
            };
            if results.next().is_some() {
                return Err(format!(
                    "{interface_name}.{function_name} has extra results"
                ));
            }
            let Some(error_ty) = result.err() else {
                return Err(format!(
                    "{interface_name}.{function_name} lacks a refusal error"
                ));
            };
            let direct = matches!(
                (interface_name, function_name),
                ("watane:host/caller@0.2.0", _)
                    | ("watane:host/env@0.2.0", _)
                    | ("watane:host/host-info@0.2.0", _)
                    | ("watane:host/timers@0.2.0", "cancel" | "firing-origin")
                    | ("watane:host/manage@0.2.0", "mods" | "request")
            );
            let case_name = if interface_name == "watane:host/identity-sign@0.2.0" {
                "host-refused"
            } else {
                "refused"
            };
            let matches = if direct {
                has_refusal_code(&error_ty)
            } else if let Type::Variant(variant) = error_ty {
                variant.cases().any(|case| {
                    case.name == case_name && case.ty.as_ref().is_some_and(has_refusal_code)
                })
            } else {
                false
            };
            if !matches {
                return Err(format!(
                    "{interface_name}.{function_name} has a noncanonical refusal error"
                ));
            }
        }
    }
    Ok(())
}
fn async_import(name: &str) -> bool {
    (name.starts_with("wasi:") && name.ends_with("@0.3.0"))
        || (name.starts_with("wasi:http/")
            && name
                .rsplit_once('@')
                .is_some_and(|(_, version)| version.starts_with("0.3.")))
        || (name.starts_with("watane:host/") && name.ends_with("@0.2.0"))
}

fn reject_legacy_host_names(engine: &Engine, component: &Component) -> Result<(), String> {
    let ty = component.component_type();
    for (name, _) in ty.imports(engine).chain(ty.exports(engine)) {
        if name.starts_with("watane:host/") && name.ends_with("@0.1.0") {
            return Err(format!("{name} is not accepted; move to watane:host@0.2.0"));
        }
    }
    Ok(())
}

fn p3_base_wasi(name: &str) -> bool {
    matches!(
        name,
        "wasi:cli/environment@0.3.0"
            | "wasi:cli/exit@0.3.0"
            | "wasi:cli/stderr@0.3.0"
            | "wasi:cli/stdin@0.3.0"
            | "wasi:cli/stdout@0.3.0"
            | "wasi:cli/terminal-input@0.3.0"
            | "wasi:cli/terminal-output@0.3.0"
            | "wasi:cli/terminal-stderr@0.3.0"
            | "wasi:cli/terminal-stdin@0.3.0"
            | "wasi:cli/terminal-stdout@0.3.0"
            | "wasi:cli/types@0.3.0"
            | "wasi:clocks/monotonic-clock@0.3.0"
            | "wasi:clocks/system-clock@0.3.0"
            | "wasi:clocks/types@0.3.0"
            | "wasi:random/random@0.3.0"
            | "wasi:random/insecure@0.3.0"
            | "wasi:random/insecure-seed@0.3.0"
    )
}

pub(crate) fn compile(engine: &Engine, m: &Mod) -> Result<Option<Arc<Compiled>>, HostError> {
    let invalid = |reason: String| HostError::InvalidMod {
        input: m.dir().display().to_string(),
        reason,
    };
    m.check_component().map_err(|e| invalid(e.to_string()))?;
    let Some(path) = m.logic() else {
        return Ok(None);
    };
    let component = Component::from_file(engine, path).map_err(|e| invalid(format!("{e:#}")))?;
    check_refusal_shapes(engine, &component).map_err(invalid)?;
    reject_legacy_host_names(engine, &component).map_err(invalid)?;
    let ty = component.component_type();
    // Independently check the compiled names at the host's security boundary.
    for (name, item) in ty.imports(engine) {
        let base = name
            .parse::<watane_pkg::InterfaceName>()
            .ok()
            .is_some_and(|n| {
                n.namespace() == "wasi"
                    && matches!(
                        n.package(),
                        "cli" | "clocks" | "filesystem" | "io" | "random" | "sockets"
                    )
                    && n.version().major == 0
                    && n.version().minor == 2
            });
        // The base interfaces of pkg TECHNICAL 4.5 are checked independently
        // at the host's security boundary.
        let p3_base = p3_base_wasi(name);
        let p3_http =
            matches!(name, "wasi:http/client@0.3.0" | "wasi:http/types@0.3.0") && m.world().http;
        let allowed = base
            || p3_base
            || p3_http
            || name == "watane:host/caller@0.2.0"
            || (name == "watane:host/refusal@0.2.0"
                && matches!(&item.ty, ComponentItem::ComponentInstance(instance) if instance.exports(engine).all(|(_, export)| !matches!(export.ty, ComponentItem::ComponentFunc(_)))))
            || (name == "watane:host/timers@0.2.0")
            || (name == "watane:host/host-info@0.2.0")
            || (name == "watane:host/reader-stream@0.2.0")
            || (name == "watane:host/manage@0.2.0" && m.world().manage)
            || (name == "watane:host/state@0.2.0" && m.world().storage)
            || (matches!(name, "watane:host/followed-keys@0.2.0")
                && m.grants().contains(&watane_pkg::Grant::FollowedKeys))
            || (matches!(name, "watane:host/followed-read@0.2.0")
                && m.grants().contains(&watane_pkg::Grant::FollowedRead))
            || (name == "watane:host/env@0.2.0"
                && m.grants()
                    .iter()
                    .any(|g| matches!(g, watane_pkg::Grant::Env { .. })))
            || (matches!(name, "watane:host/picked-folder@0.2.0")
                && m.grants().contains(&watane_pkg::Grant::PickedFolder))
            || (matches!(name, "watane:host/identity-sign@0.2.0")
                && m.grants().contains(&watane_pkg::Grant::IdentitySign))
            || (linker::AGENT_IMPORTS_V2.contains(&name)
                && (name != "watane:host/accounts@0.2.0" || m.world().http)
                && (name != "watane:host/agent-access@0.2.0" || m.slug().as_str() == "agent")
                && (name != "watane:host/claude-code@0.2.0"
                    || m.grants().contains(&watane_pkg::Grant::ClaudeCode))
                && (name != "watane:host/claude-code-shell@0.2.0"
                    || m.grants().contains(&watane_pkg::Grant::ClaudeCodeShell)))
            || m.world()
                .events
                .iter()
                .chain(&m.world().calls)
                .any(|n| n.to_string() == name);
        if !allowed || !matches!(item.ty, ComponentItem::ComponentInstance(_)) {
            return Err(invalid(format!("undeclared component import {name}")));
        }
    }
    for (name, _) in ty.exports(engine) {
        if !m
            .world()
            .exports
            .iter()
            .chain(&m.world().subscriptions)
            .chain(&m.world().host_exports)
            .any(|n| n.to_string() == name)
        {
            return Err(invalid(format!("undeclared component export {name}")));
        }
    }
    let mut docs = BTreeMap::new();
    let mut resolve = wit_parser::Resolve::default();
    resolve
        .push_dir(m.dir().join("wit"))
        .map_err(|e| invalid(e.to_string()))?;
    // pkg owns world interpretation; this reader extracts only doc comments.
    for (_, interface) in resolve.interfaces.iter() {
        let Some(package) = interface.package else {
            continue;
        };
        let Some(name) = &interface.name else {
            continue;
        };
        let package = &resolve.packages[package].name;
        let full = format!(
            "{}:{}/{}@{}",
            package.namespace,
            package.name,
            name,
            package
                .version
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default()
        );
        for (name, function) in &interface.functions {
            docs.insert(
                (full.clone(), name.clone()),
                function
                    .docs
                    .contents
                    .clone()
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty()),
            );
        }
    }
    let mut functions = BTreeMap::new();
    for interface in m.world().exports.iter().chain(&m.world().subscriptions) {
        let Some(item) = ty.get_export(engine, &interface.to_string()) else {
            return Err(invalid(format!("missing export {interface}")));
        };
        let ComponentItem::ComponentInstance(instance) = item.ty else {
            return Err(invalid(format!("export {interface} is not an interface")));
        };
        for (name, item) in instance.exports(engine) {
            if let ComponentItem::ComponentFunc(ty) = item.ty {
                functions.insert(
                    if m.world().subscriptions.contains(interface) {
                        format!("{interface}.{name}")
                    } else {
                        format!("{}.{name}", interface.interface())
                    },
                    Function {
                        subscription: m.world().subscriptions.contains(interface),
                        host_only: false,
                        interface: interface.to_string(),
                        name: name.into(),
                        ty,
                        docs: docs
                            .get(&(interface.to_string(), name.into()))
                            .cloned()
                            .flatten(),
                    },
                );
            }
        }
    }
    for interface in &m.world().host_exports {
        let Some(item) = ty.get_export(engine, &interface.to_string()) else {
            return Err(invalid(format!("missing export {interface}")));
        };
        let ComponentItem::ComponentInstance(instance) = item.ty else {
            return Err(invalid(format!("export {interface} is not an interface")));
        };
        for (name, item) in instance.exports(engine) {
            if let ComponentItem::ComponentFunc(ty) = item.ty {
                functions.insert(
                    format!("{interface}.{name}"),
                    Function {
                        subscription: false,
                        host_only: true,
                        interface: interface.to_string(),
                        name: name.into(),
                        ty,
                        docs: None,
                    },
                );
            }
        }
    }
    let host_exports = m
        .world()
        .host_exports
        .iter()
        .map(ToString::to_string)
        .collect();
    let async_model = ty.imports(engine).any(|(name, _)| async_import(name))
        || functions.values().any(|f| f.ty.async_());
    let async_outlet = m.world().events.iter().any(|outlet| {
        ty.get_import(engine, &outlet.to_string())
            .and_then(|item| match item.ty {
                ComponentItem::ComponentInstance(instance) => Some(instance),
                _ => None,
            })
            .is_some_and(|instance| {
                instance.exports(engine).any(|(_, item)| {
                    matches!(item.ty, ComponentItem::ComponentFunc(function) if function.async_())
                })
            })
    });
    if async_model && (!m.world().calls.is_empty() || async_outlet) {
        if let Some((name, _)) = functions.iter().find(|(_, function)| {
            !function.ty.async_()
                && !(function.interface == "watane:workflow/workflow@0.1.0"
                    && function.name == "status")
        }) {
            return Err(invalid(format!(
                "0.2.0 {} has synchronous callable export {name}",
                if m.world().calls.is_empty() {
                    "async-outlet importer"
                } else {
                    "nested-call importer"
                }
            )));
        }
        for interface in &m.world().calls {
            let Some(item) = ty.get_import(engine, &interface.to_string()) else {
                return Err(invalid(format!("missing nested-call import {interface}")));
            };
            let ComponentItem::ComponentInstance(instance) = item.ty else {
                return Err(invalid(format!(
                    "nested-call import {interface} is not an interface"
                )));
            };
            if instance.exports(engine).any(|(name, item)| {
                matches!(item.ty, ComponentItem::ComponentFunc(ref function)
                    if !function.async_()
                        && !(interface.to_string() == "watane:workflow/workflow@0.1.0"
                            && name == "status"))
            }) {
                return Err(invalid(format!(
                    "0.2.0 nested-call import {interface} has a synchronous function"
                )));
            }
        }
    }
    let pre = linker::linker(engine, &component, m, async_model)
        .and_then(|l| l.instantiate_pre(&component))
        .map_err(|e| invalid(format!("{e:#}")))?;
    let resource_exports = component
        .component_type()
        .exports(engine)
        .filter_map(|(interface_name, item)| match item.ty {
            ComponentItem::ComponentInstance(interface) if interface_name.starts_with("mods:") => {
                Some(
                    interface
                        .exports(engine)
                        .filter_map(move |(name, item)| match item.ty {
                            ComponentItem::Resource(ty) => {
                                Some((ty, format!("{interface_name}.{name}")))
                            }
                            _ => None,
                        })
                        .collect::<Vec<_>>(),
                )
            }
            _ => None,
        })
        .flatten()
        .collect();
    Ok(Some(Arc::new(Compiled {
        pre,
        functions,
        host_exports,
        resource_exports,
        async_model,
    })))
}
impl Compiled {
    pub(crate) fn async_model(&self) -> bool {
        self.async_model
    }

    /// Compare the compiled caller import with the selected provider export (5.3).
    /// Their WIT files may disagree even when their interface versions match.
    pub(crate) fn incompatible_call_export(
        &self,
        import: &str,
        provider: &Self,
        export: &str,
    ) -> Option<String> {
        incompatible_link_export_components(
            self.pre.component(),
            import,
            provider.pre.component(),
            export,
            true,
        )
    }

    /// Compare the provider's compiled outlet import with the subscriber's export.
    pub(crate) fn incompatible_subscription_export(
        &self,
        outlet: &str,
        subscriber: &Self,
        subscription: &str,
    ) -> Option<String> {
        incompatible_link_export_components(
            self.pre.component(),
            outlet,
            subscriber.pre.component(),
            subscription,
            false,
        )
    }
}

#[cfg(test)]
fn incompatible_call_export_components(
    caller_component: &Component,
    import: &str,
    provider_component: &Component,
    export: &str,
) -> Option<String> {
    incompatible_link_export_components(caller_component, import, provider_component, export, true)
}

fn incompatible_link_export_components(
    caller_component: &Component,
    import: &str,
    provider_component: &Component,
    export: &str,
    require_async: bool,
) -> Option<String> {
    let engine = caller_component.engine();
    let Some(ComponentItem::ComponentInstance(caller_interface)) = caller_component
        .component_type()
        .get_import(engine, import)
        .map(|item| item.ty)
    else {
        return Some(format!("caller import {import} is not an interface"));
    };
    let Some(ComponentItem::ComponentInstance(provider_interface)) = provider_component
        .component_type()
        .get_export(engine, export)
        .map(|item| item.ty)
    else {
        return Some(format!("provider export {export} is not an interface"));
    };
    // Call links must satisfy the caller's imports. A subscription instead
    // checks only the subscriber's exports: a newer outlet may add a function.
    let (expected_interface, actual_interface, expected_component, actual_component) =
        if require_async {
            (
                &caller_interface,
                &provider_interface,
                caller_component,
                provider_component,
            )
        } else {
            (
                &provider_interface,
                &caller_interface,
                provider_component,
                caller_component,
            )
        };
    let type_mismatch = |name: &str| {
        if require_async {
            format!("provider export type mismatch at {export}.{name}")
        } else {
            format!("{export}.{name}: subscription/outlet type mismatch")
        }
    };
    let link_interface = if require_async { import } else { export };
    for (name, item) in expected_interface.exports(engine) {
        let expected = match item.ty {
            ComponentItem::ComponentFunc(expected) => expected,
            ComponentItem::Type(expected) => {
                // A named resource alias is a type declaration, not a
                // function. Compare it as well as uses in signatures.
                if matches!(expected, Type::Own(_) | Type::Borrow(_)) {
                    let Some(actual) = actual_interface
                        .get_export(engine, name)
                        .map(|item| item.ty)
                    else {
                        return Some(type_mismatch(name));
                    };
                    if !linked_resource_declaration_matches_inner(
                        &ComponentItem::Type(expected),
                        &actual,
                        expected_component,
                        actual_component,
                        Some(link_interface),
                    ) {
                        return Some(type_mismatch(name));
                    }
                }
                continue;
            }
            ComponentItem::Resource(expected) => {
                let Some(actual) = actual_interface
                    .get_export(engine, name)
                    .map(|item| item.ty)
                else {
                    return Some(type_mismatch(name));
                };
                if !linked_resource_declaration_matches_inner(
                    &ComponentItem::Resource(expected),
                    &actual,
                    expected_component,
                    actual_component,
                    Some(link_interface),
                ) {
                    return Some(type_mismatch(name));
                }
                continue;
            }
            _ => return Some(format!("caller import {import}.{name} is not a function")),
        };
        let Some(ComponentItem::ComponentFunc(actual)) = actual_interface
            .get_export(engine, name)
            .map(|item| item.ty)
        else {
            return Some(if require_async {
                format!("missing provider export {export}.{name}")
            } else {
                format!("{export}.{name}: subscription has no matching outlet function")
            });
        };
        if require_async
            && !actual.async_()
            && !(import == "watane:workflow/workflow@0.1.0" && name == "status")
        {
            return Some(format!("synchronous provider export {export}.{name}"));
        }
        if !linked_resource_shape_is_valid(&expected, &actual, expected_component, actual_component)
        {
            return Some(format!(
                "{export}.{name}: host resource may cross a link only as a provider result<session,E>"
            ));
        }
        if object_link_has_store_values(&expected, expected_component)
            || object_link_has_store_values(&actual, actual_component)
        {
            return Some(format!(
                "{export}.{name}: a mod object cannot cross a link with a future, stream or error context"
            ));
        }
        if expected.async_() != actual.async_()
            || !expected
                .params()
                .map(|(_, ty)| ty)
                .zip(actual.params().map(|(_, ty)| ty))
                .all(|(expected, actual)| {
                    linked_type_matches_for_link(
                        &expected,
                        &actual,
                        expected_component,
                        actual_component,
                        link_interface,
                    )
                })
            || expected.params().len() != actual.params().len()
            || expected.results().len() != actual.results().len()
            || !expected
                .results()
                .zip(actual.results())
                .all(|(expected, actual)| {
                    linked_type_matches_for_link(
                        &expected,
                        &actual,
                        expected_component,
                        actual_component,
                        link_interface,
                    )
                })
        {
            return Some(if require_async {
                format!("provider export type mismatch at {export}.{name}")
            } else if expected.async_() != actual.async_() {
                format!(
                    "{export}.{name}: subscription {} vs outlet {} ABI",
                    if expected.async_() { "async" } else { "sync" },
                    if actual.async_() { "async" } else { "sync" }
                )
            } else {
                format!("{export}.{name}: subscription/outlet function type mismatch")
            });
        }
    }
    None
}

impl Compiled {
    pub(crate) fn host_exports(&self) -> &[String] {
        &self.host_exports
    }
    /// A function of a host-only export, by `<interface>.<function>` (19.1).
    fn find_host(&self, name: &str) -> Result<&Function, CallError> {
        self.functions
            .get(name)
            .filter(|f| f.host_only)
            .ok_or_else(|| CallError::new(CallCode::NoFunction, format!("no host export {name}")))
    }
    fn find(&self, name: &str, subscription: bool) -> Result<&Function, CallError> {
        if !subscription {
            return self
                .functions
                .get(name)
                .filter(|f| !f.subscription && !f.host_only)
                .ok_or_else(|| {
                    CallError::new(CallCode::NoFunction, format!("no callable function {name}"))
                });
        }
        let mut matches = self.functions.values().filter(|f| {
            !f.host_only
                && f.subscription == subscription
                && (format!("{}.{}", f.interface, f.name) == name
                    || format!(
                        "{}.{}",
                        f.interface
                            .parse::<watane_pkg::InterfaceName>()
                            .expect("checked interface")
                            .interface(),
                        f.name
                    ) == name)
        });
        let found = matches.next();
        if matches.next().is_some() {
            return Err(CallError::new(
                CallCode::NoFunction,
                format!("ambiguous subscription function {name}"),
            ));
        }
        found.ok_or_else(|| {
            CallError::new(CallCode::NoFunction, format!("no callable function {name}"))
        })
    }
    pub(crate) fn subscription_provider(&self, name: &str) -> Result<crate::LocalName, CallError> {
        let f = self.find(name, true)?;
        let interface: watane_pkg::InterfaceName =
            f.interface.parse().map_err(CallError::internal)?;
        crate::LocalName::parse(interface.package()).map_err(CallError::internal)
    }
    pub(crate) fn functions(&self) -> Vec<crate::FunctionInfo> {
        self.functions
            .values()
            .filter(|f| {
                !f.subscription
                    && !f.host_only
                    && f.ty.params().all(|(_, t)| json::callable(&t))
                    && f.ty.results().all(|t| json::page_result(&t))
                    && f.ty.results().all(|t| !json::has_stream_result(&t))
            })
            .map(|f| crate::FunctionInfo {
                interface: f.interface.parse().expect("pkg checked interface"),
                name: f.name.clone(),
                params: f
                    .ty
                    .params()
                    .map(|(n, t)| (n.into(), json::type_text(&t)))
                    .collect(),
                result: f.ty.results().next().map(|t| json::type_text(&t)),
                docs: f.docs.clone(),
            })
            .collect()
    }
    pub(crate) fn schema(&self, function: &str) -> serde_json::Value {
        json::object_schema(self.functions[function].ty.params())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn s603_p3_base_wasi_random_names_are_exact() {
        for name in [
            "wasi:random/random@0.3.0",
            "wasi:random/insecure@0.3.0",
            "wasi:random/insecure-seed@0.3.0",
        ] {
            assert!(super::p3_base_wasi(name), "{name}");
        }
        for name in [
            "wasi:random/other@0.3.0",
            "wasi:random/random@0.3.1",
            "wasi:random/random@1.0.0",
            "wasi:random/insecure@0.3.1",
            "wasi:random/insecure-seed@1.0.0",
        ] {
            assert!(!super::p3_base_wasi(name), "{name}");
        }
    }

    #[test]
    fn compiled_legacy_host_import_and_export_names_are_refused() {
        let engine = super::engine().unwrap();
        let imported = wasmtime::component::Component::new(
            &engine,
            r#"(component (import "watane:host/state@0.1.0" (instance)))"#,
        )
        .unwrap();
        let exported = wasmtime::component::Component::new(
            &engine,
            r#"(component (instance $i) (export "watane:host/timer-sink@0.1.0" (instance $i)))"#,
        )
        .unwrap();
        assert!(
            super::reject_legacy_host_names(&engine, &imported)
                .unwrap_err()
                .contains("watane:host/state@0.1.0 is not accepted; move to watane:host@0.2.0")
        );
        assert!(
            super::reject_legacy_host_names(&engine, &exported)
                .unwrap_err()
                .contains(
                    "watane:host/timer-sink@0.1.0 is not accepted; move to watane:host@0.2.0"
                )
        );
        let current = wasmtime::component::Component::new(
            &engine,
            r#"(component (import "watane:host/state@0.2.0" (instance)))"#,
        )
        .unwrap();
        // S574 r1 C3: a compiled 0.1.0 stream-sink export alone, with no legacy import.
        let sink = wasmtime::component::Component::new(
            &engine,
            r#"(component (instance $i) (export "watane:host/stream-sink@0.1.0" (instance $i)))"#,
        )
        .unwrap();
        assert!(
            super::reject_legacy_host_names(&engine, &sink)
                .unwrap_err()
                .contains(
                    "watane:host/stream-sink@0.1.0 is not accepted; move to watane:host@0.2.0"
                )
        );
        super::reject_legacy_host_names(&engine, &current).unwrap();
    }

    #[test]
    fn s466_subscription_link_keeps_compatible_outlet_growth_and_refuses_async_mismatch() {
        let engine = super::engine().unwrap();
        let comp = |src: &str| wasmtime::component::Component::new(&engine, src).unwrap();
        let provider = |funcs: &str| {
            comp(&format!(
                r#"(component (import "mods:p/changes@0.1.1" (instance {funcs})))"#
            ))
        };
        let subscriber = comp(
            r#"(component
                (core module $m (func (export "a") (param i32)))
                (core instance $c (instantiate $m))
                (alias core export $c "a" (core func $a))
                (type $f (func (param "v" u32)))
                (func $la (type $f) (canon lift (core func $a)))
                (instance $i (export "a" (func $la)))
                (export "mods:p/changes@0.1.0" (instance $i)))"#,
        );
        let check = |p: &wasmtime::component::Component| {
            super::incompatible_link_export_components(
                p,
                "mods:p/changes@0.1.1",
                &subscriber,
                "mods:p/changes@0.1.0",
                false,
            )
        };
        assert_eq!(
            check(&provider(r#"(export "a" (func (param "v" u32)))"#)),
            None
        );
        assert_eq!(
            check(&provider(
                r#"(export "a" (func (param "v" u32))) (export "b" (func (param "v" u32)))"#
            )),
            None,
            "a compatible provider update that adds an event keeps its old subscribers"
        );
        assert_eq!(
            check(&provider(r#"(export "a" (func async (param "v" u32)))"#)),
            Some("mods:p/changes@0.1.0.a: subscription sync vs outlet async ABI".into()),
            "async outlet, sync subscription"
        );
    }

    #[test]
    fn s449_async_model_matches_wasi_http_patch_versions() {
        assert!(super::async_import("wasi:http/client@0.3.0"));
        assert!(super::async_import("wasi:http/types@0.3.1"));
        assert!(super::async_import("wasi:cli/stdout@0.3.0"));
        assert!(super::async_import("watane:host/accounts@0.2.0"));
        assert!(!super::async_import("wasi:http/types@0.2.7"));
        assert!(!super::async_import("wasi:http/types@0.4.0"));
    }

    #[test]
    fn s574_linker_does_not_link_legacy_agent_import() {
        let engine = super::engine().unwrap();
        let component = wasmtime::component::Component::new(
            &engine,
            r#"(component
                (import "watane:host/claude-session@0.1.0"
                    (instance (export "say" (func (param "id" string) (param "text" string)))))
            )"#,
        )
        .unwrap();
        let fixture =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods/counter");
        let m = watane_pkg::Mod::read(&fixture).unwrap();
        for async_model in [false, true] {
            let linker = super::linker::linker(&engine, &component, &m, async_model).unwrap();
            assert!(linker.instantiate_pre(&component).is_err());
        }
    }

    #[test]
    fn s448_r1_link_refuses_wrapped_sessions_and_session_parameters() {
        let engine = super::engine().unwrap();
        let fixture = |name: &str| {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/mods")
                .join(name)
                .join("logic.wasm");
            wasmtime::component::Component::new(&engine, std::fs::read(path).unwrap()).unwrap()
        };
        let provider = fixture("adv448p");
        let consumer = fixture("adv448c");
        let link = "mods:adv448p/api@0.1.0";
        let refusal =
            super::incompatible_call_export_components(&consumer, link, &provider, link).unwrap();
        assert!(
            refusal.contains("host resource may cross a link only as a provider result<session,E>"),
            "{refusal}"
        );
        let wasmtime::component::types::ComponentItem::ComponentInstance(import) = consumer
            .component_type()
            .get_import(&engine, link)
            .unwrap()
            .ty
        else {
            panic!("caller link is not an interface");
        };
        let wasmtime::component::types::ComponentItem::ComponentInstance(export) = provider
            .component_type()
            .get_export(&engine, link)
            .unwrap()
            .ty
        else {
            panic!("provider link is not an interface");
        };
        for (name, allowed) in [
            ("begin", true),
            ("opt", false),
            ("lst", false),
            ("record-case", false),
            ("tuple-case", false),
            ("err-case", false),
            ("take", false),
            ("peek", false),
        ] {
            let wasmtime::component::types::ComponentItem::ComponentFunc(expected) =
                import.get_export(&engine, name).unwrap().ty
            else {
                panic!("caller {name} is not a function");
            };
            let wasmtime::component::types::ComponentItem::ComponentFunc(actual) =
                export.get_export(&engine, name).unwrap().ty
            else {
                panic!("provider {name} is not a function");
            };
            assert_eq!(
                super::linked_resource_shape_is_valid(&expected, &actual, &consumer, &provider),
                allowed,
                "{name}"
            );
        }
    }

    // HOST-F-79 (part): the agent-access import has the async stream ABI.
    // HOST-F-80 (part): identity-sign.sign is async; behavior is checked separately.
    // HOST-F-84 (part): reader-ended has the declared async ABI, not lifecycle behavior.
    // HOST-F-85 (part): write has the declared async ABI, not its bound.
    #[test]
    fn s448_host_f_79_v2_agent_wit_parses() {
        let mut resolve = wit_parser::Resolve::default();
        let package = resolve
            .push_str("host/wit/v0.2.0/host.wit", crate::ASYNC_HOST_WIT)
            .expect("the 0.2.0 host package is valid WIT");
        for name in [
            "claude-types",
            "claude-session",
            "claude-code",
            "claude-code-shell",
            "agent-tools",
            "agent-access",
            "reader-stream",
        ] {
            assert!(
                resolve.packages[package].interfaces.contains_key(name),
                "{name}"
            );
        }
        for (interface, function) in [
            ("identity-sign", "sign"),
            ("agent-access", "ask"),
            ("reader-stream", "write"),
            ("reader-stream", "reader-ended"),
        ] {
            let id = resolve.packages[package].interfaces[interface];
            assert_eq!(
                resolve.interfaces[id].functions[function].kind,
                wit_parser::FunctionKind::AsyncFreestanding,
                "{interface}.{function} must suspend without occupying the instance",
            );
        }
    }

    #[test]
    fn s448_host_f_6_resource_alias_keeps_defining_interface() {
        let engine = super::engine().unwrap();
        let source = r#"(component
                (import "watane:host/claude-code@0.2.0"
                    (instance (export "session" (type $session (sub resource)))))
                (import "watane:host/agent-tools@0.2.0"
                    (instance (export "toolset" (type $toolset (sub resource)))))
            )"#;
        for alias_name in ["claude-code", "claude-code-shell"] {
            let source = source.replace(
                "watane:host/claude-code@",
                &format!("watane:host/{alias_name}@"),
            );
            let component = wasmtime::component::Component::new(&engine, source).unwrap();
            let alias_import = format!("watane:host/{alias_name}@0.2.0");
            let wasmtime::component::types::ComponentItem::ComponentInstance(alias) = component
                .component_type()
                .get_import(&engine, &alias_import)
                .unwrap()
                .ty
            else {
                panic!("{alias_name} import is an instance")
            };
            let wasmtime::component::types::ComponentItem::Resource(session) =
                alias.get_export(&engine, "session").unwrap().ty
            else {
                panic!("session is a resource")
            };
            assert_eq!(
                super::host_resource_name(&component, session).as_deref(),
                Some("watane:host/claude-session@0.2.0.session"),
                "the {alias_name} use site must not rename session",
            );
        }
    }

    #[test]
    fn s447_host_f_6_link_types_match_host_resources_by_wit_name() {
        use wasmtime::component::types::ComponentItem;
        let engine = super::engine().unwrap();
        let source = r#"
            (component
                (import "watane:host/claude-session@0.2.0"
                    (instance $session-host
                        (export "session" (type $session (sub resource)))))
                (import "watane:host/agent-tools@0.2.0"
                    (instance $tool-host
                        (export "toolset" (type $toolset (sub resource)))))
                (alias export $session-host "session" (type $session))
                (alias export $tool-host "toolset" (type $toolset))
                (import "mods:resource/api@0.1.0"
                    (instance $api
                        (export "session" (type $s (eq $session)))
                        (export "pass" (func (param "handles" (list (own $s)))))))
            )
        "#;
        let a = wasmtime::component::Component::new(&engine, source).unwrap();
        let b = wasmtime::component::Component::new(&engine, source).unwrap();
        let provider_source = r#"
            (component
                (import "watane:host/claude-session@0.2.0"
                    (instance $session-host
                        (export "session" (type $session (sub resource)))))
                (import "watane:host/agent-tools@0.2.0"
                    (instance $tool-host
                        (export "toolset" (type $toolset (sub resource)))))
                (alias export $session-host "session" (type $session))
                (alias export $tool-host "toolset" (type $toolset))
                (core module $module
                    (memory (export "memory") 1)
                    (func (export "pass") (param i32 i32))
                    (func (export "realloc") (param i32 i32 i32 i32) (result i32) i32.const 0))
                (core instance $core (instantiate $module))
                (alias core export $core "memory" (core memory $memory))
                (alias core export $core "pass" (core func $pass))
                (alias core export $core "realloc" (core func $realloc))
                (type $f (func (param "handles" (list (own $session)))))
                (func $lifted (type $f)
                    (canon lift (core func $pass) (memory $memory) (realloc $realloc)))
                (instance $api
                    (export "session" (type $session))
                    (export "pass" (func $lifted)))
                (export "mods:resource/api@0.1.0" (instance $api))
            )
        "#;
        let provider = wasmtime::component::Component::new(&engine, provider_source).unwrap();
        let different = wasmtime::component::Component::new(
            &engine,
            source.replace("(eq $session)))", "(eq $toolset)))"),
        )
        .unwrap();
        let guest_defined = wasmtime::component::Component::new(
            &engine,
            source.replace("(eq $session)))", "(sub resource)))"),
        )
        .unwrap();
        let interface = |component: &wasmtime::component::Component| {
            let ComponentItem::ComponentInstance(api) = component
                .component_type()
                .get_import(&engine, "mods:resource/api@0.1.0")
                .unwrap()
                .ty
            else {
                panic!("linked API is an instance")
            };
            api
        };
        let param = |component: &wasmtime::component::Component| {
            let api = interface(component);
            let ComponentItem::ComponentFunc(func) = api.get_export(&engine, "pass").unwrap().ty
            else {
                panic!("pass is a function")
            };
            func.params().next().unwrap().1
        };
        let a_type = param(&a);
        let b_type = param(&b);
        let different_type = param(&different);
        assert!(super::linked_type_matches(&a_type, &b_type, &a, &b));
        assert!(!super::linked_type_matches(
            &a_type,
            &different_type,
            &a,
            &different
        ));
        let declaration = |component: &wasmtime::component::Component| {
            interface(component)
                .get_export(&engine, "session")
                .unwrap()
                .ty
        };
        let expected = declaration(&a);
        assert!(super::linked_resource_declaration_matches(
            &expected,
            &declaration(&b),
            &a,
            &b
        ));
        assert!(!super::linked_resource_declaration_matches(
            &expected,
            &declaration(&different),
            &a,
            &different
        ));
        assert!(!super::linked_resource_declaration_matches(
            &expected,
            &declaration(&guest_defined),
            &a,
            &guest_defined
        ));
        let another_guest = wasmtime::component::Component::new(
            &engine,
            source.replace("(eq $session)))", "(sub resource)))"),
        )
        .unwrap();
        let guest_param = param(&guest_defined);
        assert!(super::linked_type_matches(
            &guest_param,
            &param(&another_guest),
            &guest_defined,
            &another_guest
        ));
        assert!(super::linked_resource_declaration_matches(
            &declaration(&guest_defined),
            &declaration(&another_guest),
            &guest_defined,
            &another_guest
        ));
        let link = "mods:resource/api@0.1.0";
        assert_eq!(
            super::incompatible_call_export_components(&a, link, &provider, link),
            Some(format!("synchronous provider export {link}.pass")),
            "matching resource declarations must reach the function check"
        );
        assert_eq!(
            super::incompatible_call_export_components(&different, link, &provider, link),
            Some(format!("provider export type mismatch at {link}.session")),
            "a differing resource must fail while the link is computed"
        );
        assert_eq!(
            super::incompatible_call_export_components(&guest_defined, link, &provider, link),
            Some(format!("provider export type mismatch at {link}.session")),
            "a guest-defined resource cannot match a host session resource"
        );
    }

    #[test]
    fn s525_http_resources_match_by_wit_type_across_components() {
        use wasmtime::component::types::ComponentItem;
        let engine = super::engine().unwrap();
        let source = r#"
            (component
                (import "wasi:http/types@0.3.0"
                    (instance $http
                        (export "request" (type $request (sub resource)))
                        (export "response" (type $response (sub resource)))))
                (alias export $http "request" (type $request))
                (alias export $http "response" (type $response))
                (import "mods:gateway/api@0.1.0"
                    (instance $api
                        (export "forward" (func (param "req" (own $request)) (result (own $response))))))
            )
        "#;
        let a = wasmtime::component::Component::new(&engine, source).unwrap();
        let b = wasmtime::component::Component::new(&engine, source).unwrap();
        let param = |component: &wasmtime::component::Component| {
            let ComponentItem::ComponentInstance(api) = component
                .component_type()
                .get_import(&engine, "mods:gateway/api@0.1.0")
                .unwrap()
                .ty
            else {
                panic!("gateway is an instance")
            };
            let ComponentItem::ComponentFunc(func) = api.get_export(&engine, "forward").unwrap().ty
            else {
                panic!("forward is a function")
            };
            (
                func.params().next().unwrap().1,
                func.results().next().unwrap(),
            )
        };
        let (a_request, a_response) = param(&a);
        let (b_request, b_response) = param(&b);
        assert!(super::linked_type_matches(&a_request, &b_request, &a, &b));
        assert!(super::linked_type_matches(&a_response, &b_response, &a, &b));
        assert!(!super::linked_type_matches(&a_request, &b_response, &a, &b));
    }

    #[test]
    fn s525_host_refuses_borrowed_http_and_owned_fields() {
        use wasmtime::component::types::ComponentItem;
        let engine = super::engine().unwrap();
        let component = wasmtime::component::Component::new(
            &engine,
            r#"(component
                (import "wasi:http/types@0.3.0"
                    (instance $http
                        (export "request" (type $request (sub resource)))
                        (export "response" (type $response (sub resource)))
                        (export "fields" (type $fields (sub resource)))))
                (alias export $http "request" (type $request))
                (alias export $http "response" (type $response))
                (alias export $http "fields" (type $fields))
                (import "mods:gateway/api@0.1.0"
                    (instance $api
                        (export "borrow-request" (func (param "value" (borrow $request))))
                        (export "borrow-response" (func (param "value" (borrow $response))))
                        (export "own-fields" (func (param "value" (own $fields))))
                        (export "own-request" (func (param "value" (own $request)))))))"#,
        )
        .unwrap();
        let Some(ComponentItem::ComponentInstance(api)) = component
            .component_type()
            .get_import(&engine, "mods:gateway/api@0.1.0")
            .map(|item| item.ty)
        else {
            panic!("gateway interface")
        };
        for (name, refused) in [
            ("borrow-request", true),
            ("borrow-response", true),
            ("own-fields", true),
            ("own-request", false),
        ] {
            let Some(ComponentItem::ComponentFunc(func)) =
                api.get_export(&engine, name).map(|item| item.ty)
            else {
                panic!("{name} function")
            };
            let ty = func.params().next().unwrap().1;
            assert_eq!(
                super::contains_host_resource(&ty, &component),
                refused,
                "{name}"
            );
            assert_eq!(
                super::linked_resource_shape_is_valid(&func, &func, &component, &component),
                !refused,
                "{name} admission"
            );
        }
    }

    #[test]
    fn s524_object_link_refuses_store_bound_async_handles() {
        use wasmtime::component::types::ComponentItem;
        let engine = super::engine().unwrap();
        let component = wasmtime::component::Component::new(
            &engine,
            r#"(component
                (import "mods:objects/api@0.1.0"
                    (instance
                        (export "object" (type $object (sub resource)))
                        (export "with-stream" (func (param "item" (own $object)) (param "data" (stream u8))))
                        (export "with-future" (func (param "item" (own $object)) (param "data" (future u8))))
                        (export "plain" (func (param "item" (own $object))))))
            )"#,
        )
        .unwrap();
        let Some(ComponentItem::ComponentInstance(interface)) = component
            .component_type()
            .get_import(&engine, "mods:objects/api@0.1.0")
            .map(|item| item.ty)
        else {
            panic!("object interface")
        };
        // The engine itself refuses error-context without its feature enabled.
        for name in ["with-stream", "with-future"] {
            let Some(ComponentItem::ComponentFunc(func)) =
                interface.get_export(&engine, name).map(|item| item.ty)
            else {
                panic!("{name} function")
            };
            assert!(
                super::object_link_has_store_values(&func, &component),
                "{name}"
            );
        }
        let Some(ComponentItem::ComponentFunc(plain)) =
            interface.get_export(&engine, "plain").map(|item| item.ty)
        else {
            panic!("plain function")
        };
        assert!(!super::object_link_has_store_values(&plain, &component));
    }

    #[test]
    fn s524_maker_resource_methods_match_holder_import() {
        use wasmtime::component::types::ComponentItem;
        let engine = super::engine().unwrap();
        let maker = wasmtime::component::Component::new(
            &engine,
            include_bytes!("../../tests/fixtures/mods/s524-maker/logic.wasm"),
        )
        .unwrap();
        let holder = wasmtime::component::Component::new(
            &engine,
            include_bytes!("../../tests/fixtures/mods/s524-holder/logic.wasm"),
        )
        .unwrap();
        assert!(super::linked_resource_methods_match(
            &holder,
            &maker,
            "mods:s524-maker/api@0.1.0.counter",
            &Default::default(),
            Some("mods:s524-maker/api@0.1.0"),
        ));
        let mismatch = wasmtime::component::Component::new(
            &engine,
            include_bytes!("../../tests/fixtures/mods/s524-mismatch/logic.wasm"),
        )
        .unwrap();
        assert!(!super::linked_resource_methods_match(
            &mismatch,
            &maker,
            "mods:s524-maker/api@0.1.0.counter",
            &Default::default(),
            Some("mods:s524-maker/api@0.1.0"),
        ));
        let result = |component: &wasmtime::component::Component, imported: bool| {
            let component_type = component.component_type();
            let item = if imported {
                component_type.get_import(&engine, "mods:s524-maker/api@0.1.0")
            } else {
                component_type.get_export(&engine, "mods:s524-maker/api@0.1.0")
            }
            .unwrap();
            let ComponentItem::ComponentInstance(api) = item.ty else {
                panic!("API is an instance")
            };
            let ComponentItem::ComponentFunc(func) =
                api.get_export(&engine, "make-nested").unwrap().ty
            else {
                panic!("make-nested is a function")
            };
            func.results().next().unwrap()
        };
        assert!(!super::linked_type_matches_for_link(
            &result(&mismatch, true),
            &result(&maker, false),
            &mismatch,
            &maker,
            "mods:s524-maker/api@0.1.0",
        ));
        assert!(super::linked_type_matches_for_link(
            &result(&maker, false),
            &result(&maker, false),
            &maker,
            &maker,
            "mods:s524-maker/api@0.1.0",
        ));
        let link = "mods:s524-maker/api@0.1.0";
        assert_eq!(
            super::incompatible_call_export_components(&mismatch, link, &maker, link),
            Some(format!("provider export type mismatch at {link}.counter"))
        );
        assert_eq!(
            super::incompatible_call_export_components(
                &holder,
                "mods:s524-maker/api@0.1.0",
                &maker,
                "mods:s524-maker/api@0.1.0"
            ),
            None
        );
    }

    #[test]
    fn s443_host_f_7_first_refusal_code_survives_later_concurrent_failures() {
        use std::sync::{Arc, Barrier};
        let refusal = super::Refusal::new(Arc::new(crate::CallInterrupt::new()));
        refusal.reject(crate::CallError::limit(
            crate::Limit::StateSize,
            "first refusal",
        ));
        let barrier = Arc::new(Barrier::new(17));
        std::thread::scope(|scope| {
            for _ in 0..16 {
                let refusal = Arc::clone(&refusal);
                let barrier = Arc::clone(&barrier);
                scope.spawn(move || {
                    barrier.wait();
                    refusal.reject(crate::CallError::new(
                        crate::CallCode::Cancelled,
                        "later refusal",
                    ));
                });
            }
            barrier.wait();
        });
        assert_eq!(
            refusal.current().expect("first refusal retained").code,
            crate::CallCode::Limit(crate::Limit::StateSize),
        );
    }

    #[test]
    fn s443_host_f_6_component_model_async_is_enabled_at_load() {
        let engine = super::engine().unwrap();
        for source in [
            "(component (type (future u8)))",
            "(component (type (stream u8)))",
        ] {
            wasmtime::component::Component::new(&engine, source)
                .expect("async component type must compile");
        }
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/mods/async-page/logic.wasm");
        wasmtime::component::Component::new(&engine, std::fs::read(fixture).unwrap())
            .expect("real async-export fixture must compile");
    }

    #[test]
    fn s443_host_f_62_async_page_function_metadata_renders_future_without_panic() {
        use wasmtime::component::types::ComponentItem;
        let engine = super::engine().unwrap();
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/mods/async-page/logic.wasm");
        let component =
            wasmtime::component::Component::new(&engine, std::fs::read(fixture).unwrap()).unwrap();
        let component_type = component.component_type();
        let item = component_type
            .get_export(&engine, "mods:async-page/api@0.1.0")
            .unwrap();
        let ComponentItem::ComponentInstance(instance) = item.ty else {
            panic!("page export is an instance")
        };
        let future = instance
            .exports(&engine)
            .find(|(name, _)| *name == "future-hold")
            .unwrap()
            .1;
        let ComponentItem::ComponentFunc(func) = future.ty else {
            panic!("future-hold is a function")
        };
        let result = func.results().next().unwrap();
        assert_eq!(super::json::type_text(&result), "future<list<u8>>");
    }

    #[test]
    fn call_waits_for_its_mod_lock_without_a_deadline() {
        use crate::{Caller, Host, Limits, LocalName};
        use std::sync::{Arc, mpsc};
        use std::time::Duration;
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), crate::Mode::Preview, Limits::default()).unwrap();
        host.install_folders(
            &["hog", "counter"].map(|name| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/mods")
                    .join(name)
            }),
            0,
        )
        .unwrap();
        let lock = Arc::new(crate::CallLock::default());
        host.call_locks
            .lock()
            .unwrap()
            .insert("local/hog".into(), Arc::clone(&lock));
        let guard = lock.hold();
        let (tx, rx) = mpsc::channel();
        let waiting = Arc::clone(&host);
        let thread = std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(move || {
                tx.send(waiting.call(
                    &Caller::Page,
                    &LocalName::parse("hog").unwrap(),
                    "api.ping",
                    serde_json::Value::Null,
                ))
                .unwrap();
            })
            .unwrap();
        rx.recv_timeout(Duration::from_millis(100)).unwrap_err();
        assert_eq!(
            host.call(
                &Caller::Page,
                &LocalName::parse("counter").unwrap(),
                "api.get",
                serde_json::Value::Null,
            )
            .unwrap(),
            serde_json::json!(0),
        );
        drop(guard);
        rx.recv_timeout(Duration::from_secs(3)).unwrap().unwrap();
        thread.join().unwrap();
    }
}
