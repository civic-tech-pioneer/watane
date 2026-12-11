//! Grant-bound WASI HTTP policy and transport (TECHNICAL 19.4).

use bytes::Bytes;
use http::uri::Scheme;
use http::{Request, Response, Uri, header};
use http_body::Body;
use http_body_util::BodyExt;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use wasmtime_wasi_http::{Error, ForbiddenHeaderFilter, RequestOptions, WasiBody, WasiHttpHooks};

/// Bound both streamed directions, including bodies without a declared size.
pub(crate) const MAX_BODY: usize = 1 << 20;

#[derive(Default)]
pub(crate) struct HttpHooks {
    pub(crate) grants: Vec<String>,
    pub(crate) harness: bool,
    pub(crate) fake: Option<serde_json::Value>,
    #[cfg(all(watane_dev_profile, debug_assertions))]
    pub(crate) net: Option<super::https_stream::TestNet>,
}

pub(super) fn checked_destination(uri: &Uri, grants: &[String]) -> Result<(), Error> {
    if uri.scheme() != Some(&Scheme::HTTPS) {
        return Err(Error::HttpRequestDenied);
    }
    let url = url::Url::parse(&uri.to_string()).map_err(|_| Error::HttpRequestDenied)?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Error::HttpRequestDenied);
    }
    let name = match url.host() {
        Some(url::Host::Domain(name)) => name.strip_suffix('.').unwrap_or(name).to_owned(),
        Some(url::Host::Ipv4(address)) => address.to_string(),
        _ => return Err(Error::HttpRequestDenied),
    };
    let grant = url
        .port()
        .filter(|port| *port != 443)
        .map_or_else(|| name.clone(), |port| format!("{name}:{port}"));
    if name.is_empty() || !grants.contains(&grant) {
        return Err(Error::HttpRequestDenied);
    }
    Ok(())
}

pub(crate) fn forbidden(name: &header::HeaderName) -> bool {
    let name = name.as_str();
    wasmtime_wasi_http::DEFAULT_FORBIDDEN_HEADERS
        .contains(&header::HeaderName::from_bytes(name.as_bytes()).expect("header name"))
        || matches!(
            name,
            "authorization"
                | "cookie"
                | "openai-organization"
                | "openai-project"
                | "chatgpt-account-id"
                | "accept-encoding"
                | "content-length"
                | "te"
                | "trailer"
        )
        || name.starts_with("proxy-")
}

pub(crate) fn checked_request(req: &Request<WasiBody>, grants: &[String]) -> Result<(), Error> {
    checked_destination(req.uri(), grants)?;
    // wasi:http inserts Host after the guest's immutable fields were checked. The fields
    // constructor forbids a guest-supplied Host; verify the inserted value against the URI.
    if let Some(host) = req.headers().get(header::HOST)
        && !req.uri().authority().is_some_and(|authority| {
            host.to_str()
                .is_ok_and(|value| value.eq_ignore_ascii_case(authority.as_str()))
        })
    {
        return Err(Error::HttpRequestDenied);
    }
    if req
        .headers()
        .keys()
        .any(|name| name != header::HOST && forbidden(name))
    {
        return Err(Error::HttpRequestDenied);
    }
    if req
        .body()
        .size_hint()
        .upper()
        .is_some_and(|n| n > MAX_BODY as u64)
    {
        return Err(Error::HttpRequestBodySize(req.body().size_hint().upper()));
    }
    Ok(())
}

/// Counts bytes as frames arrive, including when neither peer advertises a size.
struct BoundedBody<B> {
    inner: Pin<Box<B>>,
    seen: usize,
    response: bool,
}
impl<B> BoundedBody<B> {
    fn new(inner: B, response: bool) -> Self {
        Self {
            inner: Box::pin(inner),
            seen: 0,
            response,
        }
    }
}
impl<B> Body for BoundedBody<B>
where
    B: Body<Data = Bytes, Error = Error> + Send + 'static,
{
    type Data = Bytes;
    type Error = Error;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<http_body::Frame<Bytes>, Error>>> {
        match self.inner.as_mut().poll_frame(cx) {
            Poll::Ready(Some(Ok(frame))) => {
                if let Some(data) = frame.data_ref() {
                    self.seen = self.seen.saturating_add(data.len());
                    if self.seen > MAX_BODY {
                        let error = if self.response {
                            Error::HttpResponseBodySize(Some(self.seen as u64))
                        } else {
                            Error::HttpRequestBodySize(Some(self.seen as u64))
                        };
                        return Poll::Ready(Some(Err(error)));
                    }
                }
                Poll::Ready(Some(Ok(frame)))
            }
            other => other,
        }
    }
    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }
    fn size_hint(&self) -> http_body::SizeHint {
        self.inner.size_hint()
    }
}

impl WasiHttpHooks for HttpHooks {
    fn forbidden_header_filter(&mut self) -> ForbiddenHeaderFilter {
        Arc::new(forbidden)
    }
    fn is_supported_scheme(&mut self, scheme: &Scheme) -> bool {
        scheme == &Scheme::HTTPS
    }
    fn default_scheme(&mut self) -> Option<Scheme> {
        None
    }
    fn send_request(
        &mut self,
        request: Request<WasiBody>,
        options: Option<RequestOptions>,
        fut: Box<dyn Future<Output = Result<(), Error>> + Send>,
    ) -> Box<
        dyn Future<
                Output = Result<
                    (
                        Response<WasiBody>,
                        Box<dyn Future<Output = Result<(), Error>> + Send>,
                    ),
                    Error,
                >,
            > + Send,
    > {
        let checked = checked_request(&request, &self.grants);
        let harness = self.harness;
        let fake = self.fake.clone();
        #[cfg(all(watane_dev_profile, debug_assertions))]
        let net = self.net.clone();
        Box::new(async move {
            checked?;
            if harness {
                let fake = fake.ok_or(Error::HttpRequestDenied)?;
                let response = fake_response(&fake)?;
                if response.status().is_redirection() {
                    return Err(Error::HttpRequestDenied);
                }
                let response = response.map(|body| BoundedBody::new(body, true).boxed_unsync());
                return Ok((
                    response,
                    Box::new(async { Ok(()) })
                        as Box<dyn Future<Output = Result<(), Error>> + Send>,
                ));
            }
            let request = request.map(|body| BoundedBody::new(body, false).boxed_unsync());
            #[cfg(all(watane_dev_profile, debug_assertions))]
            let (response, io): (
                Response<WasiBody>,
                Box<dyn Future<Output = Result<(), Error>> + Send>,
            ) = if let Some(net) = net {
                send_test(request, net).await?
            } else {
                let (res, io) = wasmtime_wasi_http::default_send_request(request, options).await?;
                (res.map(BodyExt::boxed_unsync), Box::new(io))
            };
            #[cfg(not(all(watane_dev_profile, debug_assertions)))]
            let (response, io) = {
                let (res, io) = wasmtime_wasi_http::default_send_request(request, options).await?;
                (
                    res.map(BodyExt::boxed_unsync),
                    Box::new(io) as Box<dyn Future<Output = Result<(), Error>> + Send>,
                )
            };
            if response.status().is_redirection() {
                return Err(Error::HttpRequestDenied);
            }
            if response.body().size_hint().lower() > MAX_BODY as u64 {
                return Err(Error::HttpResponseBodySize(Some(
                    response.body().size_hint().lower(),
                )));
            }
            let response = response.map(|body| BoundedBody::new(body, true).boxed_unsync());
            _ = fut;
            Ok((response, io))
        })
    }
}

/// Harness response chunks preserve read boundaries; an optional failed read
/// follows the last successful chunk without reaching a network provider.
fn fake_response(fake: &serde_json::Value) -> Result<Response<WasiBody>, Error> {
    use http_body_util::StreamBody;
    let status = fake
        .get("status")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(200);
    let status =
        http::StatusCode::from_u16(u16::try_from(status).map_err(|_| Error::HttpRequestDenied)?)
            .map_err(|_| Error::HttpRequestDenied)?;
    let mut builder = Response::builder().status(status);
    if let Some(headers) = fake.get("headers").and_then(serde_json::Value::as_object) {
        for (name, value) in headers {
            let value = value.as_str().ok_or(Error::HttpRequestDenied)?;
            builder = builder.header(name.as_str(), value);
        }
    }
    let mut parts = Vec::new();
    if let Some(chunks) = fake.get("body").and_then(serde_json::Value::as_array) {
        for chunk in chunks {
            let bytes = if let Some(text) = chunk.as_str() {
                text.as_bytes().to_vec()
            } else if let Some(bytes) = chunk.as_array() {
                bytes
                    .iter()
                    .map(|byte| {
                        byte.as_u64()
                            .and_then(|n| u8::try_from(n).ok())
                            .ok_or(Error::HttpRequestDenied)
                    })
                    .collect::<Result<Vec<_>, _>>()?
            } else {
                return Err(Error::HttpRequestDenied);
            };
            parts.push(Ok(http_body::Frame::data(Bytes::from(bytes))));
        }
    }
    if fake.get("read-error").is_some_and(|value| value == true) {
        parts.push(Err(Error::ConnectionTerminated));
    }
    let body = StreamBody::new(futures_util::stream::iter(parts)).boxed_unsync();
    builder.body(body).map_err(|_| Error::HttpRequestDenied)
}

/// Send a request whose destination and guest headers were checked before the host added a
/// credential. It uses the same bounded body and fake TLS route as public `wasi:http`.
pub(crate) async fn send_account(
    request: Request<WasiBody>,
    mut stop: tokio::sync::watch::Receiver<bool>,
) -> Result<Response<WasiBody>, Error> {
    let request = request.map(|body| BoundedBody::new(body, false).boxed_unsync());
    let (response, io) = wasmtime_wasi_http::default_send_request(request, None).await?;
    if response.status().is_redirection() {
        return Err(Error::HttpRequestDenied);
    }
    if response.body().size_hint().lower() > MAX_BODY as u64 {
        return Err(Error::HttpResponseBodySize(Some(
            response.body().size_hint().lower(),
        )));
    }
    tokio::spawn(async move {
        tokio::select! { _ = io => {}, _ = stop.changed() => {} }
    });
    Ok(response.map(|body| BoundedBody::new(body, true).boxed_unsync()))
}

#[cfg(all(watane_dev_profile, debug_assertions))]
pub(crate) async fn send_account_test(
    request: Request<WasiBody>,
    net: super::https_stream::TestNet,
    mut stop: tokio::sync::watch::Receiver<bool>,
) -> Result<Response<WasiBody>, Error> {
    let request = request.map(|body| BoundedBody::new(body, false).boxed_unsync());
    let (response, io) = send_test(request, net).await?;
    if response.status().is_redirection() {
        return Err(Error::HttpRequestDenied);
    }
    if response.body().size_hint().lower() > MAX_BODY as u64 {
        return Err(Error::HttpResponseBodySize(Some(
            response.body().size_hint().lower(),
        )));
    }
    tokio::spawn(async move {
        tokio::select! { _ = Box::into_pin(io) => {}, _ = stop.changed() => {} }
    });
    Ok(response.map(|body| BoundedBody::new(body, true).boxed_unsync()))
}

#[cfg(all(unix, watane_dev_profile, debug_assertions))]
pub(crate) async fn send_account_preview(
    mut request: Request<WasiBody>,
    address: std::net::SocketAddrV4,
    connector: tokio_rustls::TlsConnector,
    mut stop: tokio::sync::watch::Receiver<bool>,
) -> Result<Response<WasiBody>, Error> {
    use hyper_util::rt::TokioIo;
    let name = request
        .uri()
        .host()
        .ok_or(Error::HttpRequestDenied)?
        .trim_end_matches('.');
    let server = rustls::pki_types::ServerName::try_from(name.to_owned())
        .map_err(|_| Error::HttpRequestDenied)?;
    let tcp = tokio::net::TcpStream::connect(address)
        .await
        .map_err(Error::Connect)?;
    let tls = connector
        .connect(server, tcp)
        .await
        .map_err(|_| Error::TlsCertificateError)?;
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake::<_, WasiBody>(TokioIo::new(tls))
            .await
            .map_err(Error::Hyper)?;
    let driver = AbortDriver(tokio::spawn(async move {
        connection.await.map_err(Error::Hyper)
    }));
    let target = request
        .uri()
        .path_and_query()
        .map_or("/", |part| part.as_str());
    *request.uri_mut() = target.parse().map_err(|_| Error::HttpRequestDenied)?;
    let request = request.map(|body| BoundedBody::new(body, false).boxed_unsync());
    let response = sender.send_request(request).await.map_err(Error::Hyper)?;
    if response.status().is_redirection() {
        return Err(Error::HttpRequestDenied);
    }
    if response.body().size_hint().lower() > MAX_BODY as u64 {
        return Err(Error::HttpResponseBodySize(Some(
            response.body().size_hint().lower(),
        )));
    }
    tokio::spawn(async move {
        let mut driver = driver;
        tokio::select! { _ = &mut driver.0 => {}, _ = stop.changed() => {} }
    });
    Ok(response.map(|body| BoundedBody::new(body.map_err(Error::Hyper), true).boxed_unsync()))
}

#[cfg(all(watane_dev_profile, debug_assertions))]
async fn send_test(
    mut request: Request<WasiBody>,
    net: super::https_stream::TestNet,
) -> Result<
    (
        Response<WasiBody>,
        Box<dyn Future<Output = Result<(), Error>> + Send>,
    ),
    Error,
> {
    use hyper_util::rt::TokioIo;
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, ServerName};
    let name = request
        .uri()
        .host()
        .ok_or(Error::HttpRequestDenied)?
        .trim_end_matches('.');
    let address = net
        .routes
        .iter()
        .find(|(host, _)| host == name)
        .map(|(_, address)| *address)
        .ok_or(Error::HttpRequestDenied)?;
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    for certificate in CertificateDer::pem_slice_iter(net.root_pem.as_bytes()) {
        roots
            .add(certificate.map_err(|_| Error::TlsProtocolError)?)
            .map_err(|_| Error::TlsCertificateError)?;
    }
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|_| Error::TlsProtocolError)?
    .with_root_certificates(roots)
    .with_no_client_auth();
    let tcp = tokio::net::TcpStream::connect(address)
        .await
        .map_err(Error::Connect)?;
    let server = ServerName::try_from(name.to_owned()).map_err(|_| Error::HttpRequestDenied)?;
    let tls = tokio_rustls::TlsConnector::from(Arc::new(config))
        .connect(server, tcp)
        .await
        .map_err(|_| Error::TlsCertificateError)?;
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake::<_, WasiBody>(TokioIo::new(tls))
            .await
            .map_err(Error::Hyper)?;
    let driver = AbortDriver(tokio::spawn(async move {
        connection.await.map_err(Error::Hyper)
    }));
    // The test route is an origin server, not an HTTP proxy. Hyper's low-level
    // connection API otherwise writes an absolute-form target from this URI.
    let target = request
        .uri()
        .path_and_query()
        .map_or("/", |part| part.as_str());
    *request.uri_mut() = target.parse().map_err(|_| Error::HttpRequestDenied)?;
    let response = sender.send_request(request).await.map_err(Error::Hyper)?;
    Ok((
        response.map(|body| body.map_err(Error::Hyper).boxed_unsync()),
        Box::new(async move {
            let mut driver = driver;
            (&mut driver.0)
                .await
                .map_err(|_| Error::ConnectionTerminated)??;
            Ok(())
        }),
    ))
}

#[cfg(all(watane_dev_profile, debug_assertions))]
struct AbortDriver(tokio::task::JoinHandle<Result<(), Error>>);
#[cfg(all(watane_dev_profile, debug_assertions))]
impl Drop for AbortDriver {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn harness_fake_keeps_body_parts_then_fails_read() {
        let response =
            fake_response(&serde_json::json!({"body":["ab","cd"],"read-error":true})).unwrap();
        let mut body = Box::pin(response.into_body());
        let first = body
            .as_mut()
            .frame()
            .await
            .unwrap()
            .unwrap()
            .into_data()
            .unwrap();
        let second = body
            .as_mut()
            .frame()
            .await
            .unwrap()
            .unwrap()
            .into_data()
            .unwrap();
        assert_eq!(&*first, b"ab");
        assert_eq!(&*second, b"cd");
        assert!(matches!(
            body.as_mut().frame().await,
            Some(Err(Error::ConnectionTerminated))
        ));
    }

    #[test]
    fn ac1_exact_granted_https_destination_only() {
        let grants = vec!["a.example".to_owned(), "b.example:8443".to_owned()];
        for uri in [
            "https://a.example/x",
            "https://a.example:443/x",
            "https://A.Example./x",
            "https://b.example:8443/",
        ] {
            assert!(
                checked_destination(&uri.parse().unwrap(), &grants).is_ok(),
                "{uri}"
            );
        }
        for uri in [
            "http://a.example/x",
            "https://a.example.evil/x",
            "https://sub.a.example/x",
            "https://b.example/x",
            "https://a.example:444/x",
            "https://a.example../x",
            "https://user@a.example/x",
        ] {
            assert!(
                matches!(
                    checked_destination(&uri.parse().unwrap(), &grants),
                    Err(Error::HttpRequestDenied)
                ),
                "{uri}"
            );
        }
    }

    #[test]
    fn ac1_credential_and_framing_headers_are_forbidden() {
        for name in [
            "authorization",
            "cookie",
            "openai-organization",
            "chatgpt-account-id",
            "content-length",
            "transfer-encoding",
            "proxy-authorization",
            "accept-encoding",
        ] {
            assert!(forbidden(&name.parse().unwrap()), "{name}");
        }
        assert!(!forbidden(&"content-type".parse().unwrap()));
    }

    #[tokio::test]
    async fn ac1_streamed_bodies_without_declared_size_stop_at_the_bound() {
        use http_body_util::StreamBody;
        let chunks = futures_util::stream::iter([
            Ok::<_, Error>(http_body::Frame::data(Bytes::from(vec![0; MAX_BODY]))),
            Ok(http_body::Frame::data(Bytes::from_static(b"x"))),
        ]);
        let body = BoundedBody::new(StreamBody::new(chunks), true);
        assert!(
            matches!(body.collect().await, Err(Error::HttpResponseBodySize(Some(n))) if n == (MAX_BODY + 1) as u64)
        );

        let chunks = futures_util::stream::iter([
            Ok::<_, Error>(http_body::Frame::data(Bytes::from(vec![0; MAX_BODY]))),
            Ok(http_body::Frame::data(Bytes::from_static(b"x"))),
        ]);
        let body = BoundedBody::new(StreamBody::new(chunks), false);
        assert!(
            matches!(body.collect().await, Err(Error::HttpRequestBodySize(Some(n))) if n == (MAX_BODY + 1) as u64)
        );
    }
}
