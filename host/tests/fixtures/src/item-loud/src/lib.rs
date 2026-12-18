wit_bindgen::generate!({ path: "../../mods/item-loud/wit", world: "item-loud", generate_all });
struct Guest;
impl exports::mods::menu::menu::Guest for Guest {
    async fn ask() -> Result<Vec<String>, watane::host::refusal::Code> {
        // The event is in the outbox when the answer fails: the host must drop it (HOST-F-47).
        mods::item_loud::loud::noted("failed".into()).await.expect("event delivery");
        panic!("loud answer");
    }
    async fn clicked(_id: String) -> Result<(), watane::host::refusal::Code> {
        // The same event from a call that succeeds reaches item-ear.
        mods::item_loud::loud::noted("control".into()).await.expect("event delivery");
        Ok(())
    }
}
export!(Guest);
