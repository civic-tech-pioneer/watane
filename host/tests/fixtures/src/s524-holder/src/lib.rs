wit_bindgen::generate!({ path: "../../mods/s524-holder/wit", world: "s524-holder", generate_all });
use std::sync::Mutex;
static HELD: Mutex<Option<mods::s524_maker::api::Counter>> = Mutex::new(None);
struct Holder;
impl exports::mods::s524_holder::api::Guest for Holder {
    async fn receive() -> u32 {
        let counter = mods::s524_maker::api::make(7).await;
        let value = counter.get().await;
        drop(counter);
        value
    }
    async fn hold() {
        let counter = mods::s524_maker::api::make(11).await;
        *HELD.lock().unwrap() = Some(counter);
    }
    async fn read() -> u32 {
        let counter = HELD.lock().unwrap().take().expect("counter missing");
        let value = counter.get().await;
        *HELD.lock().unwrap() = Some(counter);
        value
    }
    async fn read_slow() -> u32 {
        let counter = HELD.lock().unwrap().take().expect("counter missing");
        let value = counter.get_slow().await;
        *HELD.lock().unwrap() = Some(counter);
        value
    }
    async fn read_checked() -> bool {
        let counter = HELD.lock().unwrap().take().expect("counter missing");
        let gone = matches!(
            counter.get_checked().await,
            Err(mods::s524_maker::api::GoneError::Gone)
        );
        *HELD.lock().unwrap() = Some(counter);
        gone
    }
    async fn empty() -> bool {
        HELD.lock().unwrap().is_none()
    }
    async fn release() {
        let counter = HELD.lock().unwrap().take();
        drop(counter);
    }
    async fn pass() -> u32 {
        let counter = mods::s524_maker::api::make(11).await;
        *HELD.lock().unwrap() = Some(counter);
        let counter = HELD.lock().unwrap().take().expect("counter missing");
        let value = mods::s524_sink::api::take(counter).await;
        assert!(HELD.lock().unwrap().is_none());
        value
    }
}
export!(Holder);
