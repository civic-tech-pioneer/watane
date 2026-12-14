//! A slow subscriber for interleaved detached jobs (TECHNICAL 9.2).
wit_bindgen::generate!({ path: "../../mods/adv-s502-slow/wit", world: "adv-s502-slow", generate_all });

fn heard() -> u32 {
    watane::host::state::get("heard")
        .expect("heard get")
        .map(|bytes| u32::from_le_bytes(bytes.try_into().expect("heard bytes")))
        .unwrap_or(0)
}

struct Guest;
impl exports::mods::adv_s502_slow::api::Guest for Guest {
    async fn heard() -> u32 {
        heard()
    }
}
impl exports::mods::adv_s502_src::changes::Guest for Guest {
    async fn ping(_value: u32) -> Result<(), watane::host::refusal::Code> {
        std::thread::sleep(std::time::Duration::from_millis(5));
        watane::host::state::put("heard", &(heard() + 1).to_le_bytes()).expect("heard put");
        Ok(())
    }
}
export!(Guest);
