//! Kernel-shaped offers collect fixture for S452 contract tests (TECHNICAL 8.1).
wit_bindgen::generate!({ path: "../../mods/s452-kernel/wit", world: "agent", generate_all });

struct Guest;

impl exports::mods::agent::api::Guest for Guest {
    async fn profiles() -> Vec<mods::agent::offers::OfferedProfile> {
        mods::agent::offers::profiles().expect("offers collect was refused")
    }
}

export!(Guest);
