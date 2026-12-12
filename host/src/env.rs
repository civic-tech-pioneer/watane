//! Strict preview environment fixture decoder (TECHNICAL 6.15).

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct EnvFixture(pub BTreeMap<String, String>);

impl<'de> Deserialize<'de> for EnvFixture {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Object;
        impl<'de> Visitor<'de> for Object {
            type Value = EnvFixture;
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
                Ok(EnvFixture(values))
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
        serde_json::from_str::<EnvFixture>(r#"{"WATANE_VAULT_A":"a","WATANE_VAULT_A":"b"}"#)
            .unwrap_err();
        serde_json::from_str::<EnvFixture>(r#"{"lower":"a"}"#).unwrap_err();
        let value: EnvFixture = serde_json::from_str(r#"{"WATANE_VAULT_A":"a"}"#).unwrap();
        assert_eq!(value.0["WATANE_VAULT_A"], "a");
    }
}
