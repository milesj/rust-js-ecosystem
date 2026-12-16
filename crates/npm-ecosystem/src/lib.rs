mod package_lock_json;

#[cfg(feature = "protocols")]
pub use nodejs_package_json::Version;
pub use nodejs_package_json::{
    DependenciesMap, EnginesMap, OneOrMany, PeerDependencyMetaField, VersionProtocol,
    WorkspacesField,
};
pub use package_lock_json::*;

use indexmap::IndexMap;
use rustc_hash::FxHasher;
use std::hash::BuildHasherDefault;

pub(crate) type FxIndexMap<K, V> = IndexMap<K, V, BuildHasherDefault<FxHasher>>;
