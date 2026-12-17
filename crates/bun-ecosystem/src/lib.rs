mod bun_lock;

pub use bun_lock::*;
#[cfg(feature = "protocols")]
pub use nodejs_package_json::Version;
pub use nodejs_package_json::{
    BinField, BinMap, CatalogsMap, DependenciesMap, OneOrMany, PackageVersion, VersionProtocol,
    WorkspaceProtocol,
};
