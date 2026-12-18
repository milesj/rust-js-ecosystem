pub mod bun;
pub mod npm;
pub mod pnpm;
pub mod yarn;

use rustc_hash::FxHashMap;

#[derive(Clone, Copy, PartialEq)]
pub enum PackageManager {
    Bun,
    Npm,
    Pnpm,
    Yarn,       // v2+
    YarnLegacy, // v1
}

// A package in a lockfile, including workspaces for npm, Yarn, and Bun, but not the root for
// npm and Bun. There may be many for the same package, as each version is its own dependency,
// and so is each copy for npm, and each set of peers for pnpm.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LockfileDependency {
    // The actual name, even when installed as an alias
    pub name: String,

    // Not defined when unknown, like for a workspace without a version, or a git repository
    // when the lockfile only has its URL
    pub version: Option<String>,

    // The commit when a git repository for pnpm, and the checksum of Yarn's cache for v2+
    pub integrity: Option<String>,

    // Includes optional dependencies, and development dependencies for workspaces.
    // The value is the range that was requested, but for pnpm it's what it was resolved to
    pub dependencies: FxHashMap<String, String>,
}

// Lockfiles may have where a package is from instead of a version, like a URL or path.
pub(crate) fn parse_version(value: impl ToString) -> Option<String> {
    let value = value.to_string();

    (value.starts_with(|ch: char| ch.is_ascii_digit()) && !value.contains([':', '/']))
        .then_some(value)
}

pub(crate) fn merge_dependencies<T: ToString>(
    maps: impl IntoIterator<Item = Option<impl IntoIterator<Item = (String, T)>>>,
) -> FxHashMap<String, String> {
    maps.into_iter()
        .flatten()
        .flatten()
        .map(|(name, value)| (name, value.to_string()))
        .collect()
}
