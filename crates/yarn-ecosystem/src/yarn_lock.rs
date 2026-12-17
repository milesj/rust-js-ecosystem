use crate::FxIndexMap;
use crate::helpers::{string_or_number, strip_bom};
use crate::yarn_lock_berry::YarnBerryLock;
use crate::yarn_lock_classic::YarnClassicLock;
use crate::yarn_lock_classic_parser::YarnClassicLockError;
use crate::yarn_lock_zpm::YarnZpmLock;
use rustc_hash::FxHashMap;
use serde::de;
use serde::{Deserialize, Deserializer};
use std::path::PathBuf;
use std::str::FromStr;
use thiserror::Error;

pub type BinMap = FxIndexMap<String, PathBuf>;

#[derive(Debug, Error)]
pub enum YarnLockError {
    #[error(transparent)]
    Classic(#[from] YarnClassicLockError),

    #[error(transparent)]
    Berry(#[from] serde_norway::Error),

    #[error(transparent)]
    Zpm(#[from] serde_json::Error),
}

// Each major rewrite of Yarn has its own format, with its own lockfile versions. Parsing will
// detect the format, as the lockfile version is not enough, since some are used by both
// berry and zpm.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[cfg_attr(feature = "serialize", serde(untagged))]
pub enum YarnLock {
    // Yarn 1
    Classic(YarnClassicLock),
    // Yarn 2 - 5
    Berry(YarnBerryLock),
    // Yarn 6+
    Zpm(Box<YarnZpmLock>),
}

impl YarnLock {
    pub fn from_value(value: serde_json::Value) -> Result<Self, serde_json::Error> {
        if value.get("__metadata").is_none() {
            YarnClassicLock::from_value(value).map(Self::Classic)
        } else if value.get("entries").is_some() {
            YarnZpmLock::from_value(value).map(|lock| Self::Zpm(Box::new(lock)))
        } else {
            serde_json::from_value(value).map(Self::Berry)
        }
    }
}

impl FromStr for YarnLock {
    type Err = YarnLockError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let value = strip_bom(value);

        if value.trim_start().starts_with('{') {
            return Ok(Self::Zpm(Box::new(value.parse()?)));
        }

        // An empty file is valid for all versions, and is often used to mark the root
        // of a project, so falls through to classic, as that's the only one without metadata
        let is_berry = value
            .lines()
            .any(|line| line.trim_start().starts_with("__metadata:"));

        Ok(if is_berry {
            Self::Berry(value.parse()?)
        } else {
            Self::Classic(value.parse()?)
        })
    }
}

// Use `from_str` instead for the contents of a file, as this does not support classic's format.
impl<'de> Deserialize<'de> for YarnLock {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::from_value(Deserialize::deserialize(deserializer)?).map_err(de::Error::custom)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct YarnLockMetadata {
    pub version: u32,

    // Berry only - The version and compression level of Yarn's cache, like `8` or `10c0`
    #[serde(
        default,
        deserialize_with = "string_or_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub cache_key: Option<String>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}
