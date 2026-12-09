//! Bridges record/variant/list future and stream payloads between two separate stores.
use std::{
    pin::Pin,
    task::{Context, Poll},
};
use wasmtime::{
    Config, Engine, Store,
    component::{
        Component, ComponentType, Destination, FutureConsumer, FutureReader, Lift, Linker, Lower,
        ResourceType, Source, StreamConsumer, StreamProducer, StreamReader, StreamResult, Val,
        types::Type,
    },
};
use wasmtime_wasi::{ResourceTable, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

#[derive(ComponentType, Lift, Lower, Debug, Clone, PartialEq)]
#[component(variant)]
enum Choice {
    #[component(name = "yes")]
    Yes(u32),
    #[component(name = "no")]
    No(String),
}
#[derive(ComponentType, Lift, Lower, Debug, Clone, PartialEq)]
#[component(record)]
struct Packet {
    id: u32,
    labels: Vec<String>,
    choice: Choice,
}

struct State {
    ctx: WasiCtx,
    table: ResourceTable,
}
impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.ctx,
            table: &mut self.table,
        }
    }
}
fn state() -> State {
    State {
        ctx: WasiCtxBuilder::new().build(),
        table: ResourceTable::new(),
    }
}

struct FutureSink(Option<tokio::sync::oneshot::Sender<Packet>>);
impl FutureConsumer<State> for FutureSink {
    type Item = Packet;
    fn poll_consume(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        mut store: wasmtime::StoreContextMut<'_, State>,
        mut source: Source<'_, Packet>,
        _: bool,
    ) -> Poll<wasmtime::Result<()>> {
        let mut slot = None;
        source.read(&mut store, &mut slot)?;
        if let Some(packet) = slot {
            // A future has exactly one item.
            if let Some(tx) = self.get_mut().0.take() {
                let _ = tx.send(packet);
            }
        }
        Poll::Ready(Ok(()))
    }
}
struct StreamSink {
    tx: Option<tokio::sync::mpsc::UnboundedSender<Packet>>,
    count: usize,
}
impl StreamConsumer<State> for StreamSink {
    type Item = Packet;
    fn poll_consume(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        mut store: wasmtime::StoreContextMut<'_, State>,
        mut source: Source<'_, Packet>,
        _: bool,
    ) -> Poll<wasmtime::Result<wasmtime::component::StreamResult>> {
        let mut buf = Vec::with_capacity(2);
        source.read(&mut store, &mut buf)?;
        let this = self.get_mut();
        for packet in buf {
            if let Some(tx) = &this.tx {
                let _ = tx.send(packet);
            }
            this.count += 1;
        }
        if this.count >= 2 {
            this.tx.take();
        }
        Poll::Ready(Ok(wasmtime::component::StreamResult::Completed))
    }
}
struct ChannelProducer(tokio::sync::mpsc::UnboundedReceiver<Packet>);
impl StreamProducer<State> for ChannelProducer {
    type Item = Packet;
    type Buffer = Option<Packet>;
    fn poll_produce(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        _: wasmtime::StoreContextMut<'_, State>,
        mut dst: Destination<'_, Packet, Option<Packet>>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        match self.get_mut().0.poll_recv(cx) {
            Poll::Ready(Some(packet)) => {
                dst.set_buffer(Some(packet));
                Poll::Ready(Ok(StreamResult::Completed))
            }
            Poll::Ready(None) => Poll::Ready(Ok(StreamResult::Dropped)),
            Poll::Pending if finish => Poll::Ready(Ok(StreamResult::Cancelled)),
            Poll::Pending => Poll::Pending,
        }
    }
}

async fn setup(
    engine: &Engine,
    component: &Component,
) -> wasmtime::Result<(Store<State>, wasmtime::component::Instance)> {
    let mut linker = Linker::<State>::new(engine);
    wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;
    wasmtime_wasi::p3::add_to_linker(&mut linker)?;
    let mut host = linker.instance("probe:s436/host")?;
    host.resource("token", ResourceType::host::<u32>(), |_, _| Ok(()))?;
    host.func_wrap("tag", |_, (_id,): (u32,)| Ok(()))?;
    host.func_wrap_concurrent("wait", |_, (id,): (u32,)| {
        Box::pin(async move { Ok((id,)) })
    })?;
    host.func_wrap_async("wait-sync", |_, (id,): (u32,)| {
        Box::new(async move { Ok((id,)) })
    })?;
    let mut store = Store::new(engine, state());
    let instance = linker.instantiate_async(&mut store, component).await?;
    Ok((store, instance))
}

async fn one_direction(engine: &Engine, component: &Component, id: u32) -> wasmtime::Result<()> {
    let (mut source_store, source_instance) = setup(engine, component).await?;
    let api = source_instance
        .get_export_index(&mut source_store, None, "probe:s436/api")
        .unwrap();
    let make_f = source_instance
        .get_export_index(&mut source_store, Some(&api), "make-future")
        .unwrap();
    let make_s = source_instance
        .get_export_index(&mut source_store, Some(&api), "make-stream")
        .unwrap();
    let make_f = source_instance
        .get_typed_func::<(u32,), (FutureReader<Packet>,)>(&mut source_store, &make_f)?;
    let make_s = source_instance
        .get_typed_func::<(u32,), (StreamReader<Packet>,)>(&mut source_store, &make_s)?;
    let packets = source_store
        .run_concurrent(async |accessor| -> wasmtime::Result<Vec<Packet>> {
            let (future,) = make_f.call_concurrent(accessor, (id,)).await?;
            let (tx, rx) = tokio::sync::oneshot::channel();
            accessor.with(|mut a| future.pipe(&mut a, FutureSink(Some(tx))))?;
            let first = rx.await?;
            let (stream,) = make_s.call_concurrent(accessor, (id + 1,)).await?;
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            accessor.with(|mut a| {
                stream.pipe(
                    &mut a,
                    StreamSink {
                        tx: Some(tx),
                        count: 0,
                    },
                )
            })?;
            let second = rx
                .recv()
                .await
                .ok_or_else(|| wasmtime::Error::msg("stream ended before first item"))?;
            let third = rx
                .recv()
                .await
                .ok_or_else(|| wasmtime::Error::msg("stream ended before second item"))?;
            Ok(vec![first, second, third])
        })
        .await??;
    assert_eq!(
        packets.iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![id, id + 1, id + 2]
    );
    println!("source store emitted: {:?}", packets);
    let (mut sink_store, sink_instance) = setup(engine, component).await?;
    let api = sink_instance
        .get_export_index(&mut sink_store, None, "probe:s436/api")
        .unwrap();
    let take_f = sink_instance
        .get_export_index(&mut sink_store, Some(&api), "take-future")
        .unwrap();
    let take_s = sink_instance
        .get_export_index(&mut sink_store, Some(&api), "take-stream")
        .unwrap();
    let take_f = sink_instance
        .get_typed_func::<(FutureReader<Packet>,), (Packet,)>(&mut sink_store, &take_f)?;
    let take_s = sink_instance
        .get_typed_func::<(StreamReader<Packet>,), (Vec<Packet>,)>(&mut sink_store, &take_s)?;
    sink_store
        .run_concurrent(async |accessor| -> wasmtime::Result<()> {
            let first = packets[0].clone();
            let future = accessor.with(|mut a| {
                FutureReader::new(&mut a, async move { Ok::<_, wasmtime::Error>(first) })
            })?;
            let (got,) = take_f.call_concurrent(accessor, (future,)).await?;
            assert_eq!(got, packets[0]);
            let stream = accessor.with(|mut a| StreamReader::new(&mut a, packets[1..].to_vec()))?;
            let (got,) = take_s.call_concurrent(accessor, (stream,)).await?;
            assert_eq!(got, packets[1..]);
            println!("sink store received: {:?}", got);
            Ok(())
        })
        .await??;
    Ok(())
}

async fn live_direction(engine: &Engine, component: &Component, id: u32) -> wasmtime::Result<()> {
    let (mut a_store, a_instance) = setup(engine, component).await?;
    let (mut b_store, b_instance) = setup(engine, component).await?;
    let a_api = a_instance
        .get_export_index(&mut a_store, None, "probe:s436/api")
        .unwrap();
    let b_api = b_instance
        .get_export_index(&mut b_store, None, "probe:s436/api")
        .unwrap();
    let make_f_idx = a_instance
        .get_export_index(&mut a_store, Some(&a_api), "make-future")
        .unwrap();
    let make_s_idx = a_instance
        .get_export_index(&mut a_store, Some(&a_api), "make-stream")
        .unwrap();
    let take_f_idx = b_instance
        .get_export_index(&mut b_store, Some(&b_api), "take-future")
        .unwrap();
    let take_s_idx = b_instance
        .get_export_index(&mut b_store, Some(&b_api), "take-stream")
        .unwrap();
    let make_f =
        a_instance.get_typed_func::<(u32,), (FutureReader<Packet>,)>(&mut a_store, &make_f_idx)?;
    let make_s =
        a_instance.get_typed_func::<(u32,), (StreamReader<Packet>,)>(&mut a_store, &make_s_idx)?;
    let take_f = b_instance
        .get_typed_func::<(FutureReader<Packet>,), (Packet,)>(&mut b_store, &take_f_idx)?;
    let take_s = b_instance
        .get_typed_func::<(StreamReader<Packet>,), (Vec<Packet>,)>(&mut b_store, &take_s_idx)?;
    let (future_tx, future_rx) = tokio::sync::oneshot::channel();
    let (stream_tx, stream_rx) = tokio::sync::mpsc::unbounded_channel();
    let (ack_tx, ack_rx) = tokio::sync::oneshot::channel::<()>();
    let a = a_store.run_concurrent(async |accessor| -> wasmtime::Result<()> {
        let (future,) = make_f.call_concurrent(accessor, (id,)).await?;
        accessor.with(|mut x| future.pipe(&mut x, FutureSink(Some(future_tx))))?;
        let (stream,) = make_s.call_concurrent(accessor, (id + 1,)).await?;
        accessor.with(|mut x| {
            stream.pipe(
                &mut x,
                StreamSink {
                    tx: Some(stream_tx),
                    count: 0,
                },
            )
        })?;
        ack_rx.await?;
        Ok(())
    });
    let b = b_store.run_concurrent(async |accessor| -> wasmtime::Result<()> {
        let future = accessor.with(|mut x| {
            FutureReader::new(
                &mut x,
                async move { Ok::<_, wasmtime::Error>(future_rx.await?) },
            )
        })?;
        let (packet,) = take_f.call_concurrent(accessor, (future,)).await?;
        assert_eq!(packet.id, id);
        let stream =
            accessor.with(|mut x| StreamReader::new(&mut x, ChannelProducer(stream_rx)))?;
        let (packets,) = take_s.call_concurrent(accessor, (stream,)).await?;
        assert_eq!(
            packets.iter().map(|p| p.id).collect::<Vec<_>>(),
            vec![id + 1, id + 2]
        );
        println!("live pipe {id}: future={packet:?}, stream={packets:?}");
        let _ = ack_tx.send(());
        Ok(())
    });
    let (ra, rb) = tokio::join!(a, b);
    ra??;
    rb??;
    Ok(())
}

async fn runtime_type_probe(engine: &Engine, component: &Component) -> wasmtime::Result<()> {
    let (mut store, instance) = setup(engine, component).await?;
    let api = instance
        .get_export_index(&mut store, None, "probe:s436/api")
        .unwrap();
    let index = instance
        .get_export_index(&mut store, Some(&api), "make-future")
        .unwrap();
    let make = instance.get_func(&mut store, &index).unwrap();
    let ty = make.ty(&store);
    let Type::Future(future_type) = ty.results().next().unwrap() else {
        panic!("expected a future result")
    };
    let Some(Type::Record(record)) = future_type.ty() else {
        panic!("future payload is not record")
    };
    let fields = record
        .fields()
        .map(|f| f.name.to_owned())
        .collect::<Vec<_>>();
    assert_eq!(fields, ["id", "labels", "choice"]);
    let labels = record.fields().nth(1).unwrap().ty;
    assert!(matches!(labels, Type::List(_)));
    let choice = record.fields().nth(2).unwrap().ty;
    assert!(matches!(choice, Type::Variant(_)));
    println!("runtime WIT type: future<record {{ id, labels: list, choice: variant }}>");
    store
        .run_concurrent(async |a| -> wasmtime::Result<()> {
            let mut results = [Val::Bool(false)];
            make.call_concurrent(a, &[Val::U32(50)], &mut results)
                .await?;
            let Val::Future(future) = results[0].clone() else {
                panic!("expected future handle")
            };
            let wrong = future.clone().try_into_future_reader::<u32>().unwrap_err();
            println!("wrong runtime payload conversion: {wrong:#}");
            let reader = future.try_into_future_reader::<Packet>()?;
            let (tx, rx) = tokio::sync::oneshot::channel();
            a.with(|mut x| reader.pipe(&mut x, FutureSink(Some(tx))))?;
            assert_eq!(rx.await?.id, 50);
            Ok(())
        })
        .await??;
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> wasmtime::Result<()> {
    let mut config = Config::new();
    config
        .wasm_component_model_async(true)
        .concurrency_support(true);
    let engine = Engine::new(&config)?;
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/wasm32-wasip3/release/s436_guest.wasm".into());
    let component = Component::from_file(&engine, path)?;
    one_direction(&engine, &component, 10).await?;
    one_direction(&engine, &component, 21).await?;
    live_direction(&engine, &component, 30).await?;
    live_direction(&engine, &component, 41).await?;
    runtime_type_probe(&engine, &component).await?;
    Ok(())
}
