//! O5 probe: a wasi:http@0.3 request (streamed body) moves from mod A's store to mod B's
//! store through a host relay; B adds a header and sends it through the p3 hook under B's
//! grant to a fake upstream; the response (streamed body) moves back into A's store.
//!
//! No network: the upstream is a fake transport inside `WasiHttpHooks::send_request`.
use bytes::Bytes;
use http_body::{Body, Frame};
use http_body_util::BodyExt;
use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, ready},
};
use tokio::sync::{mpsc, oneshot};
use wasmtime::{
    Config, Engine, Store,
    component::{Accessor, Component, Instance, Linker, Resource},
};
use wasmtime_wasi::{ResourceTable, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};
use wasmtime_wasi_http::{
    Error, RequestOptions, WasiBody, WasiHttpCtx, WasiHttpCtxView, WasiHttpHooks, WasiHttpView,
    p3::{Request, Response},
};

type Events = Arc<Mutex<Vec<String>>>;
type Io = Box<dyn Future<Output = Result<(), Error>> + Send>;
type SendResponse = Box<dyn Future<Output = Result<(http::Response<WasiBody>, Io), Error>> + Send>;

fn log(events: &Events, line: String) {
    println!("  [event] {line}");
    events.lock().unwrap().push(line);
}

fn req_byte(i: u64) -> u8 {
    (i % 251) as u8
}

/// Fake upstream body: checks every request byte arrives in order and echoes it XOR 0xA5,
/// lazily, frame by frame (so the response streams while the request is still being written).
struct EchoBody {
    inner: WasiBody,
    seen: u64,
    frames: u32,
    max_frame: usize,
    first_bad: Option<u64>,
    done: bool,
    name: &'static str,
    events: Events,
}
impl Body for EchoBody {
    type Data = Bytes;
    type Error = Error;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Error>>> {
        match ready!(Pin::new(&mut self.inner).poll_frame(cx)) {
            Some(Ok(frame)) => match frame.into_data() {
                Ok(data) => {
                    for (k, b) in data.iter().enumerate() {
                        if self.first_bad.is_none() && *b != req_byte(self.seen + k as u64) {
                            self.first_bad = Some(self.seen + k as u64);
                        }
                    }
                    self.seen += data.len() as u64;
                    self.frames += 1;
                    self.max_frame = self.max_frame.max(data.len());
                    let out: Vec<u8> = data.iter().map(|b| b ^ 0xA5).collect();
                    Poll::Ready(Some(Ok(Frame::data(Bytes::from(out)))))
                }
                Err(other) => Poll::Ready(Some(Ok(other))),
            },
            Some(Err(e)) => {
                log(&self.events, format!("upstream[{}] request body error: {e:?}", self.name));
                Poll::Ready(Some(Err(e)))
            }
            None => {
                if !self.done {
                    self.done = true;
                    let line = format!(
                        "upstream[{}] request body complete: {} bytes in {} frames (max {}/frame), in_order={}",
                        self.name,
                        self.seen,
                        self.frames,
                        self.max_frame,
                        self.first_bad.map_or("true".into(), |i| format!("false@{i}"))
                    );
                    log(&self.events, line);
                }
                Poll::Ready(None)
            }
        }
    }
}

/// The p3 hook of one mod's store: a trivial exact-host allow-list per mod.
struct Hooks {
    name: &'static str,
    grants: Vec<&'static str>,
    events: Events,
}
impl WasiHttpHooks for Hooks {
    fn send_request(
        &mut self,
        request: http::Request<WasiBody>,
        _options: Option<RequestOptions>,
        fut: Io,
    ) -> SendResponse {
        let uri = request.uri().clone();
        let host = uri.host().unwrap_or("").to_string();
        let allowed =
            uri.scheme_str() == Some("https") && self.grants.iter().any(|g| *g == host);
        let header = |n: &str| {
            request
                .headers()
                .get(n)
                .map(|v| v.to_str().unwrap_or("?").to_string())
                .unwrap_or_else(|| "-".into())
        };
        log(
            &self.events,
            format!(
                "hook[store {}] {} {uri} grants={:?} x-from={} x-api-key={} host={} -> {}",
                self.name,
                request.method(),
                self.grants,
                header("x-from"),
                header("x-api-key"),
                header("host"),
                if allowed { "ALLOW" } else { "DENY" }
            ),
        );
        if !allowed {
            return Box::new(async { Err(Error::HttpRequestDenied) });
        }
        let api_key = header("x-api-key");
        let (name, events) = (self.name, self.events.clone());
        // Log the response-processing result that wasi:http forwards back to the transport.
        let ev = events.clone();
        tokio::spawn(async move {
            let r = Box::into_pin(fut).await;
            log(&ev, format!("hook[store {name}] response-processing result: {r:?}"));
        });
        Box::new(async move {
            let body = EchoBody {
                inner: request.into_body(),
                seen: 0,
                frames: 0,
                max_frame: 0,
                first_bad: None,
                done: false,
                name,
                events,
            }
            .boxed_unsync();
            let response = http::Response::builder()
                .status(200)
                .header("x-upstream-saw-api-key", api_key)
                .body(body)
                .unwrap();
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

/// A transmission-result future that arrives later, from the other store.
type BoxFut = Box<dyn Future<Output = Result<(), Error>> + Send>;
fn forwarded(rx: oneshot::Receiver<BoxFut>) -> impl Future<Output = Result<(), Error>> + Send {
    async move {
        match rx.await {
            Ok(f) => Box::into_pin(f).await,
            Err(_) => Ok(()),
        }
    }
}

/// One relayed call: a store-independent http::Request going to B's worker.
struct Job {
    req: http::Request<WasiBody>,
    req_io_tx: oneshot::Sender<BoxFut>,
    resp_io_rx: oneshot::Receiver<BoxFut>,
    reply: oneshot::Sender<Result<http::Response<WasiBody>, String>>,
}

async fn instantiate(
    engine: &Engine,
    component: &Component,
    name: &'static str,
    grants: Vec<&'static str>,
    events: Events,
    jobs: Option<mpsc::UnboundedSender<Job>>,
) -> wasmtime::Result<(Store<State>, Instance)> {
    let mut linker = Linker::<State>::new(engine);
    wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;
    wasmtime_wasi::p3::add_to_linker(&mut linker)?;
    wasmtime_wasi_http::p3::add_to_linker(&mut linker)?;
    let mut relay = linker.instance("probe:objects/relay")?;
    let ev = events.clone();
    relay.func_wrap_concurrent(
        "forward",
        move |acc: &Accessor<State>, (req,): (Resource<Request>,)| {
            let jobs = jobs.clone();
            let events = ev.clone();
            Box::pin(async move {
                let Some(jobs) = jobs else {
                    return Ok((Err::<Resource<Response>, String>(format!("store {name} has no relay")),));
                };
                let rep_a = req.rep();
                let (req_io_tx, req_io_rx) = oneshot::channel::<BoxFut>();
                let (resp_io_tx, resp_io_rx) = oneshot::channel::<BoxFut>();
                // Take the request out of A's table and turn its store-bound guest body into a
                // store-independent http body (wasmtime-wasi-http pipes A's stream into an mpsc).
                let converted = acc.with(|mut access| -> wasmtime::Result<_> {
                    let r: Request = access.data_mut().table.delete(req)?;
                    Ok(match r.into_http(&mut access, forwarded(req_io_rx)) {
                        Ok((mut h, _options)) => {
                            // into_http inserted Host from A's hook; B's send derives its own.
                            h.headers_mut().remove(http::header::HOST);
                            Ok(h)
                        }
                        Err(e) => Err(format!("into_http: {e:?}")),
                    })
                })?;
                let http_req = match converted {
                    Ok(h) => h,
                    Err(e) => return Ok((Err(e),)),
                };
                log(
                    &events,
                    format!(
                        "relay: deleted request rep {rep_a} from store {name} table; into_http -> {} {}",
                        http_req.method(),
                        http_req.uri()
                    ),
                );
                let (reply_tx, reply_rx) = oneshot::channel();
                if jobs
                    .send(Job {
                        req: http_req,
                        req_io_tx,
                        resp_io_rx,
                        reply: reply_tx,
                    })
                    .is_err()
                {
                    return Ok((Err("gateway worker gone".into()),));
                }
                let http_resp = match reply_rx.await {
                    Ok(Ok(r)) => r,
                    Ok(Err(e)) => return Ok((Err(e),)),
                    Err(_) => return Ok((Err("gateway dropped the reply".into()),)),
                };
                let res = acc.with(|mut access| -> wasmtime::Result<_> {
                    let (r, io) = Response::from_http(&mut access.data_mut().hooks, http_resp);
                    let _ = resp_io_tx.send(Box::new(io));
                    access.data_mut().table.push(r).map_err(Into::into)
                })?;
                log(
                    &events,
                    format!("relay: inserted response into store {name} table as rep {}", res.rep()),
                );
                Ok((Ok(res),))
            })
        },
    )?;
    let mut store = Store::new(
        engine,
        State {
            ctx: WasiCtxBuilder::new().build(),
            http: WasiHttpCtx::new(),
            table: ResourceTable::new(),
            hooks: Hooks {
                name,
                grants,
                events,
            },
        },
    );
    let instance = linker.instantiate_async(&mut store, component).await?;
    Ok((store, instance))
}

/// Mod B's store, on its own thread, kept driven by one long `run_concurrent`.
fn spawn_gateway(
    engine: Engine,
    component: Component,
    events: Events,
    mut jobs_rx: mpsc::UnboundedReceiver<Job>,
) -> std::thread::JoinHandle<wasmtime::Result<()>> {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        rt.block_on(async move {
            let (mut store, instance) = instantiate(
                &engine,
                &component,
                "B",
                vec!["upstream.test"],
                events.clone(),
                None,
            )
            .await?;
            let gateway = instance
                .get_typed_func::<(Resource<Request>,), (Result<Resource<Response>, String>,)>(
                    &mut store, "gateway",
                )?;
            store
                .run_concurrent(async |acc| {
                    while let Some(job) = jobs_rx.recv().await {
                        let Job {
                            req,
                            req_io_tx,
                            resp_io_rx,
                            reply,
                        } = job;
                        let req_b = acc.with(|mut access| -> wasmtime::Result<_> {
                            let (r, io) = Request::from_http(&mut access.data_mut().hooks, req);
                            let _ = req_io_tx.send(Box::new(io));
                            access.data_mut().table.push(r).map_err(Into::into)
                        })?;
                        log(
                            &events,
                            format!("relay: inserted request into store B table as rep {}", req_b.rep()),
                        );
                        let (out,) = gateway.call_concurrent(acc, (req_b,)).await?;
                        let answer = match out {
                            Err(e) => Err(e),
                            Ok(res_b) => {
                                let rep_b = res_b.rep();
                                let r = acc.with(|mut access| -> wasmtime::Result<_> {
                                    let r: Response = access.data_mut().table.delete(res_b)?;
                                    r.into_http(&mut access, forwarded(resp_io_rx))
                                })?;
                                log(
                                    &events,
                                    format!(
                                        "relay: deleted response rep {rep_b} from store B table; status {}",
                                        r.status()
                                    ),
                                );
                                Ok(r)
                            }
                        };
                        let _ = reply.send(answer);
                    }
                    wasmtime::Result::<()>::Ok(())
                })
                .await??;
            Ok(())
        })
    })
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> wasmtime::Result<()> {
    let mut config = Config::new();
    config
        .wasm_component_model_async(true)
        .concurrency_support(true);
    let engine = Engine::new(&config)?;
    let path = std::env::args().nth(1).unwrap_or_else(|| {
        "probes/objects/http/target/wasm32-wasip3/release/objects_http_guest.wasm".into()
    });
    let size: u32 = std::env::var("O5_SIZE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(200 * 1024);
    let component = Component::from_file(&engine, path)?;
    let events: Events = Arc::default();
    let (jobs_tx, jobs_rx) = mpsc::unbounded_channel();
    let gateway = spawn_gateway(engine.clone(), component.clone(), events.clone(), jobs_rx);
    let (mut store_a, instance_a) = instantiate(
        &engine,
        &component,
        "A",
        vec!["a-only.test"],
        events.clone(),
        Some(jobs_tx),
    )
    .await?;
    let run_a = instance_a.get_typed_func::<(String, u32, String), (Result<String, String>,)>(
        &mut store_a,
        "run-a",
    )?;
    let mut failures = 0;
    for (label, authority, mode, expect_ok) in [
        ("1 relay A->B->upstream.test (B granted, A not)", "upstream.test", "relay", true),
        ("2 direct A->upstream.test (A not granted)", "upstream.test", "direct", false),
        ("3 relay A->B->a-only.test (A granted, B not)", "a-only.test", "relay", false),
        ("4 direct A->a-only.test (A granted; control)", "a-only.test", "direct", true),
        ("5 relay-copy A->B(copies body through B's memory)->upstream.test", "upstream.test", "relay-copy", true),
    ] {
        println!("== scenario {label}, body {size} bytes");
        let started = std::time::Instant::now();
        let (result,) = store_a
            .run_concurrent(async |a| {
                run_a
                    .call_concurrent(a, (authority.to_string(), size, mode.to_string()))
                    .await
            })
            .await??;
        println!("  result ({:?}): {result:?}", started.elapsed());
        let pass = result.is_ok() == expect_ok
            && result
                .as_ref()
                .map_or(true, |s| s.contains(&format!("read {size} bytes")) && s.contains("in_order=true"));
        if result.as_ref().is_err_and(|e| e.contains("needs the guest feature")) {
            println!("  SKIP (guest built without feature `copy`)");
            continue;
        }
        println!("  {}", if pass { "PASS" } else { "FAIL" });
        if !pass {
            failures += 1;
        }
    }
    drop(store_a);
    // let spawned hook loggers settle
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    gateway.join().expect("gateway thread")?;
    println!("failures: {failures}");
    if failures > 0 {
        std::process::exit(1);
    }
    Ok(())
}
