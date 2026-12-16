wit_bindgen::generate!({ path: "../../mods/item-ear/wit", world: "item-ear", generate_all });
struct Guest;
impl exports::mods::item_loud::loud::Guest for Guest {
    fn noted() {
        watane::host::state::put("heard", b"1").expect("state put");
    }
}
export!(Guest);
