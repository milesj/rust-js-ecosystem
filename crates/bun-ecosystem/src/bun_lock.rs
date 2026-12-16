use crate::FxIndexMap;
use nodejs_package_json::{DependenciesMap, OneOrMany, VersionProtocol};
use rustc_hash::FxHashMap;
use serde::de::value::MapAccessDeserializer;
use serde::de::{self, DeserializeOwned, IntoDeserializer, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

// The published types are incomplete, so these shapes are also based on what Bun
// reads and writes. Fields are declared in the order in which Bun writes them.
// https://bun.com/docs/pm/lockfile
// https://github.com/oven-sh/bun/blob/main/packages/bun-types/bun.d.ts
// https://github.com/oven-sh/bun/blob/main/src/install/lockfile/bun.lock.rs

pub type BinMap = FxIndexMap<String, PathBuf>;
pub type BunLockPackagesMap = FxIndexMap<String, BunLockPackage>;
pub type BunLockWorkspacesMap = FxIndexMap<String, BunLockWorkspace>;

// Skips a value that has an unexpected shape, instead of failing the whole lockfile.
fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;

    Ok(serde_json::from_value(value).unwrap_or_default())
}

// Supports all lockfile versions, as they only differ in a few places:
//
//  0 - Bun 1.1.39+, workspaces in `packages` also list their dependencies
//  1 - Bun 1.2+, workspaces in `packages` only have a resolution
//  2 - Bun 1.4+, same as 1, but Bun is stricter when validating it
//  3 - Bun 1.4+, same as 2, but `overrides` can be scoped
//
// Not for the `bun.lockb` format, which is binary.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct BunLock {
    pub lockfile_version: u32,

    // Bun 1.3.2+
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config_version: Option<u32>,

    // Keyed by the path relative from the root, in which the root is an empty string
    pub workspaces: BunLockWorkspacesMap,

    // An empty list is not the same as no list, as it disables Bun's default list
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trusted_dependencies: Option<Vec<String>>,

    // Keyed by `name@version`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patched_dependencies: Option<BTreeMap<String, PathBuf>>,

    // Keyed by `name`, or `name@range` when scoped
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overrides: Option<BTreeMap<String, OverrideField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog: Option<DependenciesMap<VersionProtocol>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalogs: Option<BTreeMap<String, DependenciesMap<VersionProtocol>>>,

    // Keyed by `name@version`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package_extensions: Option<BTreeMap<String, PackageExtensionField>>,

    // Keyed by where the package is installed, without the `node_modules` folders,
    // like `a` or `a/b`, and `a/@scope/b`
    #[serde(default)]
    pub packages: BunLockPackagesMap,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}

impl BunLock {
    pub fn from_value(value: serde_json::Value) -> Result<Self, serde_json::Error> {
        serde_json::from_value(value)
    }
}

impl FromStr for BunLock {
    type Err = serde_json::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        // Bun always writes trailing commas, and allows comments. These are replaced
        // with spaces, so that the line and column in errors are correct.
        let mut value = value.to_owned();

        json_strip_comments::strip(&mut value).map_err(de::Error::custom)?;

        serde_json::from_str(&value)
    }
}

// An entry in `workspaces`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct BunLockWorkspace {
    // Not defined for a root without a name
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,

    // Not defined for the root
    #[cfg(feature = "protocols")]
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<nodejs_package_json::Version>,

    // Not defined for the root
    #[cfg(not(feature = "protocols"))]
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub bin: Option<BinField>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub bin_dir: Option<PathBuf>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub dev_dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional_dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_dependencies: Option<DependenciesMap<VersionProtocol>>,

    // Names in `peer_dependencies` that are optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional_peers: Option<Vec<String>>,

    // Names in `optional_dependencies` that were not installed
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unresolved: Option<Vec<String>>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}

// An entry in `packages`, which is a list with items based on the resolution:
//
//  1.2.3                 - [name@resolution, registry, info, integrity]
//  git+, github:         - [name@resolution, info, tag, integrity?]
//  tarball path or URL   - [name@resolution, info, integrity?]
//  file:, link:, root:   - [name@resolution, info]
//  workspace:            - [name@resolution] or [name@resolution, info] in v0
#[derive(Clone, Debug, PartialEq)]
pub struct BunLockPackage {
    // Differs from the key when an alias. Empty for a root without a name
    pub name: String,

    pub resolution: VersionProtocol,

    // npm only - The tarball URL, or empty when from the default registry
    pub registry: Option<String>,

    pub info: Option<BunLockPackageInfo>,

    // git, github only - The commit, or `owner-repo-commit`
    pub tag: Option<String>,

    // Empty when an npm package does not have one
    pub integrity: Option<String>,
}

impl<'de> Deserialize<'de> for BunLockPackage {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_seq(BunLockPackageVisitor)
    }
}

#[cfg(feature = "serialize")]
impl serde::Serialize for BunLockPackage {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;

        let mut seq = serializer.serialize_seq(None)?;

        seq.serialize_element(&format!("{}@{}", self.name, self.resolution))?;

        if let Some(registry) = &self.registry {
            seq.serialize_element(registry)?;
        }

        if let Some(info) = &self.info {
            seq.serialize_element(info)?;
        }

        if let Some(tag) = &self.tag {
            seq.serialize_element(tag)?;
        }

        if let Some(integrity) = &self.integrity {
            seq.serialize_element(integrity)?;
        }

        seq.end()
    }
}

fn parse_resolution<E: de::Error>(value: &str) -> Result<VersionProtocol, E> {
    // Always a path when resolved, even for a folder that looks like a version, like `2024`
    #[cfg(feature = "protocols")]
    if let Some(path) = value.strip_prefix("workspace:") {
        return Ok(VersionProtocol::Workspace(
            nodejs_package_json::WorkspaceProtocol::File(path.into()),
        ));
    }

    VersionProtocol::deserialize(value.into_deserializer())
}

struct BunLockPackageVisitor;

impl<'de> Visitor<'de> for BunLockPackageVisitor {
    type Value = BunLockPackage;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a list that starts with `name@resolution`")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let Some(id) = seq.next_element::<String>()? else {
            return Err(de::Error::invalid_length(0, &self));
        };

        // Skip the first character, as it may be a scope's `@`,
        // while a root without a name is written as `@root:`
        let (name, resolution) = if id.starts_with("@root:") {
            ("", &id[1..])
        } else {
            id.char_indices()
                .skip(1)
                .find(|(_, ch)| *ch == '@')
                .map(|(index, _)| (&id[..index], &id[index + 1..]))
                .filter(|(_, resolution)| !resolution.is_empty())
                .ok_or_else(|| de::Error::invalid_value(de::Unexpected::Str(&id), &self))?
        };

        let has_tag = resolution.starts_with("git+") || resolution.starts_with("github:");

        let mut package = BunLockPackage {
            name: name.to_owned(),
            resolution: parse_resolution(resolution)?,
            registry: None,
            info: None,
            tag: None,
            integrity: None,
        };

        while let Some(item) = seq.next_element::<BunLockPackageItem>()? {
            match item {
                BunLockPackageItem::Info(info) => {
                    package.info = Some(*info);
                }
                BunLockPackageItem::String(value) => {
                    if package.info.is_none() {
                        package.registry = Some(value);
                    } else if has_tag && package.tag.is_none() {
                        package.tag = Some(value);
                    } else {
                        package.integrity = Some(value);
                    }
                }
            }
        }

        Ok(package)
    }
}

enum BunLockPackageItem {
    Info(Box<BunLockPackageInfo>),
    String(String),
}

impl<'de> Deserialize<'de> for BunLockPackageItem {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(BunLockPackageItemVisitor)
    }
}

// Instead of an untagged enum, so that errors in the info are preserved
struct BunLockPackageItemVisitor;

impl<'de> Visitor<'de> for BunLockPackageItemVisitor {
    type Value = BunLockPackageItem;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a string or an object")
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        self.visit_string(value.to_owned())
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
        Ok(BunLockPackageItem::String(value))
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        Deserialize::deserialize(MapAccessDeserializer::new(map)).map(BunLockPackageItem::Info)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct BunLockPackageInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<DependenciesMap<VersionProtocol>>,

    // Only for folders, and for workspaces in v0
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dev_dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional_dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_dependencies: Option<DependenciesMap<VersionProtocol>>,

    // Names in `peer_dependencies` that are optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional_peers: Option<Vec<String>>,

    // Names in `optional_dependencies` that were not installed
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unresolved: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub bundled: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub os: Option<OneOrMany<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu: Option<OneOrMany<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub libc: Option<OneOrMany<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_install_script: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub bin: Option<BinField>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub bin_dir: Option<PathBuf>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(untagged)]
pub enum BinField {
    Path(PathBuf),
    Map(BinMap),
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(untagged)]
pub enum OverrideField {
    // v3 - Keyed by `name` or `name@range` for dependencies of the package,
    // or `.` for the package itself. Before the version, as that accepts any value
    Scoped(DependenciesMap<VersionProtocol>),
    Version(VersionProtocol),
}

// The names of dependencies that were changed by `packageExtensions`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct PackageExtensionField {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_dependencies: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional_peers: Option<Vec<String>>,
}
