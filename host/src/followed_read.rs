//! Bounded read from an explicitly followed member's HTTPS base (TECHNICAL 6.14).

use crate::{FollowedReadRow, HostError};
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;
use rustls::pki_types::ServerName;
use serde::Deserialize;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Instant;
use tokio_rustls::TlsConnector;
use url::Url;

/// A resolver and TLS root used only by the followed-read integration tests.
#[cfg(all(watane_dev_profile, debug_assertions))]
#[derive(Clone, Debug)]
pub struct FollowedReadTestNet {
    pub routes: Vec<(String, Vec<SocketAddr>)>,
    pub allowed_server: Option<SocketAddr>,
    pub root_pem: String,
}

const MAX_BODY: usize = 4 << 20;
const MAX_HEAD: usize = 32 << 10;

/// Counts raw response-head bytes before Hyper parses them. A parsed header map cannot account
/// for a long reason phrase, so the bound must sit on the read side of the connection.
struct HeadCapped<T> {
    inner: T,
    seen: usize,
    suffix: [u8; 4],
    done: bool,
    too_large: Arc<std::sync::atomic::AtomicBool>,
}
impl<T> HeadCapped<T> {
    fn new(inner: T, too_large: Arc<std::sync::atomic::AtomicBool>) -> Self {
        Self {
            inner,
            seen: 0,
            suffix: [0; 4],
            done: false,
            too_large,
        }
    }
}
impl<T: tokio::io::AsyncRead + Unpin> tokio::io::AsyncRead for HeadCapped<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        match Pin::new(&mut self.inner).poll_read(cx, buf) {
            Poll::Ready(Ok(())) => {
                for &byte in &buf.filled()[before..] {
                    if self.done {
                        break;
                    }
                    self.seen += 1;
                    self.suffix.rotate_left(1);
                    self.suffix[3] = byte;
                    if self.suffix == *b"\r\n\r\n" {
                        self.done = true;
                    }
                    if self.seen > MAX_HEAD {
                        self.too_large
                            .store(true, std::sync::atomic::Ordering::SeqCst);
                        return Poll::Ready(Err(std::io::Error::other("response head too large")));
                    }
                }
                Poll::Ready(Ok(()))
            }
            other => other,
        }
    }
}
impl<T: tokio::io::AsyncWrite + Unpin> tokio::io::AsyncWrite for HeadCapped<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct FixtureRow {
    key: String,
    base: String,
    explicit_followed: bool,
    compromised: bool,
    files: std::collections::BTreeMap<String, String>,
}

pub(crate) fn read_fixture(path: &Path) -> Result<Vec<FixtureRow>, HostError> {
    let bytes = std::fs::read(path)
        .map_err(|e| HostError::BadRequest(format!("followed read fixture: {e}")))?;
    let rows: Vec<FixtureRow> = serde_json::from_slice(&bytes)
        .map_err(|e| HostError::BadRequest(format!("followed read fixture: {e}")))?;
    let mut keys = std::collections::BTreeSet::new();
    if rows
        .iter()
        .any(|r| r.key.is_empty() || !keys.insert(&r.key))
    {
        return Err(HostError::BadRequest(
            "followed read fixture has an empty or duplicate key".into(),
        ));
    }
    for row in &rows {
        checked_base(&row.base).map_err(|_| {
            HostError::BadRequest("followed read fixture has an invalid base".into())
        })?;
        for (path, body) in &row.files {
            checked_path(path).map_err(|_| {
                HostError::BadRequest("followed read fixture has an invalid path".into())
            })?;
            if decode_base64(body).is_none_or(|v| v.len() > MAX_BODY) {
                return Err(HostError::BadRequest(
                    "followed read fixture has invalid file bytes".into(),
                ));
            }
        }
    }
    Ok(rows)
}

pub(crate) fn fixture_get(rows: &[FixtureRow], key: &str, path: &str) -> serde_json::Value {
    let Some(row) = rows.iter().find(|r| r.key == key) else {
        return serde_json::json!({"err":"not-eligible"});
    };
    if !row.explicit_followed || row.compromised {
        return serde_json::json!({"err":"not-eligible"});
    }
    if checked_base(&row.base).is_err() {
        return serde_json::json!({"err":"invalid-base"});
    }
    if checked_path(path).is_err() {
        return serde_json::json!({"err":"invalid-path"});
    }
    let body = row.files.get(path).and_then(|b| decode_base64(b));
    match body {
        Some(body) => serde_json::json!({"ok":{"status":200,"body":body}}),
        None => serde_json::json!({"ok":{"status":404,"body":[]}}),
    }
}

fn decode_base64(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    for chunk in text.as_bytes().as_chunks::<4>().0 {
        let mut n = 0u32;
        let mut pad = 0;
        for (i, &c) in chunk.iter().enumerate() {
            let v = match c {
                b'A'..=b'Z' => c - b'A',
                b'a'..=b'z' => c - b'a' + 26,
                b'0'..=b'9' => c - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                b'=' if i >= 2 => {
                    pad += 1;
                    0
                }
                _ => return None,
            };
            if pad > 0 && c != b'=' {
                return None;
            }
            n = (n << 6) | u32::from(v);
        }
        if pad > 2
            || (pad > 0 && chunk[3] != b'=')
            || (pad == 1 && n & 0x0000_00c0 != 0)
            || (pad == 2 && n & 0x0000_f000 != 0)
        {
            return None;
        }
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad == 0 {
            out.push(n as u8);
        }
    }
    Some(out)
}

fn checked_base(base: &str) -> Result<Url, &'static str> {
    let url = Url::parse(base).map_err(|_| "invalid-base")?;
    if url.scheme() != "https"
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("invalid-base");
    }
    Ok(url)
}
fn checked_path(path: &str) -> Result<(), &'static str> {
    if path.is_empty()
        || path.len() > 2048
        || path.split('/').any(|s| {
            s.is_empty()
                || s == "."
                || s == ".."
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
        })
    {
        return Err("invalid-path");
    }
    Ok(())
}
fn destination(base: &str, path: &str) -> Result<Url, &'static str> {
    let mut url = checked_base(base)?;
    checked_path(path)?;
    let original: Vec<String> = url
        .path_segments()
        .ok_or("invalid-base")?
        .map(str::to_owned)
        .collect();
    {
        let mut segments = url.path_segments_mut().map_err(|_| "invalid-base")?;
        segments.pop_if_empty();
        segments.extend(path.split('/'))
    };
    let joined: Vec<String> = url
        .path_segments()
        .ok_or("invalid-path")?
        .map(str::to_owned)
        .collect();
    if !joined.starts_with(
        &original[..original
            .len()
            .saturating_sub(usize::from(original.last().is_some_and(|s| s.is_empty())))],
    ) {
        return Err("invalid-path");
    }
    Ok(url)
}

pub(crate) fn local_ip(ip: IpAddr) -> bool {
    fn v4(ip: std::net::Ipv4Addr) -> bool {
        let [a, b, ..] = ip.octets();
        ip.is_loopback()
            || ip.is_private()
            || ip.is_link_local()
            || a == 0
            || a >= 224
            || (a == 100 && (64..=127).contains(&b))
            || (a == 198 && (18..=19).contains(&b))
    }
    match ip {
        IpAddr::V4(ip) => v4(ip),
        IpAddr::V6(ip) => {
            let [a, b, c, ..] = ip.segments();
            let oct = ip.octets();
            let embedded = ip.to_ipv4_mapped().or_else(|| match oct {
                [0, 0x64, 0xff, 0x9b, 0, 0, 0, 0, 0, 0, 0, 0, x, y, z, w] => {
                    Some([x, y, z, w].into())
                }
                [0x20, 0x02, x, y, z, w, ..] => Some([x, y, z, w].into()),
                [0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 0, 0, x, y, z, w] => Some([x, y, z, w].into()),
                [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, x, y, z, w] => Some([x, y, z, w].into()),
                _ => None,
            });
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_multicast()
                || a & 0xfe00 == 0xfc00
                || a & 0xffc0 == 0xfe80
                || a & 0xffc0 == 0xfec0
                || [a, b, c] == [0x64, 0xff9b, 1]
                || embedded.is_some_and(v4)
        }
    }
}

async fn fetch(
    url: Url,
    #[cfg(all(watane_dev_profile, debug_assertions))] net: Option<FollowedReadTestNet>,
) -> Result<(u16, Vec<u8>), &'static str> {
    match url.host().ok_or("invalid-base")? {
        url::Host::Ipv4(ip) if local_ip(ip.into()) => return Err("failed"),
        url::Host::Ipv6(ip) if local_ip(ip.into()) => return Err("failed"),
        _ => {}
    }
    let name = url.host_str().ok_or("invalid-base")?.to_owned();
    if name.trim_end_matches('.') == "localhost"
        || name.trim_end_matches('.').ends_with(".localhost")
    {
        return Err("failed");
    }
    let port = url.port_or_known_default().ok_or("invalid-base")?;
    #[cfg(all(watane_dev_profile, debug_assertions))]
    let routed = net.as_ref().and_then(|n| {
        n.routes
            .iter()
            .find(|(host, _)| host == &name)
            .map(|(_, addresses)| addresses.clone())
    });
    #[cfg(all(watane_dev_profile, debug_assertions))]
    let addresses: Vec<SocketAddr> = if let Some(addresses) = routed {
        addresses
    } else {
        tokio::net::lookup_host((name.as_str(), port))
            .await
            .map_err(|_| "failed")?
            .collect()
    };
    #[cfg(not(all(watane_dev_profile, debug_assertions)))]
    let addresses: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), port))
        .await
        .map_err(|_| "failed")?
        .collect();
    if addresses.is_empty()
        || addresses.iter().any(|a| {
            #[cfg(all(watane_dev_profile, debug_assertions))]
            if net.as_ref().is_some_and(|n| n.allowed_server == Some(*a)) {
                return false;
            }
            local_ip(a.ip())
        })
    {
        return Err("failed");
    }
    let tcp = tokio::net::TcpStream::connect(addresses.as_slice())
        .await
        .map_err(|_| "failed")?;
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    #[cfg(all(watane_dev_profile, debug_assertions))]
    if let Some(net) = &net {
        use rustls::pki_types::CertificateDer;
        use rustls::pki_types::pem::PemObject;
        for cert in CertificateDer::pem_slice_iter(net.root_pem.as_bytes()) {
            roots
                .add(cert.map_err(|_| "failed")?)
                .map_err(|_| "failed")?;
        }
    }
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|_| "failed")?
    .with_root_certificates(roots)
    .with_no_client_auth();
    let tls_name = ServerName::try_from(name.clone()).map_err(|_| "invalid-base")?;
    let tls = TlsConnector::from(Arc::new(config))
        .connect(tls_name, tcp)
        .await
        .map_err(|_| "failed")?;
    let head_too_large = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (mut sender, conn) = hyper::client::conn::http1::Builder::new()
        .max_buf_size(MAX_HEAD)
        .handshake::<_, Full<Bytes>>(TokioIo::new(HeadCapped::new(
            tls,
            Arc::clone(&head_too_large),
        )))
        .await
        .map_err(|_| "failed")?;
    let driver = tokio::spawn(async move {
        let _ = conn.await;
    });
    let target = &url[url::Position::BeforePath..];
    let authority = if port == 443 {
        name.clone()
    } else {
        format!("{name}:{port}")
    };
    let request = hyper::Request::builder()
        .method("GET")
        .uri(target)
        .header(hyper::header::HOST, authority)
        .header(hyper::header::ACCEPT_ENCODING, "identity")
        .body(Full::new(Bytes::new()))
        .map_err(|_| "failed")?;
    let result = async {
        let response = sender.send_request(request).await.map_err(|_| {
            if head_too_large.load(std::sync::atomic::Ordering::SeqCst) {
                "too-large"
            } else {
                "failed"
            }
        })?;
        let status = response.status().as_u16();
        if (300..400).contains(&status) {
            return Err("failed");
        }
        let mut body = response.into_body();
        let mut bytes = Vec::new();
        while let Some(frame) = body.frame().await {
            let frame = frame.map_err(|_| "failed")?;
            if let Some(data) = frame.data_ref() {
                if bytes.len().saturating_add(data.len()) > MAX_BODY {
                    return Err("too-large");
                }
                bytes.extend_from_slice(data);
            }
        }
        Ok((status, bytes))
    }
    .await;
    driver.abort();
    result
}

pub(crate) fn get(
    row: &FollowedReadRow,
    path: &str,
    deadline: Instant,
    #[cfg(all(watane_dev_profile, debug_assertions))] net: Option<FollowedReadTestNet>,
) -> serde_json::Value {
    let url = match destination(&row.base, path) {
        Ok(url) => url,
        Err(error) => return serde_json::json!({"err":error}),
    };
    let run = move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| "failed")?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("timeout");
        }
        let result = runtime.block_on(async {
            tokio::time::timeout(
                remaining,
                fetch(
                    url,
                    #[cfg(all(watane_dev_profile, debug_assertions))]
                    net,
                ),
            )
            .await
            .map_err(|_| "timeout")?
        });
        // A timed-out getaddrinfo may still occupy Tokio's blocking pool. Dropping the
        // runtime would wait for it beyond the fetch timeout.
        runtime.shutdown_background();
        result
    };
    let result = std::thread::spawn(run).join().unwrap_or(Err("failed"));
    match result {
        Ok((status, body)) => serde_json::json!({"ok":{"status":status,"body":body}}),
        Err(error) => serde_json::json!({"err":error}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_and_addresses() {
        assert_eq!(
            destination("https://example.org/base/", "a/b")
                .unwrap()
                .path(),
            "/base/a/b"
        );
        for path in ["../x", "%2e%2e/x", "x//y", "/x", "x;y", "x?y"] {
            assert!(checked_path(path).is_err());
        }
        for base in [
            "http://example.org/base/",
            "https://user@example.org/base/",
            "https://example.org/base/?q=1",
            "https://example.org/base/#fragment",
        ] {
            assert_eq!(destination(base, "file.txt"), Err("invalid-base"), "{base}");
        }
        for base in [
            "https://127.0.0.1/",
            "https://[::1]/",
            "https://a.localhost/",
        ] {
            let row = FollowedReadRow {
                key: "k".into(),
                base: base.into(),
            };
            assert_eq!(
                get(
                    &row,
                    "file.txt",
                    Instant::now() + std::time::Duration::from_secs(1),
                    #[cfg(all(watane_dev_profile, debug_assertions))]
                    None
                ),
                serde_json::json!({"err":"failed"}),
                "{base}"
            );
        }
        for ip in [
            "127.0.0.1",
            "10.0.0.1",
            "::1",
            "::ffff:127.0.0.1",
            "64:ff9b::7f00:1",
            "2002:7f00:1::",
        ] {
            assert!(local_ip(ip.parse().unwrap()), "{ip}");
        }
        assert!(!local_ip("8.8.8.8".parse().unwrap()));
    }

    #[test]
    fn preview_fixture_enforces_provenance_without_network() {
        let rows: Vec<FixtureRow> = serde_json::from_value(serde_json::json!([
            {"key":"eligible","base":"https://member.example/base/","explicit_followed":true,"compromised":false,"files":{"hello.txt":"SGk="}},
            {"key":"derived","base":"https://member.example/base/","explicit_followed":false,"compromised":false,"files":{"hello.txt":"SGk="}},
            {"key":"compromised","base":"https://member.example/base/","explicit_followed":true,"compromised":true,"files":{"hello.txt":"SGk="}}
        ])).unwrap();
        assert_eq!(
            fixture_get(&rows, "eligible", "hello.txt"),
            serde_json::json!({"ok":{"status":200,"body":[72,105]}})
        );
        assert_eq!(
            fixture_get(&rows, "eligible", "missing.txt"),
            serde_json::json!({"ok":{"status":404,"body":[]}})
        );
        assert_eq!(
            fixture_get(&rows, "derived", "hello.txt"),
            serde_json::json!({"err":"not-eligible"})
        );
        assert_eq!(
            fixture_get(&rows, "compromised", "hello.txt"),
            serde_json::json!({"err":"not-eligible"})
        );
    }

    #[cfg(all(watane_dev_profile, debug_assertions))]
    #[test]
    fn checked_https_get_uses_one_resolution_and_stays_beneath_base() {
        use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
        let ca_key = KeyPair::generate().unwrap();
        let mut ca = CertificateParams::new(Vec::<String>::new()).unwrap();
        ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let ca_cert = ca.self_signed(&ca_key).unwrap();
        let leaf_key = KeyPair::generate().unwrap();
        let leaf = CertificateParams::new(vec!["member.example".to_owned()])
            .unwrap()
            .signed_by(&leaf_key, &Issuer::from_params(&ca, &ca_key))
            .unwrap();
        let key = rustls::pki_types::PrivatePkcs8KeyDer::from(leaf_key.serialize_der());
        let config = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![leaf.der().clone()], key.into())
        .unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let until = Instant::now() + std::time::Duration::from_secs(5);
            let (socket, _) = loop {
                match listener.accept() {
                    Ok(pair) => break pair,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && Instant::now() < until =>
                    {
                        std::thread::sleep(std::time::Duration::from_millis(5))
                    }
                    Err(error) => panic!("test server accepted no connection: {error}"),
                }
            };
            socket
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async move {
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                let socket = tokio::net::TcpStream::from_std({
                    socket.set_nonblocking(true).unwrap();
                    socket
                })
                .unwrap();
                let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
                let mut tls = acceptor.accept(socket).await.unwrap();
                let mut seen = Vec::new();
                let mut chunk = [0; 1024];
                while !seen.ends_with(b"\r\n\r\n") {
                    let n = tls.read(&mut chunk).await.unwrap();
                    assert!(n > 0);
                    seen.extend_from_slice(&chunk[..n]);
                }
                assert!(seen.starts_with(b"GET /base/hello.txt HTTP/1.1\r\n"));
                assert!(
                    seen.windows(b"accept-encoding: identity".len())
                        .any(|w| w.eq_ignore_ascii_case(b"accept-encoding: identity"))
                );
                assert!(
                    !seen
                        .windows(b"authorization".len())
                        .any(|w| w.eq_ignore_ascii_case(b"authorization"))
                );
                tls.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nHi")
                    .await
                    .unwrap();
                tls.flush().await.unwrap();
            });
        });
        let row = FollowedReadRow {
            key: "k".into(),
            base: "https://member.example/base/".into(),
        };
        let net = FollowedReadTestNet {
            routes: vec![("member.example".into(), vec![addr])],
            allowed_server: Some(addr),
            root_pem: ca_cert.pem(),
        };
        let mixed = FollowedReadTestNet {
            routes: vec![(
                "member.example".into(),
                vec![addr, "127.0.0.2:443".parse().unwrap()],
            )],
            ..net.clone()
        };
        assert_eq!(
            get(
                &row,
                "hello.txt",
                Instant::now() + std::time::Duration::from_secs(5),
                Some(mixed)
            ),
            serde_json::json!({"err":"failed"})
        );
        assert_eq!(
            get(
                &row,
                "hello.txt",
                Instant::now() + std::time::Duration::from_secs(5),
                Some(net.clone())
            ),
            serde_json::json!({"ok":{"status":200,"body":[72,105]}})
        );
        server.join().unwrap();
    }
}

#[cfg(all(test, all(watane_dev_profile, debug_assertions)))]
mod limits_tests {
    use super::*;
    use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
    use std::time::Duration;

    #[test]
    fn redirect_head_body_and_timeout_are_bounded() {
        let ca_key = KeyPair::generate().unwrap();
        let mut ca = CertificateParams::new(Vec::<String>::new()).unwrap();
        ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let ca_cert = ca.self_signed(&ca_key).unwrap();
        let leaf_key = KeyPair::generate().unwrap();
        let leaf = CertificateParams::new(vec!["member.example".to_owned()])
            .unwrap()
            .signed_by(&leaf_key, &Issuer::from_params(&ca, &ca_key))
            .unwrap();
        let key = rustls::pki_types::PrivatePkcs8KeyDer::from(leaf_key.serialize_der());
        let config = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![leaf.der().clone()], key.into())
        .unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async move {
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
                for case in 0..4 {
                    let until = Instant::now() + Duration::from_secs(8);
                    let (socket, _) = loop {
                        match listener.accept() {
                            Ok(pair) => break pair,
                            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < until => tokio::time::sleep(Duration::from_millis(5)).await,
                            Err(error) => panic!("expected one TLS connection: {error}"),
                        }
                    };
                    socket.set_nonblocking(true).unwrap();
                    let socket = tokio::net::TcpStream::from_std(socket).unwrap();
                    let mut tls = acceptor.accept(socket).await.unwrap();
                    let mut request = Vec::new();
                    let mut buf = [0; 1024];
                    while !request.ends_with(b"\r\n\r\n") {
                        let n = tls.read(&mut buf).await.unwrap();
                        assert!(n > 0);
                        request.extend_from_slice(&buf[..n]);
                    }
                    let expected = [b"GET /base/redirect HTTP/1.1\r\n".as_slice(), b"GET /base/head HTTP/1.1\r\n", b"GET /base/body HTTP/1.1\r\n", b"GET /base/slow HTTP/1.1\r\n"];
                    assert!(request.starts_with(expected[case]));
                    assert!(!request.windows(13).any(|w| w.eq_ignore_ascii_case(b"authorization")));
                    assert!(!request.windows(6).any(|w| w.eq_ignore_ascii_case(b"cookie")));
                    match case {
                        0 => { tls.write_all(b"HTTP/1.1 302 Found\r\nLocation: https://elsewhere.example/\r\nContent-Length: 0\r\n\r\n").await.unwrap(); }
                        1 => { let mut head = b"HTTP/1.1 200 OK\r\nX-Long: ".to_vec(); head.extend(std::iter::repeat_n(b'a', MAX_HEAD + 1)); head.extend_from_slice(b"\r\nContent-Length: 0\r\n\r\n"); let _ = tls.write_all(&head).await; }
                        2 => { let mut reply = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", MAX_BODY + 1).into_bytes(); reply.extend(std::iter::repeat_n(b'b', MAX_BODY + 1)); let _ = tls.write_all(&reply).await; }
                        _ => { tokio::time::sleep(Duration::from_secs(2)).await; }
                    }
                    let _ = tls.flush().await;
                }
            });
        });
        let row = FollowedReadRow {
            key: "k".into(),
            base: "https://member.example/base/".into(),
        };
        let net = FollowedReadTestNet {
            routes: vec![("member.example".into(), vec![address])],
            allowed_server: Some(address),
            root_pem: ca_cert.pem(),
        };
        for (path, expected, time) in [
            ("redirect", "failed", 5),
            ("head", "too-large", 5),
            ("body", "too-large", 5),
            ("slow", "timeout", 0),
        ] {
            let deadline = Instant::now()
                + if time == 0 {
                    Duration::from_secs(1)
                } else {
                    Duration::from_secs(time)
                };
            assert_eq!(
                get(&row, path, deadline, Some(net.clone())),
                serde_json::json!({"err": expected}),
                "{path}"
            );
        }
        server.join().unwrap();
    }
}
