wit_bindgen::generate!({ path: "../../mods/item-b/wit", world: "item-b", generate_all });
struct Guest;
impl exports::mods::item_b::api::Guest for Guest {
    async fn asked() -> bool {
        watane::host::state::get("asked")
            .expect("state get")
            .is_some()
    }
}
impl exports::mods::menu::menu::Guest for Guest {
    async fn ask() -> Result<Vec<String>, watane::host::refusal::Code> {
        watane::host::state::put("asked", b"1").expect("state put");
        Ok(vec!["b".into()])
    }
    async fn clicked(id: String) -> Result<(), watane::host::refusal::Code> {
        watane::host::state::put("clicked", id.as_bytes()).expect("state put");
        Ok(())
    }
}
export!(Guest);
