wit_bindgen::generate!({ path: "../../mods/s524-sink/wit", world: "s524-sink", generate_all });
struct Sink;
impl exports::mods::s524_sink::api::Guest for Sink {
    async fn take(counter: mods::s524_maker::api::Counter) -> u32 {
        counter.get().await
    }
}
export!(Sink);
