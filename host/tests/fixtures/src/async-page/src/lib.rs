//! A page mod that relays a linked provider's async byte stream (TECHNICAL 6.6).
wit_bindgen::generate!({ path: "../../mods/async-page/wit", world: "async-page", generate_all });

use wit_bindgen::rt::async_support::StreamReader;

struct Page;

impl exports::mods::async_page::api::Guest for Page {
    async fn read() -> StreamReader<Vec<u8>> {
        mods::async_provider::api::bytes_two().await
    }

    async fn hold() -> StreamReader<Vec<u8>> {
        mods::async_provider::api::bytes_hold().await
    }

    async fn wait() -> u32 {
        41
    }

    fn quick() -> u32 {
        42
    }
}

export!(Page);
