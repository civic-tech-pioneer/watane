wit_bindgen::generate!({ path: "../../mods/item-a/wit", world: "item-a", generate_all });
struct Guest;
impl exports::mods::menu::menu::Guest for Guest {
    async fn ask() -> Result<Vec<String>, watane::host::refusal::Code> {
        watane::host::state::put("asked", b"1").expect("state put");
        Ok(vec!["a".into()])
    }
    async fn clicked(id: String) -> Result<(), watane::host::refusal::Code> {
        watane::host::state::put("clicked", id.as_bytes()).expect("state put");
        Ok(())
    }
}
export!(Guest);
