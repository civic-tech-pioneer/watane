#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::support::*;
use std::path::Path;
use std::sync::Arc;
use watane_dist::{
    ConfigBinding, ConfigBody, ConfigError, ConfigPin, Decision, Dist, DistError, Grant,
    PinDifference, PublicKey, ReleaseRef, SignRequest,
};

const SEED: &str = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
// RFC 8032 test 1: the public key of SEED.
const PUBLIC: &str = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
// dist TECHNICAL 4.1.1: the golden body (681 bytes) and file, made by an independent Python encoder.
const GOLDEN_BODY: &str = "85015820d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a50000102030405060708090a0b0c0d0e0f1b0000018bcfe56800828700835820d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a67726174696e677365312e302e305820aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa58201111111111111111111111111111111111111111111111111111111111111111785f776174616e653a3437706a6f79636e7372666d78696b6d39356a6831337938386538716e687a75356b756e676a707879657067743761386b72707940687474703a2f2f3132372e302e302e313a383038302f6d6f64732f23726174696e6773818100808700835820d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a6c72656164696e672d6c69737465302e312e305820bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb582022222222222222222222222222222222222222222222222222222222222222227864776174616e653a3437706a6f79636e7372666d78696b6d39356a6831337938386538716e687a75356b756e676a707879657067743761386b72707940687474703a2f2f3132372e302e302e313a383038302f6d6f64732f2372656164696e672d6c6973748281008302776d6f64733a726174696e67732f7261746540312e302e305820d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a8183776d6f64733a726174696e67732f7261746540312e302e30835820d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a67726174696e677365312e302e305820aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const GOLDEN_FILE: &str = "825902a985015820d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a50000102030405060708090a0b0c0d0e0f1b0000018bcfe56800828700835820d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a67726174696e677365312e302e305820aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa58201111111111111111111111111111111111111111111111111111111111111111785f776174616e653a3437706a6f79636e7372666d78696b6d39356a6831337938386538716e687a75356b756e676a707879657067743761386b72707940687474703a2f2f3132372e302e302e313a383038302f6d6f64732f23726174696e6773818100808700835820d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a6c72656164696e672d6c69737465302e312e305820bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb582022222222222222222222222222222222222222222222222222222222222222227864776174616e653a3437706a6f79636e7372666d78696b6d39356a6831337938386538716e687a75356b756e676a707879657067743761386b72707940687474703a2f2f3132372e302e302e313a383038302f6d6f64732f2372656164696e672d6c6973748281008302776d6f64733a726174696e67732f7261746540312e302e305820d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a8183776d6f64733a726174696e67732f7261746540312e302e30835820d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a67726174696e677365312e302e305820aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa58409dc28d1803a070224eeff19fafe102ab16f076ca1bdd2d4267e6f6d1f6506e7f5aec79fd38306bf51cf05140a5e2bea83d1d081cf4500888eb2d8ba98132ff0d";
const GOLDEN_DIGEST: &str = "86c0a620b80d47f8e1740cb903b7f6d56b2d8d763433893fb01669de0ea9d4d9";

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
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
fn open_with(
    home: &Path,
    decisions: impl IntoIterator<Item = Decision>,
) -> (Dist, Arc<RecordingConfirm>) {
    let c = Arc::new(RecordingConfirm::new(decisions));
    let d = Dist::open(
        home,
        Arc::<RecordingConfirm>::clone(&c),
        watane_dist::Options {
            listed_local: true,
            ..fast_options()
        },
    )
    .unwrap();
    (d, c)
}

// A hand-written deterministic CBOR writer, independent of `watane_dist` and `minicbor`.
fn head(major: u8, n: u64) -> Vec<u8> {
    let m = major << 5;
    match n {
        0..=23 => vec![m | n as u8],
        24..=255 => vec![m | 24, n as u8],
        256..=65535 => [vec![m | 25], (n as u16).to_be_bytes().to_vec()].concat(),
        _ => [vec![m | 27], n.to_be_bytes().to_vec()].concat(),
    }
}
fn uint(n: u64) -> Vec<u8> {
    head(0, n)
}
fn bstr(b: &[u8]) -> Vec<u8> {
    [head(2, b.len() as u64), b.to_vec()].concat()
}
fn tstr(s: &str) -> Vec<u8> {
    [head(3, s.len() as u64), s.as_bytes().to_vec()].concat()
}
fn arr(items: Vec<Vec<u8>>) -> Vec<u8> {
    [head(4, items.len() as u64), items.concat()].concat()
}
/// Publisher 1 is the key of 32 bytes of `01`; any other is the RFC 8032 key (only valid points are keys).
fn pk(b: u8) -> [u8; 32] {
    if b == 1 {
        [1; 32]
    } else {
        hex(PUBLIC).try_into().unwrap()
    }
}
fn key_text(b: u8) -> String {
    PublicKey::from_bytes(&pk(b)).unwrap().to_string()
}
fn rel(publisher: u8, slug: &str, version: &str) -> Vec<u8> {
    arr(vec![bstr(&pk(publisher)), tstr(slug), tstr(version)])
}
fn base_text(publisher: u8, slug: &str) -> String {
    format!(
        "watane:{}@http://127.0.0.1:8080/mods/#{slug}",
        key_text(publisher)
    )
}
struct E {
    publisher: u8,
    slug: &'static str,
    version: &'static str,
    entry: u8,
    approved: Vec<Vec<u8>>,
    bindings: Vec<Vec<u8>>,
    base: Option<String>,
}
fn e(publisher: u8, slug: &'static str) -> E {
    E {
        publisher,
        slug,
        version: "1.0.0",
        entry: 0xaa,
        approved: vec![],
        bindings: vec![],
        base: None,
    }
}
fn entry(e: &E) -> Vec<u8> {
    arr(vec![
        uint(0),
        rel(e.publisher, e.slug, e.version),
        bstr(&[e.entry; 32]),
        bstr(&[0x11; 32]),
        tstr(
            &e.base
                .clone()
                .unwrap_or_else(|| base_text(e.publisher, e.slug)),
        ),
        arr(e.approved.clone()),
        arr(e.bindings.clone()),
    ])
}
fn binding(interface: &str, provider: &E) -> Vec<u8> {
    arr(vec![
        tstr(interface),
        rel(provider.publisher, provider.slug, provider.version),
        bstr(&[provider.entry; 32]),
    ])
}
fn body_with(identity: &[u8], entries: Vec<Vec<u8>>) -> Vec<u8> {
    arr(vec![
        uint(1),
        bstr(identity),
        bstr(&[7; 16]),
        uint(1_700_000_000_000),
        arr(entries),
    ])
}
fn file_of(body: &[u8]) -> Vec<u8> {
    [vec![0x82], bstr(body), bstr(&[0; 64])].concat()
}
fn pub_bytes() -> Vec<u8> {
    hex(PUBLIC)
}
/// The body bytes and signature of a file, read by hand.
fn split(file: &[u8]) -> (Vec<u8>, Vec<u8>) {
    assert_eq!(file[0], 0x82);
    let (len, at) = match file[1] {
        0x58 => (file[2] as usize, 3),
        0x59 => (u16::from_be_bytes([file[2], file[3]]) as usize, 4),
        other => panic!("head {other:#x}"),
    };
    let body = file[at..at + len].to_vec();
    assert_eq!(&file[at + len..at + len + 2], &[0x58, 0x40]);
    (body, file[at + len + 2..].to_vec())
}
fn verifies(public: &[u8], body: &[u8], sig: &[u8]) -> bool {
    let message = [b"watane/config/1\0".as_slice(), body].concat();
    ed25519_compact::PublicKey::new(public.try_into().unwrap())
        .verify(
            message,
            &ed25519_compact::Signature::new(sig.try_into().unwrap()),
        )
        .is_ok()
}
fn config_error(r: Result<ConfigBody, ConfigError>) -> ConfigError {
    r.unwrap_err()
}
fn decode(dist: &Dist, body: Vec<u8>) -> ConfigError {
    config_error(dist.decode_configuration(&file_of(&body)))
}

fn pin(dist: &Dist, slug: &str, version: &str, entry: u8, base: &str) -> ConfigPin {
    let me = dist.identity().unwrap();
    ConfigPin {
        release: format!("{me}/{slug}@{version}").parse().unwrap(),
        entry_id: watane_dist::EntryId::from_bytes([entry; 32]),
        package_id: watane_dist::PackageId::from_bytes([0x11; 32]),
        base: format!("watane:{me}@{base}#{slug}").parse().unwrap(),
        approved: vec![],
        bindings: vec![],
    }
}

#[test]
fn saved_configuration_env_grant_round_trip() {
    let home = tempfile::tempdir().unwrap();
    let (dist, _) = open_with(home.path(), [Decision::Approve]);
    let mut entry = pin(&dist, "vault", "1.0.0", 0xaa, "http://127.0.0.1:8080/mods/");
    entry.approved = vec![Grant::Env {
        prefix: "WATANE_VAULT_".into(),
    }];
    let body = ConfigBody {
        identity: dist.identity().unwrap(),
        id: [11; 16],
        created_ms: 1_700_000_000_123,
        entries: vec![entry],
    };
    let signed = dist.sign_configuration(body.clone()).unwrap();
    let saved = home.path().join("vault.watane-config");
    std::fs::write(&saved, &signed.file).unwrap();
    let imported = std::fs::read(saved).unwrap();
    assert_eq!(dist.verify_configuration(&imported).unwrap().body, body);
    assert_eq!(dist.decode_configuration(&imported).unwrap(), body);
}

#[test]
fn s481_saved_configuration_keeps_any_and_named_host_grants_separate() {
    let home = tempfile::tempdir().unwrap();
    let (dist, _) = open_with(home.path(), [Decision::Approve]);
    let mut entry = pin(
        &dist,
        "gateway",
        "1.0.0",
        0xaa,
        "http://127.0.0.1:8080/mods/",
    );
    entry.approved = vec![
        Grant::Http {
            host: "api.example".parse().unwrap(),
        },
        Grant::HttpAny,
    ];
    let body = ConfigBody {
        identity: dist.identity().unwrap(),
        id: [12; 16],
        created_ms: 1_700_000_000_123,
        entries: vec![entry],
    };
    let signed = dist.sign_configuration(body.clone()).unwrap();
    assert_eq!(dist.verify_configuration(&signed.file).unwrap().body, body);
    assert_eq!(dist.decode_configuration(&signed.file).unwrap(), body);
}

#[test]
fn ac1_sign_and_verify_one_confirmation_dist_f_63() {
    let home = tempfile::tempdir().unwrap();
    let (dist, confirm) = open_with(home.path(), [Decision::Approve]);
    let me = dist.identity().unwrap();
    let mut provider = pin(
        &dist,
        "ratings",
        "1.0.0",
        0xaa,
        "http://127.0.0.1:8080/mods/",
    );
    provider.approved = vec![Grant::Storage];
    let mut consumer = pin(
        &dist,
        "reading-list",
        "0.1.0",
        0xbb,
        "http://127.0.0.1:8080/mods/",
    );
    consumer.approved = vec![Grant::Storage, Grant::FollowedKeys];
    consumer.bindings = vec![ConfigBinding {
        interface: "mods:ratings/rate@1.0.0".into(),
        provider: provider.release.clone(),
        entry_id: provider.entry_id,
    }];
    let body = ConfigBody {
        identity: me,
        id: [9; 16],
        created_ms: 1_700_000_000_123,
        entries: vec![provider, consumer],
    };
    assert!(!dist.has_signed().unwrap());
    let signed = dist.sign_configuration(body.clone()).unwrap();
    assert_eq!(signed.body, body);
    let (body_bytes, sig) = split(&signed.file);
    assert!(verifies(me.as_bytes(), &body_bytes, &sig));
    assert_eq!(
        confirm.requests.lock().unwrap().as_slice(),
        &[SignRequest::ConfigSave {
            identity: me,
            id: [9; 16],
            created_ms: 1_700_000_000_123,
            entries: 2,
            digest: blake3::hash(&body_bytes).to_hex().to_string(),
        }]
    );
    assert!(dist.has_signed().unwrap());
    let verified = dist.verify_configuration(&signed.file).unwrap();
    assert_eq!(verified.body, body);
    assert_eq!(verified.file, signed.file);
    assert_eq!(dist.decode_configuration(&signed.file).unwrap(), body);
    // A body that is not sorted is refused before the participant is asked.
    let mut unsorted = body.clone();
    unsorted.entries.reverse();
    assert!(matches!(
        dist.sign_configuration(unsorted),
        Err(DistError::Configuration(ConfigError::NotCanonical))
    ));
    assert_eq!(confirm.requests.lock().unwrap().len(), 1);
}

#[test]
fn ac2_golden_file_decodes_and_re_encodes_byte_identical() {
    let home = tempfile::tempdir().unwrap();
    seed_home(home.path());
    let (dist, confirm) = open_with(home.path(), [Decision::Approve]);
    assert_eq!(hex(PUBLIC), dist.identity().unwrap().as_bytes());
    let golden = hex(GOLDEN_FILE);
    let (body_bytes, sig) = split(&golden);
    assert_eq!(body_bytes, hex(GOLDEN_BODY));
    assert_eq!(
        blake3::hash(&body_bytes).to_hex().to_string(),
        GOLDEN_DIGEST
    );
    assert!(verifies(&hex(PUBLIC), &body_bytes, &sig));
    let body = dist.decode_configuration(&golden).unwrap();
    assert_eq!(body.id, *(0..16).collect::<Vec<u8>>());
    assert_eq!(body.created_ms, 1_700_000_000_000);
    assert_eq!(body.entries.len(), 2);
    assert_eq!(body.entries[0].release.slug.as_str(), "ratings");
    assert_eq!(body.entries[1].release.slug.as_str(), "reading-list");
    assert_eq!(body.entries[1].approved.len(), 2);
    assert_eq!(body.entries[1].bindings.len(), 1);
    assert_eq!(
        body.entries[1].bindings[0].provider,
        body.entries[0].release
    );
    // Ed25519 is deterministic: signing the decoded body gives the golden file again.
    let signed = dist.sign_configuration(body.clone()).unwrap();
    assert_eq!(signed.file, golden);
    let requests = confirm.requests.lock().unwrap();
    let SignRequest::ConfigSave {
        digest, entries, ..
    } = &requests[0]
    else {
        panic!("{requests:?}")
    };
    assert_eq!((digest.as_str(), *entries), (GOLDEN_DIGEST, 2));
    drop(requests);
    assert_eq!(dist.verify_configuration(&golden).unwrap().body, body);
}

#[test]
fn ac3_decode_refuses_each_with_its_own_error() {
    let home = tempfile::tempdir().unwrap();
    let (dist, _) = open_with(home.path(), []);
    let id = pub_bytes();
    let ok = |entries: Vec<Vec<u8>>| body_with(&id, entries);
    let a = e(1, "alpha");
    let b = e(1, "beta");
    // The base of the valid file decodes.
    dist.decode_configuration(&file_of(&ok(vec![entry(&a), entry(&b)])))
        .unwrap();

    // NotCanonical.
    let indefinite = [
        vec![0x85],
        uint(1),
        bstr(&id),
        bstr(&[7; 16]),
        uint(1),
        vec![0x9f],
        entry(&a),
        vec![0xff],
    ]
    .concat();
    assert_eq!(decode(&dist, indefinite), ConfigError::NotCanonical);
    let long_head = [
        vec![0x85, 0x18, 0x01],
        bstr(&id),
        bstr(&[7; 16]),
        uint(1),
        arr(vec![entry(&a)]),
    ]
    .concat();
    assert_eq!(decode(&dist, long_head), ConfigError::NotCanonical);
    assert_eq!(
        decode(&dist, ok(vec![entry(&b), entry(&a)])),
        ConfigError::NotCanonical,
        "unsorted entries"
    );
    assert_eq!(
        decode(&dist, ok(vec![entry(&a), entry(&a)])),
        ConfigError::NotCanonical,
        "duplicate entry"
    );
    let mut same_slug = e(1, "alpha");
    same_slug.version = "2.0.0";
    assert_eq!(
        decode(&dist, ok(vec![entry(&a), entry(&same_slug)])),
        ConfigError::NotCanonical,
        "one slug of one publisher twice"
    );
    let storage = arr(vec![uint(0)]);
    let manage = arr(vec![uint(4)]);
    for (name, grants) in [
        ("unsorted grants", vec![manage.clone(), storage.clone()]),
        ("duplicate grants", vec![storage.clone(), storage.clone()]),
    ] {
        let mut x = e(1, "alpha");
        x.approved = grants;
        assert_eq!(
            decode(&dist, ok(vec![entry(&x)])),
            ConfigError::NotCanonical,
            "{name}"
        );
    }
    let mut x = e(1, "alpha");
    x.approved = vec![storage.clone(), manage.clone()];
    decode_ok(&dist, ok(vec![entry(&x)]));
    let mut consumer = e(2, "gamma");
    consumer.bindings = vec![
        binding("mods:alpha/a@1.0.0", &a),
        binding("mods:alpha/a@1.0.0", &a),
    ];
    assert_eq!(
        decode(&dist, ok(vec![entry(&a), entry(&consumer)])),
        ConfigError::NotCanonical,
        "two bindings for one interface"
    );
    consumer.bindings = vec![
        binding("mods:beta/b@1.0.0", &b),
        binding("mods:alpha/a@1.0.0", &a),
    ];
    assert_eq!(
        decode(&dist, ok(vec![entry(&a), entry(&b), entry(&consumer)])),
        ConfigError::NotCanonical,
        "unsorted bindings"
    );
    consumer.bindings = vec![
        binding("mods:alpha/a@1.0.0", &a),
        binding("mods:beta/b@1.0.0", &b),
    ];
    decode_ok(&dist, ok(vec![entry(&a), entry(&b), entry(&consumer)]));
    // A base that the Link text does not write back byte for byte (no trailing slash).
    let mut loose = e(1, "alpha");
    loose.base = Some(format!(
        "watane:{}@http://127.0.0.1:8080/mods#alpha",
        key_text(1)
    ));
    assert_eq!(
        decode(&dist, ok(vec![entry(&loose)])),
        ConfigError::NotCanonical,
        "a base that is not in link form"
    );

    // Malformed.
    let good = file_of(&ok(vec![entry(&a)]));
    let with_tail = [good.clone(), vec![0]].concat();
    assert_eq!(
        dist.decode_configuration(&with_tail),
        Err(ConfigError::Malformed)
    );
    let in_body = ok(vec![entry(&a)]);
    let body_tail = file_of(&[in_body.clone(), vec![0]].concat());
    assert_eq!(
        dist.decode_configuration(&body_tail),
        Err(ConfigError::Malformed)
    );
    let version2 = [
        vec![0x85],
        uint(2),
        bstr(&id),
        bstr(&[7; 16]),
        uint(1),
        arr(vec![]),
    ]
    .concat();
    assert_eq!(decode(&dist, version2), ConfigError::Malformed);
    let short_id = [
        vec![0x85],
        uint(1),
        bstr(&id),
        bstr(&[7; 15]),
        uint(1),
        arr(vec![]),
    ]
    .concat();
    assert_eq!(decode(&dist, short_id), ConfigError::Malformed);
    let short_key = [
        vec![0x85],
        uint(1),
        bstr(&id[..31]),
        bstr(&[7; 16]),
        uint(1),
        arr(vec![]),
    ]
    .concat();
    assert_eq!(decode(&dist, short_key), ConfigError::Malformed);
    let short_sig = [vec![0x82], bstr(&in_body), bstr(&[0; 63])].concat();
    assert_eq!(
        dist.decode_configuration(&short_sig),
        Err(ConfigError::Malformed)
    );
    let huge = [vec![0x82], bstr(&vec![0; 1 << 20]), bstr(&[0; 64])].concat();
    assert!(huge.len() > 1 << 20);
    assert_eq!(
        dist.decode_configuration(&huge),
        Err(ConfigError::Malformed)
    );
    let many = [
        vec![0x85],
        uint(1),
        bstr(&id),
        bstr(&[7; 16]),
        uint(1),
        head(4, 257),
    ]
    .concat();
    assert_eq!(decode(&dist, many), ConfigError::Malformed, "257 entries");
    let foreign_base = {
        let mut x = e(1, "alpha");
        x.base = Some(base_text(2, "alpha"));
        x
    };
    assert_eq!(
        decode(&dist, ok(vec![entry(&foreign_base)])),
        ConfigError::Malformed,
        "a base of another channel"
    );
    let not_a_link = {
        let mut x = e(1, "alpha");
        x.base = Some("http://127.0.0.1:8080/mods/".into());
        x
    };
    assert_eq!(
        decode(&dist, ok(vec![entry(&not_a_link)])),
        ConfigError::Malformed
    );
    // A binding must equal its provider entry's exact release and entry id.
    let mut c = e(2, "gamma");
    let mut other_version = e(1, "alpha");
    other_version.version = "1.0.1";
    c.bindings = vec![binding("mods:alpha/a@1.0.0", &other_version)];
    assert_eq!(
        decode(&dist, ok(vec![entry(&a), entry(&c)])),
        ConfigError::Malformed,
        "provider version differs"
    );
    let mut other_entry = e(1, "alpha");
    other_entry.entry = 0xcc;
    c.bindings = vec![binding("mods:alpha/a@1.0.0", &other_entry)];
    assert_eq!(
        decode(&dist, ok(vec![entry(&a), entry(&c)])),
        ConfigError::Malformed,
        "provider entry id differs"
    );
    c.bindings = vec![binding("mods:alpha/a@1.0.0", &a)];
    assert_eq!(
        decode(&dist, ok(vec![entry(&c)])),
        ConfigError::Malformed,
        "provider is no entry"
    );

    // Entry kinds.
    for kind in [1u64, 2] {
        let reserved = arr(vec![uint(kind), tstr("local-source")]);
        assert_eq!(
            decode(&dist, ok(vec![entry(&a), reserved])),
            ConfigError::UnsupportedEntryKind(kind as u8)
        );
    }
}
fn decode_ok(dist: &Dist, body: Vec<u8>) {
    dist.decode_configuration(&file_of(&body)).unwrap();
}

#[test]
fn ac4_verify_names_malformed_bad_signature_and_foreign_identity() {
    let home = tempfile::tempdir().unwrap();
    let (dist, _) = open_with(home.path(), [Decision::Approve]);
    let me = dist.identity().unwrap();
    let body = ConfigBody {
        identity: me,
        id: [1; 16],
        created_ms: 5,
        entries: vec![],
    };
    let signed = dist.sign_configuration(body.clone()).unwrap();
    dist.verify_configuration(&signed.file).unwrap();

    let mut flipped = signed.file.clone();
    *flipped.last_mut().unwrap() ^= 1;
    assert!(matches!(
        dist.verify_configuration(&flipped),
        Err(DistError::Configuration(ConfigError::BadSignature))
    ));
    assert!(matches!(
        dist.verify_configuration(b"not a configuration"),
        Err(DistError::Configuration(ConfigError::Malformed))
    ));
    assert!(matches!(
        dist.verify_configuration(&[]),
        Err(DistError::Configuration(ConfigError::Malformed))
    ));
    // Another identity signed it: its signature is valid, and it is still no consent here.
    let other_home = tempfile::tempdir().unwrap();
    let (other, _) = open_with(other_home.path(), [Decision::Approve]);
    let theirs = other
        .sign_configuration(ConfigBody {
            identity: other.identity().unwrap(),
            ..body
        })
        .unwrap();
    assert!(matches!(
        dist.verify_configuration(&theirs.file),
        Err(DistError::Configuration(ConfigError::ForeignIdentity))
    ));
    // The decoder alone gives the same body and no authority.
    assert_eq!(
        dist.decode_configuration(&theirs.file).unwrap().identity,
        other.identity().unwrap()
    );
    // Verification reads only the signer field before the signature: a body whose rest is junk
    // is a foreign identity or a bad signature, not malformed.
    let junk = [
        vec![0x83],
        uint(1),
        bstr(other.identity().unwrap().as_bytes()),
        tstr("junk"),
    ]
    .concat();
    assert!(matches!(
        dist.verify_configuration(&file_of(&junk)),
        Err(DistError::Configuration(ConfigError::ForeignIdentity))
    ));
    let junk = [vec![0x83], uint(1), bstr(me.as_bytes()), tstr("junk")].concat();
    assert!(matches!(
        dist.verify_configuration(&file_of(&junk)),
        Err(DistError::Configuration(ConfigError::BadSignature))
    ));
}

#[test]
fn ac5_refused_confirmation_signs_nothing() {
    let home = tempfile::tempdir().unwrap();
    let (dist, confirm) = open_with(home.path(), [Decision::Refuse]);
    let body = ConfigBody {
        identity: dist.identity().unwrap(),
        id: [3; 16],
        created_ms: 1,
        entries: vec![],
    };
    assert!(matches!(
        dist.sign_configuration(body),
        Err(DistError::Refused)
    ));
    assert_eq!(confirm.requests.lock().unwrap().len(), 1);
    assert!(!dist.has_signed().unwrap());
    // A body of another identity is refused before the participant is asked.
    let body = ConfigBody {
        identity: PublicKey::from_bytes(&[1; 32]).unwrap(),
        id: [3; 16],
        created_ms: 1,
        entries: vec![],
    };
    assert!(matches!(
        dist.sign_configuration(body),
        Err(DistError::Configuration(ConfigError::ForeignIdentity))
    ));
    assert_eq!(confirm.requests.lock().unwrap().len(), 1);
}

/// Carol publishes `reading-list` 0.1.0; the pin of it, from her live base.
fn carol_pin(carol: &SearchHome, slug_version: &str) -> ConfigPin {
    let key = carol.dist.identity().unwrap();
    let reference: ReleaseRef = format!("{key}/reading-list@{slug_version}")
        .parse()
        .unwrap();
    let info = carol
        .dist
        .channel(&key)
        .unwrap()
        .releases
        .into_iter()
        .find(|r| r.reference == reference)
        .unwrap();
    ConfigPin {
        release: reference,
        entry_id: info.entry,
        package_id: info.release.package,
        base: carol.link(Some("reading-list")),
        approved: vec![],
        bindings: vec![],
    }
}
fn nothing_followed(home: &SearchHome) {
    assert!(home.dist.followed().unwrap().is_empty());
    let follows = home.dir.path().join("dist/follows.json");
    if let Ok(bytes) = std::fs::read(follows) {
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert!(json["channels"].as_object().unwrap().is_empty(), "{json}");
    }
}

#[test]
fn ac6_fetch_pinned_gives_the_exact_release_and_follows_nothing_a49() {
    let carol = SearchHome::new("Carol");
    carol.dist.publish(fixture("0.1.0", false)).unwrap();
    let pinned = carol_pin(&carol, "0.1.0");
    carol.dist.publish(fixture("0.2.0", false)).unwrap();
    let dave = SearchHome::offline("Dave");

    let got = dave.dist.fetch_pinned(&pinned).unwrap();
    assert_eq!(got.info.reference, pinned.release);
    assert_eq!(got.package.id(), pinned.package_id);
    assert_eq!(got.info.entry, pinned.entry_id);
    assert_eq!(got.link, Some(carol.link(Some("reading-list"))));
    nothing_followed(&dave);

    // An approved grant that the release asks for is fine.
    let mut with_grant = pinned.clone();
    with_grant.approved = got.info.release.grants.clone();
    dave.dist.fetch_pinned(&with_grant).unwrap();

    let diff = |pin: &ConfigPin| dave.dist.fetch_pinned(pin).unwrap_err();
    // Absent release.
    let mut absent = pinned.clone();
    absent.release.version = "0.3.0".parse().unwrap();
    assert!(matches!(diff(&absent), PinDifference::Missing { .. }));
    // Another entry id, another package, an approved grant the release does not ask for.
    let mut other_entry = pinned.clone();
    other_entry.entry_id = watane_dist::EntryId::from_bytes([0x42; 32]);
    assert!(matches!(
        diff(&other_entry),
        PinDifference::Mismatched { .. }
    ));
    let mut other_package = pinned.clone();
    other_package.package_id = watane_dist::PackageId::from_bytes([0x42; 32]);
    assert!(matches!(
        diff(&other_package),
        PinDifference::Mismatched { .. }
    ));
    let mut extra = pinned.clone();
    extra.approved = vec![Grant::Manage];
    assert!(matches!(diff(&extra), PinDifference::Mismatched { .. }));
    // An unreachable base.
    let mut dead = pinned.clone();
    dead.base = watane_dist::Link::new(
        carol.dist.identity().unwrap(),
        "http://127.0.0.1:1/",
        Some(&"reading-list".parse().unwrap()),
    )
    .unwrap();
    assert!(matches!(diff(&dead), PinDifference::Unavailable { .. }));
    // A withdrawn release names its reason.
    carol.dist.withdraw(&pinned.release, "found a bug").unwrap();
    let eve = SearchHome::offline("Eve");
    match eve.dist.fetch_pinned(&pinned).unwrap_err() {
        PinDifference::Withdrawn { reason, pin } => {
            assert_eq!(reason, "found a bug");
            assert_eq!(pin, pinned);
        }
        other => panic!("{other:?}"),
    }
    nothing_followed(&dave);
    nothing_followed(&eve);
}

#[test]
fn ac7_a_stale_base_is_missing_never_a_newer_release() {
    let carol = SearchHome::new("Carol");
    carol.dist.publish(fixture("0.1.0", false)).unwrap();
    // A mirror that stops at head 1: profile, release 0.1.0.
    let mirror_dir = tempfile::tempdir().unwrap();
    copy_dir(&carol.dist.site_dir(), mirror_dir.path());
    let mirror = TestHost::serve(mirror_dir.path());
    carol.dist.publish(fixture("0.2.0", false)).unwrap();
    let newest = carol_pin(&carol, "0.2.0");
    let stale = |pin: &ConfigPin| ConfigPin {
        base: watane_dist::Link::new(
            carol.dist.identity().unwrap(),
            &mirror.url,
            Some(&"reading-list".parse().unwrap()),
        )
        .unwrap(),
        ..pin.clone()
    };

    // A home that holds more than the mirror serves: the mirror is behind.
    let dave = SearchHome::offline("Dave");
    dave.dist.fetch_pinned(&newest).unwrap();
    match dave.dist.fetch_pinned(&stale(&newest)).unwrap_err() {
        PinDifference::Missing { cause, .. } => assert!(cause.contains("stale"), "{cause}"),
        other => panic!("{other:?}"),
    }
    // A fresh home reads only the mirror: the pinned entry is not there.
    let eve = SearchHome::offline("Eve");
    assert!(matches!(
        eve.dist.fetch_pinned(&stale(&newest)).unwrap_err(),
        PinDifference::Missing { .. }
    ));
    // The older release the mirror does serve is still exactly what its pin names.
    let old = stale(&carol_pin(&carol, "0.1.0"));
    let got = eve.dist.fetch_pinned(&old).unwrap();
    assert_eq!(got.info.reference, old.release);
    nothing_followed(&eve);
}
fn copy_dir(from: &Path, to: &Path) {
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let target = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            std::fs::create_dir_all(&target).unwrap();
            copy_dir(&e.path(), &target);
        } else {
            std::fs::copy(e.path(), target).unwrap();
        }
    }
}

#[test]
fn ac8_pin_for_gives_entry_id_and_the_followed_base() {
    let carol = SearchHome::new("Carol");
    carol.dist.publish(fixture("0.1.0", false)).unwrap();
    let dave = SearchHome::offline("Dave");
    let fetched = dave
        .dist
        .open_link(&carol.link(Some("reading-list")))
        .unwrap();
    let release = fetched.info.reference.clone();
    let pin = dave.dist.pin_for(&release).unwrap();
    assert_eq!(pin.release, release);
    assert_eq!(pin.entry_id, fetched.info.entry);
    assert_eq!(pin.package_id, fetched.package.id());
    assert_eq!(pin.base.base(), fetched.link.unwrap().base());
    assert_eq!(pin.base.channel(), carol.dist.identity().unwrap());
    assert!(pin.approved.is_empty() && pin.bindings.is_empty());
    let unknown: ReleaseRef = format!("{}/reading-list@9.9.9", carol.dist.identity().unwrap())
        .parse()
        .unwrap();
    assert!(matches!(
        dave.dist.pin_for(&unknown),
        Err(DistError::UnknownRelease { release }) if release == unknown
    ));
}

#[test]
fn ac3_every_grant_kind_decodes_and_the_bounds_are_exact() {
    let home = tempfile::tempdir().unwrap();
    let (dist, _) = open_with(home.path(), []);
    let ok = |entries: Vec<Vec<u8>>| body_with(&pub_bytes(), entries);
    let a = e(1, "alpha");
    // pkg 7.2: each tag, read back as pkg names it.
    let mut all = e(1, "alpha");
    all.approved = [
        arr(vec![uint(0)]),
        arr(vec![uint(1), tstr("example.com")]),
        arr(vec![uint(2), tstr("mods:beta/b@1.0.0"), bstr(&pk(1))]),
        arr(vec![uint(3), tstr("mods:beta/e@1.0.0"), bstr(&pk(1))]),
    ]
    .into_iter()
    .chain((4..=10).map(|tag| arr(vec![uint(tag)])))
    .collect();
    let body = dist
        .decode_configuration(&file_of(&ok(vec![entry(&all)])))
        .unwrap();
    let names: Vec<String> = body.entries[0]
        .approved
        .iter()
        .map(ToString::to_string)
        .collect();
    let k = key_text(1);
    assert_eq!(
        names,
        [
            "storage".to_string(),
            "http example.com".into(),
            format!("call mods:beta/b@1.0.0 from {k}/beta"),
            format!("subscribe mods:beta/e@1.0.0 from {k}/beta"),
            "manage".into(),
            "claude-code".into(),
            "claude-code-shell".into(),
            "followed-keys".into(),
            "identity-sign".into(),
            "picked-folder".into(),
            "followed-read".into(),
        ]
    );
    for (name, grant) in [
        ("a call of its own slug", "mods:alpha/a@1.0.0"),
        ("an interface outside mods", "wasi:http/handler@1.0.0"),
    ] {
        let mut x = e(1, "alpha");
        x.approved = vec![arr(vec![uint(2), tstr(grant), bstr(&pk(1))])];
        assert_eq!(
            decode(&dist, ok(vec![entry(&x)])),
            ConfigError::Malformed,
            "{name}"
        );
    }
    let mut env = e(1, "alpha");
    env.approved = vec![arr(vec![uint(11), tstr("WATANE_VAULT_")])];
    let body = dist
        .decode_configuration(&file_of(&ok(vec![entry(&env)])))
        .unwrap();
    assert_eq!(
        body.entries[0].approved,
        [Grant::Env {
            prefix: "WATANE_VAULT_".into()
        }]
    );
    env.approved = vec![arr(vec![uint(11), tstr("GITHUB_")])];
    assert_eq!(decode(&dist, ok(vec![entry(&env)])), ConfigError::Malformed);
    let mut any = e(1, "alpha");
    any.approved = vec![arr(vec![uint(12)])];
    let body = dist
        .decode_configuration(&file_of(&ok(vec![entry(&any)])))
        .unwrap();
    assert_eq!(body.entries[0].approved, [Grant::HttpAny]);
    any.approved = vec![arr(vec![uint(12), tstr("extra")])];
    assert_eq!(decode(&dist, ok(vec![entry(&any)])), ConfigError::Malformed);
    // 90 grants pass, 91 do not (storage and hosts h000.., ascending).
    let grants = |n: usize| {
        let mut x = e(1, "alpha");
        x.approved = std::iter::once(arr(vec![uint(0)]))
            .chain((1..n).map(|i| arr(vec![uint(1), tstr(&format!("h{i:03}.example"))])))
            .collect();
        ok(vec![entry(&x)])
    };
    decode_ok(&dist, grants(90));
    assert_eq!(decode(&dist, grants(91)), ConfigError::Malformed);
    // 256 bindings pass, 257 do not (distinct interfaces, all bound to `alpha`).
    let bindings = |n: usize| {
        let mut c = e(2, "gamma");
        c.bindings = (0..n)
            .map(|i| binding(&format!("mods:alpha/i{i:03}@1.0.0"), &a))
            .collect();
        ok(vec![entry(&a), entry(&c)])
    };
    decode_ok(&dist, bindings(256));
    assert_eq!(decode(&dist, bindings(257)), ConfigError::Malformed);
    // 256 entries pass, 257 do not.
    let entries = |n: usize| {
        let slugs: Vec<String> = (0..n).map(|i| format!("m{i:03}")).collect();
        ok(slugs
            .iter()
            .map(|s| entry(&e(1, Box::leak(s.clone().into_boxed_str()))))
            .collect())
    };
    decode_ok(&dist, entries(256));
    assert_eq!(decode(&dist, entries(257)), ConfigError::Malformed);
    // A file of exactly 1 MiB is read (its indefinite body is the refusal); one byte more is not.
    let sized = |len: usize| {
        let body = [vec![0x9f], vec![0; len - 76 - 1]].concat();
        let file = file_of(&body);
        assert_eq!(file.len(), len);
        file
    };
    assert_eq!(
        dist.decode_configuration(&sized(1 << 20)),
        Err(ConfigError::NotCanonical)
    );
    assert_eq!(
        dist.decode_configuration(&sized((1 << 20) + 1)),
        Err(ConfigError::Malformed)
    );
}

#[test]
fn ac5_an_oversized_body_is_refused_before_asking() {
    let home = tempfile::tempdir().unwrap();
    let (dist, confirm) = open_with(home.path(), [Decision::Approve]);
    let mut big = pin(&dist, "alpha", "1.0.0", 0xaa, "http://127.0.0.1:8080/mods/");
    big.bindings = (0..256)
        .map(|i| ConfigBinding {
            interface: format!("mods:alpha/i{i:03}{}@1.0.0", "x".repeat(4096)),
            provider: big.release.clone(),
            entry_id: big.entry_id,
        })
        .collect();
    let body = ConfigBody {
        identity: dist.identity().unwrap(),
        id: [3; 16],
        created_ms: 1,
        entries: vec![big],
    };
    assert!(matches!(
        dist.sign_configuration(body),
        Err(DistError::Configuration(ConfigError::Malformed))
    ));
    assert!(confirm.requests.lock().unwrap().is_empty());
    assert!(!dist.has_signed().unwrap());
}

#[test]
fn ac6_a_missing_package_is_missing_and_a_refused_base_unavailable() {
    let carol = SearchHome::new("Carol");
    carol.dist.publish(fixture("0.1.0", false)).unwrap();
    let pinned = carol_pin(&carol, "0.1.0");
    let key = carol.dist.identity().unwrap();
    let slug = "reading-list".parse().unwrap();
    // A base that serves no channel at all is a failed read, not a missing release.
    let mut nowhere = pinned.clone();
    nowhere.base =
        watane_dist::Link::new(key, &format!("{}nothing/", carol.url), Some(&slug)).unwrap();
    let fay = SearchHome::offline("Fay");
    assert!(matches!(
        fay.dist.fetch_pinned(&nowhere).unwrap_err(),
        PinDifference::Unavailable { .. }
    ));
    // The 5.9 listed policy holds for the signed base: a local address is refused unread.
    let strict_dir = tempfile::tempdir().unwrap();
    let strict = Dist::open(
        strict_dir.path(),
        Arc::new(RecordingConfirm::new([])),
        fast_options(),
    )
    .unwrap();
    match strict.fetch_pinned(&pinned).unwrap_err() {
        PinDifference::Unavailable { cause, .. } => assert!(cause.contains("local"), "{cause}"),
        other => panic!("{other:?}"),
    }
    // The channel names the release, but its package is gone from the base.
    std::fs::remove_file(
        carol
            .dist
            .site_dir()
            .join(format!("packages/{}", pinned.package_id)),
    )
    .unwrap();
    assert!(matches!(
        fay.dist.fetch_pinned(&pinned).unwrap_err(),
        PinDifference::Missing { .. }
    ));
    nothing_followed(&fay);
}
