//! A linked async provider for the S443 r3 regressions (TECHNICAL 5.3, 6.2).
wit_bindgen::generate!({ path: "../../mods/bytes-prov/wit", world: "bytes-prov", generate_all });


struct Provider;

impl exports::mods::bytes_prov::api::Guest for Provider {
    async fn take(data: Vec<u8>) -> u32 {
        data.len() as u32
    }
}

export!(Provider);
