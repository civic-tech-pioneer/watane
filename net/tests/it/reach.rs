//! Stage N4, part 2: reaching machines (S11, TECHNICAL 5.10). Machines find
//! each other by the addresses they stored, and past that only by what the
//! participant chose: a relay of her own. Nothing here reaches the internet,
//! and no endpoint has mDNS or the DHT on.
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::support;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use support::*;
use watane_net::{Event, Limits, NetError, NodeKey, Options, Role};

/// Short deadlines, so that a machine that cannot be reached is known fast.
fn quick() -> Limits {
    Limits {
        deadline: Duration::from_secs(1),
        connect_timeout: Duration::from_secs(1),
        ..Limits::default()
    }
}

/// Stop the node and give back its home, to open it again.
fn closed(node: Node) -> (tempfile::TempDir, std::sync::Arc<MemHoldings>, NodeKey) {
    let Node {
        dir,
        net,
        key,
        holdings,
    } = node;
    net.close();
    (dir, holdings, key)
}

fn reopened(
    home: (tempfile::TempDir, std::sync::Arc<MemHoldings>, NodeKey),
    options: Options,
) -> Node {
    let (dir, holdings, key) = home;
    let net = open_on(&dir.path().join("net"), Arc::clone(&holdings), options);
    assert_eq!(net.node_key(), key);
    Node {
        dir,
        net,
        key,
        holdings,
    }
}

fn peer_up(events: &Receiver<Event>, peer: NodeKey, secs: u64) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        match events.recv_timeout(left) {
            Ok(Event::PeerUp(k)) if k == peer => return true,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
    false
}

fn book(node: &Node) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(node.dir.path().join("net/book.json")).unwrap()).unwrap()
}

/// AC4: the address that worked is stored in `book.json`, and a reopened node
/// redials its paired machine with no `add_addrs`.
/// Requirements: NET-F-27.
#[test]
fn ac4_a_reopened_node_redials_a_machine_from_its_book() {
    let a = node(MemHoldings::custom(Default::default(), None, true), None);
    let b = node(MemHoldings::empty(), None);
    pair_into(&a, &b, Role::Full);
    let b_addr = b.net.addrs()[0].to_string();
    let stored = |n: &Node, of: &NodeKey| book(n)["addrs"][of.to_string()].clone();
    assert!(wait_for(5, || stored(&a, &b.key) == serde_json::json!([b_addr])));
    // the other machine is only ever stored under its own key, newest first, at most 4
    assert!(
        book(&a)["addrs"]
            .as_object()
            .unwrap()
            .keys()
            .all(|k| *k == b.key.to_string())
    );

    // a is closed and opened again on a new port; b stays where it was
    let b_events = b.net.events();
    let events = {
        let home = closed(a);
        let a = reopened(home, options(None));
        let events = a.net.events();
        (a, events)
    };
    let (a, events) = events;
    // Either side's PeerUp shows the redial: b cannot know a's new port. a's own can come before
    // `events()` subscribes, as the open dials at once; b's is lost when b keeps its old link.
    assert!(
        peer_up(&events, b.key, 10) || peer_up(&b_events, a.key, 1),
        "no PeerUp from the stored address"
    );
    a.net.hello(&b.key).unwrap();
}

/// S11: Alice's laptop and a second machine, each on another network now,
/// connect through the relay of her server, once she chose it.
/// Requirements: NET-F-28.
#[test]
fn s11_machines_on_different_networks_connect_through_the_servers_relay() {
    let laptop = node(
        MemHoldings::custom(Default::default(), None, true),
        Some(quick()),
    );
    let second = node(MemHoldings::empty(), Some(quick()));
    let server_options = || Options {
        relay_server: Some(lo()),
        ..options(Some(quick()))
    };
    let server = {
        let dir = tempfile::tempdir().unwrap();
        let holdings = MemHoldings::empty();
        let net = open_on(
            &dir.path().join("net"),
            Arc::clone(&holdings),
            server_options(),
        );
        let key = net.node_key();
        Node {
            dir,
            net,
            key,
            holdings,
        }
    };
    pair_into(&laptop, &second, Role::Full);
    pair_into(&laptop, &server, Role::Full);

    // The machines have moved to different networks. Keep a known but dead
    // address for each peer so the keeper still reports Unreachable. An
    // ephemeral port can be reused on reopen, making an old address work by
    // chance, so hold the dead port ourselves until the test ends.
    let homes = (closed(laptop), closed(second), closed(server));
    let dead_port = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let dead_addr = dead_port.local_addr().unwrap().to_string();
    for (dir, _, _) in [&homes.0, &homes.1, &homes.2] {
        let path = dir.path().join("net/book.json");
        let mut book: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let addrs = book["addrs"].as_object_mut().unwrap();
        assert!(!addrs.is_empty(), "saved peer addresses missing: {path:?}");
        for peer_addrs in addrs.values_mut() {
            *peer_addrs = serde_json::json!([dead_addr]);
        }
        std::fs::write(path, serde_json::to_vec(&book).unwrap()).unwrap();
    }
    // Keep the laptop off until its event receiver is subscribed. Opening it
    // on starts the keeper immediately, which may report the failed redial
    // before `events()` can subscribe (especially while the other two reopen).
    let laptop = reopened(
        homes.0,
        Options {
            on: false,
            ..options(Some(quick()))
        },
    );
    let second = reopened(homes.1, options(Some(quick())));
    let server = reopened(homes.2, server_options());
    let server_net = server.net.clone();
    let (laptop_events, second_events) = (laptop.net.events(), second.net.events());
    laptop.net.set_options(options(Some(quick()))).unwrap();

    // the server runs a relay for her machines
    let relay = server_net.relay_url().expect("the relay runs while on");
    assert_eq!(relay.scheme(), "http");
    assert!(relay.as_str().starts_with("http://127.0.0.1:"));
    assert_ne!(relay.port(), Some(0));

    // no relay, no DHT: the laptop cannot reach the second machine, and says what to choose
    let started = Instant::now();
    match laptop.net.hello(&second.key) {
        Err(NetError::Unreachable { node, cause }) => {
            assert_eq!(node, second.key);
            assert!(
                cause.contains("choose a relay or turn on the DHT"),
                "{cause}"
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(started.elapsed() < Duration::from_secs(5));
    let told = (|| {
        let end = Instant::now() + Duration::from_secs(5);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match laptop_events.recv_timeout(left) {
                Ok(Event::Unreachable { node, cause }) if node == second.key => return Some(cause),
                Ok(_) => {}
                Err(_) => return None,
            }
        }
        None
    })();
    let cause = told.expect("an Event::Unreachable within 5 s");
    assert!(
        cause.contains("choose a relay or turn on the DHT"),
        "{cause}"
    );
    assert!(cause.contains(&second.key.short()), "{cause}");
    // once, not at every redial (the keeper redials within this time)
    let end = Instant::now() + Duration::from_millis(2500);
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        if let Ok(Event::Unreachable { node, cause }) = laptop_events.recv_timeout(left) {
            assert_ne!(node, second.key, "told again: {cause}");
        }
    }

    // she adds the server's relay on both machines
    let with_relay = |limits| Options {
        relays: vec![relay.clone()],
        ..options(Some(limits))
    };
    laptop.net.set_options(with_relay(quick())).unwrap();
    second.net.set_options(with_relay(quick())).unwrap();
    assert!(peer_up(&laptop_events, second.key, 10), "laptop: no PeerUp");
    assert!(peer_up(&second_events, laptop.key, 10), "second: no PeerUp");
    laptop.net.hello(&second.key).unwrap();
    second.net.hello(&laptop.key).unwrap();

    // the relay is for her machines only: a stranger that chose the same
    // relay is not let in, so it cannot reach the second machine through it
    let stranger = node(MemHoldings::empty(), Some(quick()));
    stranger
        .net
        .set_options(Options {
            relays: vec![relay.clone()],
            ..options(Some(quick()))
        })
        .unwrap();
    assert!(matches!(
        stranger.net.hello(&second.key),
        Err(NetError::Unreachable { .. })
    ));

    // the switches are in the book
    assert_eq!(book(&laptop)["relays"], serde_json::json!([relay.as_str()]));
    assert_eq!(book(&laptop)["dht"], false);
    assert_eq!(book(&laptop)["on"], true);

    // AC6: the relay stops when net turns off
    let at = std::net::SocketAddr::from(([127, 0, 0, 1], relay.port().unwrap()));
    let listens = || std::net::TcpStream::connect_timeout(&at, Duration::from_secs(1)).is_ok();
    assert!(listens());
    server_net.set_options(Options::default()).unwrap();
    assert!(server_net.relay_url().is_none());
    assert!(wait_for(2, || !listens()), "the relay still listens");
}

/// AC5: the anchor passes on where it knows the others are, so two machines
/// it paired connect with no `add_addrs` between them.
/// Requirements: NET-F-27.
#[test]
fn ac5_machines_learn_each_others_addresses_from_a_devices_answer() {
    let anchor = node(MemHoldings::custom(Default::default(), None, true), None);
    let (b, c) = (
        node(MemHoldings::empty(), None),
        node(MemHoldings::empty(), None),
    );
    pair_into(&anchor, &b, Role::Full);
    // C can learn B's address and connect during join, before pair_into returns.
    let events = b.net.events();
    pair_into(&anchor, &c, Role::Full);
    // a new list: the anchor tells b, which asks for it and is told where c is
    anchor.net.set_role(&c.key, Role::Light).unwrap();
    assert!(
        peer_up(&events, c.key, 10),
        "b did not reach c by the address the anchor passed on"
    );
    b.net.hello(&c.key).unwrap();
}

/// A machine whose list is older than the caller's passes on no address: the
/// anchor that removed a machine is not told where the removed one is by an
/// honest machine that has not pulled the new list yet, and drops nobody.
#[test]
fn a_callee_with_an_older_list_passes_on_no_address() {
    let anchor = node(MemHoldings::custom(Default::default(), None, true), None);
    let (b, c) = (
        node(MemHoldings::empty(), None),
        node(MemHoldings::empty(), None),
    );
    pair_into(&anchor, &b, Role::Full);
    // Observe the link even when C's post-join pull starts it immediately.
    let b_events = b.net.events();
    pair_into(&anchor, &c, Role::Full);
    anchor.net.set_role(&c.key, Role::Light).unwrap();
    assert!(peer_up(&b_events, c.key, 10), "b knows where c is");
    let events = anchor.net.events();
    let seq = anchor.net.remove_device(&c.key).unwrap().seq;
    assert!(wait_for(5, || b
        .net
        .devices()
        .is_some_and(|l| l.seq == seq)));
    while let Ok(event) = events.recv_timeout(Duration::from_millis(500)) {
        assert!(
            !matches!(&event, Event::Refused { node, .. } if *node == b.key),
            "{event:?}"
        );
    }
    anchor.net.hello(&b.key).unwrap();
}

/// AC1: twenty rebuilds in a row return Ok; a machine paired afterwards
/// gets an answer (the blob store closes before each reopen). A peer holding
/// a's dead old address is not covered here; that stale-address gap is #380.
#[test]
fn ac1_twenty_rebuilds_in_a_row_succeed_and_the_node_still_answers() {
    let a = node(
        MemHoldings::custom(Default::default(), None, true),
        Some(quick()),
    );
    let lists = [
        vec!["http://127.0.0.1:1/".parse().unwrap()],
        vec!["http://127.0.0.1:2/".parse().unwrap()],
    ];
    for i in 0..20 {
        a.net
            .set_options(Options {
                relays: lists[i % 2].clone(),
                ..options(Some(quick()))
            })
            .unwrap_or_else(|e| panic!("rebuild {i}: {e:?}"));
    }
    // Pair after the rebuilds so b knows only a's current address. Pairing
    // before them leaves a stale first address; iroh may race that path
    // against the new one (#380), which is outside this rebuild guard.
    let b = node(MemHoldings::empty(), Some(quick()));
    pair_into(&a, &b, Role::Full);
    b.net.hello(&a.key).unwrap();
}

/// AC2: `close()` then `Net::open` on the same folder at once opens, ten times.
#[test]
fn ac2_close_then_open_on_the_same_folder_at_once_ten_times() {
    let mut home = closed(node(MemHoldings::empty(), None));
    for _ in 0..10 {
        home = closed(reopened(home, options(None)));
    }
}

/// NET-F-27: a stale address may now belong to another node. The remaining
/// known address must still reach the intended machine.
#[ignore = "iroh 1.4.1 sends the first packet to every stored path and has no API to drop one; the squatter can answer first; #380; 2026-12-04"]
#[test]
fn a_stale_address_taken_by_another_node_does_not_stop_the_dial() {
    let a = node(
        MemHoldings::custom(Default::default(), None, true),
        Some(Limits::default()),
    );
    let b = node(MemHoldings::empty(), Some(Limits::default()));
    pair_into(&a, &b, Role::Full);
    let old = a.net.addrs()[0];
    a.net
        .set_options(Options {
            relays: vec!["http://127.0.0.1:1/".parse().unwrap()],
            ..options(Some(Limits::default()))
        })
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let other = open_on(
        &dir.path().join("net"),
        MemHoldings::empty(),
        Options {
            bind: Some(old),
            ..options(Some(Limits::default()))
        },
    );
    assert_eq!(other.addrs()[0], old);
    b.net.add_addrs(&a.key, &a.net.addrs());
    b.net.hello(&a.key).unwrap();
}

/// The node `relay_server` makes: one of her machines that runs a relay.
fn server_node(options: Options) -> Node {
    let dir = tempfile::tempdir().unwrap();
    let holdings = MemHoldings::empty();
    let net = open_on(&dir.path().join("net"), Arc::clone(&holdings), options);
    let key = net.node_key();
    Node {
        dir,
        net,
        key,
        holdings,
    }
}

/// Another node on `addr`: what a machine's old address can be now.
fn squatter(addr: std::net::SocketAddr) -> (tempfile::TempDir, watane_net::Net, Receiver<Event>) {
    // The machine that left `addr` closes its endpoint within a bound and the
    // rest ends on its runtime (`apply`), so the port can still be held for a
    // moment: binding at once failed "Failed to bind sockets" on Windows (#548).
    assert!(
        wait_for(10, || std::net::UdpSocket::bind(addr).is_ok()),
        "{addr} stays bound"
    );
    let dir = tempfile::tempdir().unwrap();
    let net = open_on(
        &dir.path().join("net"),
        MemHoldings::empty(),
        Options {
            bind: Some(addr),
            ..options(Some(quick()))
        },
    );
    assert_eq!(net.addrs()[0], addr);
    let events = net.events();
    (dir, net, events)
}

/// A rebuild must release the old socket even when iroh's endpoint close
/// outlasts CLOSE_WAIT (a relay endpoint closes in about 1 s).
#[test]
fn a_rebuild_frees_the_old_address() {
    let a = node(MemHoldings::empty(), Some(quick()));
    a.net
        .set_options(Options {
            relays: vec!["http://127.0.0.1:1/".parse().unwrap()],
            ..options(Some(quick()))
        })
        .unwrap();
    let old = a.net.addrs()[0];
    a.net
        .set_options(Options {
            relays: vec!["http://127.0.0.1:2/".parse().unwrap()],
            ..options(Some(quick()))
        })
        .unwrap();
    std::net::UdpSocket::bind(old).expect("old address still bound after set_options");
}

/// AC2 (#380): when every known direct address of a machine is answered by
/// another node and there is no relay and no DHT, the dial says what 5.10
/// says, with the machine's short key, not the handshake's text.
/// Requirements: NET-F-27, NET-F-28.
#[test]
fn ac2_every_known_address_answered_by_another_node_gives_the_advice() {
    let a = node(
        MemHoldings::custom(Default::default(), None, true),
        Some(quick()),
    );
    let b = node(MemHoldings::empty(), Some(quick()));
    pair_into(&a, &b, Role::Full);
    let old = a.net.addrs()[0];
    let (_home, _, key) = closed(a);
    let other = squatter(old);
    let started = Instant::now();
    let error = b.net.hello(&key).unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(matches!(&error, NetError::Unreachable { node, .. } if *node == key));
    let text = error.to_string();
    assert!(text.contains(&key.short()), "{text}");
    assert!(
        text.contains("did not answer at its 1 known address; choose a relay or turn on the DHT"),
        "{text}"
    );
    assert!(!text.contains("cert") && !text.contains("TLS"), "{text}");
    drop(other);
}

/// AC3 (#380): the node that answers at the stale address is never kept: no
/// `PeerUp` of it, and the book of the dialled machine does not list the
/// stale address first once the dial reached the machine.
/// Requirements: NET-F-27 (spec TECHNICAL 6: the caller's identity comes from the transport).
#[test]
fn ac3_the_node_at_the_stale_address_is_never_kept_or_stored_as_the_machine() {
    let a = node(
        MemHoldings::custom(Default::default(), None, true),
        Some(quick()),
    );
    let b = node(MemHoldings::empty(), Some(quick()));
    pair_into(&a, &b, Role::Full);
    let b_home = closed(b);
    // Model a saved address that now belongs to another node. The squatter
    // owns its socket from the start, so no unrelated test can take a port
    // between a's release and the squatter's bind (#672).
    let other = node(MemHoldings::empty(), Some(quick()));
    let other_events = other.net.events();
    let old = other.net.addrs()[0];
    let mut saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(b_home.0.path().join("net/book.json")).unwrap())
            .unwrap();
    saved["addrs"][a.key.to_string()] = serde_json::json!([old.to_string()]);
    std::fs::write(
        b_home.0.path().join("net/book.json"),
        serde_json::to_vec(&saved).unwrap(),
    )
    .unwrap();
    let b = reopened(b_home, options(Some(quick())));
    assert_eq!(
        book(&b)["addrs"][a.key.to_string()][0],
        serde_json::json!(old.to_string()),
        "b must start with a's stale address"
    );
    let events = b.net.events();
    b.net.add_addrs(&a.key, &a.net.addrs());
    // which answer comes first is iroh's race (#380): either the dial reaches a
    // or it fails as unreachable; the squatter is neither way taken for a
    let reached = match b.net.hello(&a.key) {
        Ok(_) => true,
        // A dial that lost time to the squatter and ran out its one-second
        // deadline after the connection was made ends `Timeout`, not
        // `Unreachable`: the same race, one step later.
        Err(NetError::Unreachable { node, .. } | NetError::Timeout { node }) => {
            assert_eq!(node, a.key);
            false
        }
        Err(other) => panic!("{other:?}"),
    };
    let new = a.net.addrs()[0];
    assert_ne!(new, old);
    let stored = |n: &Node, of: &NodeKey| book(n)["addrs"][of.to_string()].clone();
    if reached {
        assert!(
            wait_for(5, || stored(&b, &a.key)[0]
                == serde_json::json!(new.to_string())),
            "the book of b: {}",
            stored(&b, &a.key)
        );
        assert_ne!(stored(&b, &a.key)[0], serde_json::json!(old.to_string()));
    }
    // only a is ever stored, and the squatter is never a peer of b
    assert!(
        book(&b)["addrs"]
            .as_object()
            .unwrap()
            .keys()
            .all(|k| *k == a.key.to_string())
    );
    let end = Instant::now() + Duration::from_millis(1500);
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        if let Ok(event) = events.recv_timeout(left) {
            assert!(
                !matches!(&event, Event::PeerUp(k) if *k == other.key),
                "{event:?}"
            );
        }
    }
    while let Ok(event) = other_events.try_recv() {
        assert!(
            !matches!(&event, Event::PeerUp(k) if *k == b.key),
            "{event:?}"
        );
    }
}

/// AC4 (#380, R3.1 of PR 375): a machine that moved, whose old address another
/// node answers now and that is reached only through a relay both share: the
/// first `hello` goes through the relay.
/// Requirements: NET-F-27, NET-F-28.
#[ignore = "iroh 1.4.1 sends the first packet to every stored path and has no API to drop one; the squatter can answer first; #380; 2026-12-04"]
#[test]
fn ac4_a_moved_machine_is_reached_through_the_relay_though_its_old_address_is_taken() {
    let laptop = node(
        MemHoldings::custom(Default::default(), None, true),
        Some(quick()),
    );
    let second = node(MemHoldings::empty(), Some(quick()));
    let server_options = || Options {
        relay_server: Some(lo()),
        ..options(Some(quick()))
    };
    let server = server_node(server_options());
    pair_into(&laptop, &second, Role::Full);
    pair_into(&laptop, &server, Role::Full);
    let old = second.net.addrs()[0];
    let homes = (closed(laptop), closed(second), closed(server));
    let other = squatter(old);
    let server = reopened(homes.2, server_options());
    let relay = server.net.relay_url().unwrap();
    let with_relay = || Options {
        relays: vec![relay.clone()],
        ..options(Some(quick()))
    };
    let laptop = reopened(homes.0, with_relay());
    let second = reopened(homes.1, with_relay());
    assert_ne!(second.net.addrs()[0], old);
    let laptop_events = laptop.net.events();
    let started = Instant::now();
    laptop.net.hello(&second.key).unwrap();
    assert!(started.elapsed() < quick().deadline * 2);
    // the node at the old address is never taken for the machine
    while let Ok(event) = laptop_events.try_recv() {
        assert!(
            !matches!(&event, Event::PeerUp(k) if *k == other.1.node_key()),
            "{event:?}"
        );
    }
}

/// Forget every address a closed home stored.
fn forget_addrs(home: &(tempfile::TempDir, Arc<MemHoldings>, NodeKey)) {
    let path = home.0.path().join("net/book.json");
    let mut book: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    book["addrs"] = serde_json::json!({});
    std::fs::write(path, serde_json::to_vec(&book).unwrap()).unwrap();
}

/// Two machines of one list, a third runs the relay: all three come back on
/// new ports and the two know no address of each other (the laptop still
/// holds the second's old one when `old_reused`, and another node answers
/// there now). Both choose the relay.
fn two_machines_meet_at_the_relay(old_reused: bool) {
    let laptop = node(
        MemHoldings::custom(Default::default(), None, true),
        Some(quick()),
    );
    let second = node(MemHoldings::empty(), Some(quick()));
    let server_options = || Options {
        relay_server: Some(lo()),
        ..options(Some(quick()))
    };
    let server = server_node(server_options());
    pair_into(&laptop, &second, Role::Full);
    pair_into(&laptop, &server, Role::Full);
    let old = second.net.addrs()[0];
    let homes = (closed(laptop), closed(second), closed(server));
    forget_addrs(&homes.1);
    forget_addrs(&homes.2);
    let other = if old_reused {
        Some(squatter(old))
    } else {
        forget_addrs(&homes.0);
        None
    };
    let server = reopened(homes.2, server_options());
    let relay = server.net.relay_url().unwrap();
    let with_relay = || Options {
        relays: vec![relay.clone()],
        ..options(Some(quick()))
    };
    let laptop = reopened(homes.0, with_relay());
    let laptop_events = laptop.net.events();
    let second = reopened(homes.1, with_relay());
    let second_events = second.net.events();
    assert!(
        peer_up(&laptop_events, second.key, 15) || peer_up(&second_events, laptop.key, 1),
        "no PeerUp through the relay"
    );
    laptop.net.hello(&second.key).unwrap();
    second.net.hello(&laptop.key).unwrap();
    drop(other);
}

/// AC5 (#381): two machines that know no direct address of each other and
/// share a relay meet there (5.10: "two machines that share a relay meet there").
/// Requirements: NET-F-28.
#[test]
fn ac5_two_machines_that_know_no_address_of_each_other_meet_at_the_relay() {
    two_machines_meet_at_the_relay(false);
}

/// AC5 (#381), with the second machine's old address held by another node.
/// Requirements: NET-F-28.
#[test]
fn ac5_the_same_with_the_old_address_reused_by_another_node() {
    two_machines_meet_at_the_relay(true);
}

/// AC6 (#381): the machine that runs the relay and chose none says "choose a
/// relay", and that is true: its own relay in its `relays` is the fix.
/// Requirements: NET-F-28.
#[test]
fn ac6_the_relay_machines_own_advice_to_choose_a_relay_is_true() {
    let laptop = node(
        MemHoldings::custom(Default::default(), None, true),
        Some(quick()),
    );
    let second = node(MemHoldings::empty(), Some(quick()));
    let server_options = || Options {
        relay_server: Some(lo()),
        ..options(Some(quick()))
    };
    let server = server_node(server_options());
    pair_into(&laptop, &second, Role::Full);
    pair_into(&laptop, &server, Role::Full);
    let homes = (closed(laptop), closed(second), closed(server));
    forget_addrs(&homes.1);
    forget_addrs(&homes.2);
    let server = reopened(homes.2, server_options());
    let relay = server.net.relay_url().unwrap();
    let with_relay = || Options {
        relays: vec![relay.clone()],
        ..options(Some(quick()))
    };
    let _laptop = reopened(homes.0, with_relay());
    let second = reopened(homes.1, with_relay());
    match server.net.hello(&second.key) {
        Err(NetError::Unreachable { node, cause }) => {
            assert_eq!(node, second.key);
            assert_eq!(cause, "no direct path; choose a relay or turn on the DHT");
        }
        other => panic!("{other:?}"),
    }
    // the advice is the fix: its own relay, chosen like another
    server
        .net
        .set_options(Options {
            relays: vec![relay.clone()],
            ..server_options()
        })
        .unwrap();
    // its own endpoint takes a moment to reach its own relay
    let mut last = None;
    assert!(
        wait_for(10, || {
            last = server.net.hello(&second.key).err();
            last.is_none()
        }),
        "{last:?}"
    );
}
