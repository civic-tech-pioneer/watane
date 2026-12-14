//! Listener for a collect responder's sync event in S521.
wit_bindgen::generate!({ path: "../../mods/s521-response-listener/wit", world: "s521-response-listener", generate_all });

struct Guest;
impl exports::mods::s521_response::changes::Guest for Guest {
    fn counted(_value: u32) -> Result<(), watane::host::refusal::Code> { Ok(()) }
}
export!(Guest);
