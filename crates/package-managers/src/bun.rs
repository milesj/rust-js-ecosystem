use crate::yarn::{YarnLock, YarnLockError};
use crate::{LockfileDependency, merge_dependencies, parse_version};
use std::str::FromStr;

pub type BunLockError = serde_json::Error;
pub type BunLockbError = YarnLockError;

pub struct BunLock;

impl BunLock {
    pub fn parse<T: AsRef<str>>(content: T) -> Result<Vec<LockfileDependency>, BunLockError> {
        let lock = bun_ecosystem::BunLock::from_str(content.as_ref())?;
        let mut deps = vec![];

        for package in lock.packages.into_values() {
            let resolution = package.resolution.to_string();

            // Another package depends on the root
            if resolution == "root:" {
                continue;
            }

            // Workspaces are defined elsewhere
            if let Some(path) = resolution.strip_prefix("workspace:") {
                let workspace = lock.workspaces.get(path).cloned().unwrap_or_default();

                deps.push(LockfileDependency {
                    name: package.name,
                    version: workspace.version.and_then(parse_version),
                    integrity: None,
                    dependencies: merge_dependencies([
                        workspace.dependencies,
                        workspace.dev_dependencies,
                        workspace.optional_dependencies,
                    ]),
                });

                continue;
            }

            let info = package.info.unwrap_or_default();

            deps.push(LockfileDependency {
                name: package.name,
                version: parse_version(resolution),
                integrity: package.integrity.filter(|integrity| !integrity.is_empty()),
                dependencies: merge_dependencies([info.dependencies, info.optional_dependencies]),
            });
        }

        Ok(deps)
    }
}

pub struct BunLockb;

impl BunLockb {
    // For the output of `bun bun.lockb`, as the file itself is binary
    pub fn parse<T: AsRef<str>>(content: T) -> Result<Vec<LockfileDependency>, BunLockbError> {
        // Bun's lockfile is in yarn v1 format, so this is ok!
        YarnLock::parse(content)
    }
}
