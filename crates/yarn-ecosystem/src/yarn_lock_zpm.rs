use crate::FxIndexMap;
use crate::descriptor::{YarnDescriptor, YarnLocator, YarnLockKey};
use crate::helpers::{lenient, strip_bom};
use crate::yarn_lock::{BinMap, YarnLockMetadata};
use nodejs_package_json::{
    DependenciesMap, EnginesMap, OneOrMany, PeerDependencyMetaField, VersionProtocol,
};
use rustc_hash::FxHashMap;
use serde::Deserialize;
use serde_json::{Error, Value};
use std::collections::BTreeMap;
use std::str::FromStr;

// There's no specification, so these shapes are based on what Yarn reads and writes.
// Fields are declared in the order in which Yarn writes them.
// https://github.com/yarnpkg/zpm/blob/main/packages/zpm/src/lockfile.rs
// https://github.com/yarnpkg/zpm/blob/main/packages/zpm/src/resolvers/mod.rs

pub type YarnZpmEntriesMap = FxIndexMap<YarnLockKey, YarnZpmEntry>;

// The lockfile for Yarn 6+, which is JSON:
//
//  9  - Yarn 6 RC 0 - 22
//  10 - Yarn 6 RC 23, workspaces are in `entries` instead of hashes
//  11 - Yarn 6 RC 24, workspaces are no longer stored, and added `bin`
//  12 - Same as 11, but checksums are different
//  13 - Same as 12, but packages in `islands` are specific to that island
//
// Versions 9 and 10 are not the same as those in `YarnBerryLock`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct YarnZpmLock {
    #[serde(rename = "__metadata")]
    pub metadata: YarnLockMetadata,

    // v9 only - Hashes of the dependencies in each workspace, keyed by name.
    // Is in `project` for later RCs
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspaces: Option<BTreeMap<String, String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<YarnZpmProject>,

    // Keyed by descriptors, like `name@npm:^1.2.3`
    #[serde(default)]
    pub entries: YarnZpmEntriesMap,

    // Workspaces that are resolved separately from all others, like for Python,
    // keyed by the name of the island
    #[serde(skip_serializing_if = "Option::is_none")]
    pub islands: Option<BTreeMap<String, YarnZpmEntriesMap>>,

    // v10+
    #[serde(rename = "__islandHashes", skip_serializing_if = "Option::is_none")]
    pub island_hashes: Option<BTreeMap<String, String>>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, Value>,
}

impl YarnZpmLock {
    pub fn from_value(value: Value) -> Result<Self, Error> {
        serde_json::from_value(value)
    }
}

impl FromStr for YarnZpmLock {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        serde_json::from_str(strip_bom(value))
    }
}

// The settings that affect how dependencies are resolved, and only those that are used.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct YarnZpmProject {
    // v9 only
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspaces: Option<BTreeMap<String, String>>,

    // Keyed by catalog name, in which `default` is for `catalog:`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalogs: Option<BTreeMap<String, DependenciesMap<VersionProtocol>>>,

    // The `resolutions` in the root `package.json`, in which a `-` removes the dependency
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependency_overrides: Option<FxIndexMap<String, VersionProtocol>>,

    // Keyed by `name@range`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package_extensions: Option<BTreeMap<String, YarnZpmPackageExtension>>,

    // v11+ - Keyed by profile name
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_profiles: Option<BTreeMap<String, YarnZpmWorkspaceProfile>>,

    // v11+ - The versions in `.node-version` and `.python-version`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engines: Option<EnginesMap>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, Value>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct YarnZpmPackageExtension {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_dependencies_meta: Option<DependenciesMap<PeerDependencyMetaField>>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct YarnZpmWorkspaceProfile {
    // Names of other profiles
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extends: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub dev_dependencies: Option<DependenciesMap<VersionProtocol>>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct YarnZpmEntry {
    // Of the archive in Yarn's cache, so is not the same as the integrity in a registry.
    // Always written, even when null
    pub checksum: Option<String>,

    pub resolution: YarnZpmResolution,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, Value>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct YarnZpmResolution {
    pub resolution: YarnLocator,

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
    pub requirements: Option<YarnZpmRequirements>,

    // Includes optional dependencies
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_dependencies: Option<DependenciesMap<VersionProtocol>>,

    // Names in `dependencies` that are optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional_dependencies: Option<Vec<String>>,

    // Names in `peer_dependencies` that are optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional_peer_dependencies: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub missing_peer_dependencies: Option<Vec<String>>,

    // Packages that this can be replaced with, based on their `requirements`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variants: Option<Vec<YarnDescriptor>>,

    // v11+
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bin: Option<BinMap>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, Value>,
}

// The platforms that a package can be installed on.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct YarnZpmRequirements {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu: Option<OneOrMany<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub os: Option<OneOrMany<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub libc: Option<OneOrMany<String>>,
}
