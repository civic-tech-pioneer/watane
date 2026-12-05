wit_bindgen::generate!({ path: "../../mods/shelf-other/wit", world: "shelf", generate_all });
struct Guest;
impl exports::mods::shelf::other::Guest for Guest {
    fn ping() -> String {
        "pong".into()
    }
}
export!(Guest);
