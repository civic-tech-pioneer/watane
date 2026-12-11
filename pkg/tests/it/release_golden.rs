#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::support;
use watane_pkg::*;
fn hex(s: &str) -> Vec<u8> {
    data_encoding::HEXLOWER.decode(s.as_bytes()).unwrap()
}
const GOLDEN: &str = concat!(
    "8c016568656c6c6f65302e312e306548656c6c6f6b536179732068656c6c6f2e5820",
    "0866e9df433265eaf0d959c589d82f1c2020d5b07faf7a530b012ec9f62ff87b",
    "189ff4808080f6"
);
fn literal() -> Release {
    Release {
        slug: "hello".parse().unwrap(),
        version: "0.1.0".parse().unwrap(),
        name: "Hello".into(),
        summary: "Says hello.".into(),
        package: "0866e9df433265eaf0d959c589d82f1c2020d5b07faf7a530b012ec9f62ff87b"
            .parse()
            .unwrap(),
        size: 159,
        source: false,
        offers: vec![],
        events: vec![],
        grants: vec![],
        origin: None,
        optional_grants: vec![],
        request_scopes: Default::default(),
    }
}

#[test]
fn ac1_release_golden_pkg_f_20() {
    let dir = support::hello();
    let m = Mod::read(dir.path()).unwrap();
    let p = pack(dir.path(), false).unwrap();
    let r = Release::new(&m, &p).unwrap();
    assert_eq!(r, literal());
    assert_eq!(r.encode(), hex(GOLDEN));
    assert_eq!(hex(GOLDEN).len(), 73);
    assert_eq!(Release::decode(&hex(GOLDEN)).unwrap(), literal());
    assert_eq!(RELEASE_KIND, "release");
    assert_eq!(MAX_RELEASE_BYTES, 32768);
}

#[test]
fn s450_workflow_offer_and_provider_bound_call_vector() {
    let interface: InterfaceName = "watane:workflow/workflow@0.1.0".parse().unwrap();
    let mut r = literal();
    r.offers = vec![interface.clone()];
    r.grants = vec![Grant::Call {
        interface,
        provider: Provider {
            slug: "provider0".parse().unwrap(),
            publisher: Some(PublisherKey::from_bytes([1; 32])),
        },
    }];
    let mut expected = hex(GOLDEN);
    // Replace the three empty offers/events/grants arrays with a literal CBOR vector.
    expected.splice(
        69..72,
        hex(concat!(
            "81781e776174616e653a776f726b666c6f772f776f726b666c6f7740302e312e30",
            "80818402781e776174616e653a776f726b666c6f772f776f726b666c6f7740302e312e30",
            "5820",
            "0101010101010101010101010101010101010101010101010101010101010101",
            "6970726f766964657230"
        )),
    );
    assert_eq!(r.encode(), expected);
    assert_eq!(Release::decode(&expected).unwrap(), r);

    let grant = expected.windows(2).position(|w| w == [0x84, 0x02]).unwrap();
    let mut wrong_tag = expected.clone();
    wrong_tag[grant + 1] = 3; // A four-field Subscribe is never a workflow call.
    assert!(matches!(
        Release::decode(&wrong_tag),
        Err(ReleaseError::Malformed(_))
    ));
    let mut missing_provider = expected.clone();
    missing_provider[grant] = 0x83;
    missing_provider.drain(grant + 68..grant + 78);
    assert!(matches!(
        Release::decode(&missing_provider),
        Err(ReleaseError::Malformed(_))
    ));
}
#[test]
fn s404_v2_optional_grant_vector() {
    let mut r = literal();
    r.grants = vec![Grant::Storage];
    r.optional_grants = vec!["storage".into()];
    let bytes = hex(concat!(
        "8d026568656c6c6f65302e312e306548656c6c6f6b536179732068656c6c6f2e5820",
        "0866e9df433265eaf0d959c589d82f1c2020d5b07faf7a530b012ec9f62ff87b",
        "189ff48080818100f6816773746f72616765"
    ));
    assert_eq!(r.encode(), bytes);
    assert_eq!(Release::decode(&bytes).unwrap(), r);
    let mut bad = r;
    bad.optional_grants = vec!["manage".into()];
    assert!(matches!(
        Release::decode(&bad.encode()),
        Err(ReleaseError::Malformed(_))
    ));
}

#[test]
fn s404_v2_refuses_ambiguous_and_malformed_optional_marks() {
    let mut release = literal();
    let provider = Provider {
        slug: "reading-list".parse().unwrap(),
        publisher: Some(PublisherKey::from_bytes([1; 32])),
    };
    release.grants = ["0.1.0", "0.1.1"]
        .into_iter()
        .map(|version| Grant::Call {
            interface: format!("mods:reading-list/books@{version}")
                .parse()
                .unwrap(),
            provider: provider.clone(),
        })
        .collect();
    release.grants.sort();
    release.optional_grants = vec!["call mods:reading-list/books".into()];
    let error = Release::decode(&release.encode()).unwrap_err().to_string();
    assert!(error.contains("call mods:reading-list/books"), "{error}");

    let mut valid = literal();
    valid.grants = vec![Grant::Storage];
    valid.optional_grants = vec!["storage".into()];
    let bytes = valid.encode();
    let mut wrong_length = bytes.clone();
    wrong_length[0] = 0x8c; // Twelve fields, version two.
    assert!(
        Release::decode(&wrong_length)
            .unwrap_err()
            .to_string()
            .contains("format")
    );
    let mut too_many = bytes.clone();
    too_many[0] = 0x8e;
    assert!(
        Release::decode(&too_many)
            .unwrap_err()
            .to_string()
            .contains("format")
    );
    let mut wrong_version = bytes.clone();
    wrong_version[1] = 1; // Thirteen fields, version one.
    assert!(
        Release::decode(&wrong_version)
            .unwrap_err()
            .to_string()
            .contains("format")
    );
    let mut empty = bytes.clone();
    empty.truncate(empty.len() - 8); // Drop the single text key, leaving the array head.
    *empty.last_mut().unwrap() = 0x80;
    assert!(
        Release::decode(&empty)
            .unwrap_err()
            .to_string()
            .contains("optional_grants")
    );
    let mut unsorted = literal();
    unsorted.grants = vec![
        Grant::Storage,
        Grant::Http {
            host: "a.example".parse().unwrap(),
        },
    ];
    unsorted.optional_grants = vec!["storage".into(), "http a.example".into()];
    assert!(
        Release::decode(&unsorted.encode())
            .unwrap_err()
            .to_string()
            .contains("ascending")
    );
    let mut oversized = bytes;
    oversized.resize(MAX_RELEASE_BYTES + 1, 0);
    assert!(matches!(
        Release::decode(&oversized),
        Err(ReleaseError::TooLarge { .. })
    ));
}
#[test]
fn ac2_grants_and_origin_golden_pkg_f_25() {
    // PKG-F-25 (part): does not check reading origin from mod.toml or deriving a release from it.

    let mut r = literal();
    let provider = Provider {
        slug: "reading-list".parse().unwrap(),
        publisher: Some(PublisherKey::from_bytes([1; 32])),
    };
    r.grants = vec![
        Grant::Storage,
        Grant::Http {
            host: "api.openlibrary.org".parse().unwrap(),
        },
        Grant::Call {
            interface: "mods:reading-list/books@0.1.0".parse().unwrap(),
            provider: provider.clone(),
        },
        Grant::Subscribe {
            interface: "mods:reading-list/events@0.1.0".parse().unwrap(),
            provider,
        },
    ];
    let grants = hex(concat!(
        "8481008201736170692e6f70656e6c6962726172792e6f7267",
        "8302781d6d6f64733a72656164696e672d6c6973742f626f6f6b7340302e312e30",
        "58200101010101010101010101010101010101010101010101010101010101010101",
        "8303781e6d6f64733a72656164696e672d6c6973742f6576656e747340302e312e30",
        "58200101010101010101010101010101010101010101010101010101010101010101"
    ));
    let mut expected = hex(GOLDEN);
    expected.splice(71..72, grants);
    assert_eq!(r.encode(), expected);
    assert_eq!(Release::decode(&expected).unwrap(), r);
    r.grants.clear();
    r.origin = Some(ReleaseRef {
        publisher: PublisherKey::from_bytes([1; 32]),
        slug: "reading-list".parse().unwrap(),
        version: "0.1.0".parse().unwrap(),
    });
    let origin = hex(&format!(
        "835820{}6c72656164696e672d6c69737465302e312e30",
        "01".repeat(32)
    ));
    let mut expected = hex(GOLDEN);
    expected.splice(72..73, origin);
    assert_eq!(r.encode(), expected);
    assert_eq!(Release::decode(&expected).unwrap(), r);
}
#[test]
fn ac3_local_provider_names_slug_pkg_f_21() {
    let dir = support::built_fixture("recommendations");
    let m = Mod::read(dir.path()).unwrap();
    let p = pack(dir.path(), false).unwrap();
    let e = Release::new(&m, &p).unwrap_err();
    assert!(matches!(&e,ReleaseError::LocalProvider{slug} if slug.as_str()=="reading-list"));
    assert!(e.to_string().contains("reading-list"));
}
#[test]
fn request_scope_release_v3() {
    let mut r = literal();
    r.grants.push(Grant::Call {
        interface: "mods:reading-list/books@0.1.0".parse().unwrap(),
        provider: Provider {
            slug: "reading-list".parse().unwrap(),
            publisher: Some(PublisherKey::from_bytes([1; 32])),
        },
    });
    r.request_scopes.insert(
        "mods:reading-list/books".into(),
        "credential: jev.key".into(),
    );
    let encoded = r.encode();
    assert_eq!(encoded[0], 0x8e); // fourteen fields, version 3
    assert_eq!(encoded[1], 3);
    assert_eq!(Release::decode(&encoded).unwrap(), r);
    assert!(same_consent(
        (&r.grants[0], Some("a")),
        (&r.grants[0], Some("a"))
    ));
    assert!(!same_consent(
        (&r.grants[0], Some("a")),
        (&r.grants[0], Some("b"))
    ));
    r.request_scopes
        .insert("mods:reading-list/books".into(), "\u{202e}hidden".into());
    Release::decode(&r.encode()).unwrap_err();
    r.request_scopes.clear();
    Release::decode(&r.encode()).unwrap(); // v1 with the same Call remains canonical
    r.grants = vec![Grant::Env {
        prefix: "WATANE_VAULT_".into(),
    }];
    assert_eq!(Release::decode(&r.encode()).unwrap(), r);
}

#[test]
fn env_grant_literal_and_v3_boundaries() {
    let grant = Grant::Env {
        prefix: "WATANE_VAULT_".into(),
    };
    assert_eq!(
        serde_json::to_value(&grant).unwrap(),
        serde_json::json!({"kind": "env", "prefix": "WATANE_VAULT_"})
    );
    assert_eq!(grant.to_string(), "env WATANE_VAULT_");
    let mut r = literal();
    r.grants.push(grant);
    let encoded = r.encode();
    let vector = b"\x82\x0b\x6dWATANE_VAULT_";
    assert!(encoded.windows(vector.len()).any(|part| part == vector));
    assert_eq!(Release::decode(&encoded).unwrap(), r);

    let start = encoded
        .windows(vector.len() + 1)
        .position(|part| part[0] == 0x81 && &part[1..] == vector)
        .unwrap();
    let mut no_grants = encoded;
    no_grants.splice(start..start + vector.len() + 1, [0x80]);
    assert!(matches!(
        Release::decode(&no_grants),
        Err(ReleaseError::NotCanonical)
    ));
}

#[test]
fn request_scope_release_rejects_orphan_and_oversize() {
    let mut r = literal();
    r.request_scopes
        .insert("mods:reading-list/books".into(), "x".into());
    assert!(matches!(
        Release::decode(&r.encode()),
        Err(ReleaseError::Malformed(_))
    ));

    r.grants.push(Grant::Call {
        interface: "mods:reading-list/books@0.1.0".parse().unwrap(),
        provider: Provider {
            slug: "reading-list".parse().unwrap(),
            publisher: Some(PublisherKey::from_bytes([1; 32])),
        },
    });
    r.request_scopes
        .insert("mods:reading-list/books".into(), "x".repeat(4096));
    assert_eq!(Release::decode(&r.encode()).unwrap(), r);
    r.request_scopes
        .insert("mods:reading-list/books".into(), "x".repeat(4097));
    assert!(matches!(
        Release::decode(&r.encode()),
        Err(ReleaseError::Malformed(_))
    ));
}
