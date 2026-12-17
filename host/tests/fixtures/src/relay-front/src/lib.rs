wit_bindgen::generate!({ path: "../../mods/relay-front/wit", world: "relay-front", generate_all });
struct Guest;
impl exports::mods::relay_front::api::Guest for Guest {
    async fn after_then_fail(id: String, ms: u64) {
        let _ = mods::relay::api::after(id, ms).await;
        panic!("failed after");
    }
    async fn who() -> String {
        mods::relay::api::who().await
    }
}
export!(Guest);
