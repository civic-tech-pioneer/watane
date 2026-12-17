wit_bindgen::generate!({ path: "../../mods/counter/wit", world: "counter", generate_all });
struct Counter;
impl exports::mods::counter::api::Guest for Counter {
    async fn get() -> u32 {
        watane::host::state::get("count").expect("state get")
            .map(|v| u32::from_le_bytes(v.try_into().unwrap()))
            .unwrap_or(0)
    }
    async fn add() -> u32 {
        let count = Self::get().await + 1;
        watane::host::state::put("count", &count.to_le_bytes()).expect("state put");
        mods::counter::changes::counted(count).await.expect("event delivery");
        count
    }
    async fn add_then_fail() {
        Self::add().await;
        panic!("deliberate failure");
    }
    async fn who() -> String {
        watane::host::caller::who().expect("caller who")
    }
}
export!(Counter);
