wit_bindgen::generate!({ path: "../../mods/follow/wit", world: "follow", generate_all });
struct Guest;
impl exports::mods::beacon::events::Guest for Guest {
    fn rang(note: String) {
        // A write, so that the host ends the delivery with `changed` (host 9.2 step 6).
        watane::host::state::put("last", note.as_bytes());
        mods::follow::events::followed(&note);
    }
}
export!(Guest);
