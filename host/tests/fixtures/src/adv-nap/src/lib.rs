//! adversary S443 r2: a 0.2.0 guest that blocks in a WASI 0.2 sleep.
wit_bindgen::generate!({ path: "../../mods/adv-nap/wit", world: "adv-nap", generate_all });
struct P;
impl exports::mods::adv_nap::api::Guest for P {
    async fn nap() -> u32 {
        std::thread::sleep(std::time::Duration::from_secs(3600));
        1
    }
    async fn quick() -> u32 {
        42
    }
}
export!(P);
