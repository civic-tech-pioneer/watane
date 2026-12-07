wit_bindgen::generate!({ path: "../../mods/s404-b/wit", world: "s404-b", generate_all });
struct Guest;
impl exports::mods::s404_b::api::Guest for Guest { fn ping() { mods::s404_d::api::ping(); } }
export!(Guest);
