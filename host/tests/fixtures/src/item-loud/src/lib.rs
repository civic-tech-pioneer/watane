wit_bindgen::generate!({ path: "../../mods/item-loud/wit", world: "item-loud", generate_all });
struct Guest;
impl exports::mods::menu::menu::Guest for Guest {
    fn ask() -> Vec<String> {
        // The event is in the outbox when the answer fails: the host must drop it (HOST-F-47).
        mods::item_loud::loud::noted();
        panic!("loud answer");
    }
    fn clicked(_id: String) {
        // The same event from a call that succeeds reaches item-ear.
        mods::item_loud::loud::noted();
    }
}
export!(Guest);
