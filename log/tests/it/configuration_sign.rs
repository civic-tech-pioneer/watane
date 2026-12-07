#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::oracle;
use watane_log::{Entry, Error, Log};

const MESSAGE: &str = "776174616e652f636f6e6669672f310080";
const SIGNATURE: &str = "127b5c26aa5fb26a6065f0fff015c8f45ecd1e6abb6411fbea61de777d93645235ce894e4366d5382819e51b077b21ec810b0e9323490fb5739f6c067d168904";

fn me(l: &Log) -> watane_log::PublicKey {
    l.identity().unwrap()
}
fn fresh() -> (oracle::Directory, Log) {
    let d = oracle::directory();
    let l = Log::open(d.path()).unwrap();
    (d, l)
}
fn seeded() -> (oracle::Directory, Log) {
    let d = oracle::directory();
    let path = d.path().join("identity.key");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(&path, oracle::SEED).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap()
    };
    #[cfg(windows)]
    {
        use std::io::Write;
        watane_log_windows_fs::create_file(&path)
            .unwrap()
            .write_all(&oracle::SEED)
            .unwrap()
    };
    let l = Log::open(d.path()).unwrap();
    (d, l)
}
fn verifies(public: &[u8; 32], msg: &[u8], sig: &[u8; 64]) -> bool {
    ed25519_compact::PublicKey::new(*public)
        .verify(msg, &ed25519_compact::Signature::new(*sig))
        .is_ok()
}

/// Requirements: LOG-F-27.
#[test]
fn ac1_golden_vector() {
    let (_d, l) = seeded();
    let sig = l.sign_configuration(&[0x80], &me(&l)).unwrap();
    assert_eq!(sig.to_vec(), oracle::hex(SIGNATURE));
    assert!(verifies(&oracle::PUBLIC, &oracle::hex(MESSAGE), &sig));
}

/// Requirements: LOG-F-27.
#[test]
fn ac2_verify_refusals() {
    let (_d, l) = seeded();
    let key = me(&l);
    let body = vec![1, 2, 3, 4];
    let sig = l.sign_configuration(&body, &key).unwrap();
    l.verify_configuration(&body, &sig, &key).unwrap();
    for bit in 0..8 {
        let mut b = body.clone();
        b[2] ^= 1 << bit;
        assert!(matches!(
            l.verify_configuration(&b, &sig, &key),
            Err(Error::BadConfigurationSignature)
        ));
        let mut s = sig;
        s[40] ^= 1 << bit;
        assert!(matches!(
            l.verify_configuration(&body, &s, &key),
            Err(Error::BadConfigurationSignature)
        ));
    }
    let other = {
        let (_d2, l2) = fresh();
        me(&l2)
    };
    assert!(matches!(
        l.verify_configuration(&body, &sig, &other),
        Err(Error::ForeignConfiguration)
    ));
    assert!(matches!(
        l.sign_configuration(&body, &other),
        Err(Error::ForeignConfiguration)
    ));
}

/// Requirements: LOG-F-27.
#[test]
fn ac3_bounds_and_refusals() {
    let (d, l) = fresh();
    let key = me(&l);
    let sig = [0u8; 64];
    for len in [0, 1_048_577] {
        let body = vec![7; len];
        assert!(matches!(
            l.sign_configuration(&body, &key),
            Err(Error::BadConfigurationBody)
        ));
        assert!(matches!(
            l.verify_configuration(&body, &sig, &key),
            Err(Error::BadConfigurationBody)
        ));
    }
    assert!(!l.has_signed().unwrap());
    l.sign_configuration(&vec![7; 1_048_576], &key).unwrap();
    drop(l);
    let keyless = {
        let d2 = oracle::directory();
        (Log::open_keyless(d2.path()).unwrap(), d2)
    };
    assert!(matches!(
        keyless.0.sign_configuration(&[1], &key),
        Err(Error::NoIdentity)
    ));
    assert!(matches!(
        keyless.0.verify_configuration(&[1], &sig, &key),
        Err(Error::NoIdentity)
    ));
    drop(d);
}

/// Requirements: LOG-F-27.
#[test]
fn ac3_unconfirmed_restored_head_refuses() {
    let (_d, source) = fresh();
    source.append("a", b"").unwrap();
    let backup = source.export_identity("pass").unwrap();
    let (_d2, l) = fresh();
    l.restore_identity(&backup, "pass").unwrap();
    assert!(matches!(
        l.sign_configuration(&[1], &me(&l)),
        Err(Error::OwnHeadUnconfirmed)
    ));
    assert!(!l.has_signed().unwrap());
}

/// Requirements: LOG-F-27.
#[test]
fn ac3_compromised_own_channel_refuses() {
    let (_d, c) = seeded();
    let e = c.append("a", b"").unwrap();
    let other = Entry::decode(&oracle::entry(0, None, 0, "a", b"fork")).unwrap();
    c.ingest(&e.author(), &[other]).unwrap();
    assert!(matches!(
        c.sign_configuration(&[1], &me(&c)),
        Err(Error::Compromised(_))
    ));
}

/// Requirements: LOG-F-25, LOG-F-27.
#[test]
fn ac4_marker_survives_reopen() {
    let (d, l) = fresh();
    let key = me(&l);
    assert!(!l.has_signed().unwrap());
    l.sign_configuration(&[1], &key).unwrap();
    drop(l);
    let l = Log::open(d.path()).unwrap();
    assert!(l.has_signed().unwrap());
    assert!(matches!(l.drop_identity(), Err(Error::IdentityInUse(_))));
    let (_d2, source) = fresh();
    let backup = source.export_identity("pass").unwrap();
    assert!(matches!(
        l.restore_identity(&backup, "pass"),
        Err(Error::IdentityInUse(_))
    ));
    assert_eq!(me(&l), key);
}

/// Requirements: LOG-F-27.
#[test]
fn ac5_domains_do_not_cross() {
    let (_d, l) = seeded();
    let key = me(&l);
    let body = b"same bytes".to_vec();
    let sig = l.sign_configuration(&body, &key).unwrap();
    for prefix in [&b"watane/entry/1\0"[..], b"watane/mod-sign/1\0"] {
        let mut m = prefix.to_vec();
        m.extend(&body);
        assert!(!verifies(&oracle::PUBLIC, &m, &sig));
    }
    let mut m = b"watane/config/1\0".to_vec();
    m.extend(&body);
    assert!(verifies(&oracle::PUBLIC, &m, &sig));
    // A P17 signature over the same bytes is not a configuration signature.
    let p17 = l.sign_mod_message("local/a", "p", &body, &key).unwrap();
    assert!(matches!(
        l.verify_configuration(&body, &p17, &key),
        Err(Error::BadConfigurationSignature)
    ));
}
