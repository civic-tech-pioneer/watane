wit_bindgen::generate!({ path: "../../mods/item-back/wit", world: "item-back", generate_all });
struct Guest;
impl exports::mods::menu::menu::Guest for Guest {
    async fn ask() -> Result<Vec<String>, watane::host::refusal::Code> {
        Ok(vec![mods::menu::api::ping().await])
    }
    async fn clicked(_id: String) -> Result<(), watane::host::refusal::Code> { Ok(()) }
}
export!(Guest);
