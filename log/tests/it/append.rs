use crate::oracle;
use watane_log::{Error, Log};
/// Requirements: LOG-F-9, LOG-F-13.
#[test]
fn ac1_appends_and_limits() {
    let dir = oracle::directory();
    let log = Log::open(dir.path()).unwrap();
    let mut prev = None;
    for seq in 0..3 {
        let e = log.append("profile", b"hello").unwrap();
        assert_eq!(e.seq(), seq);
        assert_eq!(e.prev().map(|p| *p.as_bytes()), prev);
        let signed = oracle::cbor::signed(
            e.author().as_bytes(),
            seq,
            prev.as_ref(),
            e.time(),
            e.kind(),
            e.body(),
        );
        let sig =
            ed25519_compact::Signature::from_slice(&e.bytes()[e.bytes().len() - 64..]).unwrap();
        ed25519_compact::PublicKey::from_slice(e.author().as_bytes())
            .unwrap()
            .verify(&signed, &sig)
            .unwrap();
        prev = Some(*blake3::hash(e.bytes()).as_bytes());
    }
    let head = log.head(&log.identity().unwrap()).unwrap();
    for kind in ["a".repeat(33), "Upper".into()] {
        assert!(matches!(log.append(&kind, b""), Err(Error::Kind(_))));
    }
    assert!(matches!(
        log.append("a", &vec![0; 65537]),
        Err(Error::BodyTooLarge(65537))
    ));
    assert_eq!(log.head(&log.identity().unwrap()).unwrap(), head);
}

#[test]
fn no_network_and_no_other_sign_log_f_10_log_f_21() {
    // LOG-F-10 (part), LOG-F-21 (part): a source scan of log/src, not a run with networking cut.
    // It counts `.sign(` calls (exactly 2: the entry signer and the one fixed P17 domain of 4.4) and flags a `pub fn` signer by name; it misses a signer
    // reached through a macro, a re-export or another crate, a `Signer::sign(` path call, and a
    // dependency that signs.
    let mut signs = 0;
    let mut stack = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            for word in [
                "std::net",
                "TcpStream",
                "UdpSocket",
                "tokio",
                "reqwest",
                "hyper",
                "socket2",
                "iroh",
            ] {
                assert!(!source.contains(word), "{} uses {word}", path.display());
            }
            signs += source.matches(".sign(").count();
            if let Some(line) = source.lines().find(|line| {
                line.trim_start().starts_with("pub fn")
                    && line.contains("sign")
                    && !line.contains("fn sign_mod_message(")
                    && !line.contains("fn sign_configuration(")
                    && !line.contains("fn has_signed(")
            }) {
                panic!(
                    "{}: a public signing fn besides append: {line}",
                    path.display()
                );
            }
        }
    }
    assert_eq!(
        signs, 2,
        "log/src must call .sign( for entries and for the P17 domain only"
    );
}
