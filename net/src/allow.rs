//! Allowances and budgets (TECHNICAL 4.2, 5.4): what each peer may use, and
//! `Gate`, the wrapper every protocol handler sits in. Unknown peers share
//! one pool: connections, streams and a byte bucket.

use crate::key::NodeKey;
use crate::{Class, Core, lock, wire};
use iroh::endpoint::Connection;
use iroh::protocol::{AcceptError, ProtocolHandler};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(100);

/// Does a peer of this class have any allowance for the protocol? An
/// unknown peer has `watane/1` (its ops are limited in `serve`), and none for
/// iroh-blobs or iroh-gossip or anything else; a trusted peer has all three.
pub(crate) fn allowed(class: Class, alpn: &[u8]) -> bool {
    match class {
        Class::Trusted => true,
        Class::Unknown => alpn == wire::ALPN,
    }
}

struct Conn {
    peer: NodeKey,
    /// UDP bytes in and out already charged.
    charged: u64,
    /// Trusted traffic retains a baseline but uses no unknown allowance.
    unknown: bool,
}

struct State {
    conns: HashMap<usize, Conn>,
    streams: HashMap<NodeKey, usize>,
    /// The byte bucket: it may go into debt, down to one second's worth.
    tokens: f64,
    last: Instant,
}

/// The budget of all unknown peers together.
pub(crate) struct Pool {
    state: Mutex<State>,
}

impl Default for Pool {
    fn default() -> Self {
        Pool {
            state: Mutex::new(State {
                conns: HashMap::new(),
                streams: HashMap::new(),
                tokens: f64::INFINITY,
                last: Instant::now(),
            }),
        }
    }
}

impl State {
    fn refill(&mut self, per_sec: u64) {
        let cap = per_sec as f64;
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f64();
        self.last = now;
        self.tokens = (self.tokens + dt * cap).min(cap);
    }
}

pub(crate) struct ConnGuard {
    pool: Arc<Pool>,
    id: usize,
}
impl Drop for ConnGuard {
    fn drop(&mut self) {
        lock(&self.pool.state).conns.remove(&self.id);
    }
}

pub(crate) struct StreamGuard {
    pool: Arc<Pool>,
    peer: NodeKey,
}
impl Drop for StreamGuard {
    fn drop(&mut self) {
        let mut state = lock(&self.pool.state);
        if let Some(n) = state.streams.get_mut(&self.peer) {
            *n -= 1;
            if *n == 0 {
                state.streams.remove(&self.peer);
            }
        }
    }
}

fn bytes_of(connection: &Connection) -> u64 {
    let stats = connection.stats();
    stats.udp_tx.bytes + stats.udp_rx.bytes
}

impl Pool {
    /// Count a connection of an unknown peer; `None` when it is over a
    /// connection budget. Bytes before now (the handshake) are not charged.
    pub(crate) fn admit(
        self: &Arc<Self>,
        peer: NodeKey,
        connection: &Connection,
        limits: &crate::Limits,
    ) -> Option<ConnGuard> {
        let mut state = lock(&self.state);
        let mine = state
            .conns
            .values()
            .filter(|c| c.unknown && c.peer == peer)
            .count();
        let all_unknown = state.conns.values().filter(|c| c.unknown).count();
        if mine >= limits.unknown_conns_per_peer || all_unknown >= limits.unknown_conns {
            return None;
        }
        let id = connection.stable_id();
        state.conns.insert(
            id,
            Conn {
                peer,
                charged: bytes_of(connection),
                unknown: true,
            },
        );
        Some(ConnGuard {
            pool: Arc::clone(self),
            id,
        })
    }

    /// Keep a trusted connection's baseline current without spending unknown
    /// tokens or occupying an unknown connection slot.
    pub(crate) fn trusted(&self, connection: &Connection) {
        if let Some(conn) = lock(&self.state).conns.get_mut(&connection.stable_id()) {
            conn.charged = bytes_of(connection);
            conn.unknown = false;
        }
    }

    /// Charge what a counted connection moved since the last poll.
    pub(crate) fn poll(&self, connection: &Connection, limits: &crate::Limits) {
        let total = bytes_of(connection);
        let mut state = lock(&self.state);
        let Some(conn) = state.conns.get_mut(&connection.stable_id()) else {
            return;
        };
        let delta = total.saturating_sub(conn.charged);
        conn.charged = total;
        conn.unknown = true;
        state.refill(limits.unknown_bytes_per_sec);
        let floor = -(limits.unknown_bytes_per_sec as f64);
        state.tokens = (state.tokens - delta as f64).max(floor);
    }

    /// The bucket is empty.
    pub(crate) fn over_bytes(&self, limits: &crate::Limits) -> bool {
        let mut state = lock(&self.state);
        state.refill(limits.unknown_bytes_per_sec);
        state.tokens <= 0.0
    }

    /// Count a stream of an unknown peer; `None` when it is over the stream
    /// budget or the byte budget (the caller answers `over_budget`).
    pub(crate) fn stream(
        self: &Arc<Self>,
        peer: NodeKey,
        limits: &crate::Limits,
    ) -> Option<StreamGuard> {
        if self.over_bytes(limits) {
            return None;
        }
        let mut state = lock(&self.state);
        let open = state.streams.entry(peer).or_insert(0);
        if *open >= limits.unknown_streams_per_peer {
            return None;
        }
        *open += 1;
        Some(StreamGuard {
            pool: Arc::clone(self),
            peer,
        })
    }
}

/// The wrapper of a protocol handler: allowance and connection budget
/// before the inner `accept`, and the byte budget while it runs.
pub(crate) struct Gate<P> {
    core: Arc<Core>,
    inner: P,
    alpn: &'static [u8],
}

impl<P> Gate<P> {
    pub(crate) fn new(core: Arc<Core>, inner: P, alpn: &'static [u8]) -> Self {
        Gate { core, inner, alpn }
    }
}

impl<P> std::fmt::Debug for Gate<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Gate")
    }
}

/// Poll the connection's bytes; close it when the budget is spent and the
/// protocol cannot say `over_budget`. Never returns otherwise.
async fn watch(core: &Core, connection: &Connection, close_when_spent: bool) {
    let peer = NodeKey::from_bytes(*connection.remote_id().as_bytes());
    loop {
        tokio::time::sleep(POLL).await;
        if core.class_of(&peer) == Class::Trusted {
            core.pool.trusted(connection);
            continue;
        }
        let limits = core.limits();
        core.pool.poll(connection, &limits);
        if close_when_spent && core.pool.over_bytes(&limits) {
            connection.close(429u32.into(), b"over budget");
            return;
        }
    }
}

impl<P: ProtocolHandler> ProtocolHandler for Gate<P> {
    async fn accept(&self, connection: Connection) -> Result<(), AcceptError> {
        // the key comes from the handshake (NET-F-4)
        let peer = NodeKey::from_bytes(*connection.remote_id().as_bytes());
        self.core.seen(&peer);
        // Register before checking class: a concurrent list update either closes
        // this connection or the fresh check below sees the revocation.
        let id = self
            .core
            .next_connection
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        lock(&self.core.connections)
            .entry(peer)
            .or_default()
            .push((id, connection.clone()));
        let class = self.core.class_of(&peer);
        let cleanup = Arc::clone(&self.core);
        let closing = connection.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = closing.closed() => break,
                    () = tokio::time::sleep(POLL) => {
                        if class == Class::Trusted
                            && (cleanup.class_of(&peer) != Class::Trusted
                                || cleanup.connection_expires_soon(&peer))
                        {
                            closing.close(403u32.into(), b"not allowed");
                            break;
                        }
                    }
                }
            }
            let mut active = lock(&cleanup.connections);
            if let Some(connections) = active.get_mut(&peer) {
                connections.retain(|(other, _)| *other != id);
                if connections.is_empty() {
                    active.remove(&peer);
                }
            }
        });
        if !allowed(class, self.alpn)
            || (class == Class::Trusted
                && self.alpn != wire::ALPN
                && self.core.connection_expires_soon(&peer))
        {
            connection.close(403u32.into(), b"not allowed");
            return Ok(());
        }
        if class == Class::Trusted {
            return self.inner.accept(connection).await;
        }
        let limits = self.core.limits();
        let Some(guard) = self.core.pool.admit(peer, &connection, &limits) else {
            connection.close(429u32.into(), b"over budget");
            return Ok(());
        };
        let can_answer = self.alpn == wire::ALPN;
        let result = tokio::select! {
            r = self.inner.accept(connection.clone()) => r,
            () = watch(&self.core, &connection, !can_answer) => Ok(()),
        };
        if self.core.class_of(&peer) != Class::Trusted {
            self.core.pool.poll(&connection, &self.core.limits());
        }
        drop(guard);
        result
    }

    async fn shutdown(&self) {
        self.inner.shutdown().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lo() -> std::net::SocketAddr {
        "127.0.0.1:0".parse().unwrap()
    }

    fn lo_services() -> crate::reach::Services {
        crate::reach::services(true, &[], false, Some(lo()))
    }
    use crate::{
        BlobId, DeviceList, HeadInfo, Hit, Holdings, Ingested, Net, Options, Query, Role, Why,
    };
    use iroh::protocol::Router;
    use iroh::{EndpointAddr, TransportAddr};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use watane_log::{Entry, PublicKey};

    struct Anchor;
    impl Holdings for Anchor {
        fn is_anchor(&self) -> bool {
            true
        }
        fn heads(&self, _: Option<&[PublicKey]>) -> Vec<(PublicKey, Option<HeadInfo>)> {
            Vec::new()
        }
        fn entries(&self, _: &PublicKey, _: u64, _: usize, _: usize) -> Vec<Entry> {
            Vec::new()
        }
        fn fork(&self, _: &PublicKey) -> Option<(Entry, Entry)> {
            None
        }
        fn blob(&self, _: &BlobId) -> Option<PathBuf> {
            None
        }
        fn wanted_blobs(&self, _: Role) -> Vec<(BlobId, u64)> {
            Vec::new()
        }
        fn ingest(&self, _: &PublicKey, _: Vec<Entry>, _: Why) -> Ingested {
            Ingested::NotWanted
        }
        fn store_blob(&self, _: &BlobId, _: &Path) -> Result<(), String> {
            Ok(())
        }
        fn search(&self, _: &Query) -> Vec<Hit> {
            Vec::new()
        }
    }

    struct Dummy(Arc<AtomicUsize>, Option<Arc<Core>>);
    impl std::fmt::Debug for Dummy {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Dummy")
        }
    }
    impl ProtocolHandler for Dummy {
        async fn accept(&self, connection: Connection) -> Result<(), AcceptError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            if let Some(core) = &self.1 {
                assert!(core.track_gossip_connection(&connection));
            }
            // Gossip's handler also hands the connection to another task and returns.
            Ok(())
        }
    }

    const TEST_ALPN: &[u8] = b"watane/test";

    #[derive(Debug)]
    struct FastReply(Arc<AtomicUsize>);
    impl ProtocolHandler for FastReply {
        async fn accept(&self, connection: Connection) -> Result<(), AcceptError> {
            let (mut send, mut receive) = connection.open_bi().await.unwrap();
            send.write_all(&[7; 4096]).await.unwrap();
            send.finish().unwrap();
            let mut ack = [0];
            receive.read_exact(&mut ack).await.unwrap();
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_fast_unknown_request_is_charged_before_the_gate_returns() {
        let dir = tempfile::tempdir().unwrap();
        let net = Net::open(
            &dir.path().join("net"),
            Arc::new(Anchor),
            Options::default(),
        )
        .unwrap();
        let core = Arc::clone(&net.core);
        let calls = Arc::new(AtomicUsize::new(0));
        let server = crate::endpoint_builder(&[31; 32], Some(lo()), &lo_services())
            .unwrap()
            .bind()
            .await
            .unwrap();
        let addr = EndpointAddr::from_parts(
            server.id(),
            server.bound_sockets().into_iter().map(TransportAddr::Ip),
        );
        let router = Router::builder(server)
            .accept(
                wire::ALPN,
                Gate::new(Arc::clone(&core), FastReply(Arc::clone(&calls)), wire::ALPN),
            )
            .spawn();
        let client = crate::endpoint_builder(&[32; 32], Some(lo()), &lo_services())
            .unwrap()
            .bind()
            .await
            .unwrap();
        let conn = client.connect(addr, wire::ALPN).await.unwrap();
        let (mut send, mut receive) = conn.accept_bi().await.unwrap();
        let reply = receive.read_to_end(4096).await.unwrap();
        assert_eq!(reply.len(), 4096);
        send.write_all(&[1]).await.unwrap();
        send.finish().unwrap();
        tokio::time::timeout(Duration::from_secs(2), async {
            while calls.load(Ordering::SeqCst) == 0 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let spent = core.limits().unknown_bytes_per_sec as f64 - 4096.0;
        tokio::time::timeout(Duration::from_secs(2), async {
            while lock(&core.pool.state).tokens > spent {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the fast unknown request was not charged");
        router.shutdown().await.unwrap();
    }

    /// AC9: an unknown peer is closed before the inner handler of another
    /// protocol is called; a trusted one reaches it.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac9_the_gate_closes_an_unknown_peer_before_the_inner_handler() {
        let dir = tempfile::tempdir().unwrap();
        let net = Net::open(
            &dir.path().join("net"),
            Arc::new(Anchor),
            Options::default(),
        )
        .unwrap();
        let core = Arc::clone(&net.core);
        let trusted_seed = [21u8; 32];
        let trusted = crate::key::public_of(&trusted_seed);
        core.sign_next(|l| {
            l.devices.push((trusted, Role::Light));
            Ok(())
        })
        .unwrap();
        let _: DeviceList = core.devices().unwrap();

        let calls = Arc::new(AtomicUsize::new(0));
        let server = crate::endpoint_builder(&[20u8; 32], Some(lo()), &lo_services())
            .unwrap()
            .bind()
            .await
            .unwrap();
        let addr = EndpointAddr::from_parts(
            server.id(),
            server.bound_sockets().into_iter().map(TransportAddr::Ip),
        );
        let router = Router::builder(server)
            .accept(
                TEST_ALPN,
                Gate::new(
                    Arc::clone(&core),
                    Dummy(Arc::clone(&calls), Some(core)),
                    TEST_ALPN,
                ),
            )
            .spawn();

        for (seed, passes) in [(22u8, false), (21u8, true)] {
            let ep = crate::endpoint_builder(&[seed; 32], Some(lo()), &lo_services())
                .unwrap()
                .bind()
                .await
                .unwrap();
            let conn = ep.connect(addr.clone(), TEST_ALPN).await.unwrap();
            let closed = tokio::time::timeout(Duration::from_millis(500), conn.closed()).await;
            assert_eq!(closed.is_ok(), !passes, "seed {seed}");
            assert_eq!(calls.load(Ordering::SeqCst), usize::from(passes));
            if passes {
                // A new signed list that still names the peer keeps its connection.
                net.set_role(&trusted, Role::Full).unwrap();
                assert!(lock(&net.core.gossip_connections).contains_key(&trusted));
                tokio::time::timeout(Duration::from_millis(250), conn.closed())
                    .await
                    .expect_err("a retained peer keeps its connection");
                net.set_expiry(30).unwrap();
                tokio::time::timeout(Duration::from_millis(250), conn.closed())
                    .await
                    .expect_err("a retained peer keeps its connection");
                net.remove_device(&trusted).unwrap();
                tokio::time::timeout(Duration::from_secs(2), conn.closed())
                    .await
                    .expect("a revoked peer keeps no protocol connection");
            }
        }
        // A replica far from expiry keeps a detached handler's connection.
        // Move its clock after connect so a slow bind cannot eat the test window.
        {
            let mut state = lock(&net.core.state);
            let list = state.list.as_mut().unwrap();
            list.anchor = crate::key::public_of(&[23u8; 32]);
            list.devices.push((trusted, Role::Light));
            list.expires_days = 1;
            list.time = crate::pairing::now_ms();
            state.anchor_seen = 0
        };
        let ep = crate::endpoint_builder(&trusted_seed, Some(lo()), &lo_services())
            .unwrap()
            .bind()
            .await
            .unwrap();
        let conn = ep.connect(addr.clone(), TEST_ALPN).await.unwrap();
        tokio::time::timeout(Duration::from_millis(250), conn.closed())
            .await
            .expect_err("a peer far from expiry keeps its connection");
        assert_eq!(net.class_of(&trusted), Class::Trusted);
        // The replica test list now has only 2.5 seconds left. The gate closes its
        // existing connection before class_of would start returning Unknown.
        lock(&net.core.state).list.as_mut().unwrap().time =
            crate::pairing::now_ms() - 86_400_000 + 2_500;
        tokio::time::timeout(Duration::from_secs(2), conn.closed())
            .await
            .expect("an expiring peer keeps no protocol connection");
        assert_eq!(net.class_of(&trusted), Class::Trusted);
        // A fresh non-watane connection is refused in the final second too.
        lock(&net.core.state).list.as_mut().unwrap().time =
            crate::pairing::now_ms() - 86_400_000 + 800;
        let near = ep.connect(addr, TEST_ALPN).await.unwrap();
        tokio::time::timeout(Duration::from_millis(500), near.closed())
            .await
            .expect("a fresh protocol connection near expiry was kept");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        router.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn adv_s233_a_promoted_then_expired_connection_escapes_the_byte_budget() {
        let dir = tempfile::tempdir().unwrap();
        let net = Net::open(
            &dir.path().join("net"),
            Arc::new(Anchor),
            Options::default(),
        )
        .unwrap();
        let core = Arc::clone(&net.core);
        let server = crate::endpoint_builder(&[41u8; 32], Some(lo()), &lo_services())
            .unwrap()
            .bind()
            .await
            .unwrap();
        let server_key = NodeKey::from_bytes(*server.id().as_bytes());
        let addr = EndpointAddr::from_parts(
            server.id(),
            server.bound_sockets().into_iter().map(TransportAddr::Ip),
        );
        let router = Router::builder(server)
            .accept(TEST_ALPN, Dummy(Arc::new(AtomicUsize::new(0)), None))
            .spawn();
        let client = crate::endpoint_builder(&[42u8; 32], Some(lo()), &lo_services())
            .unwrap()
            .bind()
            .await
            .unwrap();
        let conn = client.connect(addr, TEST_ALPN).await.unwrap();
        let guard = core.pool.admit(server_key, &conn, &core.limits()).unwrap();
        let id = conn.stable_id();
        assert!(lock(&core.pool.state).conns.contains_key(&id));
        let watcher = tokio::spawn({
            let core = Arc::clone(&core);
            let conn = conn.clone();
            async move { watch(&core, &conn, false).await }
        });
        core.sign_next(|list| {
            list.devices.push((server_key, Role::Light));
            Ok(())
        })
        .unwrap();
        {
            let mut state = lock(&core.state);
            let list = state.list.as_mut().unwrap();
            list.anchor = NodeKey::from_bytes([43; 32]);
            list.expires_days = 1;
            state.anchor_seen = 0
        };
        tokio::time::timeout(Duration::from_millis(500), async {
            while lock(&core.pool.state)
                .conns
                .get(&id)
                .is_some_and(|conn| conn.unknown)
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("watcher kept charging trusted bytes");
        assert!(lock(&core.pool.state).conns.contains_key(&id));
        assert_eq!(core.class_of(&server_key), Class::Trusted);
        let limits = core.limits();
        {
            let total = bytes_of(&conn);
            assert!(total >= 100);
            let mut state = lock(&core.state);
            let mut pool = lock(&core.pool.state);
            pool.conns.get_mut(&id).unwrap().charged = total - 100;
            pool.tokens = limits.unknown_bytes_per_sec as f64;
            state.list.as_mut().unwrap().time = crate::pairing::now_ms() - 86_400_000 - 1
        };
        assert_eq!(core.class_of(&server_key), Class::Unknown);
        tokio::time::timeout(Duration::from_millis(500), async {
            loop {
                let spent = {
                    let pool = lock(&core.pool.state);
                    pool.conns.get(&id).is_some_and(|conn| conn.unknown)
                        && pool.tokens < limits.unknown_bytes_per_sec as f64
                };
                if spent {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the expired connection escaped the unknown byte budget");
        watcher.abort();
        drop(guard);
        router.shutdown().await.unwrap();
    }

    #[test]
    fn an_unknown_peer_has_watane_only_a_trusted_one_has_the_other_protocols() {
        for alpn in [wire::ALPN, iroh_blobs::ALPN, iroh_gossip::ALPN] {
            assert!(allowed(Class::Trusted, alpn));
        }
        assert!(allowed(Class::Unknown, wire::ALPN));
        assert!(!allowed(Class::Unknown, iroh_blobs::ALPN));
        assert!(!allowed(Class::Unknown, iroh_gossip::ALPN));
        assert!(!allowed(Class::Unknown, b"something/else"));
    }

    #[test]
    fn the_byte_bucket_goes_into_debt_and_refills() {
        let pool = Arc::new(Pool::default());
        let limits = crate::Limits {
            unknown_bytes_per_sec: 1000,
            ..crate::Limits::default()
        };
        assert!(!pool.over_bytes(&limits));
        {
            let mut state = lock(&pool.state);
            state.refill(1000);
            state.tokens = -1000.0
        };
        assert!(pool.over_bytes(&limits));
        std::thread::sleep(Duration::from_millis(1100));
        assert!(!pool.over_bytes(&limits));
        let peer = NodeKey::from_bytes([1; 32]);
        let one = pool.stream(peer, &limits).unwrap();
        let two = pool.stream(peer, &limits).unwrap();
        assert!(pool.stream(peer, &limits).is_none());
        drop(one);
        assert!(pool.stream(peer, &limits).is_some());
        drop(two);
    }
}
