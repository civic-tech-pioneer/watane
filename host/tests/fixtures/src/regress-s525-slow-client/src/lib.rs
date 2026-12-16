//! A client that hands a streamed HTTP request to a gateway (TECHNICAL 6.6, 19.4).

wit_bindgen::generate!({ path: "../../mods/s525-client/wit", world: "s525-client", generate_all });
use mods::s525_gateway::api as gateway;
use wasi::http::{client, types};
use wit_bindgen::rt::async_support::spawn_local;

fn request() -> types::Request {
    let headers = types::Fields::new();
    headers.append("x-from", b"a").unwrap();
    let (writer, trailers) = wit_future::new(|| Ok(None));
    drop(writer);
    let (mut writer, body) = wit_stream::new::<u8>();
    drop(spawn_local(async move {
        let _ = writer.write_all(vec![0u8; 8192]).await;
        let (never_writer, mut never) = wit_stream::new::<u8>();
        let _ = never.read(Vec::with_capacity(1)).await;
        drop(never_writer);
        drop(writer);
    }));
    let (request, _sent) = types::Request::new(headers, Some(body), trailers, None);
    request.set_method(&types::Method::Post).unwrap();
    request.set_scheme(Some(&types::Scheme::Https)).unwrap();
    request.set_authority(Some("api.openai.com")).unwrap();
    request.set_path_with_query(Some("/echo")).unwrap();
    request
}

struct Client;
impl exports::mods::s525_client::api::Guest for Client {
    async fn direct() -> String {
        match client::send(request()).await {
            Ok(_) => "unexpected-allow".into(),
            Err(_) => "denied".into(),
        }
    }

    async fn run() -> String {
        let response = match gateway::forward(request()).await {
            Ok(response) => response,
            Err(error) => return format!("gateway:{error}"),
        };
        if response.get_status_code() != 200 {
            return "bad-status".into();
        }
        if response.get_headers().get("x-saw-gateway") != [b"b".to_vec()] {
            return "missing-gateway-header".into();
        }
        let (writer, done) = wit_future::new(|| Ok(()));
        drop(writer);
        let (mut body, trailers) = types::Response::consume_body(response, done);
        let mut got = 0usize;
        loop {
            let (_status, part) = body.read(Vec::with_capacity(16 * 1024)).await;
            if part.is_empty() {
                break;
            }
            if part
                .iter()
                .enumerate()
                .any(|(i, byte)| *byte != ((got + i) / 8192) as u8)
            {
                return format!("bad-byte:{got}");
            }
            got += part.len();
        }
        if let Err(error) = trailers.await {
            return format!("response:{error:?}");
        }
        format!("ok:{got}")
    }
}
export!(Client);
