//! Adversary S317: a kept fallback link takes this node's relay slot.
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use crate::support::*;
use std::sync::Arc;
use std::time::Duration;
use watane_net::{Options, Role};

fn back(dir: &tempfile::TempDir, h: &Arc<MemHoldings>, o: Options) -> watane_net::Net {
    open_on(&dir.path().join("net"), Arc::clone(h), o)
}

fn scenario(fallback: bool) {
    let a = node(MemHoldings::custom(Default::default(), None, true), None);
    // b's key below a's: when both dial at once, b's connection is kept (sync::wins)
    let b = loop {
        let b = node(MemHoldings::empty(), None);
        if b.key < a.key {
            break b;
        }
    };
    let c = node(MemHoldings::empty(), None);
    let server = {
        let dir = tempfile::tempdir().unwrap();
        let holdings = MemHoldings::empty();
        let net = back(
            &dir,
            &holdings,
            Options {
                relay_server: Some(lo()),
                ..options(None)
            },
        );
        let key = net.node_key();
        Node {
            dir,
            net,
            key,
            holdings,
        }
    };
    pair_into(&a, &server, Role::Full);
    pair_into(&a, &b, Role::Full);
    pair_into(&a, &c, Role::Full);
    let relay = server.net.relay_url().unwrap();
    let with_relay = || Options {
        relays: vec![relay.clone()],
        ..options(None)
    };
    let Node {
        dir: c_dir,
        net: c_net,
        ..
    } = c;
    c_net.close();
    let Node {
        dir: b_dir,
        net: b_net,
        key: b_key,
        holdings: b_h,
    } = b;
    b_net.close();
    let mut _other = None;
    let old = a.net.addrs()[0];
    if fallback {
        // a moves and chooses the relay; another node takes a's old address, which b holds
        a.net.set_options(with_relay()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let other = back(
            &dir,
            &MemHoldings::empty(),
            Options {
                bind: Some(old),
                ..options(None)
            },
        );
        assert_eq!(other.addrs()[0], old);
        _other = Some((dir, other));
    } else {
        a.net
            .set_options(Options {
                bind: Some(old),
                ..with_relay()
            })
            .unwrap();
    }
    // b comes back with the relay; its keeper dials a (through the fallback)
    let b_net = back(&b_dir, &b_h, with_relay());
    std::thread::sleep(Duration::from_secs(6));
    // c's key, through the relay only: does the handshake reach b's watane/1 endpoint?
    let seed: [u8; 32] = std::fs::read(c_dir.path().join("net/node.key"))
        .unwrap()
        .try_into()
        .unwrap();
    let outcome = runtime().block_on(async {
        let ep = builder(seed)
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
    outcome.expect("b cannot be reached through the relay while the fallback link is kept");
    drop(b_net);
}

#[test]
fn adv_s317_control_without_fallback() {
    scenario(false);
}
#[test]
fn adv_s317_fallback_link_takes_relay_slot() {
    scenario(true);
}
