//! Host interfaces and the linker (TECHNICAL 6.4): links WASI, `state`,
//! `caller`, `manage`, outlets, providers and fakes into a mod's instance.

use super::Ctx;
mod harness_fake;
use super::limits::Limiter;
use crate::{CallError, HostError, Limits};
use std::sync::Arc;
use wasmtime::component::types::{ComponentFunc, ComponentItem};
use wasmtime::component::{Component, Linker, LinkerInstance, Type, Val};
use wasmtime::{AsContextMut, Engine, Store, StoreContextMut, UpdateDeadline};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};
use watane_pkg::Mod;

pub(super) const AGENT_IMPORTS_V2: [&str; 7] = [
    "watane:host/claude-types@0.2.0",
    "watane:host/claude-session@0.2.0",
    "watane:host/claude-code@0.2.0",
    "watane:host/claude-code-shell@0.2.0",
    "watane:host/agent-tools@0.2.0",
    "watane:host/agent-access@0.2.0",
    "watane:host/accounts@0.2.0",
];
const FOLLOWED_READ_FETCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
async fn answer_or_park<T: Send>(
    answer: Result<T, CallError>,
    refusal: Arc<super::Refusal>,
) -> wasmtime::Result<T> {
    match answer {
        Ok(value) => Ok(value),
        Err(error) => {
            refusal.reject(error);
            std::future::pending().await
        }
    }
}
pub(super) fn refusal_case(code: crate::CallCode) -> &'static str {
    use crate::{CallCode, Limit};
    match code {
        CallCode::BadRequest => "bad-request",
        CallCode::NoMod => "no-mod",
        CallCode::NoFunction => "no-function",
        CallCode::Disabled => "disabled",
        CallCode::NotGranted => "not-granted",
        CallCode::Conflict => "conflict",
        CallCode::Cancelled => "cancelled",
        CallCode::Trap => "trap",
        CallCode::Internal => "internal",
        CallCode::Limit(Limit::Memory) => "limit-memory",
        CallCode::Limit(Limit::Handles) => "limit-handles",
        CallCode::Limit(Limit::Inbound) => "limit-inbound",
        CallCode::Limit(Limit::Depth) => "limit-depth",
        CallCode::Limit(Limit::StateSize) => "limit-state-size",
        CallCode::Limit(Limit::StateQuota) => "limit-state-quota",
        CallCode::Limit(Limit::CallBuffer) => "limit-call-buffer",
        CallCode::Limit(Limit::ToolCalls) => "limit-tool-calls",
    }
}
pub(super) fn refusal_code(name: &str) -> Option<crate::CallCode> {
    use crate::{CallCode, Limit};
    Some(match name {
        "bad-request" => CallCode::BadRequest,
        "no-mod" => CallCode::NoMod,
        "no-function" => CallCode::NoFunction,
        "disabled" => CallCode::Disabled,
        "not-granted" => CallCode::NotGranted,
        "conflict" => CallCode::Conflict,
        "cancelled" => CallCode::Cancelled,
        "trap" => CallCode::Trap,
        "internal" => CallCode::Internal,
        "limit-memory" => CallCode::Limit(Limit::Memory),
        "limit-handles" => CallCode::Limit(Limit::Handles),
        "limit-inbound" => CallCode::Limit(Limit::Inbound),
        "limit-depth" => CallCode::Limit(Limit::Depth),
        "limit-state-size" => CallCode::Limit(Limit::StateSize),
        "limit-state-quota" => CallCode::Limit(Limit::StateQuota),
        "limit-call-buffer" => CallCode::Limit(Limit::CallBuffer),
        "limit-tool-calls" => CallCode::Limit(Limit::ToolCalls),
        _ => return None,
    })
}

#[cfg(test)]
#[test]
fn s452_refusal_code_round_trips() {
    for name in super::REFUSAL_CASES {
        let code = refusal_code(name).expect("every host refusal case has a call code");
        assert_eq!(refusal_case(code), name);
    }
}
fn refused_result(ty: &wasmtime::component::Type, error: &CallError) -> wasmtime::Result<Val> {
    let Type::Result(result) = ty else {
        return Err(wasmtime::Error::msg("refusing import without WIT result"));
    };
    let Some(error_ty) = result.err() else {
        return Err(wasmtime::Error::msg("refusing import without WIT error"));
    };
    let code = refusal_case(error.code);
    let value = match error_ty {
        Type::Enum(_) => serde_json::json!({"err": code}),
        Type::Variant(variant) => {
            let case = if variant
                .cases()
                .any(|case| case.name == "refused" && case.ty.is_some())
            {
                "refused"
            } else {
                "host-refused"
            };
            let payload = serde_json::Value::Object(serde_json::Map::from_iter([(
                case.to_owned(),
                serde_json::json!(code),
            )]));
            serde_json::json!({"err": payload})
        }
        _ => {
            return Err(wasmtime::Error::msg(
                "refusal has unsupported WIT error type",
            ));
        }
    };
    super::json::decode(ty, &value, "$").map_err(wasmtime::Error::from)
}
/// A stopped maker may answer only with a `gone` case present in the
/// method's actual result type. Other signatures must trap the holder.
fn object_gone_result(ty: &Type) -> Option<Val> {
    let Type::Result(result) = ty else {
        return None;
    };
    let error = match result.err()? {
        Type::Enum(cases) if cases.names().any(|name| name == "gone") => Val::Enum("gone".into()),
        Type::Variant(cases)
            if cases
                .cases()
                .any(|case| case.name == "gone" && case.ty.is_none()) =>
        {
            Val::Variant("gone".into(), None)
        }
        _ => return None,
    };
    Some(Val::Result(Err(Some(Box::new(error)))))
}
/// A concurrent import has no `link_host_fn` wrapper. Refuse an inactive task
/// through its WIT error instead of returning a Wasmtime host trap.
fn refuse_inactive_concurrent(
    frame: &mut super::CallFrame,
    ty: &ComponentFunc,
    results: &mut [Val],
) -> wasmtime::Result<bool> {
    let Err(cause) = frame.ensure_active() else {
        return Ok(false);
    };
    let refusal = Arc::clone(&frame.refusal);
    refusal.reject(cause.clone());
    super::call::abort_refused_frame(frame);
    for (result_ty, slot) in ty.results().zip(results.iter_mut()) {
        *slot = refused_result(&result_ty, &cause)?;
    }
    Ok(true)
}
fn decode_host_value(
    ty: &wasmtime::component::Type,
    value: &serde_json::Value,
    plain_v2: bool,
) -> wasmtime::Result<Val> {
    let encoded = if plain_v2 {
        serde_json::json!({"ok": value})
    } else {
        value.clone()
    };
    super::json::decode(ty, &encoded, "$").map_err(wasmtime::Error::from)
}
fn write_json_result(
    ty: &ComponentFunc,
    results: &mut [Val],
    value: &serde_json::Value,
) -> wasmtime::Result<()> {
    for (result_ty, slot) in ty.results().zip(results.iter_mut()) {
        *slot = super::json::decode(&result_ty, value, "$")?;
    }
    Ok(())
}
fn host_call_error(error: &wasmtime::Error) -> Option<CallError> {
    error
        .chain()
        .find_map(|cause| cause.downcast_ref::<CallError>())
        .cloned()
}
fn split_host_error(error: wasmtime::Error) -> Result<CallError, wasmtime::Error> {
    match host_call_error(&error) {
        Some(cause) => Ok(cause),
        None => Err(error),
    }
}
fn link_host_fn(
    interface: &mut LinkerInstance<'_, Ctx>,
    name: &str,
    v2: bool,
    run: impl Fn(StoreContextMut<'_, Ctx>, ComponentFunc, &[Val], &mut [Val]) -> wasmtime::Result<()>
    + Send
    + Sync
    + 'static,
) -> wasmtime::Result<()> {
    if v2 {
        // A lifted resource borrow must be consumed before a cancellation
        // refusal. These two methods perform their fence check in `run`, just
        // after converting the borrow and before doing anything with its rep.
        let borrowed_method = matches!(name, "[method]session.events" | "[method]toolset.describe");
        interface.func_new_async(name, move |mut cx, ty, values, results| {
            let refusal = Arc::clone(&cx.data_mut().frame().refusal);
            let result_types: Vec<_> = ty.results().collect();
            let active = if borrowed_method {
                Ok(())
            } else {
                cx.data().frame().ensure_active()
            };
            let answer = match active {
                Ok(()) => run(cx.as_context_mut(), ty, values, results),
                Err(error) => Err(error.into()),
            };
            let result = match answer {
                Ok(()) => Ok(()),
                Err(error) => match split_host_error(error) {
                    Ok(cause) => {
                        refusal.reject(cause.clone());
                        super::call::abort_refused_frame(cx.data_mut().frame_mut());
                        result_types
                            .iter()
                            .zip(results.iter_mut())
                            .try_for_each(|(ty, slot)| {
                                *slot = refused_result(ty, &cause)?;
                                Ok(())
                            })
                    }
                    Err(error) => Err(error),
                },
            };
            Box::new(async move { result })
        })
    } else {
        interface.func_new(name, run)
    }
}

/// An async WIT outlet needs a concurrent import, even when its host work is immediate.
fn link_async_outlet_fn(
    interface: &mut LinkerInstance<'_, Ctx>,
    name: &str,
    run: impl Fn(StoreContextMut<'_, Ctx>, ComponentFunc, &[Val], &mut [Val]) -> wasmtime::Result<()>
    + Send
    + Sync
    + 'static,
) -> wasmtime::Result<()> {
    interface.func_new_concurrent(name, move |accessor, ty, values, results| {
        let answer = accessor.with(|mut store| {
            let refusal = Arc::clone(&store.data_mut().frame().refusal);
            let result_types: Vec<_> = ty.results().collect();
            let outcome = store
                .data_mut()
                .frame()
                .ensure_active()
                .map_err(wasmtime::Error::from)
                .and_then(|()| run(store.as_context_mut(), ty, values, results));
            match outcome {
                Ok(()) => Ok(()),
                Err(error) => match split_host_error(error) {
                    Ok(cause) => {
                        refusal.reject(cause.clone());
                        super::call::abort_refused_frame(store.data_mut().frame_mut());
                        result_types
                            .iter()
                            .zip(results.iter_mut())
                            .try_for_each(|(ty, slot)| {
                                *slot = refused_result(ty, &cause)?;
                                Ok(())
                            })
                    }
                    Err(error) => Err(error),
                },
            }
        });
        Box::pin(async move { answer })
    })
}
fn host_handle_error(error: wasmtime::Error) -> wasmtime::Error {
    if error.to_string().contains("store handle limit exceeded") {
        CallError::limit(
            crate::Limit::Handles,
            "host import exceeded component handle allowance",
        )
        .into()
    } else {
        error
    }
}
impl WasiView for Ctx {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}
#[cfg(all(watane_dev_profile, debug_assertions))]
fn refresh_test_http_net(
    hooks: &mut crate::agent::http::HttpHooks,
    frame: Option<&super::CallFrame>,
) {
    hooks.net = frame.and_then(|frame| {
        frame.invocation.chain.host().ok().and_then(|host| {
            host.test_net
                .lock()
                .expect("test network lock poisoned")
                .clone()
        })
    });
}

#[cfg(not(all(watane_dev_profile, debug_assertions)))]
fn refresh_test_http_net(
    _hooks: &mut crate::agent::http::HttpHooks,
    _frame: Option<&super::CallFrame>,
) {
}

impl wasmtime_wasi_http::WasiHttpView for Ctx {
    fn http(&mut self) -> wasmtime_wasi_http::WasiHttpCtxView<'_> {
        let current = *self.current_group.lock().expect("task group lock poisoned");
        let frame = current
            .and_then(|id| self.groups.get(&id))
            .or(self.legacy.as_ref());
        self.http_hooks.grants = frame.map_or_else(Vec::new, |frame| {
            frame.invocation.chain.host().map_or_else(
                |_| Vec::new(),
                |host| host.http_grants(&frame.invocation.local),
            )
        });
        self.http_hooks.harness = frame.is_some_and(|frame| frame.invocation.chain.fakes.is_some());
        self.http_hooks.fake = frame
            .and_then(|frame| frame.invocation.chain.fakes.as_ref())
            .and_then(|fakes| fakes.get("wasi:http/client"))
            .and_then(|interface| interface.get("send"))
            .cloned();
        refresh_test_http_net(&mut self.http_hooks, frame);
        wasmtime_wasi_http::WasiHttpCtxView {
            ctx: &mut self.http,
            table: &mut self.table,
            hooks: &mut self.http_hooks,
        }
    }
}
fn link_mod_resource(
    interface: &mut LinkerInstance<'_, Ctx>,
    defining_interface: &str,
    name: &str,
) -> wasmtime::Result<()> {
    let resource = format!("{defining_interface}.{name}");
    let ty = super::relay::Relay::default().dynamic_type(&resource);
    interface.resource(name, ty, |cx, rep| {
        if let Some(host) = cx.data().host.upgrade() {
            let dropped = host
                .async_instances
                .relay()
                .lock()
                .expect("relay lock poisoned")
                .standin_dropped(rep);
            if let Some((maker, epoch, handle)) = dropped {
                host.async_instances.drop_object(&maker, epoch, handle);
            }
        }
        Ok(())
    })
}

fn has_mod_object(ty: &Type, component: &Component) -> bool {
    match ty {
        Type::Own(r) | Type::Borrow(r) => super::host_resource_name(component, *r).is_none(),
        Type::List(t) => has_mod_object(&t.ty(), component),
        Type::FixedLengthList(t) => has_mod_object(&t.ty(), component),
        Type::Record(t) => t.fields().any(|f| has_mod_object(&f.ty, component)),
        Type::Tuple(t) => t.types().any(|t| has_mod_object(&t, component)),
        Type::Variant(t) => t
            .cases()
            .any(|c| c.ty.is_some_and(|t| has_mod_object(&t, component))),
        Type::Option(t) => has_mod_object(&t.ty(), component),
        Type::Result(t) => {
            t.ok().is_some_and(|t| has_mod_object(&t, component))
                || t.err().is_some_and(|t| has_mod_object(&t, component))
        }
        _ => false,
    }
}

pub(super) fn linker(
    engine: &Engine,
    component: &Component,
    m: &Mod,
    async_model: bool,
) -> wasmtime::Result<Linker<Ctx>> {
    let mut linker = Linker::<Ctx>::new(engine);
    if async_model {
        wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;
    } else {
        wasmtime_wasi::p2::add_to_linker_sync(&mut linker)?;
    }
    wasmtime_wasi::p3::add_to_linker(&mut linker)?;
    wasmtime_wasi_http::p3::add_to_linker(&mut linker)?;
    // A WASI poll can wait inside the host, where an epoch interrupt cannot
    // run. Shadow its blocking operations so disable/remove wakes the store.
    if async_model {
        linker.allow_shadowing(true);
        let mut poll = linker.instance("wasi:io/poll@0.2.12")?;
        poll.func_wrap_async("poll", |mut cx: wasmtime::StoreContextMut<'_, Ctx>, (pollables,): (Vec<wasmtime::component::Resource<wasmtime_wasi::p2::DynPollable>>,)| {
            Box::new(async move {
                let interrupt = Arc::clone(&cx.data().interrupt);
                let ready = tokio::select! {
                    result = wasmtime_wasi::p2::bindings::io::poll::Host::poll(&mut cx.data_mut().table, pollables) => result,
                    _ = interrupt.cancelled() => Err(CallError::new(crate::CallCode::Trap, "mod disabled or removed during WASI poll").into()),
                }?;
                Ok((ready,))
            })
        })?;
        poll.func_wrap_async("[method]pollable.block", |mut cx: wasmtime::StoreContextMut<'_, Ctx>, (pollable,): (wasmtime::component::Resource<wasmtime_wasi::p2::DynPollable>,)| {
            Box::new(async move {
                let interrupt = Arc::clone(&cx.data().interrupt);
                tokio::select! {
                    result = wasmtime_wasi::p2::bindings::io::poll::HostPollable::block(&mut cx.data_mut().table, pollable) => result,
                    _ = interrupt.cancelled() => Err(CallError::new(crate::CallCode::Trap, "mod disabled or removed during WASI poll").into()),
                }?;
                Ok(())
            })
        })?;
        linker.allow_shadowing(false);
    } else {
        linker.allow_shadowing(true);
        let mut poll = linker.instance("wasi:io/poll@0.2.12")?;
        poll.func_wrap("poll", |mut cx: wasmtime::StoreContextMut<'_, Ctx>, (pollables,): (Vec<wasmtime::component::Resource<wasmtime_wasi::p2::DynPollable>>,)| {
            let interrupt = Arc::clone(&cx.data().interrupt);
            let ready = wasmtime_wasi::runtime::in_tokio(async {
                tokio::select! {
                    result = wasmtime_wasi::p2::bindings::io::poll::Host::poll(&mut cx.data_mut().table, pollables) => result,
                    _ = interrupt.cancelled() => Err(CallError::new(crate::CallCode::Trap, "mod disabled or removed during WASI poll").into()),
                }
            })?;
            Ok((ready,))
        })?;
        poll.func_wrap("[method]pollable.block", |mut cx: wasmtime::StoreContextMut<'_, Ctx>, (pollable,): (wasmtime::component::Resource<wasmtime_wasi::p2::DynPollable>,)| {
            let interrupt = Arc::clone(&cx.data().interrupt);
            wasmtime_wasi::runtime::in_tokio(async {
                tokio::select! {
                    result = wasmtime_wasi::p2::bindings::io::poll::HostPollable::block(&mut cx.data_mut().table, pollable) => result,
                    _ = interrupt.cancelled() => Err(CallError::new(crate::CallCode::Trap, "mod disabled or removed during WASI poll").into()),
                }
            })?;
            Ok(())
        })?;
        linker.allow_shadowing(false);
    }
    let ty = component.component_type();
    // WIT `use refusal.{code}` materializes a type-only component import.
    // It has no host-callable functions, but the linker still needs its name.
    linker.instance("watane:host/refusal@0.2.0")?;
    let v2 = async_model;
    for env_import in ["watane:host/env@0.2.0"] {
        if let Some(import) = ty.get_import(engine, env_import) {
            let ComponentItem::ComponentInstance(instance) = import.ty else {
                return Err(HostError::Internal("env is not an interface".into()).into());
            };
            let mut interface = linker.instance(env_import)?;
            for (name, item) in instance.exports(engine) {
                if !matches!(item.ty, ComponentItem::ComponentFunc(_)) {
                    continue;
                }
                let name = name.to_owned();
                let function = name.clone();
                link_host_fn(
                    &mut interface,
                    &name,
                    env_import.ends_with("@0.2.0"),
                    move |ctx, ty, values, results| {
                        let inv = ctx.data().frame().invocation.clone();
                        let host = inv.chain.host()?;
                        let catalog = host.catalog.lock().expect("catalog lock poisoned");
                        let prefix = catalog
                            .mods
                            .iter()
                            .find(|m| m.local == inv.local)
                            .and_then(|m| {
                                m.grants.iter().find_map(|g| match &g.grant {
                                    watane_pkg::Grant::Env { prefix } if g.granted => {
                                        Some(prefix.clone())
                                    }
                                    _ => None,
                                })
                            })
                            .ok_or_else(|| {
                                CallError::new(crate::CallCode::NotGranted, "env grant withdrawn")
                            })?;
                        let value = match function.as_str() {
                            "get" => {
                                let input = values.first().map(super::json::encode).transpose()?;
                                let name = input.as_ref().and_then(|v| v.as_str()).unwrap_or("");
                                if !name.starts_with(&prefix)
                                    || !watane_pkg::env::valid_name(name)
                                    || watane_pkg::env::protected_name(name)
                                {
                                    serde_json::Value::Null
                                } else if let Some(fake) = inv
                                    .chain
                                    .fakes
                                    .as_ref()
                                    .and_then(|f| f.get("watane:host/env"))
                                    .and_then(|f| f.get("get"))
                                {
                                    fake.clone()
                                } else {
                                    serde_json::json!(inv.chain.host()?.env_value(name))
                                }
                            }
                            "names" => {
                                if let Some(fake) = inv
                                    .chain
                                    .fakes
                                    .as_ref()
                                    .and_then(|f| f.get("watane:host/env"))
                                    .and_then(|f| f.get("names"))
                                {
                                    let mut names: Vec<_> = fake
                                        .as_array()
                                        .into_iter()
                                        .flatten()
                                        .filter_map(|v| v.as_str())
                                        .filter(|name| {
                                            name.starts_with(&prefix)
                                                && watane_pkg::env::valid_name(name)
                                                && !watane_pkg::env::protected_name(name)
                                        })
                                        .map(str::to_owned)
                                        .collect();
                                    names.sort();
                                    names.dedup();
                                    serde_json::json!(names)
                                } else {
                                    serde_json::json!(inv.chain.host()?.env_names(&prefix))
                                }
                            }
                            _ => return Err(CallError::internal("unknown env function").into()),
                        };
                        for (result_ty, result) in ty.results().zip(results) {
                            *result = decode_host_value(
                                &result_ty,
                                &value,
                                env_import.ends_with("@0.2.0"),
                            )?;
                        }
                        Ok(())
                    },
                )?;
            }
        }
    }
    link_agent_v2(&mut linker, engine, component)?;
    for followed_read_import in ["watane:host/followed-read@0.2.0"] {
        if let Some(import) = ty.get_import(engine, followed_read_import) {
            let ComponentItem::ComponentInstance(instance) = import.ty else {
                return Err(HostError::Internal("followed-read is not an interface".into()).into());
            };
            let mut interface = linker.instance(followed_read_import)?;
            for (name, item) in instance.exports(engine) {
                if !matches!(item.ty, ComponentItem::ComponentFunc(_)) {
                    continue;
                }
                link_host_fn(
                    &mut interface,
                    name,
                    followed_read_import.ends_with("@0.2.0"),
                    move |ctx, ty, values, results| {
                        let inv = ctx.data().frame().invocation.clone();
                        inv.granted(&watane_pkg::Grant::FollowedRead, "followed-read")?;
                        let args: Vec<_> = values
                            .iter()
                            .map(super::json::encode)
                            .collect::<Result<_, _>>()?;
                        let Some((key, path)) = args
                            .first()
                            .and_then(|v| v.as_str())
                            .zip(args.get(1).and_then(|v| v.as_str()))
                        else {
                            return Err(
                                CallError::internal("followed-read.get: bad argument").into()
                            );
                        };
                        let value = if let Some(fakes) = &inv.chain.fakes {
                            fakes
                                .get("watane:host/followed-read")
                                .and_then(|functions| functions.get("get"))
                                .cloned()
                                .unwrap_or_else(|| serde_json::json!({"err":"not-eligible"}))
                        } else if inv.chain.host()?.is_preview() {
                            let rows = inv
                                .chain
                                .host()?
                                .followed_read_fixture
                                .lock()
                                .expect("followed read fixture lock poisoned")
                                .clone()
                                .unwrap_or_default();
                            crate::followed_read::fixture_get(&rows, key, path)
                        } else if let crate::Mode::Home { app: Some(app) } =
                            &inv.chain.host()?.home.mode
                        {
                            match app.followed_read() {
                                Some(source) => match source.list() {
                                    Ok(rows) => match rows.iter().find(|row| row.key == key) {
                                        Some(row) => crate::followed_read::get(
                                            row,
                                            path,
                                            std::time::Instant::now() + FOLLOWED_READ_FETCH_TIMEOUT,
                                            #[cfg(all(watane_dev_profile, debug_assertions))]
                                            inv.chain
                                                .host()?
                                                .followed_read_net
                                                .lock()
                                                .expect("followed read net lock poisoned")
                                                .clone(),
                                        ),
                                        None => serde_json::json!({"err":"not-eligible"}),
                                    },
                                    Err(crate::FollowedReadError::Unavailable) => {
                                        serde_json::json!({"err":"unavailable"})
                                    }
                                },
                                None => serde_json::json!({"err":"no-app"}),
                            }
                        } else {
                            serde_json::json!({"err":"no-app"})
                        };
                        inv.granted(&watane_pkg::Grant::FollowedRead, "followed-read")?;
                        for (result_ty, result) in ty.results().zip(results) {
                            *result = super::json::decode(&result_ty, &value, "$")?;
                        }
                        Ok(())
                    },
                )?;
            }
        }
    }
    for followed_keys_import in ["watane:host/followed-keys@0.2.0"] {
        if let Some(import) = ty.get_import(engine, followed_keys_import) {
            let ComponentItem::ComponentInstance(instance) = import.ty else {
                return Err(HostError::Internal("followed-keys is not an interface".into()).into());
            };
            let mut interface = linker.instance(followed_keys_import)?;
            for (name, item) in instance.exports(engine) {
                if !matches!(item.ty, ComponentItem::ComponentFunc(_)) {
                    continue;
                }
                link_host_fn(
                    &mut interface,
                    name,
                    followed_keys_import.ends_with("@0.2.0"),
                    move |ctx, ty, _values, results| {
                        let inv = ctx.data().frame().invocation.clone();
                        inv.granted(&watane_pkg::Grant::FollowedKeys, "followed-keys")?;
                        let value = if let Some(fakes) = &inv.chain.fakes {
                            fakes
                                .get("watane:host/followed-keys")
                                .and_then(|functions| functions.get("list"))
                                .cloned()
                                .unwrap_or_else(|| serde_json::json!({"ok": []}))
                        } else if inv.chain.host()?.is_preview() {
                            let keys = inv
                                .chain
                                .host()?
                                .followed_keys_fixture
                                .lock()
                                .expect("followed keys fixture lock poisoned")
                                .clone()
                                .unwrap_or_default();
                            serde_json::json!({"ok": keys})
                        } else if let crate::Mode::Home { app: Some(app) } =
                            &inv.chain.host()?.home.mode
                        {
                            match app.followed_keys() {
                                Some(source) => match source.list() {
                                    Ok(keys) => serde_json::json!({"ok": keys}),
                                    Err(crate::FollowedKeyError::Unavailable) => {
                                        serde_json::json!({"err": "unavailable"})
                                    }
                                },
                                None => serde_json::json!({"err": "no-app"}),
                            }
                        } else {
                            serde_json::json!({"err": "no-app"})
                        };
                        inv.granted(&watane_pkg::Grant::FollowedKeys, "followed-keys")?;
                        for (result_ty, result) in ty.results().zip(results) {
                            *result = super::json::decode(&result_ty, &value, "$")?;
                        }
                        Ok(())
                    },
                )?;
            }
        }
    }
    link_identity_sign(&mut linker, engine, &ty)?;
    link_picked_folder(&mut linker, engine, &ty)?;
    for manage_name in ["watane:host/manage@0.2.0"] {
        if m.world().manage
            && let Some(import) = ty.get_import(engine, manage_name)
        {
            let ComponentItem::ComponentInstance(instance) = import.ty else {
                return Err(HostError::Internal("manage is not an interface".into()).into());
            };
            let mut interface = linker.instance(manage_name)?;
            for (name, item) in instance.exports(engine) {
                if !matches!(item.ty, ComponentItem::ComponentFunc(_)) {
                    continue;
                }
                let function = name.to_owned();
                link_host_fn(
                    &mut interface,
                    name,
                    manage_name.ends_with("@0.2.0"),
                    move |mut ctx, ty, values, results| {
                        let args = ty
                            .params()
                            .zip(values)
                            .map(|((name, _), value)| {
                                Ok((name.to_owned(), super::json::encode(value)?))
                            })
                            .collect::<Result<serde_json::Map<_, _>, CallError>>()?;
                        let invocation = ctx.data().frame().invocation.clone();
                        let value = invocation.manage(
                            &mut ctx.data_mut().frame_mut().manages,
                            &function,
                            args.into(),
                        )?;
                        for (ty, result) in ty.results().zip(results) {
                            let encoded = if manage_name.ends_with("@0.2.0") {
                                match value.get("err") {
                                    Some(error) if function != "mods" && function != "request" => {
                                        serde_json::json!({"err": {"failure": error}})
                                    }
                                    _ if function == "mods" || function == "request" => {
                                        serde_json::json!({"ok": value})
                                    }
                                    _ => value.clone(),
                                }
                            } else {
                                value.clone()
                            };
                            *result = super::json::decode(&ty, &encoded, "$").map_err(|error| {
                                CallError::new(
                                    crate::CallCode::Trap,
                                    format!("watane:host/manage.{function}: {error}"),
                                )
                            })?;
                        }
                        Ok(())
                    },
                )?;
            }
        }
    }
    for outlet in &m.world().events {
        let Some(import) = ty.get_import(engine, &outlet.to_string()) else {
            continue;
        };
        let ComponentItem::ComponentInstance(instance) = import.ty else {
            return Err(HostError::Internal("outlet is not an interface".into()).into());
        };
        let mut interface = linker.instance(&outlet.to_string())?;
        for (name, item) in instance.exports(engine) {
            if let ComponentItem::ComponentFunc(func) = item.ty {
                let result_type = func.results().next();
                let collect = if v2 {
                    match result_type {
                        Some(wasmtime::component::types::Type::Result(result))
                            if func.results().len() == 1
                                && result.err().as_ref().is_some_and(super::has_refusal_code) =>
                        {
                            match result.ok() {
                                None => false,
                                Some(wasmtime::component::types::Type::List(_)) => true,
                                _ => {
                                    return Err(HostError::Internal(format!(
                                        "outlet {outlet}.{name} has an invalid result"
                                    ))
                                    .into());
                                }
                            }
                        }
                        _ => {
                            return Err(HostError::Internal(format!(
                                "outlet {outlet}.{name} must return result<_, code> or result<list<T>, code>"
                            ))
                            .into());
                        }
                    }
                } else {
                    result_type.is_some()
                };
                if collect {
                    // A collect (9.4). The host checks the compiled type
                    // itself (5.3): one result, a list.
                    let mut results = func.results();
                    if !v2
                        && !matches!(
                            (results.next(), results.next()),
                            (Some(wasmtime::component::types::Type::List(_)), None)
                        )
                    {
                        return Err(HostError::Internal(format!(
                            "outlet {outlet}.{name} must return nothing or a list"
                        ))
                        .into());
                    }
                    let collect_interface = outlet.clone();
                    let collect_function = name.to_owned();
                    if func.async_() {
                        interface.func_new_concurrent(
                            name,
                            move |accessor, ty, values, results| {
                                let result_type =
                                    ty.results().next().expect("checked collect result");
                                let args = ty
                                    .params()
                                    .zip(values)
                                    .map(|((name, _), value)| {
                                        Ok((name.to_owned(), super::json::encode(value)?))
                                    })
                                    .collect::<Result<serde_json::Map<_, _>, CallError>>();
                                let (invocation, refusal, active) = accessor.with(|mut store| {
                                    let frame = store.data_mut().frame();
                                    (
                                        frame.invocation.clone(),
                                        Arc::clone(&frame.refusal),
                                        frame.ensure_active(),
                                    )
                                });
                                let collect_interface = collect_interface.clone();
                                let collect_function = collect_function.clone();
                                Box::pin(async move {
                                    let answer_type = result_type.clone();
                                    let answer = match active.and(args) {
                                        Ok(args) => tokio::task::spawn_blocking(move || {
                                            invocation.collect(
                                                &collect_interface,
                                                &collect_function,
                                                args.into(),
                                                Some(&answer_type),
                                            )
                                        })
                                        .await
                                        .map_err(CallError::internal)
                                        .and_then(std::convert::identity),
                                        Err(error) => Err(error),
                                    };
                                    match answer {
                                        Ok((value, _answer_inbound)) => {
                                            results[0] = super::json::decode(
                                                &result_type,
                                                &serde_json::json!({"ok": value}),
                                                "$",
                                            )?;
                                        }
                                        Err(error) => {
                                            refusal.reject(error.clone());
                                            accessor.with(|mut store| {
                                                super::call::abort_refused_frame(
                                                    store.data_mut().frame_mut(),
                                                )
                                            });
                                            results[0] = refused_result(&result_type, &error)?;
                                        }
                                    }
                                    Ok(())
                                })
                            },
                        )?;
                    } else if v2 {
                        interface.func_new_async(name, move |mut cx, ty, values, results| {
                            let result_type = ty.results().next().expect("checked collect result");
                            let invocation = cx.data().frame().invocation.clone();
                            let refusal = Arc::clone(&cx.data().frame().refusal);
                            let active = cx.data().frame().ensure_active();
                            let args = ty
                                .params()
                                .zip(values)
                                .map(|((name, _), value)| {
                                    Ok((name.to_owned(), super::json::encode(value)?))
                                })
                                .collect::<Result<serde_json::Map<_, _>, CallError>>();
                            let collect_interface = collect_interface.clone();
                            let collect_function = collect_function.clone();
                            let answer_type = result_type.clone();
                            Box::new(async move {
                                let answer = match active.and(args) {
                                    Ok(args) => tokio::task::spawn_blocking(move || {
                                        invocation.collect(
                                            &collect_interface,
                                            &collect_function,
                                            args.into(),
                                            Some(&answer_type),
                                        )
                                    })
                                    .await
                                    .map_err(CallError::internal)
                                    .and_then(std::convert::identity),
                                    Err(error) => Err(error),
                                };
                                match answer {
                                    Ok((value, _answer_inbound)) => {
                                        results[0] = super::json::decode(
                                            &result_type,
                                            &serde_json::json!({"ok": value}),
                                            "$",
                                        )?;
                                    }
                                    Err(error) => {
                                        refusal.reject(error.clone());
                                        super::call::abort_refused_frame(cx.data_mut().frame_mut());
                                        results[0] = refused_result(&result_type, &error)?;
                                    }
                                }
                                Ok(())
                            })
                        })?;
                    } else {
                        link_host_fn(
                            &mut interface,
                            name,
                            false,
                            move |ctx, ty, values, results| {
                                let args = ty
                                    .params()
                                    .zip(values)
                                    .map(|((name, _), value)| {
                                        Ok((name.to_owned(), super::json::encode(value)?))
                                    })
                                    .collect::<Result<serde_json::Map<_, _>, CallError>>()?;
                                let invocation = ctx.data().frame().invocation.clone();
                                let (value, _answer_inbound) = invocation.collect(
                                    &collect_interface,
                                    &collect_function,
                                    args.into(),
                                    None,
                                )?;
                                for (ty, result) in ty.results().zip(results) {
                                    *result = super::json::decode(&ty, &value, "$").map_err(|error| {
                                    CallError::new(
                                        crate::CallCode::Trap,
                                        format!("{collect_interface}.{collect_function}: {error}"),
                                    )
                                })?;
                                }
                                Ok(())
                            },
                        )?;
                    }
                    continue;
                }
                let event_interface = outlet.to_string();
                let event_function = name.to_owned();
                let run = move |mut ctx: StoreContextMut<'_, Ctx>,
                                ty: ComponentFunc,
                                values: &[Val],
                                results: &mut [Val]| {
                    let args = ty
                        .params()
                        .zip(values)
                        .map(|((name, _), value)| {
                            Ok((name.to_owned(), super::json::encode(value)?))
                        })
                        .collect::<Result<serde_json::Map<_, _>, CallError>>()?;
                    let args = serde_json::Value::Object(args);
                    let entry_bytes = std::mem::size_of::<crate::bus::Emission>()
                        + event_interface.len()
                        + event_function.len()
                        + serde_json::to_vec(&args)
                            .map_err(CallError::internal)?
                            .len();
                    let data = ctx.data_mut();
                    let host = data.frame().invocation.chain.host()?;
                    let limits = &host.limits;
                    if data.frame().outbox.len() >= limits.outbox_events
                        || data.frame().outbox_bytes.saturating_add(entry_bytes)
                            > limits.outbox_bytes
                    {
                        return Err(CallError::limit(
                            crate::Limit::CallBuffer,
                            "call event outbox limit exceeded",
                        )
                        .into());
                    }
                    data.frame_mut().outbox_bytes += entry_bytes;
                    data.frame_mut().outbox.push(crate::bus::Emission {
                        interface: event_interface.clone(),
                        function: event_function.clone(),
                        args,
                    });
                    if v2 {
                        for (result_ty, slot) in ty.results().zip(results.iter_mut()) {
                            *slot = super::json::decode(
                                &result_ty,
                                &serde_json::json!({"ok": null}),
                                "$",
                            )?;
                        }
                    }
                    Ok(())
                };
                if func.async_() {
                    link_async_outlet_fn(&mut interface, name, run)?;
                } else {
                    link_host_fn(&mut interface, name, v2, run)?;
                }
            }
        }
    }
    for import in &m.world().calls {
        let Some(item) = ty.get_import(engine, &import.to_string()) else {
            continue;
        };
        let ComponentItem::ComponentInstance(instance) = item.ty else {
            return Err(HostError::Internal("call import is not an interface".into()).into());
        };
        let mut interface = linker.instance(&import.to_string())?;
        for (name, item) in instance.exports(engine) {
            if let ComponentItem::Resource(resource) = item.ty
                && super::host_resource_name(component, resource).is_none()
            {
                let resource_name = super::linked_resource_name(component, resource);
                let http_kind = resource_name.as_deref().and_then(|linked| {
                    if !linked.starts_with("wasi:http/types@0.3.") {
                        None
                    } else if linked.ends_with(".request") {
                        Some(true)
                    } else if linked.ends_with(".response") {
                        Some(false)
                    } else {
                        None
                    }
                });
                if let Some(request) = http_kind {
                    let ty = if request {
                        wasmtime::component::ResourceType::host::<wasmtime_wasi_http::p3::Request>()
                    } else {
                        wasmtime::component::ResourceType::host::<wasmtime_wasi_http::p3::Response>(
                        )
                    };
                    interface.resource(name, ty, move |mut cx, rep| {
                        if request {
                            cx.data_mut().table.delete(wasmtime::component::Resource::<
                                wasmtime_wasi_http::p3::Request,
                            >::new_own(
                                rep
                            ))?;
                        } else {
                            cx.data_mut().table.delete(wasmtime::component::Resource::<
                                wasmtime_wasi_http::p3::Response,
                            >::new_own(
                                rep
                            ))?;
                        }
                        Ok(())
                    })?;
                    continue;
                }
                let defining = resource_name
                    .and_then(|identity| {
                        identity
                            .rsplit_once('.')
                            .map(|(interface, _)| interface.to_owned())
                    })
                    .unwrap_or_else(|| import.to_string());
                link_mod_resource(&mut interface, &defining, name)?;
            }
            if let ComponentItem::ComponentFunc(func) = item.ty {
                let import = import.clone();
                let name_owned = name.to_owned();
                let workflow_status =
                    import.to_string() == "watane:workflow/workflow@0.1.0" && name == "status";
                if workflow_status {
                    interface.func_new_async(name, move |cx, ty, values, results| {
                        let inv = cx.data().frame().invocation.clone();
                        let cancel = Arc::clone(&cx.data().frame().cancel);
                        let refusal = Arc::clone(&cx.data().frame().refusal);
                        let import = import.clone();
                        let name = name_owned.clone();
                        let params = values.to_vec();
                        Box::new(async move {
                            if let Some(fakes) = &inv.chain.fakes {
                                let key = format!(
                                    "{}:{}/{}",
                                    import.namespace(),
                                    import.package(),
                                    import.interface()
                                );
                                let fake = fakes
                                    .get(&key)
                                    .and_then(|functions| functions.get(&name))
                                    .ok_or_else(|| {
                                        CallError::new(
                                            crate::CallCode::Trap,
                                            format!("no fake for {key}.{name}"),
                                        )
                                    })?;
                                results[0] = super::json::decode(
                                    &ty.results().next().expect("status result"),
                                    fake,
                                    "$",
                                )?;
                                return Ok(());
                            }
                            let returned = tokio::task::spawn_blocking(move || {
                                inv.nested_values(&import, &name, params, cancel)
                            })
                            .await
                            .map_err(CallError::internal)?;
                            match returned {
                                Ok((_, mut values)) => {
                                    results[0] = values.pop().ok_or_else(|| {
                                        wasmtime::Error::msg("workflow status returned no value")
                                    })?;
                                    Ok(())
                                }
                                Err(error) => answer_or_park(Err(error), refusal).await,
                            }
                        })
                    })?;
                    continue;
                }
                if func.async_() || func.results().any(|ty| super::json::has_async_result(&ty)) {
                    let object_link = import.namespace() == "mods"
                        && (func.params().any(|(_, ty)| has_mod_object(&ty, component))
                            || func.results().any(|ty| has_mod_object(&ty, component)));
                    interface.func_new_concurrent(
                        name,
                        move |accessor, ty, values, results| {
                            let import = import.clone();
                            let name = name_owned.clone();
                            Box::pin(async move {
                                let refusal = accessor.with(|mut store| {
                                    Arc::clone(&store.data_mut().frame().refusal)
                                });
                                let result: wasmtime::Result<()> = async {
                                    struct CancelNested(Option<Arc<crate::CallInterrupt>>);
                                    impl Drop for CancelNested {
                                        fn drop(&mut self) {
                                            if let Some(cancel) = self.0.take() {
                                                cancel.stop();
                                            }
                                        }
                                    }
                                    let (inv, parent_cancel) = accessor.with(|mut store| {
                                        let frame = store.data_mut().frame_mut();
                                        if import.namespace() == "mods" {
                                            frame.state.note_awaited_call(format!(
                                                "{}:{}/{}.{}",
                                                import.namespace(), import.package(), import.interface(), name
                                            ));
                                        }
                                        (frame.invocation.clone(), Arc::clone(&frame.cancel))
                                    });
                                    if let Some(fakes) = &inv.chain.fakes {
                                        let key = format!(
                                            "{}:{}/{}",
                                            import.namespace(),
                                            import.package(),
                                            import.interface()
                                        );
                                        let fake = fakes
                                            .get(&key)
                                            .and_then(|functions| functions.get(&name))
                                            .ok_or_else(|| {
                                                CallError::new(
                                                    crate::CallCode::Trap,
                                                    format!("no fake for {key}.{name}"),
                                                )
                                            });
                                        let faked = fake.and_then(|fake| {
                                            accessor.with(|mut store| {
                                                if let Some(ty) = ty.results().next() {
                                                    results[0] =
                                                        harness_fake::decode(&mut store, &ty, fake)
                                                            .map_err(|error| {
                                                                CallError::new(
                                                                    crate::CallCode::Trap,
                                                                    format!(
                                                                        "{key}.{name}: {error}"
                                                                    ),
                                                                )
                                                            })?;
                                                } else if !fake.is_null() {
                                                    return Err(CallError::new(
                                                        crate::CallCode::Trap,
                                                        format!(
                                                            "{key}.{name}: expected null result"
                                                        ),
                                                    ));
                                                }
                                                Ok(())
                                            })
                                        });
                                        return answer_or_park(faked, Arc::clone(&refusal)).await;
                                    }
                                    let host = inv.chain.host()?;
                                    let cancel = Arc::new(crate::CallInterrupt::new());
                                    parent_cancel.add_child(&cancel);
                                    let mut on_drop = CancelNested(Some(Arc::clone(&cancel)));
                                    host.register_async_pipe(
                                        inv.local.clone(),
                                        import.clone(),
                                        &cancel,
                                    );
                                    let consumer_identity = inv.identity.clone();
                                    let consumer_local = inv.local.clone();
                                    let pipe_interface = import.clone();
                                    let workflow_start = import.to_string()
                                        == "watane:workflow/workflow@0.1.0"
                                        && name == "start";
                                    let params = values.to_vec();
                                    if object_link {
                                        let is_object_method = name.starts_with("[method]");
                                        let mut fence_refusal = false;
                                        let wire_result: Result<Vec<Val>, CallError> = async {
                                            let mut method_wire = if name.starts_with("[method]") {
                                                let receiver = match params.first() {
                                                    Some(Val::Resource(receiver)) => *receiver,
                                                    _ => return Err(CallError::new(crate::CallCode::NoFunction, "method has no resource receiver")),
                                                };
                                                Some(accessor.with(|mut store| {
                                                    host.async_instances.relay().lock().expect("relay lock poisoned")
                                                        .lift_value(&mut store, &inv.identity, Val::Resource(receiver), &[])
                                                }).map_err(CallError::internal)?)
                                            } else { None };
                                            let method_receiver = method_wire.as_ref().map(|wire| {
                                                host.async_instances.relay().lock().expect("relay lock poisoned")
                                                    .method_maker(wire).map_err(|error| {
                                                        fence_refusal = true;
                                                        CallError::new(crate::CallCode::NotGranted, error.to_string())
                                                    })
                                            }).transpose()?;
                                            let (maker, compiled, function, _flight) = {
                                                let catalog = host.catalog.lock().expect("catalog lock poisoned");
                                                inv.fence_catalog(&catalog)?;
                                                let holder = catalog.mods.iter().find(|m| m.local == inv.local)
                                                    .ok_or_else(|| CallError::new(crate::CallCode::NotGranted, "holder was removed"))?;
                                                let (maker, linked_interface) = if let Some((maker_name, epoch, origin)) = &method_receiver {
                                                    let maker = catalog.mods.iter().find(|m|
                                                        m.identity == *maker_name && m.enabled && m.error.is_none()
                                                            && catalog.install_of(&m.local) == inv.chain.snapshot.install_of(&m.local))
                                                        .ok_or_else(|| {
                                                            fence_refusal = true;
                                                            CallError::new(crate::CallCode::NotGranted, format!("object maker {maker_name} is unavailable"))
                                                        })?;
                                                    let current_epoch = host.async_instances.relay().lock().expect("relay lock poisoned")
                                                        .maker_epoch(maker_name);
                                                    if current_epoch != *epoch {
                                                        fence_refusal = true;
                                                        return Err(CallError::new(crate::CallCode::NotGranted, "object maker was replaced"));
                                                    }
                                                    if let Some((origin_identity, origin_interface)) = origin {
                                                        let origin_holder = catalog.mods.iter().find(|m| m.identity == *origin_identity && m.enabled && m.error.is_none()
                                                            && catalog.install_of(&m.local) == inv.chain.snapshot.install_of(&m.local))
                                                            .ok_or_else(|| {
                                                                fence_refusal = true;
                                                                CallError::new(crate::CallCode::NotGranted, "object origin was removed")
                                                            })?;
                                                        if !super::call::call_granted_for(origin_holder, origin_interface, &maker.identity, host.is_preview()) {
                                                            fence_refusal = true;
                                                            return Err(CallError::new(crate::CallCode::NotGranted, "object creation grant was withdrawn"));
                                                        }
                                                    }
                                                    (maker, import.interface().to_owned())
                                                } else {
                                                    let link = holder.links.iter().find(|l|
                                                        matches!(l.kind, crate::LinkKind::Call) && l.interface == import)
                                                        .ok_or_else(|| CallError::new(crate::CallCode::NotGranted, "call link was withdrawn"))?;
                                                    let maker = catalog.mods.iter().find(|m|
                                                        link.provider.as_ref() == Some(&m.local) && m.enabled && m.error.is_none()
                                                            && catalog.install_of(&m.local) == inv.chain.snapshot.install_of(&m.local))
                                                        .ok_or_else(|| CallError::new(crate::CallCode::NotGranted, "maker is unavailable"))?;
                                                    if !super::call::call_granted_for(holder, &import, &maker.identity, host.is_preview()) {
                                                        return Err(CallError::new(crate::CallCode::NotGranted, "call grant was withdrawn"));
                                                    }
                                                    let linked = link.provider_interface.clone().ok_or_else(||
                                                        CallError::new(crate::CallCode::NoFunction, "provider interface is missing"))?;
                                                    (maker, linked.interface().to_owned())
                                                };
                                                let compiled = Arc::clone(inv.chain.snapshot.components.get(&maker.local)
                                                    .ok_or_else(|| CallError::new(crate::CallCode::NoFunction, "maker has no component"))?);
                                                let function = compiled.find(&format!("{}.{}", linked_interface, name), false)?.clone();
                                                let flight = if let Some(receiver) = method_wire.as_ref() {
                                                    host.async_instances.relay().lock().expect("relay lock poisoned")
                                                        .admit_method(receiver).map_err(|error| {
                                                            fence_refusal = true;
                                                            CallError::new(crate::CallCode::NotGranted, error.to_string())
                                                        })?
                                                } else {
                                                    host.async_instances.relay().lock().expect("relay lock poisoned")
                                                        .admit_call((inv.identity.clone(), import.clone()), maker.identity.clone())
                                                };
                                                (maker.local.clone(), compiled, function, flight)
                                            };
                                            let depth = inv.depth.saturating_add(1);
                                            if depth > host.limits.depth {
                                                return Err(CallError::limit(crate::Limit::Depth, "nested call depth exceeded"));
                                            }
                                            let maker_identity = inv.chain.snapshot.mods.iter().find(|m| m.local == maker)
                                                .ok_or_else(|| CallError::new(crate::CallCode::NoMod, "maker was removed"))?.identity.clone();
                                            let relay = Arc::clone(host.async_instances.relay());
                                            let holder_compiled = inv.chain.snapshot.components.get(&inv.local)
                                                .ok_or_else(|| CallError::new(crate::CallCode::NoFunction, "holder has no component"))?;
                                            let exports: Vec<_> = holder_compiled.resource_exports.iter().map(|(ty, resource)| {
                                                (*ty, relay.lock().expect("relay lock poisoned").payload(resource))
                                            }).collect();
                                            let param_types: Vec<_> = ty.params().map(|(_, ty)| ty).collect();
                                            let inbound = host.inbound.reserve(inv.identity.clone(), maker_identity.clone(),
                                                &params, &param_types, &host.limits)?;
                                            let wire = accessor.with(|mut store| {
                                                let mut relay = relay.lock().expect("relay lock poisoned");
                                                params.into_iter().enumerate().map(|(index, value)| {
                                                    if index == 0 && let Some(wire) = method_wire.take() {
                                                        return Ok(wire);
                                                    }
                                                    relay.lift_value(&mut store, &inv.identity, value, &exports)
                                                })
                                                    .collect::<wasmtime::Result<Vec<_>>>()
                                            }).map_err(CallError::internal)?;
                                            let mut nested = inv.clone();
                                            nested.local = maker;
                                            nested.identity = maker_identity.clone();
                                            nested.depth = depth;
                                            nested.link = true;
                                            nested.via = Some(import.clone());
                                            let frame_cancel = Arc::clone(&cancel);
                                            let frame = super::CallFrame {
                                                _inbound: Some(inbound),
                                                state: host.state.transaction(&maker_identity, &host.limits)?,
                                                caller: format!("mod:{}", inv.local),
                                                who: super::call::Who::Caller(crate::Caller::Mod(inv.local.clone())),
                                                identity: inv.identity.clone(),
                                                outbox: Vec::new(), outbox_bytes: 0, manages: Vec::new(),
                                                timer_effects: Vec::new(), timer_requested: false,
                                                firing_consumed: false, invocation: nested,
                                                folder_budget: crate::picked_folder::OperationBudget::default(),
                                                cancel: Arc::clone(&frame_cancel),
                                                refusal: super::Refusal::new(frame_cancel),
                                            };
                                            let returned = host.async_instances.invoke_wire(
                                                host.engine.as_ref().clone(), compiled, host.limits.clone(),
                                                maker_identity.clone(), host.call_token(&maker_identity), function, wire, frame,
                                                super::call::commit_async_frame,
                                            ).await?;
                                            accessor.with(|mut store| store.data_mut().frame().ensure_active())?;
                                            let lowered = accessor.with(|mut store| {
                                                let mut relay = relay.lock().expect("relay lock poisoned");
                                                returned.values.into_iter().map(|value|
                                                    relay.lower_value(&mut store, &inv.identity, value))
                                                    .collect::<wasmtime::Result<Vec<_>>>()
                                            }).map_err(CallError::internal)?;
                                            let _ = returned.timer_requested;
                                            Ok(lowered)
                                        }.await;
                                        let lowered = match wire_result {
                                            Err(error) if is_object_method && fence_refusal => {
                                                let gone = ty.results().next().and_then(|ty| object_gone_result(&ty));
                                                match gone {
                                                    Some(value) => vec![value],
                                                    None => return Err(wasmtime::Error::msg(format!("object method refused: {error}"))),
                                                }
                                            }
                                            other => answer_or_park(other, Arc::clone(&refusal)).await?,
                                        };
                                        for (to, from) in results.iter_mut().zip(lowered) { *to = from; }
                                        on_drop.0.take();
                                        return Ok(());
                                    }
                                    let (identity, mut returned) =
                                        tokio::task::spawn_blocking(move || {
                                            inv.nested_values(&import, &name, params, cancel)
                                        })
                                        .await
                                        .map_err(CallError::internal)??;
                                    let has_result = !returned.is_empty();
                                    let value = returned
                                        .pop()
                                        .unwrap_or(wasmtime::component::Val::Bool(false));
                                    let pipe_cancel =
                                        Arc::clone(on_drop.0.as_ref().expect("active nested call"));
                                    let mut result_inbound = None;
                                    let value = match value {
                                        wasmtime::component::Val::Stream(any) => {
                                            let budget = super::limits::PipeBudget::new(
                                                Arc::clone(&host.inbound),
                                                consumer_identity.clone(),
                                                identity.clone(),
                                                host.limits.clone(),
                                                &host,
                                                consumer_local.clone(),
                                                pipe_interface.clone(),
                                            );
                                            let budget = match budget {
                                                Ok(budget) => budget,
                                                Err(error) => {
                                                    host.async_instances
                                                        .close_value_async(
                                                            &identity,
                                                            wasmtime::component::Val::Stream(any),
                                                        )
                                                        .await?;
                                                    return Err(error.into());
                                                }
                                            };
                                            let pipe = host
                                                .async_instances
                                                .take_byte_stream_async(
                                                    &identity,
                                                    wasmtime::component::Val::Stream(any),
                                                )
                                                .await?;
                                            accessor.with(|mut store| -> wasmtime::Result<_> {
                                                let reader = pipe
                                                    .into_reader(
                                                        &mut store,
                                                        Arc::clone(&pipe_cancel),
                                                        budget,
                                                    )
                                                    .map_err(host_handle_error)?;
                                                Ok(wasmtime::component::Val::Stream(
                                                    reader
                                                        .try_into_stream_any(&mut store)
                                                        .map_err(host_handle_error)?,
                                                ))
                                            })?
                                        }
                                        wasmtime::component::Val::Future(any) => {
                                            let budget = super::limits::PipeBudget::new(
                                                Arc::clone(&host.inbound),
                                                consumer_identity.clone(),
                                                identity.clone(),
                                                host.limits.clone(),
                                                &host,
                                                consumer_local.clone(),
                                                pipe_interface.clone(),
                                            );
                                            let budget = match budget {
                                                Ok(budget) => budget,
                                                Err(error) => {
                                                    host.async_instances
                                                        .close_value_async(
                                                            &identity,
                                                            wasmtime::component::Val::Future(any),
                                                        )
                                                        .await?;
                                                    return Err(error.into());
                                                }
                                            };
                                            if workflow_start {
                                                let pipe = host
                                                    .async_instances
                                                    .take_workflow_future_async(
                                                        &identity,
                                                        wasmtime::component::Val::Future(any),
                                                    )
                                                    .await?;
                                                accessor.with(
                                                    |mut store| -> wasmtime::Result<_> {
                                                        let reader = pipe
                                                            .into_reader(
                                                                &mut store,
                                                                Arc::clone(&pipe_cancel),
                                                                budget,
                                                            )
                                                            .map_err(host_handle_error)?;
                                                        Ok(wasmtime::component::Val::Future(
                                                            reader
                                                                .try_into_future_any(&mut store)
                                                                .map_err(|error| error.context("workflow future: lower caller handle"))
                                                                .map_err(host_handle_error)?,
                                                        ))
                                                    },
                                                )?
                                            } else {
                                                let pipe = host
                                                    .async_instances
                                                    .take_byte_future_async(
                                                        &identity,
                                                        wasmtime::component::Val::Future(any),
                                                    )
                                                    .await?;
                                                accessor.with(
                                                    |mut store| -> wasmtime::Result<_> {
                                                        let reader = pipe
                                                            .into_reader(
                                                                &mut store,
                                                                Arc::clone(&pipe_cancel),
                                                                budget,
                                                            )
                                                            .map_err(host_handle_error)?;
                                                        Ok(wasmtime::component::Val::Future(
                                                            reader
                                                                .try_into_future_any(&mut store)
                                                                .map_err(host_handle_error)?,
                                                        ))
                                                    },
                                                )?
                                            }
                                        }
                                        wasmtime::component::Val::Result(Ok(Some(inner)))
                                            if matches!(&*inner, wasmtime::component::Val::Record(fields)
                                                if fields.first().is_some_and(|(_, value)| matches!(value, wasmtime::component::Val::Resource(_)))) =>
                                        {
                                            use wasmtime::component::{Resource, ResourceAny};
                                            let wasmtime::component::Val::Record(mut fields) = *inner else { unreachable!() };
                                            if fields.len() != 2 || fields[0].0 != "session" || fields[1].0 != "identity" {
                                                return Err(CallError::new(crate::CallCode::NotGranted, "invalid identified session hand-off").into());
                                            }
                                            let session = fields.remove(0).1;
                                            let wasmtime::component::Val::String(session_identity) = fields.remove(0).1 else {
                                                return Err(CallError::new(crate::CallCode::NotGranted, "invalid session identity").into());
                                            };
                                            let rep = host.async_instances.take_session_rep_async(&identity, session).await?;
                                            let Some(bridge) = host.v2_sessions.get(rep) else {
                                                return Err(CallError::new(crate::CallCode::NotGranted, "session ended before hand-off").into());
                                            };
                                            if bridge.identity.lock().expect("session identity lock").as_deref() != Some(session_identity.as_str()) {
                                                host.stop_v2_session(&bridge.id, serde_json::json!("gone"));
                                                host.v2_sessions.take_if_owned(rep, &identity);
                                                return Err(CallError::new(crate::CallCode::NotGranted, "session identity does not match the host session").into());
                                            }
                                            let target = crate::agent::ModRef {
                                                local: consumer_local.clone(),
                                                identity: consumer_identity.clone(),
                                            };
                                            if host.v2_sessions.handoff(rep, &identity, target).is_err() {
                                                host.stop_v2_session(&bridge.id, serde_json::json!("gone"));
                                                host.v2_sessions.take_if_owned(rep, &identity);
                                                return Err(CallError::new(crate::CallCode::NotGranted, "session cannot be handed off").into());
                                            }
                                            accessor.with(|mut store| -> wasmtime::Result<_> {
                                                let resource = ResourceAny::try_from_resource(
                                                    Resource::<crate::agent::v2::SessionMarker>::new_own(rep),
                                                    &mut store,
                                                )?;
                                                Ok(wasmtime::component::Val::Result(Ok(Some(Box::new(
                                                    wasmtime::component::Val::Record(vec![
                                                        ("session".into(), wasmtime::component::Val::Resource(resource)),
                                                        ("identity".into(), wasmtime::component::Val::String(session_identity)),
                                                    ]),
                                                )))))
                                            })?
                                        }
                                        wasmtime::component::Val::Result(Ok(Some(inner)))
                                            if matches!(
                                                &*inner,
                                                wasmtime::component::Val::Resource(_)
                                            ) =>
                                        {
                                            use wasmtime::component::{Resource, ResourceAny};
                                            let rep = host
                                                .async_instances
                                                .take_session_rep_async(&identity, *inner)
                                                .await?;
                                            let target = crate::agent::ModRef {
                                                local: consumer_local.clone(),
                                                identity: consumer_identity.clone(),
                                            };
                                            match host.v2_sessions.handoff(rep, &identity, target) {
                                                Ok(()) => {}
                                                Err(crate::agent::v2::HandoffError::Missing) => {
                                                    return Err(CallError::new(
                                                        crate::CallCode::NotGranted,
                                                        "session ended before hand-off",
                                                    )
                                                    .into());
                                                }
                                                Err(crate::agent::v2::HandoffError::Invalid) => {
                                                    if let Some(bridge) = host
                                                        .v2_sessions
                                                        .take_if_owned(rep, &identity)
                                                    {
                                                        bridge.finish(serde_json::json!("gone"));
                                                        host.stop_v2_session(
                                                            &bridge.id,
                                                            serde_json::json!("gone"),
                                                        );
                                                    }
                                                    return Err(CallError::new(
                                                        crate::CallCode::NotGranted,
                                                        "session cannot be handed off",
                                                    )
                                                    .into());
                                                }
                                            }
                                            accessor.with(|mut store| -> wasmtime::Result<_> {
                                                let resource =
                                                            ResourceAny::try_from_resource(
                                                                Resource::<
                                                                    crate::agent::v2::SessionMarker,
                                                                >::new_own(
                                                                    rep
                                                                ),
                                                                &mut store,
                                                            )?;
                                                Ok(wasmtime::component::Val::Result(Ok(Some(
                                                    Box::new(wasmtime::component::Val::Resource(
                                                        resource,
                                                    )),
                                                ))))
                                            })?
                                        }
                                        other => {
                                            // Hold the charge while passing this result to the
                                            // caller's lowering path. Sequential results must
                                            // not consume a task-lifetime allowance.
                                            if has_result {
                                                result_inbound = Some(host.inbound.reserve_value(
                                                    consumer_identity,
                                                    identity,
                                                    &other,
                                                    &ty.results().next().expect("checked result"),
                                                    &host.limits,
                                                )?);
                                            }
                                            other
                                        }
                                    };
                                    if let Some(slot) = results.first_mut() {
                                        *slot = value;
                                    }
                                    drop(result_inbound);
                                    // The callee returned. Its stream remains owned by the caller's store.
                                    on_drop.0.take();
                                    Ok(())
                                }
                                .await;
                                match result {
                                    Ok(()) => Ok(()),
                                    Err(error) => match split_host_error(error) {
                                        Ok(cause) => answer_or_park(Err(cause), refusal).await,
                                        Err(error) => Err(error),
                                    },
                                }
                            })
                        },
                    )?;
                    continue;
                }
                if v2
                    && !(import.to_string() == "watane:workflow/workflow@0.1.0" && name == "status")
                {
                    return Err(wasmtime::Error::msg(format!(
                        "0.2.0 nested call {name} must be an async import"
                    )));
                }
                link_host_fn(&mut interface, name, v2, move |ctx, ty, values, results| {
                    let args = ty
                        .params()
                        .zip(values)
                        .map(|((name, _), value)| {
                            Ok((name.to_owned(), super::json::encode(value)?))
                        })
                        .collect::<Result<serde_json::Map<_, _>, CallError>>()?;
                    let invocation = ctx.data().frame().invocation.clone();
                    let value = invocation.nested(&import, &name_owned, args.into())?;
                    let function_name = format!(
                        "{}:{}/{}.{name_owned}",
                        import.namespace(),
                        import.package(),
                        import.interface()
                    );
                    if ty.results().len() == 0 && !value.is_null() {
                        return Err(CallError::new(
                            crate::CallCode::Trap,
                            format!("{function_name}: expected null result"),
                        )
                        .into());
                    }
                    for (ty, result) in ty.results().zip(results) {
                        *result = super::json::decode(&ty, &value, "$").map_err(|error| {
                            CallError::new(
                                crate::CallCode::Trap,
                                format!("{function_name}: {error}"),
                            )
                        })?;
                    }
                    Ok(())
                })?;
            }
        }
    }
    link_v2_state_and_caller(&mut linker)?;
    link_reader_stream(&mut linker)?;
    Ok(linker)
}

fn caller_scope(ctx: &Ctx) -> Option<String> {
    if let Some(fixture) = preview_caller(ctx) {
        return fixture.scope;
    }
    let frame = ctx.frame();
    let inv = &frame.invocation;
    match (&frame.who, &inv.via) {
        (super::call::Who::Caller(crate::Caller::Mod(local)), Some(interface)) => {
            let host = inv.chain.host().ok()?;
            let catalog = host.catalog.lock().expect("catalog lock poisoned");
            if inv.fence_catalog(&catalog).is_err() {
                return None;
            }
            catalog
                .mods
                .iter()
                .find(|m| &m.local == local)
                .and_then(|m| {
                    if m.identity != frame.identity
                        || catalog.install_of(local) != inv.chain.snapshot.install_of(local)
                    {
                        return None;
                    }
                    if m.links.iter().any(|link| {
                        matches!(link.kind, crate::LinkKind::Call)
                            && &link.interface == interface
                            && link.provider.as_ref() == Some(&inv.local)
                    }) && super::call::call_granted_for(
                        m,
                        interface,
                        &inv.identity,
                        inv.chain.host().ok()?.is_preview(),
                    ) {
                        let key = format!(
                            "{}:{}/{}",
                            interface.namespace(),
                            interface.package(),
                            interface.interface()
                        );
                        m.request_scopes.get(&key).cloned()
                    } else {
                        None
                    }
                })
        }
        _ => None,
    }
}

fn preview_caller(ctx: &Ctx) -> Option<crate::preview_caller::PreviewCaller> {
    let frame = ctx.frame();
    if !matches!(frame.who, super::call::Who::Caller(crate::Caller::Page)) {
        return None;
    }
    frame
        .invocation
        .chain
        .host()
        .ok()?
        .preview_caller(&frame.invocation.local)
}

/// Typed state errors keep byte-list imports off Wasmtime's per-element `Val` path.
#[derive(Clone, Copy, wasmtime::component::ComponentType, wasmtime::component::Lower)]
#[component(enum)]
#[repr(u8)]
enum StateRefusalCode {
    #[component(name = "bad-request")]
    BadRequest,
    #[component(name = "no-mod")]
    NoMod,
    #[component(name = "no-function")]
    NoFunction,
    #[component(name = "disabled")]
    Disabled,
    #[component(name = "not-granted")]
    NotGranted,
    #[component(name = "conflict")]
    Conflict,
    #[component(name = "cancelled")]
    Cancelled,
    #[component(name = "trap")]
    Trap,
    #[component(name = "internal")]
    Internal,
    #[component(name = "limit-memory")]
    LimitMemory,
    #[component(name = "limit-handles")]
    LimitHandles,
    #[component(name = "limit-inbound")]
    LimitInbound,
    #[component(name = "limit-depth")]
    LimitDepth,
    #[component(name = "limit-state-size")]
    LimitStateSize,
    #[component(name = "limit-state-quota")]
    LimitStateQuota,
    #[component(name = "limit-call-buffer")]
    LimitCallBuffer,
    #[component(name = "limit-tool-calls")]
    LimitToolCalls,
}
impl From<crate::CallCode> for StateRefusalCode {
    fn from(code: crate::CallCode) -> Self {
        use crate::{CallCode, Limit};
        match code {
            CallCode::BadRequest => Self::BadRequest,
            CallCode::NoMod => Self::NoMod,
            CallCode::NoFunction => Self::NoFunction,
            CallCode::Disabled => Self::Disabled,
            CallCode::NotGranted => Self::NotGranted,
            CallCode::Conflict => Self::Conflict,
            CallCode::Cancelled => Self::Cancelled,
            CallCode::Trap => Self::Trap,
            CallCode::Internal => Self::Internal,
            CallCode::Limit(Limit::Memory) => Self::LimitMemory,
            CallCode::Limit(Limit::Handles) => Self::LimitHandles,
            CallCode::Limit(Limit::Inbound) => Self::LimitInbound,
            CallCode::Limit(Limit::Depth) => Self::LimitDepth,
            CallCode::Limit(Limit::StateSize) => Self::LimitStateSize,
            CallCode::Limit(Limit::StateQuota) => Self::LimitStateQuota,
            CallCode::Limit(Limit::CallBuffer) => Self::LimitCallBuffer,
            CallCode::Limit(Limit::ToolCalls) => Self::LimitToolCalls,
        }
    }
}
#[derive(Clone, Copy, wasmtime::component::ComponentType, wasmtime::component::Lower)]
#[component(variant)]
enum StatePutError {
    #[component(name = "conflict")]
    #[allow(
        dead_code,
        reason = "WIT exposes conflict, but this handler only returns refusals"
    )]
    Conflict,
    #[component(name = "refused")]
    Refused(StateRefusalCode),
}

fn link_v2_state_and_caller(linker: &mut Linker<Ctx>) -> wasmtime::Result<()> {
    let mut info = linker.instance("watane:host/host-info@0.2.0")?;
    link_host_fn(&mut info, "generation", true, |cx, ty, _, results| {
        let inv = &cx.data().frame().invocation;
        let generation = if inv.chain.fakes.is_some() {
            1
        } else {
            inv.chain.host()?.generation
        };
        write_json_result(&ty, results, &serde_json::json!({"ok": generation}))
    })?;
    let mut state = linker.instance("watane:host/state@0.2.0")?;
    if std::env::var_os("S611_TYPED").is_some() {
        state.func_wrap(
            "get",
            |mut cx: StoreContextMut<'_, Ctx>, (key,): (String,)| {
                let answer = (|| -> Result<Option<Vec<u8>>, CallError> {
                    cx.data().frame().ensure_active()?;
                    cx.data().frame().invocation.storage()?;
                    cx.data_mut().frame_mut().state.get(&key)
                })();
                Ok((match answer {
                    Ok(value) => Ok(value),
                    Err(error) => {
                        cx.data().frame().refusal.reject(error.clone());
                        super::call::abort_refused_frame(cx.data_mut().frame_mut());
                        Err(StatePutError::Refused(error.code.into()))
                    }
                },))
            },
        )?;
    } else {
        link_host_fn(&mut state, "get", true, |mut cx, ty, values, results| {
            let [Val::String(key)] = values else {
                return Err(wasmtime::Error::msg("state.get argument"));
            };
            cx.data().frame().invocation.storage()?;
            let s611_start = std::time::Instant::now();
            let value = cx.data_mut().frame_mut().state.get(key)?;
            let s611_store = s611_start.elapsed();
            let size = value.as_ref().map_or(0, Vec::len);
            let json = serde_json::json!({"ok": value});
            let s611_json = s611_start.elapsed();
            let answer = write_json_result(&ty, results, &json);
            if std::env::var_os("S611_TRACE").is_some() {
                eprintln!(
                    "S611 linker bytes={} store_ns={} json_ns={} decode_ns={}",
                    size,
                    s611_store.as_nanos(),
                    (s611_json - s611_store).as_nanos(),
                    (s611_start.elapsed() - s611_json).as_nanos()
                );
            }
            answer
        })?;
    }
    state.func_wrap(
        "put",
        |mut cx: StoreContextMut<'_, Ctx>, (key, bytes): (String, Vec<u8>)| {
            let answer = (|| -> Result<(), CallError> {
                cx.data().frame().ensure_active()?;
                cx.data().frame().invocation.storage()?;
                cx.data_mut().frame_mut().state.put(key, bytes)
            })();
            Ok((match answer {
                Ok(()) => Ok(()),
                Err(error) => {
                    cx.data().frame().refusal.reject(error.clone());
                    super::call::abort_refused_frame(cx.data_mut().frame_mut());
                    Err(StatePutError::Refused(error.code.into()))
                }
            },))
        },
    )?;
    link_host_fn(&mut state, "delete", true, |mut cx, ty, values, results| {
        let [Val::String(key)] = values else {
            return Err(wasmtime::Error::msg("state.delete argument"));
        };
        cx.data().frame().invocation.storage()?;
        cx.data_mut().frame_mut().state.delete(key.clone());
        write_json_result(&ty, results, &serde_json::json!({"ok": null}))
    })?;
    link_host_fn(&mut state, "commit", true, |mut cx, ty, _, results| {
        cx.data().frame().invocation.storage()?;
        let value = match super::call::commit_async_frame(cx.data_mut().frame_mut()) {
            Ok(_) => serde_json::json!({"ok": null}),
            Err(error) if error.code == crate::CallCode::Conflict => {
                serde_json::json!({"err": "conflict"})
            }
            Err(error) => return Err(error.into()),
        };
        write_json_result(&ty, results, &value)
    })?;
    let mut caller = linker.instance("watane:host/caller@0.2.0")?;
    for function in [
        "who",
        "identity",
        "self-identity",
        "connection",
        "request-scope",
    ] {
        link_host_fn(&mut caller, function, true, move |cx, ty, _, results| {
            let frame = cx.data().frame();
            let value = match function {
                "who" => serde_json::json!(preview_caller(cx.data()).map_or_else(
                    || frame.caller.clone(),
                    |fixture| format!("mod:{}", fixture.caller)
                )),
                "identity" => serde_json::json!(preview_caller(cx.data()).map_or_else(
                    || {
                        matches!(frame.who, super::call::Who::Caller(crate::Caller::Agent(_)))
                            .then(|| frame.invocation.chain.agent.as_ref())
                            .flatten()
                            .and_then(|run| run.session_identity.clone())
                            .unwrap_or_else(|| frame.identity.clone())
                    },
                    |fixture| format!("local/{}", fixture.caller)
                )),
                "self-identity" => serde_json::json!(frame.invocation.identity),
                "connection" => serde_json::json!(if matches!(
                    frame.who,
                    super::call::Who::Caller(crate::Caller::Page)
                ) {
                    frame.invocation.chain.connection.clone()
                } else {
                    None
                }),
                "request-scope" => serde_json::json!(caller_scope(cx.data())),
                _ => unreachable!(),
            };
            write_json_result(&ty, results, &serde_json::json!({"ok": value}))
        })?;
    }
    caller.func_wrap(
        "cancelled",
        |cx: wasmtime::StoreContextMut<'_, Ctx>, (): ()| Ok((cx.data().frame().cancel.load(),)),
    )?;
    caller.func_wrap_concurrent("on-cancel", |accessor, (): ()| {
        Box::pin(async move {
            let signal = accessor.with(|mut a| Arc::clone(&a.data_mut().frame().cancel));
            signal.cancelled().await;
            Ok(())
        })
    })?;
    let mut timers = linker.instance("watane:host/timers@0.2.0")?;
    for function in ["after", "cancel", "firing-origin"] {
        link_host_fn(
            &mut timers,
            function,
            true,
            move |mut cx, ty, values, results| {
                let frame = cx.data_mut().frame_mut();
                let inv = frame.invocation.clone();
                // A Harness does not schedule 0.2 timers without an explicit
                // firing-origin fake. Refuse the durable library's timers at
                // the import, before a later start can wait for an unarmed
                // check timer forever.
                if function == "after"
                    && inv.chain.fakes.as_ref().is_some_and(|fakes| {
                        !fakes
                            .get("watane:host/timers")
                            .is_some_and(|functions| functions.contains_key("firing-origin"))
                    })
                    && matches!(values.first(), Some(Val::String(id)) if id.starts_with("wf:") || id.starts_with("wc:"))
                {
                    return Err(wasmtime::Error::msg(
                        "Harness workflow requires a watane:host/timers firing-origin fake",
                    ));
                }
                if function == "firing-origin"
                    && let Some(fakes) = inv.chain.fakes.as_ref()
                {
                    if let Some(fake) = fakes
                        .get("watane:host/timers")
                        .and_then(|functions| functions.get(function))
                    {
                        return write_json_result(&ty, results, fake);
                    }
                    return write_json_result(&ty, results, &serde_json::json!({"ok": null}));
                }
                let value = crate::agent::stage_async_timer(
                    &inv,
                    function,
                    values,
                    &mut frame.timer_effects,
                )?;
                if !frame.timer_effects.is_empty() {
                    frame.timer_requested = true;
                }
                for (result_ty, slot) in ty.results().zip(results) {
                    *slot = decode_host_value(&result_ty, &value, function != "after")?;
                }
                Ok(())
            },
        )?;
    }
    Ok(())
}

fn reader_error(error: super::reader_stream::Error) -> &'static str {
    use super::reader_stream::Error;
    match error {
        Error::BadKey => "bad-key",
        Error::Unknown => "unknown",
        Error::TooLarge => "too-large",
        Error::TimedOut => "timed-out",
        Error::ReaderGone => "reader-gone",
        Error::Replaced => "replaced",
    }
}

/// Typed lifting keeps a byte-list write near its actual byte size (S460).
#[derive(wasmtime::component::ComponentType, wasmtime::component::Lower)]
#[component(variant)]
enum ReaderWriteError {
    #[component(name = "bad-key")]
    BadKey,
    #[component(name = "unknown")]
    Unknown,
    #[component(name = "not-page")]
    NotPage,
    #[component(name = "too-large")]
    TooLarge,
    #[component(name = "timed-out")]
    TimedOut,
    #[component(name = "reader-gone")]
    ReaderGone,
    #[component(name = "replaced")]
    Replaced,
    #[component(name = "refused")]
    Refused(StateRefusalCode),
}

impl From<super::reader_stream::Error> for ReaderWriteError {
    fn from(error: super::reader_stream::Error) -> Self {
        use super::reader_stream::Error;
        match error {
            Error::BadKey => Self::BadKey,
            Error::Unknown => Self::Unknown,
            Error::TooLarge => Self::TooLarge,
            Error::TimedOut => Self::TimedOut,
            Error::ReaderGone => Self::ReaderGone,
            Error::Replaced => Self::Replaced,
        }
    }
}

fn malformed_reader_write_fake() -> wasmtime::Error {
    wasmtime::Error::msg(
        "reader-stream.write fake: expected variant { bad-key, unknown, not-page, too-large, timed-out, reader-gone, replaced, refused(code) }",
    )
}

fn fake_reader_write(value: &serde_json::Value) -> wasmtime::Result<Result<(), ReaderWriteError>> {
    let Some(object) = value.as_object().filter(|object| object.len() == 1) else {
        return Err(malformed_reader_write_fake());
    };
    if object.get("ok") == Some(&serde_json::Value::Null) {
        return Ok(Ok(()));
    }
    let error = match object.get("err") {
        Some(serde_json::Value::String(name)) => match name.as_str() {
            "bad-key" => ReaderWriteError::BadKey,
            "unknown" => ReaderWriteError::Unknown,
            "not-page" => ReaderWriteError::NotPage,
            "too-large" => ReaderWriteError::TooLarge,
            "timed-out" => ReaderWriteError::TimedOut,
            "reader-gone" => ReaderWriteError::ReaderGone,
            "replaced" => ReaderWriteError::Replaced,
            _ => {
                return Err(malformed_reader_write_fake());
            }
        },
        Some(serde_json::Value::Object(variant)) if variant.len() == 1 => {
            let Some(name) = variant.get("refused").and_then(serde_json::Value::as_str) else {
                return Err(malformed_reader_write_fake());
            };
            let Some(code) = refusal_code(name) else {
                return Err(malformed_reader_write_fake());
            };
            ReaderWriteError::Refused(code.into())
        }
        _ => {
            return Err(malformed_reader_write_fake());
        }
    };
    Ok(Err(error))
}

#[cfg(test)]
#[test]
fn s460_malformed_reader_write_fake_names_expected_variant_cases() {
    for value in [
        serde_json::json!({"err": "not-a-reader-error"}),
        serde_json::json!({"err": {"other": "bad-key"}}),
        serde_json::json!({"err": {"refused": "not-a-refusal"}}),
        serde_json::json!({"ok": 3}),
        serde_json::json!({"ok": null, "err": "bad-key"}),
    ] {
        let Err(error) = fake_reader_write(&value) else {
            panic!("expected malformed fake to fail: {value}");
        };
        let message = error.to_string();
        assert!(message.contains("expected variant"), "{message}");
        for case in [
            "bad-key",
            "unknown",
            "not-page",
            "too-large",
            "timed-out",
            "reader-gone",
            "replaced",
            "refused(code)",
        ] {
            assert!(message.contains(case), "missing {case}: {message}");
        }
    }
}

// HOST-F-85 (part): every host write error and offline fake maps to its own WIT case.
#[cfg(test)]
#[test]
fn s460_reader_write_error_cases_are_exact() {
    use super::reader_stream::Error;
    for (name, host_error, fake_error) in [
        ("bad-key", Some(Error::BadKey), ReaderWriteError::BadKey),
        ("unknown", Some(Error::Unknown), ReaderWriteError::Unknown),
        ("not-page", None, ReaderWriteError::NotPage),
        (
            "too-large",
            Some(Error::TooLarge),
            ReaderWriteError::TooLarge,
        ),
        (
            "timed-out",
            Some(Error::TimedOut),
            ReaderWriteError::TimedOut,
        ),
        (
            "reader-gone",
            Some(Error::ReaderGone),
            ReaderWriteError::ReaderGone,
        ),
        (
            "replaced",
            Some(Error::Replaced),
            ReaderWriteError::Replaced,
        ),
    ] {
        if let Some(host_error) = host_error {
            assert_eq!(reader_error(host_error), name);
        }
        let Ok(Err(actual)) = fake_reader_write(&serde_json::json!({"err": name})) else {
            panic!("fake must decode {name}");
        };
        assert_eq!(
            std::mem::discriminant(&actual),
            std::mem::discriminant(&fake_error),
            "fake mapped {name} to another WIT case"
        );
    }
    assert!(matches!(
        fake_reader_write(&serde_json::json!({"err": {"refused": "cancelled"}})),
        Ok(Err(ReaderWriteError::Refused(StateRefusalCode::Cancelled)))
    ));
    assert!(
        fake_reader_write(&serde_json::json!({
            "err": {"refused": "cancelled", "replaced": null}
        }))
        .is_err()
    );
}

fn link_reader_stream(linker: &mut Linker<Ctx>) -> wasmtime::Result<()> {
    use wasmtime::component::StreamReader;
    let mut interface = linker.instance("watane:host/reader-stream@0.2.0")?;
    link_host_fn(&mut interface, "open", true, |cx, ty, values, results| {
        let [Val::String(key)] = values else {
            return Err(wasmtime::Error::msg("reader-stream.open argument"));
        };
        let frame = cx.data().frame();
        let value = match frame
            .invocation
            .chain
            .host()?
            .reader_streams
            .open(&frame.invocation.identity, key)
        {
            Ok(()) => serde_json::json!({"ok": null}),
            Err(error) => serde_json::json!({"err": reader_error(error)}),
        };
        write_json_result(&ty, results, &value)
    })?;
    link_host_fn(&mut interface, "close", true, |cx, ty, values, results| {
        let [Val::String(key)] = values else {
            return Err(wasmtime::Error::msg("reader-stream.close argument"));
        };
        let frame = cx.data().frame();
        let value = match frame
            .invocation
            .chain
            .host()?
            .reader_streams
            .close(&frame.invocation.identity, key)
        {
            Ok(()) => serde_json::json!({"ok": null}),
            Err(error) => serde_json::json!({"err": reader_error(error)}),
        };
        write_json_result(&ty, results, &value)
    })?;
    link_host_fn(
        &mut interface,
        "attach",
        true,
        |mut cx, ty, values, results| {
            let [Val::String(key)] = values else {
                return Err(wasmtime::Error::msg("reader-stream.attach argument"));
            };
            let frame = cx.data().frame();
            let inv = frame.invocation.clone();
            let harness = inv
                .chain
                .fakes
                .as_ref()
                .is_some_and(|fakes| fakes.contains_key("watane:host/reader-stream"));
            let connection = if harness {
                Some("harness")
            } else if matches!(frame.who, super::call::Who::Caller(crate::Caller::Page)) {
                inv.chain.connection.as_deref().filter(|connection| {
                    inv.chain
                        .host()
                        .is_ok_and(|host| host.page_connection_live(connection, &inv.local))
                })
            } else {
                None
            };
            let Some(connection) = connection else {
                return write_json_result(&ty, results, &serde_json::json!({"err": "not-page"}));
            };
            let answer = inv
                .chain
                .host()?
                .reader_streams
                .attach(&inv.identity, key, connection);
            match answer {
                Ok((generation, source)) => {
                    let stream =
                        StreamReader::new(&mut cx, source)?.try_into_stream_any(&mut cx)?;
                    if harness {
                        inv.chain.host()?.reader_streams.finish_harness(
                            &inv.identity,
                            key,
                            generation,
                        );
                    }
                    results[0] = Val::Result(Ok(Some(Box::new(Val::Record(vec![
                        ("reader".into(), Val::U64(generation)),
                        ("body".into(), Val::Stream(stream)),
                    ])))));
                    Ok(())
                }
                Err(error) => write_json_result(
                    &ty,
                    results,
                    &serde_json::json!({"err": reader_error(error)}),
                ),
            }
        },
    )?;
    interface.func_wrap_concurrent("write", |accessor, (key, reader, bytes, timeout_ms): (String, u64, Vec<u8>, u32)| {
        Box::pin(async move {
            let (active, host, owner, cancel, fake) = accessor.with(|mut store| {
                let frame = store.data_mut().frame_mut();
                (frame.ensure_active(), frame.invocation.chain.host(),
                 frame.invocation.identity.clone(), Arc::clone(&frame.cancel),
                 frame.invocation.chain.fakes.as_ref()
                    .and_then(|fakes| fakes.get("watane:host/reader-stream"))
                    .and_then(|functions| functions.get("write")).cloned())
            });
            if let Err(error) = active {
                return Ok((Err(ReaderWriteError::Refused(error.code.into())),));
            }
            let host = host?;
            if let Some(fake) = fake {
                return Ok((fake_reader_write(&fake)?,));
            }
            let answer = tokio::select! {
                result = host.reader_streams.write(&owner, &key, reader, bytes, timeout_ms) => result.map_err(ReaderWriteError::from),
                _ = cancel.cancelled() => Err(ReaderWriteError::Refused(StateRefusalCode::Cancelled)),
            };
            Ok((answer,))
        })
    })?;
    interface.func_new_concurrent("reader-ended", |accessor, ty, values, results| {
        let parsed = match values {
            [Val::String(key), Val::U64(reader)] => Ok((key.clone(), *reader)),
            _ => Err(wasmtime::Error::msg("reader-stream.reader-ended arguments")),
        };
        Box::pin(async move {
            let (active, host, owner, cancel, fake) = accessor.with(|mut store| {
                let frame = store.data_mut().frame_mut();
                (frame.ensure_active(), frame.invocation.chain.host(),
                 frame.invocation.identity.clone(), Arc::clone(&frame.cancel),
                 frame.invocation.chain.fakes.as_ref()
                    .and_then(|fakes| fakes.get("watane:host/reader-stream"))
                    .and_then(|functions| functions.get("reader-ended")).cloned())
            });
            if let Err(error) = active {
                return write_json_result(&ty, results,
                    &serde_json::json!({"err": {"refused": refusal_case(error.code)}}));
            }
            let host = host?;
            let (key, reader) = parsed?;
            if let Some(fake) = fake {
                return write_json_result(&ty, results, &fake);
            }
            let answer = tokio::select! {
                result = host.reader_streams.reader_ended(&owner, &key, reader) => match result {
                    Ok(super::reader_stream::End::ReaderGone) => serde_json::json!({"ok": "reader-gone"}),
                    Ok(super::reader_stream::End::Replaced) => serde_json::json!({"ok": "replaced"}),
                    Err(error) => serde_json::json!({"err": reader_error(error)}),
                },
                _ = cancel.cancelled() => serde_json::json!({"err": {"refused": "cancelled"}}),
            };
            write_json_result(&ty, results, &answer)
        })
    })?;
    Ok(())
}
/// The first 0.2.0 agent resource: a Claude session keeps its host-side state
/// across the instance's calls, and its source is read as component handles.
fn link_agent_v2(
    linker: &mut Linker<Ctx>,
    engine: &Engine,
    component: &Component,
) -> wasmtime::Result<()> {
    use crate::agent::v2::{self, SessionMarker, SessionToolsMarker, ToolsetMarker};
    use crate::agent::v2_accounts;
    use wasmtime::component::{FutureReader, ResourceType, StreamReader};

    let ty = component.component_type();
    for interface_name in AGENT_IMPORTS_V2 {
        let Some(import) = ty.get_import(engine, interface_name) else {
            continue;
        };
        let ComponentItem::ComponentInstance(instance) = import.ty else {
            return Err(
                HostError::Internal(format!("{interface_name} is not an interface")).into(),
            );
        };
        let short = interface_name
            .trim_start_matches("watane:host/")
            .trim_end_matches("@0.2.0");
        let mut interface = linker.instance(interface_name)?;
        if matches!(
            short,
            "claude-session" | "claude-code" | "claude-code-shell"
        ) && instance.get_export(engine, "session").is_some()
        {
            interface.resource(
                "session",
                ResourceType::host::<SessionMarker>(),
                |ctx, rep| {
                    let host = ctx.data().frame().invocation.chain.host()?;
                    if let Some(bridge) = host.v2_sessions.get(rep) {
                        host.stop_v2_session(&bridge.id, serde_json::json!("gone"));
                        host.v2_sessions.remove(rep);
                    }
                    Ok(())
                },
            )?;
        }
        if short == "agent-tools" && instance.get_export(engine, "toolset").is_some() {
            interface.resource(
                "toolset",
                ResourceType::host::<ToolsetMarker>(),
                |ctx, rep| {
                    let host = ctx.data().frame().invocation.chain.host()?;
                    if let Some(bridge) = host.v2_toolsets.remove(rep) {
                        host.close_handle(&bridge.id);
                    }
                    Ok(())
                },
            )?;
        }
        if short == "agent-tools" && instance.get_export(engine, "session-tools").is_some() {
            interface.resource(
                "session-tools",
                ResourceType::host::<SessionToolsMarker>(),
                |ctx, rep| {
                    ctx.data()
                        .frame()
                        .invocation
                        .chain
                        .host()?
                        .v2_toolsets
                        .remove_session(rep);
                    Ok(())
                },
            )?;
        }
        for (function, item) in instance.exports(engine) {
            if !matches!(item.ty, ComponentItem::ComponentFunc(_)) {
                continue;
            }
            match short {
                "accounts" if function == "send" => {
                    link_host_fn(
                        &mut interface,
                        function,
                        true,
                        move |mut ctx, ty, values, results| {
                            let inv = ctx.data().frame().invocation.clone();
                            let started =
                                match v2_accounts::start(ctx.as_context_mut(), inv, values)? {
                                    Ok(started) => started,
                                    Err(error) => {
                                        return write_json_result(&ty, results, &error.value());
                                    }
                                };
                            let progress =
                                StreamReader::new(&mut ctx, v2::ChannelStream(started.progress))?
                                    .try_into_stream_any(&mut ctx)?;
                            let response = FutureReader::new(
                                &mut ctx,
                                v2_accounts::ResponseFuture {
                                    rx: started.response,
                                    live: started.live,
                                    id: started.id,
                                    delivered: false,
                                },
                            )?
                            .try_into_future_any(&mut ctx)?;
                            results[0] = Val::Result(Ok(Some(Box::new(Val::Record(vec![
                                ("progress".into(), Val::Stream(progress)),
                                ("response".into(), Val::Future(response)),
                            ])))));
                            Ok(())
                        },
                    )?;
                }
                "claude-code" | "claude-code-shell"
                    if function == "start" || function == "start-with-tools" =>
                {
                    let shell = short == "claude-code-shell";
                    let with_tools = function == "start-with-tools";
                    link_host_fn(
                        &mut interface,
                        function,
                        true,
                        move |mut ctx, ty, values, results| {
                            let inv = ctx.data().frame().invocation.clone();
                            let selected_toolset = if with_tools {
                                let Some(Val::Resource(resource)) = values.get(1) else {
                                    return Err(CallError::internal(
                                        "start-with-tools lacks a toolset",
                                    )
                                    .into());
                                };
                                let rep =
                                    resource.try_into_resource::<ToolsetMarker>(&mut ctx)?.rep();
                                let host = inv.chain.host()?;
                                let Some(bridge) = host.v2_toolsets.get(rep) else {
                                    return write_json_result(
                                        &ty,
                                        results,
                                        &serde_json::json!({"err":{"refused":"not-granted"}}),
                                    );
                                };
                                if bridge.owner != inv.me() || bridge.origin != inv.origin {
                                    return write_json_result(
                                        &ty,
                                        results,
                                        &serde_json::json!({"err":{"refused":"not-granted"}}),
                                    );
                                }
                                Some(bridge.id.clone())
                            } else {
                                None
                            };
                            let grant = if shell {
                                watane_pkg::Grant::ClaudeCodeShell
                            } else {
                                watane_pkg::Grant::ClaudeCode
                            };
                            inv.granted(
                                &grant,
                                if shell {
                                    "claude-code-shell"
                                } else {
                                    "claude-code"
                                },
                            )?;
                            let kind = if shell {
                                crate::agent::claude::launch::Kind::Shell
                            } else {
                                crate::agent::claude::launch::Kind::Code
                            };
                            let (id, mut launch, shell) =
                                match crate::agent::claude::start_v2(&inv, kind, values)? {
                                    crate::agent::claude::PreparedStart::Refused(answer) => {
                                        return write_json_result(&ty, results, &answer);
                                    }
                                    crate::agent::claude::PreparedStart::Ready {
                                        id,
                                        launch,
                                        shell,
                                    } => (id, launch, shell),
                                };
                            if let Some(handle) = selected_toolset {
                                if launch.agent_handle.is_some() {
                                    return write_json_result(
                                        &ty,
                                        results,
                                        &serde_json::json!({"err":{"bad-launch":{"field":"agent-handle","reason":"start-with-tools takes the toolset resource"}}}),
                                    );
                                }
                                let mut new_launch = (*launch).clone();
                                new_launch.agent_handle = Some(handle);
                                launch = Arc::new(new_launch);
                            }
                            let rep = inv.chain.host()?.v2_sessions.next();
                            let (bridge, progress_rx, session_rx) = v2::SessionBridge::new(
                                rep,
                                id.clone(),
                                inv.me(),
                                inv.origin.clone(),
                            );
                            let identity = with_tools.then(v2::session_identity);
                            *bridge.identity.lock().expect("session identity lock") =
                                identity.clone();
                            inv.chain.host()?.apply_claude_v2(
                                &inv,
                                id.clone(),
                                launch,
                                shell,
                                bridge,
                            );
                            inv.chain.immediate(super::call::Immediate::Session {
                                rep,
                                id: id.clone(),
                            });
                            let progress = StreamReader::new(
                                &mut ctx,
                                v2::ProgressStream {
                                    rx: progress_rx,
                                    host: Arc::downgrade(&inv.chain.host()?),
                                    id: id.clone(),
                                    session_rep: Some(rep),
                                },
                            )?
                            .try_into_stream_any(&mut ctx)?;
                            let session_future = v2::SessionFuture {
                                rx: session_rx,
                                host: Arc::downgrade(&inv.chain.host()?),
                                rep,
                                delivered: false,
                            };
                            let session = if let Some(identity) = identity {
                                FutureReader::new(
                                    &mut ctx,
                                    v2::IdentifiedSessionFuture {
                                        inner: session_future,
                                        identity,
                                    },
                                )?
                                .try_into_future_any(&mut ctx)?
                            } else {
                                FutureReader::new(&mut ctx, session_future)?
                                    .try_into_future_any(&mut ctx)?
                            };
                            results[0] = Val::Result(Ok(Some(Box::new(Val::Record(vec![
                                ("progress".into(), Val::Stream(progress)),
                                ("session".into(), Val::Future(session)),
                            ])))));
                            Ok(())
                        },
                    )?;
                }
                "claude-session" => {
                    let function = function.to_owned();
                    if function != "[method]session.events" {
                        interface.func_new_concurrent(
                            &function.clone(),
                            move |accessor, ty, values, results| {
                                let function = function.clone();
                                Box::pin(async move {
                                    accessor.with(|mut store| -> wasmtime::Result<()> {
                                        let Some(Val::Resource(resource)) = values.first() else {
                                            return Err(CallError::internal(
                                                "session method lacks a resource",
                                            )
                                            .into());
                                        };
                                        let rep = resource
                                            .try_into_resource::<SessionMarker>(&mut store)?
                                            .rep();
                                        // Consume the lifted borrow before a cancellation
                                        // refusal. Leaving it in `values` traps Wasmtime when
                                        // the cancelled guest task ends.
                                        let frame = store.data_mut().frame_mut();
                                        if refuse_inactive_concurrent(frame, &ty, results)? {
                                            return Ok(());
                                        }
                                        let inv = frame.invocation.clone();
                                        let bridge = match inv.chain.host()?.v2_sessions.get_owned(
                                            rep,
                                            &inv.me(),
                                            &inv.origin,
                                        ) {
                                            Ok(bridge) => bridge,
                                            Err(error) => {
                                                return write_json_result(
                                                    &ty,
                                                    results,
                                                    &serde_json::json!({"err":error}),
                                                );
                                            }
                                        };
                                        let method =
                                            function.trim_start_matches("[method]session.");
                                        let mut args = vec![Val::String(bridge.id.clone())];
                                        args.extend_from_slice(&values[1..]);
                                        let answer = crate::agent::claude::session_call(
                                            &inv, method, &args,
                                        )?;
                                        let answer = if answer.get("err")
                                            == Some(&serde_json::json!("unknown-stream"))
                                        {
                                            serde_json::json!({"err":"not-yours"})
                                        } else {
                                            answer
                                        };
                                        write_json_result(&ty, results, &answer)
                                    })
                                })
                            },
                        )?;
                        continue;
                    }
                    link_host_fn(
                        &mut interface,
                        &function.clone(),
                        true,
                        move |mut ctx, ty, values, results| {
                            let inv = ctx.data().frame().invocation.clone();
                            let Some(Val::Resource(resource)) = values.first() else {
                                return Err(
                                    CallError::internal("session method lacks a resource").into()
                                );
                            };
                            let rep = resource.try_into_resource::<SessionMarker>(&mut ctx)?.rep();
                            ctx.data().frame().ensure_active()?;
                            let bridge = match inv.chain.host()?.v2_sessions.get_owned(
                                rep,
                                &inv.me(),
                                &inv.origin,
                            ) {
                                Ok(bridge) => bridge,
                                Err(error) => {
                                    return write_json_result(
                                        &ty,
                                        results,
                                        &serde_json::json!({"err":error}),
                                    );
                                }
                            };
                            if function == "[method]session.events" {
                                let Some((events_rx, end_rx)) = bridge.take_events() else {
                                    return write_json_result(
                                        &ty,
                                        results,
                                        &serde_json::json!({"err":"not-yours"}),
                                    );
                                };
                                let events =
                                    StreamReader::new(&mut ctx, v2::ChannelStream(events_rx))?
                                        .try_into_stream_any(&mut ctx)?;
                                let end = FutureReader::new(&mut ctx, v2::EndFuture(end_rx))?
                                    .try_into_future_any(&mut ctx)?;
                                results[0] = Val::Result(Ok(Some(Box::new(Val::Tuple(vec![
                                    Val::Stream(events),
                                    Val::Future(end),
                                ])))));
                                return Ok(());
                            }
                            Err(CallError::internal("unknown session method").into())
                        },
                    )?;
                }
                "agent-tools" if function == "open" => {
                    link_host_fn(
                        &mut interface,
                        function,
                        true,
                        move |mut ctx, ty, values, results| {
                            let inv = ctx.data().frame().invocation.clone();
                            if inv.chain.agent.is_some() {
                                return Err(CallError::new(
                                    crate::CallCode::NotGranted,
                                    "agent-tools.open outlives a call on borrowed authority",
                                )
                                .into());
                            }
                            let answer = crate::agent::tools::open_v2(&inv, values)?;
                            let Some(id) = answer.get("ok").and_then(serde_json::Value::as_str)
                            else {
                                return write_json_result(&ty, results, &answer);
                            };
                            let id = id.to_owned();
                            let bridge = inv.chain.host()?.v2_toolsets.insert(
                                id.clone(),
                                inv.me(),
                                inv.origin.clone(),
                            );
                            inv.chain.immediate(super::call::Immediate::Toolset {
                                rep: bridge.rep,
                                id: id.clone(),
                            });
                            let (progress_tx, progress_rx) = tokio::sync::mpsc::unbounded_channel();
                            let (future_tx, future_rx) = tokio::sync::oneshot::channel();
                            let host = inv.chain.host()?;
                            let origin = inv.origin.clone();
                            let watch_id = id.clone();
                            let rep = bridge.rep;
                            std::thread::Builder::new()
                                .name("watane-toolset-v2".into())
                                .spawn(move || {
                                    use crate::agent::tools::Readiness;
                                    let mut reported = std::collections::HashSet::new();
                                    for _ in 0..60_000 {
                                        let (readiness, pending) =
                                            host.handle_readiness_with_history(&watch_id, &origin);
                                        for what in pending {
                                            if reported.insert(what.clone()) {
                                                let _ = progress_tx
                                                    .send(v2::Progress::ConsentPending(what));
                                            }
                                        }
                                        match readiness {
                                            Readiness::Ready(_) => {
                                                v2::deliver_toolset_ready(
                                                    progress_tx,
                                                    future_tx,
                                                    rep,
                                                );
                                                return;
                                            }
                                            Readiness::Pending(what) => {
                                                if reported.insert(what.clone()) {
                                                    let _ = progress_tx
                                                        .send(v2::Progress::ConsentPending(what));
                                                }
                                            }
                                            Readiness::Refused(what) => {
                                                let _ = future_tx.send(Err(
                                                    v2::ToolsError::ConsentRefused(what),
                                                ));
                                                host.v2_toolsets.remove(rep);
                                                host.close_handle(&watch_id);
                                                return;
                                            }
                                            Readiness::Gone => {
                                                let _ =
                                                    future_tx.send(Err(v2::ToolsError::Cancelled));
                                                host.v2_toolsets.remove(rep);
                                                host.close_handle(&watch_id);
                                                return;
                                            }
                                        }
                                        std::thread::sleep(std::time::Duration::from_millis(10));
                                    }
                                    let _ = future_tx.send(Err(v2::ToolsError::Cancelled));
                                    host.v2_toolsets.remove(rep);
                                    host.close_handle(&watch_id);
                                })
                                .map_err(CallError::internal)?;
                            let progress = StreamReader::new(
                                &mut ctx,
                                v2::ProgressStream {
                                    rx: progress_rx,
                                    host: Arc::downgrade(&inv.chain.host()?),
                                    id: id.clone(),
                                    session_rep: None,
                                },
                            )?
                            .try_into_stream_any(&mut ctx)?;
                            let toolset = FutureReader::new(
                                &mut ctx,
                                v2::ToolsetFuture {
                                    rx: future_rx,
                                    host: Arc::downgrade(&inv.chain.host()?),
                                    rep: bridge.rep,
                                    delivered: false,
                                },
                            )?
                            .try_into_future_any(&mut ctx)?;
                            results[0] = Val::Result(Ok(Some(Box::new(Val::Record(vec![
                                ("progress".into(), Val::Stream(progress)),
                                ("toolset".into(), Val::Future(toolset)),
                            ])))));
                            Ok(())
                        },
                    )?;
                }
                "agent-tools"
                    if function.starts_with("[method]toolset.")
                        || function.starts_with("[method]session-tools.") =>
                {
                    let function = function.to_owned();
                    let is_session = function.starts_with("[method]session-tools.");
                    if function.ends_with(".call") {
                        interface.func_new_concurrent(
                            &function,
                            move |accessor, ty, values, results| {
                                Box::pin(async move {
                                    let rep = match accessor.with(|mut store| -> wasmtime::Result<_> {
                                        let Some(Val::Resource(resource)) = values.first() else {
                                            return Err(CallError::internal("toolset.call lacks a resource").into());
                                        };
                                        let rep = if is_session {
                                            resource.try_into_resource::<SessionToolsMarker>(&mut store)?.rep()
                                        } else {
                                            resource.try_into_resource::<ToolsetMarker>(&mut store)?.rep()
                                        };
                                        refuse_inactive_concurrent(
                                            store.data_mut().frame_mut(),
                                            &ty,
                                            results,
                                        ).map(|inactive| (!inactive).then_some(rep))
                                    })? {
                                        Some(rep) => rep,
                                        None => return Ok(()),
                                    };
                                    let lookup = accessor.with(|mut store| -> wasmtime::Result<_> {
                                        let frame = store.data_mut().frame();
                                        if frame.invocation.chain.agent.is_some() {
                                            frame.refusal.reject(CallError::new(crate::CallCode::NotGranted, "toolset.call outlives a call on borrowed authority"));
                                            return Ok(Err(serde_json::json!({"err":"not-granted"})));
                                        }
                                        let inv = frame.invocation.clone();
                                        let host = inv.chain.host()?;
                                        let session = if is_session { host.v2_toolsets.get_session(rep) } else { None };
                                        let bridge = session.as_ref().map(|s| Arc::clone(&s.toolset))
                                            .or_else(|| if is_session { None } else { host.v2_toolsets.get(rep) });
                                        let Some(bridge) = bridge else {
                                            return Ok(Err(serde_json::json!({"err": if is_session { "cancelled" } else { "not-yours" }})));
                                        };
                                        if host.v2_toolsets.get(bridge.rep).is_none() {
                                            return Ok(Err(serde_json::json!({"err": if is_session { "cancelled" } else { "not-yours" }})));
                                        }
                                        if bridge.owner != inv.me() || bridge.origin != inv.origin {
                                            return Ok(Err(serde_json::json!({"err":"not-yours"})));
                                        }
                                        let (Some(Val::String(_key)), Some(Val::String(tool)), Some(Val::String(args))) =
                                            (values.get(1), values.get(2), values.get(3)) else {
                                            return Err(CallError::internal("toolset.call arguments").into());
                                        };
                                        Ok(Ok((host, bridge, tool.clone(), args.clone(), session.map(|s| s.identity.clone()))))
                                    })?;
                                    let (host, bridge, tool, args, identity) = match lookup {
                                        Ok(ready) => ready,
                                        Err(answer) => return accessor.with(|_store| write_json_result(&ty, results, &answer)),
                                    };
                                    let prior = bridge
                                        .calls
                                        .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                                    let answer = if prior >= 32 {
                                        bridge
                                            .calls
                                            .fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
                                        return accessor.with(|mut store| {
                                            let error = CallError::new(crate::CallCode::Limit(crate::Limit::ToolCalls), "toolset.call exceeds the 32-call limit");
                                            let frame = store.data_mut().frame_mut();
                                            let refusal = Arc::clone(&frame.refusal);
                                            refusal.reject(error.clone());
                                            super::call::abort_refused_frame(frame);
                                            for (result_ty, slot) in ty.results().zip(results.iter_mut()) {
                                                *slot = refused_result(&result_ty, &error)?;
                                            }
                                            Ok(())
                                        });
                                    } else {
                                        let slot = v2::ToolsetCallSlot(Arc::clone(&bridge));
                                        let work = tokio::task::spawn_blocking(move || {
                                            let result = crate::agent::tools::direct_call_with_identity(
                                                &host,
                                                &bridge.id,
                                                &bridge.owner,
                                                &bridge.origin,
                                                &tool,
                                                &args,
                                                identity.as_deref(),
                                            );
                                            drop(slot);
                                            result
                                        });
                                        work.await.map_err(CallError::internal)?
                                    };
                                    accessor.with(|_store| write_json_result(&ty, results, &answer))
                                })
                            },
                        )?;
                        continue;
                    }
                    link_host_fn(
                        &mut interface,
                        &function.clone(),
                        true,
                        move |mut ctx, ty, values, results| {
                            let inv = ctx.data().frame().invocation.clone();
                            let Some(Val::Resource(resource)) = values.first() else {
                                return Err(
                                    CallError::internal("toolset method lacks a resource").into()
                                );
                            };
                            let rep = if is_session {
                                resource
                                    .try_into_resource::<SessionToolsMarker>(&mut ctx)?
                                    .rep()
                            } else {
                                resource.try_into_resource::<ToolsetMarker>(&mut ctx)?.rep()
                            };
                            ctx.data().frame().ensure_active()?;
                            let host = inv.chain.host()?;
                            let session = if is_session {
                                host.v2_toolsets.get_session(rep)
                            } else {
                                None
                            };
                            let bridge =
                                session
                                    .as_ref()
                                    .map(|s| Arc::clone(&s.toolset))
                                    .or_else(|| {
                                        if is_session {
                                            None
                                        } else {
                                            host.v2_toolsets.get(rep)
                                        }
                                    });
                            let Some(bridge) = bridge else {
                                return write_json_result(
                                    &ty,
                                    results,
                                    &serde_json::json!({"err": if is_session { "cancelled" } else { "not-yours" }}),
                                );
                            };
                            if bridge.owner != inv.me() || bridge.origin != inv.origin {
                                return write_json_result(
                                    &ty,
                                    results,
                                    &serde_json::json!({"err":"not-yours"}),
                                );
                            }
                            if host.v2_toolsets.get(bridge.rep).is_none() {
                                return write_json_result(
                                    &ty,
                                    results,
                                    &serde_json::json!({"err": if is_session { "cancelled" } else { "not-yours" }}),
                                );
                            }
                            if function == "[method]session-tools.identity" {
                                return write_json_result(
                                    &ty,
                                    results,
                                    &serde_json::json!({"ok": session.expect("session resource").identity}),
                                );
                            }
                            if function == "[method]toolset.open-session" {
                                if inv.chain.agent.is_some() {
                                    return write_json_result(
                                        &ty,
                                        results,
                                        &serde_json::json!({"err":"not-granted"}),
                                    );
                                }
                                let Some(opened) = host.v2_toolsets.open_session(bridge) else {
                                    return write_json_result(
                                        &ty,
                                        results,
                                        &serde_json::json!({"err":{"refused":"limit-handles"}}),
                                    );
                                };
                                let resource = wasmtime::component::ResourceAny::try_from_resource(
                                    wasmtime::component::Resource::<SessionToolsMarker>::new_own(
                                        opened.rep,
                                    ),
                                    &mut ctx,
                                )?;
                                results[0] =
                                    Val::Result(Ok(Some(Box::new(Val::Resource(resource)))));
                                return Ok(());
                            }
                            if function == "[method]toolset.describe" {
                                let answer = crate::agent::tools::call(
                                    &inv,
                                    "describe",
                                    &[Val::String(bridge.id.clone())],
                                )?;
                                let answer = if answer.get("err")
                                    == Some(&serde_json::json!("unknown-handle"))
                                {
                                    serde_json::json!({"err":"not-yours"})
                                } else {
                                    answer
                                };
                                return write_json_result(&ty, results, &answer);
                            }
                            Err(CallError::internal("unknown toolset method").into())
                        },
                    )?;
                }
                "agent-access" if function == "ask" => {
                    interface.func_new_concurrent(
                        function,
                        move |accessor, ty, values, results| {
                            Box::pin(async move {
                                accessor.with(|mut store| -> wasmtime::Result<()> {
                                    let frame = store.data_mut().frame_mut();
                                    if refuse_inactive_concurrent(frame, &ty, results)? {
                                        return Ok(());
                                    }
                                    let inv = frame.invocation.clone();
                                    if inv.chain.agent.is_some() {
                                        frame.refusal.reject(CallError::new(crate::CallCode::NotGranted, "agent-access.ask outlives a call on borrowed authority"));
                                        return write_json_result(&ty, results, &serde_json::json!({"err":{"refused":"not-granted"}}));
                                    }
                                    let who = frame.who.clone();
                                    let answer =
                                        crate::agent::access::ask(&inv, &who, values)?;
                                    let Some(id) =
                                        answer.get("ok").and_then(serde_json::Value::as_str)
                                    else {
                                        return write_json_result(&ty, results, &answer);
                                    };
                                    let id = id.to_owned();
                                    let host = inv.chain.host()?;
                                    let rx = host.take_access_v2(&id).ok_or_else(||
                                        CallError::internal("the 0.2.0 access stream was lost"))?;
                                    let stream = StreamReader::new(
                                        &mut store,
                                        v2::AccessStream {
                                            rx,
                                            host: Arc::downgrade(&host),
                                            id,
                                        },
                                    )?
                                    .try_into_stream_any(&mut store)?;
                                    results[0] =
                                        Val::Result(Ok(Some(Box::new(Val::Stream(stream)))));
                                    Ok(())
                                })
                            })
                        },
                    )?;
                }
                _ => {
                    let label = format!("{interface_name}.{function}");
                    link_host_fn(&mut interface, function, true, move |_, _, _, _| {
                        Err(CallError::internal(format!("{label} is not available")).into())
                    })?;
                }
            }
        }
    }
    Ok(())
}
pub(super) fn store(
    engine: &Engine,
    state: crate::state::Transaction,
    (who, identity): (super::call::Who, String),
    limits: &Limits,
    invocation: super::call::Invocation,
    interrupt: Arc<crate::CallInterrupt>,
) -> Result<Store<Ctx>, CallError> {
    let stderr = wasmtime_wasi::p2::pipe::MemoryOutputPipe::new(64 << 10);
    let mut builder = WasiCtx::builder();
    builder
        .stderr(stderr.clone())
        .allow_tcp(false)
        .allow_udp(false)
        .allow_ip_name_lookup(false);
    let frame = super::CallFrame {
        _inbound: None,
        state,
        caller: who.who(),
        who,
        identity,
        outbox: Vec::new(),
        outbox_bytes: 0,
        manages: Vec::new(),
        timer_effects: Vec::new(),
        timer_requested: false,
        firing_consumed: false,
        invocation,
        folder_budget: crate::picked_folder::OperationBudget::default(),
        cancel: Arc::clone(&interrupt),
        refusal: super::Refusal::new(Arc::clone(&interrupt)),
    };
    let ctx = Ctx {
        host: std::sync::Weak::new(),
        wasi: builder.build(),
        http: wasmtime_wasi_http::WasiHttpCtx::new(),
        http_hooks: crate::agent::http::HttpHooks::default(),
        table: wasmtime::component::ResourceTable::new(),
        limiter: Limiter::new(limits.memory),
        stderr,
        interrupt: Arc::clone(&interrupt),
        body_stop: tokio::sync::watch::channel(false).0,
        legacy: Some(frame),
        groups: std::collections::HashMap::new(),
        current_group: Arc::new(std::sync::Mutex::new(None)),
    };
    let mut store = Store::new(engine, ctx);
    store.set_max_component_handles(limits.handles);
    store.limiter(|ctx| &mut ctx.limiter);
    store.set_epoch_deadline(1);
    store.epoch_deadline_callback(move |_| {
        if interrupt.load() {
            Err(CallError::new(crate::CallCode::Trap, "mod disabled or removed during call").into())
        } else {
            Ok(UpdateDeadline::Continue(1))
        }
    });
    Ok(store)
}

/// A 0.2.0 mod keeps this store for its instance lifetime. Each task group gets
/// a `CallFrame` before its export starts, so no per-call authority lives here.
pub(super) fn async_store(
    engine: &Engine,
    limits: &Limits,
    interrupt: Arc<crate::CallInterrupt>,
) -> Store<Ctx> {
    let stderr = wasmtime_wasi::p2::pipe::MemoryOutputPipe::new(64 << 10);
    let mut builder = WasiCtx::builder();
    builder
        .stderr(stderr.clone())
        .allow_tcp(false)
        .allow_udp(false)
        .allow_ip_name_lookup(false);
    let mut store = Store::new(
        engine,
        Ctx {
            host: std::sync::Weak::new(),
            wasi: builder.build(),
            http: wasmtime_wasi_http::WasiHttpCtx::new(),
            http_hooks: crate::agent::http::HttpHooks::default(),
            table: wasmtime::component::ResourceTable::new(),
            limiter: Limiter::new(limits.memory),
            stderr,
            interrupt: Arc::clone(&interrupt),
            body_stop: tokio::sync::watch::channel(false).0,
            legacy: None,
            groups: std::collections::HashMap::new(),
            current_group: Arc::new(std::sync::Mutex::new(None)),
        },
    );
    store.limiter(|ctx| &mut ctx.limiter);
    store.set_max_component_handles(limits.handles);
    // Dynamic Val lists copy each byte as a Val before our inbound check runs.
    store.set_hostcall_fuel(
        limits
            .inbound_pair_bytes
            .max(limits.value_bytes)
            .max(crate::picked_folder::MAX_OPERATION_BYTES)
            .saturating_mul(std::mem::size_of::<Val>())
            .saturating_add(1 << 20),
    );
    store.set_epoch_deadline(1);
    // The epoch may already have advanced while this replacement store was
    // being made. Make its first guest instruction check the stopped token.
    if interrupt.load() {
        store.set_epoch_deadline(0);
    }
    store.epoch_deadline_callback(move |_| {
        if interrupt.load() {
            Err(CallError::new(crate::CallCode::Trap, "mod disabled or removed during call").into())
        } else {
            Ok(UpdateDeadline::Continue(1))
        }
    });
    store
}

/// `watane:host/identity-sign` (TECHNICAL 6.12): the grant is checked before anything else;
/// the asker, name, origin and origin client come from the transport and the catalog.
fn link_identity_sign(
    linker: &mut Linker<Ctx>,
    engine: &Engine,
    ty: &wasmtime::component::types::Component,
) -> wasmtime::Result<()> {
    for identity_sign_import in ["watane:host/identity-sign@0.2.0"] {
        let Some(import) = ty.get_import(engine, identity_sign_import) else {
            continue;
        };
        let ComponentItem::ComponentInstance(instance) = import.ty else {
            return Err(HostError::Internal("identity-sign is not an interface".into()).into());
        };
        let mut interface = linker.instance(identity_sign_import)?;
        for (name, item) in instance.exports(engine) {
            if !matches!(item.ty, ComponentItem::ComponentFunc(_)) {
                continue;
            }
            let function = name.to_owned();
            if identity_sign_import.ends_with("@0.2.0") && name == "sign" {
                interface.func_new_concurrent(name, move |accessor, ty, values, results| {
                    let function = function.clone();
                    Box::pin(async move {
                        let (inv, refusal, cancel) = accessor.with(|mut store| {
                            let frame = store.data_mut().frame();
                            (
                                frame.invocation.clone(),
                                Arc::clone(&frame.refusal),
                                Arc::clone(&frame.cancel),
                            )
                        });
                        let answer: wasmtime::Result<serde_json::Value> = async {
                            inv.granted(&watane_pkg::Grant::IdentitySign, "identity-sign")?;
                            let args = ty
                                .params()
                                .zip(values)
                                .map(|((name, _), value)| {
                                    Ok((name.to_owned(), super::json::encode(value)?))
                                })
                                .collect::<Result<serde_json::Map<_, _>, CallError>>()?;
                            tokio::task::spawn_blocking(move || {
                                identity_sign(&inv, &function, &args, Some(cancel))
                            })
                            .await
                            .map_err(CallError::internal)?
                            .map_err(wasmtime::Error::from)
                        }
                        .await;
                        match answer {
                            Ok(value) => {
                                for (result_ty, result) in ty.results().zip(results) {
                                    *result = super::json::decode(&result_ty, &value, "$")?;
                                }
                                Ok(())
                            }
                            Err(error) => match split_host_error(error) {
                                Ok(cause) => {
                                    accessor.with(|mut store| {
                                        super::call::abort_refused_frame(
                                            store.data_mut().frame_mut(),
                                        );
                                    });
                                    refusal.reject(cause.clone());
                                    for (result_ty, result) in ty.results().zip(results) {
                                        *result = refused_result(&result_ty, &cause)?;
                                    }
                                    Ok(())
                                }
                                Err(error) => Err(error),
                            },
                        }
                    })
                })?;
                continue;
            }
            link_host_fn(
                &mut interface,
                name,
                identity_sign_import.ends_with("@0.2.0"),
                move |ctx, ty, values, results| {
                    let inv = ctx.data().frame().invocation.clone();
                    inv.granted(&watane_pkg::Grant::IdentitySign, "identity-sign")?;
                    let args = ty
                        .params()
                        .zip(values)
                        .map(|((name, _), value)| {
                            Ok((name.to_owned(), super::json::encode(value)?))
                        })
                        .collect::<Result<serde_json::Map<_, _>, CallError>>()?;
                    let value = identity_sign(&inv, &function, &args, None)?;
                    for (result_ty, result) in ty.results().zip(results) {
                        *result = super::json::decode(&result_ty, &value, "$")?;
                    }
                    Ok(())
                },
            )?;
        }
    }
    Ok(())
}
fn identity_sign(
    inv: &super::call::Invocation,
    function: &str,
    args: &serde_json::Map<String, serde_json::Value>,
    cancel: Option<Arc<crate::CallInterrupt>>,
) -> Result<serde_json::Value, CallError> {
    use crate::IdentitySignError as E;
    use serde_json::json;
    let sign = function == "sign";
    let (purpose, bytes) = if sign {
        let purpose = args
            .get("purpose")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_owned();
        let bytes = args
            .get("bytes")
            .and_then(|v| v.as_array())
            .map(|list| {
                list.iter()
                    .filter_map(|b| b.as_u64().and_then(|b| u8::try_from(b).ok()))
                    .collect::<Vec<u8>>()
            })
            .unwrap_or_default();
        if !crate::identity_sign::valid_request(&purpose, &bytes) {
            return crate::identity_sign::wit_result(Err(E::InvalidRequest));
        }
        (purpose, bytes)
    } else {
        (String::new(), Vec::new())
    };
    let host = inv.chain.host()?;
    let ask = || crate::IdentitySignAsk {
        asker: inv.identity.clone(),
        name: inv.local.to_string(),
        origin: inv
            .identity
            .split_once('/')
            .map_or_else(|| "local".to_owned(), |(origin, _)| origin.to_owned()),
        origin_client: inv.agent_origin_client(),
        purpose: purpose.clone(),
        bytes: bytes.clone(),
    };
    if let Some(fakes) = &inv.chain.fakes {
        let fake = fakes
            .get("watane:host/identity-sign")
            .and_then(|functions| functions.get(function))
            .cloned();
        let Some(fake) = fake else {
            return crate::identity_sign::wit_result(Err(E::NoIdentity));
        };
        if sign {
            host.fake_identity_asks
                .lock()
                .expect("lock poisoned: another thread panicked while holding it")
                .push(ask());
        }
        return Ok(fake);
    }
    if host.is_preview() {
        return crate::identity_sign::wit_result(Err(E::NoIdentity));
    }
    let signer = match &host.home.mode {
        crate::Mode::Home { app: Some(app) } => app.identity_signer(),
        _ => None,
    };
    let Some(signer) = signer else {
        return Ok(json!({"err": "no-app"}));
    };
    if !sign {
        return crate::identity_sign::wit_result(
            signer
                .public_key(&inv.identity)
                .map(serde_json::Value::from),
        );
    }
    let still_granted = {
        let host = Arc::clone(&host);
        let local = inv.local.clone();
        let identity = inv.identity.clone();
        Arc::new(move || {
            !cancel.as_ref().is_some_and(|signal| signal.load())
                && host
                    .catalog
                    .lock()
                    .expect("lock poisoned: another thread panicked while holding it")
                    .mods
                    .iter()
                    .any(|m| {
                        m.local == local
                            && m.identity == identity
                            && m.enabled
                            && m.grants
                                .iter()
                                .any(|g| g.granted && g.grant == watane_pkg::Grant::IdentitySign)
                    })
        })
    };
    crate::identity_sign::wit_result(
        signer
            .sign(ask(), still_granted)
            .map(|signed| json!({"asker": signed.asker, "signature": signed.signature.to_vec()})),
    )
}

/// The P16 checked folder interface (TECHNICAL 6.13).
fn link_picked_folder(
    linker: &mut Linker<Ctx>,
    engine: &Engine,
    ty: &wasmtime::component::types::Component,
) -> wasmtime::Result<()> {
    for folder_import in ["watane:host/picked-folder@0.2.0"] {
        let Some(import) = ty.get_import(engine, folder_import) else {
            continue;
        };
        let ComponentItem::ComponentInstance(instance) = import.ty else {
            return Err(HostError::Internal("picked-folder is not an interface".into()).into());
        };
        let mut interface = linker.instance(folder_import)?;
        for (name, item) in instance.exports(engine) {
            if !matches!(item.ty, ComponentItem::ComponentFunc(_)) {
                continue;
            }
            let function = name.to_owned();
            link_host_fn(
                &mut interface,
                name,
                folder_import.ends_with("@0.2.0"),
                move |mut ctx, ty, values, results| {
                    use serde_json::{Value, json};
                    let inv = ctx.data().frame().invocation.clone();
                    inv.granted(&watane_pkg::Grant::PickedFolder, "picked-folder")?;
                    let args = ty
                        .params()
                        .zip(values)
                        .map(|((name, _), value)| {
                            Ok((name.to_owned(), super::json::encode(value)?))
                        })
                        .collect::<Result<serde_json::Map<_, _>, CallError>>()?;
                    let value = if let Some(fake) = inv
                        .chain
                        .fakes
                        .as_ref()
                        .and_then(|f| f.get("watane:host/picked-folder"))
                        .and_then(|f| f.get(&function))
                    {
                        fake.clone()
                    } else {
                        let binding = inv
                            .chain
                            .host()?
                            .catalog
                            .lock()
                            .expect("catalog lock poisoned")
                            .mods
                            .iter()
                            .find(|m| m.local == inv.local && m.identity == inv.identity)
                            .and_then(|m| m.folder_binding.clone())
                            .ok_or_else(|| {
                                HostError::Internal("granted folder has no binding".into())
                            })?;
                        let store =
                            crate::picked_folder::FolderStore::new(inv.chain.host()?.home())
                                .map_err(|e| {
                                    HostError::Internal(format!("folder parent: {e:?}"))
                                })?;
                        let root = store.root(&binding);
                        let budget_ok = ctx.data_mut().frame_mut().folder_budget.charge().is_ok();
                        let string =
                            |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default();
                        let result = if budget_ok {
                            root.and_then(|root| match function.as_str() {
                                "list" => root.list(string("path")).map(|names| json!(names)),
                                "read" => root.read(string("path")).map(|bytes| json!(bytes)),
                                "write" => {
                                    let bytes = args
                                        .get("bytes")
                                        .and_then(Value::as_array)
                                        .map(|items| {
                                            items
                                                .iter()
                                                .filter_map(|v| {
                                                    v.as_u64().and_then(|n| u8::try_from(n).ok())
                                                })
                                                .collect::<Vec<_>>()
                                        })
                                        .unwrap_or_default();
                                    root.write(string("path"), &bytes).map(|()| Value::Null)
                                }
                                "remove" => root.remove(string("path")).map(|()| Value::Null),
                                "rename" => root
                                    .rename(string("from"), string("to"))
                                    .map(|()| Value::Null),
                                _ => Err(crate::picked_folder::StoreError::BadPath),
                            })
                        } else {
                            Err(crate::picked_folder::StoreError::TooLarge)
                        };
                        match result {
                            Ok(value) => json!({"ok": value}),
                            Err(error) => json!({"err": folder_error(&error)}),
                        }
                    };
                    for (result_ty, result) in ty.results().zip(results) {
                        *result = super::json::decode(&result_ty, &value, "$")?;
                    }
                    Ok(())
                },
            )?;
        }
    }
    Ok(())
}
fn folder_error(error: &crate::picked_folder::StoreError) -> &'static str {
    use crate::picked_folder::StoreError as E;
    match error {
        E::BadPath => "bad-path",
        E::OutsideRoot => "outside-root",
        E::NotFound => "not-found",
        E::NotRegular => "not-regular",
        E::TooLarge => "too-large",
        E::Exists => "exists",
        E::NotEmpty => "not-empty",
        E::Io(_) => "io",
    }
}
