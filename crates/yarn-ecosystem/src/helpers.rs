use nodejs_package_json::{DependenciesMap, VersionProtocol};
use serde::de::{self, DeserializeOwned, IntoDeserializer, Visitor};
use serde::{Deserialize, Deserializer};
use std::fmt;

pub fn strip_bom(value: &str) -> &str {
    value.strip_prefix('\u{feff}').unwrap_or(value)
}

// Skips a value that has an unexpected shape, instead of failing the whole lockfile.
pub fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;

    Ok(serde_json::from_value(value).unwrap_or_default())
}

// Berry doesn't quote a range that looks like a number, like `5.10`, and would be read as `5.1`.
// This only happens when the type is not known, so always read strings first.
pub fn ranges<'de, D>(deserializer: D) -> Result<Option<DependenciesMap<VersionProtocol>>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<DependenciesMap<StringOrNumber>>::deserialize(deserializer)?
        .map(|map| {
            map.into_iter()
                .map(|(name, range)| {
                    VersionProtocol::deserialize(range.0.into_deserializer())
                        .map(|range| (name, range))
                })
                .collect()
        })
        .transpose()
}

// Text that may be a number when it's not from a string.
pub struct StringOrNumber(pub String);

impl<'de> Deserialize<'de> for StringOrNumber {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_string(StringOrNumberVisitor)
    }
}

struct StringOrNumberVisitor;

impl Visitor<'_> for StringOrNumberVisitor {
    type Value = StringOrNumber;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a string")
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
        Ok(StringOrNumber(value.to_string()))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
        Ok(StringOrNumber(value.to_string()))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        Ok(StringOrNumber(value.to_owned()))
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
        Ok(StringOrNumber(value))
    }
}

pub fn string_or_number<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<StringOrNumber>::deserialize(deserializer)?.map(|value| value.0))
}
