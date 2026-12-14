//! Collect provider for the S521 held-subscriber regression.
wit_bindgen::generate!({ path: "../../mods/s521-collect/wit", world: "s521-collect", generate_all });

struct Guest;
impl exports::mods::s521_collect::api::Guest for Guest {
    async fn collect() -> u32 {
        mods::s521_collect::offers::answer().expect("collect response").len() as u32
    }
    async fn emit(value: u32) -> u32 {
        mods::s521_collect::changes::counted(value).await.expect("source event");
        value
    }
}
export!(Guest);
