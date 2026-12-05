#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::oracle;
use watane_log::{Entry, Error, Log};

const ASKER: &str = "local/signer-holder";
const MESSAGE: &str = "776174616e652f6d6f642d7369676e2f310000136c6f63616c2f7369676e65722d686f6c646572000e6174746974756465732f766f746500000003796573";
const SIGNATURE: &str = "b353eb5916f8cfff29fa0c8035106194995fa34ede47f94cbbc829b1c05fbb75916c2fe1a5a5f7d79bb5bb32c122c7ef078bd88b2a0533fdfe130c142bd08c00";

fn message(asker: &str, purpose: &str, payload: &[u8]) -> Vec<u8> {
    let mut m = b"watane/mod-sign/1\0".to_vec();
    m.extend((asker.len() as u16).to_be_bytes());
    m.extend(asker.as_bytes());
    m.extend((purpose.len() as u16).to_be_bytes());
    m.extend(purpose.as_bytes());
    m.extend((payload.len() as u32).to_be_bytes());
    m.extend(payload);
    m
}
fn me(l: &Log) -> watane_log::PublicKey {
    l.identity().unwrap()
}
fn fresh() -> (oracle::Directory, Log) {
    let d = oracle::directory();
    let l = Log::open(d.path()).unwrap();
    (d, l)
}
fn verifies(public: &[u8; 32], msg: &[u8], sig: &[u8; 64]) -> bool {
    ed25519_compact::PublicKey::new(*public)
        .verify(msg, &ed25519_compact::Signature::new(*sig))
        .is_ok()
}

/// A home whose identity is the RFC 8032 test-1 key.
fn seeded() -> (oracle::Directory, Log) {
    let d = oracle::directory();
    let path = d.path().join("identity.key");
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    #[cfg(unix)]
    std::fs::write(&path, oracle::SEED).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    #[cfg(windows)]
    use std::io::Write;
    #[cfg(windows)]
    watane_log_windows_fs::create_file(&path)
        .unwrap()
        .write_all(&oracle::SEED)
        .unwrap();
    let l = Log::open(d.path()).unwrap();
    (d, l)
}

/// Requirements: LOG-F-22.
#[test]
fn ac1_golden_vector() {
    let (_d, l) = seeded();
    let built = message(ASKER, "attitudes/vote", b"yes");
    assert_eq!(built, oracle::hex(MESSAGE));
    let sig = l
        .sign_mod_message(ASKER, "attitudes/vote", b"yes", &me(&l))
        .unwrap();
    assert_eq!(sig.to_vec(), oracle::hex(SIGNATURE));
    assert!(verifies(&oracle::PUBLIC, &built, &sig));
    let pk = ed25519_dalek::VerifyingKey::from_bytes(&oracle::PUBLIC).unwrap();
    pk.verify_strict(&built, &ed25519_dalek::Signature::from_bytes(&sig))
        .unwrap();
}

/// Requirements: LOG-F-22.
#[test]
fn ac2_not_an_entry_signature() {
    let (_d, l) = fresh();
    let sig = l.sign_mod_message(ASKER, "a", b"yes", &me(&l)).unwrap();
    let author = *me(&l).as_bytes();
    let raw = oracle::cbor::entry(&author, 0, None, 0, "a", b"yes", &sig);
    Entry::decode(&raw).unwrap_err();
    let swapped = {
        let mut m = b"watane/entry/1\0".to_vec();
        m.extend_from_slice(&message(ASKER, "a", b"yes")[b"watane/mod-sign/1\0".len()..]);
        m
    };
    assert!(!verifies(&author, &swapped, &sig));
}

/// Requirements: LOG-F-22.
#[test]
fn ac3_refusals_write_nothing() {
    let (_d, l) = fresh();
    let key = me(&l);
    let other = {
        let (_d2, l2) = fresh();
        me(&l2)
    };
    assert!(matches!(
        l.sign_mod_message(ASKER, "p", b"", &other),
        Err(Error::IdentityChanged)
    ));
    let publisher = oracle::zbase32(&oracle::PUBLIC);
    let good_publisher = format!("{publisher}/reading-list");
    for asker in [
        "signer-holder",
        "local/",
        "/x",
        "local/Bad",
        "local/a--b",
        "local/a-",
        "local/1a",
        "local/use",
        "other/x",
        "local/x/y",
        &format!("{}/x", "y".repeat(52)),
        &format!("local/{}", "a".repeat(41)),
    ] {
        assert!(
            matches!(
                l.sign_mod_message(asker, "p", b"", &key),
                Err(Error::InvalidModSign)
            ),
            "{asker}"
        );
    }
    let long = "a".repeat(65);
    for purpose in ["", &long, "a b", "é", "a:b", "/a", "a/", "a//b", "a\n"] {
        assert!(
            matches!(
                l.sign_mod_message(ASKER, purpose, b"", &key),
                Err(Error::InvalidModSign)
            ),
            "{purpose:?}"
        );
    }
    assert!(matches!(
        l.sign_mod_message(ASKER, "p", &vec![0; 65_537], &key),
        Err(Error::InvalidModSign)
    ));
    assert!(!l.has_signed().unwrap());
    l.sign_mod_message(&good_publisher, &"a".repeat(64), &vec![0; 65_536], &key)
        .unwrap();
    l.sign_mod_message(ASKER, "A.b_c-d/e", b"", &key).unwrap();
}

/// Requirements: LOG-F-22.
#[test]
fn ac3_keyless_unconfirmed_compromised() {
    let d = oracle::directory();
    let keyless = Log::open_keyless(d.path()).unwrap();
    let key = {
        let (_d, l) = fresh();
        me(&l)
    };
    assert!(matches!(
        keyless.sign_mod_message(ASKER, "p", b"", &key),
        Err(Error::NoIdentity)
    ));
    assert!(!keyless.has_signed().unwrap());

    let (_d, source) = fresh();
    source.append("a", b"").unwrap();
    let backup = source.export_identity("pass").unwrap();
    let (_d2, l) = fresh();
    l.restore_identity(&backup, "pass").unwrap();
    assert!(matches!(
        l.sign_mod_message(ASKER, "p", b"", &me(&l)),
        Err(Error::OwnHeadUnconfirmed)
    ));
    assert!(!l.has_signed().unwrap());

    let (_d3, c) = seeded();
    let e = c.append("a", b"").unwrap();
    let other = Entry::decode(&oracle::entry(0, None, 0, "a", b"fork")).unwrap();
    c.ingest(&e.author(), &[other]).unwrap();
    assert!(matches!(
        c.sign_mod_message(ASKER, "p", b"", &me(&c)),
        Err(Error::Compromised(_))
    ));
}

/// Requirements: LOG-F-22.
#[test]
fn p17_marker_survives_reopen() {
    let d = oracle::directory();
    let l = Log::open(d.path()).unwrap();
    let key = me(&l);
    assert!(!l.has_signed().unwrap());
    // control: an unused identity is not refused for being in use. Unix drops it; Windows
    // refuses every drop as Unsupported (no durable directory flush, log/keyless.rs ac4), so
    // there the control is that the refusal is that one and not `IdentityInUse`.
    let (_d2, l2) = fresh();
    assert!(!l2.has_signed().unwrap());
    #[cfg(unix)]
    l2.drop_identity().unwrap();
    #[cfg(windows)]
    assert!(matches!(
        l2.drop_identity(),
        Err(Error::Io { source, .. }) if source.kind() == std::io::ErrorKind::Unsupported
    ));
    l.sign_mod_message(ASKER, "p", b"x", &key).unwrap();
    assert!(l.has_signed().unwrap());
    assert!(l.head(&key).unwrap().is_none());
    assert!(matches!(l.drop_identity(), Err(Error::IdentityInUse(k)) if k == key));
    assert_eq!(l.identity(), Some(key));
    drop(l);
    let l = Log::open(d.path()).unwrap();
    assert_eq!(l.identity(), Some(key));
    assert!(l.has_signed().unwrap());
    let (_s, source) = fresh();
    let backup = source.export_identity("pass").unwrap();
    assert!(matches!(
        l.restore_identity(&backup, "pass"),
        Err(Error::IdentityInUse(k)) if k == key
    ));
    assert!(matches!(l.drop_identity(), Err(Error::IdentityInUse(_))));
    assert_eq!(l.identity(), Some(key));
}

/// Requirements: LOG-F-22.
#[test]
fn ac5_has_signed_with_own_entry() {
    let (_d, l) = fresh();
    assert!(!l.has_signed().unwrap());
    l.append("a", b"").unwrap();
    assert!(l.has_signed().unwrap());
}

/// Requirements: LOG-F-22.
#[test]
fn ac6_error_texts() {
    let (_d, l) = fresh();
    l.append("a", b"").unwrap();
    let e = l.drop_identity().unwrap_err();
    assert!(e.to_string().contains("has signed; it cannot be replaced"));
    assert_eq!(
        Error::OwnHeadUnconfirmed.to_string(),
        "the own channel was restored; confirm its newest head before signing"
    );
}
