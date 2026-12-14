wit_bindgen::generate!({ path: "../../mods/s524-holder/wit", world: "s524-holder", generate_all });
use std::cell::RefCell;
thread_local! { static HELD: RefCell<Option<mods::s524_maker::api::Counter>> = const { RefCell::new(None) }; }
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
        HELD.with(|held| *held.borrow_mut() = Some(counter));
    }
    async fn read() -> u32 {
        let counter = HELD.with(|held| held.borrow_mut().take()).expect("counter missing");
        let value = counter.get().await;
        HELD.with(|held| *held.borrow_mut() = Some(counter));
        value
    }
    async fn empty() -> bool { HELD.with(|held| held.borrow().is_none()) }
    async fn pass() -> u32 {
        let counter = mods::s524_maker::api::make(11).await;
        HELD.with(|held| *held.borrow_mut() = Some(counter));
        let counter = HELD.with(|held| held.borrow_mut().take()).expect("counter missing");
        let value = mods::s524_sink::api::take(counter).await;
        assert!(HELD.with(|held| held.borrow().is_none()));
        value
    }
}
export!(Holder);
