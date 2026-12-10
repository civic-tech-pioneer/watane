//! A linked async provider for the S443 r3 regressions (TECHNICAL 5.3, 6.2).
wit_bindgen::generate!({ path: "../../mods/rec-prov/wit", world: "rec-prov", generate_all });

use exports::mods::rec_prov::api::{Guest, Info};

struct Provider;

impl Guest for Provider {
    async fn describe(n: u32) -> Info {
        Info { name: "photo".into(), size: n }
    }

    async fn take(data: Vec<u8>) -> u32 {
        data.len() as u32
    }
}

export!(Provider);
