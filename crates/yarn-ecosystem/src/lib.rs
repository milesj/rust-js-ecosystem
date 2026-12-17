mod descriptor;
mod helpers;
mod yarn_lock;
mod yarn_lock_berry;
mod yarn_lock_classic;
mod yarn_lock_classic_parser;
mod yarn_lock_zpm;

pub use descriptor::*;
#[cfg(feature = "protocols")]
pub use nodejs_package_json::Version;
pub use nodejs_package_json::{
    DependenciesMap, DependencyMetaField, EnginesMap, OneOrMany, PeerDependencyMetaField,
    VersionProtocol, WorkspaceProtocol,
};
pub use yarn_lock::*;
pub use yarn_lock_berry::*;
pub use yarn_lock_classic::*;
pub use yarn_lock_classic_parser::YarnClassicLockError;
pub use yarn_lock_zpm::*;

use indexmap::IndexMap;
use rustc_hash::FxHasher;
use std::hash::BuildHasherDefault;

pub(crate) type FxIndexMap<K, V> = IndexMap<K, V, BuildHasherDefault<FxHasher>>;
