//! Sync collect responder that emits an event for S521.
wit_bindgen::generate!({ path: "../../mods/s521-response/wit", world: "s521-response", generate_all });

struct Guest;
impl exports::mods::s521_collect::offers::Guest for Guest {
    fn answer() -> Result<Vec<u32>, watane::host::refusal::Code> {
        mods::s521_response::changes::counted(77)?;
        Ok(vec![1])
    }
}
export!(Guest);
