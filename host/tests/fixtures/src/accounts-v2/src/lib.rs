//! Account-bound HTTP guest with a real request and body reader (TECHNICAL 19.4).

wit_bindgen::generate!({ path: "../../mods/accounts-v2/wit", world: "accounts-v2", generate_all });

use wasi::http::types::{Fields, Method, Request, Response, Scheme};
use wit_bindgen::rt::async_support::spawn_local;

struct Client;
fn request(url: String, method: String, body: String) -> Result<Request, String> {
        let Some((scheme, rest)) = url.split_once("://") else { return Err("bad-url".into()) };
        let Some((authority, path)) = rest.split_once('/') else { return Err("bad-url".into()) };
        let headers = Fields::new();
        let (trailers_writer, trailers) = wit_future::new(|| Ok(None));
        drop(trailers_writer);
        let contents = if body.is_empty() { None } else {
            let (mut writer, reader) = wit_stream::new::<u8>();
            drop(spawn_local(async move { let _ = writer.write_all(body.into_bytes()).await; }));
            Some(reader)
        };
        let (request, _sent) = Request::new(headers, contents, trailers, None);
        let method = match method.as_str() { "GET" => Method::Get, "POST" => Method::Post, _ => return Err("bad-method".into()) };
        request.set_method(&method).expect("method");
        request.set_scheme(Some(if scheme == "https" { &Scheme::Https } else { &Scheme::Http })).expect("scheme");
        request.set_authority(Some(authority)).expect("authority");
        request.set_path_with_query(Some(&format!("/{path}"))).expect("path");
        Ok(request)
}
async fn read_response(response: Response) -> String {
        let status = response.get_status_code();
        let (done_writer, done) = wit_future::new(|| Ok(()));
        drop(done_writer);
        let (mut content, trailers) = Response::consume_body(response, done);
        let mut bytes = vec![];
        while let Some(byte) = content.next().await { bytes.push(byte); }
        if let Err(error) = trailers.await { panic!("body-error:{error:?}"); }
        format!("{{\"status\":{status},\"body\":{}}}", serde_json::to_string(&String::from_utf8_lossy(&bytes)).unwrap())
}
impl exports::mods::accounts_v2::api::Guest for Client {
    async fn send(account: String, url: String, method: String, body: String) -> String {
        let request = match request(url, method, body) { Ok(request) => request, Err(error) => return error };
        let sending = match watane::host::accounts::send(&account, request) {
            Ok(sending) => sending,
            Err(error) => return format!("{error:?}"),
        };
        let response = match sending.response.await {
            Ok(response) => response,
            Err(error) => return format!("{error:?}"),
        };
        read_response(response).await
    }
    async fn direct(url: String, method: String, body: String) -> String {
        let request = match request(url, method, body) { Ok(request) => request, Err(error) => return error };
        match wasi::http::client::send(request).await {
            Ok(answer) => read_response(answer).await,
            Err(error) => format!("{error:?}"),
        }
    }
}

export!(Client);
