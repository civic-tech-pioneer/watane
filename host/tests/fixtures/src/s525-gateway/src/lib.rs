//! A gateway that sends a moved HTTP request (TECHNICAL 6.6, 19.4).

wit_bindgen::generate!({ path: "../../mods/s525-gateway/wit", world: "s525-gateway", generate_all });
use wasi::http::{client, types};

struct Gateway;
impl exports::mods::s525_gateway::api::Guest for Gateway {
    async fn forward(req: types::Request) -> Result<types::Response, String> {
        let method = req.get_method();
        let scheme = req.get_scheme();
        let authority = req.get_authority();
        let path = req.get_path_with_query();
        let headers = req.get_headers().clone();
        headers
            .append("x-gateway", b"b")
            .map_err(|e| format!("header:{e:?}"))?;
        let (writer, done) = wit_future::new(|| Ok(()));
        drop(writer);
        let (body, trailers) = types::Request::consume_body(req, done);
        let (out, _sent) = types::Request::new(headers, Some(body), trailers, None);
        out.set_method(&method).map_err(|_| "method")?;
        out.set_scheme(scheme.as_ref()).map_err(|_| "scheme")?;
        out.set_authority(authority.as_deref())
            .map_err(|_| "authority")?;
        out.set_path_with_query(path.as_deref())
            .map_err(|_| "path")?;
        client::send(out).await.map_err(|e| format!("send:{e:?}"))
    }
}
export!(Gateway);
