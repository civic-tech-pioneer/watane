//! Preview-only named caller and scope fixtures (TECHNICAL 2.6).

use crate::{HostError, LocalName};
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PreviewCaller {
    pub caller: String,
    #[serde(default)]
    pub scope: Option<String>,
}

pub(crate) struct PreviewCallers(pub BTreeMap<LocalName, PreviewCaller>);

impl<'de> Deserialize<'de> for PreviewCallers {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Entries;
        impl<'de> Visitor<'de> for Entries {
            type Value = PreviewCallers;
            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a JSON object of provider names to caller and scope")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut entries = BTreeMap::new();
                while let Some((name, row)) = map.next_entry::<String, PreviewCaller>()? {
                    let local = LocalName::parse(&name).map_err(serde::de::Error::custom)?;
                    validate(&row).map_err(serde::de::Error::custom)?;
                    if entries.insert(local, row).is_some() {
                        return Err(serde::de::Error::custom(format!(
                            "duplicate provider {name}"
                        )));
                    }
                }
                Ok(PreviewCallers(entries))
            }
        }
        deserializer.deserialize_map(Entries)
    }
}

pub(crate) fn validate(row: &PreviewCaller) -> Result<(), HostError> {
    LocalName::parse(&row.caller)?;
    if row.scope.as_ref().is_some_and(|scope| {
        scope.is_empty()
            || scope.len() > 4096
            || scope
                .chars()
                .any(|c| (c.is_control() && c != '\n' && c != '\t') || invisible(c))
    }) {
        return Err(HostError::BadRequest(
            "invalid caller scope fixture text".into(),
        ));
    }
    Ok(())
}

// Matches pkg's request-scope text rule. This fixture models an approval a
// real home could make, while pkg's parser remains the authority for packages.
fn invisible(c: char) -> bool {
    let c = c as u32;
    const RANGES: &[(u32, u32)] = &[
        (0xad, 0xad),
        (0x34f, 0x34f),
        (0x600, 0x605),
        (0x61c, 0x61c),
        (0x6dd, 0x6dd),
        (0x70f, 0x70f),
        (0x890, 0x891),
        (0x8e2, 0x8e2),
        (0x115f, 0x1160),
        (0x17b4, 0x17b5),
        (0x180b, 0x180f),
        (0x200b, 0x200f),
        (0x2028, 0x202e),
        (0x2060, 0x206f),
        (0x3164, 0x3164),
        (0xfe00, 0xfe0f),
        (0xfeff, 0xfeff),
        (0xffa0, 0xffa0),
        (0xfff0, 0xfffb),
        (0x110bd, 0x110bd),
        (0x110cd, 0x110cd),
        (0x13430, 0x1343f),
        (0x1bca0, 0x1bca3),
        (0x1d173, 0x1d17a),
        (0xe0000, 0xe0fff),
    ];
    RANGES.iter().any(|&(lo, hi)| (lo..=hi).contains(&c))
}

pub(crate) fn parse(bytes: &[u8]) -> Result<BTreeMap<LocalName, PreviewCaller>, HostError> {
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let PreviewCallers(values) = PreviewCallers::deserialize(&mut deserializer)
        .map_err(|error| HostError::BadRequest(format!("caller scope fixture: {error}")))?;
    deserializer
        .end()
        .map_err(|error| HostError::BadRequest(format!("caller scope fixture: {error}")))?;
    Ok(values)
}
