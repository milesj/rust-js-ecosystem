use crate::descriptor::{YarnLocator, YarnLockKey};
use crate::yarn_lock::YarnLockMetadata;
use js_ecosystem::{FxIndexMap, lenient, strings, strip_bom};
use nodejs_package_json::{
    BinMap, DependenciesMap, DependencyMetaField, PackageVersion, PeerDependencyMetaField,
    VersionProtocol,
};
use rustc_hash::FxHashMap;
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_norway::{Error, Value};
use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

// There's no specification, so these shapes are based on what Yarn reads and writes.
// Fields are declared in the order in which Yarn writes them.
// https://github.com/yarnpkg/berry/blob/master/packages/yarnpkg-core/sources/Project.ts
// https://github.com/yarnpkg/berry/blob/master/packages/yarnpkg-parsers/sources/syml.ts

pub type YarnBerryEntriesMap = FxIndexMap<YarnLockKey, YarnBerryEntry>;

// The lockfile for Yarn 2 - 5, which is YAML. All versions have the same fields,
// and differ in how their values are written:
//
//  4  - Yarn 2.0 - 3.0
//  5  - Yarn 3.1, added `conditions`
//  6  - Yarn 3.2+
//  7  - Yarn 4 RCs, all ranges have a protocol, like `npm:^1.2.3` instead of `^1.2.3`
//  8  - Yarn 4.0 - 4.13
//  9  - Yarn 4.14
//  10 - Yarn 4.15+
//
// Earlier versions are from before the release of Yarn 2, and also have the same fields.
// Versions 9 and 10 are not the same as those in `YarnZpmLock`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct YarnBerryLock {
    pub metadata: YarnLockMetadata,

    // Keyed by descriptors, like `name@npm:^1.2.3`. Includes workspaces
    pub entries: YarnBerryEntriesMap,
}

impl YarnBerryLock {
    // Prefer `from_str` when possible, as `0.10` is already the number `0.1` in a value.
    pub fn from_value(value: Value) -> Result<Self, Error> {
        Self::from_serializable(&value)
    }

    // Yarn doesn't quote text that looks like a number, like ranges and the cache key,
    // and these can only be read as strings from the source.
    pub(crate) fn from_serializable(value: &impl serde::Serialize) -> Result<Self, Error> {
        serde_norway::from_str(&serde_norway::to_string(value)?)
    }
}

impl FromStr for YarnBerryLock {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        serde_norway::from_str(&fix_long_keys(strip_bom(value)))
    }
}

// YAML requires keys longer than 1024 characters to start with a `?`,
// and for the `:` to be on its own line, but Yarn 2.0 - 3.2 didn't do this.
fn fix_long_keys(value: &str) -> Cow<'_, str> {
    let is_long_key =
        |line: &str| line.len() > 1024 && line.starts_with('"') && line.trim_end().ends_with("\":");

    if !value.lines().any(is_long_key) {
        return Cow::Borrowed(value);
    }

    let mut output = String::with_capacity(value.len() + 1024);

    for line in value.split_inclusive('\n') {
        if is_long_key(line) {
            output.push_str("? ");
            output.push_str(line.trim_end().trim_end_matches(':'));
            output.push_str("\n:\n");
        } else {
            output.push_str(line);
        }
    }

    Cow::Owned(output)
}

impl<'de> Deserialize<'de> for YarnBerryLock {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(YarnBerryLockVisitor)
    }
}

#[cfg(feature = "serialize")]
impl serde::Serialize for YarnBerryLock {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;

        let mut map = serializer.serialize_map(Some(self.entries.len() + 1))?;

        map.serialize_entry("__metadata", &self.metadata)?;

        for (key, entry) in &self.entries {
            map.serialize_entry(key, entry)?;
        }

        map.end()
    }
}

// Instead of flattening the entries, as that would buffer the entire lockfile,
// and lose the text of versions that look like a number.
struct YarnBerryLockVisitor;

impl<'de> Visitor<'de> for YarnBerryLockVisitor {
    type Value = YarnBerryLock;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a map with `__metadata`")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut metadata = None;
        let mut entries = YarnBerryEntriesMap::default();

        while let Some(key) = map.next_key::<String>()? {
            if key == "__metadata" {
                metadata = Some(map.next_value()?);
            } else {
                let Ok(key) = YarnLockKey::from_str(&key);

                entries.insert(key, map.next_value()?);
            }
        }

        Ok(YarnBerryLock {
            metadata: metadata.ok_or_else(|| de::Error::missing_field("__metadata"))?,
            entries,
        })
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct YarnBerryEntry {
    // Always `0.0.0-use.local` for workspaces and links
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<PackageVersion>,

    pub resolution: YarnLocator,

    // Includes optional dependencies, and development dependencies for workspaces
    #[serde(
        default,
        deserialize_with = "strings",
        skip_serializing_if = "Option::is_none"
    )]
    pub dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(
        default,
        deserialize_with = "strings",
        skip_serializing_if = "Option::is_none"
    )]
    pub peer_dependencies: Option<DependenciesMap<VersionProtocol>>,

    // Keyed by `name`, or `name@version`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies_meta: Option<DependenciesMap<DependencyMetaField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_dependencies_meta: Option<DependenciesMap<PeerDependencyMetaField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub bin: Option<BinMap>,

    // Of the archive in Yarn's cache, so is not the same as the integrity in a registry.
    // May start with a cache key, like `10c0/`, otherwise it's the one in the metadata
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checksum: Option<String>,

    // v5+ - Like `os=linux & cpu=x64 & libc=glibc`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conditions: Option<String>,

    // Either `node`, or `unknown` for workspaces
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language_name: Option<String>,

    #[serde(default)]
    pub link_type: LinkType,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "lowercase")]
pub enum LinkType {
    // Owned by the project, like a workspace or link
    Soft,
    // Owned by Yarn, and is in its cache. Yarn doesn't validate this field,
    // so includes unknown values instead of failing the whole lockfile
    #[default]
    #[serde(other)]
    Hard,
}
