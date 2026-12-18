//! Host-owned 0.2.0 account requests and their live cancellation (TECHNICAL 19.1, 19.4).

use super::accounts::Account;
use super::v2::{Progress, RefusalCode};
use crate::runtime::Ctx;
use crate::runtime::call::Invocation;
use crate::{
    AccountError, AccountSource, Confirm, Consent, ConsentAnswer, ConsentRequest, Host,
    JudgeAccount, LocalName, Mode, judge_origin,
};
use http::{Method, Request, Response};
use http_body::Frame;
use http_body_util::BodyExt;
use std::collections::HashMap;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use tokio::sync::{oneshot, watch};
use wasmtime::StoreContextMut;
use wasmtime::component::{FutureProducer, Resource, Val};
use wasmtime_wasi_http::{WasiBody, p3};

#[derive(
    Clone,
    Debug,
    wasmtime::component::ComponentType,
    wasmtime::component::Lift,
    wasmtime::component::Lower,
)]
#[component(variant)]
pub(crate) enum Error {
    #[component(name = "destination")]
    Destination,
    #[component(name = "forbidden-header")]
    ForbiddenHeader(String),
    #[component(name = "too-large")]
    TooLarge,
    #[component(name = "no-app")]
    NoApp,
    #[component(name = "no-account")]
    NoAccount,
    #[component(name = "consent-refused")]
    ConsentRefused(String),
    #[component(name = "gone")]
    Gone,
    #[component(name = "failed")]
    Failed(String),
    #[component(name = "http")]
    Http(p3::bindings::http::types::ErrorCode),
    #[component(name = "refused")]
    Refused(RefusalCode),
}
impl Error {
    pub(crate) fn value(&self) -> serde_json::Value {
        use serde_json::json;
        match self {
            Self::Destination => json!({"err":"destination"}),
            Self::ForbiddenHeader(name) => json!({"err":{"forbidden-header":name}}),
            Self::TooLarge => json!({"err":"too-large"}),
            Self::NoApp => json!({"err":"no-app"}),
            Self::NoAccount => json!({"err":"no-account"}),
            Self::ConsentRefused(what) => json!({"err":{"consent-refused":what}}),
            Self::Gone => json!({"err":"gone"}),
            Self::Failed(message) => json!({"err":{"failed":message}}),
            Self::Http(_) => json!({"err":{"failed":"HTTP request failed"}}),
            Self::Refused(_) => json!({"err":{"refused":"not-granted"}}),
        }
    }
}

pub(crate) fn check_endpoint(
    account: &str,
    request: &Request<WasiBody>,
    judge_origin: Option<&str>,
) -> Result<Account, Error> {
    let url = url::Url::parse(&request.uri().to_string()).map_err(|_| Error::Destination)?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(Error::Destination);
    }
    match account {
        "openai" => {
            if url.host_str() != Some("api.openai.com")
                || url.path() != request.uri().path()
                || request
                    .uri()
                    .authority()
                    .is_some_and(|a| a.port_u16().is_some())
                || !((request.method() == Method::POST && url.path() == "/v1/responses")
                    || (request.method() == Method::GET && url.path() == "/v1/models"))
            {
                return Err(Error::Destination);
            }
            Ok(Account::OpenAi)
        }
        "judge" => {
            let origin = judge_origin.ok_or(Error::NoAccount)?;
            if request.method() != Method::POST || url.origin().ascii_serialization() != origin {
                return Err(Error::Destination);
            }
            Ok(Account::Judge {
                provider: String::new(),
            })
        }
        _ => Err(Error::Destination),
    }
}

pub(crate) struct Started {
    pub(crate) progress: tokio::sync::mpsc::Receiver<Progress>,
    pub(crate) response: oneshot::Receiver<Result<Response<WasiBody>, Error>>,
    pub(crate) live: Arc<Live>,
    pub(crate) id: u64,
}

#[cfg(all(unix, watane_dev_profile, debug_assertions))]
struct Preview {
    token: String,
    responses: std::net::SocketAddrV4,
    judge: Option<(std::net::SocketAddrV4, JudgeAccount)>,
    connector: tokio_rustls::TlsConnector,
}

pub(crate) fn start(
    mut ctx: StoreContextMut<'_, Ctx>,
    inv: Invocation,
    values: &[Val],
) -> wasmtime::Result<Result<Started, Error>> {
    let Some(Val::String(account_name)) = values.first() else {
        return Err(wasmtime::Error::msg("accounts.send needs an account name"));
    };
    let Some(Val::Resource(resource)) = values.get(1) else {
        return Err(wasmtime::Error::msg("accounts.send needs a request"));
    };
    let resource = resource.try_into_resource::<p3::Request>(&mut ctx)?;
    let request = wasmtime_wasi_http::WasiHttpView::http(ctx.data_mut())
        .table
        .delete(resource)?;
    // The p3 hook rejects plain HTTP before endpoint policy can return its WIT error.
    let plain_http = request
        .scheme
        .as_ref()
        .is_some_and(|s| s == &http::uri::Scheme::HTTP);
    let (request, _request_io) = match request.into_http(&mut ctx, async { Ok(()) }) {
        Ok(request) => request,
        Err(_) if plain_http => return Ok(Err(Error::Destination)),
        Err(error) => return Err(error.into()),
    };
    let host = inv.chain.host()?;
    let grants = host.named_http_grants(&inv.local);
    if let Some(name) = request.headers().keys().find(|name| {
        *name != http::header::HOST
            && (super::http::forbidden(name) || super::http::credential_header(name))
    }) {
        return Ok(Err(Error::ForbiddenHeader(name.as_str().to_owned())));
    }
    if let Err(error) = super::http::checked_request(&request, &grants) {
        return Ok(Err(match error {
            wasmtime_wasi_http::Error::HttpRequestBodySize(_) => Error::TooLarge,
            _ => Error::Destination,
        }));
    }
    #[cfg(all(unix, watane_dev_profile, debug_assertions))]
    let preview = host.home.scripted_openai.get().map(|fake| Preview {
        token: fake.token.clone(),
        responses: fake.address,
        judge: fake.judge.as_ref().map(|(address, account)| {
            (
                *address,
                JudgeAccount {
                    key: account.key.clone(),
                    origin: account.origin.clone(),
                },
            )
        }),
        connector: fake.connector.clone(),
    });
    let (app, source) = match &host.home.mode {
        Mode::Home { app: Some(app) } => (Some(Arc::clone(app)), app.accounts()),
        Mode::Home { app: None } => return Ok(Err(Error::NoApp)),
        Mode::Preview => {
            #[cfg(all(unix, watane_dev_profile, debug_assertions))]
            if preview.is_some() {
                (None, None)
            } else {
                return Ok(Err(Error::NoAccount));
            }
            #[cfg(not(all(unix, watane_dev_profile, debug_assertions)))]
            {
                return Ok(Err(Error::NoAccount));
            }
        }
    };
    if matches!(host.home.mode, Mode::Home { .. }) && source.is_none() {
        return Ok(Err(Error::NoApp));
    }
    let via = inv.me();
    let origin_local = host
        .local_of(&inv.origin)
        .ok_or_else(|| wasmtime::Error::msg("missing account request origin"))?;
    let authority = Authority {
        origin: inv.origin.clone(),
        origin_local: origin_local.clone(),
        origin_gen: inv.origin_gen,
        via: via.identity.clone(),
        via_local: via.local.clone(),
        via_gen: inv.chain.snapshot.install_of(&via.local),
        uri: request.uri().clone(),
    };
    // Register before reading the judge key: AccountSource may report a concurrent
    // removal while judge() is in progress.
    let pending_account = if account_name == "judge" {
        Account::Judge {
            provider: via.identity.clone(),
        }
    } else {
        Account::OpenAi
    };
    let (id, stop) = host
        .v2_accounts
        .register(pending_account, authority.clone());
    let judge = if account_name == "judge" {
        #[cfg(all(unix, watane_dev_profile, debug_assertions))]
        if let Some(preview) = &preview {
            preview
                .judge
                .as_ref()
                .map(|(_, account)| JudgeAccount {
                    key: account.key.clone(),
                    origin: account.origin.clone(),
                })
                .ok_or(Error::NoAccount)
                .map(Some)
        } else {
            source
                .as_ref()
                .expect("home account source")
                .judge(&via.identity)
                .map(Some)
                .map_err(|error| match error {
                    AccountError::NoAccount => Error::NoAccount,
                    AccountError::Unavailable(message) => Error::Failed(message),
                })
        }
        #[cfg(not(all(unix, watane_dev_profile, debug_assertions)))]
        source
            .as_ref()
            .expect("home account source")
            .judge(&via.identity)
            .map(Some)
            .map_err(|error| match error {
                AccountError::NoAccount => Error::NoAccount,
                AccountError::Unavailable(message) => Error::Failed(message),
            })
    } else {
        Ok(None)
    };
    let judge = match judge {
        Ok(judge) => judge,
        Err(error) => {
            host.v2_accounts.cancel(id);
            return Ok(Err(error));
        }
    };
    if *stop.borrow() {
        host.v2_accounts.cancel(id);
        return Ok(Err(Error::Gone));
    }
    let origin = judge
        .as_ref()
        .and_then(|judge| judge_origin(&judge.origin).ok());
    let mut account = match check_endpoint(account_name, &request, origin.as_deref()) {
        Ok(account) => account,
        Err(error) => {
            host.v2_accounts.cancel(id);
            return Ok(Err(error));
        }
    };
    if let Account::Judge { provider } = &mut account {
        *provider = via.identity.clone();
    }
    let (progress_tx, progress_rx) = tokio::sync::mpsc::channel(1);
    let (response_tx, response_rx) = oneshot::channel();
    let live = Arc::clone(&host.v2_accounts);
    let origin_identity = inv.origin.clone();
    let origin_gen = inv.origin_gen;
    tokio::spawn(async move {
        let response = run(
            host,
            app,
            source,
            request,
            account,
            judge,
            #[cfg(all(unix, watane_dev_profile, debug_assertions))]
            preview,
            origin_identity,
            origin_gen,
            origin_local,
            via.local,
            via.identity,
            authority,
            id,
            stop,
            progress_tx,
        )
        .await;
        let _ = response_tx.send(response);
    });
    Ok(Ok(Started {
        progress: progress_rx,
        response: response_rx,
        live,
        id,
    }))
}

#[derive(Clone, Debug)]
struct Authority {
    origin: String,
    origin_local: LocalName,
    origin_gen: Option<u64>,
    via: String,
    via_local: LocalName,
    via_gen: Option<u64>,
    uri: http::Uri,
}
impl Authority {
    fn held(&self, catalog: &crate::catalog::Catalog) -> bool {
        super::live_mod(
            catalog,
            Some(&self.origin_local),
            &self.origin,
            self.origin_gen,
        ) && super::live_mod(catalog, Some(&self.via_local), &self.via, self.via_gen)
            && catalog.mods.iter().any(|m| {
                m.local == self.via_local
                    && m.identity == self.via
                    && super::http::checked_destination(
                        &self.uri,
                        &m.grants
                            .iter()
                            .filter(|g| g.granted)
                            .filter_map(|g| match &g.grant {
                                watane_pkg::Grant::Http { host } => Some(host.as_str().to_owned()),
                                _ => None,
                            })
                            .collect::<Vec<_>>(),
                    )
                    .is_ok()
            })
    }
}

#[derive(Debug)]
struct Entry {
    account: Account,
    authority: Authority,
    stop: watch::Sender<bool>,
}

#[derive(Debug, Default)]
pub(crate) struct Live {
    next: AtomicU64,
    entries: Mutex<HashMap<u64, Entry>>,
}
impl Live {
    fn register(&self, account: Account, authority: Authority) -> (u64, watch::Receiver<bool>) {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (stop, rx) = watch::channel(false);
        self.entries
            .lock()
            .expect("account requests lock poisoned")
            .insert(
                id,
                Entry {
                    account,
                    authority,
                    stop,
                },
            );
        (id, rx)
    }
    pub(crate) fn remove(&self, id: u64) {
        self.entries
            .lock()
            .expect("account requests lock poisoned")
            .remove(&id);
    }
    pub(crate) fn cancel(&self, id: u64) {
        if let Some(entry) = self
            .entries
            .lock()
            .expect("account requests lock poisoned")
            .remove(&id)
        {
            entry.stop.send_replace(true);
        }
    }
    pub(crate) fn stop_account(&self, account: &Account) {
        for entry in self
            .entries
            .lock()
            .expect("account requests lock poisoned")
            .values()
        {
            if &entry.account == account {
                entry.stop.send_replace(true);
            }
        }
    }
    pub(crate) fn stop_consent(&self, origin: &str, via: &str) {
        for entry in self
            .entries
            .lock()
            .expect("account requests lock poisoned")
            .values()
        {
            if entry.account == Account::OpenAi
                && entry.authority.origin == origin
                && entry.authority.via == via
            {
                entry.stop.send_replace(true);
            }
        }
    }
    pub(crate) fn end_lost(&self, catalog: &crate::catalog::Catalog) {
        for entry in self
            .entries
            .lock()
            .expect("account requests lock poisoned")
            .values()
        {
            if !entry.authority.held(catalog) {
                entry.stop.send_replace(true);
            }
        }
    }
}

pub(crate) struct ResponseFuture {
    pub(crate) rx: oneshot::Receiver<Result<Response<WasiBody>, Error>>,
    pub(crate) live: Arc<Live>,
    pub(crate) id: u64,
    pub(crate) delivered: bool,
}

/// Keeps an account request live until its body is dropped, so sign-out can stop a body read.
pub(crate) struct LiveBody {
    inner: Pin<Box<WasiBody>>,
    live: Arc<Live>,
    id: u64,
    stop: watch::Receiver<bool>,
}
impl LiveBody {
    pub(crate) fn new(
        inner: WasiBody,
        live: Arc<Live>,
        id: u64,
        stop: watch::Receiver<bool>,
    ) -> Self {
        Self {
            inner: Box::pin(inner),
            live,
            id,
            stop,
        }
    }
}
impl Drop for LiveBody {
    fn drop(&mut self) {
        self.live.remove(self.id);
    }
}
impl http_body::Body for LiveBody {
    type Data = bytes::Bytes;
    type Error = wasmtime_wasi_http::Error;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        if *self.stop.borrow() {
            return Poll::Ready(Some(Err(wasmtime_wasi_http::Error::ConnectionTerminated)));
        }
        let changed_ready = {
            let changed = self.stop.changed();
            tokio::pin!(changed);
            changed.poll(cx).is_ready()
        };
        if changed_ready && *self.stop.borrow() {
            return Poll::Ready(Some(Err(wasmtime_wasi_http::Error::ConnectionTerminated)));
        }
        self.inner.as_mut().poll_frame(cx)
    }
    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }
    fn size_hint(&self) -> http_body::SizeHint {
        self.inner.size_hint()
    }
}
impl Drop for ResponseFuture {
    fn drop(&mut self) {
        if !self.delivered {
            self.live.cancel(self.id);
        }
    }
}

fn strip_account_response_credentials(response: Response<WasiBody>) -> Response<WasiBody> {
    fn strip(headers: &mut http::HeaderMap) {
        let names = headers
            .keys()
            .filter(|name| super::http::credential_header(name))
            .cloned()
            .collect::<Vec<_>>();
        for name in names {
            headers.remove(name);
        }
    }

    let (mut parts, body) = response.into_parts();
    strip(&mut parts.headers);
    let body = body
        .map_frame(|mut frame| {
            if let Some(trailers) = frame.trailers_mut() {
                strip(trailers);
            }
            frame
        })
        .boxed_unsync();
    Response::from_parts(parts, body)
}

impl FutureProducer<Ctx> for ResponseFuture {
    type Item = Result<Resource<p3::Response>, Error>;
    fn poll_produce(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        mut store: StoreContextMut<'_, Ctx>,
        finish: bool,
    ) -> Poll<wasmtime::Result<Option<Self::Item>>> {
        if finish {
            return Poll::Ready(Ok(None));
        }
        match Pin::new(&mut self.rx).poll(cx) {
            Poll::Ready(Ok(Ok(response))) => {
                self.delivered = true;
                let view = wasmtime_wasi_http::WasiHttpView::http(store.data_mut());
                let response = strip_account_response_credentials(response);
                let (response, io) = p3::Response::from_http(view.hooks, response);
                tokio::spawn(async move {
                    let _ = io.await;
                });
                let response = view.table.push(response)?;
                Poll::Ready(Ok(Some(Ok(response))))
            }
            Poll::Ready(Ok(Err(error))) => Poll::Ready(Ok(Some(Err(error)))),
            Poll::Ready(Err(_)) => Poll::Ready(Ok(Some(Err(Error::Gone)))),
            Poll::Pending => Poll::Pending,
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "the account request carries its authority, transport, and cancellation context"
)]
async fn run(
    host: Arc<Host>,
    app: Option<Arc<dyn Confirm>>,
    source: Option<Arc<dyn AccountSource>>,
    mut request: Request<WasiBody>,
    account: Account,
    judge: Option<JudgeAccount>,
    #[cfg(all(unix, watane_dev_profile, debug_assertions))] preview: Option<Preview>,
    origin: String,
    origin_gen: Option<u64>,
    origin_local: LocalName,
    via_local: LocalName,
    via_identity: String,
    authority: Authority,
    id: u64,
    mut stop: watch::Receiver<bool>,
    progress: tokio::sync::mpsc::Sender<Progress>,
) -> Result<Response<WasiBody>, Error> {
    // Trailers arrive with the body, after the synchronous header check in `start`.
    // Read the bounded body before fetching or adding the account credential, so a
    // guest cannot send its own credential field beside the host's on the wire.
    request = screen_request_trailers(request, &mut stop).await?;
    if account == Account::OpenAi
        && let Some(app) = app.as_ref()
    {
        let consent = Consent::Account {
            via: via_identity.clone(),
            account: "openai".into(),
        };
        if !host.consent_held(&origin, &consent) {
            let what = consent.to_string();
            let _ = progress.send(Progress::ConsentPending(what.clone())).await;
            let question = ConsentRequest {
                origin: origin_local,
                via: via_local,
                consent: consent.clone(),
                profile: None,
                functions: vec![],
            };
            let answer = tokio::select! {
                result = tokio::time::timeout(std::time::Duration::from_secs(600), app.consent(question)) => result.ok(),
                _ = stop.changed() => return Err(Error::Gone),
            };
            if answer != Some(ConsentAnswer::Granted) {
                return Err(Error::ConsentRefused(what));
            }
            if *stop.borrow() {
                return Err(Error::Gone);
            }
            host.store_consent(&origin, origin_gen, consent, None)
                .map_err(|()| Error::Gone)?;
        }
    }
    drop(progress);
    let token = match &account {
        Account::OpenAi => {
            #[cfg(all(unix, watane_dev_profile, debug_assertions))]
            if let Some(preview) = &preview {
                preview.token.clone()
            } else {
                tokio::select! {
                    token = source.as_ref().expect("home account source").openai_token() => token.map_err(|error| match error {
                        AccountError::NoAccount => Error::NoAccount,
                        AccountError::Unavailable(message) => Error::Failed(message),
                    })?,
                    _ = stop.changed() => return Err(Error::Gone),
                }
            }
            #[cfg(not(all(unix, watane_dev_profile, debug_assertions)))]
            tokio::select! {
                token = source.as_ref().expect("home account source").openai_token() => token.map_err(|error| match error {
                    AccountError::NoAccount => Error::NoAccount,
                    AccountError::Unavailable(message) => Error::Failed(message),
                })?,
                _ = stop.changed() => return Err(Error::Gone),
            }
        }
        Account::Judge { .. } => judge.ok_or(Error::Gone)?.key,
    };
    let mut bearer = http::HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|_| Error::Failed("account credential is not a header value".into()))?;
    bearer.set_sensitive(true);
    request
        .headers_mut()
        .insert(http::header::AUTHORIZATION, bearer);
    #[cfg(all(unix, watane_dev_profile, debug_assertions))]
    let preview_route = preview.map(|preview| {
        let address = match account {
            Account::OpenAi => preview.responses,
            Account::Judge { .. } => preview.judge.expect("checked preview judge").0,
        };
        (address, preview.connector)
    });
    #[cfg(all(watane_dev_profile, debug_assertions))]
    let net = host
        .test_net
        .lock()
        .expect("test network lock poisoned")
        .clone();
    let transport_stop = stop.clone();
    let send = async {
        #[cfg(all(unix, watane_dev_profile, debug_assertions))]
        if let Some((address, connector)) = preview_route {
            return super::http::send_account_preview(request, address, connector, transport_stop)
                .await;
        }
        #[cfg(all(watane_dev_profile, debug_assertions))]
        if let Some(net) = net {
            return super::http::send_account_test(request, net, transport_stop).await;
        }
        super::http::send_account(request, transport_stop).await
    };
    // Close the catalog-check-to-connect window as far as the async boundary permits.
    if *stop.borrow() || !authority.held(&host.catalog.lock().expect("catalog lock poisoned")) {
        return Err(Error::Gone);
    }
    let response = tokio::select! {
        biased;
        _ = stop.changed() => return Err(Error::Gone),
        result = send => result.map_err(|error| Error::Failed(error.to_string()))?,
    };
    if *stop.borrow() {
        return Err(Error::Gone);
    }
    Ok(response
        .map(|body| LiveBody::new(body, Arc::clone(&host.v2_accounts), id, stop).boxed_unsync()))
}

/// Buffer the bounded request body until its trailers can be checked (TECHNICAL 19.4).
/// A later send replays the same frames, so no account bytes leave before this check.
async fn screen_request_trailers(
    request: Request<WasiBody>,
    stop: &mut watch::Receiver<bool>,
) -> Result<Request<WasiBody>, Error> {
    let (parts, mut body) = request.into_parts();
    let mut data = Vec::new();
    let mut trailer_map = None;
    loop {
        let frame = tokio::select! {
            biased;
            _ = stop.changed() => return Err(Error::Gone),
            frame = body.frame() => frame,
        };
        let Some(frame) = frame else { break };
        let frame = frame.map_err(|_| Error::Failed("request body failed".into()))?;
        match frame.into_data() {
            Ok(chunk) => {
                if chunk.len() > super::http::MAX_BODY - data.len() {
                    return Err(Error::TooLarge);
                }
                data.extend_from_slice(&chunk);
            }
            Err(frame) => {
                let trailers = frame
                    .into_trailers()
                    .map_err(|_| Error::Failed("request body frame failed".into()))?;
                if let Some(name) = trailers.keys().find(|name| {
                    super::http::forbidden(name) || super::http::credential_header(name)
                }) {
                    return Err(Error::ForbiddenHeader(name.as_str().to_owned()));
                }
                trailer_map = Some(trailers);
            }
        }
    }
    let mut frames: Vec<Result<Frame<bytes::Bytes>, wasmtime_wasi_http::Error>> = Vec::new();
    if !data.is_empty() {
        frames.push(Ok(Frame::data(bytes::Bytes::from(data))));
    }
    if let Some(trailers) = trailer_map {
        frames.push(Ok(Frame::trailers(trailers)));
    }
    let body = http_body_util::StreamBody::new(futures_util::stream::iter(frames)).boxed_unsync();
    Ok(Request::from_parts(parts, body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::{Empty, StreamBody};

    // S584 (TECHNICAL 19.4): buffering keeps the 2 MiB account request body bound.
    #[tokio::test]
    async fn s584_buffered_account_body_keeps_the_two_mib_bound() {
        fn request(first: usize) -> Request<WasiBody> {
            Request::new(
                StreamBody::new(futures_util::stream::iter([
                    Ok::<_, wasmtime_wasi_http::Error>(Frame::data(bytes::Bytes::from(vec![
                        0;
                        first
                    ]))),
                    Ok(Frame::data(bytes::Bytes::from_static(b"x"))),
                ]))
                .boxed_unsync(),
            )
        }
        let (_stop_tx, mut stop) = watch::channel(false);
        let max = super::super::http::MAX_BODY;
        assert_eq!(max, 2 * 1024 * 1024);
        let at_bound = screen_request_trailers(request(max - 1), &mut stop).await;
        let body = at_bound.expect("exactly 2 MiB is accepted").into_body();
        assert_eq!(body.collect().await.ok().unwrap().to_bytes().len(), max);
        assert!(matches!(
            screen_request_trailers(request(max), &mut stop).await,
            Err(Error::TooLarge)
        ));
    }

    #[tokio::test]
    async fn s491_account_response_drops_credential_headers_and_trailers() {
        let mut response = Response::builder()
            .header("authorization", "Bearer echoed-secret")
            .header("cookie", "session=echoed-secret")
            .header("proxy-authorization", "Basic echoed-secret")
            .header("proxy-connection", "keep-alive")
            .header("x-safe", "visible")
            .body(
                StreamBody::new(futures_util::stream::iter([
                    Ok::<_, wasmtime_wasi_http::Error>(http_body::Frame::data(
                        bytes::Bytes::from_static(b"ok"),
                    )),
                    Ok(http_body::Frame::trailers({
                        let mut trailers = http::HeaderMap::new();
                        trailers.insert("authorization", "Bearer echoed-secret".parse().unwrap());
                        trailers.insert("cookie", "session=echoed-secret".parse().unwrap());
                        trailers.insert("proxy-test", "echoed-secret".parse().unwrap());
                        trailers.insert("proxy-connection", "keep-alive".parse().unwrap());
                        trailers.insert("x-safe", "visible".parse().unwrap());
                        trailers
                    })),
                ]))
                .boxed_unsync(),
            )
            .unwrap();
        response = strip_account_response_credentials(response);
        assert_eq!(response.headers().len(), 1);
        assert_eq!(response.headers()["x-safe"], "visible");
        let mut body = response.into_body();
        assert_eq!(
            body.frame().await.unwrap().unwrap().into_data().unwrap(),
            "ok"
        );
        let trailers = body
            .frame()
            .await
            .unwrap()
            .unwrap()
            .into_trailers()
            .unwrap();
        assert_eq!(trailers.len(), 1);
        assert_eq!(trailers["x-safe"], "visible");
    }

    #[test]
    fn ac3_catalog_write_stops_an_origin_clients_live_account_request() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, crate::Limits::default()).unwrap();
        let fixture = |name: &str| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/mods")
                .join(name)
        };
        host.install_folders(&[fixture("s448-provider"), fixture("accounts-v2")], 0)
            .unwrap();
        let origin_local = LocalName::parse("s448-provider").unwrap();
        let via_local = LocalName::parse("accounts-v2").unwrap();
        let origin = host.get(&origin_local).unwrap().identity;
        let via = host.get(&via_local).unwrap().identity;
        let (origin_gen, via_gen) = {
            let catalog = host.catalog.lock().unwrap();
            (
                catalog.install_of(&origin_local),
                catalog.install_of(&via_local),
            )
        };
        let authority = Authority {
            origin,
            origin_local: origin_local.clone(),
            origin_gen,
            via,
            via_local,
            via_gen,
            uri: "https://api.openai.com/v1/responses".parse().unwrap(),
        };
        assert!(authority.held(&host.catalog.lock().unwrap()));
        let (_id, stopped) = host.v2_accounts.register(Account::OpenAi, authority);
        assert!(!*stopped.borrow());
        host.disable(&origin_local).unwrap();
        assert!(
            *stopped.borrow(),
            "catalog_written did not cancel the origin's request"
        );
    }

    fn req(uri: &str, method: Method) -> Request<WasiBody> {
        Request::builder()
            .method(method)
            .uri(uri)
            .body(
                Empty::<bytes::Bytes>::new()
                    .map_err(wasmtime_wasi_http::Error::from)
                    .boxed_unsync(),
            )
            .unwrap()
    }

    fn test_authority(via: &str) -> Authority {
        Authority {
            origin: "client".into(),
            origin_local: LocalName::parse("client").unwrap(),
            origin_gen: Some(1),
            via: via.into(),
            via_local: LocalName::parse(via).unwrap(),
            via_gen: Some(1),
            uri: "https://api.openai.com/v1/responses".parse().unwrap(),
        }
    }

    #[test]
    fn ac2_openai_and_judge_exact_destinations() {
        assert!(matches!(
            check_endpoint(
                "openai",
                &req("https://api.openai.com/v1/responses", Method::POST),
                None
            ),
            Ok(Account::OpenAi)
        ));
        assert!(matches!(
            check_endpoint(
                "openai",
                &req("https://api.openai.com/v1/models", Method::GET),
                None
            ),
            Ok(Account::OpenAi)
        ));
        for uri in [
            "https://api.openai.com/v1/responses?x=1",
            "https://api.openai.com.evil/v1/responses",
            "http://api.openai.com/v1/responses",
            "https://api.openai.com:444/v1/responses",
        ] {
            assert!(
                matches!(
                    check_endpoint("openai", &req(uri, Method::POST), None),
                    Err(Error::Destination)
                ),
                "{uri}"
            );
        }
        assert!(matches!(
            check_endpoint(
                "openai",
                &req("https://api.openai.com/v1/files/%2e%2e/models", Method::GET),
                None
            ),
            Err(Error::Destination)
        ));
        assert!(matches!(
            check_endpoint(
                "judge",
                &req("https://judge.example/score", Method::POST),
                Some("https://judge.example")
            ),
            Ok(Account::Judge { .. })
        ));
        assert!(matches!(
            check_endpoint(
                "judge",
                &req("https://other.example/score", Method::POST),
                Some("https://judge.example")
            ),
            Err(Error::Destination)
        ));
    }

    #[test]
    fn ac3_changing_one_account_stops_only_its_requests() {
        let live = Live::default();
        let (_, openai) = live.register(Account::OpenAi, test_authority("via"));
        let (_, judge) = live.register(
            Account::Judge {
                provider: "provider".into(),
            },
            test_authority("provider"),
        );
        live.stop_account(&Account::OpenAi);
        assert!(*openai.borrow());
        assert!(!*judge.borrow());
    }

    #[test]
    fn ac3_dropped_future_cancels_the_registered_request() {
        let live = Live::default();
        let (id, stopped) = live.register(Account::OpenAi, test_authority("via"));
        live.cancel(id);
        assert!(*stopped.borrow());
        assert!(!live.entries.lock().unwrap().contains_key(&id));
    }

    #[tokio::test]
    async fn ac3_account_change_terminates_a_delivered_response_body() {
        for account in [
            Account::OpenAi,
            Account::Judge {
                provider: "judge".into(),
            },
        ] {
            let live = Arc::new(Live::default());
            let (id, stop) = live.register(account.clone(), test_authority("via"));
            let chunks = futures_util::stream::iter([
                Ok::<_, wasmtime_wasi_http::Error>(http_body::Frame::data(
                    bytes::Bytes::from_static(b"first"),
                )),
                Ok(http_body::Frame::data(bytes::Bytes::from_static(b"second"))),
            ]);
            let source = StreamBody::new(chunks).boxed_unsync();
            let mut body = LiveBody::new(source, Arc::clone(&live), id, stop);
            assert_eq!(
                body.frame().await.unwrap().unwrap().into_data().unwrap(),
                "first"
            );
            live.stop_account(&account);
            assert!(matches!(
                body.frame().await,
                Some(Err(wasmtime_wasi_http::Error::ConnectionTerminated))
            ));
        }
    }
}
