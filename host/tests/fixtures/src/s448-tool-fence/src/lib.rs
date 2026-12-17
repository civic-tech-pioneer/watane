wit_bindgen::generate!({ path: "../../mods/s448-tool-fence/wit", world: "s448-tool-fence", generate_all });
struct Guest;
impl exports::mods::s448_tool_fence::api::Guest for Guest {
    fn mark() -> u32 {
        let next = Self::count() + 1;
        watane::host::state::put("calls", &next.to_le_bytes()).expect("state put");
        next
    }
    fn count() -> u32 {
        watane::host::state::get("calls").expect("state get")
            .and_then(|bytes| bytes.try_into().ok())
            .map(u32::from_le_bytes)
            .unwrap_or(0)
    }
}
export!(Guest);
