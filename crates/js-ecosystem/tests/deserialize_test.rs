use js_ecosystem::*;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct Config {
    #[serde(deserialize_with = "lenient")]
    flag: Option<bool>,

    #[serde(deserialize_with = "lenient")]
    nullable: Option<serde_json::Value>,

    #[serde(deserialize_with = "strings")]
    ranges: Option<BTreeMap<String, String>>,

    #[serde(deserialize_with = "strings")]
    ordered: Option<FxIndexMap<String, String>>,
}

fn parse_json(value: &str) -> Config {
    serde_json::from_str(value).unwrap()
}

fn parse_yaml(value: &str) -> Config {
    serde_norway::from_str(value).unwrap()
}

mod lenient {
    use super::*;

    #[test]
    fn skips_unexpected_shapes() {
        assert_eq!(parse_json(r#"{ "flag": true }"#).flag, Some(true));

        for value in ["null", "1", r#""true""#, "[true]", "{}"] {
            assert_eq!(
                parse_json(&format!(r#"{{ "flag": {value} }}"#)).flag,
                None,
                "{value}"
            );
        }
    }

    #[test]
    fn skips_null_when_the_type_supports_it() {
        assert_eq!(parse_json(r#"{ "nullable": null }"#).nullable, None);
    }
}

mod strings {
    use super::*;

    #[test]
    fn keeps_the_text_of_numbers_in_yaml() {
        assert_eq!(
            parse_yaml("ranges:\n  a: 5.10\n  b: '5.10'\n  c: 5\n  d: 0x10\n  e: ^1.2.3\n").ranges,
            Some(BTreeMap::from_iter(
                [
                    ("a", "5.10"),
                    ("b", "5.10"),
                    ("c", "5"),
                    ("d", "0x10"),
                    ("e", "^1.2.3")
                ]
                .map(|(key, value)| (key.into(), value.into()))
            ))
        );
    }

    #[test]
    fn keeps_the_order_of_the_map() {
        assert_eq!(
            parse_yaml("ordered:\n  b: 1\n  a: 2\n")
                .ordered
                .unwrap()
                .into_keys()
                .collect::<Vec<_>>(),
            ["b", "a"]
        );
    }

    #[test]
    fn supports_null_and_not_being_defined() {
        for value in ["{}", r#"{ "ranges": null }"#] {
            assert_eq!(parse_json(value).ranges, None, "{value}");
        }
    }

    #[test]
    fn errors_for_other_shapes() {
        for value in [
            r#"{ "ranges": { "a": 5 } }"#,
            r#"{ "ranges": { "a": {} } }"#,
            r#"{ "ranges": [] }"#,
        ] {
            assert!(serde_json::from_str::<Config>(value).is_err(), "{value}");
        }
    }
}
