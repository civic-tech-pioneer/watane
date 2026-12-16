//! Subscriber for S466 compatible update tests.
wit_bindgen::generate!({ path: "../../mods/regress-s466-bad-sync-sub/wit", world: "rsub2", generate_all });
struct Guest;
impl exports::mods::ssrc::changes::Guest for Guest {
    fn counted(n: u64) -> Result<(), watane::host::refusal::Code> {
        let mut heard = watane::host::state::get("heard").expect("state get").unwrap_or_default();
        heard.extend((n as u32).to_le_bytes());
        watane::host::state::put("heard", &heard).expect("state put");
        Ok(())
    }
}
impl exports::mods::rsub2::api::Guest for Guest {
    fn heard() -> Vec<u32> {
        watane::host::state::get("heard").expect("state get").unwrap_or_default()
            .chunks_exact(4)
            .map(|chunk| u32::from_le_bytes(chunk.try_into().expect("count bytes")))
            .collect()
    }
}
export!(Guest);
