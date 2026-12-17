use js_ecosystem::StringsMap;
use serde::de::value::MapAccessDeserializer;
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::fmt;
use std::marker::PhantomData;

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
    pub specifiers: StringsMap,

    // Only defined when nested
    pub options: Option<StringsMap>,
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
        let mut fields = StringsMap::default();
        let mut nested = None;

        while let Some(key) = map.next_key::<String>()? {
            if key != self.nested_key {
                fields.insert(key, map.next_value()?);
                continue;
            }

            // Otherwise it's a package with the same name
            match map.next_value::<StringOrMap<StringsMap>>()? {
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
