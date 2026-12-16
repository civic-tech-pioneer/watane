//! Timer call held in flight across the host commit boundary.
wit_bindgen::generate!({ path: "../../mods/advo-front/wit", world: "advo-front", generate_all });
struct Guest;
impl exports::mods::advo_front::api::Guest for Guest {
    async fn try_after_then_sleep(id: String, ms: u64, sleep_ms: u64) -> String {
        let answer = mods::advo::api::try_after(id, ms).await;
        std::thread::sleep(std::time::Duration::from_millis(sleep_ms));
        answer
    }
}
export!(Guest);
