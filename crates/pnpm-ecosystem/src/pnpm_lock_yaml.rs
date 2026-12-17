use crate::FxIndexMap;
use crate::helpers::{StringOrMap, lenient, strip_bom};
use nodejs_package_json::{
    DependenciesMap, DependencyMetaField, EnginesMap, OneOrMany, PeerDependencyMetaField,
    VersionProtocol,
};
use rustc_hash::FxHashMap;
use serde::de::{self, DeserializeOwned, IntoDeserializer, Visitor};
use serde::{Deserialize, Deserializer};
use serde_norway::{Error, Value};
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

// The published types are incomplete, so these shapes are also based on what pnpm
// reads and writes. Fields are declared in the order in which pnpm writes them.
// https://pnpm.io/lockfile
// https://pnpm.io/lockfile-format
// https://github.com/pnpm/pnpm/tree/main/pnpm/crates/lockfile

pub type BinMap = FxIndexMap<String, PathBuf>;
pub type PnpmLockCatalogsMap = BTreeMap<String, DependenciesMap<PnpmLockSpecifierField>>;
pub type PnpmLockImportersMap = FxIndexMap<String, PnpmLockImporter>;
pub type PnpmLockOverridesMap = FxIndexMap<String, VersionProtocol>;
pub type PnpmLockPackagesMap = FxIndexMap<String, PnpmLockPackage>;
pub type PnpmLockPatchedDependenciesMap = BTreeMap<String, PatchedDependencyField>;
pub type PnpmLockSnapshotsMap = FxIndexMap<String, PnpmLockSnapshot>;

// Supports all lockfile versions, as each is mostly the same data in another place:
//
//  5.0 - 5.4  - pnpm 3 - 7, versions and specifiers are in separate maps
//  6.0 - 6.1  - pnpm 8, versions and specifiers are in the same map
//  7.0 - 9.0  - pnpm 9 - 12, dependencies of `packages` are in `snapshots`
//  13.0       - pnpm 13, `importers` is now `projects`, the root fields are in `settings`,
//               `snapshots` are in `packages`, and values that can be inferred are omitted.
//               Written as JSON with trailing commas, which is also valid YAML
//
// Also supports `nub.lock`, which is the same as v9.0, besides a few differences
// (an alias is keyed by its own name, and the package it's for is in `aliasOf`).
//
// Not for the `shrinkwrap.yaml` format, which is from before pnpm 3.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct PnpmLockYaml {
    // pnpm 11+ - The first document when the file has 2, which is for `configDependencies`
    // and the pnpm version itself. Only defined when parsing from a string
    #[serde(skip)]
    pub env_lockfile: Option<Box<PnpmLockYaml>>,

    pub lockfile_version: LockfileVersionField,

    // v6+
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<PnpmLockSettings>,

    // v9 - Keyed by catalog name, then by package name
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalogs: Option<PnpmLockCatalogsMap>,

    // v5-7 only
    #[serde(skip_serializing_if = "Option::is_none")]
    pub never_built_dependencies: Option<Vec<String>>,

    // v5-7 only
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_built_dependencies: Option<Vec<String>>,

    // Keyed by a selector, like `name`, `name@range`, or `parent>name`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overrides: Option<PnpmLockOverridesMap>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub package_extensions_checksum: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub pnpmfile_checksum: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub ignored_optional_dependencies: Option<Vec<String>>,

    // Keyed by `name`, `name@version`, or `name@range`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patched_dependencies: Option<PnpmLockPatchedDependenciesMap>,

    // v5-6 only - When not a workspace, the fields of the root importer are on the lockfile
    #[serde(skip_serializing_if = "Option::is_none")]
    pub specifiers: Option<DependenciesMap<VersionProtocol>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<DependenciesMap<PnpmLockDependencyField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional_dependencies: Option<DependenciesMap<PnpmLockDependencyField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub dev_dependencies: Option<DependenciesMap<PnpmLockDependencyField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies_meta: Option<DependenciesMap<DependencyMetaField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub publish_directory: Option<PathBuf>,

    // Keyed by the path relative from the root, in which the root is `.`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub importers: Option<PnpmLockImportersMap>,

    // v13+ - Same as `importers`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub projects: Option<PnpmLockImportersMap>,

    // Keyed by name and version, or by name and where it's from when not from a registry.
    // The peers and patch that it was resolved with are a suffix, which are in `snapshots` in v9
    //
    //  v5  - `/name/1.2.3`, `/name/1.2.3_react@18.0.0`, `file:path`, `github.com/owner/repo/commit`
    //  v6  - `/name@1.2.3`, `/name@1.2.3(react@18.0.0)`
    //  v9+ - `name@1.2.3`, `name@file:path`, `name@https://...`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub packages: Option<PnpmLockPackagesMap>,

    // v7-9 - Keyed by the same as `packages`, with the suffix
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshots: Option<PnpmLockSnapshotsMap>,

    // Keyed by the same as `packages`, with a date as the value
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<BTreeMap<String, String>>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}

impl PnpmLockYaml {
    pub fn from_value(value: Value) -> Result<Self, Error> {
        serde_norway::from_value(value)
    }

    // Whether this is the document for `configDependencies` and the pnpm version
    fn is_env(&self) -> bool {
        self.importers
            .iter()
            .chain(&self.projects)
            .flat_map(|importers| importers.values())
            .any(|importer| {
                importer.config_dependencies.is_some()
                    || importer.package_manager_dependencies.is_some()
            })
    }
}

impl FromStr for PnpmLockYaml {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mut documents = vec![];

        for document in serde_norway::Deserializer::from_str(strip_bom(value)) {
            // Empty when there's nothing after a `---`
            documents.extend(Option::<Self>::deserialize(document)?);
        }

        if documents.len() > 2 {
            return Err(de::Error::custom(format!(
                "expected at most 2 documents, found {}",
                documents.len()
            )));
        }

        let Some(lock) = documents.pop() else {
            return Err(de::Error::missing_field("lockfileVersion"));
        };

        // pnpm hasn't installed anything yet
        if documents.is_empty() && lock.is_env() {
            return Ok(Self {
                lockfile_version: lock.lockfile_version.clone(),
                env_lockfile: Some(Box::new(lock)),
                ..Default::default()
            });
        }

        Ok(Self {
            env_lockfile: documents.pop().map(Box::new),
            ..lock
        })
    }
}

// v5 is a number, while all others are a string.
#[derive(Clone, Debug, PartialEq)]
pub enum LockfileVersionField {
    Number(f64),
    String(String),
}

impl Default for LockfileVersionField {
    fn default() -> Self {
        Self::String("9.0".into())
    }
}

impl fmt::Display for LockfileVersionField {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            // `5` was written for `5.0`
            Self::Number(value) => write!(f, "{value:.1}"),
            Self::String(value) => write!(f, "{value}"),
        }
    }
}

impl<'de> Deserialize<'de> for LockfileVersionField {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(LockfileVersionVisitor)
    }
}

#[cfg(feature = "serialize")]
impl serde::Serialize for LockfileVersionField {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Number(value) if value.fract() == 0.0 => serializer.serialize_u64(*value as u64),
            Self::Number(value) => serializer.serialize_f64(*value),
            Self::String(value) => serializer.serialize_str(value),
        }
    }
}

struct LockfileVersionVisitor;

impl Visitor<'_> for LockfileVersionVisitor {
    type Value = LockfileVersionField;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a number or a string")
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
        Ok(LockfileVersionField::Number(value))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
        self.visit_f64(value as f64)
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        Ok(LockfileVersionField::String(value.to_owned()))
    }
}

// The pnpm settings that the lockfile was created with, as changing them invalidates it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct PnpmLockSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_install_peers: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub dedupe_peers: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclude_links_from_lockfile: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub inject_workspace_packages: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub peers_suffix_max_length: Option<u32>,

    // In v13, the following fields from the lockfile are in settings
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalogs: Option<PnpmLockCatalogsMap>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub overrides: Option<PnpmLockOverridesMap>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub package_extensions_checksum: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub pnpmfile_checksum: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub ignored_optional_dependencies: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub patched_dependencies: Option<PnpmLockPatchedDependenciesMap>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}

// An entry in `patchedDependencies`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(from = "StringOrMap<PatchedDependency>", untagged)]
pub enum PatchedDependencyField {
    // pnpm 7 - 10, and nub
    Config(PatchedDependency),
    Hash(String),
}

impl From<StringOrMap<PatchedDependency>> for PatchedDependencyField {
    fn from(value: StringOrMap<PatchedDependency>) -> Self {
        match value {
            StringOrMap::String(hash) => Self::Hash(hash),
            StringOrMap::Map(config) => Self::Config(config),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
pub struct PatchedDependency {
    pub hash: String,
    pub path: PathBuf,
}

// An entry in `importers`, or `projects` in v13.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct PnpmLockImporter {
    // v13+ - Only defined when linked to by another project
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,

    // Only defined in `env_lockfile`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config_dependencies: Option<DependenciesMap<PnpmLockDependencyField>>,

    // Only defined in `env_lockfile`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package_manager_dependencies: Option<DependenciesMap<PnpmLockDependencyField>>,

    // v5 only
    #[serde(skip_serializing_if = "Option::is_none")]
    pub specifiers: Option<DependenciesMap<VersionProtocol>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<DependenciesMap<PnpmLockDependencyField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional_dependencies: Option<DependenciesMap<PnpmLockDependencyField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub dev_dependencies: Option<DependenciesMap<PnpmLockDependencyField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies_meta: Option<DependenciesMap<DependencyMetaField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub publish_directory: Option<PathBuf>,

    // Only defined when false
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link_directory: Option<bool>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}

// A dependency of an importer, package, or snapshot. The string is the resolved version,
// except for importers in v13, where it's the specifier that the version is inferred from.
//
// The version is either:
//
//  1.2.3, 1.2.3(react@18.0.0)        - The version in `packages` with the same name
//  name@1.2.3, /name@1.2.3           - The key in `packages`, when the name is different
//  link:../path                      - Relative to the importer, and not in `packages`
//  file:path, https://, github.com/  - Not from a registry
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(from = "StringOrMap<PnpmLockDependency>", untagged)]
pub enum PnpmLockDependencyField {
    // v6+ for importers, and v13+ for all others
    Config(Box<PnpmLockDependency>),
    Version(String),
}

impl From<StringOrMap<PnpmLockDependency>> for PnpmLockDependencyField {
    fn from(value: StringOrMap<PnpmLockDependency>) -> Self {
        match value {
            StringOrMap::String(version) => Self::Version(version),
            StringOrMap::Map(config) => Self::Config(Box::new(config)),
        }
    }
}

// A catalog or peer dependency, where the string is the specifier.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(try_from = "StringOrMap<PnpmLockDependency>", untagged)]
pub enum PnpmLockSpecifierField {
    // v9+ for catalogs, and v13+ for peers
    Config(Box<PnpmLockDependency>),
    Specifier(VersionProtocol),
}

impl TryFrom<StringOrMap<PnpmLockDependency>> for PnpmLockSpecifierField {
    type Error = de::value::Error;

    fn try_from(value: StringOrMap<PnpmLockDependency>) -> Result<Self, Self::Error> {
        Ok(match value {
            StringOrMap::String(specifier) => {
                Self::Specifier(VersionProtocol::deserialize(specifier.into_deserializer())?)
            }
            StringOrMap::Map(config) => Self::Config(Box::new(config)),
        })
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct PnpmLockDependency {
    // The version or range in `package.json`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub specifier: Option<VersionProtocol>,

    // Always defined before v13
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,

    // v13+ - Peers of the version, when there's multiple snapshots of it
    #[serde(skip_serializing_if = "Option::is_none")]
    pub with: Option<DependenciesMap<PnpmLockDependencyField>>,

    // v13+
    #[serde(skip_serializing_if = "Option::is_none")]
    pub injected: Option<bool>,

    // v13+
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional: Option<bool>,

    // v13+
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<bool>,

    // v13+ - Whether a peer of a dependency, and not of the package itself
    #[serde(skip_serializing_if = "Option::is_none")]
    pub below: Option<bool>,
}

// An entry in `packages`. Some fields are copied from the `package.json` of the package as-is,
// so are skipped when they have an unexpected shape, like `libc: [null]`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct PnpmLockPackage {
    // Not defined in v13 when from a registry or a folder
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolution: Option<ResolutionField>,

    // v13+ - Is in `resolution` for all others
    #[serde(skip_serializing_if = "Option::is_none")]
    pub integrity: Option<String>,

    // v13+ - Is in `resolution` for all others
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,

    // Only defined when not in the key
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,

    // Only defined when not in the key
    #[cfg(feature = "protocols")]
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<nodejs_package_json::Version>,

    // Only defined when not in the key
    #[cfg(not(feature = "protocols"))]
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<String>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub engines: Option<EnginesMap>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub cpu: Option<OneOrMany<String>>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub os: Option<OneOrMany<String>>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub libc: Option<OneOrMany<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub deprecated: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_bin: Option<bool>,

    // Whether a git dependency that has to be built
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prepare: Option<bool>,

    // v5-6 only
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requires_build: Option<bool>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub bundled_dependencies: Option<BundledDependenciesField>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_dependencies: Option<DependenciesMap<PnpmLockSpecifierField>>,

    // Is in `peer_dependencies` in v13
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_dependencies_meta: Option<DependenciesMap<PeerDependencyMetaField>>,

    // The following fields are in `snapshots` in v7-9
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<DependenciesMap<PnpmLockDependencyField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional_dependencies: Option<DependenciesMap<PnpmLockDependencyField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub transitive_peer_dependencies: Option<Vec<String>>,

    // v5-6 only
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dev: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub patched: Option<bool>,

    // v13+
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unbound_peer_dependencies: Option<Vec<String>>,

    // v13+ - Only defined when resolved with different peers
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshots: Option<Vec<PnpmLockSnapshot>>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}

// An entry in `snapshots`, which is a package that was resolved with specific peers.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct PnpmLockSnapshot {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<DependenciesMap<PnpmLockDependencyField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional_dependencies: Option<DependenciesMap<PnpmLockDependencyField>>,

    // v13+
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_dependencies: Option<DependenciesMap<PnpmLockSpecifierField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub transitive_peer_dependencies: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub patched: Option<bool>,

    // v13+
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unbound_peer_dependencies: Option<Vec<String>>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(untagged)]
pub enum BundledDependenciesField {
    All(bool),
    List(Vec<String>),
}

// Where a package is from, which is determined by the `type` field.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[cfg_attr(feature = "serialize", serde(untagged))]
pub enum ResolutionField {
    Binary(BinaryResolution),
    Directory(DirectoryResolution),
    Git(GitResolution),
    // No type
    Tarball(TarballResolution),
    Variations(VariationsResolution),
    // All other types, like `crate`, or from a custom resolver in a pnpmfile
    Custom(CustomResolution),
}

impl<'de> Deserialize<'de> for ResolutionField {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut fields = serde_json::Map::deserialize(deserializer)?;

        let Some(type_of) = fields.remove("type") else {
            return resolution(fields).map(Self::Tarball);
        };

        match type_of.as_str().unwrap_or_default() {
            "binary" => resolution(fields).map(Self::Binary),
            "directory" => resolution(fields).map(Self::Directory),
            "git" => resolution(fields).map(Self::Git),
            "variations" => resolution(fields).map(Self::Variations),
            custom => Ok(Self::Custom(CustomResolution {
                type_of: custom.to_owned(),
                fields,
            })),
        }
    }
}

fn resolution<T: DeserializeOwned, E: de::Error>(
    fields: serde_json::Map<String, serde_json::Value>,
) -> Result<T, E> {
    serde_json::from_value(fields.into()).map_err(de::Error::custom)
}

// A binary that is not from a registry, like a Node.js runtime.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[cfg_attr(feature = "serialize", serde(tag = "type", rename = "binary"))]
pub struct BinaryResolution {
    pub url: String,

    // Not defined in v13, as it's a sibling of the resolution
    #[serde(skip_serializing_if = "Option::is_none")]
    pub integrity: Option<String>,

    pub bin: BinField,

    // Like `zip`, `tarball`, or `file`
    pub archive: String,

    // The folder in the archive to extract
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefix: Option<PathBuf>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(untagged)]
pub enum BinField {
    Path(PathBuf),
    Map(BinMap),
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
pub struct CustomResolution {
    #[cfg_attr(feature = "serialize", serde(rename = "type"))]
    pub type_of: String,

    #[cfg_attr(feature = "serialize", serde(flatten))]
    pub fields: serde_json::Map<String, serde_json::Value>,
}

// A package in the repository, which is also used when injected.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[cfg_attr(feature = "serialize", serde(tag = "type", rename = "directory"))]
pub struct DirectoryResolution {
    pub directory: PathBuf,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[cfg_attr(feature = "serialize", serde(tag = "type", rename = "git"))]
#[serde(rename_all = "camelCase")]
pub struct GitResolution {
    pub repo: String,

    pub commit: String,

    // Nub only, as pnpm only defines this for tarballs
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_hosted: Option<bool>,

    // The folder in the repository
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub integrity: Option<String>,
}

// A package from a registry, unless the tarball is from elsewhere.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct TarballResolution {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub integrity: Option<String>,

    // Only defined when it can't be inferred from the registry,
    // which is a URL, or a local file when it starts with `file:`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tarball: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_hosted: Option<bool>,

    // The folder in the repository
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,

    // v5 only
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registry: Option<String>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}

// A package with a different resolution for each platform.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[cfg_attr(feature = "serialize", serde(tag = "type", rename = "variations"))]
pub struct VariationsResolution {
    pub variants: Vec<ResolutionVariant>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
pub struct ResolutionVariant {
    pub resolution: ResolutionField,

    // v13+ - Is in `resolution` for all others
    #[serde(skip_serializing_if = "Option::is_none")]
    pub integrity: Option<String>,

    pub targets: Vec<ResolutionTarget>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
pub struct ResolutionTarget {
    pub os: String,

    pub cpu: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub libc: Option<String>,
}
