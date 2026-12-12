//! S452 wide optional collect subscriber (TECHNICAL 9.4).
wit_bindgen::generate!({ path: "../../mods/adv-s452-tsua/wit", world: "adv-s452-tsua", generate_all });
struct Guest;
impl exports::mods::adv_s452_tvic::offers::Guest for Guest {
    fn collect() -> Result<Vec<Option<exports::mods::adv_s452_tvic::offers::Big>>, watane::host::refusal::Code> {
        Ok(vec![None; 110_000])
    }
}
export!(Guest);
