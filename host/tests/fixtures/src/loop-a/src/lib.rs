wit_bindgen::generate!({ path: "../../mods/loop-a/wit", world: "loop-a", generate_all });
struct Guest;
impl exports::mods::loop_a::api::Guest for Guest {
    async fn start() {
        mods::loop_a::events::ping(0).await.expect("event delivery");
    }
    async fn count() -> u32 {
        watane::host::state::get("count").expect("state get")
            .map(|v| u32::from_le_bytes(v.try_into().unwrap()))
            .unwrap_or(0)
    }
}
impl exports::mods::loop_b::events::Guest for Guest {
    async fn ping(n: u32) -> Result<(), watane::host::refusal::Code> {
        let count = <Self as exports::mods::loop_a::api::Guest>::count().await + 1;
        watane::host::state::put("count", &count.to_le_bytes()).expect("state put");
        mods::loop_a::events::ping(n + 1).await?;
        Ok(())
    }
}
export!(Guest);
