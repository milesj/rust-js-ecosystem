use crate::FxIndexMap;
use nodejs_package_json::VersionProtocol;
use serde::de::value::MapAccessDeserializer;
use serde::de::{self, DeserializeOwned, IntoDeserializer, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::fmt;
use std::marker::PhantomData;

// The parser doesn't support a byte order mark when followed by a `---`.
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

// Versions in hand written YAML may not be quoted, like `5.10`, and would be read as the
// number `5.1`. This only happens when the type is not known, so always read strings first.
pub type SpecifiersMap = FxIndexMap<String, String>;

pub fn into_specifiers<M, E>(map: SpecifiersMap) -> Result<M, E>
where
    M: FromIterator<(String, VersionProtocol)>,
    E: de::Error,
{
    map.into_iter()
        .map(|(name, value)| {
            VersionProtocol::deserialize(value.into_deserializer()).map(|value| (name, value))
        })
        .collect()
}

pub fn specifiers<'de, D, M>(deserializer: D) -> Result<Option<M>, D::Error>
where
    D: Deserializer<'de>,
    M: FromIterator<(String, VersionProtocol)>,
{
    Option::<SpecifiersMap>::deserialize(deserializer)?
        .map(into_specifiers)
        .transpose()
}

// Instead of an untagged enum, so that errors in the map are preserved,
// and so that the map is not buffered, as lockfiles can be very large.
pub enum StringOrMap<T> {
    String(String),
    Map(T),
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for StringOrMap<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(StringOrMapVisitor(PhantomData))
    }
}

struct StringOrMapVisitor<T>(PhantomData<T>);

impl<'de, T: Deserialize<'de>> Visitor<'de> for StringOrMapVisitor<T> {
    type Value = StringOrMap<T>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a string or a map")
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<Self::Value, E> {
        self.visit_string(value.to_string())
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
        self.visit_string(value.to_string())
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
        self.visit_string(value.to_string())
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
        self.visit_string(value.to_string())
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        self.visit_string(value.to_owned())
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
        Ok(StringOrMap::String(value))
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        T::deserialize(MapAccessDeserializer::new(map)).map(StringOrMap::Map)
    }
}

// A map of specifiers, or a map of options in which the specifiers are nested.
pub struct NestedSpecifiers {
    pub specifiers: SpecifiersMap,

    // Only defined when nested
    pub options: Option<SpecifiersMap>,
}

impl NestedSpecifiers {
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
        nested_key: &'static str,
    ) -> Result<Self, D::Error> {
        deserializer.deserialize_map(NestedSpecifiersVisitor { nested_key })
    }
}

struct NestedSpecifiersVisitor {
    nested_key: &'static str,
}

impl<'de> Visitor<'de> for NestedSpecifiersVisitor {
    type Value = NestedSpecifiers;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a map of versions")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut fields = SpecifiersMap::default();
        let mut nested = None;

        while let Some(key) = map.next_key::<String>()? {
            if key != self.nested_key {
                fields.insert(key, map.next_value()?);
                continue;
            }

            // Otherwise it's a package with the same name
            match map.next_value::<StringOrMap<SpecifiersMap>>()? {
                StringOrMap::Map(value) => {
                    nested = Some(value);
                }
                StringOrMap::String(value) => {
                    fields.insert(key, value);
                }
            }
        }

        Ok(match nested {
            Some(specifiers) => NestedSpecifiers {
                specifiers,
                options: Some(fields),
            },
            None => NestedSpecifiers {
                specifiers: fields,
                options: None,
            },
        })
    }
}
