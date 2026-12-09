//! Host interfaces and the linker (TECHNICAL 6.4): links WASI, `state`,
//! `caller`, `manage`, outlets, providers and fakes into a mod's instance.

use super::Ctx;
use super::limits::Limiter;
use crate::{CallError, HostError, Limits};
use std::sync::Arc;
use wasmtime::component::types::{ComponentFunc, ComponentItem};
use wasmtime::component::{Component, Linker, LinkerInstance, Val};
use wasmtime::{Engine, Store, StoreContextMut, UpdateDeadline};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};
use watane_pkg::Mod;

/// The imports of step 11 (19.1) that a mod may hold, besides `streams` and `timers`.
pub(super) const AGENT_IMPORTS: [&str; 10] = [
    "watane:host/streams@0.1.0",
    "watane:host/timers@0.1.0",
    "watane:host/claude-types@0.1.0",
    "watane:host/claude-code@0.1.0",
    "watane:host/claude-code-shell@0.1.0",
    "watane:host/claude-session@0.1.0",
    "watane:host/https-stream@0.1.0",
    "watane:host/agent-tools@0.1.0",
    "watane:host/host-info@0.1.0",
    "watane:host/agent-access@0.1.0",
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
async fn answer_or_refuse<T: Send + Default>(
    answer: Result<T, CallError>,
    refusal: Arc<super::Refusal>,
) -> wasmtime::Result<T> {
    match answer {
        Ok(value) => Ok(value),
        Err(error) => {
            refusal.reject(error);
            Ok(T::default())
        }
    }
}
fn harmless_value(ty: &wasmtime::component::Type) -> wasmtime::Result<Val> {
    use wasmtime::component::Type;
    Ok(match ty {
        Type::Bool => Val::Bool(false),
        Type::S8 => Val::S8(0),
        Type::U8 => Val::U8(0),
        Type::S16 => Val::S16(0),
        Type::U16 => Val::U16(0),
        Type::S32 => Val::S32(0),
        Type::U32 => Val::U32(0),
        Type::S64 => Val::S64(0),
        Type::U64 => Val::U64(0),
        Type::Float32 => Val::Float32(0.0),
        Type::Float64 => Val::Float64(0.0),
        Type::Char => Val::Char('\0'),
        Type::String => Val::String(String::new()),
        Type::List(_) => Val::List(Vec::new()),
        Type::Map(_) => Val::Map(Vec::new()),
        Type::Option(_) => Val::Option(None),
        Type::Flags(_) => Val::Flags(Vec::new()),
        Type::Tuple(tuple) => Val::Tuple(
            tuple
                .types()
                .map(|ty| harmless_value(&ty))
                .collect::<wasmtime::Result<_>>()?,
        ),
        Type::Record(record) => Val::Record(
            record
                .fields()
                .map(|field| Ok((field.name.to_owned(), harmless_value(&field.ty)?)))
                .collect::<wasmtime::Result<_>>()?,
        ),
        Type::Enum(enumeration) => Val::Enum(
            enumeration
                .names()
                .next()
                .ok_or_else(|| wasmtime::Error::msg("empty enum"))?
                .to_owned(),
        ),
        Type::Variant(variant) => {
            let case = variant
                .cases()
                .next()
                .ok_or_else(|| wasmtime::Error::msg("empty variant"))?;
            Val::Variant(
                case.name.to_owned(),
                case.ty
                    .map(|ty| harmless_value(&ty).map(Box::new))
                    .transpose()?,
            )
        }
        Type::Result(result) => Val::Result(Err(result
            .err()
            .map(|ty| harmless_value(&ty).map(Box::new))
            .transpose()?)),
        _ => {
            return Err(wasmtime::Error::msg(
                "no harmless result for refused import",
            ));
        }
    })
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
        interface.func_new_async(name, move |mut cx, ty, values, results| {
            let refusal = Arc::clone(&cx.data_mut().frame().refusal);
            let result_types: Vec<_> = ty.results().collect();
            let active = cx.data().frame().ensure_active();
            let answer = match active {
                Ok(()) => run(cx, ty, values, results),
                Err(error) => Err(error.into()),
            };
            let result = match answer {
                Ok(()) => Ok(()),
                Err(error) => match split_host_error(error) {
                    Ok(cause) => {
                        refusal.reject(cause);
                        result_types
                            .iter()
                            .zip(results.iter_mut())
                            .try_for_each(|(ty, slot)| {
                                *slot = harmless_value(ty)?;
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
pub(super) fn linker(
    engine: &Engine,
    component: &Component,
    m: &Mod,
) -> wasmtime::Result<Linker<Ctx>> {
    let mut linker = Linker::<Ctx>::new(engine);
    wasmtime_wasi::p2::add_to_linker_sync(&mut linker)?;
    wasmtime_wasi::p3::add_to_linker(&mut linker)?;
    // The synchronous WASI poll implementation waits inside the host, where an
    // epoch interrupt cannot run. Shadow only its blocking operations so the
    // person's disable/remove action can wake that store without a clock.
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
    let mut state = linker.instance("watane:host/state@0.1.0")?;
    state.func_wrap(
        "get",
        |mut ctx: wasmtime::StoreContextMut<'_, Ctx>, (key,): (String,)| {
            ctx.data().frame().invocation.storage()?;
            Ok((ctx.data_mut().frame_mut().state.get(&key)?,))
        },
    )?;
    state.func_wrap(
        "put",
        |mut ctx: wasmtime::StoreContextMut<'_, Ctx>, (key, value): (String, Vec<u8>)| {
            ctx.data().frame().invocation.storage()?;
            ctx.data_mut().frame_mut().state.put(key, value)?;
            Ok(())
        },
    )?;
    state.func_wrap(
        "delete",
        |mut ctx: wasmtime::StoreContextMut<'_, Ctx>, (key,): (String,)| {
            ctx.data().frame().invocation.storage()?;
            ctx.data_mut().frame_mut().state.delete(key);
            Ok(())
        },
    )?;
    linker
        .instance("watane:host/caller@0.1.0")?
        .func_wrap("who", |ctx: wasmtime::StoreContextMut<'_, Ctx>, (): ()| {
            Ok((ctx.data().frame().caller.clone(),))
        })?;
    linker.instance("watane:host/caller@0.1.0")?.func_wrap(
        "identity",
        |ctx: wasmtime::StoreContextMut<'_, Ctx>, (): ()| {
            Ok((ctx.data().frame().identity.clone(),))
        },
    )?;
    linker.instance("watane:host/caller@0.1.0")?.func_wrap(
        "connection",
        |ctx: wasmtime::StoreContextMut<'_, Ctx>, (): ()| {
            Ok((
                if matches!(
                    ctx.data().frame().who,
                    super::call::Who::Caller(crate::Caller::Page)
                ) {
                    ctx.data().frame().invocation.chain.connection.clone()
                } else {
                    None
                },
            ))
        },
    )?;
    linker.instance("watane:host/caller@0.1.0")?.func_wrap(
        "request-scope",
        |ctx: wasmtime::StoreContextMut<'_, Ctx>, (): ()| Ok((caller_scope(ctx.data()),)),
    )?;
    let ty = component.component_type();
    let v2 = ty.imports(engine).any(|(name, _)| {
        (name.starts_with("wasi:") && name.ends_with("@0.3.0"))
            || (name.starts_with("watane:host/") && name.ends_with("@0.2.0"))
    });
    for env_import in ["watane:host/env@0.1.0", "watane:host/env@0.2.0"] {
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
                        let catalog = inv
                            .chain
                            .host
                            .catalog
                            .lock()
                            .expect("catalog lock poisoned");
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
                                    serde_json::json!(inv.chain.host.env_value(name))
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
                                    serde_json::json!(inv.chain.host.env_names(&prefix))
                                }
                            }
                            _ => return Err(CallError::internal("unknown env function").into()),
                        };
                        for (result_ty, result) in ty.results().zip(results) {
                            *result = super::json::decode(&result_ty, &value, "$")?;
                        }
                        Ok(())
                    },
                )?;
            }
        }
    }
    link_agent(&mut linker, engine, component)?;
    for followed_read_import in [
        "watane:host/followed-read@0.1.0",
        "watane:host/followed-read@0.2.0",
    ] {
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
                        } else if inv.chain.host.is_preview() {
                            let rows = inv
                                .chain
                                .host
                                .followed_read_fixture
                                .lock()
                                .expect("followed read fixture lock poisoned")
                                .clone()
                                .unwrap_or_default();
                            crate::followed_read::fixture_get(&rows, key, path)
                        } else if let crate::Mode::Home { app: Some(app) } =
                            &inv.chain.host.home.mode
                        {
                            match app.followed_read() {
                                Some(source) => match source.list() {
                                    Ok(rows) => match rows.iter().find(|row| row.key == key) {
                                        Some(row) => crate::followed_read::get(
                                            row,
                                            path,
                                            std::time::Instant::now() + FOLLOWED_READ_FETCH_TIMEOUT,
                                            #[cfg(feature = "test-net")]
                                            inv.chain
                                                .host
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
    for followed_keys_import in [
        "watane:host/followed-keys@0.1.0",
        "watane:host/followed-keys@0.2.0",
    ] {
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
                        } else if inv.chain.host.is_preview() {
                            let keys = inv
                                .chain
                                .host
                                .followed_keys_fixture
                                .lock()
                                .expect("followed keys fixture lock poisoned")
                                .clone()
                                .unwrap_or_default();
                            serde_json::json!({"ok": keys})
                        } else if let crate::Mode::Home { app: Some(app) } =
                            &inv.chain.host.home.mode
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
    for manage_name in [crate::manage::MANAGE, "watane:host/manage@0.2.0"] {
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
                            *result = super::json::decode(&ty, &value, "$").map_err(|error| {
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
                if func.results().len() != 0 {
                    // A collect (9.4). The host checks the compiled type
                    // itself (5.3): one result, a list.
                    let mut results = func.results();
                    if !matches!(
                        (results.next(), results.next()),
                        (Some(wasmtime::component::types::Type::List(_)), None)
                    ) {
                        return Err(HostError::Internal(format!(
                            "outlet {outlet}.{name} must return nothing or a list"
                        ))
                        .into());
                    }
                    let collect_interface = outlet.clone();
                    let collect_function = name.to_owned();
                    link_host_fn(&mut interface, name, v2, move |ctx, ty, values, results| {
                        let args = ty
                            .params()
                            .zip(values)
                            .map(|((name, _), value)| {
                                Ok((name.to_owned(), super::json::encode(value)?))
                            })
                            .collect::<Result<serde_json::Map<_, _>, CallError>>()?;
                        let invocation = ctx.data().frame().invocation.clone();
                        let value = invocation.collect(
                            &collect_interface,
                            &collect_function,
                            args.into(),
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
                    })?;
                    continue;
                }
                let event_interface = outlet.to_string();
                let event_function = name.to_owned();
                link_host_fn(&mut interface, name, v2, move |mut ctx, ty, values, _| {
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
                    let limits = &data.frame().invocation.chain.host.limits;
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
                    Ok(())
                })?;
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
            if let ComponentItem::ComponentFunc(func) = item.ty {
                let import = import.clone();
                let name_owned = name.to_owned();
                if func.async_() || func.results().any(|ty| super::json::has_async_result(&ty)) {
                    interface.func_new_concurrent(
                        name,
                        move |accessor, _ty, values, results| {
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
                                        let frame = store.data_mut().frame();
                                        (frame.invocation.clone(), Arc::clone(&frame.cancel))
                                    });
                                    let host = Arc::clone(&inv.chain.host);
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
                                    let params = values.to_vec();
                                    let (identity, mut returned) =
                                        tokio::task::spawn_blocking(move || {
                                            inv.nested_values(&import, &name, params, cancel)
                                        })
                                        .await
                                        .map_err(CallError::internal)??;
                                    let value = returned
                                        .pop()
                                        .unwrap_or(wasmtime::component::Val::Bool(false));
                                    let pipe_cancel =
                                        Arc::clone(on_drop.0.as_ref().expect("active nested call"));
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
                                            let pipe = host
                                                .async_instances
                                                .take_byte_future_async(
                                                    &identity,
                                                    wasmtime::component::Val::Future(any),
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
                                                Ok(wasmtime::component::Val::Future(
                                                    reader
                                                        .try_into_future_any(&mut store)
                                                        .map_err(host_handle_error)?,
                                                ))
                                            })?
                                        }
                                        other => other,
                                    };
                                    if let Some(slot) = results.first_mut() {
                                        *slot = value;
                                    }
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
                if v2 {
                    let async_import = import.clone();
                    let async_name = name_owned.clone();
                    interface.func_new_async(name, move |ctx, ty, values, results| {
                        let refusal = Arc::clone(&ctx.data().frame().refusal);
                        let active = ctx.data().frame().ensure_active();
                        let invocation = ctx.data().frame().invocation.clone();
                        let import = async_import.clone();
                        let name = async_name.clone();
                        let params = ty
                            .params()
                            .zip(values)
                            .map(|((key, _), value)| {
                                Ok((key.to_owned(), super::json::encode(value)?))
                            })
                            .collect::<Result<serde_json::Map<_, _>, CallError>>();
                        let result_types: Vec<_> = ty.results().collect();
                        Box::new(async move {
                            let answer: Result<(), CallError> = async {
                                active?;
                                let args = params?;
                                let value = tokio::task::spawn_blocking(move || {
                                    invocation.nested(&import, &name, args.into())
                                })
                                .await
                                .map_err(CallError::internal)??;
                                if result_types.is_empty() && !value.is_null() {
                                    return Err(CallError::new(
                                        crate::CallCode::Trap,
                                        "nested call returned a value to a void import",
                                    ));
                                }
                                for (result_ty, slot) in result_types.iter().zip(results.iter_mut())
                                {
                                    *slot = super::json::decode(result_ty, &value, "$").map_err(
                                        |error| {
                                            CallError::new(crate::CallCode::Trap, error.to_string())
                                        },
                                    )?;
                                }
                                Ok(())
                            }
                            .await;
                            match answer {
                                Ok(()) => Ok(()),
                                Err(error) => {
                                    refusal.reject(error);
                                    for (ty, slot) in result_types.iter().zip(results.iter_mut()) {
                                        *slot = harmless_value(ty)?;
                                    }
                                    Ok(())
                                }
                            }
                        })
                    })?;
                    continue;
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
    Ok(linker)
}

fn caller_scope(ctx: &Ctx) -> Option<String> {
    let frame = ctx.frame();
    let inv = &frame.invocation;
    match (&frame.who, &inv.via) {
        (super::call::Who::Caller(crate::Caller::Mod(local)), Some(interface)) => {
            let catalog = inv
                .chain
                .host
                .catalog
                .lock()
                .expect("catalog lock poisoned");
            if inv.fence_catalog(&catalog).is_err() {
                return None;
            }
            catalog.mods.iter().find(|m| &m.local == local).and_then(|m| {
                if m.identity != frame.identity
                    || catalog.install_of(local) != inv.chain.snapshot.install_of(local) {
                    return None;
                }
                if m.links.iter().any(|link| {
                    matches!(link.kind, crate::LinkKind::Call)
                        && &link.interface == interface
                        && link.provider.as_ref() == Some(&inv.local)
                }) && m.grants.iter().any(|g| {
                    g.granted && matches!(&g.grant, watane_pkg::Grant::Call { interface: call, .. } if call == interface)
                }) {
                    let key = format!("mods:{}/{}", interface.package(), interface.interface());
                    m.request_scopes.get(&key).cloned()
                } else {
                    None
                }
            })
        }
        _ => None,
    }
}

fn link_v2_state_and_caller(linker: &mut Linker<Ctx>) -> wasmtime::Result<()> {
    linker
        .instance("watane:host/host-info@0.2.0")?
        .func_wrap_async(
            "generation",
            |cx: wasmtime::StoreContextMut<'_, Ctx>, (): ()| {
                let frame = cx.data().frame();
                let inv = &frame.invocation;
                let result = frame.ensure_active().map(|_| {
                    (if inv.chain.fakes.is_some() {
                        1
                    } else {
                        inv.chain.host.generation
                    },)
                });
                Box::new(answer_or_refuse(result, Arc::clone(&frame.refusal)))
            },
        )?;
    let mut state = linker.instance("watane:host/state@0.2.0")?;
    state.func_wrap_async(
        "get",
        |mut cx: wasmtime::StoreContextMut<'_, Ctx>, (key,): (String,)| {
            let refusal = Arc::clone(&cx.data().frame().refusal);
            let result = cx
                .data()
                .frame()
                .ensure_active()
                .and_then(|_| cx.data().frame().invocation.storage())
                .and_then(|_| cx.data_mut().frame_mut().state.get(&key))
                .map(|value| (value,));
            Box::new(answer_or_refuse(result, refusal))
        },
    )?;
    state.func_wrap_async(
        "put",
        |mut cx: wasmtime::StoreContextMut<'_, Ctx>, (key, value): (String, Vec<u8>)| {
            let refusal = Arc::clone(&cx.data().frame().refusal);
            let result = cx
                .data()
                .frame()
                .ensure_active()
                .and_then(|_| cx.data().frame().invocation.storage())
                .and_then(|_| cx.data_mut().frame_mut().state.put(key, value));
            Box::new(answer_or_refuse(result, refusal))
        },
    )?;
    state.func_wrap_async(
        "delete",
        |mut cx: wasmtime::StoreContextMut<'_, Ctx>, (key,): (String,)| {
            let refusal = Arc::clone(&cx.data().frame().refusal);
            let result = cx
                .data()
                .frame()
                .ensure_active()
                .and_then(|_| cx.data().frame().invocation.storage())
                .map(|_| {
                    cx.data_mut().frame_mut().state.delete(key);
                });
            Box::new(answer_or_refuse(result, refusal))
        },
    )?;
    state.func_new_async("commit", |mut cx, ty, _, results| {
        let refusal = Arc::clone(&cx.data().frame().refusal);
        let value = cx
            .data()
            .frame()
            .ensure_active()
            .and_then(|_| cx.data().frame().invocation.storage())
            .and_then(|_| super::call::commit_async_frame(cx.data_mut().frame_mut()))
            .map(|_| serde_json::json!({"ok": null}))
            .or_else(|error| {
                if error.code == crate::CallCode::Conflict {
                    Ok(serde_json::json!({"err":"conflict"}))
                } else {
                    Err(error)
                }
            });
        Box::new(async move {
            let value = match value {
                Ok(value) => value,
                Err(error) => {
                    refusal.reject(error);
                    serde_json::json!({"err":"conflict"})
                }
            };
            for (result_ty, slot) in ty.results().zip(results) {
                *slot = super::json::decode(&result_ty, &value, "$")?;
            }
            Ok(())
        })
    })?;
    let mut caller = linker.instance("watane:host/caller@0.2.0")?;
    caller.func_wrap_async("who", |cx: wasmtime::StoreContextMut<'_, Ctx>, (): ()| {
        let frame = cx.data().frame();
        Box::new(answer_or_refuse(
            frame.ensure_active().map(|_| (frame.caller.clone(),)),
            Arc::clone(&frame.refusal),
        ))
    })?;
    caller.func_wrap_async(
        "identity",
        |cx: wasmtime::StoreContextMut<'_, Ctx>, (): ()| {
            let frame = cx.data().frame();
            Box::new(answer_or_refuse(
                frame.ensure_active().map(|_| (frame.identity.clone(),)),
                Arc::clone(&frame.refusal),
            ))
        },
    )?;
    caller.func_wrap_async(
        "connection",
        |cx: wasmtime::StoreContextMut<'_, Ctx>, (): ()| {
            let frame = cx.data().frame();
            let value = frame.ensure_active().map(|_| {
                (
                    if matches!(frame.who, super::call::Who::Caller(crate::Caller::Page)) {
                        frame.invocation.chain.connection.clone()
                    } else {
                        None
                    },
                )
            });
            Box::new(answer_or_refuse(value, Arc::clone(&frame.refusal)))
        },
    )?;
    caller.func_wrap_async(
        "request-scope",
        |cx: wasmtime::StoreContextMut<'_, Ctx>, (): ()| {
            let frame = cx.data().frame();
            Box::new(answer_or_refuse(
                frame.ensure_active().map(|_| (caller_scope(cx.data()),)),
                Arc::clone(&frame.refusal),
            ))
        },
    )?;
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
                let value = crate::agent::stage_async_timer(
                    &inv,
                    function,
                    values,
                    &mut frame.timer_effects,
                )?;
                for (result_ty, slot) in ty.results().zip(results) {
                    *slot = super::json::decode(&result_ty, &value, "$")?;
                }
                Ok(())
            },
        )?;
    }
    Ok(())
}
/// The WIT `stream-error` (19.1), for the typed `streams.push`.
#[derive(Clone, Copy, wasmtime::component::ComponentType, wasmtime::component::Lower)]
#[component(enum)]
#[repr(u8)]
enum PushError {
    #[component(name = "not-yours")]
    NotYours,
    #[component(name = "unknown-stream")]
    UnknownStream,
    #[component(name = "full")]
    Full,
    #[component(name = "too-large")]
    TooLarge,
}

/// `streams` and `timers` (19.2, 19.6) and the stubs of the interfaces that A2 to A4 build.
fn link_agent(
    linker: &mut Linker<Ctx>,
    engine: &Engine,
    component: &Component,
) -> wasmtime::Result<()> {
    let ty = component.component_type();
    for name in AGENT_IMPORTS {
        let Some(import) = ty.get_import(engine, name) else {
            continue;
        };
        let ComponentItem::ComponentInstance(instance) = import.ty else {
            return Err(HostError::Internal(format!("{name} is not an interface")).into());
        };
        let short = name
            .trim_start_matches("watane:host/")
            .trim_end_matches("@0.1.0")
            .to_owned();
        let mut interface = linker.instance(name)?;
        if short == "streams" {
            // A typed function avoids lifting a 4 MiB `list<u8>` into one `Val` per byte.
            interface.func_wrap(
                "push",
                |ctx: wasmtime::StoreContextMut<'_, Ctx>, (id, body): (String, Vec<u8>)| {
                    let invocation = ctx.data().frame().invocation.clone();
                    Ok((match crate::agent::push(&invocation, &id, body) {
                        Ok(()) => Ok(()),
                        Err(crate::agent::streams::StreamError::NotYours) => {
                            Err(PushError::NotYours)
                        }
                        Err(crate::agent::streams::StreamError::UnknownStream) => {
                            Err(PushError::UnknownStream)
                        }
                        Err(crate::agent::streams::StreamError::Full) => Err(PushError::Full),
                        Err(crate::agent::streams::StreamError::TooLarge) => {
                            Err(PushError::TooLarge)
                        }
                    },))
                },
            )?;
        }
        for (function, item) in instance.exports(engine) {
            if !matches!(item.ty, ComponentItem::ComponentFunc(_))
                || (short == "streams" && function == "push")
            {
                continue;
            }
            let (short, function_name) = (short.clone(), function.to_owned());
            interface.func_new(function, move |ctx, ty, values, results| {
                let invocation = ctx.data().frame().invocation.clone();
                let value = match short.as_str() {
                    "streams" | "timers" | "claude-session" | "agent-tools" | "https-stream"
                    | "agent-access" => {
                        let who = ctx.data().frame().who.clone();
                        crate::agent::call(&invocation, &who, &short, &function_name, values)?
                    }
                    "host-info" => {
                        // The harness fake returns 1 (19.1).
                        let host = &invocation.chain.host;
                        serde_json::json!(if invocation.chain.fakes.is_some() {
                            1
                        } else {
                            host.generation
                        })
                    }
                    "claude-code" | "claude-code-shell" => {
                        let grant = if short == "claude-code" {
                            watane_pkg::Grant::ClaudeCode
                        } else {
                            watane_pkg::Grant::ClaudeCodeShell
                        };
                        invocation.granted(&grant, &short)?;
                        let who = ctx.data().frame().who.clone();
                        crate::agent::call(&invocation, &who, &short, &function_name, values)?
                    }
                    other => {
                        // An interface with no function of the host: a clear error at the call.
                        return Err(CallError::internal(format!(
                            "watane:host/{other}.{function_name} is not available in this host yet"
                        ))
                        .into());
                    }
                };
                for (ty, result) in ty.results().zip(results) {
                    *result = super::json::decode(&ty, &value, "$").map_err(|error| {
                        CallError::new(
                            crate::CallCode::Trap,
                            format!("watane:host/{short}.{function_name}: {error}"),
                        )
                    })?;
                }
                Ok(())
            })?;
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
        invocation,
        folder_budget: crate::picked_folder::OperationBudget::default(),
        cancel: Arc::clone(&interrupt),
        refusal: super::Refusal::new(Arc::clone(&interrupt)),
    };
    let ctx = Ctx {
        wasi: builder.build(),
        table: wasmtime::component::ResourceTable::new(),
        limiter: Limiter::new(limits.memory),
        stderr,
        interrupt: Arc::clone(&interrupt),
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
            wasi: builder.build(),
            table: wasmtime::component::ResourceTable::new(),
            limiter: Limiter::new(limits.memory),
            stderr,
            interrupt: Arc::clone(&interrupt),
            legacy: None,
            groups: std::collections::HashMap::new(),
            current_group: Arc::new(std::sync::Mutex::new(None)),
        },
    );
    store.limiter(|ctx| &mut ctx.limiter);
    store.set_max_component_handles(limits.handles);
    store.set_epoch_deadline(1);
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
    for identity_sign_import in [
        "watane:host/identity-sign@0.1.0",
        "watane:host/identity-sign@0.2.0",
    ] {
        let Some(import) = ty.get_import(engine, identity_sign_import) else {
            return Ok(());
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
                    let value = identity_sign(&inv, &function, &args)?;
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
    let host = &inv.chain.host;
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
        let host = Arc::clone(host);
        let local = inv.local.clone();
        let identity = inv.identity.clone();
        Arc::new(move || {
            host.catalog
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
    for folder_import in [
        "watane:host/picked-folder@0.1.0",
        "watane:host/picked-folder@0.2.0",
    ] {
        let Some(import) = ty.get_import(engine, folder_import) else {
            return Ok(());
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
                            .host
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
                        let store = crate::picked_folder::FolderStore::new(inv.chain.host.home())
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
