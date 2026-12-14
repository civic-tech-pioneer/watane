wit_bindgen::generate!({ path: "../../mods/s524-holder/wit", world: "s524-holder", generate_all });
struct Holder;
impl exports::mods::s524_holder::api::Guest for Holder {
    async fn receive() -> bool {
        let counter = mods::s524_maker::api::make(7).await;
        drop(counter);
        true
    }
}
export!(Holder);
