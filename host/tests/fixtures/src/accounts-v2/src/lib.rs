//! Account-bound HTTP guest with a real request and body reader (TECHNICAL 19.4).

wit_bindgen::generate!({ path: "../../mods/accounts-v2/wit", world: "accounts-v2", generate_all });

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use wasi::http::types::{Fields, Method, Request, Response, Scheme};
use wit_bindgen::rt::async_support::spawn_local;

static PROGRESS_COUNT: AtomicU32 = AtomicU32::new(0);
static PROGRESS_DONE: AtomicBool = AtomicBool::new(false);
static RESPONSE_READY: AtomicBool = AtomicBool::new(false);
static HELD_RESPONSE: Mutex<Option<Response>> = Mutex::new(None);

struct Client;
fn request(url: String, method: String, body: String) -> Result<Request, String> {
    request_with_fields(url, method, body, None, None)
}
fn request_with_header(
    url: String,
    method: String,
    body: String,
    header: Option<(String, String)>,
) -> Result<Request, String> {
    request_with_fields(url, method, body, header, None)
}
fn request_with_fields(
    url: String,
    method: String,
    body: String,
    header: Option<(String, String)>,
    trailer: Option<(String, String)>,
) -> Result<Request, String> {
    let Some((scheme, rest)) = url.split_once("://") else {
        return Err("bad-url".into());
    };
    let Some((authority, path)) = rest.split_once('/') else {
        return Err("bad-url".into());
    };
    let headers = Fields::new();
    if let Some((name, value)) = header {
        headers
            .append(&name, value.as_bytes())
            .map_err(|error| format!("{error:?}"))?;
    }
    let (trailers_writer, trailers) = wit_future::new(|| Ok(None));
    if let Some((name, value)) = trailer {
        let fields = Fields::new();
        fields
            .append(&name, value.as_bytes())
            .map_err(|error| format!("{error:?}"))?;
        drop(spawn_local(async move {
            let _ = trailers_writer.write(Ok(Some(fields))).await;
        }));
    } else {
        drop(trailers_writer);
    }
    let contents = if body.is_empty() {
        None
    } else {
        let (mut writer, reader) = wit_stream::new::<u8>();
        drop(spawn_local(async move {
            let _ = writer.write_all(body.into_bytes()).await;
        }));
        Some(reader)
    };
    let (request, _sent) = Request::new(headers, contents, trailers, None);
    let method = match method.as_str() {
        "GET" => Method::Get,
        "POST" => Method::Post,
        _ => return Err("bad-method".into()),
    };
    request.set_method(&method).expect("method");
    request
        .set_scheme(Some(if scheme == "https" {
            &Scheme::Https
        } else {
            &Scheme::Http
        }))
        .expect("scheme");
    request.set_authority(Some(authority)).expect("authority");
    request
        .set_path_with_query(Some(&format!("/{path}")))
        .expect("path");
    Ok(request)
}
async fn read_response(response: Response) -> String {
    let status = response.get_status_code();
    let (done_writer, done) = wit_future::new(|| Ok(()));
    drop(done_writer);
    let (mut content, trailers) = Response::consume_body(response, done);
    let mut bytes = vec![];
    while let Some(byte) = content.next().await {
        bytes.push(byte);
    }
    if let Err(error) = trailers.await {
        panic!("body-error:{error:?}");
    }
    format!(
        "{{\"status\":{status},\"body\":{}}}",
        serde_json::to_string(&String::from_utf8_lossy(&bytes)).unwrap()
    )
}
impl exports::mods::accounts_v2::api::Guest for Client {
    async fn send_with_trailer(account: String, url: String, name: String, value: String) -> String {
        let request = match request_with_fields(
            url,
            "POST".into(),
            "".into(),
            None,
            Some((name, value)),
        ) {
            Ok(request) => request,
            Err(error) => return error,
        };
        let sending = match watane::host::accounts::send(&account, request) {
            Ok(sending) => sending,
            Err(error) => return format!("{error:?}"),
        };
        match sending.response.await {
            Ok(answer) => read_response(answer).await,
            Err(error) => format!("{error:?}"),
        }
    }
    async fn direct_with_header(url: String, name: String, value: String) -> String {
        let request = match request_with_header(url, "GET".into(), "".into(), Some((name, value))) {
            Ok(request) => request,
            Err(error) => return error,
        };
        match wasi::http::client::send(request).await {
            Ok(answer) => read_response(answer).await,
            Err(error) => format!("{error:?}"),
        }
    }
    async fn send_with_header(account: String, url: String, name: String, value: String) -> String {
        let request = match request_with_header(url, "POST".into(), "".into(), Some((name, value)))
        {
            Ok(request) => request,
            Err(error) => return error,
        };
        let sending = match watane::host::accounts::send(&account, request) {
            Ok(sending) => sending,
            Err(error) => return format!("{error:?}"),
        };
        match sending.response.await {
            Ok(answer) => read_response(answer).await,
            Err(error) => format!("{error:?}"),
        }
    }
    async fn begin(account: String, url: String, method: String, body: String) -> String {
        PROGRESS_COUNT.store(0, Ordering::SeqCst);
        PROGRESS_DONE.store(false, Ordering::SeqCst);
        RESPONSE_READY.store(false, Ordering::SeqCst);
        *HELD_RESPONSE.lock().unwrap() = None;
        let request = match request(url, method, body) {
            Ok(request) => request,
            Err(error) => return error,
        };
        let sending = match watane::host::accounts::send(&account, request) {
            Ok(sending) => sending,
            Err(error) => return format!("{error:?}"),
        };
        drop(spawn_local(async move {
            let mut progress = sending.progress;
            while progress.next().await.is_some() {
                PROGRESS_COUNT.fetch_add(1, Ordering::SeqCst);
            }
            PROGRESS_DONE.store(true, Ordering::SeqCst);
        }));
        drop(spawn_local(async move {
            if let Ok(response) = sending.response.await {
                *HELD_RESPONSE.lock().unwrap() = Some(response);
                RESPONSE_READY.store(true, Ordering::SeqCst);
            }
        }));
        "started".into()
    }
    async fn progress_count() -> u32 {
        PROGRESS_COUNT.load(Ordering::SeqCst)
    }
    async fn progress_done() -> bool {
        PROGRESS_DONE.load(Ordering::SeqCst)
    }
    async fn response_ready() -> bool {
        RESPONSE_READY.load(Ordering::SeqCst)
    }
    async fn response_held() -> bool {
        HELD_RESPONSE.lock().unwrap().is_some()
    }
    async fn read_capped(account: String, url: String, limit: u32) -> String {
        let request = match request(url, "POST".into(), "".into()) {
            Ok(request) => request,
            Err(error) => return error,
        };
        let response = if account == "direct" {
            match wasi::http::client::send(request).await {
                Ok(response) => response,
                Err(error) => return format!("{error:?}"),
            }
        } else {
            let sending = match watane::host::accounts::send(&account, request) {
                Ok(sending) => sending,
                Err(error) => return format!("{error:?}"),
            };
            match sending.response.await {
                Ok(response) => response,
                Err(error) => return format!("{error:?}"),
            }
        };
        let (done_writer, done) = wit_future::new(|| Ok(()));
        drop(done_writer);
        let (mut content, trailers) = Response::consume_body(response, done);
        let mut count = 0;
        while count < limit && content.next().await.is_some() {
            count += 1;
        }
        drop(content);
        drop(trailers);
        format!("read:{count}")
    }
    async fn send(account: String, url: String, method: String, body: String) -> String {
        let request = match request(url, method, body) {
            Ok(request) => request,
            Err(error) => return error,
        };
        let response = if account == "direct" {
            match wasi::http::client::send(request).await {
                Ok(response) => response,
                Err(error) => return format!("{error:?}"),
            }
        } else {
            let sending = match watane::host::accounts::send(&account, request) {
                Ok(sending) => sending,
                Err(error) => return format!("{error:?}"),
            };
            match sending.response.await {
                Ok(response) => response,
                Err(error) => return format!("{error:?}"),
            }
        };
        read_response(response).await
    }
    async fn direct(url: String, method: String, body: String) -> String {
        let request = match request(url, method, body) {
            Ok(request) => request,
            Err(error) => return error,
        };
        match wasi::http::client::send(request).await {
            Ok(answer) => read_response(answer).await,
            Err(error) => format!("{error:?}"),
        }
    }
}

export!(Client);
