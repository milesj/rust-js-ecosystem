use crate::FxIndexMap;
use crate::helpers::*;
use nodejs_package_json::{DependenciesMap, PeerDependencyMetaField, VersionProtocol};
use rustc_hash::FxHashMap;
use serde::de::value::{MapAccessDeserializer, SeqAccessDeserializer};
use serde::de::{MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_norway::{Error, Value};
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

// https://pnpm.io/pnpm-workspace_yaml
// https://pnpm.io/settings

pub type CatalogsMap = BTreeMap<String, DependenciesMap<VersionProtocol>>;
pub type OverridesMap = FxIndexMap<String, VersionProtocol>;
pub type RegistriesMap = FxIndexMap<String, RegistryField>;

fn catalogs<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<CatalogsMap>, D::Error> {
    Option::<BTreeMap<String, SpecifiersMap>>::deserialize(deserializer)?
        .map(|catalogs| {
            catalogs
                .into_iter()
                .map(|(name, catalog)| into_specifiers(catalog).map(|catalog| (name, catalog)))
                .collect()
        })
        .transpose()
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct PnpmWorkspaceYaml {
    // Globs, in which the root is always included
    #[serde(skip_serializing_if = "Option::is_none")]
    pub packages: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub package_configs: Option<PackageConfigsField>,

    // Keyed by `name` or `name@range`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package_extensions: Option<BTreeMap<String, PackageExtensionField>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub overrides: Option<OverridesField>,

    // Keyed by URL, or by scope (and `default`) in the older format
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registries: Option<RegistriesMap>,

    // The default catalog, for `catalog:`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog: Option<CatalogField>,

    // Keyed by name, for `catalog:<name>`
    #[serde(
        default,
        deserialize_with = "catalogs",
        skip_serializing_if = "Option::is_none"
    )]
    pub catalogs: Option<CatalogsMap>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}

impl PnpmWorkspaceYaml {
    pub fn from_value(value: Value) -> Result<Self, Error> {
        // Versions that are numbers can only be read as strings from the source
        Self::parse(&serde_norway::to_string(&value)?)
    }

    fn parse(value: &str) -> Result<Self, Error> {
        // An empty file is allowed
        Ok(serde_norway::from_str::<Option<Self>>(value)?.unwrap_or_default())
    }
}

impl FromStr for PnpmWorkspaceYaml {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let value = strip_bom(value);

        // Merge keys are only supported by values
        if value.contains("<<") {
            let mut value = serde_norway::from_str::<Value>(value)?;
            value.apply_merge()?;

            return Self::from_value(value);
        }

        Self::parse(value)
    }
}

// https://pnpm.io/settings#catalog
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[cfg_attr(feature = "serialize", serde(untagged))]
pub enum CatalogField {
    Config(CatalogConfig),
    Map(DependenciesMap<VersionProtocol>),
}

impl CatalogField {
    pub fn entries(&self) -> &DependenciesMap<VersionProtocol> {
        match self {
            Self::Config(config) => &config.entries,
            Self::Map(map) => map,
        }
    }
}

impl<'de> Deserialize<'de> for CatalogField {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let field = NestedSpecifiers::deserialize(deserializer, "entries")?;
        let entries = into_specifiers(field.specifiers)?;

        Ok(match field.options {
            Some(mut options) => Self::Config(CatalogConfig {
                entries,
                mode: options.swap_remove("mode"),
                default_save_target: options.swap_remove("defaultSaveTarget"),
                unused: options.swap_remove("unused"),
            }),
            None => Self::Map(entries),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[cfg_attr(feature = "serialize", serde(rename_all = "camelCase"))]
pub struct CatalogConfig {
    pub entries: DependenciesMap<VersionProtocol>,

    // Either `manual`, `strict`, or `prefer`
    #[cfg_attr(feature = "serialize", serde(skip_serializing_if = "Option::is_none"))]
    pub mode: Option<String>,

    // The name of a catalog
    #[cfg_attr(feature = "serialize", serde(skip_serializing_if = "Option::is_none"))]
    pub default_save_target: Option<String>,

    // Either `ignore` or `prune`
    #[cfg_attr(feature = "serialize", serde(skip_serializing_if = "Option::is_none"))]
    pub unused: Option<String>,
}

// https://pnpm.io/settings#overrides
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[cfg_attr(feature = "serialize", serde(untagged))]
pub enum OverridesField {
    Config(OverridesConfig),
    Map(OverridesMap),
}

impl OverridesField {
    // Keyed by a selector, like `name`, `name@range`, or `parent>name`. The value may also be
    // `-` to remove the dependency, or `$name` to use the same version as the root.
    pub fn rules(&self) -> &OverridesMap {
        match self {
            Self::Config(config) => &config.rules,
            Self::Map(map) => map,
        }
    }
}

impl<'de> Deserialize<'de> for OverridesField {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let field = NestedSpecifiers::deserialize(deserializer, "rules")?;
        let rules = into_specifiers(field.specifiers)?;

        Ok(match field.options {
            Some(mut options) => Self::Config(OverridesConfig {
                rules,
                unused: options.swap_remove("unused"),
            }),
            None => Self::Map(rules),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[cfg_attr(feature = "serialize", serde(rename_all = "camelCase"))]
pub struct OverridesConfig {
    pub rules: OverridesMap,

    // Either `warn` or `ignore`
    #[cfg_attr(feature = "serialize", serde(skip_serializing_if = "Option::is_none"))]
    pub unused: Option<String>,
}

// https://pnpm.io/settings#packageconfigs
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[cfg_attr(feature = "serialize", serde(untagged))]
pub enum PackageConfigsField {
    List(Vec<PackageConfig>),
    // Keyed by package name
    Map(FxIndexMap<String, PackageConfig>),
}

impl<'de> Deserialize<'de> for PackageConfigsField {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(PackageConfigsVisitor)
    }
}

struct PackageConfigsVisitor;

impl<'de> Visitor<'de> for PackageConfigsVisitor {
    type Value = PackageConfigsField;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a list or a map of package configs")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
        Deserialize::deserialize(SeqAccessDeserializer::new(seq)).map(PackageConfigsField::List)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        Deserialize::deserialize(MapAccessDeserializer::new(map)).map(PackageConfigsField::Map)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct PackageConfig {
    // Package names, and only defined when in a list
    #[serde(rename = "match", skip_serializing_if = "Option::is_none")]
    pub match_packages: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub hoist: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub modules_dir: Option<PathBuf>,

    #[serde(
        default,
        deserialize_with = "specifiers",
        skip_serializing_if = "Option::is_none"
    )]
    pub overrides: Option<OverridesMap>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_exact: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_prefix: Option<String>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}

// https://pnpm.io/settings#packageextensions
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct PackageExtensionField {
    #[serde(
        default,
        deserialize_with = "specifiers",
        skip_serializing_if = "Option::is_none"
    )]
    pub dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(
        default,
        deserialize_with = "specifiers",
        skip_serializing_if = "Option::is_none"
    )]
    pub optional_dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(
        default,
        deserialize_with = "specifiers",
        skip_serializing_if = "Option::is_none"
    )]
    pub peer_dependencies: Option<DependenciesMap<VersionProtocol>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_dependencies_meta: Option<DependenciesMap<PeerDependencyMetaField>>,
}

// https://pnpm.io/registries
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(from = "StringOrMap<RegistryConfig>", untagged)]
pub enum RegistryField {
    Config(RegistryConfig),
    // When keyed by scope
    Url(String),
}

impl From<StringOrMap<RegistryConfig>> for RegistryField {
    fn from(value: StringOrMap<RegistryConfig>) -> Self {
        match value {
            StringOrMap::String(url) => Self::Url(url),
            StringOrMap::Map(config) => Self::Config(config),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[cfg_attr(feature = "serialize", derive(serde::Serialize))]
#[serde(rename_all = "camelCase")]
pub struct RegistryConfig {
    // Either `npm`, `cargo`, or `pypi`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ecosystem: Option<String>,

    // Either `npm`, `artifactory`, or `pnpr`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_type: Option<String>,

    // For `<prefix>:` versions
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,

    // In which `@` is for packages without a scope
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scopes: Option<Vec<String>>,

    // Python only - Names or prefixes
    #[serde(skip_serializing_if = "Option::is_none")]
    pub packages: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub supports_time_field: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub network_concurrency: Option<usize>,

    // For all other fields we don't want to explicitly support,
    // but consumers may want to access for some reason
    #[serde(flatten)]
    pub other_fields: FxHashMap<String, serde_json::Value>,
}
