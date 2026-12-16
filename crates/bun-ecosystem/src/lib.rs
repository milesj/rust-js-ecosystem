mod bun_lock;

pub use bun_lock::*;
#[cfg(feature = "protocols")]
pub use nodejs_package_json::Version;
pub use nodejs_package_json::{DependenciesMap, OneOrMany, VersionProtocol, WorkspaceProtocol};

use indexmap::IndexMap;
use rustc_hash::FxHasher;
use std::hash::BuildHasherDefault;

pub(crate) type FxIndexMap<K, V> = IndexMap<K, V, BuildHasherDefault<FxHasher>>;
