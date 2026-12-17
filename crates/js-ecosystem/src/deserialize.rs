use crate::FxIndexMap;
use serde::de::{self, DeserializeOwned, IntoDeserializer};
use serde::{Deserialize, Deserializer};

// Skips a value that has an unexpected value or shape, instead of failing the whole file.
// A `null` is the same as not being defined, even if the type supports it.
pub fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;

    Ok(serde_json::from_value(value).unwrap_or_default())
}

// Versions in YAML may not be quoted, like `5.10`, and would be read as the number `5.1`.
// This only happens when the type is not known, so always read strings first. Must be parsed
// from text, as a value that is already a number is not supported.
pub type StringsMap = FxIndexMap<String, String>;

// Parses each value from its text, into any type of map.
pub fn parse_strings<M, T, E>(map: StringsMap) -> Result<M, E>
where
    M: FromIterator<(String, T)>,
    T: DeserializeOwned,
    E: de::Error,
{
    map.into_iter()
        .map(|(name, value)| T::deserialize(value.into_deserializer()).map(|value| (name, value)))
        .collect()
}

pub fn strings<'de, D, M, T>(deserializer: D) -> Result<Option<M>, D::Error>
where
    D: Deserializer<'de>,
    // Iterated so that the type of the values is known
    M: FromIterator<(String, T)> + IntoIterator<Item = (String, T)>,
    T: DeserializeOwned,
{
    Option::<StringsMap>::deserialize(deserializer)?
        .map(parse_strings)
        .transpose()
}
