//! S448 adversary: a session provider that returns, takes and drops sessions.
wit_bindgen::generate!({ path: "../../mods/adv448p/wit", world: "adv448p", generate_all });
use std::sync::atomic::{AtomicU32, Ordering};
use watane::host::claude_session::Session;
static N: AtomicU32 = AtomicU32::new(0);
struct P;
async fn start(launch: &str) -> Result<Session, String> {
    let s = watane::host::claude_code::start(launch).map_err(|e| format!("{e:?}"))?;
    s.session.await.map_err(|e| format!("{e:?}"))
}
impl exports::mods::adv448p::api::Guest for P {
    async fn bump() -> u32 { N.fetch_add(1, Ordering::SeqCst) + 1 }
    async fn begin(launch: String) -> Result<Session, String> { start(&launch).await }
    async fn opt(launch: String) -> Option<Session> { start(&launch).await.ok() }
    async fn lst(launch: String) -> Vec<Session> { start(&launch).await.into_iter().collect() }
    async fn record_case() -> exports::mods::adv448p::api::Wrapped { panic!("shape-only fixture") }
    async fn tuple_case() -> (Session, String) { panic!("shape-only fixture") }
    async fn err_case() -> Result<String, Session> { panic!("shape-only fixture") }
    async fn take(s: Session) -> u32 { match s.events() { Ok(_) => 1, Err(_) => 2 } }
    async fn peek(s: &Session) -> u32 { match s.events() { Ok(_) => 1, Err(_) => 2 } }
    async fn drop_future(launch: String) -> String {
        match watane::host::claude_code::start(&launch) { Ok(s) => { drop(s); "dropped".into() } Err(e) => format!("{e:?}") }
    }
    async fn drop_session(launch: String) -> String {
        match start(&launch).await { Ok(s) => { drop(s); "dropped".into() } Err(e) => e }
    }
}
export!(P);
