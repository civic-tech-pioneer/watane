wit_bindgen::generate!({ path: "../../mods/item-bad/wit", world: "item-bad", generate_all });
struct Guest;
impl exports::mods::menu::menu::Guest for Guest {
    async fn ask() -> Result<Vec<String>, watane::host::refusal::Code> {
        watane::host::state::put("key", b"1").expect("state put");
        let mut n = 0u64;
        for i in 0..2_000_000u64 {
            n = std::hint::black_box(n.wrapping_add(i));
        }
        std::hint::black_box(n);
        panic!("bad answer");
    }
    async fn clicked(_id: String) -> Result<(), watane::host::refusal::Code> { Ok(()) }
}
export!(Guest);
