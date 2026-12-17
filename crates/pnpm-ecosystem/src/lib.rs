mod helpers;
mod pnpm_lock_yaml;
mod pnpm_workspace_yaml;

#[cfg(feature = "protocols")]
pub use nodejs_package_json::Version;
pub use nodejs_package_json::{
    DependenciesMap, DependencyMetaField, EnginesMap, OneOrMany, PeerDependencyMetaField,
    VersionProtocol, WorkspaceProtocol,
};
pub use pnpm_lock_yaml::*;
pub use pnpm_workspace_yaml::*;

use indexmap::IndexMap;
use rustc_hash::FxHasher;
use std::hash::BuildHasherDefault;

pub(crate) type FxIndexMap<K, V> = IndexMap<K, V, BuildHasherDefault<FxHasher>>;
