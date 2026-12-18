use crate::descriptor::{YarnDescriptor, YarnLockKey};
use crate::yarn_lock_classic_parser::{YarnClassicLockError, parse_classic};
use js_ecosystem::{FxIndexMap, lenient, strip_bom};
use nodejs_package_json::{DependenciesMap, PackageVersion, VersionProtocol};
use rustc_hash::FxHashMap;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

// There's no specification, so these shapes are based on what Yarn reads and writes.
// Fields are declared in the order in which Yarn writes them.
// https://classic.yarnpkg.com/lang/en/docs/yarn-lock/
// https://github.com/yarnpkg/yarn/blob/master/src/lockfile/index.js

pub type YarnClassicEntriesMap = FxIndexMap<YarnLockKey, YarnClassicEntry>;

// The lockfile for Yarn 1, which only has a single version, and is a custom format.
//
// Bun also uses this format when printing a `bun.lockb`, or for `bun install --yarn`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct YarnClassicLock {
    // The following fields are comments, so are only defined when parsing from a string
    pub lockfile_version: Option<u32>,

    // Only written when `yarn-enable-lockfile-versions` is enabled
    pub yarn_version: Option<String>,
    pub node_version: Option<String>,

    // Keyed by descriptors, like `name@^1.2.3`. Does not include workspaces, but Bun does
    pub entries: YarnClassicEntriesMap,

    // Entries with the same key as one in `entries`, in the order they're written. Bun only,
    // as it can resolve the same descriptor to multiple versions, but Yarn can't
    pub duplicate_entries: Vec<(YarnLockKey, YarnClassicEntry)>,
}

impl YarnClassicLock {
    pub fn from_value(value: serde_json::Value) -> Result<Self, serde_json::Error> {
        serde_json::from_value(value)
    }

    fn insert(&mut self, key: YarnLockKey, entry: YarnClassicEntry) {
        if self.entries.contains_key(&key) {
            self.duplicate_entries.push((key, entry));
        } else {
            self.entries.insert(key, entry);
        }
    }
}

impl FromStr for YarnClassicLock {
    type Err = YarnClassicLockError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let value = strip_bom(value);
        let mut lock = Self::default();

        for comment in header_comments(value) {
            if let Some(version) = comment.strip_prefix("yarn lockfile v") {
                lock.lockfile_version = version.parse().ok();
            } else if let Some(version) = comment.strip_prefix("yarn v") {
                lock.yarn_version = Some(version.to_owned());
            } else if let Some(version) = comment.strip_prefix("node v") {
                lock.node_version = Some(version.to_owned());
            }
        }

        for (keys, value) in parse_classic(value)? {
            let key = YarnLockKey(
                keys.iter()
                    .map(|key| {
                        let Ok(descriptor) = YarnDescriptor::from_str(key);
                        descriptor
                    })
                    .collect(),
            );

            match YarnClassicEntry::deserialize(value) {
                Ok(entry) => {
                    lock.insert(key, entry);
                }
                Err(error) => {
                    return Err(YarnClassicLockError::Entry {
                        entry: keys.join(", "),
                        error,
                    });
                }
            };
        }

        Ok(lock)
    }
}

// Only the entries, as the other fields are comments.
impl<'de> Deserialize<'de> for YarnClassicLock {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(YarnClassicLockVisitor)
    }
}

// Duplicates are written after all other entries, so they're only kept when serialized to text,
// as values like `serde_json::Value` only have one of each key.
#[cfg(feature = "serialize")]
impl serde::Serialize for YarnClassicLock {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;

        let mut map =
            serializer.serialize_map(Some(self.entries.len() + self.duplicate_entries.len()))?;

        for (key, entry) in &self.entries {
            map.serialize_entry(key, entry)?;
        }

        for (key, entry) in &self.duplicate_entries {
            map.serialize_entry(key, entry)?;
        }

        map.end()
    }
}

struct YarnClassicLockVisitor;

impl<'de> Visitor<'de> for YarnClassicLockVisitor {
    type Value = YarnClassicLock;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a map of entries")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut lock = YarnClassicLock::default();

        while let Some((key, entry)) = map.next_entry()? {
            lock.insert(key, entry);
        }

        Ok(lock)
    }
}

// The comments before the first entry.
fn header_comments(value: &str) -> impl Iterator<Item = &str> {
    value
        .lines()
        .map(|line| line.trim())
        .take_while(|line| line.is_empty() || line.starts_with('#'))
        .filter_map(|line| line.strip_prefix('#'))
        .map(|line| line.trim_start())
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct YarnClassicEntry {
    // Only defined when it differs from the descriptor, like an alias or URL
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,

    // Not defined for local, URL, and Git dependencies that were written by Bun,
    // as it writes the same value as `resolved` instead of a version
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<PackageVersion>,

    // Only defined when it differs from the version, like a Git commit
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uid: Option<String>,

    // Typically a tarball URL with the SHA-1 as the hash. Not defined for folders,
    // but Bun always defines it
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved: Option<String>,

    // Yarn 1.10+
    #[serde(skip_serializing_if = "Option::is_none")]
    pub integrity: Option<String>,

    // Only defined when not `npm`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registry: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<DependenciesMap<VersionProtocol>>,

    // Bun only, for workspaces
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dev_dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional_dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub permissions: Option<BTreeMap<String, bool>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub prebuilt_variants: Option<BTreeMap<String, String>>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}
