#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::support::*;
use std::cell::Cell;
use std::path::Path;
use std::sync::Arc;
use watane_dist::{Decision, Dist, DistError, ModSignRequest, Options, SignRequest};

const SEED: &str = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
const GOLDEN: &str = "b353eb5916f8cfff29fa0c8035106194995fa34ede47f94cbbc829b1c05fbb75916c2fe1a5a5f7d79bb5bb32c122c7ef078bd88b2a0533fdfe130c142bd08c00";

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}
fn request(asker: &str, purpose: &str, bytes: &[u8]) -> ModSignRequest {
    ModSignRequest {
        asker: asker.into(),
        name: "Signer Holder".into(),
        origin: "local".into(),
        origin_client: Some("agent".into()),
        purpose: purpose.into(),
        bytes: bytes.to_vec(),
    }
}
fn open_with(
    home: &Path,
    decisions: impl IntoIterator<Item = Decision>,
) -> (Dist, Arc<RecordingConfirm>) {
    let c = Arc::new(RecordingConfirm::new(decisions));
    let d = Dist::open(home, Arc::<RecordingConfirm>::clone(&c), Options::default()).unwrap();
    (d, c)
}
fn calls(c: &RecordingConfirm) -> usize {
    c.requests.lock().unwrap().len()
}
fn seed_home(home: &Path) {
    let dir = home.join("log");
    let seed = hex(SEED);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let key = dir.join("identity.key");
        std::fs::write(&key, seed).unwrap();
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    #[cfg(windows)]
    {
        use std::io::Write;
        watane_log_windows_fs::create_dir(&dir).unwrap();
        watane_log_windows_fs::create_file(&dir.join("identity.key"))
            .unwrap()
            .write_all(&seed)
            .unwrap();
    }
}
const YES: &dyn Fn() -> bool = &|| true;

#[test]
fn p17_refusal_and_compromise() {
    let home = tempfile::tempdir().unwrap();
    let (d, c) = open_with(home.path(), [Decision::Approve, Decision::Refuse]);
    let bytes = b"hello mod bytes";
    let sig = d
        .sign_mod_bytes(request("local/signer-holder", "attitudes/vote", bytes), YES)
        .unwrap();
    assert_eq!(sig.len(), 64);
    assert_eq!(
        c.requests.lock().unwrap().as_slice(),
        &[SignRequest::ModSign {
            asker: "local/signer-holder".into(),
            name: "Signer Holder".into(),
            origin: "local".into(),
            origin_client: Some("agent".into()),
            purpose: "attitudes/vote".into(),
            length: bytes.len() as u32,
            digest: blake3::hash(bytes).to_hex().to_string(),
        }]
    );
    assert!(d.has_signed().unwrap());

    let home2 = tempfile::tempdir().unwrap();
    let (d2, c2) = open_with(home2.path(), [Decision::Refuse]);
    assert!(matches!(
        d2.sign_mod_bytes(request("local/signer-holder", "p", b"x"), YES),
        Err(DistError::Refused)
    ));
    assert_eq!(calls(&c2), 1);
    assert!(!d2.has_signed().unwrap());

    // Compromised own channel: a second home with the same key makes a different entry 0.
    let a = tempfile::tempdir().unwrap();
    let key = {
        let (d, _) = open_with(a.path(), []);
        d.identity().unwrap()
    };
    let backup = {
        let (d, _) = open_with(a.path(), []);
        d.backup("pw").unwrap()
    };
    let la = watane_log::Log::open(&a.path().join("log")).unwrap();
    let first = la.append("a", b"one").unwrap();
    let b = tempfile::tempdir().unwrap();
    let lb = watane_log::Log::open(&b.path().join("log")).unwrap();
    assert_eq!(lb.restore_identity(&backup, "pw").unwrap(), key);
    lb.confirm_own_head().unwrap();
    let other = lb.append("a", b"two").unwrap();
    assert_ne!(first.id(), other.id());
    la.ingest(&key, &[other]).unwrap();
    drop((la, lb));
    let (d3, c3) = open_with(a.path(), [Decision::Approve]);
    assert!(matches!(
        d3.sign_mod_bytes(request("local/signer-holder", "p", b"x"), YES),
        Err(DistError::Compromised { .. })
    ));
    assert_eq!(calls(&c3), 0);

    // Keyless home.
    let k = tempfile::tempdir().unwrap();
    {
        let (d, _) = open_with(k.path(), []);
        d.drop_identity().unwrap()
    };
    let d4 = Dist::open_keyless(k.path(), Options::default()).unwrap();
    assert!(matches!(
        d4.sign_mod_bytes(request("local/signer-holder", "p", b"x"), YES),
        Err(DistError::NoIdentity)
    ));

    // Restored, head unconfirmed.
    let r = tempfile::tempdir().unwrap();
    let (d5, c5) = open_with(r.path(), [Decision::Approve]);
    d5.restore(&backup, "pw").unwrap();
    assert!(matches!(
        d5.sign_mod_bytes(request("local/signer-holder", "p", b"x"), YES),
        Err(DistError::OwnHeadUnconfirmed)
    ));
    assert_eq!(calls(&c5), 0);
}

#[test]
fn ac8_grant_checked_before_and_after_yes() {
    let home = tempfile::tempdir().unwrap();
    let (d, c) = open_with(home.path(), [Decision::Approve, Decision::Approve]);
    assert!(matches!(
        d.sign_mod_bytes(request("local/signer-holder", "p", b"x"), &|| false),
        Err(DistError::NotGranted)
    ));
    assert_eq!(calls(&c), 0);
    let seen = Cell::new(0);
    let withdrawn_after_yes = || {
        seen.set(seen.get() + 1);
        seen.get() == 1
    };
    assert!(matches!(
        d.sign_mod_bytes(
            request("local/signer-holder", "p", b"x"),
            &withdrawn_after_yes
        ),
        Err(DistError::NotGranted)
    ));
    assert_eq!(calls(&c), 1);
    assert_eq!(seen.get(), 2);
    assert!(!d.has_signed().unwrap());
}

#[test]
fn ac9_invalid_fields_before_asking() {
    let home = tempfile::tempdir().unwrap();
    let (d, c) = open_with(home.path(), [Decision::Approve; 4]);
    let long = "a".repeat(65);
    for (asker, purpose, len) in [
        ("local/signer-holder", "", 0),
        ("local/signer-holder", long.as_str(), 0),
        ("local/signer-holder", "a b", 0),
        ("local/signer-holder", "é", 0),
        ("local/signer-holder", "a//b", 0),
        ("local/signer-holder", "/a", 0),
        ("local/signer-holder", "a/", 0),
        ("local/signer-holder", "a:b", 0),
        ("local/signer-holder", "p", 65_537),
        ("signer-holder", "p", 0),
        ("local/Bad", "p", 0),
    ] {
        assert!(
            matches!(
                d.sign_mod_bytes(request(asker, purpose, &vec![0; len]), YES),
                Err(DistError::InvalidModSign)
            ),
            "{asker} {purpose} {len}"
        );
    }
    assert_eq!(calls(&c), 0);
    // The edges are valid.
    let (d, c) = open_with(
        tempfile::tempdir().unwrap().keep().as_path(),
        [Decision::Approve; 2],
    );
    d.sign_mod_bytes(request("local/signer-holder", &"a".repeat(64), &[]), YES)
        .unwrap();
    d.sign_mod_bytes(request("local/signer-holder", "p", &vec![0; 65_536]), YES)
        .unwrap();
    assert_eq!(calls(&c), 2);
}

#[test]
fn p17_domain_separation() {
    // The golden request of log 4.4 gives exactly the signature that Node.js made over the
    // watane/mod-sign/1 message (log tests verify it strictly with ed25519-compact); any other
    // asker, purpose or payload gives another signature, and nothing is appended.
    let home = tempfile::tempdir().unwrap();
    seed_home(home.path());
    let (d, _) = open_with(home.path(), [Decision::Approve; 4]);
    let sign = |a: &str, p: &str, b: &[u8]| d.sign_mod_bytes(request(a, p, b), YES).unwrap();
    let golden = sign("local/signer-holder", "attitudes/vote", b"yes");
    assert_eq!(golden.to_vec(), hex(GOLDEN));
    assert_ne!(golden, sign("local/signer-other", "attitudes/vote", b"yes"));
    assert_ne!(
        golden,
        sign("local/signer-holder", "attitudes/other", b"yes")
    );
    assert_ne!(golden, sign("local/signer-holder", "attitudes/vote", b"no"));
    assert_eq!(d.own().unwrap().head, None);
    assert!(d.has_signed().unwrap());
}

#[test]
fn ac11_has_signed() {
    let home = tempfile::tempdir().unwrap();
    {
        let (d, _) = open_with(home.path(), [Decision::Approve]);
        assert!(!d.has_signed().unwrap());
        d.sign_mod_bytes(request("local/signer-holder", "p", b"x"), YES)
            .unwrap();
        assert!(d.has_signed().unwrap())
    };
    let (d, _) = open_with(home.path(), [Decision::Approve]);
    assert!(d.has_signed().unwrap());
    assert!(matches!(
        d.drop_identity(),
        Err(DistError::Log(watane_log::Error::IdentityInUse(_)))
    ));
    let other = tempfile::tempdir().unwrap();
    let (d, _) = open_with(other.path(), [Decision::Approve]);
    assert!(!d.has_signed().unwrap());
    d.set_name("Alice").unwrap();
    assert!(d.has_signed().unwrap());
}
