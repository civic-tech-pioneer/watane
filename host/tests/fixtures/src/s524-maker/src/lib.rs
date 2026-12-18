wit_bindgen::generate!({ path: "../../mods/s524-maker/wit", world: "s524-maker", generate_all });
use exports::mods::s524_maker::api::{Bundle, Counter as CounterRes, Guest, GuestCounter};
use std::sync::atomic::{AtomicU32, Ordering};
static DROPPED: AtomicU32 = AtomicU32::new(0);
struct Counter(u32);
impl Drop for Counter {
    fn drop(&mut self) {
        DROPPED.fetch_add(1, Ordering::SeqCst);
    }
}
impl GuestCounter for Counter {
    async fn get(&self) -> u32 {
        self.0
    }
    async fn get_checked(&self) -> Result<u32, exports::mods::s524_maker::api::GoneError> {
        mods::s524_observer::api::entered().await;
        Ok(self.0)
    }
    async fn get_slow(&self) -> u32 {
        mods::s524_observer::api::entered().await;
        // The test releases this method with a second observer entry. Sleeping
        // here let a loaded runner observe the first entry after we returned.
        let started = std::time::Instant::now();
        while mods::s524_observer::api::count().await < 2 {
            if started.elapsed() >= std::time::Duration::from_secs(10) {
                return 0;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        self.0
    }
}
struct Maker;
impl Guest for Maker {
    type Counter = Counter;
    async fn dropped() -> u32 {
        DROPPED.load(Ordering::SeqCst)
    }
    async fn make(start: u32) -> CounterRes {
        CounterRes::new(Counter(start))
    }
    async fn make_nested(start: u32) -> Vec<Bundle> {
        vec![Bundle {
            item: CounterRes::new(Counter(start)),
        }]
    }
}
export!(Maker);
