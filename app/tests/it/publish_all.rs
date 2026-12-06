//! `POST /api/publish-all` and the key of `GET /api/releases` (TECHNICAL 8.1.1, 8.1.2; F-PUB-9).

#![allow(clippy::unwrap_used, reason = "tests may panic")]

use axum::body::{Body, to_bytes};
use axum::http::Request;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;
use watane_dist::{Decision, Dist, SignRequest};

use crate::api::api_support::{Site, StatementOf};

const ORDER: &str = "application/vnd.watane.publish-order";

/// Records every request; refuses the release request that has the given 0-based place.
struct Script {
    kinds: Mutex<Vec<String>>,
    refuse_release: Option<usize>,
    approve_list: bool,
}
impl Script {
    fn new(refuse_release: Option<usize>, approve_list: bool) -> Arc<Self> {
        Arc::new(Self {
            kinds: Mutex::new(vec![]),
            refuse_release,
            approve_list,
        })
    }
    fn kinds(&self) -> Vec<String> {
        self.kinds.lock().unwrap().clone()
    }
}
impl watane_dist::Confirm for Script {
    fn confirm(&self, request: &SignRequest) -> Decision {
        let kind = request.statement().kind().to_owned();
        let mut kinds = self.kinds.lock().unwrap();
        let place = kinds.iter().filter(|k| *k == "release").count();
        kinds.push(kind.clone());
        let refuse = match kind.as_str() {
            "release" => self.refuse_release == Some(place),
            "list" => !self.approve_list,
            _ => false,
        };
        if refuse {
            Decision::Refuse
        } else {
            Decision::Approve
        }
    }
}

fn open(home: &std::path::Path, confirm: Arc<Script>) -> Arc<Dist> {
    let dist = Arc::new(
        Dist::open(
            home,
            confirm,
            watane_dist::Options {
                listed_local: true,
                ..Default::default()
            },
        )
        .unwrap(),
    );
    dist.set_name("Pat").unwrap();
    dist
}

fn fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// A fixture packed with a `deps.json` that names `key` as the publisher of its provider.
fn pack_with(name: &str, provider: Option<&str>, key: &str) -> Vec<u8> {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join(name);
    fn copy(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let dest = to.join(entry.file_name());
            if entry.path().is_dir() {
                copy(&entry.path(), &dest);
            } else {
                std::fs::copy(entry.path(), dest).unwrap();
            }
        }
    }
    copy(&fixture(name), &root);
    if let Some(provider) = provider {
        std::fs::write(
            root.join("deps.json"),
            json!({ format!("mods:{provider}"): key }).to_string(),
        )
        .unwrap();
    }
    watane_host::watane_pkg::pack(&root, false)
        .unwrap()
        .into_bytes()
}

/// a = ratings, b = stats (calls a), c = report (calls b).
fn chain(key: &str) -> [Vec<u8>; 3] {
    [
        pack_with("ratings", None, key),
        pack_with("stats", Some("ratings"), key),
        pack_with("report", Some("stats"), key),
    ]
}

fn order(packages: &[Vec<u8>]) -> Vec<u8> {
    let mut body = Vec::new();
    for p in packages {
        body.extend((p.len() as u64).to_be_bytes());
        body.extend(p);
    }
    body
}

async fn send(
    dist: Option<Arc<Dist>>,
    method: &str,
    content_type: &str,
    body: Vec<u8>,
    links: Option<&str>,
) -> (u16, axum::http::HeaderMap, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri("/api/publish-all")
        .header("content-type", content_type);
    if let Some(links) = links {
        request = request.header("Watane-Provider-Links", links);
    }
    let response = watane_app::api::router(dist)
        .oneshot(request.body(Body::from(body)).unwrap())
        .await
        .unwrap();
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        headers,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn releases(dist: &Arc<Dist>) -> Value {
    let response = watane_app::api::router(Some(Arc::clone(dist)))
        .oneshot(Request::get("/api/releases").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 200);
    serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap()
}

#[tokio::test]
async fn ac1_releases_answers_the_own_key() {
    let home = tempfile::tempdir().unwrap();
    let dist = open(home.path(), Script::new(None, true));
    let body = releases(&dist).await;
    assert_eq!(body["key"], dist.identity().unwrap().to_string());
    assert_eq!(body["releases"], json!([]));
    // A keyless home still answers 409 `no_identity` (8.1.1): its key is never null.
    let keyless_home = tempfile::tempdir().unwrap();
    let keyless = Arc::new(Dist::open_keyless(keyless_home.path(), Default::default()).unwrap());
    let response = watane_app::api::router(Some(keyless))
        .oneshot(Request::get("/api/releases").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 409);
}

#[tokio::test]
async fn ac2_three_in_order_each_asked() {
    let home = tempfile::tempdir().unwrap();
    let confirm = Script::new(None, true);
    let dist = open(home.path(), Arc::clone(&confirm));
    let key = dist.identity().unwrap().to_string();
    confirm.kinds.lock().unwrap().clear();
    let (status, _, body) = send(
        Some(Arc::clone(&dist)),
        "POST",
        ORDER,
        order(&chain(&key)),
        None,
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["stopped"], Value::Null);
    let published = body["published"].as_array().unwrap();
    assert_eq!(published.len(), 3);
    for (entry, slug) in published.iter().zip(["ratings", "stats", "report"]) {
        let release = entry["release"].as_str().unwrap();
        assert!(release.starts_with(&format!("{key}/{slug}@")), "{release}");
        assert_eq!(entry["providers"], json!([]));
    }
    assert_eq!(confirm.kinds(), ["release"; 3]);
    let listed = releases(&dist).await;
    assert_eq!(listed["releases"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn ac3_declined_second_stops_the_order() {
    let home = tempfile::tempdir().unwrap();
    let confirm = Script::new(Some(1), true);
    let dist = open(home.path(), Arc::clone(&confirm));
    let key = dist.identity().unwrap().to_string();
    confirm.kinds.lock().unwrap().clear();
    let (status, _, body) = send(
        Some(Arc::clone(&dist)),
        "POST",
        ORDER,
        order(&chain(&key)),
        None,
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["published"].as_array().unwrap().len(), 1);
    assert_eq!(body["stopped"]["index"], 1);
    assert_eq!(body["stopped"]["error"]["code"], "refused");
    assert_eq!(confirm.kinds(), ["release"; 2]);
    assert_eq!(
        releases(&dist).await["releases"].as_array().unwrap().len(),
        1
    );
}

#[tokio::test]
async fn ac4_other_failures_stop_with_their_code() {
    let home = tempfile::tempdir().unwrap();
    let confirm = Script::new(None, true);
    let dist = open(home.path(), Arc::clone(&confirm));
    let key = dist.identity().unwrap().to_string();
    let [a, b, c] = chain(&key);
    dist.publish(a.clone()).unwrap();
    confirm.kinds.lock().unwrap().clear();
    let (status, _, body) = send(
        Some(Arc::clone(&dist)),
        "POST",
        ORDER,
        order(&[a, b.clone(), c.clone()]),
        None,
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["published"], json!([]));
    assert_eq!(body["stopped"]["index"], 0);
    assert_eq!(body["stopped"]["error"]["code"], "version_exists");
    assert!(
        confirm.kinds().is_empty(),
        "nothing after the stop is asked"
    );
    let (_, _, body) = send(
        Some(Arc::clone(&dist)),
        "POST",
        ORDER,
        order(&[b, vec![1, 2, 3], c]),
        None,
    )
    .await;
    assert_eq!(body["published"].as_array().unwrap().len(), 1);
    assert_eq!(body["stopped"]["index"], 1);
    assert_eq!(body["stopped"]["error"]["code"], "invalid_package");
    assert_eq!(confirm.kinds(), ["release"], "only b is asked");
}

#[tokio::test]
async fn ac5_framing_refusals_ask_and_publish_nothing() {
    let home = tempfile::tempdir().unwrap();
    let confirm = Script::new(None, true);
    let dist = open(home.path(), Arc::clone(&confirm));
    let key = dist.identity().unwrap().to_string();
    confirm.kinds.lock().unwrap().clear();
    let [a, ..] = chain(&key);
    let good = order(std::slice::from_ref(&a));
    let mut trailing = good.clone();
    trailing.push(7);
    let mut cut = good.clone();
    cut.pop();
    let mut zero = good.clone();
    zero.extend(0u64.to_be_bytes());
    zero.push(1);
    let mut past = good.clone();
    past[..8].copy_from_slice(&(a.len() as u64 + 1).to_be_bytes());
    let mut huge = good.clone();
    huge[..8].copy_from_slice(&u64::MAX.to_be_bytes());
    let huge_again = huge.clone();
    let many = order(&vec![vec![1u8]; 34]);
    let cases = [
        ("wrong type", "application/octet-stream", good.clone(), None),
        ("empty", ORDER, vec![], None),
        ("zero length", ORDER, order(&[vec![]]), None),
        ("zero after one", ORDER, zero, None),
        ("past the end", ORDER, past, None),
        ("cut short", ORDER, cut, None),
        ("huge length", ORDER, huge, None),
        ("short length field", ORDER, vec![0, 0, 1], None),
        ("trailing", ORDER, trailing, None),
        ("34 entries", ORDER, many, None),
        ("bad header", ORDER, good.clone(), Some("bad")),
    ];
    for (name, content, body, links) in cases {
        let (status, _, answer) = send(Some(Arc::clone(&dist)), "POST", content, body, links).await;
        assert_eq!(status, 400, "{name}: {answer}");
        assert_eq!(answer["error"]["code"], "bad_request", "{name}");
    }
    // A length over `MAX_PACKAGE_BYTES` is refused as such, before the bytes are counted.
    let (_, _, answer) = send(Some(Arc::clone(&dist)), "POST", ORDER, huge_again, None).await;
    let message = answer["error"]["message"].as_str().unwrap();
    assert!(message.contains("has length"), "{message}");
    assert!(confirm.kinds().is_empty());
    assert!(
        releases(&dist).await["releases"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    let (status, _, answer) = send(
        Some(Arc::clone(&dist)),
        "POST",
        ORDER,
        vec![0; 67_108_865],
        None,
    )
    .await;
    assert_eq!(
        (status, answer["error"]["code"].as_str()),
        (413, Some("too_large"))
    );
    let (status, _, answer) = send(None, "POST", ORDER, good.clone(), None).await;
    assert_eq!(
        (status, answer["error"]["code"].as_str()),
        (503, Some("unavailable"))
    );
    for method in ["GET", "PUT", "DELETE"] {
        let (status, headers, answer) =
            send(Some(Arc::clone(&dist)), method, ORDER, vec![], None).await;
        assert_eq!(status, 405, "{method}");
        assert_eq!(headers["allow"], "POST");
        assert_eq!(answer["error"]["code"], "method_not_allowed");
    }
    // A repeated `Watane-Provider-Links` header is refused (8.1), though each value parses.
    let one = format!("watane:{key}@https://example.org/mods/#ratings");
    let repeated = |times: usize| {
        let mut request = Request::post("/api/publish-all").header("content-type", ORDER);
        for _ in 0..times {
            request = request.header("Watane-Provider-Links", one.as_str());
        }
        watane_app::api::router(Some(Arc::clone(&dist)))
            .oneshot(request.body(Body::from(good.clone())).unwrap())
    };
    let response = repeated(2).await.unwrap();
    assert_eq!(response.status().as_u16(), 400);
    assert!(confirm.kinds().is_empty());
    assert_eq!(repeated(1).await.unwrap().status().as_u16(), 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac6_provider_listing_runs_per_package_and_a_refusal_does_not_stop() {
    let carol_home = tempfile::tempdir().unwrap();
    let carol = open(carol_home.path(), Script::new(None, true));
    let site = Site::serve(carol.site_dir()).await;
    carol.set_site_url(&site.base).unwrap();
    let link = carol
        .publish(pack_with("reading-list", None, ""))
        .unwrap()
        .link
        .unwrap();
    let carol_key = carol.identity().unwrap().to_string();
    let home = tempfile::tempdir().unwrap();
    let confirm = Script::new(None, false);
    let dave = open(home.path(), Arc::clone(&confirm));
    let dave_key = dave.identity().unwrap().to_string();
    confirm.kinds.lock().unwrap().clear();
    let packages = [
        pack_with("recommendations", Some("reading-list"), &carol_key),
        pack_with("ratings", None, &dave_key),
    ];
    let (status, _, body) = send(
        Some(Arc::clone(&dave)),
        "POST",
        ORDER,
        order(&packages),
        Some(&link.to_string()),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["stopped"], Value::Null);
    assert_eq!(
        body["published"][0]["providers"],
        json!([{"provider":format!("{carol_key}/reading-list"),"listed":false}])
    );
    assert_eq!(body["published"][1]["providers"], json!([]));
    assert_eq!(confirm.kinds(), ["release", "list", "release"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac7_a_follower_plans_the_last_release_with_its_providers() {
    use watane_host::{Host, Mode, Source};
    let home = tempfile::tempdir().unwrap();
    let dist = open(home.path(), Script::new(None, true));
    let site = Site::serve(dist.site_dir()).await;
    dist.set_site_url(&site.base).unwrap();
    let key = dist.identity().unwrap().to_string();
    let (status, _, body) = send(
        Some(Arc::clone(&dist)),
        "POST",
        ORDER,
        order(&chain(&key)),
        None,
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let link = body["published"][2]["link"].as_str().unwrap().to_owned();

    let second = tempfile::tempdir().unwrap();
    let follower = open(second.path(), Script::new(None, true));
    let host_home = tempfile::tempdir().unwrap();
    let host = Host::open(host_home.path(), Mode::Preview, Default::default()).unwrap();
    follower.follow(&dist.own_link(None).unwrap()).unwrap();
    let last = follower.open_link(&link.parse().unwrap()).unwrap();
    let mut held = vec![(last.package.clone(), last.entry.clone())];
    let mut seen = vec![last.info.reference.to_string()];
    loop {
        let sources = held
            .iter()
            .map(|(package, entry)| Source::Release {
                package: package.clone(),
                entry: entry.clone(),
            })
            .collect();
        let plan = host.plan(sources).unwrap_or_else(|e| panic!("{e}"));
        let Some(missing) = plan.missing().first() else {
            break;
        };
        let release = missing.release.clone().expect("a release is named");
        let consumer = dist.identity();
        let fetched = follower.fetch_for(&release, consumer.as_ref()).unwrap();
        seen.push(fetched.info.reference.to_string());
        held.push((fetched.package, fetched.entry));
    }
    let slugs: Vec<_> = seen
        .iter()
        .map(|r| r.split('/').nth(1).unwrap().split('@').next().unwrap())
        .collect();
    assert_eq!(slugs, ["report", "stats", "ratings"]);
}
