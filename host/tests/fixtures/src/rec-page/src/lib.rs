//! A linked async caller for the S443 r3 regressions (TECHNICAL 5.3, 6.2).
wit_bindgen::generate!({ path: "../../mods/rec-page/wit", world: "rec-page", generate_all });

struct Page;

impl exports::mods::rec_page::api::Guest for Page {
    async fn describe(n: u32) -> u32 {
        mods::rec_prov::api::describe(n).await.size
    }

    async fn upload(n: u32) -> u32 {
        mods::rec_prov::api::take(vec![1; n as usize]).await
    }

    async fn wait() -> u32 {
        watane::host::caller::on_cancel().await;
        41
    }

    async fn quick() -> u32 {
        42
    }
}

export!(Page);
