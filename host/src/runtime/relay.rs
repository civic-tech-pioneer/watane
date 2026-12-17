//! Store-local object handles and recursive wire values for mod links (TECHNICAL 6.6).
//!
//! The actor owns its store. Routing and withdrawal admission are added at the
//! actor boundary; this module only converts values while that store is entered.

use super::Ctx;
use http_body::Body;
use http_body_util::BodyExt;
use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::task::{Context, Poll};
use wasmtime::AsContextMut;
use wasmtime::component::{ResourceAny, ResourceDynamic, ResourceType, Val};
use wasmtime_wasi_http::{Error as HttpError, WasiBody, p3};

type HttpCompletion = Box<dyn std::future::Future<Output = Result<(), HttpError>> + Send>;

async fn completed(rx: tokio::sync::oneshot::Receiver<HttpCompletion>) -> Result<(), HttpError> {
    match rx.await {
        Ok(done) => Box::into_pin(done).await,
        Err(_) => Err(HttpError::HttpProtocolError),
    }
}

/// A guest stream may close cleanly when its store is torn down. Keep the
/// source lifetime attached to the HTTP body even if trailers resolved first.
struct SourceBody {
    inner: Pin<Box<WasiBody>>,
    stop: Pin<Box<dyn std::future::Future<Output = ()> + Send>>,
    ended: bool,
}

async fn wait_for_stop(mut signal: tokio::sync::watch::Receiver<bool>) {
    if signal.wait_for(|stopped| *stopped).await.is_err() {
        // A dropped sender without a stop notification is not a stop.
        std::future::pending::<()>().await;
    }
}

impl Body for SourceBody {
    type Data = bytes::Bytes;
    type Error = HttpError;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        if self.ended {
            return Poll::Ready(None);
        }
        // This future remains registered while the inner body is pending.
        if self.stop.as_mut().poll(cx).is_ready() {
            self.ended = true;
            return Poll::Ready(Some(Err(HttpError::ConnectionTerminated)));
        }
        let frame = self.inner.as_mut().poll_frame(cx);
        if matches!(frame, Poll::Ready(None)) {
            // Narrow the teardown race when an apparent EOF arrives just as
            // the source store stops.
            if self.stop.as_mut().poll(cx).is_ready() {
                self.ended = true;
                return Poll::Ready(Some(Err(HttpError::ConnectionTerminated)));
            }
            self.ended = true;
        }
        frame
    }

    fn is_end_stream(&self) -> bool {
        self.ended
    }
    fn size_hint(&self) -> http_body::SizeHint {
        self.inner.size_hint()
    }
}

fn source_body(body: WasiBody, store: &Ctx) -> WasiBody {
    let interrupt = store.interrupt.signal.subscribe();
    let store_stop = store.body_stop.subscribe();
    SourceBody {
        inner: Box::pin(body),
        stop: Box::pin(async move {
            tokio::select! {
                _ = wait_for_stop(interrupt) => {},
                _ = wait_for_stop(store_stop) => {},
            }
        }),
        ended: false,
    }
    .boxed_unsync()
}

/// A value that can cross stores. ResourceAny itself is never sent as a value.
pub(crate) enum Wire {
    Plain(Val),
    HttpRequest(
        http::Request<WasiBody>,
        tokio::sync::oneshot::Sender<HttpCompletion>,
    ),
    HttpResponse(
        http::Response<WasiBody>,
        tokio::sync::oneshot::Sender<HttpCompletion>,
    ),
    Object {
        entry: u64,
        generation: u64,
        own: bool,
        borrowed_hand: Option<u32>,
    },
    List(Vec<Self>),
    Tuple(Vec<Self>),
    Record(Vec<(String, Self)>),
    Variant(String, Option<Box<Self>>),
    Option(Option<Box<Self>>),
    Result(Result<Option<Box<Self>>, Option<Box<Self>>>),
}

#[derive(Debug)]
struct Entry {
    maker: String,
    origin: Option<ObjectOrigin>,
    handle: ResourceAny,
    payload: u32,
    generation: u64,
    store_epoch: u64,
    flights: Arc<Flights>,
}

#[derive(Debug, Default)]
struct Flights {
    count: Mutex<usize>,
    drained: Condvar,
}

/// Held from admission until the maker result has been lowered in the holder.
pub(crate) struct MethodFlight(Arc<Flights>);

impl Drop for MethodFlight {
    fn drop(&mut self) {
        let mut count = self.0.count.lock().expect("relay flight lock poisoned");
        *count -= 1;
        if *count == 0 {
            self.0.drained.notify_all();
        }
    }
}

pub(crate) struct Drain(Vec<Arc<Flights>>);

impl Drain {
    pub(crate) fn wait(self) {
        for flights in self.0 {
            let mut count = flights.count.lock().expect("relay flight lock poisoned");
            while *count != 0 {
                count = flights
                    .drained
                    .wait(count)
                    .expect("relay flight lock poisoned");
            }
        }
    }
}

type ObjectOrigin = (String, watane_pkg::InterfaceName);
type MethodMaker = (String, u64, Option<ObjectOrigin>);

#[derive(Clone, Debug)]
struct Hand {
    entry: u64,
    generation: u64,
    holder: String,
    holder_epoch: u64,
}

/// The caller must fence and drain calls before changing an entry's generation.
#[derive(Debug, Default)]
pub(crate) struct Relay {
    entries: HashMap<u64, Entry>,
    call_flights: HashMap<(ObjectOrigin, String), Arc<Flights>>,
    hands: HashMap<u32, Hand>,
    next_entry: u64,
    next_hand: u32,
    maker_epochs: HashMap<String, u64>,
}

impl Relay {
    /// Admission is serialized with grant changes by the caller's catalog lock.
    pub(crate) fn admit_call(&mut self, origin: ObjectOrigin, maker: String) -> MethodFlight {
        let flights = self.call_flights.entry((origin, maker)).or_default();
        *flights.count.lock().expect("relay flight lock poisoned") += 1;
        MethodFlight(Arc::clone(flights))
    }
    pub(crate) fn maker_epoch(&self, maker: &str) -> u64 {
        *self.maker_epochs.get(maker).unwrap_or(&0)
    }
    /// Resolve a method receiver from the host's hand table, never from a guest field.
    pub(crate) fn method_maker(&self, receiver: &Wire) -> wasmtime::Result<MethodMaker> {
        let Wire::Object {
            entry, generation, ..
        } = receiver
        else {
            wasmtime::bail!("method has no relay receiver");
        };
        let entry = self
            .entries
            .get(entry)
            .ok_or_else(|| wasmtime::Error::msg("relay method receiver is gone"))?;
        if entry.generation != *generation {
            wasmtime::bail!("relay method receiver was withdrawn");
        }
        Ok((entry.maker.clone(), entry.store_epoch, entry.origin.clone()))
    }
    pub(crate) fn admit_method(&mut self, receiver: &Wire) -> wasmtime::Result<MethodFlight> {
        let Wire::Object {
            entry, generation, ..
        } = receiver
        else {
            wasmtime::bail!("method has no relay receiver");
        };
        let saved = self
            .entries
            .get(entry)
            .ok_or_else(|| wasmtime::Error::msg("relay method receiver is gone"))?;
        if saved.generation != *generation {
            wasmtime::bail!("relay method receiver was withdrawn");
        }
        *saved
            .flights
            .count
            .lock()
            .expect("relay flight lock poisoned") += 1;
        Ok(MethodFlight(Arc::clone(&saved.flights)))
    }
    /// Called after the catalog withdrawal is published. Admission holds the
    /// catalog lock, so no new flight can enter while these generations change.
    pub(crate) fn withdraw_origin(
        &mut self,
        identity: &str,
        interface: &watane_pkg::InterfaceName,
    ) -> Drain {
        let mut flights = Vec::new();
        for entry in self.entries.values_mut() {
            if entry
                .origin
                .as_ref()
                .is_some_and(|origin| origin.0 == identity && &origin.1 == interface)
            {
                entry.generation = entry
                    .generation
                    .checked_add(1)
                    .expect("relay generation overflow");
                flights.push(Arc::clone(&entry.flights));
            }
        }
        self.call_flights.retain(|(origin, _), in_flight| {
            if origin.0 == identity && &origin.1 == interface {
                flights.push(Arc::clone(in_flight));
                false
            } else {
                true
            }
        });
        Drain(flights)
    }
    /// Fence every object made by this identity while admission is excluded by
    /// the catalog lock. The caller waits on the returned drain after unlocking.
    pub(crate) fn withdraw_maker(&mut self, maker: &str) -> Drain {
        let mut flights = Vec::new();
        self.call_flights.retain(|(_, target), in_flight| {
            if target == maker {
                flights.push(Arc::clone(in_flight));
                false
            } else {
                true
            }
        });
        for entry in self
            .entries
            .values_mut()
            .filter(|entry| entry.maker == maker)
        {
            entry.generation = entry
                .generation
                .checked_add(1)
                .expect("relay generation overflow");
            flights.push(Arc::clone(&entry.flights));
        }
        Drain(flights)
    }
    pub(crate) fn record_origin(
        &mut self,
        value: &Wire,
        origin: &(String, watane_pkg::InterfaceName),
    ) {
        match value {
            Wire::Object { entry, .. } => {
                if let Some(saved) = self.entries.get_mut(entry)
                    && saved.origin.is_none()
                {
                    saved.origin = Some(origin.clone());
                }
            }
            Wire::List(values) | Wire::Tuple(values) => {
                for value in values {
                    self.record_origin(value, origin);
                }
            }
            Wire::Record(fields) => {
                for (_, value) in fields {
                    self.record_origin(value, origin);
                }
            }
            Wire::Variant(_, Some(value)) | Wire::Option(Some(value)) => {
                self.record_origin(value, origin)
            }
            Wire::Result(Ok(Some(value)) | Err(Some(value))) => self.record_origin(value, origin),
            _ => {}
        }
    }
    pub(crate) fn advance_maker_epoch(&mut self, maker: &str) -> u64 {
        let epoch = self.maker_epochs.entry(maker.to_owned()).or_default();
        *epoch = epoch.checked_add(1).expect("maker epoch overflow");
        let epoch = *epoch;
        self.entries.retain(|_, entry| entry.maker != maker);
        epoch
    }
    /// One dynamic type per defining interface and resource name. The maker
    /// cannot be known when the holder's linker is constructed.
    pub(crate) fn payload(&mut self, resource: &str) -> u32 {
        static PAYLOADS: LazyLock<Mutex<HashMap<String, u32>>> = LazyLock::new(Default::default);
        let mut payloads = PAYLOADS.lock().expect("relay payload lock poisoned");
        let next = u32::try_from(payloads.len() + 1).expect("relay payload overflow");
        *payloads.entry(resource.to_owned()).or_insert(next)
    }

    pub(crate) fn dynamic_type(&mut self, resource: &str) -> ResourceType {
        ResourceType::host_dynamic(self.payload(resource))
    }

    /// Remove one stand-in. The returned owned handle must be dropped in its
    /// maker's actor; dropping it in the holder's store would be invalid.
    pub(crate) fn standin_dropped(&mut self, rep: u32) -> Option<(String, u64, ResourceAny)> {
        let hand = self.hands.remove(&rep)?;
        if self.hands.values().any(|other| other.entry == hand.entry) {
            return None;
        }
        let entry = self.entries.remove(&hand.entry)?;
        Some((entry.maker, entry.store_epoch, entry.handle))
    }

    /// Store teardown does not invoke host-resource destructors. Release its
    /// hands explicitly before the next instance of this holder starts.
    pub(crate) fn release_holder(
        &mut self,
        holder: &str,
        epoch: u64,
    ) -> Vec<(String, u64, ResourceAny)> {
        let reps: Vec<_> = self
            .hands
            .iter()
            .filter_map(|(rep, hand)| {
                (hand.holder == holder && hand.holder_epoch == epoch).then_some(*rep)
            })
            .collect();
        reps.into_iter()
            .filter_map(|rep| self.standin_dropped(rep))
            .collect()
    }

    /// A failed send never gives the destination actor a chance to lower
    /// moved owns. Reclaim entries whose source hands were already lifted.
    pub(crate) fn discard_wire(&mut self, values: Vec<Wire>) -> Vec<(String, u64, ResourceAny)> {
        let mut drops = Vec::new();
        for value in values {
            match value {
                Wire::Object {
                    entry, own: true, ..
                } => {
                    if !self.hands.values().any(|hand| hand.entry == entry)
                        && let Some(saved) = self.entries.remove(&entry)
                    {
                        drops.push((saved.maker, saved.store_epoch, saved.handle));
                    }
                }
                Wire::HttpRequest(..) | Wire::HttpResponse(..) => {}
                Wire::List(values) | Wire::Tuple(values) => drops.extend(self.discard_wire(values)),
                Wire::Record(fields) => {
                    drops.extend(self.discard_wire(fields.into_iter().map(|(_, v)| v).collect()))
                }
                Wire::Variant(_, Some(value)) | Wire::Option(Some(value)) => {
                    drops.extend(self.discard_wire(vec![*value]))
                }
                Wire::Result(Ok(Some(value)) | Err(Some(value))) => {
                    drops.extend(self.discard_wire(vec![*value]))
                }
                _ => {}
            }
        }
        drops
    }

    fn lift_resource(
        &mut self,
        mut store: impl AsContextMut<Data = Ctx>,
        holder: &str,
        resource: ResourceAny,
        exports: &[(ResourceType, u32)],
    ) -> wasmtime::Result<Wire> {
        if resource.ty() == ResourceType::host::<p3::Request>() {
            let request = resource.try_into_resource::<p3::Request>(&mut store)?;
            let request = store.as_context_mut().data_mut().table.delete(request)?;
            let (done, receiver) = tokio::sync::oneshot::channel();
            let (request, _) = request.into_http(&mut store, completed(receiver))?;
            let request = request.map(|body| source_body(body, store.as_context_mut().data()));
            return Ok(Wire::HttpRequest(request, done));
        }
        if resource.ty() == ResourceType::host::<p3::Response>() {
            let response = resource.try_into_resource::<p3::Response>(&mut store)?;
            let response = store.as_context_mut().data_mut().table.delete(response)?;
            let (done, receiver) = tokio::sync::oneshot::channel();
            let response = response.into_http(&mut store, completed(receiver))?;
            let response = response.map(|body| source_body(body, store.as_context_mut().data()));
            return Ok(Wire::HttpResponse(response, done));
        }
        if let Some((_, payload)) = exports.iter().find(|(ty, _)| *ty == resource.ty()) {
            if !resource.owned() {
                wasmtime::bail!("cannot move a borrowed maker resource");
            }
            self.next_entry = self
                .next_entry
                .checked_add(1)
                .expect("relay entry overflow");
            let entry = self.next_entry;
            self.entries.insert(
                entry,
                Entry {
                    maker: holder.to_owned(),
                    origin: None,
                    handle: resource,
                    payload: *payload,
                    generation: 0,
                    store_epoch: *self.maker_epochs.get(holder).unwrap_or(&0),
                    flights: Arc::default(),
                },
            );
            return Ok(Wire::Object {
                entry,
                generation: 0,
                own: true,
                borrowed_hand: None,
            });
        }
        let dynamic =
            ResourceDynamic::try_from_resource_any(resource, &mut store).map_err(|error| {
                wasmtime::Error::msg(format!(
                    "relay source resource {:?} differs from maker exports {:?}: {error}",
                    resource.ty(),
                    exports
                ))
            })?;
        let rep = dynamic.rep();
        let hand = if dynamic.owned() {
            self.hands.remove(&rep)
        } else {
            self.hands.get(&rep).cloned()
        }
        .ok_or_else(|| wasmtime::Error::msg("unknown relay stand-in"))?;
        Ok(Wire::Object {
            entry: hand.entry,
            generation: hand.generation,
            own: dynamic.owned(),
            borrowed_hand: (!dynamic.owned()).then_some(rep),
        })
    }

    /// Lift each nested object before leaving the source actor's store.
    pub(crate) fn lift_value(
        &mut self,
        mut store: impl AsContextMut<Data = Ctx>,
        holder: &str,
        value: Val,
        exports: &[(ResourceType, u32)],
    ) -> wasmtime::Result<Wire> {
        let mut store = store.as_context_mut();
        Ok(match value {
            Val::Resource(resource) => self.lift_resource(&mut store, holder, resource, exports)?,
            Val::List(values) => Wire::List(
                values
                    .into_iter()
                    .map(|v| self.lift_value(&mut store, holder, v, exports))
                    .collect::<wasmtime::Result<_>>()?,
            ),
            Val::Tuple(values) => Wire::Tuple(
                values
                    .into_iter()
                    .map(|v| self.lift_value(&mut store, holder, v, exports))
                    .collect::<wasmtime::Result<_>>()?,
            ),
            Val::Record(fields) => Wire::Record(
                fields
                    .into_iter()
                    .map(|(name, v)| Ok((name, self.lift_value(&mut store, holder, v, exports)?)))
                    .collect::<wasmtime::Result<_>>()?,
            ),
            Val::Variant(name, value) => Wire::Variant(
                name,
                value
                    .map(|v| {
                        self.lift_value(&mut store, holder, *v, exports)
                            .map(Box::new)
                    })
                    .transpose()?,
            ),
            Val::Option(value) => Wire::Option(
                value
                    .map(|v| {
                        self.lift_value(&mut store, holder, *v, exports)
                            .map(Box::new)
                    })
                    .transpose()?,
            ),
            Val::Result(value) => Wire::Result(match value {
                Ok(v) => Ok(v
                    .map(|v| {
                        self.lift_value(&mut store, holder, *v, exports)
                            .map(Box::new)
                    })
                    .transpose()?),
                Err(v) => Err(v
                    .map(|v| {
                        self.lift_value(&mut store, holder, *v, exports)
                            .map(Box::new)
                    })
                    .transpose()?),
            }),
            plain => Wire::Plain(plain),
        })
    }

    /// Lower into the destination actor. Returning home reuses the real handle.
    pub(crate) fn lower_value(
        &mut self,
        mut store: impl AsContextMut<Data = Ctx>,
        holder: &str,
        value: Wire,
    ) -> wasmtime::Result<Val> {
        let mut store = store.as_context_mut();
        Ok(match value {
            Wire::HttpRequest(request, done) => {
                let (request, completion) = p3::Request::from_http(
                    &mut store.as_context_mut().data_mut().http_hooks,
                    crate::agent::http::bound_moved_request(request),
                );
                let _ = done.send(Box::new(completion));
                let resource = store.as_context_mut().data_mut().table.push(request)?;
                Val::Resource(ResourceAny::try_from_resource(resource, &mut store)?)
            }
            Wire::HttpResponse(response, done) => {
                let (response, completion) = p3::Response::from_http(
                    &mut store.as_context_mut().data_mut().http_hooks,
                    crate::agent::http::bound_moved_response(response),
                );
                let _ = done.send(Box::new(completion));
                let resource = store.as_context_mut().data_mut().table.push(response)?;
                Val::Resource(ResourceAny::try_from_resource(resource, &mut store)?)
            }
            Wire::Object {
                entry,
                generation,
                own,
                borrowed_hand,
            } => {
                let saved = self
                    .entries
                    .get(&entry)
                    .ok_or_else(|| wasmtime::Error::msg("relay object is gone"))?;
                if saved.generation != generation {
                    wasmtime::bail!("relay object was withdrawn");
                }
                if saved.maker == holder {
                    let handle = saved.handle;
                    if own {
                        self.entries.remove(&entry);
                    }
                    Val::Resource(handle)
                } else {
                    let payload = saved.payload;
                    let dynamic = if own {
                        self.next_hand =
                            self.next_hand.checked_add(1).expect("relay hand overflow");
                        let rep = self.next_hand;
                        self.hands.insert(
                            rep,
                            Hand {
                                entry,
                                generation,
                                holder: holder.to_owned(),
                                holder_epoch: self.maker_epoch(holder),
                            },
                        );
                        ResourceDynamic::new_own(rep, payload)
                    } else {
                        let rep = borrowed_hand.ok_or_else(|| {
                            wasmtime::Error::msg("borrowed relay object lacks a source hand")
                        })?;
                        ResourceDynamic::new_borrow(rep, payload)
                    };
                    Val::Resource(dynamic.try_into_resource_any(&mut store)?)
                }
            }
            Wire::List(values) => Val::List(
                values
                    .into_iter()
                    .map(|v| self.lower_value(&mut store, holder, v))
                    .collect::<wasmtime::Result<_>>()?,
            ),
            Wire::Tuple(values) => Val::Tuple(
                values
                    .into_iter()
                    .map(|v| self.lower_value(&mut store, holder, v))
                    .collect::<wasmtime::Result<_>>()?,
            ),
            Wire::Record(fields) => Val::Record(
                fields
                    .into_iter()
                    .map(|(name, v)| Ok((name, self.lower_value(&mut store, holder, v)?)))
                    .collect::<wasmtime::Result<_>>()?,
            ),
            Wire::Variant(name, value) => Val::Variant(
                name,
                value
                    .map(|v| self.lower_value(&mut store, holder, *v).map(Box::new))
                    .transpose()?,
            ),
            Wire::Option(value) => Val::Option(
                value
                    .map(|v| self.lower_value(&mut store, holder, *v).map(Box::new))
                    .transpose()?,
            ),
            Wire::Result(value) => Val::Result(match value {
                Ok(v) => Ok(v
                    .map(|v| self.lower_value(&mut store, holder, *v).map(Box::new))
                    .transpose()?),
                Err(v) => Err(v
                    .map(|v| self.lower_value(&mut store, holder, *v).map(Box::new))
                    .transpose()?),
            }),
            Wire::Plain(plain) => plain,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use bytes::Bytes;
    use futures_util::stream;
    use http_body::Frame;
    use http_body_util::StreamBody;

    fn store() -> wasmtime::Store<Ctx> {
        super::super::linker::async_store(
            &super::super::engine().unwrap(),
            &super::super::limits::Limits::default(),
            std::sync::Arc::new(crate::CallInterrupt::new()),
        )
    }

    #[tokio::test]
    async fn s525_http_request_and_response_move_with_two_mib_in_order() {
        let mut relay = Relay::default();
        let mut a = store();
        let mut b = store();
        let body = || {
            StreamBody::new(stream::iter((0usize..256).map(|i| {
                Ok::<_, HttpError>(Frame::data(Bytes::from(vec![i as u8; 8192])))
            })))
            .boxed_unsync()
        };
        let request = http::Request::builder()
            .uri("https://upstream.test/echo")
            .header("x-from", "a")
            .body(body())
            .unwrap();
        let (request, _done) = p3::Request::from_http(&mut a.data_mut().http_hooks, request);
        let resource = a.data_mut().table.push(request).unwrap();
        let old_rep = resource.rep();
        let resource = ResourceAny::try_from_resource(resource, &mut a).unwrap();
        let wire = relay
            .lift_value(&mut a, "a", Val::Resource(resource), &[])
            .unwrap();
        assert!(
            a.data()
                .table
                .get(&wasmtime::component::Resource::<p3::Request>::new_borrow(
                    old_rep
                ))
                .is_err()
        );
        let Val::Resource(resource) = relay.lower_value(&mut b, "b", wire).unwrap() else {
            panic!("moved request is a resource")
        };
        let resource = resource.try_into_resource::<p3::Request>(&mut b).unwrap();
        let request = b.data_mut().table.delete(resource).unwrap();
        let (request, _) = request.into_http(&mut b, async { Ok(()) }).unwrap();
        assert_eq!(request.headers()["x-from"], "a");
        assert_eq!(request.uri().host(), Some("upstream.test"));
        let bytes = request.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(bytes.len(), 2 << 20);
        for (i, chunk) in bytes.chunks(8192).enumerate() {
            assert!(chunk.iter().all(|byte| *byte == i as u8));
        }

        let response = http::Response::builder().status(200).body(body()).unwrap();
        let (response, _done) = p3::Response::from_http(&mut b.data_mut().http_hooks, response);
        let resource = b.data_mut().table.push(response).unwrap();
        let resource = ResourceAny::try_from_resource(resource, &mut b).unwrap();
        let wire = relay
            .lift_value(&mut b, "b", Val::Resource(resource), &[])
            .unwrap();
        let Val::Resource(resource) = relay.lower_value(&mut a, "a", wire).unwrap() else {
            panic!("moved response is a resource")
        };
        let resource = resource.try_into_resource::<p3::Response>(&mut a).unwrap();
        let response = a.data_mut().table.delete(resource).unwrap();
        let response = response.into_http(&mut a, async { Ok(()) }).unwrap();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(bytes.len(), 2 << 20);
        for (i, chunk) in bytes.chunks(8192).enumerate() {
            assert!(chunk.iter().all(|byte| *byte == i as u8));
        }
    }

    #[tokio::test]
    async fn s525_moved_bodies_enforce_receiving_store_limit() {
        let body = || {
            StreamBody::new(stream::iter(
                (0..257).map(|_| Ok::<_, HttpError>(Frame::data(Bytes::from(vec![0u8; 8192])))),
            ))
            .boxed_unsync()
        };
        let mut relay = Relay::default();
        let mut source = store();
        let mut receiver = store();
        let request = http::Request::builder()
            .uri("https://upstream.test/echo")
            .body(body())
            .unwrap();
        let (request, _) = p3::Request::from_http(&mut source.data_mut().http_hooks, request);
        let request = source.data_mut().table.push(request).unwrap();
        let request = ResourceAny::try_from_resource(request, &mut source).unwrap();
        let wire = relay
            .lift_value(&mut source, "source", Val::Resource(request), &[])
            .unwrap();
        let Val::Resource(request) = relay.lower_value(&mut receiver, "receiver", wire).unwrap()
        else {
            panic!("request resource")
        };
        let request = request
            .try_into_resource::<p3::Request>(&mut receiver)
            .unwrap();
        let request = receiver.data_mut().table.delete(request).unwrap();
        let (request, _) = request.into_http(&mut receiver, async { Ok(()) }).unwrap();
        assert!(matches!(
            request.into_body().collect().await,
            Err(HttpError::HttpRequestBodySize(Some(2_105_344)))
        ));

        let response = http::Response::new(body());
        let (response, _) = p3::Response::from_http(&mut source.data_mut().http_hooks, response);
        let response = source.data_mut().table.push(response).unwrap();
        let response = ResourceAny::try_from_resource(response, &mut source).unwrap();
        let wire = relay
            .lift_value(&mut source, "source", Val::Resource(response), &[])
            .unwrap();
        let Val::Resource(response) = relay.lower_value(&mut receiver, "receiver", wire).unwrap()
        else {
            panic!("response resource")
        };
        let response = response
            .try_into_resource::<p3::Response>(&mut receiver)
            .unwrap();
        let response = receiver.data_mut().table.delete(response).unwrap();
        let response = response.into_http(&mut receiver, async { Ok(()) }).unwrap();
        assert!(matches!(
            response.into_body().collect().await,
            Err(HttpError::HttpResponseBodySize(Some(2_105_344)))
        ));
    }

    #[test]
    fn s525_receiving_store_filters_forbidden_headers_at_handoff() {
        let mut relay = Relay::default();
        let mut receiver = store();
        let request = http::Request::builder()
            .uri("https://upstream.test/")
            .header("openai-secret", "must-disappear")
            .header("x-safe", "kept")
            .body(
                http_body_util::Empty::<Bytes>::new()
                    .map_err(|never| match never {})
                    .boxed_unsync(),
            )
            .unwrap();
        let (done, _rx) = tokio::sync::oneshot::channel();
        let Val::Resource(resource) = relay
            .lower_value(&mut receiver, "b", Wire::HttpRequest(request, done))
            .unwrap()
        else {
            panic!("moved request is a resource")
        };
        let resource = resource
            .try_into_resource::<p3::Request>(&mut receiver)
            .unwrap();
        let request = receiver.data_mut().table.delete(resource).unwrap();
        let headers: http::HeaderMap = request.headers.into();
        assert!(!headers.contains_key("openai-secret"));
        assert_eq!(headers["x-safe"], "kept");
    }

    #[tokio::test]
    async fn s525_failed_source_body_and_closed_completion_do_not_hang_receiver() {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        drop(sender);
        assert!(matches!(
            tokio::time::timeout(std::time::Duration::from_secs(1), completed(receiver)).await,
            Ok(Err(HttpError::HttpProtocolError))
        ));

        let mut relay = Relay::default();
        let mut receiver = store();
        let body = StreamBody::new(stream::iter([Err::<Frame<Bytes>, HttpError>(
            HttpError::ConnectionTerminated,
        )]))
        .boxed_unsync();
        let (sender, _done) = tokio::sync::oneshot::channel();
        let response = http::Response::new(body);
        let Val::Resource(resource) = relay
            .lower_value(
                &mut receiver,
                "receiver",
                Wire::HttpResponse(response, sender),
            )
            .unwrap()
        else {
            panic!("moved response is a resource")
        };
        let resource = resource
            .try_into_resource::<p3::Response>(&mut receiver)
            .unwrap();
        let response = receiver.data_mut().table.delete(resource).unwrap();
        let response = response.into_http(&mut receiver, async { Ok(()) }).unwrap();
        assert!(matches!(
            tokio::time::timeout(
                std::time::Duration::from_secs(1),
                response.into_body().collect()
            )
            .await,
            Ok(Err(HttpError::ConnectionTerminated))
        ));
    }

    #[tokio::test]
    async fn adv_s525_stopped_forwarder_wakes_idle_moved_body_reader() {
        let mut relay = Relay::default();
        let mut forwarder = store();
        let upstream = stream::pending::<Result<Frame<Bytes>, HttpError>>();
        let response = http::Response::new(StreamBody::new(upstream).boxed_unsync());
        let (response, _) = p3::Response::from_http(&mut forwarder.data_mut().http_hooks, response);
        let response = forwarder.data_mut().table.push(response).unwrap();
        let response = ResourceAny::try_from_resource(response, &mut forwarder).unwrap();
        let Wire::HttpResponse(response, _done) = relay
            .lift_value(&mut forwarder, "forwarder", Val::Resource(response), &[])
            .unwrap()
        else {
            panic!("moved response")
        };
        let reader = tokio::spawn(response.into_body().collect());
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        forwarder.data().body_stop.send_replace(true);
        let outcome = tokio::time::timeout(std::time::Duration::from_secs(2), reader).await;
        assert!(
            matches!(outcome, Ok(Ok(Err(HttpError::ConnectionTerminated)))),
            "reader was not woken after the forwarding store stopped"
        );
    }

    #[test]
    fn s524_nested_plain_values_round_trip() {
        let mut relay = Relay::default();
        let mut store = store();
        let value = Val::Record(vec![(
            "choice".into(),
            Val::Variant(
                "some".into(),
                Some(Box::new(Val::Tuple(vec![
                    Val::List(vec![Val::Option(Some(Box::new(Val::U32(7))))]),
                    Val::Result(Err(Some(Box::new(Val::String("gone".into()))))),
                ]))),
            ),
        )]);
        let expected = format!("{value:?}");
        let wire = relay.lift_value(&mut store, "maker", value, &[]).unwrap();
        let lowered = relay.lower_value(&mut store, "holder", wire).unwrap();
        assert_eq!(format!("{lowered:?}"), expected);
    }

    #[test]
    fn s524_object_moves_through_holder_and_back_home() {
        let mut relay = Relay::default();
        let mut maker = store();
        let mut holder = store();
        let payload = relay.payload("mods:counter/api@0.1.0.counter");
        assert_eq!(
            relay.dynamic_type("mods:counter/api@0.1.0.counter"),
            ResourceType::host_dynamic(payload)
        );
        let real = ResourceDynamic::new_own(7, payload)
            .try_into_resource_any(&mut maker)
            .unwrap();
        let wire = relay
            .lift_value(
                &mut maker,
                "maker",
                Val::Resource(real),
                &[(ResourceType::host_dynamic(payload), payload)],
            )
            .unwrap();
        let standin = relay.lower_value(&mut holder, "holder", wire).unwrap();
        let forwarded = relay
            .lift_value(&mut holder, "holder", standin, &[])
            .unwrap();
        let returned = relay.lower_value(&mut maker, "maker", forwarded).unwrap();
        let Val::Resource(returned) = returned else {
            panic!("real handle")
        };
        assert_eq!(
            ResourceDynamic::try_from_resource_any(returned, &mut maker)
                .unwrap()
                .rep(),
            7
        );
        assert!(relay.entries.is_empty());
        assert!(relay.hands.is_empty());
    }

    #[test]
    fn s524_holder_lends_object_to_third_mod_for_one_call() {
        let mut relay = Relay::default();
        let mut maker = store();
        let mut holder = store();
        let mut third = store();
        let payload = relay.payload("mods:counter/api@0.1.0.counter");
        let real = ResourceDynamic::new_own(7, payload)
            .try_into_resource_any(&mut maker)
            .unwrap();
        let wire = relay
            .lift_value(
                &mut maker,
                "maker",
                Val::Resource(real),
                &[(ResourceType::host_dynamic(payload), payload)],
            )
            .unwrap();
        let Val::Resource(owned) = relay.lower_value(&mut holder, "holder", wire).unwrap() else {
            panic!("stand-in")
        };
        let rep = ResourceDynamic::try_from_resource_any(owned, &mut holder)
            .unwrap()
            .rep();
        let borrowed = ResourceDynamic::new_borrow(rep, payload)
            .try_into_resource_any(&mut holder)
            .unwrap();
        let wire = relay
            .lift_value(&mut holder, "holder", Val::Resource(borrowed), &[])
            .unwrap();
        let Val::Resource(lent) = relay.lower_value(&mut third, "third", wire).unwrap() else {
            panic!("borrowed stand-in")
        };
        let dynamic = ResourceDynamic::try_from_resource_any(lent, &mut third).unwrap();
        assert!(!dynamic.owned());
        assert_eq!(dynamic.rep(), rep);
        assert_eq!(relay.hands.len(), 1);
        assert_eq!(relay.entries.len(), 1);
    }

    #[test]
    fn s524_borrow_returned_home_keeps_owned_entry() {
        let mut relay = Relay::default();
        let mut maker = store();
        let mut holder = store();
        let payload = relay.payload("mods:counter/api@0.1.0.counter");
        let real = ResourceDynamic::new_own(9, payload)
            .try_into_resource_any(&mut maker)
            .unwrap();
        let wire = relay
            .lift_value(
                &mut maker,
                "maker",
                Val::Resource(real),
                &[(ResourceType::host_dynamic(payload), payload)],
            )
            .unwrap();
        let Val::Resource(owned) = relay.lower_value(&mut holder, "holder", wire).unwrap() else {
            panic!("stand-in")
        };
        let rep = ResourceDynamic::try_from_resource_any(owned, &mut holder)
            .unwrap()
            .rep();
        let borrowed = ResourceDynamic::new_borrow(rep, payload)
            .try_into_resource_any(&mut holder)
            .unwrap();
        let wire = relay
            .lift_value(&mut holder, "holder", Val::Resource(borrowed), &[])
            .unwrap();
        let Val::Resource(back) = relay.lower_value(&mut maker, "maker", wire).unwrap() else {
            panic!("real handle")
        };
        assert!(back.owned());
        assert_eq!(relay.entries.len(), 1);
        assert_eq!(relay.hands.len(), 1);
        assert_eq!(
            ResourceDynamic::try_from_resource_any(back, &mut maker)
                .unwrap()
                .rep(),
            9
        );
    }

    #[test]
    fn s524_withdraw_drains_admitted_object_creation() {
        use std::sync::mpsc;
        use std::time::Duration;
        let mut relay = Relay::default();
        let interface: watane_pkg::InterfaceName = "mods:counter/api@0.1.0".parse().unwrap();
        let origin = (String::from("holder"), interface.clone());
        let flight = relay.admit_call(origin.clone(), String::from("maker"));
        let drain = relay.withdraw_origin(&origin.0, &interface);
        let (done_tx, done_rx) = mpsc::channel();
        let waiter = std::thread::spawn(move || {
            drain.wait();
            done_tx.send(()).unwrap();
        });
        assert!(done_rx.recv_timeout(Duration::from_millis(20)).is_err());
        drop(flight);
        done_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        waiter.join().unwrap();
        let next_flight = relay.admit_call(origin, String::from("maker"));
        let maker_drain = relay.withdraw_maker("maker");
        let (maker_tx, maker_rx) = mpsc::channel();
        let maker_waiter = std::thread::spawn(move || {
            maker_drain.wait();
            maker_tx.send(()).unwrap();
        });
        assert!(maker_rx.recv_timeout(Duration::from_millis(20)).is_err());
        drop(next_flight);
        maker_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        maker_waiter.join().unwrap();
    }

    #[test]
    fn s524_withdraw_waits_for_admitted_method() {
        use std::sync::mpsc;
        use std::time::Duration;
        let mut relay = Relay::default();
        let mut maker = store();
        let payload = relay.payload("mods:counter/api@0.1.0.counter");
        let real = ResourceDynamic::new_own(7, payload)
            .try_into_resource_any(&mut maker)
            .unwrap();
        let wire = relay
            .lift_value(
                &mut maker,
                "maker",
                Val::Resource(real),
                &[(ResourceType::host_dynamic(payload), payload)],
            )
            .unwrap();
        let interface: watane_pkg::InterfaceName = "mods:counter/api@0.1.0".parse().unwrap();
        relay.record_origin(&wire, &(String::from("holder"), interface.clone()));
        let flight = relay.admit_method(&wire).unwrap();
        let drain = relay.withdraw_origin("holder", &interface);
        assert!(relay.admit_method(&wire).is_err());
        let (started_tx, started_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let waiter = std::thread::spawn(move || {
            started_tx.send(()).unwrap();
            drain.wait();
            done_tx.send(()).unwrap();
        });
        started_rx.recv().unwrap();
        assert!(done_rx.recv_timeout(Duration::from_millis(50)).is_err());
        drop(flight);
        done_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        waiter.join().unwrap();
    }

    #[test]
    fn s524_maker_fence_waits_and_refuses_new_methods() {
        use std::sync::mpsc;
        use std::time::Duration;
        let mut relay = Relay::default();
        let mut maker = store();
        let payload = relay.payload("mods:counter/api@0.1.0.counter");
        let real = ResourceDynamic::new_own(7, payload)
            .try_into_resource_any(&mut maker)
            .unwrap();
        let wire = relay
            .lift_value(
                &mut maker,
                "maker",
                Val::Resource(real),
                &[(ResourceType::host_dynamic(payload), payload)],
            )
            .unwrap();
        let flight = relay.admit_method(&wire).unwrap();
        let drain = relay.withdraw_maker("maker");
        assert!(relay.admit_method(&wire).is_err());
        relay.method_maker(&wire).unwrap_err();
        let (done_tx, done_rx) = mpsc::channel();
        let waiter = std::thread::spawn(move || {
            drain.wait();
            done_tx.send(()).unwrap();
        });
        assert!(done_rx.recv_timeout(Duration::from_millis(50)).is_err());
        drop(flight);
        done_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        waiter.join().unwrap();
    }

    #[test]
    fn s524_payload_is_stable_across_linkers_and_makers() {
        let name = "mods:counter/api@0.1.0.counter";
        let other = "mods:other/api@0.1.0.counter";
        let mut first = Relay::default();
        let mut second = Relay::default();
        assert_eq!(first.dynamic_type(name), second.dynamic_type(name));
        assert_ne!(first.dynamic_type(name), second.dynamic_type(other));
    }

    #[test]
    fn s524_last_standin_drop_returns_maker_handle_once() {
        let mut relay = Relay::default();
        let mut maker = store();
        let mut holder = store();
        let payload = relay.payload("mods:counter/api@0.1.0.counter");
        let real = ResourceDynamic::new_own(7, payload)
            .try_into_resource_any(&mut maker)
            .unwrap();
        let wire = relay
            .lift_value(
                &mut maker,
                "maker",
                Val::Resource(real),
                &[(ResourceType::host_dynamic(payload), payload)],
            )
            .unwrap();
        let Val::Resource(standin) = relay.lower_value(&mut holder, "holder", wire).unwrap() else {
            panic!("stand-in expected");
        };
        let rep = ResourceDynamic::try_from_resource_any(standin, &mut holder)
            .unwrap()
            .rep();
        let (maker_name, epoch, handle) = relay.standin_dropped(rep).unwrap();
        assert_eq!(maker_name, "maker");
        assert_eq!(epoch, 0);
        assert_eq!(handle.ty(), ResourceType::host_dynamic(payload));
        assert!(relay.standin_dropped(rep).is_none());
    }

    #[test]
    fn s524_replacement_store_forgets_old_standins() {
        let mut relay = Relay::default();
        let mut maker = store();
        let mut holder = store();
        assert_eq!(relay.advance_maker_epoch("maker"), 1);
        let payload = relay.payload("mods:counter/api@0.1.0.counter");
        let real = ResourceDynamic::new_own(7, payload)
            .try_into_resource_any(&mut maker)
            .unwrap();
        let wire = relay
            .lift_value(
                &mut maker,
                "maker",
                Val::Resource(real),
                &[(ResourceType::host_dynamic(payload), payload)],
            )
            .unwrap();
        let Val::Resource(standin) = relay.lower_value(&mut holder, "holder", wire).unwrap() else {
            panic!("stand-in expected");
        };
        let rep = ResourceDynamic::try_from_resource_any(standin, &mut holder)
            .unwrap()
            .rep();
        assert_eq!(relay.advance_maker_epoch("maker"), 2);
        assert!(relay.standin_dropped(rep).is_none());
    }
}
