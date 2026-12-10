//! S448 adversary: a client that receives sessions in wrappers and passes them as parameters.
wit_bindgen::generate!({ path: "../../mods/adv448c/wit", world: "adv448c", generate_all });
use mods::adv448p::api as p;
use std::sync::atomic::{AtomicU32, Ordering};
static N: AtomicU32 = AtomicU32::new(0);
struct C;
impl exports::mods::adv448c::api::Guest for C {
    async fn bump() -> u32 { N.fetch_add(1, Ordering::SeqCst) + 1 }
    async fn call_opt(launch: String) -> String {
        match p::opt(launch).await { Some(s) => format!("some:{:?}", s.events().is_ok()), None => "none".into() }
    }
    async fn call_lst(launch: String) -> String { format!("len:{}", p::lst(launch).await.len()) }
    async fn call_record() -> String { drop(p::record_case().await); "record".into() }
    async fn call_tuple() -> String { drop(p::tuple_case().await); "tuple".into() }
    async fn call_err() -> String { drop(p::err_case().await); "err".into() }
    async fn give(launch: String) -> String {
        let s = match p::begin(launch).await { Ok(s) => s, Err(e) => return format!("begin:{e}") };
        format!("take:{}", p::take(s).await)
    }
    async fn lend(launch: String) -> String {
        let s = match p::begin(launch).await { Ok(s) => s, Err(e) => return format!("begin:{e}") };
        let r = p::peek(&s).await;
        format!("peek:{} mine:{:?}", r, s.events().is_ok())
    }
}
export!(C);
