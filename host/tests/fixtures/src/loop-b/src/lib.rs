wit_bindgen::generate!({ path: "../../mods/loop-b/wit", world: "loop-b", generate_all });
struct Guest;
impl exports::mods::loop_b::api::Guest for Guest {
    async fn count() -> u32 {
        watane::host::state::get("count").expect("state get")
            .map(|v| u32::from_le_bytes(v.try_into().unwrap()))
            .unwrap_or(0)
    }
}
impl exports::mods::loop_a::events::Guest for Guest {
    async fn ping(n: u32) -> Result<(), watane::host::refusal::Code> {
        let count = <Self as exports::mods::loop_b::api::Guest>::count().await + 1;
        watane::host::state::put("count", &count.to_le_bytes()).expect("state put");
        mods::loop_b::events::ping(n + 1).await?;
        Ok(())
    }
}
export!(Guest);
