//! O5 guest: one component, instantiated twice (mod A and mod B, each its own store).
wit_bindgen::generate!({ path: "wit", world: "gate", generate_all });
use probe::objects::relay;
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;
use wasi::http::{client, types};

const WRITE_CHUNK: usize = 8 * 1024;
const READ_CAP: usize = 16 * 1024;

fn req_byte(i: usize) -> u8 {
    (i % 251) as u8
}
/// The fake upstream echoes each request byte XOR 0xA5.
fn resp_byte(i: usize) -> u8 {
    req_byte(i) ^ 0xA5
}

async fn join2<A: Future, B: Future>(a: A, b: B) -> (A::Output, B::Output) {
    let mut a = pin!(a);
    let mut b = pin!(b);
    let (mut ra, mut rb) = (None, None);
    poll_fn(|cx| {
        if ra.is_none() {
            if let Poll::Ready(v) = a.as_mut().poll(cx) {
                ra = Some(v);
            }
        }
        if rb.is_none() {
            if let Poll::Ready(v) = b.as_mut().poll(cx) {
                rb = Some(v);
            }
        }
        if ra.is_some() && rb.is_some() {
            Poll::Ready((ra.take().unwrap(), rb.take().unwrap()))
        } else {
            Poll::Pending
        }
    })
    .await
}

struct Probe;
impl Guest for Probe {
    async fn run_a(authority: String, size: u32, mode: String) -> Result<String, String> {
        let size = size as usize;
        let use_relay = mode != "direct";
        let headers = types::Fields::new();
        if mode == "relay-copy" {
            headers
                .set("x-gateway-copy", &[b"1".to_vec()])
                .map_err(|e| format!("headers:{e:?}"))?;
        }
        headers
            .set("x-from", &[b"mod-a".to_vec()])
            .map_err(|e| format!("headers:{e:?}"))?;
        let (trailers_writer, trailers) = wit_future::new(|| Ok(None));
        drop(trailers_writer);
        let (mut body_writer, body_reader) = wit_stream::new();
        let (request, _request_result) =
            types::Request::new(headers, Some(body_reader), trailers, None);
        request.set_method(&types::Method::Post).map_err(|_| "method")?;
        request
            .set_scheme(Some(&types::Scheme::Https))
            .map_err(|_| "scheme")?;
        request
            .set_authority(Some(&authority))
            .map_err(|_| "authority")?;
        request
            .set_path_with_query(Some("/echo"))
            .map_err(|_| "path")?;

        // Writer: the request body, streamed in 8 KiB writes while the response is awaited/read.
        let write = async move {
            let mut written = 0usize;
            let mut writes = 0u32;
            while written < size {
                let n = WRITE_CHUNK.min(size - written);
                let chunk: Vec<u8> = (written..written + n).map(req_byte).collect();
                let rest = body_writer.write_all(chunk).await;
                if !rest.is_empty() {
                    return format!("writer stopped at {written} (+{} unwritten)", rest.len());
                }
                written += n;
                writes += 1;
            }
            drop(body_writer);
            format!("wrote {written} bytes in {writes} writes")
        };
        // Sender + reader: send (direct or via relay), then read the response body as a stream.
        let send_and_read = async move {
            let response = if use_relay {
                relay::forward(request).await.map_err(|e| format!("relay:{e}"))?
            } else {
                client::send(request)
                    .await
                    .map_err(|e| format!("send:{e:?}"))?
            };
            let status = response.get_status_code();
            let saw_key = response
                .get_headers()
                .get("x-upstream-saw-api-key")
                .into_iter()
                .next()
                .map(|v| String::from_utf8_lossy(&v).into_owned())
                .unwrap_or_else(|| "-".into());
            let (_res_writer, res_reader) = wit_future::new(|| Ok(()));
            let (mut body, _trailers) = types::Response::consume_body(response, res_reader);
            let mut got = 0usize;
            let mut reads = 0u32;
            let mut max_read = 0usize;
            let mut first_bad = None;
            loop {
                let (_status, part) = body.read(Vec::with_capacity(READ_CAP)).await;
                if part.is_empty() {
                    break;
                }
                reads += 1;
                max_read = max_read.max(part.len());
                for (k, b) in part.iter().enumerate() {
                    if first_bad.is_none() && *b != resp_byte(got + k) {
                        first_bad = Some(got + k);
                    }
                }
                got += part.len();
            }
            Ok::<String, String>(format!(
                "status={status} saw_api_key={saw_key} read {got} bytes in {reads} reads (max {max_read}/read), in_order={}",
                first_bad.map_or("true".to_string(), |i| format!("false@{i}"))
            ))
        };
        let (wrote, result) = join2(write, send_and_read).await;
        result.map(|r| format!("{r}; {wrote}")).map_err(|e| format!("{e}; {wrote}"))
    }

    async fn gateway(req: types::Request) -> Result<types::Response, String> {
        let method = req.get_method();
        let scheme = req.get_scheme();
        let authority = req.get_authority();
        let path = req.get_path_with_query();
        // get-headers is immutable; clone gives a mutable copy.
        let headers = req.get_headers().clone();
        headers
            .append("x-api-key", b"secret-of-mod-b")
            .map_err(|e| format!("append:{e:?}"))?;
        let (_res_writer, res_reader) = wit_future::new(|| Ok(()));
        let (body, trailers) = types::Request::consume_body(req, res_reader);
        let copy = !headers.get("x-gateway-copy").is_empty();
        let body = if copy { copy_through_b(body)? } else { body };
        let (out, _out_result) = types::Request::new(headers, Some(body), trailers, None);
        out.set_method(&method).map_err(|_| "method")?;
        out.set_scheme(scheme.as_ref()).map_err(|_| "scheme")?;
        out.set_authority(authority.as_deref())
            .map_err(|_| "authority")?;
        out.set_path_with_query(path.as_deref())
            .map_err(|_| "path")?;
        client::send(out).await.map_err(|e| format!("gateway send:{e:?}"))
    }
}
/// Re-pipe the body through a stream B creates, so every byte passes B's linear memory.
/// The copy must outlive `gateway`'s return (the upstream pulls the body only while A reads
/// the response), so it needs a background task: wit-bindgen `async-spawn`.
#[cfg(feature = "copy")]
fn copy_through_b(
    mut incoming: wit_bindgen::StreamReader<u8>,
) -> Result<wit_bindgen::StreamReader<u8>, String> {
    let (mut writer, reader) = wit_stream::new();
    drop(wit_bindgen::spawn_local(async move {
        loop {
            let (_s, part) = incoming.read(Vec::with_capacity(4096)).await;
            if part.is_empty() {
                break;
            }
            if !writer.write_all(part).await.is_empty() {
                break;
            }
        }
    }));
    Ok(reader)
}
#[cfg(not(feature = "copy"))]
fn copy_through_b(
    _incoming: wit_bindgen::StreamReader<u8>,
) -> Result<wit_bindgen::StreamReader<u8>, String> {
    Err("copy mode needs the guest feature `copy` (wit-bindgen/async-spawn)".into())
}
export!(Probe);
