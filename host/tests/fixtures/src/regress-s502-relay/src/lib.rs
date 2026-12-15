//! An ordinary subscriber that counts each detached event (TECHNICAL 9.2).
wit_bindgen::generate!({ path: "../../mods/regress-s502-relay/wit", world: "regress-s502-relay", generate_all });

fn heard() -> u32 {
    watane::host::state::get("heard")
        .expect("heard get")
        .map(|bytes| u32::from_le_bytes(bytes.try_into().expect("heard bytes")))
        .unwrap_or(0)
}

struct Guest;
impl exports::mods::regress_s502_relay::api::Guest for Guest {
    async fn heard() -> u32 {
        heard()
    }
}
impl exports::mods::adv_s502_src::changes::Guest for Guest {
    async fn ping(value: u32) -> Result<(), watane::host::refusal::Code> {
        watane::host::state::put("heard", &(heard() + 1).to_le_bytes()).expect("heard put");
        let _ = mods::regress_s502_relay::changes::ping(value).await;
        Ok(())
    }
}
export!(Guest);
