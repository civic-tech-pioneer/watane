//! The local API's publish and fetch routes, one request at a time without a window (TECHNICAL 11, S13, S27).

#![allow(clippy::unwrap_used, reason = "tests may panic")]

use axum::body::{Body, to_bytes};
use axum::http::Request;
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

#[allow(
    dead_code,
    clippy::duplicate_mod,
    reason = "api.rs loads the same stand-ins and uses other helpers of them"
)]
#[path = "../support/api.rs"]
mod api_support;
use api_support::{Recording, Site, StatementOf, open};

struct Refuse;
impl watane_dist::Confirm for Refuse {
    fn confirm(&self, _: &watane_dist::SignRequest) -> watane_dist::Decision {
        watane_dist::Decision::Refuse
    }
}
fn package() -> Vec<u8> {
    watane_host::watane_pkg::pack(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/reading-list"),
        false,
    )
    .unwrap()
    .as_bytes()
    .to_vec()
}
async fn send(
    dist: Option<Arc<watane_dist::Dist>>,
    method: &str,
    path: &str,
    content: &str,
    body: Vec<u8>,
) -> (u16, Value) {
    let response = watane_app::api::router(dist)
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("content-type", content)
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or_else(|_| json!(bytes.len())),
    )
}

#[tokio::test(flavor = "multi_thread")]
// APP-F-32
async fn s13_publish_asks_dist_for_consent_and_answers_release_site_and_link_app_f_32() {
    let home = tempfile::tempdir().unwrap();
    let confirm = Recording::new(true);
    let dist = open(home.path(), Arc::clone(&confirm), false);
    let site = Site::serve(dist.site_dir()).await;
    dist.set_site_url(&site.base).unwrap();
    let (status, body) = send(
        Some(Arc::clone(&dist)),
        "POST",
        "/api/publish",
        "application/octet-stream",
        package(),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let key = dist.identity().unwrap();
    assert_eq!(body["release"], format!("{key}/reading-list@0.1.0"));
    assert_eq!(body["site"], json!(dist.site_dir()));
    assert_eq!(
        body["link"],
        format!("watane:{key}@{}#reading-list", site.base)
    );
    // The consent view was asked, once, for the release.
    let asked: Vec<_> = confirm
        .requests
        .lock()
        .unwrap()
        .iter()
        .map(|r| r.statement().kind())
        .collect();
    assert_eq!(asked, ["release"]);
    // A refusal publishes nothing and answers with the refusal.
    let refused_home = tempfile::tempdir().unwrap();
    let refused = Arc::new(
        watane_dist::Dist::open(refused_home.path(), Arc::new(Refuse), Default::default()).unwrap(),
    );
    let (status, body) = send(
        Some(Arc::clone(&refused)),
        "POST",
        "/api/publish",
        "application/octet-stream",
        package(),
    )
    .await;
    assert_eq!((status, &body["error"]["code"]), (403, &json!("refused")));
    assert!(!refused.site_dir().join("head").exists());
}

#[tokio::test(flavor = "multi_thread")]
// APP-F-48
async fn s27_fetch_by_link_answers_the_package_and_changes_nothing_app_f_48() {
    let carol_home = tempfile::tempdir().unwrap();
    let carol = open(carol_home.path(), Recording::new(true), true);
    let site = Site::serve(carol.site_dir()).await;
    carol.set_site_url(&site.base).unwrap();
    let bytes = package();
    let published = carol.publish(bytes.clone()).unwrap();
    let link = published.link.unwrap().to_string();
    let home = tempfile::tempdir().unwrap();
    let confirm = Recording::new(true);
    let dist = open(home.path(), Arc::clone(&confirm), true);
    let (status, body) = send(
        Some(Arc::clone(&dist)),
        "POST",
        "/api/fetch",
        "application/json",
        serde_json::to_vec(&json!({"link":link})).unwrap(),
    )
    .await;
    // The body is the package itself, not JSON: its length is what `send` returns.
    assert_eq!(status, 200, "{body}");
    assert_eq!(body, json!(bytes.len()));
    // Nothing was signed, followed or installed.
    assert!(confirm.requests.lock().unwrap().is_empty());
    assert!(!home.path().join("dist/follows.json").exists());
    assert!(!home.path().join("mods").exists());
    // Both, neither and a null pair are refused with the same words.
    for body in [
        json!({"link":link,"release":published.info.reference.to_string()}),
        json!({}),
        json!({"link":null,"release":null}),
    ] {
        let (status, answer) = send(
            Some(Arc::clone(&dist)),
            "POST",
            "/api/fetch",
            "application/json",
            serde_json::to_vec(&body).unwrap(),
        )
        .await;
        assert_eq!(status, 400, "{body}");
        assert_eq!(
            answer["error"],
            json!({"code":"bad_request","message":"give link or release"})
        );
    }
    // A body that is not JSON keeps the parser's words after the same prefix.
    let (status, answer) = send(
        Some(Arc::clone(&dist)),
        "POST",
        "/api/fetch",
        "application/json",
        b"{".to_vec(),
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(answer["error"]["code"], "bad_request");
    assert!(
        answer["error"]["message"]
            .as_str()
            .unwrap()
            .starts_with("give link or release: "),
        "{answer}"
    );
    // A wrong method answers 405 in the common envelope.
    let (status, answer) = send(Some(dist), "GET", "/api/fetch", "application/json", vec![]).await;
    assert_eq!(status, 405);
    assert_eq!(answer["error"]["code"], "method_not_allowed");
    assert!(!answer["error"]["message"].as_str().unwrap().is_empty());
}
