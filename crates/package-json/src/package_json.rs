use crate::import_export::*;
use crate::protocols::{PackageVersion, VersionProtocol};
use js_ecosystem::{FxIndexMap, lenient};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;
use std::path::PathBuf;

// Note: We only support fields that we actually need and
// are useful. Everything else can be accessed with `other_fields`.
//
// Why not support all fields? Because it's unsafe. There are
// far too many packages out there, many with invalid fields,
// values, or types, that would fail the serde process.

pub type BinMap = FxIndexMap<String, PathBuf>;
pub type CatalogsMap = BTreeMap<String, DependenciesMap<VersionProtocol>>;
pub type DependenciesMap<T> = BTreeMap<String, T>;
pub type EnginesMap = FxIndexMap<String, VersionProtocol>;
pub type ScriptsMap = FxIndexMap<String, String>;

// Same as `lenient`, but `null` is a valid value for exports, so is kept.
fn lenient_exports<'de, D>(deserializer: D) -> Result<Option<ImportExportField>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;

    Ok(serde_json::from_value(value).ok())
}

// A field that has an unexpected value or shape is skipped, instead of failing
// the whole `package.json`, as package managers ignore most fields they don't use.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct PackageJson {
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub name: Option<String>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<PackageVersion>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none",
        rename = "type"
    )]
    pub type_of: Option<String>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub scripts: Option<ScriptsMap>,

    // Entry points
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub main: Option<PathBuf>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub module: Option<PathBuf>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub browser: Option<BrowserField>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub imports: Option<ImportExportMap>,

    #[serde(
        default,
        deserialize_with = "lenient_exports",
        skip_serializing_if = "Option::is_none"
    )]
    pub exports: Option<ImportExportField>,

    // Dependencies
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub dependencies_meta: Option<DependenciesMap<DependencyMetaField>>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub dev_dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub peer_dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub peer_dependencies_meta: Option<DependenciesMap<PeerDependencyMetaField>>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub bundle_dependencies: Option<Vec<String>>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub optional_dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub resolutions: Option<DependenciesMap<VersionProtocol>>,

    // Constraints
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub dev_engines: Option<DevEnginesField>,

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
    pub package_manager: Option<String>,

    // Workspaces
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub workspaces: Option<WorkspacesField>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub catalog: Option<DependenciesMap<VersionProtocol>>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub catalogs: Option<CatalogsMap>,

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
pub enum BundleDependenciesField {
    All(bool),
    List(Vec<String>),
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(untagged)]
pub enum BrowserField {
    String(String),
    Map(FxHashMap<PathBuf, serde_json::Value>),
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct DependencyMetaField {
    // pnpm - https://pnpm.io/package_json#dependenciesmeta
    #[serde(skip_serializing_if = "Option::is_none")]
    pub injected: Option<bool>,

    // yarn - https://yarnpkg.com/configuration/manifest#dependenciesMeta
    #[serde(skip_serializing_if = "Option::is_none")]
    pub built: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub unplugged: Option<bool>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct PeerDependencyMetaField {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(untagged, rename_all = "camelCase")]
pub enum WorkspacesField {
    Globs(Vec<String>),
    Config {
        #[serde(skip_serializing_if = "Option::is_none")]
        catalog: Option<DependenciesMap<VersionProtocol>>,

        #[serde(skip_serializing_if = "Option::is_none")]
        catalogs: Option<CatalogsMap>,

        #[serde(default)]
        packages: Vec<String>,

        #[serde(skip_serializing_if = "Option::is_none")]
        nohoist: Option<Vec<String>>,
    },
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(untagged)]
pub enum OneOrMany<T> {
    One(T),
    Many(Vec<T>),
}

impl<T> OneOrMany<T> {
    pub fn list(&self) -> Vec<&T> {
        match self {
            Self::One(inner) => vec![inner],
            Self::Many(inner) => Vec::from_iter(inner),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct DevEngineField {
    pub name: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_fail: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<VersionProtocol>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct DevEnginesField {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu: Option<OneOrMany<DevEngineField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub libc: Option<OneOrMany<DevEngineField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub os: Option<OneOrMany<DevEngineField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub package_manager: Option<OneOrMany<DevEngineField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<OneOrMany<DevEngineField>>,
}
