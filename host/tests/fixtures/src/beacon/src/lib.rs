wit_bindgen::generate!({ path: "../../mods/beacon/wit", world: "beacon", generate_all });
struct Guest;
impl exports::mods::beacon::api::Guest for Guest {
    fn ring(note: String) {
        mods::beacon::events::rang(&note);
    }
}
export!(Guest);
