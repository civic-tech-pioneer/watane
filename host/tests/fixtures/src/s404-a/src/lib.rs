wit_bindgen::generate!({ path: "../../mods/s404-a/wit", world: "s404-a", generate_all });
struct Guest;
impl exports::mods::s404_a::api::Guest for Guest { fn ping() { mods::s404_b::api::ping(); mods::s404_c::api::ping(); } }
export!(Guest);
