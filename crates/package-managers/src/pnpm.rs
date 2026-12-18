use crate::{LockfileDependency, merge_dependencies, parse_version};
use js_ecosystem::split_name;
use pnpm_ecosystem::{
    DependenciesMap, PnpmLockDependency, PnpmLockDependencyField, PnpmLockPackage,
    PnpmLockPackagesMap, PnpmLockSnapshot, ResolutionField,
};
use rustc_hash::FxHashMap;
use serde_norway::Error;
use std::str::FromStr;

pub use pnpm_ecosystem::PnpmWorkspaceYaml;

pub struct PnpmLockYaml;

impl PnpmLockYaml {
    pub fn parse<T: AsRef<str>>(content: T) -> Result<Vec<LockfileDependency>, Error> {
        let mut lock = pnpm_ecosystem::PnpmLockYaml::from_str(content.as_ref())?;
        let mut deps = vec![];

        // Has pnpm itself, and config dependencies
        if let Some(env_lock) = lock.env_lockfile.take() {
            collect_packages(*env_lock, &mut deps);
        }

        collect_packages(lock, &mut deps);

        Ok(deps)
    }
}

fn collect_packages(lock: pnpm_ecosystem::PnpmLockYaml, deps: &mut Vec<LockfileDependency>) {
    let packages = lock.packages.unwrap_or_default();
    let mut snapshots = FxHashMap::<usize, Vec<PnpmLockSnapshot>>::default();

    // v7-9
    for (key, snapshot) in lock.snapshots.unwrap_or_default() {
        if let Some(index) = find_package(&packages, &key) {
            snapshots.entry(index).or_default().push(snapshot);
        }
    }

    for (index, (key, mut package)) in packages.into_iter().enumerate() {
        let mut snapshots = snapshots.remove(&index).unwrap_or_default();

        // v13+
        snapshots.extend(package.snapshots.take().unwrap_or_default());

        // v5-6, as each set of peers has its own key
        if snapshots.is_empty() {
            snapshots.push(PnpmLockSnapshot::default());
        }

        let (key_name, key_version) = parse_key(&key);
        let integrity = find_integrity(&package);
        let name = package.name.unwrap_or_else(|| key_name.to_owned());
        let version = package
            .version
            .and_then(parse_version)
            .or_else(|| key_version.map(|version| version.to_owned()));
        let dependencies =
            merge_dependencies([package.dependencies, package.optional_dependencies].map(resolved));

        for snapshot in snapshots {
            let mut dependencies = dependencies.clone();

            dependencies.extend(merge_dependencies(
                [snapshot.dependencies, snapshot.optional_dependencies].map(resolved),
            ));

            deps.push(LockfileDependency {
                name: name.clone(),
                version: version.clone(),
                integrity: integrity.clone(),
                dependencies,
            });
        }
    }
}

// Snapshots have the peers as a suffix, like `name@1.2.3(react@18.0.0)`.
fn find_package(packages: &PnpmLockPackagesMap, key: &str) -> Option<usize> {
    packages.get_index_of(key).or_else(|| {
        key.rmatch_indices('(')
            .find_map(|(index, _)| packages.get_index_of(&key[..index]))
    })
}

fn find_integrity(package: &PnpmLockPackage) -> Option<String> {
    package
        .integrity
        .clone()
        .or_else(|| match package.resolution.as_ref()? {
            ResolutionField::Binary(binary) => binary.integrity.clone(),
            ResolutionField::Custom(custom) => custom
                .fields
                .get("integrity")
                .and_then(|integrity| integrity.as_str())
                .map(|integrity| integrity.to_owned()),
            ResolutionField::Git(git) => git.integrity.clone().or_else(|| Some(git.commit.clone())),
            ResolutionField::Tarball(tarball) => tarball.integrity.clone(),
            // Variations have an integrity for each platform
            ResolutionField::Directory(_) | ResolutionField::Variations(_) => None,
        })
}

fn resolved(
    dependencies: Option<DependenciesMap<PnpmLockDependencyField>>,
) -> Option<impl Iterator<Item = (String, String)>> {
    dependencies.map(|dependencies| {
        dependencies.into_iter().filter_map(|(name, field)| {
            let version = match field {
                PnpmLockDependencyField::Version(version) => version,
                PnpmLockDependencyField::Config(config) => {
                    let PnpmLockDependency {
                        specifier, version, ..
                    } = *config;

                    version.or_else(|| specifier.map(|specifier| specifier.to_string()))?
                }
            };

            Some((name, version))
        })
    })
}

// Packages that are not from a registry define their name and version in the entry,
// otherwise they're only in the key, which depends on the version of the lockfile:
//
//  v5  - `/name/1.2.3_peers`, `registry.com/name/1.2.3_peers`
//  v6  - `/name@1.2.3(peers)`
//  v9+ - `name@1.2.3`, `name@file:path`, `name@https://...`
fn parse_key(key: &str) -> (&str, Option<&str>) {
    let path = key.strip_prefix('/').unwrap_or(key);

    // The `@` may also be in the peers for v5, like `/@scope/name/1.2.3_react@18.0.0`
    let (name, version) = match split_name(path) {
        Some((name, version)) if split_folder(name).is_none() => (name, version),
        _ => {
            let path = if key.starts_with('/') {
                path
            } else {
                path.split_once('/').map_or(path, |(_, path)| path)
            };

            match split_folder(path) {
                Some((name, version)) => (name, version),
                None => return (key, None),
            }
        }
    };

    // Versions never have these characters, as peers are always after it
    let version = version
        .find(['(', '_'])
        .map_or(version, |index| &version[..index]);

    match parse_version(version) {
        Some(_) => (name, Some(version)),
        // The name can't be determined from a path, like `github.com/owner/repo/commit`
        None if !path.contains('@') => (key, None),
        None => (name, None),
    }
}

// Splits a `name/rest`, in which the name may have a scope.
fn split_folder(value: &str) -> Option<(&str, &str)> {
    let skip = if value.starts_with('@') {
        value.find('/')? + 1
    } else {
        0
    };
    let index = value[skip..].find('/')? + skip;

    Some((&value[..index], &value[index + 1..]))
}
