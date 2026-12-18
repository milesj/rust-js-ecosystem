#[cfg(feature = "protocols")]
mod range;

#[cfg(feature = "protocols")]
mod version;

#[cfg(feature = "protocols")]
mod workspace;

#[cfg(feature = "protocols")]
pub use version::*;

#[cfg(feature = "protocols")]
pub use workspace::*;

// The following are always available, so that other crates don't need their own feature checks,
// as `protocols` may also be enabled by another crate that depends on this one

#[cfg(feature = "protocols")]
pub type PackageVersion = version_spec::Version;

#[cfg(not(feature = "protocols"))]
pub type PackageVersion = String;

#[cfg(not(feature = "protocols"))]
pub type VersionProtocol = String;

#[cfg(not(feature = "protocols"))]
pub type WorkspaceProtocol = String;

// A workspace that was resolved to its path, like in a lockfile. Differs from parsing,
// as it's never a version, even for a folder that looks like one, like `2024`
#[cfg(feature = "protocols")]
pub fn resolved_workspace(path: &str) -> VersionProtocol {
    VersionProtocol::Workspace(WorkspaceProtocol::File(path.into()))
}

#[cfg(not(feature = "protocols"))]
pub fn resolved_workspace(path: &str) -> VersionProtocol {
    format!("workspace:{path}")
}
