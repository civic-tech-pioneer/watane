//! S322: what a dial that went past a stale address leaves behind: no second
//! endpoint, no connection outside the node's own, the relay slot with the
//! main endpoint (TECHNICAL 5.10, NET-F-3, NET-F-27).
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::support::*;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use watane_net::{Limits, Options, Role};

fn quick() -> Limits {
    Limits {
        deadline: Duration::from_secs(1),
        connect_timeout: Duration::from_secs(1),
        ..Limits::default()
    }
}

/// AC7: `b` dials `a`, which accepts and never answers, past an address that
/// another node holds. When net turns off, or is rebuilt, no connection under
/// `b`'s key is left open at `a`.
fn nothing_outlives(rebuild: bool) {
    let a = node(
        MemHoldings::custom(Default::default(), None, true),
        Some(quick()),
    );
    let b = node(MemHoldings::empty(), Some(quick()));
    pair_into(&a, &b, Role::Full);
    let old = a.net.addrs()[0];
    let seed: [u8; 32] = std::fs::read(a.dir.path().join("net/node.key"))
        .unwrap()
        .try_into()
        .unwrap();
    let Node {
        dir: _a_dir,
        net: a_net,
        ..
    } = a;
    a_net.close();
    // another node holds a's old address
    let other_dir = tempfile::tempdir().unwrap();
    let other = open_on(
        &other_dir.path().join("net"),
        MemHoldings::empty(),
        Options {
            bind: Some(old),
            ..options(Some(quick()))
        },
    );
    assert_eq!(other.addrs()[0], old);
    // a, at a new address, takes each connection and never answers
    let rt = runtime();
    let held: Arc<Mutex<Vec<iroh::endpoint::Connection>>> = Arc::default();
    let (ep, real) = rt.block_on(async {
        let ep = builder(seed)
            .alpns(vec![b"watane/1".to_vec()])
            .bind()
            .await
            .unwrap();
        let addr = ep.bound_sockets()[0];
        let (held, accept) = (Arc::clone(&held), ep.clone());
        tokio::spawn(async move {
            while let Some(incoming) = accept.accept().await {
                let held = Arc::clone(&held);
                tokio::spawn(async move {
                    let Ok(c) = incoming.await else { return };
                    held.lock().unwrap().push(c.clone());
                    let mut streams = Vec::new();
                    while let Ok(s) = c.accept_bi().await {
                        streams.push(s);
                    }
                });
            }
        });
        (ep, addr)
    });
    b.net.add_addrs(&node_key_of_seed(seed), &[real]);
    b.net.hello(&node_key_of_seed(seed)).unwrap_err();
    let live = || {
        held.lock()
            .unwrap()
            .iter()
            .filter(|c| c.close_reason().is_none())
            .count()
    };
    if rebuild {
        b.net.set_options(Options::default()).unwrap();
    } else {
        b.net.close();
    }
    assert!(
        wait_for(5, || live() == 0),
        "{} connections under b's key are still open",
        live()
    );
    rt.block_on(ep.close());
    drop(other);
}

/// AC7: net turned off closes every connection the dial made.
/// Requirements: NET-F-3.
#[test]
fn ac7_net_off_closes_every_connection_of_a_dial_past_a_stale_address() {
    nothing_outlives(false);
}

/// AC7: a rebuild (`set_options`) closes them too.
/// Requirements: NET-F-3.
#[test]
fn ac7_a_rebuild_closes_every_connection_of_a_dial_past_a_stale_address() {
    nothing_outlives(true);
}

/// AC8 (S317's `adv_s317` scenario, F2.1; the flake #379): `b`'s dial past the
/// stale address of `a` leaves the relay slot of `b`'s key with `b`'s one
/// endpoint, so a third party that reaches `b` through the relay only gets a
/// connection. It waits on `b`'s link to `a`, not on a fixed time.
/// Requirements: NET-F-27, NET-F-28.
#[test]
fn ac8_a_dial_past_a_stale_address_leaves_the_relay_slot_to_the_main_endpoint() {
    let a = node(
        MemHoldings::custom(Default::default(), None, true),
        Some(quick()),
    );
    // b's key below a's: when both dial at once, b's connection is kept
    let b = loop {
        let b = node(MemHoldings::empty(), Some(quick()));
        if b.key < a.key {
            break b;
        }
    };
    let c = node(MemHoldings::empty(), Some(quick()));
    let server_options = || Options {
        relay_server: Some(lo()),
        ..options(Some(quick()))
    };
    let server_dir = tempfile::tempdir().unwrap();
    let server = open_on(
        &server_dir.path().join("net"),
        MemHoldings::empty(),
        server_options(),
    );
    let server_node = Node {
        dir: server_dir,
        key: server.node_key(),
        net: server,
        holdings: MemHoldings::empty(),
    };
    pair_into(&a, &server_node, Role::Full);
    pair_into(&a, &b, Role::Full);
    pair_into(&a, &c, Role::Full);
    let relay = server_node.net.relay_url().unwrap();
    let with_relay = || Options {
        relays: vec![relay.clone()],
        ..options(Some(quick()))
    };
    let c_seed: [u8; 32] = std::fs::read(c.dir.path().join("net/node.key"))
        .unwrap()
        .try_into()
        .unwrap();
    c.net.close();
    let Node {
        dir: b_dir,
        net: b_net,
        key: b_key,
        holdings: b_holdings,
    } = b;
    b_net.close();
    // a moves and chooses the relay; another node takes a's old address, which b holds
    let old = a.net.addrs()[0];
    a.net.set_options(with_relay()).unwrap();
    let other_dir = tempfile::tempdir().unwrap();
    let other = open_on(
        &other_dir.path().join("net"),
        MemHoldings::empty(),
        Options {
            bind: Some(old),
            ..options(Some(quick()))
        },
    );
    assert_eq!(other.addrs()[0], old);
    // b comes back with the relay; its keeper dials a
    let b_net = open_on(
        &b_dir.path().join("net"),
        Arc::clone(&b_holdings),
        with_relay(),
    );
    let events = b_net.events();
    let up = {
        let end = std::time::Instant::now() + Duration::from_secs(20);
        let mut up = false;
        while let Some(left) = end.checked_duration_since(std::time::Instant::now()) {
            match events.recv_timeout(left) {
                Ok(watane_net::Event::PeerUp(k)) if k == a.key => {
                    up = true;
                    break;
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        up
    };
    assert!(up, "b never reached a");
    // c's key, through the relay only: does the handshake reach b's watane/1 endpoint?
    let outcome = runtime().block_on(async {
        let ep = builder(c_seed)
            .relay_mode(iroh::RelayMode::Custom(
                [iroh::RelayUrl::from(relay.clone())].into_iter().collect(),
            ))
            .bind()
            .await
            .unwrap();
        let id = iroh::EndpointId::from_bytes(b_key.as_bytes()).unwrap();
        let addr =
            iroh::EndpointAddr::from_parts(id, [iroh::TransportAddr::Relay(relay.clone().into())]);
        let r = tokio::time::timeout(Duration::from_secs(8), ep.connect(addr, b"watane/1")).await;
        let out = match r {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(e)) => Err(e.to_string()),
            Err(_) => Err("timeout".to_owned()),
        };
        ep.close().await;
        out
    });
    outcome.expect("b cannot be reached through the relay after its dial past the stale address");
    drop((b_net, other));
}
