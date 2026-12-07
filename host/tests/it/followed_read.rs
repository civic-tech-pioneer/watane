//! P21 followed-read contract fixtures, preview isolation and grant scope (TECHNICAL 6.14).
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use serde_json::json;
use std::io::Write;
use watane_host::watane_pkg::Grant;
use watane_host::{CallCode, Caller, Fakes, Harness, Host, Limits, LocalName, Mode};

fn fixture(slug: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/mods/{slug}"))
}

#[test]
fn followed_read_two_fixture_contract() {
    let home = tempfile::tempdir().unwrap();
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(br#"[{"key":"member","base":"https://member.example/base/","explicit_followed":true,"compromised":false,"files":{"hello.txt":"SGk="}},{"key":"derived","base":"https://member.example/base/","explicit_followed":false,"compromised":false,"files":{"hello.txt":"SGk="}},{"key":"bad","base":"https://member.example/base/","explicit_followed":true,"compromised":true,"files":{"hello.txt":"SGk="}}]"#).unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.set_followed_read_fixture(file.path()).unwrap();
    let installed = host
        .install_folders(
            &[
                fixture("followed-reader-holder"),
                fixture("followed-reader-bystand"),
            ],
            0,
        )
        .unwrap();
    let holder = installed
        .iter()
        .find(|m| m.slug.as_str() == "followed-reader-holder")
        .unwrap()
        .local
        .clone();
    let bystander = installed
        .iter()
        .find(|m| m.slug.as_str() == "followed-reader-bystand")
        .unwrap()
        .local
        .clone();
    let read = |key: &str, path: &str| {
        host.call(
            &Caller::Page,
            &holder,
            "api.read",
            json!({"key":key,"path":path}),
        )
        .unwrap()
    };
    assert_eq!(read("member", "hello.txt"), json!("200:Hi"));
    assert_eq!(read("member", "missing.txt"), json!("404:"));
    assert!(
        read("derived", "hello.txt")
            .as_str()
            .unwrap()
            .contains("not-eligible")
    );
    assert!(
        read("bad", "hello.txt")
            .as_str()
            .unwrap()
            .contains("not-eligible")
    );
    assert!(
        read("member", "../private")
            .as_str()
            .unwrap()
            .contains("invalid-path")
    );
    assert_eq!(
        host.call(
            &Caller::Page,
            &bystander,
            "api.read",
            json!({"key":"member","path":"hello.txt"})
        )
        .unwrap(),
        json!("no-read")
    );
    host.revoke(&holder, &Grant::FollowedRead).unwrap();
    assert_eq!(
        host.call(
            &Caller::Page,
            &holder,
            "api.read",
            json!({"key":"member","path":"hello.txt"})
        )
        .unwrap_err()
        .code,
        CallCode::NotGranted
    );
}

#[test]
fn followed_read_harness_fake() {
    let mut fakes = Fakes::new();
    fakes.insert(
        "watane:host/followed-read".into(),
        std::collections::BTreeMap::from([(
            "get".into(),
            json!({"ok":{"status":206,"body":[79,75]}}),
        )]),
    );
    let harness = Harness::open(&fixture("followed-reader-holder"), fakes).unwrap();
    assert_eq!(
        harness
            .call("api.read", json!({"key":"member","path":"hello.txt"}))
            .unwrap()
            .value,
        json!("206:OK")
    );
}

#[test]
fn followed_read_fixture_is_preview_only() {
    let home = tempfile::tempdir().unwrap();
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(br#"[{"key":"member","base":"https://member.example/base/","explicit_followed":true,"compromised":false,"files":{"hello.txt":"SGk="}}]"#).unwrap();
    let host = Host::open(home.path(), Mode::Home { app: None }, Limits::default()).unwrap();
    assert!(host.set_followed_read_fixture(file.path()).is_err());
}

#[derive(Clone)]
struct MemberSource;
impl watane_host::FollowedReadSource for MemberSource {
    fn list(&self) -> Result<Vec<watane_host::FollowedReadRow>, watane_host::FollowedReadError> {
        Ok(vec![watane_host::FollowedReadRow {
            key: "member".into(),
            base: "https://member.example/base/".into(),
        }])
    }
}
struct MemberApp;
impl watane_host::Confirm for MemberApp {
    fn followed_read(&self) -> Option<std::sync::Arc<dyn watane_host::FollowedReadSource>> {
        Some(std::sync::Arc::new(MemberSource))
    }
    fn install(
        &self,
        request: watane_host::InstallRequest,
    ) -> std::pin::Pin<Box<dyn Future<Output = watane_host::Answer> + Send>> {
        let digest = request.digest;
        Box::pin(async move {
            watane_host::Answer::Approve {
                digest,
                withhold: vec![],
            }
        })
    }
}

struct WithholdingApp;
impl watane_host::Confirm for WithholdingApp {
    fn followed_read(&self) -> Option<std::sync::Arc<dyn watane_host::FollowedReadSource>> {
        Some(std::sync::Arc::new(MemberSource))
    }
    fn install(
        &self,
        request: watane_host::InstallRequest,
    ) -> std::pin::Pin<Box<dyn Future<Output = watane_host::Answer> + Send>> {
        let digest = request.digest;
        let local = request
            .entries
            .iter()
            .find(|entry| entry.slug.as_str() == "followed-reader-holder")
            .expect("holder in install request")
            .local
            .clone();
        Box::pin(async move {
            watane_host::Answer::Approve {
                digest,
                withhold: vec![(local, Grant::FollowedRead)],
            }
        })
    }
}

struct UnavailableSource;
impl watane_host::FollowedReadSource for UnavailableSource {
    fn list(&self) -> Result<Vec<watane_host::FollowedReadRow>, watane_host::FollowedReadError> {
        Err(watane_host::FollowedReadError::Unavailable)
    }
}
struct MissingOrUnavailableApp(bool);
impl watane_host::Confirm for MissingOrUnavailableApp {
    fn followed_read(&self) -> Option<std::sync::Arc<dyn watane_host::FollowedReadSource>> {
        self.0.then(|| std::sync::Arc::new(UnavailableSource) as _)
    }
    fn install(
        &self,
        request: watane_host::InstallRequest,
    ) -> std::pin::Pin<Box<dyn Future<Output = watane_host::Answer> + Send>> {
        let digest = request.digest;
        Box::pin(async move {
            watane_host::Answer::Approve {
                digest,
                withhold: vec![],
            }
        })
    }
}

#[test]
fn followed_read_missing_and_unavailable_source() {
    for (has_source, expected) in [(false, "no-app"), (true, "unavailable")] {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(
            home.path(),
            Mode::Home {
                app: Some(std::sync::Arc::new(MissingOrUnavailableApp(has_source))),
            },
            Limits::default(),
        )
        .unwrap();
        let plan = host
            .plan(vec![watane_host::Source::Folder(fixture(
                "followed-reader-holder",
            ))])
            .unwrap();
        let installed = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(host.install(plan, watane_host::Requester::App))
            .unwrap();
        let result = host
            .call(
                &Caller::Page,
                &installed[0].local,
                "api.read",
                json!({"key":"member","path":"hello.txt"}),
            )
            .unwrap();
        assert!(result.as_str().unwrap().contains(expected), "{result}");
    }
}

#[test]
fn followed_read_absent_grant_has_no_connection() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap();
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(
        home.path(),
        Mode::Home {
            app: Some(std::sync::Arc::new(WithholdingApp)),
        },
        Limits::default(),
    )
    .unwrap();
    host.set_followed_read_test_net(watane_host::FollowedReadTestNet {
        routes: vec![("member.example".into(), vec![address])],
        allowed_server: Some(address),
        root_pem: String::new(),
    });
    let plan = host
        .plan(vec![watane_host::Source::Folder(fixture(
            "followed-reader-holder",
        ))])
        .unwrap();
    let installed = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(host.install(plan, watane_host::Requester::App))
        .unwrap();
    let holder = &installed[0].local;
    assert_eq!(
        host.call(
            &Caller::Page,
            holder,
            "api.read",
            json!({"key":"member","path":"hello.txt"}),
        )
        .unwrap_err()
        .code,
        CallCode::NotGranted
    );
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock,
        "withheld grant must not open a TCP connection"
    );
}

#[test]
fn followed_read_real_https_connection_count() {
    use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
    use std::sync::Arc;
    use std::time::{Duration, Instant};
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
    let connections = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = Arc::clone(&connections);
    let server = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let until = Instant::now() + Duration::from_secs(8);
        let (socket, _) = loop {
            match listener.accept() {
                Ok(pair) => break pair,
                Err(error)
                    if error.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < until =>
                {
                    std::thread::sleep(Duration::from_millis(5))
                }
                Err(error) => panic!("no HTTPS connection: {error}"),
            }
        };
        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        socket.set_nonblocking(true).unwrap();
        runtime.block_on(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let socket = tokio::net::TcpStream::from_std(socket).unwrap();
            let mut tls = tokio_rustls::TlsAcceptor::from(Arc::new(config))
                .accept(socket)
                .await
                .unwrap();
            let mut request = Vec::new();
            let mut chunk = [0; 1024];
            while !request.ends_with(b"\r\n\r\n") {
                let size = tls.read(&mut chunk).await.unwrap();
                assert!(size > 0);
                request.extend_from_slice(&chunk[..size]);
            }
            assert!(request.starts_with(b"GET /base/hello.txt HTTP/1.1\r\n"));
            tls.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nHi")
                .await
                .unwrap();
            tls.flush().await.unwrap();
        });
    });
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(
        home.path(),
        Mode::Home {
            app: Some(Arc::new(MemberApp)),
        },
        Limits::default(),
    )
    .unwrap();
    host.set_followed_read_test_net(watane_host::FollowedReadTestNet {
        routes: vec![("member.example".into(), vec![address])],
        allowed_server: Some(address),
        root_pem: ca_cert.pem(),
    });
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let plan = host
        .plan(vec![
            watane_host::Source::Folder(fixture("followed-reader-holder")),
            watane_host::Source::Folder(fixture("followed-reader-bystand")),
        ])
        .unwrap();
    let installed = runtime
        .block_on(host.install(plan, watane_host::Requester::App))
        .unwrap();
    let holder = installed
        .iter()
        .find(|m| m.slug.as_str() == "followed-reader-holder")
        .unwrap()
        .local
        .clone();
    let bystander = installed
        .iter()
        .find(|m| m.slug.as_str() == "followed-reader-bystand")
        .unwrap()
        .local
        .clone();
    let call = |local: &LocalName, key: &str, path: &str| {
        host.call(
            &Caller::Page,
            local,
            "api.read",
            json!({"key":key,"path":path}),
        )
    };
    assert!(
        call(&holder, "unknown", "hello.txt")
            .unwrap()
            .as_str()
            .unwrap()
            .contains("not-eligible")
    );
    assert_eq!(
        call(&bystander, "member", "hello.txt").unwrap(),
        json!("no-read")
    );
    assert!(
        call(&holder, "member", "../private")
            .unwrap()
            .as_str()
            .unwrap()
            .contains("invalid-path")
    );
    assert_eq!(connections.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(
        call(&holder, "member", "hello.txt").unwrap(),
        json!("200:Hi")
    );
    server.join().unwrap();
    assert_eq!(connections.load(std::sync::atomic::Ordering::SeqCst), 1);
    host.revoke(&holder, &Grant::FollowedRead).unwrap();
    assert_eq!(
        call(&holder, "member", "hello.txt").unwrap_err().code,
        CallCode::NotGranted
    );
    assert_eq!(connections.load(std::sync::atomic::Ordering::SeqCst), 1);
}
