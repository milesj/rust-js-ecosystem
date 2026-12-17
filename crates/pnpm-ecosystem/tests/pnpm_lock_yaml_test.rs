use pnpm_ecosystem::*;
use serde::Deserialize;
use serde_json::json;
use starbase_sandbox::locate_fixture;
use std::collections::BTreeMap;
use std::fs;
use std::str::FromStr;

const GIT_COMMIT: &str = "2b42a57a945f19f8ffab8ecbd2021fdc2c58ee22";
const GIT_REPO: &str = "https://github.com/RexSkz/test-git-subfolder-fetch.git";
const IS_NUMBER_COMMIT: &str = "98e8ff1da1a89f93d1397a24d7413ed15421c139";
const IS_NUMBER_TARBALL: &str = "https://codeload.github.com/jonschlinkert/is-number/tar.gz/98e8ff1da1a89f93d1397a24d7413ed15421c139";
const PATCH_HASH: &str = "ca6ba8f2da863ffdf6bac284dfe936c068ca261001aac5921eac73a351b0f506";
const REACT_17_INTEGRITY: &str = "sha512-gnhPt75i/dq/z3/6q/0asP78D0u592D5L1pd7M8P+dck6Fu/jJeL6iVVK23fptSUZj8Vjf++7wXA8UNclGQcbA==";

// These fixtures are the same project, written by the latest pnpm version that uses
// each lockfile version (besides v5.3, which is pnpm 6.0). In v9.0 and v13.0, the project
// also uses catalogs and config dependencies. The `nub.lock` is written by Nub 0.7.4, and
// the project also has a package that is in a folder of a Git repository.
fn read_fixture(name: &str) -> String {
    fs::read_to_string(locate_fixture("pnpm-lock").join(name)).unwrap()
}

fn parse(value: &str) -> PnpmLockYaml {
    PnpmLockYaml::from_str(value).unwrap()
}

fn parse_fixture(name: &str) -> PnpmLockYaml {
    parse(&read_fixture(name))
}

fn parse_error(value: &str) -> String {
    PnpmLockYaml::from_str(value).unwrap_err().to_string()
}

fn parse_documents(value: &str) -> Vec<serde_json::Value> {
    serde_norway::Deserializer::from_str(value)
        .map(|document| serde_json::Value::deserialize(document).unwrap())
        .collect()
}

fn version(value: &str) -> VersionProtocol {
    VersionProtocol::parse(value).unwrap()
}

fn resolved(value: &str) -> PnpmLockDependencyField {
    PnpmLockDependencyField::Version(value.into())
}

fn dependency(specifier: &str, resolved: &str) -> PnpmLockDependencyField {
    PnpmLockDependencyField::Config(Box::new(PnpmLockDependency {
        specifier: Some(version(specifier)),
        version: Some(resolved.into()),
        ..Default::default()
    }))
}

fn integrity(package: &PnpmLockPackage) -> Option<&str> {
    match package.resolution.as_ref()? {
        ResolutionField::Tarball(tarball) => tarball.integrity.as_deref(),
        _ => None,
    }
}

fn assert_same_when_serialized(name: &str) {
    let content = read_fixture(name);
    let lock = parse(&content);
    let mut documents = vec![];

    if let Some(env_lockfile) = &lock.env_lockfile {
        documents.push(serde_json::to_value(env_lockfile).unwrap());
    }

    documents.push(serde_json::to_value(&lock).unwrap());

    assert_eq!(documents, parse_documents(&content));
}

// The same in all versions, besides how the keys are formatted
fn assert_packages(lock: &PnpmLockYaml, key: impl Fn(&str, &str) -> String) {
    let packages = lock.packages.as_ref().unwrap();

    let react = &packages[&key("react", "17.0.2")];

    assert_eq!(
        react.integrity.as_deref().or(integrity(react)),
        Some(REACT_17_INTEGRITY)
    );
    assert_eq!(
        react.engines,
        Some(EnginesMap::from_iter([(
            "node".into(),
            version(">=0.10.0")
        )]))
    );

    let fsevents = &packages[&key("fsevents", "2.3.3")];

    assert_eq!(fsevents.os, Some(OneOrMany::Many(vec!["darwin".into()])));
    assert_eq!(fsevents.cpu, None);

    assert_eq!(packages[&key("loose-envify", "1.4.0")].has_bin, Some(true));
}

fn assert_v5(lock: &PnpmLockYaml) {
    assert!(matches!(
        lock.lockfile_version,
        LockfileVersionField::Number(_)
    ));
    assert_eq!(lock.env_lockfile, None);
    assert_eq!(lock.settings, None);
    assert_eq!(lock.snapshots, None);
    assert!(lock.other_fields.is_empty());

    let importers = lock.importers.as_ref().unwrap();

    assert_eq!(
        importers.keys().collect::<Vec<_>>(),
        [".", "packages/a", "packages/b"]
    );

    let root = &importers["."];
    let specifiers = root.specifiers.as_ref().unwrap();
    let dependencies = root.dependencies.as_ref().unwrap();

    assert_eq!(specifiers["react"], version("^17.0.2"));
    assert_eq!(dependencies["react"], resolved("17.0.2"));
    assert_eq!(
        specifiers["left-pad-alias"],
        VersionProtocol::Alias("npm:left-pad@1.3.0".into())
    );
    assert_eq!(dependencies["left-pad-alias"], resolved("/left-pad/1.3.0"));
    assert_eq!(dependencies["react-dom"], resolved("17.0.2_react@17.0.2"));
    assert_eq!(
        dependencies["is-number"],
        resolved(&format!(
            "github.com/jonschlinkert/is-number/{IS_NUMBER_COMMIT}"
        ))
    );
    assert_eq!(
        root.optional_dependencies,
        Some(BTreeMap::from_iter([(
            "fsevents".into(),
            resolved("2.3.3")
        )]))
    );

    assert_packages(lock, |name, version| format!("/{name}/{version}"));

    let packages = lock.packages.as_ref().unwrap();
    let react_dom = &packages["/react-dom/17.0.2_react@17.0.2"];

    assert_eq!(
        react_dom.peer_dependencies,
        Some(BTreeMap::from_iter([(
            "react".into(),
            PnpmLockSpecifierField::Specifier(version("17.0.2"))
        )]))
    );
    assert_eq!(
        react_dom.dependencies.as_ref().unwrap()["react"],
        resolved("17.0.2")
    );
    assert_eq!(react_dom.dev, Some(false));

    let is_number = &packages[&format!("github.com/jonschlinkert/is-number/{IS_NUMBER_COMMIT}")];

    assert_eq!(is_number.name.as_deref(), Some("is-number"));
    assert_eq!(is_number.version, Some(Version::parse("7.0.0").unwrap()));
    assert_eq!(
        is_number.resolution,
        Some(ResolutionField::Tarball(TarballResolution {
            tarball: Some(IS_NUMBER_TARBALL.into()),
            ..Default::default()
        }))
    );
}

#[test]
fn is_same_when_serialized() {
    for name in [
        "v5.1.yaml",
        "v5.2.yaml",
        "v5.3.yaml",
        "v5.4.yaml",
        "v6.0.yaml",
        "v9.0.yaml",
        "v13.0.yaml",
        "nub.lock",
    ] {
        assert_same_when_serialized(name);
    }
}

mod v5 {
    use super::*;

    #[test]
    fn parses_v5_1() {
        let lock = parse_fixture("v5.1.yaml");

        assert_eq!(lock.lockfile_version.to_string(), "5.1");
        assert_eq!(lock.overrides, None);
        assert_v5(&lock);
    }

    #[test]
    fn parses_v5_2() {
        let lock = parse_fixture("v5.2.yaml");

        assert_eq!(lock.lockfile_version.to_string(), "5.2");
        assert_eq!(
            lock.overrides.as_ref().unwrap()["is-odd>is-number@^3"],
            version("3.0.0")
        );
        assert_v5(&lock);
    }

    #[test]
    fn parses_v5_3() {
        let lock = parse_fixture("v5.3.yaml");

        assert_eq!(lock.lockfile_version.to_string(), "5.3");
        assert_v5(&lock);
    }

    #[test]
    fn parses_v5_4() {
        let lock = parse_fixture("v5.4.yaml");

        assert_eq!(lock.lockfile_version.to_string(), "5.4");
        assert!(lock.package_extensions_checksum.is_some());
        assert_eq!(
            lock.patched_dependencies,
            Some(BTreeMap::from_iter([(
                "is-even@1.0.0".into(),
                PatchedDependencyField::Config(PatchedDependency {
                    hash: "enq7kb6hvw7gwxu7wb3qvnmxua".into(),
                    path: "patches/is-even.patch".into(),
                })
            )]))
        );
        assert_eq!(
            lock.packages.as_ref().unwrap()["/is-even/1.0.0_enq7kb6hvw7gwxu7wb3qvnmxua"].patched,
            Some(true)
        );
        assert_eq!(
            lock.importers.as_ref().unwrap()["packages/a"].dependencies_meta,
            Some(BTreeMap::from_iter([(
                "@fixture/b".into(),
                DependencyMetaField {
                    injected: Some(true),
                    ..Default::default()
                }
            )]))
        );
        assert_v5(&lock);
    }

    #[test]
    fn supports_the_first_version() {
        let lock = parse("lockfileVersion: 5");

        assert_eq!(lock.lockfile_version, LockfileVersionField::Number(5.0));
        assert_eq!(lock.lockfile_version.to_string(), "5.0");
        assert_eq!(
            serde_json::to_value(&lock).unwrap(),
            json!({ "lockfileVersion": 5 })
        );
    }

    #[test]
    fn supports_a_single_project() {
        let lock = parse(
            r#"
lockfileVersion: 5.4

specifiers:
  react: ^17.0.2
  typescript: ^5.0.0

dependencies:
  react: 17.0.2

devDependencies:
  typescript: 5.0.4

packages:

  /react/17.0.2:
    resolution: {integrity: sha512-a}
    dev: false
"#,
        );

        assert_eq!(lock.importers, None);
        assert_eq!(
            lock.specifiers,
            Some(BTreeMap::from_iter([
                ("react".into(), version("^17.0.2")),
                ("typescript".into(), version("^5.0.0")),
            ]))
        );
        assert_eq!(lock.dependencies.unwrap()["react"], resolved("17.0.2"));
        assert_eq!(
            lock.dev_dependencies.unwrap()["typescript"],
            resolved("5.0.4")
        );
        assert!(lock.other_fields.is_empty());
    }

    #[test]
    fn supports_inline_specifiers() {
        let lock = parse(
            r#"
lockfileVersion: 5.4-inlineSpecifiers
dependencies:
  react:
    specifier: ^17.0.2
    version: 17.0.2
"#,
        );

        assert_eq!(
            lock.lockfile_version,
            LockfileVersionField::String("5.4-inlineSpecifiers".into())
        );
        assert_eq!(
            lock.dependencies.unwrap()["react"],
            dependency("^17.0.2", "17.0.2")
        );
    }
}

mod v6 {
    use super::*;

    #[test]
    fn parses() {
        let lock = parse_fixture("v6.0.yaml");

        assert_eq!(
            lock.lockfile_version,
            LockfileVersionField::String("6.0".into())
        );
        assert_eq!(
            lock.settings,
            Some(PnpmLockSettings {
                auto_install_peers: Some(true),
                exclude_links_from_lockfile: Some(false),
                ..Default::default()
            })
        );

        let root = &lock.importers.as_ref().unwrap()["."];
        let dependencies = root.dependencies.as_ref().unwrap();

        assert_eq!(root.specifiers, None);
        assert_eq!(dependencies["react"], dependency("^17.0.2", "17.0.2"));
        assert_eq!(
            dependencies["react-dom"],
            dependency("17.0.2", "17.0.2(react@17.0.2)")
        );
        assert_eq!(
            dependencies["left-pad-alias"],
            dependency("npm:left-pad@1.3.0", "/left-pad@1.3.0")
        );

        assert_packages(&lock, |name, version| format!("/{name}@{version}"));

        let packages = lock.packages.as_ref().unwrap();

        assert_eq!(
            packages["/is-even@1.0.0(patch_hash=enq7kb6hvw7gwxu7wb3qvnmxua)"].patched,
            Some(true)
        );
        assert_eq!(
            packages["file:vendor/local-dir"].resolution,
            Some(ResolutionField::Directory(DirectoryResolution {
                directory: "vendor/local-dir".into()
            }))
        );
    }
}

mod v9 {
    use super::*;

    #[test]
    fn parses() {
        let lock = parse_fixture("v9.0.yaml");

        assert_eq!(
            lock.lockfile_version,
            LockfileVersionField::String("9.0".into())
        );
        assert_eq!(
            lock.catalogs.as_ref().unwrap()["default"]["react"],
            PnpmLockSpecifierField::Config(Box::new(PnpmLockDependency {
                specifier: Some(version("^17.0.2")),
                version: Some("17.0.2".into()),
                ..Default::default()
            }))
        );
        assert_eq!(
            lock.patched_dependencies,
            Some(BTreeMap::from_iter([(
                "is-even@1.0.0".into(),
                PatchedDependencyField::Hash(PATCH_HASH.into())
            )]))
        );

        let importers = lock.importers.as_ref().unwrap();

        assert_eq!(
            importers["."].dependencies.as_ref().unwrap()["react"],
            dependency("catalog:", "17.0.2")
        );
        assert_eq!(
            importers["packages/b"].dependencies.as_ref().unwrap()["is-even"],
            dependency("1.0.0", &format!("1.0.0(patch_hash={PATCH_HASH})"))
        );

        assert_packages(&lock, |name, version| format!("{name}@{version}"));

        // Dependencies are in snapshots
        let packages = lock.packages.as_ref().unwrap();
        let snapshots = lock.snapshots.as_ref().unwrap();

        assert_eq!(packages["use-sync-external-store@1.2.0"].dependencies, None);
        assert_eq!(
            snapshots["use-sync-external-store@1.2.0(react@17.0.2)"].dependencies,
            Some(BTreeMap::from_iter([("react".into(), resolved("17.0.2"))]))
        );
        assert_eq!(
            snapshots["use-sync-external-store@1.2.0(react@18.2.0)"].dependencies,
            Some(BTreeMap::from_iter([("react".into(), resolved("18.2.0"))]))
        );
        assert_eq!(snapshots["fsevents@2.3.3"].optional, Some(true));
        assert_eq!(snapshots["is-buffer@1.1.6"], PnpmLockSnapshot::default());
        assert_eq!(
            packages[&format!("is-number@{IS_NUMBER_TARBALL}")].resolution,
            Some(ResolutionField::Tarball(TarballResolution {
                integrity: Some("sha512-i6H8exN6+GNlQil/h332wpAVudv+/oZHE+RB5X5II0plCyeoaTz0ajgHZMF/FEU1kTCLcSVo6a7Be/oOPr5ivg==".into()),
                tarball: Some(IS_NUMBER_TARBALL.into()),
                git_hosted: Some(true),
                ..Default::default()
            }))
        );
    }
}

mod v13 {
    use super::*;

    #[test]
    fn parses() {
        let lock = parse_fixture("v13.0.yaml");

        assert_eq!(
            lock.lockfile_version,
            LockfileVersionField::String("13.0".into())
        );
        assert_eq!(lock.importers, None);
        assert_eq!(lock.snapshots, None);

        let settings = lock.settings.as_ref().unwrap();

        assert_eq!(settings.auto_install_peers, Some(true));
        assert_eq!(
            settings.overrides.as_ref().unwrap()["is-buffer"],
            version("1.1.6")
        );
        assert_eq!(
            settings.patched_dependencies.as_ref().unwrap()["is-even@1.0.0"],
            PatchedDependencyField::Hash(PATCH_HASH.into())
        );
        assert_eq!(
            settings.catalogs.as_ref().unwrap()["react18"]["react"],
            PnpmLockSpecifierField::Specifier(version("18.2.0"))
        );
        assert_eq!(settings.other_fields["autoDedupe"], json!(true));

        let projects = lock.projects.as_ref().unwrap();
        let dependencies = projects["."].dependencies.as_ref().unwrap();

        assert_eq!(dependencies["react"], resolved("catalog:"));
        assert_eq!(
            dependencies["left-pad-alias"],
            resolved("npm:left-pad@1.3.0")
        );
        assert_eq!(
            dependencies["is-number"],
            dependency(
                &format!("github:jonschlinkert/is-number#{IS_NUMBER_COMMIT}"),
                IS_NUMBER_TARBALL
            )
        );
        assert_eq!(
            projects["packages/a"].dependencies.as_ref().unwrap()["@fixture/b"],
            PnpmLockDependencyField::Config(Box::new(PnpmLockDependency {
                specifier: Some(version("workspace:^1.0.0")),
                injected: Some(true),
                ..Default::default()
            }))
        );
        assert_eq!(projects["packages/b"].name.as_deref(), Some("@fixture/b"));

        assert_packages(&lock, |name, version| format!("{name}@{version}"));

        let packages = lock.packages.as_ref().unwrap();

        // Not defined as it's in the key
        assert_eq!(packages["local-dir@file:vendor/local-dir"].resolution, None);

        let store = &packages["use-sync-external-store@1.2.0"];
        let peers = store.peer_dependencies.as_ref().unwrap();

        assert_eq!(
            peers["@types/react"],
            PnpmLockSpecifierField::Config(Box::new(PnpmLockDependency {
                specifier: Some(version("*")),
                optional: Some(true),
                ..Default::default()
            }))
        );
        assert_eq!(
            peers["react"],
            PnpmLockSpecifierField::Specifier(version("^16.8.0 || ^17.0.0 || ^18.0.0"))
        );
        assert_eq!(
            store
                .snapshots
                .as_ref()
                .unwrap()
                .iter()
                .map(|snapshot| snapshot.peer_dependencies.as_ref().unwrap()["react"].clone())
                .collect::<Vec<_>>(),
            ["17.0.2", "18.2.0"].map(|version| {
                PnpmLockSpecifierField::Config(Box::new(PnpmLockDependency {
                    version: Some(version.into()),
                    ..Default::default()
                }))
            })
        );
    }

    #[test]
    fn supports_snapshot_references() {
        let lock = parse(
            r#"
{
	"lockfileVersion": "13.0",
	"packages": {
		"a@1.0.0": {
			"dependencies": {
				"b": {"version": "1.0.0", "with": {"react": "17.0.2"}},
			},
			"peerDependencies": {
				"react": {"version": "17.0.2", "below": true},
			},
			"unboundPeerDependencies": ["vue"],
		},
	},
}
"#,
        );
        let package = &lock.packages.unwrap()["a@1.0.0"];

        assert_eq!(
            package.dependencies.as_ref().unwrap()["b"],
            PnpmLockDependencyField::Config(Box::new(PnpmLockDependency {
                version: Some("1.0.0".into()),
                with: Some(BTreeMap::from_iter([("react".into(), resolved("17.0.2"))])),
                ..Default::default()
            }))
        );
        assert_eq!(
            package.peer_dependencies.as_ref().unwrap()["react"],
            PnpmLockSpecifierField::Config(Box::new(PnpmLockDependency {
                version: Some("17.0.2".into()),
                below: Some(true),
                ..Default::default()
            }))
        );
        assert_eq!(
            package.unbound_peer_dependencies,
            Some(vec!["vue".to_owned()])
        );
    }
}

mod nub {
    use super::*;

    #[test]
    fn parses() {
        let lock = parse_fixture("nub.lock");

        assert_eq!(
            lock.lockfile_version,
            LockfileVersionField::String("9.0".into())
        );
        assert_eq!(lock.env_lockfile, None);
        assert!(lock.other_fields.is_empty());
        assert_eq!(
            lock.patched_dependencies,
            Some(BTreeMap::from_iter([(
                "is-even@1.0.0".into(),
                PatchedDependencyField::Config(PatchedDependency {
                    hash: PATCH_HASH.into(),
                    path: "patches/is-even.patch".into(),
                })
            )]))
        );

        let importers = lock.importers.as_ref().unwrap();

        assert_eq!(
            importers.keys().collect::<Vec<_>>(),
            [".", "packages/a", "packages/b"]
        );
        assert_eq!(
            importers["."].dependencies.as_ref().unwrap()["react"],
            dependency("catalog:", "17.0.2")
        );

        assert_packages(&lock, |name, version| format!("{name}@{version}"));
    }

    #[test]
    fn supports_aliases() {
        let lock = parse_fixture("nub.lock");
        let importers = lock.importers.as_ref().unwrap();
        let packages = lock.packages.as_ref().unwrap();

        // Keyed by the alias, while pnpm is `left-pad@1.3.0` for both
        assert_eq!(
            importers["."].dependencies.as_ref().unwrap()["left-pad-alias"],
            dependency("npm:left-pad@1.3.0", "1.3.0")
        );
        assert_eq!(
            packages["left-pad-alias@1.3.0"].other_fields["aliasOf"],
            json!("left-pad")
        );
        assert!(!packages.contains_key("left-pad@1.3.0"));
    }

    #[test]
    fn supports_git_hosted_packages() {
        let lock = parse_fixture("nub.lock");
        let packages = lock.packages.as_ref().unwrap();

        assert_eq!(
            packages[&format!("@my-namespace/simple-shared-data@{GIT_REPO}#{GIT_COMMIT}&path:/packages/simple-shared-data")].resolution,
            Some(ResolutionField::Git(GitResolution {
                repo: GIT_REPO.into(),
                commit: GIT_COMMIT.into(),
                git_hosted: Some(true),
                path: Some("/packages/simple-shared-data".into()),
                integrity: Some("sha512-nLea9L6GNZO2gNiodtHv2AHKGn1mZAdHZiMEqmDR/qwHsqxg+uKYnDBH9rE7grDeCHoL2ViNfGvAUyk95lufaA==".into()),
            }))
        );
    }
}

mod documents {
    use super::*;

    const ENV: &str = r#"---
lockfileVersion: '9.0'

importers:

  .:
    configDependencies: {}
    packageManagerDependencies:
      pnpm:
        specifier: 12.29.0
        version: 12.29.0
"#;

    fn assert_env(lock: &PnpmLockYaml) {
        assert_eq!(
            lock.env_lockfile
                .as_ref()
                .unwrap()
                .importers
                .as_ref()
                .unwrap()["."],
            PnpmLockImporter {
                config_dependencies: Some(BTreeMap::default()),
                package_manager_dependencies: Some(BTreeMap::from_iter([(
                    "pnpm".into(),
                    dependency("12.29.0", "12.29.0")
                )])),
                ..Default::default()
            }
        );
    }

    #[test]
    fn parses_the_env_lockfile() {
        for name in ["v9.0.yaml", "v13.0.yaml"] {
            let env = parse_fixture(name).env_lockfile.unwrap();

            assert_eq!(env.env_lockfile, None);
            assert_eq!(
                env.importers.unwrap()["."].config_dependencies,
                Some(BTreeMap::from_iter([(
                    "@pnpm/plugin-trusted-deps".into(),
                    dependency("0.1.0", "0.1.0")
                )]))
            );
            assert!(
                env.packages
                    .unwrap()
                    .contains_key("@pnpm/plugin-trusted-deps@0.1.0")
            );
        }
    }

    #[test]
    fn parses_the_package_manager() {
        let lock = parse(&format!(
            "{ENV}\n---\nlockfileVersion: '9.0'\n\nimporters:\n\n  .: {{}}\n"
        ));

        assert_env(&lock);
        assert_eq!(lock.importers.unwrap()["."], PnpmLockImporter::default());
    }

    #[test]
    fn supports_only_an_env_lockfile() {
        for content in [ENV.to_owned(), format!("{ENV}\n---\n")] {
            let lock = parse(&content);

            assert_env(&lock);
            assert_eq!(lock.importers, None);
            assert_eq!(lock.lockfile_version.to_string(), "9.0");
        }
    }

    #[test]
    fn supports_a_marker_without_an_env_lockfile() {
        let lock = parse("---\nlockfileVersion: '9.0'\nimporters:\n  .: {}\n");

        assert_eq!(lock.env_lockfile, None);
        assert!(lock.importers.unwrap().contains_key("."));
    }

    #[test]
    fn supports_byte_order_marks_and_windows_newlines() {
        for name in ["v5.1.yaml", "v9.0.yaml", "v13.0.yaml"] {
            let content = read_fixture(name);

            assert_eq!(
                parse(&format!("\u{feff}{}", content.replace('\n', "\r\n"))),
                parse(&content)
            );
        }
    }

    #[test]
    fn errors_when_too_many() {
        assert_eq!(
            parse_error("lockfileVersion: 5\n---\nlockfileVersion: 5\n---\nlockfileVersion: 5"),
            "expected at most 2 documents, found 3"
        );
    }

    #[test]
    fn errors_when_empty() {
        assert_eq!(parse_error(""), "missing field `lockfileVersion`");
        assert_eq!(parse_error("---\n"), "missing field `lockfileVersion`");
    }
}

mod packages {
    use super::*;

    fn parse_package(value: serde_json::Value) -> PnpmLockPackage {
        serde_json::from_value(value).unwrap()
    }

    fn parse_resolution(value: serde_json::Value) -> ResolutionField {
        let resolution = serde_json::from_value::<ResolutionField>(value.clone()).unwrap();

        assert_eq!(serde_json::to_value(&resolution).unwrap(), value);

        resolution
    }

    #[test]
    fn skips_invalid_manifest_fields() {
        assert_eq!(
            parse_package(json!({
                "resolution": { "integrity": "sha512-a" },
                "version": "133",
                "engines": ["node >= 8"],
                "cpu": { "x64": true },
                "os": [1],
                "libc": [null],
                "bundledDependencies": "a"
            })),
            PnpmLockPackage {
                resolution: Some(ResolutionField::Tarball(TarballResolution {
                    integrity: Some("sha512-a".into()),
                    ..Default::default()
                })),
                ..Default::default()
            }
        );
    }

    #[test]
    fn supports_bundled_dependencies() {
        assert_eq!(
            parse_package(json!({ "bundledDependencies": true })).bundled_dependencies,
            Some(BundledDependenciesField::All(true))
        );
        assert_eq!(
            parse_package(json!({ "bundledDependencies": ["a"] })).bundled_dependencies,
            Some(BundledDependenciesField::List(vec!["a".into()]))
        );
    }

    #[test]
    fn supports_tarball_resolutions() {
        assert_eq!(
            parse_resolution(json!({
                "integrity": "sha512-a",
                "registry": "https://npm.work/",
                "tarball": "file:vendor/a.tgz"
            })),
            ResolutionField::Tarball(TarballResolution {
                integrity: Some("sha512-a".into()),
                registry: Some("https://npm.work/".into()),
                tarball: Some("file:vendor/a.tgz".into()),
                ..Default::default()
            })
        );
    }

    #[test]
    fn supports_git_resolutions() {
        assert_eq!(
            parse_resolution(json!({
                "type": "git",
                "repo": "git@github.com:owner/repo.git",
                "commit": IS_NUMBER_COMMIT,
                "path": "packages/a"
            })),
            ResolutionField::Git(GitResolution {
                repo: "git@github.com:owner/repo.git".into(),
                commit: IS_NUMBER_COMMIT.into(),
                git_hosted: None,
                path: Some("packages/a".into()),
                integrity: None,
            })
        );
    }

    #[test]
    fn supports_variations_resolutions() {
        assert_eq!(
            parse_resolution(json!({
                "type": "variations",
                "variants": [
                    {
                        "resolution": {
                            "type": "binary",
                            "url": "https://nodejs.org/node-linux.tar.gz",
                            "integrity": "sha256-a",
                            "bin": { "node": "bin/node" },
                            "archive": "tarball"
                        },
                        "targets": [{ "os": "linux", "cpu": "x64", "libc": "musl" }]
                    },
                    {
                        "resolution": {
                            "type": "binary",
                            "url": "https://nodejs.org/node-win.zip",
                            "bin": "node.exe",
                            "archive": "zip",
                            "prefix": "node-win"
                        },
                        "integrity": "sha256-b",
                        "targets": [{ "os": "win32", "cpu": "x64" }]
                    }
                ]
            })),
            ResolutionField::Variations(VariationsResolution {
                variants: vec![
                    ResolutionVariant {
                        resolution: ResolutionField::Binary(BinaryResolution {
                            url: "https://nodejs.org/node-linux.tar.gz".into(),
                            integrity: Some("sha256-a".into()),
                            bin: BinField::Map(BinMap::from_iter([(
                                "node".into(),
                                "bin/node".into()
                            )])),
                            archive: "tarball".into(),
                            prefix: None,
                        }),
                        integrity: None,
                        targets: vec![ResolutionTarget {
                            os: "linux".into(),
                            cpu: "x64".into(),
                            libc: Some("musl".into()),
                        }],
                    },
                    ResolutionVariant {
                        resolution: ResolutionField::Binary(BinaryResolution {
                            url: "https://nodejs.org/node-win.zip".into(),
                            integrity: None,
                            bin: BinField::Path("node.exe".into()),
                            archive: "zip".into(),
                            prefix: Some("node-win".into()),
                        }),
                        integrity: Some("sha256-b".into()),
                        targets: vec![ResolutionTarget {
                            os: "win32".into(),
                            cpu: "x64".into(),
                            libc: None,
                        }],
                    },
                ],
            })
        );
    }

    #[test]
    fn supports_custom_resolutions() {
        assert_eq!(
            parse_resolution(json!({ "type": "crate", "integrity": "sha256-a" })),
            ResolutionField::Custom(CustomResolution {
                type_of: "crate".into(),
                fields: FromIterator::from_iter([("integrity".into(), json!("sha256-a"))]),
            })
        );
    }

    #[test]
    fn errors_for_invalid_resolutions() {
        assert_eq!(
            parse_error(
                "lockfileVersion: 5.4\npackages:\n  /a/1.0.0:\n    resolution: { type: git, repo: a }"
            ),
            "packages./a/1.0.0: missing field `commit` at line 4 column 5"
        );
    }
}

mod errors {
    use super::*;

    #[test]
    fn errors_for_missing_version() {
        assert_eq!(
            parse_error("packages: {}"),
            "missing field `lockfileVersion`"
        );
    }

    #[test]
    fn errors_for_invalid_version() {
        assert_eq!(
            parse_error("lockfileVersion: [9]"),
            "lockfileVersion: invalid type: sequence, expected a number or a string at line 1 column 18"
        );
    }

    #[test]
    fn errors_for_invalid_dependency() {
        assert_eq!(
            parse_error(
                "lockfileVersion: '9.0'\nimporters:\n  .:\n    dependencies:\n      a: [b]"
            ),
            "importers...dependencies.a: invalid type: sequence, expected a string or a map at line 5 column 10"
        );
    }
}

mod other_fields {
    use super::*;

    #[test]
    fn keeps_unknown_fields() {
        let lock = PnpmLockYaml::from_value(
            serde_norway::from_str(
                "{ lockfileVersion: '9.0', bit: { a: 1 }, importers: { .: { b: 2 } } }",
            )
            .unwrap(),
        )
        .unwrap();

        assert_eq!(lock.other_fields["bit"], json!({ "a": 1 }));
        assert_eq!(lock.importers.unwrap()["."].other_fields["b"], json!(2));
    }
}
