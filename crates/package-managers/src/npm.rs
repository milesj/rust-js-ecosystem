use crate::{LockfileDependency, merge_dependencies, parse_version};
use js_ecosystem::split_name;
use npm_ecosystem::PackageLockDependenciesMap;
use std::str::FromStr;

pub type PackageLockJsonError = serde_json::Error;

pub struct PackageLockJson;

impl PackageLockJson {
    pub fn parse<T: AsRef<str>>(
        content: T,
    ) -> Result<Vec<LockfileDependency>, PackageLockJsonError> {
        let lock = npm_ecosystem::PackageLockJson::from_str(content.as_ref())?;
        let mut deps = vec![];

        // v2 also has `dependencies`, but with less information
        if let Some(packages) = lock.packages {
            for (path, package) in packages {
                // The root, and links to a workspace, which has its own entry
                if path.is_empty() || package.link == Some(true) {
                    continue;
                }

                deps.push(LockfileDependency {
                    name: package.name.unwrap_or_else(|| name_from_path(&path)),
                    version: package.version.and_then(parse_version),
                    integrity: package.integrity,
                    dependencies: merge_dependencies([
                        package.dependencies,
                        package.dev_dependencies,
                        package.optional_dependencies,
                    ]),
                });
            }
        } else if let Some(dependencies) = lock.dependencies {
            parse_v1(dependencies, &mut deps);
        }

        Ok(deps)
    }
}

fn parse_v1(dependencies: PackageLockDependenciesMap, deps: &mut Vec<LockfileDependency>) {
    for (name, dependency) in dependencies {
        let version = dependency.version.map(|version| version.to_string());

        // Is the only place with the actual name, like `npm:name@1.2.3`
        let (name, version) = match version
            .as_deref()
            .and_then(|version| split_name(version.strip_prefix("npm:")?))
        {
            Some((name, version)) => (name.to_owned(), Some(version.to_owned())),
            None => (name, version),
        };

        deps.push(LockfileDependency {
            name,
            version: version.and_then(parse_version),
            integrity: dependency.integrity,
            dependencies: merge_dependencies([dependency.requires]),
        });

        // Copies in the `node_modules` of this package
        if let Some(dependencies) = dependency.dependencies {
            parse_v1(dependencies, deps);
        }
    }
}

// The name is only in the lockfile when it's not the same as the folder, like
// `node_modules/@scope/name`, `node_modules/a/node_modules/b`, or `packages/a`.
fn name_from_path(path: &str) -> String {
    let mut folders = path.rsplit('/');
    let name = folders.next().unwrap_or(path);

    match folders.next() {
        Some(scope) if scope.starts_with('@') => format!("{scope}/{name}"),
        _ => name.to_owned(),
    }
}
