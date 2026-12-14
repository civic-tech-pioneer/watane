//! A subscription that never returns before cancellation (TECHNICAL 9.2).
wit_bindgen::generate!({ path: "../../mods/adv-s502-sub/wit", world: "adv-s502-sub", generate_all });

struct Guest;
impl exports::mods::adv_s502_src::changes::Guest for Guest {
    async fn ping(_value: u32) -> Result<(), watane::host::refusal::Code> {
        watane::host::caller::on_cancel().await;
        Ok(())
    }
}
export!(Guest);
