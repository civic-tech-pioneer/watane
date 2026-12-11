//! After link reversal, M's original timer calls W's workflow under origin W.

wit_bindgen::generate!({ path: "../../mods/wf-m-final/wit", world: "wf-middle", generate_all });

struct M;
impl exports::watane::host::timer_sink::Guest for M {
    async fn fired(id: String) {
        if id != "to-w" { return; }
        let future = watane::workflow::workflow::start("review".into(), "ambiguous".into(), b"10".to_vec()).await;
        let result = format!("{:?}", future.await);
        watane::host::state::put("ambiguous-result", result.as_bytes()).expect("put result");
        watane::host::state::commit().expect("commit result");
    }
}
impl exports::mods::wf_middle::api::Guest for M {
    async fn outcome() -> String {
        watane::host::state::get("ambiguous-result").expect("get result")
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_else(|| "waiting".into())
    }
}
export!(M);
