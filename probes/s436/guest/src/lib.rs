//! Async WIT guest for the S436 store and task probes.
wit_bindgen::generate!({ path: "wit", world: "probe", generate_all });

use exports::probe::s436::api::Guest;
use exports::probe::s436::api::{Choice, Packet};
use probe::s436::host;
use wit_bindgen::rt::async_support::spawn_local;

struct Probe;

impl Guest for Probe {
    fn forward_resource(value: host::Token) -> host::Token {
        value
    }
    async fn make_future(id: u32) -> wit_bindgen::rt::async_support::FutureReader<Packet> {
        let (writer, reader) = wit_future::new(|| packet(0));
        drop(spawn_local(async move {
            let _ = host::wait(id).await;
            if writer.write(packet(id)).await.is_err() {
                host::tag(2000 + id);
            }
        }));
        reader
    }

    async fn take_future(value: wit_bindgen::rt::async_support::FutureReader<Packet>) -> Packet {
        value.await
    }

    async fn make_stream(id: u32) -> wit_bindgen::rt::async_support::StreamReader<Packet> {
        let (mut writer, reader) = wit_stream::new();
        drop(spawn_local(async move {
            let _ = host::wait(id).await;
            if writer.write_one(packet(id)).await.is_some() {
                host::tag(3000 + id);
                return;
            }
            if writer.write_one(packet(id + 1)).await.is_some() {
                host::tag(3000 + id);
            }
        }));
        reader
    }

    async fn take_stream(
        value: wit_bindgen::rt::async_support::StreamReader<Packet>,
    ) -> Vec<Packet> {
        value.collect().await
    }
    async fn wait_and_return(id: u32) -> u32 {
        host::tag(id);
        let value = host::wait(id).await;
        host::tag(id + 1000);
        value
    }

    async fn start_background(id: u32) -> u32 {
        host::tag(id);
        drop(spawn_local(async move {
            let _ = host::wait(id).await;
            host::tag(id + 1000);
        }));
        id + 1
    }

    fn sync_wait(id: u32) -> u32 {
        host::tag(id);
        host::wait_sync(id)
    }

    fn quick(id: u32) -> u32 {
        host::tag(id);
        id + 1
    }

    fn busy(steps: u64) -> u64 {
        host::tag(900);
        let mut sum = 0u64;
        for i in 0..steps {
            sum = sum.wrapping_add(std::hint::black_box(i));
        }
        sum
    }

    fn trap() {
        panic!("S436 intentional trap")
    }
}

impl exports::probe::s436::timer_sink::Guest for Probe {
    async fn fired(id: u32) {
        host::tag(id);
        drop(spawn_local(async move {
            let _ = host::wait(id).await;
            host::tag(id + 1000);
        }));
    }
}

export!(Probe);

fn packet(id: u32) -> Packet {
    Packet {
        id,
        labels: vec![format!("item-{id}"), "end".into()],
        choice: if id % 2 == 0 {
            Choice::Yes(id * 2)
        } else {
            Choice::No(format!("odd-{id}"))
        },
    }
}
