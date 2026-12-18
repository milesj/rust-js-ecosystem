use crate::{LockfileDependency, merge_dependencies, parse_version};
use js_ecosystem::split_name;
use std::str::FromStr;
use yarn_ecosystem::YarnDescriptor;

pub use yarn_ecosystem::YarnLockError;

pub struct YarnLock;

impl YarnLock {
    pub fn parse<T: AsRef<str>>(content: T) -> Result<Vec<LockfileDependency>, YarnLockError> {
        Ok(
            match yarn_ecosystem::YarnLock::from_str(content.as_ref())? {
                // Bun may write the same key for multiple versions
                yarn_ecosystem::YarnLock::Classic(lock) => lock
                    .entries
                    .into_iter()
                    .chain(lock.duplicate_entries)
                    .map(|(key, entry)| LockfileDependency {
                        name: entry
                            .name
                            .or_else(|| key.0.into_iter().next().map(name_from_descriptor))
                            .unwrap_or_default(),
                        version: entry.version.and_then(parse_version),
                        integrity: entry.integrity,
                        dependencies: merge_dependencies([
                            entry.dependencies,
                            entry.dev_dependencies,
                            entry.optional_dependencies,
                        ]),
                    })
                    .collect(),
                yarn_ecosystem::YarnLock::Berry(lock) => lock
                    .entries
                    .into_values()
                    .map(|entry| LockfileDependency {
                        name: entry.resolution.name,
                        version: entry.version.and_then(parse_version),
                        integrity: entry.checksum,
                        dependencies: merge_dependencies([entry.dependencies]),
                    })
                    .collect(),
                // Islands are not included, as they're for Python
                yarn_ecosystem::YarnLock::Zpm(lock) => lock
                    .entries
                    .into_values()
                    .map(|entry| LockfileDependency {
                        name: entry.resolution.resolution.name,
                        version: entry.resolution.version.and_then(parse_version),
                        integrity: entry.checksum,
                        dependencies: merge_dependencies([entry.resolution.dependencies]),
                    })
                    .collect(),
            },
        )
    }
}

// The actual name of an alias is only in the range, like `alias@npm:name@^1.2.3`.
fn name_from_descriptor(descriptor: YarnDescriptor) -> String {
    descriptor
        .range
        .as_deref()
        .and_then(|range| split_name(range.strip_prefix("npm:")?))
        .map_or(descriptor.name, |(name, _)| name.to_owned())
}
