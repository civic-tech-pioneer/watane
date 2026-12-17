wit_bindgen::generate!({ path: "../../mods/s524-mismatch/wit", world: "s524-mismatch", generate_all });
struct Mismatch;
impl exports::mods::s524_mismatch::api::Guest for Mismatch {
    async fn run() -> u32 {
        mods::s524_maker::api::make_nested(1).await[0].item.get().await as u32
    }
}
export!(Mismatch);
