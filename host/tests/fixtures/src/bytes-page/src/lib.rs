//! A linked async caller for the S443 r3 regressions (TECHNICAL 5.3, 6.2).
wit_bindgen::generate!({ path: "../../mods/bytes-page/wit", world: "bytes-page", generate_all });

struct Page;

impl exports::mods::bytes_page::api::Guest for Page {
    async fn upload(n: u32) -> u32 {
        mods::bytes_prov::api::take(vec![1; n as usize]).await
    }
    async fn timed_return(n: u32) -> u64 {
        let start = std::time::Instant::now();
        let bytes = mods::bytes_prov::api::return_bytes(n).await;
        assert_eq!(bytes.len(), n as usize);
        std::hint::black_box(bytes);
        start.elapsed().as_nanos() as u64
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
