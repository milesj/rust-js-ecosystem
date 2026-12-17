use js_ecosystem::FxIndexMap;
use serde::de::value::{Error as ValueError, MapDeserializer};
use serde::de::{Deserializer, IntoDeserializer, Visitor};
use serde::forward_to_deserialize_any;
use std::borrow::Cow;
use thiserror::Error;
use winnow::ascii::{line_ending, space0, till_line_ending};
use winnow::combinator::{alt, cut_err, delimited, eof, fail, not, opt, repeat, separated};
use winnow::error::{StrContext, StrContextValue};
use winnow::prelude::*;
use winnow::stream::Stream;
use winnow::token::{any, one_of, take_while};

// Parses the syntax of a classic lockfile, which looks like YAML, but isn't:
//
//  "@scope/name@^1.0.0", "@scope/name@^1.2.3":
//    version "1.2.3"
//    dependencies:
//      other "^4.5.6"
//
// https://github.com/yarnpkg/yarn/blob/master/src/lockfile/parse.js

#[derive(Clone, Debug, Error, PartialEq)]
pub enum YarnClassicLockError {
    #[error("{message} at line {line} column {column}")]
    Syntax {
        message: String,
        line: usize,
        column: usize,
    },

    #[error("{error} in `{entry}`")]
    Entry { entry: String, error: ValueError },
}

// The keys of an entry, and its fields.
pub type ClassicEntry<'a> = (Vec<Cow<'a, str>>, ClassicValue<'a>);

#[derive(Clone, Debug, PartialEq)]
pub enum ClassicValue<'a> {
    Bool(bool),
    Map(FxIndexMap<Cow<'a, str>, ClassicValue<'a>>),
    String(Cow<'a, str>),
}

pub fn parse_classic(value: &str) -> Result<Vec<ClassicEntry<'_>>, YarnClassicLockError> {
    entries.parse(value).map_err(|error| {
        let before = &value[..error.offset()];
        let line_start = before.rfind('\n').map_or(0, |index| index + 1);

        YarnClassicLockError::Syntax {
            message: error.inner().to_string(),
            line: before.matches('\n').count() + 1,
            column: before[line_start..].chars().count() + 1,
        }
    })
}

fn expected(value: &'static str) -> StrContext {
    StrContext::Expected(StrContextValue::Description(value))
}

fn entries<'a>(input: &mut &'a str) -> ModalResult<Vec<ClassicEntry<'a>>> {
    let mut list = vec![];

    while next_line(input, 0)? {
        list.push(property(input, 0)?);
    }

    Ok(list)
}

// The properties of a map, until there's a line with less indentation.
fn map<'a>(input: &mut &'a str, indent: usize) -> ModalResult<ClassicValue<'a>> {
    let mut map = FxIndexMap::default();

    while next_line(input, indent)? {
        let (keys, value) = property(input, indent)?;

        for key in keys {
            match (map.get_mut(&key), &value) {
                // Bun may write the same map multiple times, with different dependencies in each
                (Some(ClassicValue::Map(existing)), ClassicValue::Map(value)) => {
                    existing.extend(value.clone());
                }
                _ => {
                    map.insert(key, value.clone());
                }
            }
        }
    }

    Ok(ClassicValue::Map(map))
}

// Moves to the next property with the indentation, and returns false when there are none.
fn next_line(input: &mut &str, indent: usize) -> ModalResult<bool> {
    // Empty lines and comments can have any indentation
    let _: () = repeat(0.., (space0, opt(comment), line_ending)).parse_next(input)?;

    if opt((space0, opt(comment), eof))
        .parse_next(input)?
        .is_some()
    {
        return Ok(false);
    }

    let start = input.checkpoint();
    let spaces = take_while(0.., ' ').parse_next(input)?.len();

    if spaces > indent {
        return cut_err(fail)
            .context(expected("less indentation"))
            .parse_next(input);
    }

    if spaces < indent {
        input.reset(&start);
    }

    Ok(spaces == indent)
}

// Either `key "value"`, or `key:` with a map on the following lines,
// and in which there may be multiple keys.
fn property<'a>(input: &mut &'a str, indent: usize) -> ModalResult<ClassicEntry<'a>> {
    let keys = cut_err(separated(1.., string, (space0, ',', space0)))
        .context(expected("a key"))
        .parse_next(input)?;

    let has_colon = opt((space0, ':')).parse_next(input)?.is_some();

    if has_colon && opt(end_of_line).parse_next(input)?.is_some() {
        return Ok((keys, map(input, indent + 2)?));
    }

    let value = cut_err(delimited(space0, scalar, end_of_line))
        .context(expected(if has_colon {
            "a value or a new line"
        } else {
            "a value"
        }))
        .parse_next(input)?;

    Ok((keys, value))
}

fn end_of_line(input: &mut &str) -> ModalResult<()> {
    (space0, opt(comment), alt((line_ending, eof)))
        .void()
        .parse_next(input)
}

fn comment(input: &mut &str) -> ModalResult<()> {
    ('#', till_line_ending).void().parse_next(input)
}

fn scalar<'a>(input: &mut &'a str) -> ModalResult<ClassicValue<'a>> {
    alt((
        quoted_string.map(ClassicValue::String),
        bare_string.map(|value| match value {
            "true" => ClassicValue::Bool(true),
            "false" => ClassicValue::Bool(false),
            _ => ClassicValue::String(value.into()),
        }),
    ))
    .parse_next(input)
}

fn string<'a>(input: &mut &'a str) -> ModalResult<Cow<'a, str>> {
    alt((quoted_string, bare_string.map(Cow::Borrowed))).parse_next(input)
}

fn bare_string<'a>(input: &mut &'a str) -> ModalResult<&'a str> {
    let characters = repeat::<_, _, (), _, _>(
        0..,
        alt((
            take_while(1.., |ch| !matches!(ch, ':' | ',' | ' ' | '\r' | '\n')).void(),
            // Bun 1.2 and below doesn't quote a range with a colon, like `name@workspace:*`
            (
                ':',
                not(alt((one_of([' ', '"', '\r', '\n']).void(), eof.void()))),
            )
                .void(),
        )),
    );

    (
        one_of(('a'..='z', 'A'..='Z', '0'..='9', '/', '.', '-')),
        characters,
    )
        .take()
        .parse_next(input)
}

// The same syntax as a JSON string.
fn quoted_string<'a>(input: &mut &'a str) -> ModalResult<Cow<'a, str>> {
    let characters = repeat::<_, _, (), _, _>(
        0..,
        alt((
            take_while(1.., |ch| !matches!(ch, '"' | '\\' | '\r' | '\n')).void(),
            ('\\', any).void(),
        )),
    );

    ('"', characters, '"')
        .take()
        .try_map(|value: &str| {
            if value.contains('\\') {
                serde_json::from_str(value).map(Cow::Owned)
            } else {
                Ok(Cow::Borrowed(&value[1..value.len() - 1]))
            }
        })
        .parse_next(input)
}

// So that the types can be deserialized with serde, like all other formats.
impl<'de> IntoDeserializer<'de, ValueError> for ClassicValue<'de> {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self::Deserializer {
        self
    }
}

impl<'de> Deserializer<'de> for ClassicValue<'de> {
    type Error = ValueError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self {
            Self::Bool(value) => visitor.visit_bool(value),
            Self::Map(map) => visitor.visit_map(MapDeserializer::new(map.into_iter())),
            Self::String(Cow::Borrowed(value)) => visitor.visit_borrowed_str(value),
            Self::String(Cow::Owned(value)) => visitor.visit_string(value),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        visitor.visit_newtype_struct(self)
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct seq tuple tuple_struct map struct enum
        identifier ignored_any
    }
}
