use crate::FxIndexMap;
use nodejs_package_json::{
    DependenciesMap, EnginesMap, OneOrMany, PeerDependencyMetaField, VersionProtocol,
    WorkspacesField,
};
use rustc_hash::FxHashMap;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use std::path::PathBuf;
use std::str::FromStr;

// The documentation is incomplete, so these shapes are also based on what npm
// reads and writes. Fields are declared in the order in which npm writes them.
// https://docs.npmjs.com/cli/v11/configuring-npm/package-lock-json
// https://github.com/npm/cli/blob/latest/workspaces/arborist/lib/shrinkwrap.js

pub type BinMap = FxIndexMap<String, PathBuf>;
pub type PackageLockDependenciesMap = FxIndexMap<String, PackageLockDependency>;
pub type PackageLockPackagesMap = FxIndexMap<String, PackageLockPackage>;

// Most fields are copied as-is from the `package.json` of a third-party package,
// so a field that has an unexpected value or shape is skipped, instead of failing
// the whole lockfile.
fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;

    Ok(serde_json::from_value(value).unwrap_or_default())
}

// Supports all lockfile versions, as they only differ in which fields are present:
//
//  none - npm < 5 (`npm-shrinkwrap.json`), has `dependencies`
//     1 - npm 5-6, has `dependencies`
//     2 - npm 7-8, has `packages`, and `dependencies` for backwards compatibility
//     3 - npm 9+, has `packages`
//     4 - npm 12+, same as 3, but with patched or extended packages
//
// This shape is also used by `npm-shrinkwrap.json`, and the hidden
// `node_modules/.package-lock.json`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct PackageLockJson {
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub name: Option<String>,

    #[cfg(feature = "protocols")]
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<nodejs_package_json::Version>,

    #[cfg(not(feature = "protocols"))]
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub lockfile_version: Option<u32>,

    // v1
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub package_integrity: Option<String>,

    // v1
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub preserve_symlinks: Option<bool>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub requires: Option<bool>,

    // v2+ - Keyed by the path relative from the root, in which the root is an empty
    // string, like `node_modules/a/node_modules/b`, or `packages/c` for workspaces
    #[serde(skip_serializing_if = "Option::is_none")]
    pub packages: Option<PackageLockPackagesMap>,

    // v1, v2 - Keyed by package name
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<PackageLockDependenciesMap>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}

impl PackageLockJson {
    pub fn from_value(value: serde_json::Value) -> Result<Self, serde_json::Error> {
        serde_json::from_value(value)
    }
}

impl FromStr for PackageLockJson {
    type Err = serde_json::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        serde_json::from_str(value)
    }
}

// An entry in `packages`, for lockfile v2 and above.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct PackageLockPackage {
    // Only defined for the root, and when it differs from the path, like aliases
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub name: Option<String>,

    #[cfg(feature = "protocols")]
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<nodejs_package_json::Version>,

    #[cfg(not(feature = "protocols"))]
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<String>,

    // Registry URL, tarball URL, git URL with commit, or the target path of a link
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub resolved: Option<String>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub integrity: Option<String>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub bundle_dependencies: Option<BundleDependenciesField>,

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
    pub deprecated: Option<String>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub dev: Option<bool>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub dev_optional: Option<bool>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub extraneous: Option<bool>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub has_install_script: Option<bool>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub has_shrinkwrap: Option<bool>,

    // Only written by some releases of npm 11
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub ideally_inert: Option<bool>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub in_bundle: Option<bool>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub libc: Option<OneOrMany<String>>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub license: Option<OneOrMany<LicenseField>>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub link: Option<bool>,

    // v4 - Root only
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub npm_extension_hash: Option<String>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub optional: Option<bool>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub os: Option<OneOrMany<String>>,

    // v4 - Root only
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub package_extensions_hash: Option<String>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub peer: Option<bool>,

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
    pub dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub accept_dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub bin: Option<BinField>,

    // Root and workspaces only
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
    pub engines: Option<EnginesField>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub funding: Option<OneOrMany<FundingField>>,

    // v4
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub npm_extension_applied: Option<ExtensionAppliedField>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub optional_dependencies: Option<DependenciesMap<VersionProtocol>>,

    // v4
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub package_extensions_applied: Option<ExtensionAppliedField>,

    // v4
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub patched: Option<PatchedField>,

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

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}

// An entry in `dependencies`, for lockfile v2 and below.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct PackageLockDependency {
    // Not always a version, as this is the specifier for fetching the package,
    // like `npm:pkg@1.2.3`, `file:../path`, or a git/tarball URL
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<VersionProtocol>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub resolved: Option<String>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub integrity: Option<String>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub bundled: Option<bool>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub dev: Option<bool>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub dev_optional: Option<bool>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub extraneous: Option<bool>,

    // The specifier that was requested, primarily for git
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub from: Option<String>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub optional: Option<bool>,

    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub peer: Option<bool>,

    // What the package depends on, regardless of where it was installed
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub requires: Option<DependenciesMap<VersionProtocol>>,

    // What was installed in the `node_modules` of the package
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<PackageLockDependenciesMap>,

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
pub enum EnginesField {
    Map(EnginesMap),
    // Legacy format, like `["node >= 0.10"]`
    List(Vec<String>),
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(untagged)]
pub enum FundingField {
    String(String),
    Config {
        #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
        type_of: Option<String>,

        #[serde(skip_serializing_if = "Option::is_none")]
        url: Option<String>,
    },
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(untagged)]
pub enum LicenseField {
    String(String),
    Config {
        #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
        type_of: Option<String>,

        #[serde(skip_serializing_if = "Option::is_none")]
        url: Option<String>,
    },
}

// The names of dependencies that were changed by `packageExtensions`
// or a `.npm-extension` file.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct ExtensionAppliedField {
    // `.npm-extension` only
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extension_point: Option<String>,

    // `packageExtensions` only
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional_dependencies: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_dependencies: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_dependencies_meta: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
pub struct PatchedField {
    pub integrity: String,
    pub path: PathBuf,
}
