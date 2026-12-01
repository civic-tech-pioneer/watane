//! Loopback issuer and browser for the ChatGPT sign-in tests (TECHNICAL 19.6).
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use axum::extract::{Form, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::rand::SystemRandom;
use ring::{digest, signature};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::{Ipv4Addr, TcpListener};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::oneshot;

const MODULUS: &str = concat!(
    "1rGdNxU4-i3yWiSIMY6cbor36wAm1QMF7u_E8skbgu4ddGAC0tdqhg7chBB_CIwvF",
    "FfjV_9qNZp1Mws30O63TL99_ojndiH-9MfipuSeSNetTt1gY72qEQq34N8Tw1Pn",
    "351HdkYRJbwoY3F_q0rsI6Ro4cBUMw03hB6haSmaIKptICry_tLR-ncneLq8aE0",
    "nZE1S1bElksCFIbh0_sLK-lFklgZIaDoF5oZNlqXr2ie6WYzRMUbTiouhpdp8Hu",
    "ICsAKJcCqZkW_4q2ukWcUXBWIedC_NJZw94YmnO2wvpgT0TZYdOYvIkTe_WgDO",
    "tGRHJ0j_mbw57ERaXDRKjypR_w",
);

#[derive(Clone, Copy, Debug, Default)]
pub enum TokenFault {
    #[default]
    None,
    Signature,
    Issuer,
    Audience,
    Nonce,
    Expired,
    Algorithm,
    /// The token answer leaves out `chatgpt.tokens.use.direct`.
    MissingScope,
    /// The authorization answer is `error=access_denied`.
    AccessDenied,
    /// A registration callback without a client id.
    NoClient,
    /// A registration callback whose client id does not start with `oaiapp_`.
    BadClient,
    /// A callback for another client than the one asked for.
    OtherClient,
    /// The token endpoint refuses a first sign-in's exchange with `invalid_grant`.
    ExchangeInvalidGrant,
    /// The token endpoint answers a first sign-in's exchange with a 500.
    ExchangeServerError,
    /// The token endpoint refuses any exchange with a 401 `invalid_client`.
    ExchangeInvalidClient,
    /// The authorization answer carries another `state`.
    WrongState,
    /// An ID token for another `sub`.
    OtherSub,
    /// The refresh is refused with `invalid_grant`.
    RefreshInvalidGrant,
    /// The refresh answer holds no `refresh_token`.
    RefreshNoRotation,
    /// `aud` is a list of the client alone (accepted).
    AudienceList,
    /// `aud` is a list of the client and another one (refused).
    AudienceListExtra,
    /// The auth object has no `chatgpt_plan_type`.
    NoPlan,
    /// The ID token has no auth object.
    NoAuth,
    /// The auth object's `chatgpt_plan_type` is `""`.
    EmptyPlan,
    /// The ID token's `sub` is `""`.
    EmptySub,
}

/// The client id the stand-in issues to a registration.
pub const ISSUED_CLIENT: &str = "oaiapp_stand-in";

#[derive(Debug)]
struct Authorization {
    query: HashMap<String, String>,
    /// The client id the exchange and the ID token's `aud` must carry.
    issued: String,
}

#[derive(Debug)]
struct Inner {
    issuer: String,
    authorization: Mutex<Option<Authorization>>,
    fault: Mutex<TokenFault>,
    jwks_hits: AtomicUsize,
    refreshes: AtomicUsize,
    authorize_log: Mutex<Vec<HashMap<String, String>>>,
    token_log: Mutex<Vec<HashMap<String, String>>>,
}

#[derive(Debug)]
pub struct Issuer {
    pub url: String,
    inner: Arc<Inner>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Issuer {
    pub fn start() -> Self {
        Self::with_fault(TokenFault::None)
    }

    pub fn with_fault(fault: TokenFault) -> Self {
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        socket.set_nonblocking(true).unwrap();
        let url = format!("http://{}", socket.local_addr().unwrap());
        let inner = Arc::new(Inner {
            issuer: url.clone(),
            authorization: Mutex::new(None),
            fault: Mutex::new(fault),
            jwks_hits: AtomicUsize::new(0),
            refreshes: AtomicUsize::new(0),
            authorize_log: Mutex::new(Vec::new()),
            token_log: Mutex::new(Vec::new()),
        });
        let app = Router::new()
            .route("/.well-known/openid-configuration", get(discovery))
            .route("/authorize", get(authorize))
            .route("/token", post(token))
            .route("/keys", get(keys))
            .with_state(Arc::clone(&inner));
        let (stop, stopped) = oneshot::channel();
        let thread = thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async move {
                    axum::serve(tokio::net::TcpListener::from_std(socket).unwrap(), app)
                        .with_graceful_shutdown(async move {
                            let _ = stopped.await;
                        })
                        .await
                        .unwrap();
                });
        });
        Self {
            url,
            inner,
            stop: Some(stop),
            thread: Some(thread),
        }
    }

    pub fn follow(&self, url: &str) {
        assert!(url.starts_with(&format!("{}/authorize?", self.url)));
        let body = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap()
            .get(url)
            .send()
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .unwrap();
        // The page of an accepted answer, or the one of a refused answer (19.1, step 3).
        assert!(
            body == "You can return to watane."
                || body == "Sign-in did not finish. Return to watane to see why.",
            "{body}"
        );
    }

    pub fn set_fault(&self, fault: TokenFault) {
        *self.inner.fault.lock().unwrap() = fault;
    }

    /// The query of each authorization request, in order.
    pub fn authorize_requests(&self) -> Vec<HashMap<String, String>> {
        self.inner.authorize_log.lock().unwrap().clone()
    }

    /// The form of each token request (exchange and refresh), in order.
    pub fn token_requests(&self) -> Vec<HashMap<String, String>> {
        self.inner.token_log.lock().unwrap().clone()
    }

    pub fn refreshes(&self) -> usize {
        self.inner.refreshes.load(Ordering::Relaxed)
    }

    pub fn jwks_hits(&self) -> usize {
        self.inner.jwks_hits.load(Ordering::Relaxed)
    }
}

impl Drop for Issuer {
    fn drop(&mut self) {
        let _ = self.stop.take().unwrap().send(());
        self.thread.take().unwrap().join().unwrap();
    }
}

async fn discovery(State(inner): State<Arc<Inner>>) -> Json<Value> {
    let issuer = &inner.issuer;
    Json(json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/authorize"),
        "token_endpoint": format!("{issuer}/token"),
        "jwks_uri": format!("{issuer}/keys"),
    }))
}

async fn authorize(
    State(inner): State<Arc<Inner>>,
    Query(query): Query<HashMap<String, String>>,
) -> Redirect {
    inner.authorize_log.lock().unwrap().push(query.clone());
    let fault = *inner.fault.lock().unwrap();
    assert_eq!(query["response_type"], "code");
    assert_eq!(
        query["scope"],
        "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct"
    );
    assert_eq!(query["resource"], "https://api.openai.com/v1");
    assert_eq!(query["code_challenge_method"], "S256");
    assert_eq!(query["state"].len(), 32);
    assert_eq!(query["nonce"].len(), 32);
    let mut redirect = tauri::Url::parse(&query["redirect_uri"]).unwrap();
    assert_eq!(redirect.scheme(), "http");
    assert_eq!(redirect.host_str(), Some("127.0.0.1"));
    assert_eq!(redirect.path(), "/auth/callback");
    let registering = query["client_id"] == "dynamic_agent_client";
    let issued = if registering {
        assert_eq!(query["agent_name_hint"], "watane");
        assert!(query["ext_agent_host_id"].starts_with("urn:uuid:"));
        ISSUED_CLIENT.to_owned()
    } else {
        assert!(!query.contains_key("agent_name_hint"));
        assert!(!query.contains_key("ext_agent_host_id"));
        query["client_id"].clone()
    };
    {
        let mut pairs = redirect.query_pairs_mut();
        let state = if matches!(fault, TokenFault::WrongState) {
            "wrong-state"
        } else {
            &query["state"]
        };
        pairs.append_pair("state", state);
        match fault {
            TokenFault::AccessDenied => {
                pairs.append_pair("error", "access_denied");
            }
            _ => {
                pairs.append_pair("code", "test-code");
                match fault {
                    TokenFault::NoClient => {}
                    TokenFault::BadClient => {
                        pairs.append_pair("client_id", "not-issued");
                    }
                    TokenFault::OtherClient => {
                        pairs.append_pair("client_id", "oaiapp_other");
                    }
                    _ if registering => {
                        pairs.append_pair("client_id", &issued);
                    }
                    _ => {}
                }
            }
        }
    }
    *inner.authorization.lock().unwrap() = Some(Authorization { query, issued });
    Redirect::temporary(redirect.as_str())
}

async fn token(
    State(inner): State<Arc<Inner>>,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    inner.token_log.lock().unwrap().push(form.clone());
    let fault = *inner.fault.lock().unwrap();
    assert_eq!(form["resource"], "https://api.openai.com/v1");
    if form["grant_type"] == "refresh_token" {
        let count = inner.refreshes.fetch_add(1, Ordering::Relaxed) + 1;
        assert_eq!(form["client_id"], ISSUED_CLIENT);
        if matches!(fault, TokenFault::RefreshInvalidGrant) {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "invalid_grant", "error_description": "private detail"})),
            )
                .into_response();
        }
        let mut answer =
            json!({"access_token": format!("refreshed-access-{count}"), "expires_in": 3600});
        if !matches!(fault, TokenFault::RefreshNoRotation) {
            answer["refresh_token"] = json!(format!("rotated-refresh-{count}"));
        }
        return Json(answer).into_response();
    }
    let auth = inner.authorization.lock().unwrap().take().unwrap();
    assert_eq!(form["grant_type"], "authorization_code");
    match fault {
        TokenFault::ExchangeInvalidGrant => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "invalid_grant", "error_description": "private detail"})),
            )
                .into_response();
        }
        TokenFault::ExchangeServerError => {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        TokenFault::ExchangeInvalidClient => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({"error": "invalid_client"})),
            )
                .into_response();
        }
        _ => {}
    }
    if matches!(fault, TokenFault::OtherClient) && form["client_id"] != auth.issued {
        // A first sign-in's callback named a client that this issuer did not issue.
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "invalid_client"})),
        )
            .into_response();
    }
    assert_eq!(form["client_id"], auth.issued);
    assert_eq!(form["redirect_uri"], auth.query["redirect_uri"]);
    assert_eq!(form["code"], "test-code");
    assert_eq!(
        URL_SAFE_NO_PAD
            .decode(&form["code_verifier"])
            .unwrap()
            .len(),
        32
    );
    assert_eq!(
        auth.query["code_challenge"],
        URL_SAFE_NO_PAD.encode(digest::digest(
            &digest::SHA256,
            form["code_verifier"].as_bytes()
        )),
    );
    let scope = if matches!(fault, TokenFault::MissingScope) {
        "openid profile email offline_access resource.invoke"
    } else {
        "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct"
    };
    Json(json!({
        "access_token": "stand-in-access",
        "refresh_token": "stand-in-refresh",
        "expires_in": 3600,
        "scope": scope,
        "id_token": signed_token(&inner.issuer, &auth, fault),
    }))
    .into_response()
}

fn signed_token(issuer: &str, auth: &Authorization, fault: TokenFault) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let (mut issuer, mut audience, mut nonce, mut expiry, mut algorithm) = (
        issuer,
        auth.issued.as_str(),
        auth.query["nonce"].as_str(),
        now + 300,
        "RS256",
    );
    let sub = match fault {
        TokenFault::OtherSub => "stand-in-bob",
        TokenFault::EmptySub => "",
        _ => "stand-in-alice",
    };
    match fault {
        TokenFault::Signature => {}
        TokenFault::None
        | TokenFault::MissingScope
        | TokenFault::AccessDenied
        | TokenFault::NoClient
        | TokenFault::BadClient
        | TokenFault::OtherClient
        | TokenFault::WrongState
        | TokenFault::ExchangeInvalidGrant
        | TokenFault::ExchangeServerError
        | TokenFault::ExchangeInvalidClient
        | TokenFault::OtherSub
        | TokenFault::RefreshInvalidGrant
        | TokenFault::RefreshNoRotation
        | TokenFault::AudienceList
        | TokenFault::AudienceListExtra
        | TokenFault::NoPlan
        | TokenFault::NoAuth
        | TokenFault::EmptyPlan
        | TokenFault::EmptySub => {}
        TokenFault::Issuer => issuer = "different-issuer",
        TokenFault::Audience => audience = "different-client",
        TokenFault::Nonce => nonce = "different-nonce",
        TokenFault::Expired => expiry = now - 300,
        TokenFault::Algorithm => algorithm = "HS256",
    }
    let audience = match fault {
        TokenFault::AudienceList => json!([audience]),
        TokenFault::AudienceListExtra => json!([audience, "different-client"]),
        _ => json!(audience),
    };
    let header = URL_SAFE_NO_PAD.encode(json!({"alg": algorithm, "kid": "test-key"}).to_string());
    let mut claims = json!({
        "iss": issuer, "aud": audience, "nonce": nonce, "exp": expiry,
        "sub": sub,
    });
    match fault {
        TokenFault::NoAuth => {}
        TokenFault::NoPlan => {
            claims["https://api.openai.com/auth"] = json!({"chatgpt_account_id": "acct"});
        }
        TokenFault::EmptyPlan => {
            claims["https://api.openai.com/auth"] = json!({"chatgpt_plan_type": ""});
        }
        _ => claims["https://api.openai.com/auth"] = json!({"chatgpt_plan_type": "plus"}),
    }
    let claims = URL_SAFE_NO_PAD.encode(claims.to_string());
    let signed = format!("{header}.{claims}");
    // Publicly committed test fixture key, generated for this stand-in only.
    let key = signature::RsaKeyPair::from_pkcs8(include_bytes!("issuer-test-key.der")).unwrap();
    let mut bytes = vec![0; key.public().modulus_len()];
    key.sign(
        &signature::RSA_PKCS1_SHA256,
        &SystemRandom::new(),
        signed.as_bytes(),
        &mut bytes,
    )
    .unwrap();
    if matches!(fault, TokenFault::Signature) {
        bytes[0] ^= 1;
    }
    format!("{signed}.{}", URL_SAFE_NO_PAD.encode(bytes))
}

async fn keys(State(inner): State<Arc<Inner>>) -> Json<Value> {
    // Simulate rotation: the verifier must fetch the JWKS again for an unknown kid.
    if inner.jwks_hits.fetch_add(1, Ordering::Relaxed) == 0 {
        return Json(json!({"keys": []}));
    }
    Json(json!({"keys": [{
        "kid": "test-key",
        "kty": "RSA",
        "alg": "RS256",
        "use": "sig",
        "n": MODULUS,
        "e": "AQAB",
    }]}))
}
