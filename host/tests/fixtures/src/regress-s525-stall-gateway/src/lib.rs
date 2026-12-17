//! A gateway that sends a moved HTTP request (TECHNICAL 6.6, 19.4).

wit_bindgen::generate!({ path: "../../mods/s525-gateway/wit", world: "s525-gateway", generate_all });
use wasi::http::types;
use wit_bindgen::rt::async_support::spawn_local;

struct Gateway;
impl exports::mods::s525_gateway::api::Guest for Gateway {
    async fn forward(req: types::Request) -> Result<types::Response, String> {
        drop(req);
        let headers = types::Fields::new();
        headers.append("x-saw-gateway", b"b").map_err(|e| format!("header:{e:?}"))?;
        let (trailers_writer, trailers) = wit_future::new(|| Ok(None));
        drop(trailers_writer);
        let (mut writer, body) = wit_stream::new::<u8>();
        drop(spawn_local(async move {
            let _ = writer.write_all(vec![0u8; 8192]).await;
            let (never_writer, mut never) = wit_stream::new::<u8>();
            let _ = never.read(Vec::with_capacity(1)).await;
            drop(never_writer);
            drop(writer);
        }));
        let (response, _sent) = types::Response::new(headers, Some(body), trailers);
        Ok(response)
    }
}
export!(Gateway);
