//! Strict preview environment fixture decoder (TECHNICAL 6.15).

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;

pub(crate) struct Fixture(pub BTreeMap<String, String>);

impl<'de> Deserialize<'de> for Fixture {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Object;
        impl<'de> Visitor<'de> for Object {
            type Value = Fixture;
            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("an object of environment names to string values")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut values = BTreeMap::new();
                while let Some((name, value)) = map.next_entry::<String, String>()? {
                    if !watane_pkg::env::valid_name(&name) {
                        return Err(serde::de::Error::custom("invalid environment name"));
                    }
                    if values.insert(name, value).is_some() {
                        return Err(serde::de::Error::custom("duplicate environment name"));
                    }
                }
                Ok(Fixture(values))
            }
        }
        deserializer.deserialize_map(Object)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixture_rejects_duplicate_and_invalid_names() {
        assert!(
            serde_json::from_str::<Fixture>(r#"{"WATANE_VAULT_A":"a","WATANE_VAULT_A":"b"}"#)
                .is_err()
        );
        assert!(serde_json::from_str::<Fixture>(r#"{"lower":"a"}"#).is_err());
        let value: Fixture = serde_json::from_str(r#"{"WATANE_VAULT_A":"a"}"#).unwrap();
        assert_eq!(value.0["WATANE_VAULT_A"], "a");
    }
}
