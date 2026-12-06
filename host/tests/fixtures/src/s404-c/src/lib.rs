wit_bindgen::generate!({ path: "../../mods/s404-c/wit", world: "s404-c", generate_all });
struct Guest;
impl exports::mods::s404_c::api::Guest for Guest { fn ping() { mods::s404_d::api::ping(); } }
export!(Guest);
