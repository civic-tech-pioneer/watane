wit_bindgen::generate!({ path: "../../mods/s524-maker/wit", world: "s524-maker", generate_all });
use exports::mods::s524_maker::api::{Counter as CounterRes, Guest, GuestCounter};
struct Counter(u32);
impl GuestCounter for Counter {
    async fn get(&self) -> u32 {
        self.0
    }
    async fn get_checked(&self) -> Result<u32, exports::mods::s524_maker::api::GoneError> {
        Ok(self.0)
    }
}
struct Maker;
impl Guest for Maker {
    type Counter = Counter;
    async fn make(start: u32) -> CounterRes {
        CounterRes::new(Counter(start))
    }
}
export!(Maker);
