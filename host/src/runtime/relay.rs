//! Store-local object handles and recursive wire values for mod links (TECHNICAL 6.6).
//!
//! The actor owns its store. Routing and withdrawal admission are added at the
//! actor boundary; this module only converts values while that store is entered.

use super::Ctx;
use std::collections::HashMap;
use wasmtime::AsContextMut;
use wasmtime::component::{ResourceAny, ResourceDynamic, ResourceType, Val};

/// A value that can cross stores. ResourceAny itself is never sent as a value.
#[derive(Debug)]
pub(crate) enum Wire {
    Plain(Val),
    Object {
        entry: u64,
        generation: u64,
        own: bool,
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
    handle: ResourceAny,
    payload: u32,
    generation: u64,
}

#[derive(Clone, Copy, Debug)]
struct Hand {
    entry: u64,
    generation: u64,
}

/// The caller must fence and drain calls before changing an entry's generation.
#[derive(Debug, Default)]
pub(crate) struct Relay {
    entries: HashMap<u64, Entry>,
    hands: HashMap<u32, Hand>,
    payloads: HashMap<(String, String), u32>,
    next_entry: u64,
    next_hand: u32,
}

impl Relay {
    /// One dynamic type per maker and defining interface resource name.
    pub(crate) fn payload(&mut self, maker: &str, resource: &str) -> u32 {
        let next = u32::try_from(self.payloads.len() + 1).expect("relay payload overflow");
        *self
            .payloads
            .entry((maker.to_owned(), resource.to_owned()))
            .or_insert(next)
    }

    pub(crate) fn dynamic_type(&mut self, maker: &str, resource: &str) -> ResourceType {
        ResourceType::host_dynamic(self.payload(maker, resource))
    }

    /// Remove one stand-in. The returned owned handle must be dropped in its
    /// maker's actor; dropping it in the holder's store would be invalid.
    pub(crate) fn standin_dropped(&mut self, rep: u32) -> Option<(String, ResourceAny)> {
        let hand = self.hands.remove(&rep)?;
        if self.hands.values().any(|other| other.entry == hand.entry) {
            return None;
        }
        let entry = self.entries.remove(&hand.entry)?;
        Some((entry.maker, entry.handle))
    }

    fn lift_resource(
        &mut self,
        mut store: impl AsContextMut<Data = Ctx>,
        holder: &str,
        resource: ResourceAny,
        exports: &[(ResourceType, u32)],
    ) -> wasmtime::Result<Wire> {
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
                    handle: resource,
                    payload: *payload,
                    generation: 0,
                },
            );
            return Ok(Wire::Object {
                entry,
                generation: 0,
                own: true,
            });
        }
        let dynamic = ResourceDynamic::try_from_resource_any(resource, &mut store)?;
        let rep = dynamic.rep();
        let hand = if dynamic.owned() {
            self.hands.remove(&rep)
        } else {
            self.hands.get(&rep).copied()
        }
        .ok_or_else(|| wasmtime::Error::msg("unknown relay stand-in"))?;
        Ok(Wire::Object {
            entry: hand.entry,
            generation: hand.generation,
            own: dynamic.owned(),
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
            Wire::Object {
                entry,
                generation,
                own,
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
                    if !own {
                        wasmtime::bail!("cannot lend a stand-in to a third mod");
                    }
                    let payload = saved.payload;
                    self.next_hand = self.next_hand.checked_add(1).expect("relay hand overflow");
                    let rep = self.next_hand;
                    self.hands.insert(rep, Hand { entry, generation });
                    Val::Resource(
                        ResourceDynamic::new_own(rep, payload).try_into_resource_any(&mut store)?,
                    )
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

    fn store() -> wasmtime::Store<Ctx> {
        super::super::linker::async_store(
            &super::super::engine().unwrap(),
            &super::super::limits::Limits::default(),
            std::sync::Arc::new(crate::CallInterrupt::new()),
        )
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
        let payload = relay.payload("maker", "mods:counter/api@0.1.0.counter");
        assert_eq!(
            relay.dynamic_type("maker", "mods:counter/api@0.1.0.counter"),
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
}
