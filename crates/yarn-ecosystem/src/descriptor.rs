use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer};
use std::convert::Infallible;
use std::fmt;
use std::str::FromStr;

// Splits a `name@value`, in which the name may start with an `@`.
fn split_name(value: &str) -> Option<(&str, &str)> {
    let index = value.char_indices().skip(1).find(|(_, ch)| *ch == '@')?.0;
    let name = &value[..index];

    // Otherwise it's the user in a URL, like `git+ssh://git@github.com`
    (!name.contains(':')).then(|| (name, &value[index + 1..]))
}

macro_rules! impl_string_serde {
    ($type:ident, $visitor:ident, $expecting:literal) => {
        impl<'de> Deserialize<'de> for $type {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                deserializer.deserialize_str($visitor)
            }
        }

        #[cfg(feature = "serialize")]
        impl serde::Serialize for $type {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }

        struct $visitor;

        impl Visitor<'_> for $visitor {
            type Value = $type;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str($expecting)
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                $type::from_str(value)
                    .map_err(|_| de::Error::invalid_value(de::Unexpected::Str(value), &self))
            }
        }
    };
}

// A package and the range it was requested with, like `name@^1.2.3` in classic,
// or `name@npm:^1.2.3` in all others.
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct YarnDescriptor {
    // When only a range was requested, like a URL, this is the range,
    // and the actual name is in the entry. Only for classic
    pub name: String,

    pub range: Option<String>,
}

impl FromStr for YarnDescriptor {
    type Err = Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (name, range) = match split_name(value) {
            Some((name, range)) => (name, Some(range.to_owned())),
            None => (value, None),
        };

        Ok(Self {
            name: name.to_owned(),
            range,
        })
    }
}

impl fmt::Display for YarnDescriptor {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.name)?;

        if let Some(range) = &self.range {
            write!(f, "@{range}")?;
        }

        Ok(())
    }
}

impl_string_serde!(
    YarnDescriptor,
    YarnDescriptorVisitor,
    "a string like `name@range`"
);

// A package and what it was resolved to, like `name@npm:1.2.3` or `name@workspace:packages/name`.
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct YarnLocator {
    // Differs from the descriptor when an alias
    pub name: String,

    pub reference: String,
}

#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[error("expected a resolution like `name@reference`, found `{0}`")]
pub struct YarnLocatorError(pub String);

impl FromStr for YarnLocator {
    type Err = YarnLocatorError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        split_name(value)
            .map(|(name, reference)| Self {
                name: name.to_owned(),
                reference: reference.to_owned(),
            })
            .ok_or_else(|| YarnLocatorError(value.to_owned()))
    }
}

impl fmt::Display for YarnLocator {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}@{}", self.name, self.reference)
    }
}

impl_string_serde!(
    YarnLocator,
    YarnLocatorVisitor,
    "a string like `name@reference`"
);

// The key of an entry, which is every descriptor that was resolved to the same package,
// like `name@^1.0.0, name@^1.2.3`.
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct YarnLockKey(pub Vec<YarnDescriptor>);

impl FromStr for YarnLockKey {
    type Err = Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mut descriptors = vec![];
        let mut current = String::new();
        let mut chars = value.chars().peekable();

        // Spaces before a comma are a part of the range, but not those after it
        let mut push = |current: &mut String| {
            let Ok(descriptor) = YarnDescriptor::from_str(current.trim_start());

            descriptors.push(descriptor);
            current.clear();
        };

        while let Some(ch) = chars.next() {
            match ch {
                ',' => push(&mut current),
                // zpm escapes commas that are in a range
                '\\' => current.push(chars.next_if(|ch| matches!(ch, ',' | '\\')).unwrap_or(ch)),
                _ => current.push(ch),
            }
        }

        push(&mut current);

        Ok(Self(descriptors))
    }
}

impl fmt::Display for YarnLockKey {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (index, descriptor) in self.0.iter().enumerate() {
            if index > 0 {
                f.write_str(", ")?;
            }

            for ch in descriptor.to_string().chars() {
                if matches!(ch, ',' | '\\') {
                    f.write_str("\\")?;
                }

                write!(f, "{ch}")?;
            }
        }

        Ok(())
    }
}

impl_string_serde!(
    YarnLockKey,
    YarnLockKeyVisitor,
    "a comma separated list of `name@range`"
);
