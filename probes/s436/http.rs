//! Links wasi:http@0.3 to an exact-hostname grant hook and probes bounded, partial body reads.
use bytes::Bytes;
use http_body::{Body, Frame, SizeHint};
use http_body_util::BodyExt;
use std::{
    collections::VecDeque,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
};
use wasmtime::{
    Config, Engine, Store,
    component::{Component, Linker},
};
use wasmtime_wasi::{ResourceTable, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};
use wasmtime_wasi_http::{
    Error, RequestOptions, WasiBody, WasiHttpCtx, WasiHttpCtxView, WasiHttpHooks, WasiHttpView,
};
type Io = Box<dyn Future<Output = Result<(), Error>> + Send>;
type SendResponse = Box<dyn Future<Output = Result<(http::Response<WasiBody>, Io), Error>> + Send>;

struct TrackedBody {
    chunks: VecDeque<Bytes>,
    delivered: usize,
    events: Arc<Mutex<Vec<String>>>,
}
impl Body for TrackedBody {
    type Data = Bytes;
    type Error = Error;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Error>>> {
        let chunk = self.chunks.pop_front();
        if let Some(chunk) = chunk {
            self.delivered += chunk.len();
            Poll::Ready(Some(Ok(Frame::data(chunk))))
        } else {
            Poll::Ready(None)
        }
    }
    fn is_end_stream(&self) -> bool {
        self.chunks.is_empty()
    }
    fn size_hint(&self) -> SizeHint {
        SizeHint::new()
    }
}
impl Drop for TrackedBody {
    fn drop(&mut self) {
        self.events.lock().unwrap().push(format!(
            "response body dropped after {} bytes were pulled",
            self.delivered
        ));
    }
}
struct Hooks {
    events: Arc<Mutex<Vec<String>>>,
}
impl WasiHttpHooks for Hooks {
    fn send_request(
        &mut self,
        request: http::Request<WasiBody>,
        _options: Option<RequestOptions>,
        _fut: Io,
    ) -> SendResponse {
        let uri = request.uri().clone();
        self.events.lock().unwrap().push(format!("hook saw {uri}"));
        let granted = uri.scheme_str() == Some("https")
            && uri
                .host()
                .is_some_and(|host| host.eq_ignore_ascii_case("allowed.test"));
        if !granted {
            return Box::new(async { Err(Error::HttpRequestDenied) });
        }
        if let Some(size) = request
            .headers()
            .get(http::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
        {
            if size > 8 {
                return Box::new(async move { Err(Error::HttpRequestBodySize(Some(size))) });
            }
        }
        if uri.path() == "/big" {
            return Box::new(async { Err(Error::HttpResponseBodySize(Some(9))) });
        }
        let events = self.events.clone();
        Box::new(async move {
            let mut input = request.into_body();
            let mut total = 0u64;
            while let Some(frame) = input.frame().await {
                if let Ok(bytes) = frame?.into_data() {
                    total += bytes.len() as u64;
                    if total > 8 {
                        return Err(Error::HttpRequestBodySize(Some(total)));
                    }
                }
            }
            events
                .lock()
                .unwrap()
                .push(format!("request body accepted {total} bytes"));
            let body = TrackedBody {
                chunks: VecDeque::from([
                    Bytes::from_static(b"ab"),
                    Bytes::from_static(b"cd"),
                    Bytes::from_static(b"ef"),
                ]),
                delivered: 0,
                events,
            }
            .boxed_unsync();
            let response = http::Response::builder().status(200).body(body).unwrap();
            let io: Io = Box::new(async { Ok(()) });
            Ok((response, io))
        })
    }
}
struct State {
    ctx: WasiCtx,
    http: WasiHttpCtx,
    table: ResourceTable,
    hooks: Hooks,
}
impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.ctx,
            table: &mut self.table,
        }
    }
}
impl WasiHttpView for State {
    fn http(&mut self) -> WasiHttpCtxView<'_> {
        WasiHttpCtxView {
            ctx: &mut self.http,
            table: &mut self.table,
            hooks: &mut self.hooks,
        }
    }
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> wasmtime::Result<()> {
    let mut config = Config::new();
    config
        .wasm_component_model_async(true)
        .concurrency_support(true);
    let engine = Engine::new(&config)?;
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/wasm32-wasip3/release/s436_guest_http.wasm".into());
    let component = Component::from_file(&engine, path)?;
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut linker = Linker::<State>::new(&engine);
    wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;
    wasmtime_wasi::p3::add_to_linker(&mut linker)?;
    wasmtime_wasi_http::p3::add_to_linker(&mut linker)?;
    let mut store = Store::new(
        &engine,
        State {
            ctx: WasiCtxBuilder::new().build(),
            http: WasiHttpCtx::new(),
            table: ResourceTable::new(),
            hooks: Hooks {
                events: events.clone(),
            },
        },
    );
    let instance = linker.instantiate_async(&mut store, &component).await?;
    let exercise = instance
        .get_typed_func::<(String, String, bool, u32), (Result<Vec<u8>, String>,)>(
            &mut store, "exercise",
        )?;
    for (authority, path, https, parts, expected) in [
        ("allowed.test", "/ok", true, 2, true),
        ("allowed.test.evil", "/ok", true, 2, false),
        ("sub.allowed.test", "/ok", true, 2, false),
        ("allowed.test", "/ok", false, 2, false),
        ("allowed.test", "/big", true, 2, false),
        ("allowed.test", "/request-big", true, 2, false),
        ("allowed.test", "/request-actual-big", true, 2, false),
        ("allowed.test", "/ok", true, 10, true),
    ] {
        let (result,) = store
            .run_concurrent(async |a| {
                exercise
                    .call_concurrent(a, (authority.into(), path.into(), https, parts))
                    .await
            })
            .await??;
        println!("{authority} {path} https={https} parts={parts}: {result:?}");
        assert_eq!(result.is_ok(), expected);
        if parts == 2 && expected {
            assert_eq!(result.as_ref().unwrap(), b"abcd");
        }
        if parts == 10 && expected {
            assert_eq!(result.as_ref().unwrap(), b"abcdef");
        }
    }
    drop(store);
    println!("hook events: {:?}", events.lock().unwrap());
    assert!(
        events
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.contains("response body dropped"))
    );
    Ok(())
}
