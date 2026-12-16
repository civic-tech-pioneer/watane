wit_bindgen::generate!({ path: "../../mods/adv-s524-spin/wit", world: "adv-s524-spin", generate_all });

use core::sync::atomic::{AtomicU32, Ordering};
static KEEP_SPINNING: AtomicU32 = AtomicU32::new(1);

struct Spin;
impl exports::mods::adv_s524_spin::api::Guest for Spin {
    async fn spin() -> u32 {
        loop {
            core::hint::spin_loop();
            if core::hint::black_box(KEEP_SPINNING.load(Ordering::SeqCst)) == 0 {
                return 0;
            }
        }
    }
}
export!(Spin);
