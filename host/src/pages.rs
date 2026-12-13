//! A mod's page host (TECHNICAL 8.2 to 8.4): files with their security headers,
//! `POST /call`, `GET /channel` and `GET /events`. The caller comes from the entry point, never
//! from a request field.

use crate::{Caller, Host, LocalName, api};
use axum::Json;
use axum::body::Body;
use axum::extract::FromRequestParts;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{Method, Request, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tokio_stream::StreamExt;

const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; media-src 'self' blob:; connect-src 'self'; worker-src 'self'; manifest-src 'self'; form-action 'self'; base-uri 'none'; frame-src 'none'; frame-ancestors 'none'; object-src 'none'";

pub(crate) fn plain(status: u16, text: &str) -> Response {
    (
        StatusCode::from_u16(status).expect("valid status"),
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        text.to_owned(),
    )
        .into_response()
}
pub(crate) fn not_found() -> Response {
    secure(plain(404, "not found"))
}
fn secure(mut response: Response) -> Response {
    for (name, value) in [
        ("content-security-policy", CSP),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("cross-origin-opener-policy", "same-origin"),
        ("cross-origin-resource-policy", "same-origin"),
        ("cache-control", "no-store"),
    ] {
        response.headers_mut().insert(
            header::HeaderName::from_static(name),
            header::HeaderValue::from_static(value),
        );
    }
    response
}
fn secure_page(response: Response, local: &LocalName, port: u16) -> Response {
    let mut response = secure(response);
    let policy = CSP.replace(
        "connect-src 'self'",
        &format!("connect-src 'self' ws://{local}.localhost:{port}"),
    );
    response.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        policy.parse().expect("valid CSP"),
    );
    response
}

pub(crate) fn respond(
    host: &Host,
    local: &LocalName,
    port: u16,
    method: &Method,
    encoded: &str,
) -> Response {
    let mut response = file(host, local, method, encoded);
    if method == Method::HEAD {
        *response.body_mut() = Body::empty();
    }
    secure_page(response, local, port)
}

pub(crate) async fn call(
    host: &Arc<Host>,
    local: LocalName,
    port: u16,
    request: Request<Body>,
) -> Response {
    if host.get(&local).is_none() {
        return secure_page(not_found(), &local, port);
    }
    secure_page(
        call_response(host, local.clone(), port, request).await,
        &local,
        port,
    )
}

/// One page transport owns both calls and the events they cause (8.2, 8.4).
pub(crate) async fn channel(
    host: &Arc<Host>,
    local: LocalName,
    port: u16,
    request: Request<Body>,
    shutdown: tokio::sync::watch::Receiver<bool>,
) -> Response {
    if !available(host, &local) {
        return secure_page(not_found(), &local, port);
    }
    let origin = format!("http://{local}.localhost:{port}");
    let mut origins = request.headers().get_all(header::ORIGIN).iter();
    if origins.next().and_then(|v| v.to_str().ok()) != Some(origin.as_str())
        || origins.next().is_some()
    {
        return secure_page(
            api::error(403, "forbidden", "Origin must match the mod origin"),
            &local,
            port,
        );
    }
    let (mut parts, _) = request.into_parts();
    let Ok(upgrade) = WebSocketUpgrade::from_request_parts(&mut parts, &()).await else {
        return secure_page(
            api::error(400, "bad_request", "use WebSocket"),
            &local,
            port,
        );
    };
    let host = Arc::clone(host);
    let page = local.clone();
    secure_page(
        upgrade
            .max_message_size(1 << 20)
            .on_upgrade(move |socket| run_channel(host, local, socket, shutdown)),
        &page,
        port,
    )
}

async fn run_channel(
    host: Arc<Host>,
    local: LocalName,
    mut socket: WebSocket,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) {
    let async_model = host
        .catalog
        .lock()
        .expect("catalog lock")
        .components
        .get(&local)
        .is_some_and(|compiled| compiled.async_model());
    let conn = (!async_model).then(|| host.hub.open_conn(&local));
    let connection = conn
        .as_ref()
        .map_or_else(crate::agent::streams::random_id, |conn| {
            conn.id().to_owned()
        });
    if socket
        .send(Message::Text(
            json!({"type":"connection","id":connection.clone()})
                .to_string()
                .into(),
        ))
        .await
        .is_err()
    {
        return;
    }
    let (tx, mut rx) = tokio::sync::mpsc::channel::<(String, Arc<crate::CallInterrupt>)>(32);
    let (direct_tx, mut direct_rx) = tokio::sync::mpsc::channel::<String>(1);
    if async_model {
        host.page_connections
            .lock()
            .expect("page connections lock")
            .insert(
                connection.clone(),
                crate::PageConnection {
                    local: local.clone(),
                    sender: direct_tx,
                },
            );
    }
    let mut events: std::pin::Pin<Box<dyn tokio_stream::Stream<Item = String> + Send>> =
        if let Some(conn) = conn {
            Box::pin(
                host.bus
                    .channel_with_connection(local.clone(), shutdown.clone(), conn),
            )
        } else {
            Box::pin(
                host.bus
                    .channel_without_connection(local.clone(), shutdown.clone()),
            )
        };
    let slots = Arc::new(tokio::sync::Semaphore::new(32));
    loop {
        tokio::select! {
            _ = shutdown.changed() => break,
            next = socket.recv() => {
                let text = match next {
                    Some(Ok(Message::Text(text))) => text,
                    Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Binary(_))) => continue,
                    _ => break,
                };
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Call { id: String, #[serde(rename="fn")] function: String, args: Value }
                let parsed = serde_json::from_str::<Call>(&text);
                let id = serde_json::from_str::<Value>(&text).ok()
                    .and_then(|value| value.get("id")?.as_str().map(str::to_owned));
                let call = match parsed {
                    Ok(call) if call.id.len() <= 128 && matches!(call.args, Value::Object(_) | Value::Array(_) | Value::Null) => call,
                    _ => {
                        let Some(id) = id else { break; };
                        if socket.send(Message::Text(json!({"id":id,"error":{"code":"bad_request","message":"invalid page call"}}).to_string().into())).await.is_err() { break; }
                        continue;
                    }
                };
                let Ok(permit) = Arc::clone(&slots).try_acquire_owned() else {
                    if socket.send(Message::Text(json!({"id":call.id,"error":{"code":"full","message":"too many page calls"}}).to_string().into())).await.is_err() { break; }
                    continue;
                };
                let host = Arc::clone(&host);
                let local = local.clone();
                let connection = connection.clone();
                let tx = tx.clone();
                // Register before spawning: a channel close in the next select turn must also
                // cancel a call whose worker has not started yet (6.6 step 7).
                let cancel = host.begin_page_call(&connection);
                tokio::spawn(async move {
                    let _permit = permit;
                    let result = host.call_connection_cancel(Caller::Page, local, call.function, call.args, Some(connection.clone()), Some(Arc::clone(&cancel))).await;
                    let message = match result {
                        Ok(value) => json!({"id":call.id,"value":value}),
                        Err(error) => json!({"id":call.id,"error":error}),
                    };
                    let _ = tx.send((message.to_string(), cancel)).await;
                });
            }
            next = events.next() => {
                let Some(message) = next else { break; };
                if message.starts_with("{\"type\":\"connection\"") { continue; }
                if socket.send(Message::Text(message.into())).await.is_err() { break; }
            }
            Some((message, cancel)) = rx.recv() => {
                if socket.send(Message::Text(message.into())).await.is_err() {
                    cancel.stop();
                    break;
                }
                cancel.reply_sent();
                host.finish_page_call(&connection, &cancel);
            }
            Some(message) = direct_rx.recv() => {
                if socket.send(Message::Text(message.into())).await.is_err() { break; }
            }
        }
    }
    host.close_page_calls(&connection);
    host.page_connections
        .lock()
        .expect("page connections lock")
        .remove(&connection);
    host.close_page_handles(&connection);
    host.close_access_connection(&connection);
}

async fn call_response(
    host: &Arc<Host>,
    local: LocalName,
    port: u16,
    request: Request<Body>,
) -> Response {
    if request.method() != Method::POST {
        let mut response = api::error(405, "bad_request", "use POST");
        response
            .headers_mut()
            .insert(header::ALLOW, header::HeaderValue::from_static("POST"));
        return response;
    }
    let origin = format!("http://{local}.localhost:{port}");
    let mut origins = request.headers().get_all(header::ORIGIN).iter();
    let Some(supplied_origin) = origins.next() else {
        return api::error(
            403,
            "forbidden",
            format!("the Origin header is missing; it must be {origin}"),
        );
    };
    if supplied_origin.to_str().ok() != Some(origin.as_str()) || origins.next().is_some() {
        return api::error(403, "forbidden", "Origin must match the mod origin");
    }
    if !request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("application/json"))
    {
        return api::error(415, "bad_request", "use application/json");
    }
    let bytes = match api::read_body(request.into_body(), 1 << 20).await {
        Ok(bytes) => bytes,
        Err(message) => return api::body_too_large(message),
    };
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Call {
        #[serde(rename = "fn")]
        function: String,
        args: Value,
        connection: Option<String>,
    }
    let body: serde_json::Map<String, Value> = match serde_json::from_slice(&bytes) {
        Ok(body) => body,
        Err(e) => return api::error(400, "bad_request", e),
    };
    let call: Call = match serde_json::from_value(Value::Object(body)) {
        Ok(call) => call,
        Err(e) => return api::error(400, "bad_request", e),
    };
    if !matches!(call.args, Value::Object(_) | Value::Array(_) | Value::Null) {
        return api::error(400, "bad_request", "args must be an object, array or null");
    }
    if call.connection.is_some() {
        return api::error(400, "bad_request", "page connection belongs to its channel");
    }
    match host
        .call_connection(Caller::Page, local, call.function, call.args, None)
        .await
    {
        Ok(value) => Json(json!({"value":value})).into_response(),
        Err(error) => (
            StatusCode::from_u16(error.status()).expect("valid call status"),
            Json(json!({"error":error})),
        )
            .into_response(),
    }
}

fn available(host: &Host, local: &LocalName) -> bool {
    host.catalog
        .lock()
        .expect("lock poisoned: another thread panicked while holding it")
        .mods
        .iter()
        .any(|m| &m.local == local && m.enabled && m.error.is_none())
}

pub(crate) fn events(
    host: &Host,
    local: LocalName,
    port: u16,
    request: Request<Body>,
    shutdown: tokio::sync::watch::Receiver<bool>,
) -> Response {
    if !available(host, &local) {
        return secure_page(not_found(), &local, port);
    }
    let response = if request.method() != Method::GET {
        let mut response = api::error(405, "bad_request", "use GET");
        response
            .headers_mut()
            .insert(header::ALLOW, header::HeaderValue::from_static("GET"));
        response
    } else {
        let origin = format!("http://{local}.localhost:{port}");
        let mut origins = request.headers().get_all(header::ORIGIN).iter();
        if origins
            .next()
            .is_some_and(|v| v.to_str().ok() != Some(origin.as_str()))
            || origins.next().is_some()
        {
            api::error(403, "forbidden", "Origin must match the mod origin")
        } else {
            let async_model = host
                .catalog
                .lock()
                .expect("catalog lock")
                .components
                .get(&local)
                .is_some_and(|compiled| compiled.async_model());
            if async_model {
                host.bus
                    .response(local.clone(), shutdown, std::time::Duration::from_secs(15))
            } else {
                let connection = host.hub.open_conn(&local);
                host.bus.response_with_connection(
                    local.clone(),
                    shutdown,
                    std::time::Duration::from_secs(15),
                    connection,
                )
            }
        }
    };
    secure_page(response, &local, port)
}

fn file(host: &Host, local: &LocalName, method: &Method, encoded: &str) -> Response {
    if !available(host, local) {
        return not_found();
    }
    let Some(path) = decode_path(encoded) else {
        return not_found();
    };
    if path == "/watane.js" {
        if method != Method::GET && method != Method::HEAD {
            return file_method_not_allowed();
        }
        let mut response = (
            [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
            crate::WATANE_JS,
        )
            .into_response();
        response
            .headers_mut()
            .insert(header::CONTENT_LENGTH, crate::WATANE_JS.len().into());
        return response;
    }
    if matches!(path.as_str(), "/call" | "/events") {
        return not_found();
    }
    let Some(relative) = path.strip_prefix('/') else {
        return not_found();
    };
    let relative = if relative.is_empty() {
        "index.html"
    } else {
        relative
    };
    if relative.split('/').any(|segment| {
        segment.is_empty() || segment.starts_with('.') || segment.contains(['\\', '\0'])
    }) {
        return not_found();
    }
    let Ok(mods) = crate::catalog::mods_root(host.home()) else {
        return not_found();
    };
    let root = mods.join(local.as_ref()).join("ui");
    let Ok(root) = root.canonicalize() else {
        return not_found();
    };
    let Ok(file) = root.join(relative).canonicalize() else {
        return not_found();
    };
    if !file.starts_with(&root) || !file.is_file() {
        return not_found();
    }
    if method != Method::GET && method != Method::HEAD {
        return file_method_not_allowed();
    }
    let Ok(bytes) = fs::read(&file) else {
        return not_found();
    };
    let length = bytes.len();
    let mut response = Body::from(bytes).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static(content_type(&file)),
    );
    response
        .headers_mut()
        .insert(header::CONTENT_LENGTH, length.into());
    response
}

fn file_method_not_allowed() -> Response {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        [(header::ALLOW, "GET, HEAD")],
    )
        .into_response()
}

fn decode_path(path: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(path.len());
    let mut input = path.bytes();
    while let Some(b) = input.next() {
        if b == b'%' {
            let high = (input.next()? as char).to_digit(16)?;
            let low = (input.next()? as char).to_digit(16)?;
            bytes.push((high * 16 + low) as u8);
        } else {
            bytes.push(b);
        }
    }
    String::from_utf8(bytes).ok()
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|s| s.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}
