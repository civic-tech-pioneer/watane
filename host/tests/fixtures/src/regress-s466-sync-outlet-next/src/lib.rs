//! Outlet source for S466 compatible update tests.
wit_bindgen::generate!({ path: "../../mods/regress-s466-sync-outlet-next/wit", world: "ssrc", generate_all });
struct Guest;
impl exports::mods::ssrc::api::Guest for Guest {
    fn add() -> u32 {
        let n = watane::host::state::get("n").expect("state get")
            .map(|v| u32::from_le_bytes(v.try_into().expect("count bytes")))
            .unwrap_or(0) + 1;
        watane::host::state::put("n", &n.to_le_bytes()).expect("state put");
        mods::ssrc::changes::counted(n).expect("event delivery");
        n
    }
}
export!(Guest);
