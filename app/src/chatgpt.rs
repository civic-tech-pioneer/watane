//! Sign in with ChatGPT through a one-shot native OpenID Connect flow (TECHNICAL 19.1).

use crate::accounts::{OpenAi, Tokens};
use crate::{CmdError, words};
use axum::Router;
use axum::extract::{Query, Request, State};
use axum::http::{Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::{digest, signature};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::io::{ErrorKind, Read};
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, SystemTimeError, UNIX_EPOCH};
use subtle::ConstantTimeEq;
use tauri::Url;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

const ISSUER: &str = "https://auth.openai.com";
/// The client id that asks OpenAI to issue this install its own (19.1, Registration).
const DYNAMIC_CLIENT: &str = "dynamic_agent_client";
const ISSUED_CLIENT_PREFIX: &str = "oaiapp_";
const AGENT_NAME_HINT: &str = "watane";
const REGISTRATION_PORT: u16 = 1455;
/// The exact path OpenAI requires (SIWC-PATH).
const CALLBACK_PATH: &str = "/auth/callback";
const RESOURCE: &str = "https://api.openai.com/v1";
const USE_DIRECT_SCOPE: &str = "chatgpt.tokens.use.direct";
const SCOPES: &[&str] = &[
    "openid",
    "profile",
    "email",
    "offline_access",
    "resource.invoke",
    USE_DIRECT_SCOPE,
];
const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
const HTTP_BODY_LIMIT: usize = 1024 * 1024;
const ID_TOKEN_LEEWAY: u64 = 60;

pub(crate) struct Provider {
    issuer: Url,
    issuer_id: String,
    /// The port a registration listens on; 0 is any free port (the stand-in).
    registration_port: u16,
    allow_loopback_http: bool,
}

impl Provider {
    pub(crate) fn configured() -> Result<Self, CmdError> {
        #[cfg(feature = "driver")]
        if let Ok(issuer) = std::env::var("WATANE_APP_OPENAI_ISSUER") {
            return Self::stand_in(&issuer);
        }
        Self::new(ISSUER, REGISTRATION_PORT, false)
    }

    fn new(
        issuer: &str,
        registration_port: u16,
        allow_loopback_http: bool,
    ) -> Result<Self, CmdError> {
        let parsed = Url::parse(issuer)
            .map_err(|_| CmdError::new("bad_input", "The OpenID issuer has an invalid URL."))?;
        let provider = Self {
            issuer: parsed,
            issuer_id: issuer.to_owned(),
            registration_port,
            allow_loopback_http,
        };
        if provider.issuer.query().is_some() || !provider.valid_endpoint(&provider.issuer) {
            return Err(CmdError::new(
                "bad_input",
                "The OpenID issuer has an invalid URL.",
            ));
        }
        Ok(provider)
    }

    #[cfg(any(test, feature = "driver"))]
    pub(crate) fn stand_in(issuer: &str) -> Result<Self, CmdError> {
        Self::new(issuer, 0, true)
    }

    fn valid_endpoint(&self, url: &Url) -> bool {
        let transport_ok = if self.allow_loopback_http {
            url.scheme() == "http"
                && url.host_str() == Some("127.0.0.1")
                && url.origin() == self.issuer.origin()
        } else {
            url.scheme() == "https" && url.host().is_some()
        };
        transport_ok
            && url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none()
    }

    fn endpoint(&self, text: &str) -> Result<Url, CmdError> {
        Url::parse(text)
            .ok()
            .filter(|url| self.valid_endpoint(url))
            .ok_or_else(|| {
                CmdError::new(
                    "bad_input",
                    "The OpenID issuer supplied an invalid endpoint.",
                )
            })
    }
}

struct Attempt {
    redirect: Url,
    verifier: String,
    state: String,
    nonce: String,
}

impl Attempt {
    fn new(port: u16) -> Result<Self, CmdError> {
        let redirect = Url::parse(&format!("http://127.0.0.1:{port}{CALLBACK_PATH}"))
            .map_err(|e| CmdError::new("io", e.to_string()))?;
        Ok(Self {
            redirect,
            verifier: URL_SAFE_NO_PAD.encode(random::<32>()?),
            state: random_hex()?,
            nonce: random_hex()?,
        })
    }

    /// `client_id` is the issued one, or `DYNAMIC_CLIENT` with the `host_id` of a registration.
    fn authorization_url(
        &self,
        client_id: &str,
        registration_host: Option<&str>,
        mut url: Url,
    ) -> Result<Url, CmdError> {
        let challenge =
            URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, self.verifier.as_bytes()));
        let scopes = SCOPES.join(" ");
        let mut pairs = vec![
            ("response_type", "code"),
            ("client_id", client_id),
            ("redirect_uri", self.redirect.as_str()),
            ("scope", scopes.as_str()),
            ("resource", RESOURCE),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
            ("state", self.state.as_str()),
            ("nonce", self.nonce.as_str()),
        ];
        if let Some(host_id) = registration_host {
            pairs.push(("agent_name_hint", AGENT_NAME_HINT));
            pairs.push(("ext_agent_host_id", host_id));
        }
        if url
            .query_pairs()
            .any(|(name, _)| pairs.iter().any(|(key, _)| name == *key))
        {
            return Err(CmdError::new(
                "bad_input",
                "The OpenID authorization URL repeats a sign-in parameter.",
            ));
        }
        url.query_pairs_mut().extend_pairs(pairs);
        Ok(url)
    }
}

fn random<const N: usize>() -> Result<[u8; N], CmdError> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|e| CmdError::new("io", e.to_string()))?;
    Ok(bytes)
}

/// `urn:uuid:<v4>`, the id of this install at OpenAI (19.1).
fn new_host_id() -> Result<String, CmdError> {
    let mut b = random::<16>()?;
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let hex: String = b.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!(
        "urn:uuid:{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

fn random_hex() -> Result<String, CmdError> {
    Ok(random::<16>()?
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[derive(Deserialize)]
struct DiscoveryDocument {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    jwks_uri: String,
}

struct Discovery {
    authorization: Url,
    token: Url,
    jwks: Url,
}

fn discover(agent: &ureq::Agent, provider: &Provider) -> Result<Discovery, CmdError> {
    let url = format!(
        "{}/.well-known/openid-configuration",
        provider.issuer_id.trim_end_matches('/')
    );
    let document: DiscoveryDocument =
        http_json(agent.get(url.as_str()).call(), "read the OpenID issuer")?;
    if document.issuer != provider.issuer_id {
        return Err(CmdError::new(
            "bad_input",
            "The OpenID discovery issuer does not match.",
        ));
    }
    Ok(Discovery {
        authorization: provider.endpoint(&document.authorization_endpoint)?,
        token: provider.endpoint(&document.token_endpoint)?,
        jwks: provider.endpoint(&document.jwks_uri)?,
    })
}

fn http_json<T: DeserializeOwned>(
    response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    action: &str,
) -> Result<T, CmdError> {
    // Server and transport details can carry credentials. Show only a fixed cause.
    let refused = || CmdError::new("bad_input", refused_text(action));
    let mut response = response.map_err(|error| match error {
        ureq::Error::StatusCode(_)
        | ureq::Error::RedirectFailed
        | ureq::Error::TooManyRedirects => refused(),
        _ => issuer_unavailable(action),
    })?;
    if !response.status().is_success() {
        return Err(refused());
    }
    let reader = response
        .body_mut()
        .with_config()
        .limit((HTTP_BODY_LIMIT + 1) as u64)
        .reader();
    read_decoded_json(reader, action)
}

/// Whether a 400 or 401 answer's JSON `error` is `invalid_client`; nothing else of the body is read.
fn invalid_client(answer: &mut ureq::http::Response<ureq::Body>) -> bool {
    if !matches!(answer.status().as_u16(), 400 | 401) {
        return false;
    }
    let reader = answer
        .body_mut()
        .with_config()
        .limit((HTTP_BODY_LIMIT + 1) as u64)
        .reader();
    read_decoded_json::<serde_json::Value>(reader, EXCHANGE)
        .is_ok_and(|body| body["error"] == "invalid_client")
}

const EXCHANGE: &str = "exchange the OpenID authorization code";

fn refused_text(action: &str) -> String {
    format!("OpenAI refused the request to {action}.")
}

fn issuer_unavailable(action: &str) -> CmdError {
    CmdError::new("unavailable", format!("Could not {action}."))
}

fn read_decoded_json<T: DeserializeOwned>(reader: impl Read, action: &str) -> Result<T, CmdError> {
    let unreadable = || {
        CmdError::new(
            "bad_input",
            format!("The response could not be read to {action}."),
        )
    };
    // ureq's limit applies before decoding. Bound the delivered bytes too and read
    // one extra byte to distinguish exactly at the limit from an oversized response.
    let mut body = Vec::new();
    reader
        .take((HTTP_BODY_LIMIT + 1) as u64)
        .read_to_end(&mut body)
        .map_err(|error| match ureq::Error::from(error) {
            ureq::Error::Io(_) | ureq::Error::Timeout(_) => issuer_unavailable(action),
            // flate2 reports truncated encoding as UnexpectedEof too. ureq 3.5.1
            // labels its HTTP-body disconnect "Peer disconnected"; OS errors retain their code.
            ureq::Error::Decompress(_, cause)
                if cause.raw_os_error().is_some()
                    || (cause.kind() == ErrorKind::UnexpectedEof
                        && cause
                            .get_ref()
                            .is_some_and(|source| source.to_string() == "Peer disconnected")) =>
            {
                issuer_unavailable(action)
            }
            _ => unreadable(),
        })?;
    if body.len() > HTTP_BODY_LIMIT {
        return Err(unreadable());
    }
    serde_json::from_slice(&body).map_err(|_| unreadable())
}

#[derive(Deserialize)]
struct CallbackQuery {
    state: String,
    code: Option<String>,
    error: Option<String>,
    client_id: Option<String>,
}

/// The authorization code and the client id of a callback.
type CallbackAnswer = (String, String);

/// The code and the client id of the answer: the kept one, or the issued one of a registration.
fn callback_code(
    uri: &Uri,
    expected: &str,
    kept_client: Option<&str>,
) -> Result<CallbackAnswer, CmdError> {
    let Query(answer) = Query::<CallbackQuery>::try_from_uri(uri)
        .map_err(|_| CmdError::new("bad_input", "The sign-in answer could not be read."))?;
    if !bool::from(answer.state.as_bytes().ct_eq(expected.as_bytes())) {
        return Err(CmdError::new(
            "bad_input",
            "The sign-in state did not match.",
        ));
    }
    if let Some(error) = answer.error {
        let error = match error.as_str() {
            "invalid_request"
            | "unauthorized_client"
            | "access_denied"
            | "unsupported_response_type"
            | "invalid_scope"
            | "server_error"
            | "temporarily_unavailable"
            | "interaction_required"
            | "login_required"
            | "account_selection_required"
            | "consent_required"
            | "invalid_request_uri"
            | "invalid_request_object"
            | "request_not_supported"
            | "request_uri_not_supported"
            | "registration_not_supported" => error.as_str(),
            _ => "unknown error",
        };
        return Err(CmdError::new(
            "bad_input",
            words::chatgpt_sign_in_refused(error),
        ));
    }
    let code = answer.code.filter(|code| !code.is_empty()).ok_or_else(|| {
        CmdError::new("bad_input", "The sign-in answer had no authorization code.")
    })?;
    let client = match (kept_client, answer.client_id) {
        (Some(kept), None) => kept.to_owned(),
        (Some(kept), Some(client)) if client == kept => client,
        (Some(_), Some(_)) => {
            return Err(CmdError::new("bad_input", words::CHATGPT_OTHER_CLIENT));
        }
        (None, Some(client)) if client.starts_with(ISSUED_CLIENT_PREFIX) => client,
        (None, _) => return Err(CmdError::new("bad_input", words::CHATGPT_NO_CLIENT)),
    };
    Ok((code, client))
}

struct ListenerState {
    path: String,
    expected_state: String,
    kept_client: Option<String>,
    answer: Mutex<Option<oneshot::Sender<Result<Accepted, CmdError>>>>,
}

/// An accepted answer, and the sender whose `()` tells the listener that the whole attempt
/// succeeded; dropping it unsent is a failed attempt (19.1, step 3).
type Accepted = (CallbackAnswer, oneshot::Sender<()>);

struct CloseCallbackOnDrop(Arc<ListenerState>);

impl Drop for CloseCallbackOnDrop {
    fn drop(&mut self) {
        // A timed-out caller must close already accepted connections as well as the listener.
        if let Ok(mut answer) = self.0.answer.lock() {
            let _ = answer.take();
        }
    }
}

async fn callback(State(state): State<Arc<ListenerState>>, request: Request) -> Response {
    let reject = || (StatusCode::NOT_FOUND, [(header::CONNECTION, "close")]).into_response();
    if request.uri().path() != state.path {
        return reject();
    }
    let Some(answer) = state
        .answer
        .lock()
        .ok()
        .and_then(|mut answer| answer.take())
    else {
        return reject();
    };
    let result = if request.method() == Method::GET {
        callback_code(
            request.uri(),
            &state.expected_state,
            state.kept_client.as_deref(),
        )
    } else {
        Err(CmdError::new(
            "bad_input",
            "The sign-in answer was not a GET request.",
        ))
    };
    // The page says all is well only when the whole attempt succeeded (19.1, step 3): the
    // attempt's end, or its timeouts, drop the sender and so answer the page. A browser that
    // has gone away only fails the write, which nothing reads.
    let page = match result {
        Ok(code) => {
            let (done, outcome) = oneshot::channel();
            if answer.send(Ok((code, done))).is_ok() && outcome.await.is_ok() {
                words::CHATGPT_CALLBACK_PAGE
            } else {
                words::CHATGPT_CALLBACK_REFUSED_PAGE
            }
        }
        Err(error) => {
            let _ = answer.send(Err(error));
            words::CHATGPT_CALLBACK_REFUSED_PAGE
        }
    };
    (
        [
            (header::CONNECTION, "close"),
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        page,
    )
        .into_response()
}

async fn wait_for_callback(
    listener: TcpListener,
    attempt: &Attempt,
    kept_client: Option<&str>,
) -> Result<Accepted, CmdError> {
    let (answer, receive) = oneshot::channel();
    let (finished, result) = oneshot::channel();
    let state = Arc::new(ListenerState {
        path: attempt.redirect.path().to_owned(),
        expected_state: attempt.state.clone(),
        kept_client: kept_client.map(str::to_owned),
        answer: Mutex::new(Some(answer)),
    });
    let _close = CloseCallbackOnDrop(Arc::clone(&state));
    let app = Router::new().fallback(callback).with_state(state);
    // The server task outlives this function: it closes the listener as soon as a matching
    // request is handled, and ends when that request's page, which waits for the outcome of the
    // attempt, is written.
    let mut server = Box::pin(
        axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                if let Ok(code) = receive.await {
                    let _ = finished.send(code);
                }
            })
            .into_future(),
    );
    tokio::select! {
        biased;
        result = result => {
            tokio::spawn(server);
            result.map_err(|_| listener_closed())?
        }
        served = &mut server => {
            served.map_err(|e| CmdError::new("io", e.to_string()))?;
            Err(listener_closed())
        }
    }
}

fn listener_closed() -> CmdError {
    CmdError::new("unavailable", "The sign-in listener closed.")
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: String,
    id_token: String,
    scope: String,
    expires_in: u64,
}

#[derive(Deserialize)]
struct RefreshResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
}

#[derive(Deserialize)]
struct KeySet {
    keys: Vec<Key>,
}

#[derive(Deserialize)]
struct Key {
    kid: Option<String>,
    kty: String,
    alg: Option<String>,
    #[serde(rename = "use")]
    usage: Option<String>,
    key_ops: Option<Vec<String>>,
    n: Option<String>,
    e: Option<String>,
}

#[derive(Deserialize)]
struct JwtHeader {
    alg: String,
    kid: String,
    crit: Option<Vec<String>>,
    b64: Option<bool>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Audience {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize)]
struct Claims {
    iss: String,
    aud: Audience,
    azp: Option<String>,
    exp: u64,
    nonce: String,
    sub: String,
    #[serde(rename = "https://api.openai.com/auth")]
    auth: Option<AuthClaim>,
}

#[derive(Deserialize)]
struct AuthClaim {
    chatgpt_plan_type: Option<String>,
}

fn id_token_error(cause: &str) -> CmdError {
    CmdError::new("bad_input", words::chatgpt_id_token_check_error(cause))
}

fn decode_claim<T: DeserializeOwned>(encoded: &str, cause: &str) -> Result<T, CmdError> {
    let decoded = URL_SAFE_NO_PAD
        .decode(encoded)
        .map_err(|_| id_token_error(cause))?;
    serde_json::from_slice(&decoded).map_err(|_| id_token_error(cause))
}

fn get_key(agent: &ureq::Agent, jwks: &Url, kid: &str) -> Result<Key, CmdError> {
    for _ in 0..2 {
        let keys: KeySet = http_json(
            agent.get(jwks.as_str()).call(),
            "read the OpenID signing keys",
        )
        .map_err(|error| {
            CmdError::new(
                error.code,
                words::chatgpt_id_token_check_error(&error.message),
            )
        })?;
        let mut matches = keys
            .keys
            .into_iter()
            .filter(|key| key.kid.as_deref() == Some(kid));
        if let Some(key) = matches.next() {
            if matches.next().is_some() {
                return Err(id_token_error(
                    "more than one signing key has the requested ID",
                ));
            }
            return Ok(key);
        }
    }
    Err(id_token_error("the signing key was not found"))
}

fn check_token(
    agent: &ureq::Agent,
    provider: &Provider,
    jwks: &Url,
    client_id: &str,
    nonce: &str,
    token: &str,
    now: Duration,
) -> Result<(Claims, Option<String>, Option<String>), CmdError> {
    let (signed, encoded_signature) = token
        .rsplit_once('.')
        .ok_or_else(|| id_token_error("invalid format"))?;
    let (encoded_header, encoded_claims) = signed
        .split_once('.')
        .ok_or_else(|| id_token_error("invalid format"))?;
    let header: JwtHeader = decode_claim(encoded_header, "invalid header")?;
    if header.alg != "RS256" || header.kid.is_empty() {
        return Err(id_token_error(
            "the token did not name an RS256 signing key",
        ));
    }
    if header.crit.is_some() || header.b64 == Some(false) {
        return Err(id_token_error("the token used an unsupported header"));
    }
    let key = get_key(agent, jwks, &header.kid)?;
    if key.kty != "RSA"
        || key.alg.is_some_and(|alg| alg != "RS256")
        || key.usage.is_some_and(|usage| usage != "sig")
        || key
            .key_ops
            .is_some_and(|ops| !ops.iter().any(|op| op == "verify"))
    {
        return Err(id_token_error(
            "the key is unsuitable for RS256 verification",
        ));
    }
    let decode_key = |value: Option<String>| {
        value
            .and_then(|value| URL_SAFE_NO_PAD.decode(value).ok())
            .ok_or_else(|| id_token_error("invalid signing key"))
    };
    let key = signature::RsaPublicKeyComponents {
        n: decode_key(key.n)?,
        e: decode_key(key.e)?,
    };
    let sig = URL_SAFE_NO_PAD
        .decode(encoded_signature)
        .map_err(|_| id_token_error("invalid signature"))?;
    key.verify(
        &signature::RSA_PKCS1_2048_8192_SHA256,
        signed.as_bytes(),
        &sig,
    )
    .map_err(|_| id_token_error("invalid signature"))?;

    let raw: serde_json::Map<String, serde_json::Value> =
        decode_claim(encoded_claims, "invalid claims")?;
    let claims: Claims = serde_json::from_value(serde_json::Value::Object(raw.clone()))
        .map_err(|_| id_token_error("invalid claims"))?;
    if claims.iss != provider.issuer_id {
        return Err(id_token_error("the issuer did not match"));
    }
    let audience_ok = match &claims.aud {
        Audience::One(audience) => audience == client_id,
        // Watane registers a single audience. There are no other trusted audiences.
        Audience::Many(audiences) => audiences.len() == 1 && audiences[0] == client_id,
    };
    if !audience_ok || claims.azp.as_deref().is_some_and(|azp| azp != client_id) {
        return Err(id_token_error("the audience did not match"));
    }
    if claims.exp <= now.as_secs().saturating_sub(ID_TOKEN_LEEWAY) {
        return Err(id_token_error("the token expired"));
    }
    if !bool::from(claims.nonce.as_bytes().ct_eq(nonce.as_bytes())) {
        return Err(id_token_error("the nonce did not match"));
    }
    if claims.sub.is_empty() {
        return Err(id_token_error("the subject was empty"));
    }
    let plan = claims
        .auth
        .as_ref()
        .and_then(|auth| auth.chatgpt_plan_type.clone())
        .filter(|plan| !plan.is_empty());
    let note = plan.is_none().then(|| missing_plan_note(&raw));
    Ok((claims, plan, note))
}

/// The response of `chatgpt_sign_in` (19.1): the plan, or null when the token carried none.
pub(crate) fn sign_in_response(account: &OpenAi) -> serde_json::Value {
    serde_json::json!({"plan":account.tokens.as_ref().and_then(|t| t.plan.as_ref())})
}

/// Writes the plan diagnostic as one stderr line; tests capture it instead.
fn emit_note(note: &str) {
    #[cfg(test)]
    if NOTES
        .with(|notes| notes.borrow_mut().as_mut().map(|v| v.push(note.to_owned())))
        .is_some()
    {
        return;
    }
    eprintln!("{note}");
}
#[cfg(test)]
thread_local! {
    static NOTES: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
}

/// The local-log line for an ID token without a plan: the keys of the verified claims and
/// of the auth object, sorted, and no value (19.1 step 5).
fn missing_plan_note(claims: &serde_json::Map<String, serde_json::Value>) -> String {
    let keys = |map: &serde_json::Map<String, serde_json::Value>| {
        let mut keys: Vec<&str> = map.keys().map(String::as_str).collect();
        keys.sort_unstable();
        keys.join(", ")
    };
    let auth = match claims.get("https://api.openai.com/auth") {
        Some(serde_json::Value::Object(auth)) => format!("auth object keys: [{}]", keys(auth)),
        Some(_) => "the auth claim is not an object".to_owned(),
        None => "no auth object".to_owned(),
    };
    format!(
        "ChatGPT ID token carries no plan; claim keys: [{}]; {auth}",
        keys(claims)
    )
}

fn clock_error(error: SystemTimeError) -> CmdError {
    CmdError::new("io", error.to_string())
}

fn agent(provider: &Provider) -> ureq::Agent {
    let mut config = ureq::Agent::config_builder()
        .max_redirects(0)
        .https_only(!provider.allow_loopback_http)
        .http_status_as_error(false)
        .timeout_global(Some(HTTP_TIMEOUT));
    if provider.allow_loopback_http {
        config = config.proxy(None);
    }
    config.build().new_agent()
}

fn expiry_ms(now: Duration, expires_in: u64) -> Result<u64, CmdError> {
    now.checked_add(Duration::from_secs(expires_in))
        .and_then(|expiry| u64::try_from(expiry.as_millis()).ok())
        .ok_or_else(|| CmdError::new("bad_input", "The OpenID token expiry is out of range."))
}

/// The tokens, the `sub` and the missing-plan note of a code exchange (19.1, steps 4 and 5).
fn exchange(
    agent: &ureq::Agent,
    provider: &Provider,
    discovery: &Discovery,
    attempt: &Attempt,
    code: &str,
    client_id: &str,
    registering: bool,
) -> Result<(String, Tokens, Option<String>), CmdError> {
    let mut response = agent.post(discovery.token.as_str()).send_form([
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", attempt.redirect.as_str()),
        ("client_id", client_id),
        ("resource", RESOURCE),
        ("code_verifier", attempt.verifier.as_str()),
    ]);
    // A registration's callback client is only a claim: `invalid_client` (RFC 6749 5.2)
    // says the issuer never issued it, and no issued id is kept (19.1).
    if registering
        && let Ok(answer) = &mut response
        && invalid_client(answer)
    {
        return Err(CmdError::new("bad_input", words::CHATGPT_OTHER_CLIENT));
    }
    let token: TokenResponse = http_json(response, EXCHANGE)?;
    if !token
        .scope
        .split(' ')
        .any(|scope| scope == USE_DIRECT_SCOPE)
    {
        return Err(CmdError::new("bad_input", words::CHATGPT_NO_PLAN_SCOPE));
    }
    if token.access_token.is_empty() || token.refresh_token.is_empty() || token.expires_in == 0 {
        return Err(CmdError::new(
            "bad_input",
            "The OpenID token response had missing or empty fields.",
        ));
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(clock_error)?;
    let (claims, plan, note) = check_token(
        agent,
        provider,
        &discovery.jwks,
        client_id,
        &attempt.nonce,
        &token.id_token,
        now,
    )?;
    Ok((
        claims.sub,
        Tokens {
            access_token: token.access_token,
            refresh_token: token.refresh_token,
            expires_at: expiry_ms(now, token.expires_in)?,
            plan,
        },
        note,
    ))
}

/// An attempt without a keep, for tests.
#[cfg(test)]
async fn run(
    provider: Provider,
    kept: Option<OpenAi>,
    open_browser: impl FnOnce(&Url) -> Result<(), CmdError> + Send + 'static,
) -> Result<OpenAi, CmdError> {
    attempt(provider, kept, open_browser, async |_| Ok(())).await
}

/// Steps 1 to 6 of 19.1: `keep` is step 6, and the browser page is answered after it.
async fn attempt(
    provider: Provider,
    kept: Option<OpenAi>,
    open_browser: impl FnOnce(&Url) -> Result<(), CmdError> + Send + 'static,
    keep: impl AsyncFnOnce(&OpenAi) -> Result<(), CmdError>,
) -> Result<OpenAi, CmdError> {
    let (agent, provider, discovery) = tokio::task::spawn_blocking(move || {
        let agent = agent(&provider);
        let discovery = discover(&agent, &provider)?;
        Ok::<_, CmdError>((agent, provider, discovery))
    })
    .await
    .map_err(|e| CmdError::new("io", e.to_string()))??;

    let registering = kept.is_none();
    let host_id = match &kept {
        Some(kept) => kept.host_id.clone(),
        None => new_host_id()?,
    };
    let kept_client = kept.as_ref().map(|kept| kept.client_id.as_str());
    let port = if registering {
        provider.registration_port
    } else {
        0
    };
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .await
        .map_err(|e| match e.kind() {
            ErrorKind::AddrInUse => CmdError::new("unavailable", words::CHATGPT_PORT_BUSY),
            _ => CmdError::new("io", e.to_string()),
        })?;
    let port = listener
        .local_addr()
        .map_err(|e| CmdError::new("io", e.to_string()))?
        .port();
    let attempt = Attempt::new(port)?;
    let url = attempt.authorization_url(
        kept_client.unwrap_or(DYNAMIC_CLIENT),
        registering.then_some(host_id.as_str()),
        discovery.authorization.clone(),
    )?;
    // The browser opens while the listener is polled, and its call may wait for the page, which
    // is answered only at the end of the attempt: it is joined after that.
    let mut browser = tokio::task::spawn_blocking(move || open_browser(&url));
    let mut opened = false;
    let ((code, client_id), done) = {
        let callback = wait_for_callback(listener, &attempt, kept_client);
        tokio::pin!(callback);
        loop {
            tokio::select! {
                answer = &mut callback => break answer?,
                result = &mut browser, if !opened => {
                    result.map_err(|e| CmdError::new("io", e.to_string()))??;
                    opened = true;
                }
            }
        }
    };
    let settled = async {
        let issued = client_id.clone();
        let (sub, tokens, note) = tokio::task::spawn_blocking(move || {
            exchange(
                &agent,
                &provider,
                &discovery,
                &attempt,
                &code,
                &client_id,
                registering,
            )
        })
        .await
        .map_err(|e| CmdError::new("io", e.to_string()))??;
        if kept.is_some_and(|kept| kept.sub != sub) {
            return Err(id_token_error("another ChatGPT account"));
        }
        // Every check of step 5 passed: the local log names where the plan is not (19.1).
        if let Some(note) = note {
            emit_note(&note);
        }
        let account = OpenAi {
            version: 2,
            host_id,
            client_id: issued,
            sub,
            tokens: Some(tokens),
            signed_out: None,
        };
        keep(&account).await?;
        Ok(account)
    }
    .await;
    // The page tells the outcome: dropping `done` unsent says the attempt did not finish.
    if settled.is_ok() {
        let _ = done.send(());
    } else {
        drop(done);
    }
    let opened = if opened { Ok(Ok(())) } else { browser.await };
    let account = settled?;
    opened.map_err(|e| CmdError::new("io", e.to_string()))??;
    Ok(account)
}

/// A refresh of the kept sign-in (19.1): the new tokens (the refresh token only when the issuer
/// sent one), `None` when the issuer refuses it (`invalid_grant`), or the fixed text of a
/// failure that is not the participant's sign-in.
pub(crate) struct Refreshed {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: u64,
}

pub(crate) async fn refresh(
    provider: Provider,
    client_id: &str,
    refresh_token: &str,
) -> Result<Option<Refreshed>, String> {
    let (client_id, refresh_token) = (client_id.to_owned(), refresh_token.to_owned());
    tokio::task::spawn_blocking(move || refresh_blocking(&provider, &client_id, &refresh_token))
        .await
        .map_err(|_| "network error".to_owned())?
}

fn refresh_blocking(
    provider: &Provider,
    client_id: &str,
    refresh_token: &str,
) -> Result<Option<Refreshed>, String> {
    // Only fixed texts leave this function: a mod reads them (19.1).
    let agent = agent(provider);
    let discovery = discover(&agent, provider).map_err(|_| "network error".to_owned())?;
    let mut response = agent
        .post(discovery.token.as_str())
        .send_form([
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id),
            ("resource", RESOURCE),
        ])
        .map_err(|error| match error {
            ureq::Error::Timeout(_) => "timeout".to_owned(),
            _ => "network error".to_owned(),
        })?;
    let status = response.status();
    let reader = response
        .body_mut()
        .with_config()
        .limit((HTTP_BODY_LIMIT + 1) as u64)
        .reader();
    let body = read_decoded_json::<serde_json::Value>(reader, "refresh the sign-in");
    if status.is_success() {
        let answer: RefreshResponse = body
            .ok()
            .and_then(|body| serde_json::from_value(body).ok())
            .filter(|answer: &RefreshResponse| {
                !answer.access_token.is_empty() && answer.expires_in > 0
            })
            .ok_or("issuer answer unreadable")?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "clock error")?;
        return Ok(Some(Refreshed {
            access_token: answer.access_token,
            refresh_token: answer.refresh_token.filter(|token| !token.is_empty()),
            expires_at: expiry_ms(now, answer.expires_in)
                .map_err(|_| "issuer answer unreadable")?,
        }));
    }
    let refused = body
        .ok()
        .is_some_and(|body| body["error"] == "invalid_grant");
    if refused {
        Ok(None)
    } else {
        Err(format!("issuer status {}", status.as_u16()))
    }
}

async fn with_timeout<T>(
    duration: Duration,
    future: impl Future<Output = Result<T, CmdError>>,
) -> Result<T, CmdError> {
    tokio::time::timeout(duration, future)
        .await
        .map_err(|_| CmdError::new("unavailable", "Sign in with ChatGPT timed out."))?
}

/// `kept` is the registration of this install, if there is one (19.1): without it the sign-in
/// registers. `keep` is step 6.
pub(crate) async fn sign_in(
    kept: Option<OpenAi>,
    open_browser: impl FnOnce(&Url) -> Result<(), CmdError> + Send + 'static,
    keep: impl AsyncFnOnce(&OpenAi) -> Result<(), CmdError>,
) -> Result<OpenAi, CmdError> {
    with_timeout(
        ATTEMPT_TIMEOUT,
        attempt(Provider::configured()?, kept, open_browser, keep),
    )
    .await
}

#[cfg(test)]
#[allow(
    dead_code,
    reason = "each test file uses its part of the issuer stand-in"
)]
#[path = "../tests/support/issuer.rs"]
pub(crate) mod issuer_fixture;

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests may panic")]

    use super::issuer_fixture::{ISSUED_CLIENT, Issuer, TokenFault};
    use super::{
        ATTEMPT_TIMEOUT, Attempt, OpenAi, Provider, attempt, callback_code, http_json,
        missing_plan_note, read_decoded_json, run, wait_for_callback, with_timeout,
    };
    use reqwest::{Client, StatusCode};
    use std::io::{self, Cursor, Read, Write};
    use std::net::Ipv4Addr;
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::net::TcpListener;

    #[test]
    fn ac1_http_refusal_and_unreachable_issuer_have_distinct_errors() {
        let action = "exchange the OpenID authorization code";
        let refusal =
            ureq::http::Response::builder()
                .status(400)
                .body(ureq::Body::builder().data(
                    br#"{"error":"invalid_grant","error_description":"private issuer detail"}"#,
                ))
                .unwrap();
        for response in [Ok(refusal), Err(ureq::Error::StatusCode(400))] {
            let error = http_json::<serde_json::Value>(response, action).unwrap_err();
            assert_eq!(error.code, "bad_input");
            assert_eq!(
                error.message,
                "OpenAI refused the request to exchange the OpenID authorization code."
            );
        }

        let transport = ureq::Error::Io(std::io::Error::new(
            std::io::ErrorKind::ConnectionRefused,
            "private transport detail",
        ));
        let error = http_json::<serde_json::Value>(Err(transport), action).unwrap_err();
        assert_eq!(error.code, "unavailable");
        assert_eq!(
            error.message,
            "Could not exchange the OpenID authorization code."
        );
    }

    #[test]
    fn ac7_real_issuer_needs_no_registration_and_registers_on_port_1455() {
        let provider = Provider::configured().unwrap();
        assert_eq!(provider.issuer_id, "https://auth.openai.com");
        assert_eq!(provider.registration_port, 1455);
        assert!(!provider.allow_loopback_http);
    }

    #[test]
    fn ac1_decoded_json_is_read_at_most_one_byte_over_the_limit() {
        let action = "read the OpenID signing keys";
        let mut bytes = vec![b' '; 1_048_576];
        bytes[..2].copy_from_slice(b"{}");
        let response = ureq::http::Response::builder()
            .status(200)
            .body(ureq::Body::builder().data(bytes.clone()))
            .unwrap();
        let value = http_json::<serde_json::Value>(Ok(response), action).unwrap();
        assert_eq!(value, serde_json::json!({}));

        bytes.extend([b' '; 16]);
        let mut reader = Cursor::new(bytes);
        let error = read_decoded_json::<serde_json::Value>(&mut reader, action).unwrap_err();
        assert_eq!(reader.position(), 1_048_577);
        assert_eq!(error.code, "bad_input");
        assert_eq!(
            error.message,
            "The response could not be read to read the OpenID signing keys."
        );
    }

    fn http_body_read_error(error: ureq::Error, action: &str) -> crate::CmdError {
        struct FailedRead(Option<ureq::Error>);
        impl Read for FailedRead {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(self.0.take().unwrap().into_io())
            }
        }
        let response = ureq::http::Response::builder()
            .status(200)
            .body(ureq::Body::builder().reader(FailedRead(Some(error))))
            .unwrap();
        http_json::<serde_json::Value>(Ok(response), action).unwrap_err()
    }

    #[test]
    fn ac1_http_body_transport_errors_are_unavailable() {
        for error in [
            ureq::Error::Io(io::ErrorKind::ConnectionReset.into()),
            ureq::Error::Timeout(ureq::Timeout::Global),
        ] {
            let error = http_body_read_error(error, "read the OpenID signing keys");
            assert_eq!(error.code, "unavailable");
            assert_eq!(error.message, "Could not read the OpenID signing keys.");
        }
    }

    #[test]
    fn ac1_decoder_distinguishes_transport_errors_from_corrupt_encoding() {
        let action = "read the OpenID issuer";
        for cause in [
            io::Error::new(io::ErrorKind::UnexpectedEof, "Peer disconnected"),
            io::Error::from_raw_os_error(1),
        ] {
            let error = http_body_read_error(ureq::Error::Decompress("gzip", cause), action);
            assert_eq!(error.code, "unavailable");
            assert_eq!(error.message, "Could not read the OpenID issuer.");
        }
        for cause in [
            io::Error::new(io::ErrorKind::UnexpectedEof, "incomplete deflate stream"),
            io::ErrorKind::UnexpectedEof.into(),
            io::ErrorKind::InvalidInput.into(),
            io::ErrorKind::InvalidData.into(),
        ] {
            let error = http_body_read_error(ureq::Error::Decompress("gzip", cause), action);
            assert_eq!(error.code, "bad_input");
            assert_eq!(
                error.message,
                "The response could not be read to read the OpenID issuer."
            );
        }
    }

    #[test]
    fn ac4_callback_uses_the_standard_refusal_words() {
        for (reason, message) in [
            ("access_denied", "sign-in refused: access_denied"),
            ("custom_refusal", "sign-in refused: unknown error"),
        ] {
            let uri = format!("/callback?state=expected&error={reason}")
                .parse()
                .unwrap();
            let error = callback_code(&uri, "expected", None).unwrap_err();
            assert_eq!(error.code, "bad_input");
            assert_eq!(error.message, message);
        }
    }

    #[tokio::test]
    // APP-F-80 (part): checks that a sign-in through the issuer stand-in opens the issuer URL and ends with the plan of the signed ID token; not the Settings text, refusals or the loopback rules.
    async fn ac1_flow_checks_pkce_and_signed_plan_with_rotating_keys_app_f_80() {
        let issuer = Arc::new(Issuer::start());
        let browser = Arc::clone(&issuer);
        let result = run(Provider::stand_in(&issuer.url).unwrap(), None, move |url| {
            browser.follow(url.as_str());
            Ok(())
        })
        .await
        .unwrap();
        let tokens = result.tokens.unwrap();
        assert_eq!(result.sub, "stand-in-alice");
        assert_eq!(tokens.plan.as_deref(), Some("plus"));
        assert_eq!(tokens.access_token, "stand-in-access");
        assert_eq!(tokens.refresh_token, "stand-in-refresh");
        assert_eq!(issuer.jwks_hits(), 2);
    }

    async fn sign_in_once(
        issuer: &Arc<Issuer>,
        kept: Option<OpenAi>,
    ) -> Result<OpenAi, crate::CmdError> {
        let browser = Arc::clone(issuer);
        run(Provider::stand_in(&issuer.url).unwrap(), kept, move |url| {
            browser.follow(url.as_str());
            Ok(())
        })
        .await
    }

    /// The `chatgpt_sign_in` command's flow: the kept registration in, the account kept only
    /// when the sign-in succeeds.
    async fn sign_in_kept(
        issuer: &Arc<Issuer>,
        accounts: &crate::accounts::Accounts,
    ) -> Result<OpenAi, crate::CmdError> {
        let account = sign_in_once(issuer, accounts.registration()).await?;
        accounts.keep_openai(&account)?;
        Ok(account)
    }

    fn app_home() -> (tempfile::TempDir, crate::accounts::Accounts) {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir(home.path().join("app")).unwrap();
        let accounts = crate::accounts::Accounts::new(home.path());
        (home, accounts)
    }

    #[tokio::test]
    async fn ac1_registration_asks_for_a_client_and_keeps_the_issued_one() {
        let issuer = Arc::new(Issuer::start());
        let account = sign_in_once(&issuer, None).await.unwrap();
        let asked = &issuer.authorize_requests()[0];
        assert_eq!(asked["client_id"], "dynamic_agent_client");
        assert_eq!(asked["agent_name_hint"], "watane");
        assert_eq!(asked["resource"], "https://api.openai.com/v1");
        assert_eq!(
            asked["scope"],
            "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct"
        );
        assert_eq!(asked["code_challenge_method"], "S256");
        assert_eq!(asked["ext_agent_host_id"], account.host_id);
        let uuid = account.host_id.strip_prefix("urn:uuid:").unwrap();
        assert_eq!(uuid.len(), 36);
        assert_eq!(&uuid[14..15], "4");
        assert!(asked["redirect_uri"].starts_with("http://127.0.0.1:"));
        assert!(asked["redirect_uri"].ends_with("/auth/callback"));
        assert_eq!(account.client_id, ISSUED_CLIENT);
        let exchange = &issuer.token_requests()[0];
        assert_eq!(exchange["client_id"], ISSUED_CLIENT);
        assert_eq!(exchange["resource"], "https://api.openai.com/v1");

        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir(home.path().join("app")).unwrap();
        let accounts = crate::accounts::Accounts::new(home.path());
        accounts.keep_openai(&account).unwrap();
        let path = home.path().join("app/accounts/openai.json");
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["version"], 2);
        assert_eq!(saved["host_id"], account.host_id);
        assert_eq!(saved["client_id"], ISSUED_CLIENT);
        assert_eq!(saved["sub"], "stand-in-alice");
        assert_eq!(saved["tokens"]["plan"], "plus");
        assert_eq!(saved["tokens"]["access_token"], "stand-in-access");
        assert_eq!(saved["tokens"]["refresh_token"], "stand-in-refresh");
        assert!(saved["tokens"]["expires_at"].as_u64().unwrap() > 1_700_000_000_000);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode =
                |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&path), 0o600);
            assert_eq!(mode(path.parent().unwrap()), 0o700);
        }
    }

    #[tokio::test]
    async fn ac2_second_sign_in_sends_the_kept_client_and_no_registration() {
        let issuer = Arc::new(Issuer::start());
        let first = sign_in_once(&issuer, None).await.unwrap();
        for kept in [first.clone(), {
            let mut signed_out = first.clone();
            signed_out.tokens = None;
            signed_out
        }] {
            let again = sign_in_once(&issuer, Some(kept)).await.unwrap();
            assert_eq!(again.host_id, first.host_id);
            assert_eq!(again.client_id, first.client_id);
        }
        for asked in &issuer.authorize_requests()[1..] {
            assert_eq!(asked["client_id"], ISSUED_CLIENT);
            assert!(!asked.contains_key("agent_name_hint"));
            assert!(!asked.contains_key("ext_agent_host_id"));
        }
        for exchange in &issuer.token_requests()[1..] {
            assert_eq!(exchange["client_id"], ISSUED_CLIENT);
        }
    }

    #[tokio::test]
    // APP-F-80 (part): checks that each refused or failed attempt ends with its cause and leaves the kept file unchanged; not where Settings shows the cause or the browser page.
    async fn ac3_refused_sign_ins_end_with_their_words_app_f_80() {
        for (fault, message) in [
            (
                TokenFault::MissingScope,
                "ChatGPT did not allow watane to use your plan.",
            ),
            (TokenFault::AccessDenied, "sign-in refused: access_denied"),
            (TokenFault::NoClient, "ChatGPT issued no client for watane."),
            (
                TokenFault::BadClient,
                "ChatGPT issued no client for watane.",
            ),
        ] {
            let issuer = Arc::new(Issuer::with_fault(fault));
            let (home, accounts) = app_home();
            let error = sign_in_kept(&issuer, &accounts).await.err().unwrap();
            assert_eq!(error.message, message, "{fault:?}");
            assert!(!home.path().join("app/accounts/openai.json").exists());
        }
        let issuer = Arc::new(Issuer::start());
        let (home, accounts) = app_home();
        sign_in_kept(&issuer, &accounts).await.unwrap();
        let path = home.path().join("app/accounts/openai.json");
        let before = std::fs::read(&path).unwrap();
        for (fault, message) in [
            (TokenFault::WrongState, "The sign-in state did not match."),
            (
                TokenFault::Signature,
                "the ID token did not check: invalid signature",
            ),
            (
                TokenFault::OtherClient,
                "ChatGPT answered for another client.",
            ),
            (
                TokenFault::OtherSub,
                "the ID token did not check: another ChatGPT account",
            ),
        ] {
            issuer.set_fault(fault);
            let error = sign_in_kept(&issuer, &accounts).await.err().unwrap();
            assert_eq!(error.message, message, "{fault:?}");
            assert_eq!(std::fs::read(&path).unwrap(), before, "{fault:?}");
        }
    }

    #[tokio::test]
    async fn ac5_first_sign_in_refused_for_the_callbacks_client_keeps_nothing() {
        let issuer = Arc::new(Issuer::with_fault(TokenFault::OtherClient));
        let (home, accounts) = app_home();
        let error = sign_in_kept(&issuer, &accounts).await.err().unwrap();
        assert_eq!(error.message, "ChatGPT answered for another client.");
        assert_eq!(issuer.token_requests()[0]["client_id"], "oaiapp_other");
        assert!(!home.path().join("app/accounts/openai.json").exists());
        // A registration over an unusable (version 1) file leaves it byte for byte.
        let issuer = Arc::new(Issuer::start());
        sign_in_kept(&issuer, &accounts).await.unwrap();
        let path = home.path().join("app/accounts/openai.json");
        std::fs::write(&path, r#"{"version":1,"sub":"a"}"#).unwrap();
        let before = std::fs::read(&path).unwrap();
        issuer.set_fault(TokenFault::OtherClient);
        let error = sign_in_kept(&issuer, &accounts).await.err().unwrap();
        assert_eq!(error.message, "ChatGPT answered for another client.");
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    /// S226 user-sim: a first sign-in that the exchange refuses for another client is a refused
    /// attempt (APP-F-80), yet the browser page said all was well.
    #[tokio::test]
    async fn regress_s226_first_sign_in_for_another_client_page_does_not_say_all_is_well() {
        let issuer = Arc::new(Issuer::with_fault(TokenFault::OtherClient));
        let page = Arc::new(std::sync::Mutex::new(String::new()));
        let shown = Arc::clone(&page);
        let error = run(Provider::stand_in(&issuer.url).unwrap(), None, move |url| {
            let body = reqwest::blocking::Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(10))
                .build()
                .unwrap()
                .get(url.as_str())
                .send()
                .unwrap()
                .text()
                .unwrap();
            *shown.lock().unwrap() = body;
            Ok(())
        })
        .await
        .err()
        .unwrap();
        assert_eq!(error.message, "ChatGPT answered for another client.");
        assert_eq!(
            *page.lock().unwrap(),
            "Sign-in did not finish. Return to watane to see why."
        );
    }

    /// The page a browser got for an attempt that ends in `fault` or in a failed keep.
    async fn page_of_attempt(fault: TokenFault, keep_fails: bool) -> (String, crate::CmdError) {
        let issuer = Arc::new(Issuer::with_fault(fault));
        let page = Arc::new(std::sync::Mutex::new(String::new()));
        let shown = Arc::clone(&page);
        let error = attempt(
            Provider::stand_in(&issuer.url).unwrap(),
            None,
            move |url| {
                let body = reqwest::blocking::Client::builder()
                    .no_proxy()
                    .timeout(Duration::from_secs(10))
                    .build()
                    .unwrap()
                    .get(url.as_str())
                    .send()
                    .unwrap()
                    .text()
                    .unwrap();
                *shown.lock().unwrap() = body;
                Ok(())
            },
            async |_| {
                if keep_fails {
                    Err(crate::CmdError::new("io", "keep failed"))
                } else {
                    Ok(())
                }
            },
        )
        .await
        .err()
        .unwrap();
        let page = page.lock().unwrap().clone();
        (page, error)
    }

    #[tokio::test]
    async fn regress_s226_late_failures_page_does_not_say_all_is_well() {
        let refused = "Sign-in did not finish. Return to watane to see why.";
        for (fault, keep_fails, message) in [
            (
                TokenFault::Signature,
                false,
                "the ID token did not check: invalid signature",
            ),
            (
                TokenFault::MissingScope,
                false,
                "ChatGPT did not allow watane to use your plan.",
            ),
            (TokenFault::None, true, "keep failed"),
        ] {
            let (page, error) = page_of_attempt(fault, keep_fails).await;
            assert_eq!(error.message, message, "{fault:?}");
            assert_eq!(page, refused, "{fault:?}");
        }
    }

    #[tokio::test]
    async fn ac3_a_successful_attempt_page_says_to_return() {
        let issuer = Arc::new(Issuer::start());
        let page = Arc::new(std::sync::Mutex::new(String::new()));
        let shown = Arc::clone(&page);
        attempt(
            Provider::stand_in(&issuer.url).unwrap(),
            None,
            move |url| {
                *shown.lock().unwrap() = reqwest::blocking::get(url.as_str())
                    .unwrap()
                    .text()
                    .unwrap();
                Ok(())
            },
            async |_| Ok(()),
        )
        .await
        .unwrap();
        assert_eq!(*page.lock().unwrap(), "You can return to watane.");
    }

    /// A browser that sends the answer and goes away before its page neither fails nor holds
    /// the attempt (19.1, step 3).
    #[tokio::test]
    async fn ac3_a_browser_gone_before_its_page_does_not_fail_or_hold_the_attempt() {
        let issuer = Arc::new(Issuer::start());
        let seen = Arc::clone(&issuer);
        let account = tokio::time::timeout(
            Duration::from_secs(10),
            attempt(
                Provider::stand_in(&issuer.url).unwrap(),
                None,
                move |url| {
                    let redirect = reqwest::blocking::Client::builder()
                        .no_proxy()
                        .redirect(reqwest::redirect::Policy::none())
                        .build()
                        .unwrap()
                        .get(url.as_str())
                        .send()
                        .unwrap();
                    let callback = redirect.headers()["location"].to_str().unwrap();
                    let callback = tauri::Url::parse(callback).unwrap();
                    let host = format!(
                        "{}:{}",
                        callback.host_str().unwrap(),
                        callback.port().unwrap()
                    );
                    let mut socket = std::net::TcpStream::connect(host).unwrap();
                    let target = format!("{}?{}", callback.path(), callback.query().unwrap());
                    write!(socket, "GET {target} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
                    // Go away only once the attempt has taken the answer (its token
                    // exchange reached the issuer), as a real browser waits for its page.
                    let deadline = std::time::Instant::now() + Duration::from_secs(8);
                    while seen.token_requests().is_empty() {
                        assert!(std::time::Instant::now() < deadline, "no token exchange");
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    // The server may have closed already (macOS: ENOTCONN); going away must not fail.
                    let _ = socket.shutdown(std::net::Shutdown::Both);
                    Ok(())
                },
                async |_| Ok(()),
            ),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(account.tokens.is_some());
    }

    #[tokio::test]
    async fn ac5_only_invalid_client_names_another_client() {
        let generic = "OpenAI refused the request to exchange the OpenID authorization code.";
        for fault in [
            TokenFault::ExchangeInvalidGrant,
            TokenFault::ExchangeServerError,
        ] {
            let issuer = Arc::new(Issuer::with_fault(fault));
            let (home, accounts) = app_home();
            let error = sign_in_kept(&issuer, &accounts).await.err().unwrap();
            assert_eq!(error.message, generic, "{fault:?} registering");
            assert!(!home.path().join("app/accounts/openai.json").exists());
        }
        // A kept client's refused exchange is not a claim about another client.
        let issuer = Arc::new(Issuer::start());
        let (_home, accounts) = app_home();
        sign_in_kept(&issuer, &accounts).await.unwrap();
        for fault in [
            TokenFault::ExchangeInvalidGrant,
            TokenFault::ExchangeInvalidClient,
        ] {
            issuer.set_fault(fault);
            let error = sign_in_kept(&issuer, &accounts).await.err().unwrap();
            assert_eq!(error.message, generic, "{fault:?} kept");
        }
        // A 401 `invalid_client` on a registration names another client too.
        let issuer = Arc::new(Issuer::with_fault(TokenFault::ExchangeInvalidClient));
        let (_home, accounts) = app_home();
        let error = sign_in_kept(&issuer, &accounts).await.err().unwrap();
        assert_eq!(error.message, "ChatGPT answered for another client.");
    }

    #[tokio::test]
    async fn ac6_next_sign_in_after_a_version_1_file_registers_and_replaces_it() {
        let issuer = Arc::new(Issuer::start());
        let (home, accounts) = app_home();
        let path = home.path().join("app/accounts/openai.json");
        // A first sign-in makes the private folder and file; then the file becomes version 1.
        sign_in_kept(&issuer, &accounts).await.unwrap();
        std::fs::write(
            &path,
            r#"{"version":1,"access_token":"old","refresh_token":"old","expires_at":1,"sub":"a","plan":"plus"}"#,
        )
        .unwrap();
        assert_eq!(accounts.chatgpt()["signedIn"], false);
        let account = sign_in_kept(&issuer, &accounts).await.unwrap();
        let asked = issuer.authorize_requests().last().cloned().unwrap();
        assert_eq!(asked["client_id"], "dynamic_agent_client");
        assert_eq!(asked["ext_agent_host_id"], account.host_id);
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["version"], 2);
        assert_eq!(saved["client_id"], ISSUED_CLIENT);
        assert_eq!(
            accounts.chatgpt(),
            serde_json::json!({"signedIn":true,"plan":"plus","error":null})
        );
    }

    #[tokio::test]
    // APP-F-80 (part): checks that the loopback listener answers only its callback path, fails a wrong state and closes after the first match; not the Settings text or the kept result.
    async fn ac4_listener_ignores_other_paths_and_closes_after_the_first_match_app_f_80() {
        for valid_state in [true, false] {
            let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
            let addr = socket.local_addr().unwrap();
            let attempt = Attempt::new(addr.port()).unwrap();
            let mut url = attempt.redirect.clone();
            let state = if valid_state {
                &attempt.state
            } else {
                "wrong-state"
            };
            url.query_pairs_mut()
                .append_pair("state", state)
                .append_pair("code", "test-code")
                .append_pair("client_id", "oaiapp_x");
            let listener =
                tokio::spawn(async move { wait_for_callback(socket, &attempt, None).await });
            let client = Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(5))
                .build()
                .unwrap();

            let different_path = format!("http://{addr}/different");
            let wrong = client.get(different_path).send().await.unwrap();
            assert_eq!(wrong.status(), StatusCode::NOT_FOUND);

            // An unrelated browser connection can stall before finishing its request.
            let mut unrelated = std::net::TcpStream::connect(addr).unwrap();
            unrelated
                .write_all(b"GET /unrelated HTTP/1.1\r\nHost: localhost\r\n")
                .unwrap();
            let answer = tokio::spawn(client.get(url.clone()).send());
            // Only an accepted answer says all is well (19.1, step 3).
            let page = if valid_state {
                "You can return to watane."
            } else {
                "Sign-in did not finish. Return to watane to see why."
            };
            // The page waits for the outcome of the whole attempt.
            let page_text =
                tokio::spawn(async move { answer.await.unwrap().unwrap().text().await.unwrap() });
            let result = tokio::time::timeout(Duration::from_secs(1), listener)
                .await
                .unwrap()
                .unwrap();
            if valid_state {
                let (code, done) = result.unwrap();
                assert_eq!(code, ("test-code".into(), "oaiapp_x".into()));
                done.send(()).unwrap();
                assert_eq!(page_text.await.unwrap(), page);
            } else {
                assert_eq!(
                    result.err().unwrap().message,
                    "The sign-in state did not match."
                );
                assert_eq!(page_text.await.unwrap(), page);
            }
            assert!(client.get(url).send().await.unwrap_err().is_connect());
        }
    }

    #[tokio::test]
    // APP-F-80 (part): checks that the browser page says the sign-in did not finish for every refused answer and says to return only for an accepted one; not the Settings text.
    async fn ac3_every_refused_answer_gets_the_did_not_finish_page_app_f_80() {
        let accepted = "state=s&code=c&client_id=oaiapp_x";
        for (query, kept, shown) in [
            (accepted, None, "You can return to watane."),
            ("state=s&error=access_denied", None, "no"),
            ("state=wrong&code=c&client_id=oaiapp_x", None, "no"),
            (
                "state=s&code=c&client_id=oaiapp_x",
                Some("oaiapp_kept"),
                "no",
            ),
            ("state=s&client_id=oaiapp_x", None, "no"),
            ("state=s&code=c", None, "no"),
        ] {
            let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
            let addr = socket.local_addr().unwrap();
            let mut attempt = Attempt::new(addr.port()).unwrap();
            attempt.state = "s".into();
            let path = attempt.redirect.path().to_owned();
            let listener =
                tokio::spawn(async move { wait_for_callback(socket, &attempt, kept).await });
            let client = Client::builder().no_proxy().build().unwrap();
            let page = tokio::spawn(client.get(format!("http://{addr}{path}?{query}")).send());
            let answer = listener.await.unwrap();
            if let Ok((_, done)) = answer {
                done.send(()).unwrap();
            }
            let page = page.await.unwrap().unwrap().text().await.unwrap();
            let shown = if shown == "no" {
                "Sign-in did not finish. Return to watane to see why."
            } else {
                shown
            };
            assert_eq!(page, shown, "{query} {kept:?}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn ac4_listener_closes_at_five_minutes_without_an_answer() {
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let addr = socket.local_addr().unwrap();
        // Bind the probe while the listener still owns its port. On Windows, an
        // unbound connect after the listener closes can choose that same port
        // as its source and connect to itself instead of getting Refused.
        let probe = tokio::net::TcpSocket::new_v4().unwrap();
        probe.bind((Ipv4Addr::LOCALHOST, 0).into()).unwrap();
        assert_ne!(probe.local_addr().unwrap().port(), addr.port());
        let attempt = Attempt::new(addr.port()).unwrap();
        let before = tokio::time::Instant::now();
        let error = with_timeout(ATTEMPT_TIMEOUT, wait_for_callback(socket, &attempt, None))
            .await
            .unwrap_err();
        assert_eq!(before.elapsed(), Duration::from_secs(300));
        assert_eq!(error.code, "unavailable");
        assert_eq!(
            probe.connect(addr).await.unwrap_err().kind(),
            std::io::ErrorKind::ConnectionRefused,
        );
    }

    #[tokio::test]
    async fn ac5_invalid_tokens_never_produce_account_material() {
        for (fault, cause) in [
            (TokenFault::Signature, "invalid signature"),
            (TokenFault::Issuer, "the issuer did not match"),
            (TokenFault::Audience, "the audience did not match"),
            (TokenFault::AudienceListExtra, "the audience did not match"),
            (TokenFault::Nonce, "the nonce did not match"),
            (TokenFault::Expired, "the token expired"),
            (
                TokenFault::Algorithm,
                "the token did not name an RS256 signing key",
            ),
        ] {
            let issuer = Arc::new(Issuer::with_fault(fault));
            let browser = Arc::clone(&issuer);
            let error = run(Provider::stand_in(&issuer.url).unwrap(), None, move |url| {
                browser.follow(url.as_str());
                Ok(())
            })
            .await
            .err()
            .unwrap();
            assert_eq!(error.code, "bad_input", "{fault:?}");
            assert_eq!(
                error.message,
                format!("the ID token did not check: {cause}")
            );
        }
        let issuer = Arc::new(Issuer::with_fault(TokenFault::AudienceList));
        let browser = Arc::clone(&issuer);
        run(Provider::stand_in(&issuer.url).unwrap(), None, move |url| {
            browser.follow(url.as_str());
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn ac1_no_plan_still_signs_in_without_a_plan() {
        for fault in [
            TokenFault::NoPlan,
            TokenFault::NoAuth,
            TokenFault::EmptyPlan,
        ] {
            let issuer = Arc::new(Issuer::with_fault(fault));
            let (home, accounts) = app_home();
            let account = sign_in_kept(&issuer, &accounts).await.unwrap();
            assert_eq!(account.sub, "stand-in-alice", "{fault:?}");
            assert_eq!(account.tokens.as_ref().unwrap().plan, None, "{fault:?}");
            let saved: serde_json::Value = serde_json::from_slice(
                &std::fs::read(home.path().join("app/accounts/openai.json")).unwrap(),
            )
            .unwrap();
            assert!(saved["tokens"].is_object(), "{fault:?}");
            assert!(saved["tokens"].get("plan").is_none(), "{fault:?}");
            assert_eq!(accounts.chatgpt()["signedIn"], true);
            assert_eq!(accounts.chatgpt()["plan"], serde_json::Value::Null);
        }
    }

    #[tokio::test]
    async fn ac5_sign_in_response_is_the_plan_or_null() {
        for (fault, expected) in [
            (TokenFault::None, serde_json::json!({"plan":"plus"})),
            (TokenFault::NoPlan, serde_json::json!({"plan":null})),
        ] {
            let issuer = Arc::new(Issuer::with_fault(fault));
            let (_home, accounts) = app_home();
            let account = sign_in_kept(&issuer, &accounts).await.unwrap();
            let response = super::sign_in_response(&account);
            assert_eq!(response, expected, "{fault:?}");
            assert_eq!(response.to_string(), expected.to_string(), "{fault:?}");
        }
    }

    #[tokio::test]
    async fn ac6_plan_diagnostic_is_emitted_once_after_success_and_never_after_failure() {
        super::NOTES.with(|notes| *notes.borrow_mut() = Some(vec![]));
        let notes = || super::NOTES.with(|notes| notes.borrow().clone().unwrap());
        let (_home, accounts) = app_home();
        let issuer = Arc::new(Issuer::with_fault(TokenFault::Nonce));
        assert!(sign_in_kept(&issuer, &accounts).await.is_err());
        assert!(notes().is_empty(), "{:?}", notes());
        let issuer = Arc::new(Issuer::with_fault(TokenFault::NoPlan));
        sign_in_kept(&issuer, &accounts).await.unwrap();
        assert_eq!(notes().len(), 1, "{:?}", notes());
        assert!(!notes()[0].is_empty());
        let issuer = Arc::new(Issuer::with_fault(TokenFault::None));
        sign_in_kept(&issuer, &accounts).await.unwrap();
        assert_eq!(notes().len(), 1, "a plan carries no diagnostic");
    }

    #[tokio::test]
    async fn ac3_empty_subject_ends_the_attempt_and_writes_nothing() {
        let issuer = Arc::new(Issuer::with_fault(TokenFault::EmptySub));
        let (home, accounts) = app_home();
        let error = sign_in_kept(&issuer, &accounts).await.err().unwrap();
        assert_eq!(error.code, "bad_input");
        assert_eq!(
            error.message,
            "the ID token did not check: the subject was empty"
        );
        assert!(!home.path().join("app/accounts/openai.json").exists());
    }

    #[test]
    fn ac5_missing_plan_note_names_keys_and_no_values() {
        let claims = serde_json::json!({
            "sub": "SECRET-SUB", "iss": "SECRET-ISS", "zeta": {"inner-key": "SECRET-NEST"},
            "list": ["SECRET-ITEM"],
            "https://api.openai.com/auth": {
                "chatgpt_account_id": "SECRET-ACCT", "a_nested": {"deep": "SECRET-DEEP"},
                "arr": ["SECRET-ARR"]
            },
        });
        let note = missing_plan_note(claims.as_object().unwrap());
        for key in [
            "sub",
            "iss",
            "zeta",
            "list",
            "chatgpt_account_id",
            "a_nested",
            "arr",
        ] {
            assert!(note.contains(key), "{note}");
        }
        for hidden in ["SECRET", "inner-key", "deep"] {
            assert!(!note.contains(hidden), "{note}");
        }
        assert!(
            note.contains("[a_nested, arr, chatgpt_account_id]"),
            "{note}"
        );
        assert!(
            note.contains("[https://api.openai.com/auth, iss, list, sub, zeta]"),
            "{note}"
        );
        let bare = missing_plan_note(
            serde_json::json!({"sub": "SECRET-SUB"})
                .as_object()
                .unwrap(),
        );
        assert!(bare.contains("no auth object"), "{bare}");
        assert!(!bare.contains("SECRET"), "{bare}");
    }

    #[test]
    fn ac2_callback_may_repeat_the_kept_client() {
        let uri = "/auth/callback?state=e&code=c&client_id=oaiapp_kept"
            .parse()
            .unwrap();
        let answer = callback_code(&uri, "e", Some("oaiapp_kept")).unwrap();
        assert_eq!(answer, ("c".into(), "oaiapp_kept".into()));
    }

    #[test]
    fn ac1_host_ids_are_random_v4_urns() {
        let ids: Vec<String> = (0..64).map(|_| super::new_host_id().unwrap()).collect();
        for id in &ids {
            let uuid = id.strip_prefix("urn:uuid:").unwrap();
            let dashes: Vec<usize> = uuid.match_indices('-').map(|(i, _)| i).collect();
            assert_eq!((uuid.len(), dashes), (36, vec![8, 13, 18, 23]), "{id}");
            assert_eq!(&uuid[14..15], "4", "{id}");
            assert!("89ab".contains(&uuid[19..20]), "{id}");
        }
        // The bits beside the version and the variant stay random.
        for at in [15, 20] {
            let seen: std::collections::HashSet<&str> =
                ids.iter().map(|id| &id[9 + at..10 + at]).collect();
            assert!(seen.len() > 1, "position {at} never varies");
        }
    }
}
