//! P21 fixture without followed-read import (TECHNICAL 6.14).
wit_bindgen::generate!({ path: "../../mods/followed-reader-bystand/wit", world: "reader", generate_all });
struct Guest;
impl exports::mods::followed_reader_bystand::api::Guest for Guest {
    fn read(_: String, _: String) -> String { "no-read".into() }
}
export!(Guest);
