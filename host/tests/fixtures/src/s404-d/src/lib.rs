wit_bindgen::generate!({ path: "../../mods/s404-d/wit", world: "s404-d", generate_all });
struct Guest;
impl exports::mods::s404_d::api::Guest for Guest { fn ping() {  } }
export!(Guest);
