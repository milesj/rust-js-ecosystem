use npm_ecosystem::*;
use serde_json::json;
use starbase_sandbox::locate_fixture;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::str::FromStr;

// These fixtures are the same project, written by npm 12 with each lockfile version
fn read_fixture(name: &str) -> String {
    fs::read_to_string(locate_fixture("package-lock-json").join(name)).unwrap()
}

fn parse_fixture(name: &str) -> PackageLockJson {
    PackageLockJson::from_str(&read_fixture(name)).unwrap()
}

fn parse_package(value: serde_json::Value) -> PackageLockPackage {
    PackageLockJson::from_value(json!({
        "lockfileVersion": 3,
        "packages": { "node_modules/pkg": value }
    }))
    .unwrap()
    .packages
    .unwrap()
    .swap_remove("node_modules/pkg")
    .unwrap()
}

fn parse_dependency(value: serde_json::Value) -> PackageLockDependency {
    PackageLockJson::from_value(json!({
        "lockfileVersion": 1,
        "dependencies": { "pkg": value }
    }))
    .unwrap()
    .dependencies
    .unwrap()
    .swap_remove("pkg")
    .unwrap()
}

fn assert_same_when_serialized(name: &str) {
    // Whitespace in ranges isn't preserved by protocols
    let content = read_fixture(name).replace(">= ", ">=");
    let lock = PackageLockJson::from_str(&content).unwrap();

    assert_eq!(
        serde_json::to_value(&lock).unwrap(),
        serde_json::from_str::<serde_json::Value>(&content).unwrap()
    );
}

fn assert_packages(lock: &PackageLockJson) {
    let packages = lock.packages.as_ref().unwrap();

    // Root
    let root = &packages[""];

    assert_eq!(root.name.as_deref(), Some("lockfile-fixture"));
    assert_eq!(root.version, Some(Version::new(1, 2, 3)));
    assert_eq!(
        root.workspaces,
        Some(WorkspacesField::Globs(vec!["packages/*".into()]))
    );
    assert_eq!(
        root.bin,
        Some(BinField::Map(BinMap::from_iter([(
            "fixture".into(),
            PathBuf::from("bin/fixture.js")
        )])))
    );
    assert_eq!(root.dependencies.as_ref().unwrap().len(), 9);
    assert_eq!(root.dev_dependencies.as_ref().unwrap().len(), 3);
    assert_eq!(root.optional_dependencies.as_ref().unwrap().len(), 2);
    assert_eq!(
        root.dependencies.as_ref().unwrap()["colors-alias"],
        VersionProtocol::Alias("npm:picocolors@^1.1.1".into())
    );

    // Workspace
    let link = &packages["node_modules/@fixture/workspace"];

    assert_eq!(link.link, Some(true));
    assert_eq!(link.resolved.as_deref(), Some("packages/workspace"));
    assert_eq!(link.version, None);

    let workspace = &packages["packages/workspace"];

    assert_eq!(workspace.name.as_deref(), Some("@fixture/workspace"));
    assert_eq!(workspace.version, Some(Version::new(0, 1, 0)));
    assert!(workspace.dev_dependencies.is_some());

    // Registry
    let package = &packages["node_modules/base64-js"];

    assert_eq!(package.name, None);
    assert_eq!(package.version, Some(Version::new(1, 5, 1)));
    assert_eq!(
        package.resolved.as_deref(),
        Some("https://registry.npmjs.org/base64-js/-/base64-js-1.5.1.tgz")
    );
    assert!(package.integrity.as_ref().unwrap().starts_with("sha512-"));
    assert_eq!(
        package.license,
        Some(OneOrMany::One(LicenseField::String("MIT".into())))
    );
    assert_eq!(package.funding.as_ref().unwrap().list().len(), 3);
    assert_eq!(
        package.funding.as_ref().unwrap().list()[0],
        &FundingField::Config {
            type_of: Some("github".into()),
            url: Some("https://github.com/sponsors/feross".into())
        }
    );

    // Alias
    let alias = &packages["node_modules/colors-alias"];

    assert_eq!(alias.name.as_deref(), Some("picocolors"));
    assert_eq!(alias.version, Some(Version::new(1, 1, 1)));

    // Git
    assert_eq!(
        packages["node_modules/is-number"].resolved.as_deref(),
        Some(
            "git+ssh://git@github.com/jonschlinkert/is-number.git#98e8ff1da1a89f93d1397a24d7413ed15421c139"
        )
    );

    // Bundled
    assert_eq!(
        packages["node_modules/@fixture/bundler"].bundle_dependencies,
        Some(BundleDependenciesField::List(vec!["isexe".into()]))
    );
    assert_eq!(
        packages["node_modules/@fixture/bundler/node_modules/isexe"].in_bundle,
        Some(true)
    );

    // Constraints
    let package = &packages["node_modules/@esbuild/linux-x64"];

    assert_eq!(package.cpu, Some(OneOrMany::Many(vec!["x64".into()])));
    assert_eq!(package.os, Some(OneOrMany::Many(vec!["linux".into()])));
    assert_eq!(package.optional, Some(true));
    assert_eq!(
        package.engines,
        Some(EnginesField::Map(EnginesMap::from_iter([(
            "node".into(),
            VersionProtocol::parse(">=12").unwrap()
        )])))
    );

    // Others
    assert_eq!(packages["node_modules/acorn"].peer, Some(true));
    assert_eq!(packages["node_modules/which"].dev, Some(true));
    assert_eq!(
        packages["node_modules/fsevents"].has_install_script,
        Some(true)
    );
    assert_eq!(
        packages["node_modules/@humanwhocodes/object-schema"]
            .deprecated
            .as_deref(),
        Some("Use @eslint/object-schema instead")
    );

    // Everything is typed
    for (path, package) in packages {
        assert!(package.other_fields.is_empty(), "{path}");
        assert!(package.version.is_some() || package.link == Some(true));
    }
}

fn assert_dependencies(lock: &PackageLockJson) {
    let deps = lock.dependencies.as_ref().unwrap();

    // Registry
    let dep = &deps["base64-js"];

    assert_eq!(
        dep.version,
        Some(VersionProtocol::Version(Version::new(1, 5, 1)))
    );
    assert_eq!(
        dep.resolved.as_deref(),
        Some("https://registry.npmjs.org/base64-js/-/base64-js-1.5.1.tgz")
    );
    assert!(dep.integrity.as_ref().unwrap().starts_with("sha512-"));

    // Other sources
    assert_eq!(
        deps["colors-alias"].version,
        Some(VersionProtocol::Alias("npm:picocolors@1.1.1".into()))
    );
    assert_eq!(
        deps["@fixture/workspace"].version,
        Some(VersionProtocol::File("packages/workspace".into()))
    );
    assert_eq!(
        deps["cookie"].version,
        Some(VersionProtocol::Url(
            "https://registry.npmjs.org/cookie/-/cookie-0.6.0.tgz".into()
        ))
    );
    assert_eq!(
        deps["is-number"].version,
        Some(VersionProtocol::Git {
            reference: Some("98e8ff1da1a89f93d1397a24d7413ed15421c139".into()),
            url: "git+ssh://git@github.com/jonschlinkert/is-number.git".into()
        })
    );
    assert!(deps["is-number"].from.is_some());

    // Nested
    let dep = &deps["js-yaml"];

    assert_eq!(dep.dev, Some(true));
    assert_eq!(
        dep.requires,
        Some(BTreeMap::from_iter([(
            "argparse".into(),
            VersionProtocol::parse("^2.0.1").unwrap()
        )]))
    );
    assert_eq!(
        dep.dependencies.as_ref().unwrap()["argparse"].version,
        Some(VersionProtocol::Version(Version::new(2, 0, 1)))
    );

    let dep = &deps["@fixture/bundler"];

    assert_eq!(
        dep.dependencies.as_ref().unwrap()["isexe"].bundled,
        Some(true)
    );

    // Everything is typed
    for (name, dep) in deps {
        assert!(dep.other_fields.is_empty(), "{name}");
        assert!(dep.version.is_some());
    }
}

mod legacy {
    use super::*;

    #[test]
    fn parses_without_a_lockfile_version() {
        let lock = PackageLockJson::from_value(json!({
            "name": "app",
            "version": "1.0.0",
            "dependencies": {
                "a": {
                    "version": "1.2.3",
                    "from": "a@>=1.0.0 <2.0.0",
                    "resolved": "https://registry.npmjs.org/a/-/a-1.2.3.tgz",
                    "dependencies": {
                        "b": { "version": "4.5.6" }
                    }
                }
            }
        }))
        .unwrap();

        assert_eq!(lock.lockfile_version, None);
        assert_eq!(lock.requires, None);
        assert_eq!(lock.packages, None);

        let deps = lock.dependencies.unwrap();

        assert_eq!(deps["a"].from.as_deref(), Some("a@>=1.0.0 <2.0.0"));
        assert_eq!(
            deps["a"].dependencies.as_ref().unwrap()["b"].version,
            Some(VersionProtocol::Version(Version::new(4, 5, 6)))
        );
    }
}

mod v1 {
    use super::*;

    #[test]
    fn parses() {
        let lock = parse_fixture("v1.json");

        assert_eq!(lock.name.as_deref(), Some("lockfile-fixture"));
        assert_eq!(lock.version, Some(Version::new(1, 2, 3)));
        assert_eq!(lock.lockfile_version, Some(1));
        assert_eq!(lock.requires, Some(true));
        assert_eq!(lock.packages, None);
        assert!(lock.other_fields.is_empty());

        assert_dependencies(&lock);
    }

    #[test]
    fn serializes() {
        assert_same_when_serialized("v1.json");
    }

    #[test]
    fn supports_npm6_root_fields() {
        let lock = PackageLockJson::from_value(json!({
            "lockfileVersion": 1,
            "packageIntegrity": "sha512-abc",
            "preserveSymlinks": true
        }))
        .unwrap();

        assert_eq!(lock.package_integrity.as_deref(), Some("sha512-abc"));
        assert_eq!(lock.preserve_symlinks, Some(true));
    }

    #[test]
    fn skips_dependency_fields_that_cant_be_parsed() {
        let dep = parse_dependency(json!({
            "version": "1.2.3",
            "resolved": false,
            "integrity": null,
            "bundled": true,
            "requires": true
        }));

        assert_eq!(
            dep,
            PackageLockDependency {
                version: Some(VersionProtocol::Version(Version::new(1, 2, 3))),
                bundled: Some(true),
                ..Default::default()
            }
        );
    }

    #[test]
    fn supports_dependencies_without_a_version() {
        for value in [
            json!({ "optional": true, "peer": true }),
            json!({ "version": null, "optional": true, "peer": true }),
        ] {
            let dep = parse_dependency(value);

            assert_eq!(dep.version, None);
            assert_eq!(dep.optional, Some(true));
            assert_eq!(dep.peer, Some(true));
        }
    }
}

mod v2 {
    use super::*;

    #[test]
    fn parses() {
        let lock = parse_fixture("v2.json");

        assert_eq!(lock.name.as_deref(), Some("lockfile-fixture"));
        assert_eq!(lock.version, Some(Version::new(1, 2, 3)));
        assert_eq!(lock.lockfile_version, Some(2));
        assert_eq!(lock.requires, Some(true));
        assert!(lock.other_fields.is_empty());

        assert_packages(&lock);
        assert_dependencies(&lock);
    }

    #[test]
    fn serializes() {
        assert_same_when_serialized("v2.json");
    }
}

mod v3 {
    use super::*;

    #[test]
    fn parses() {
        let lock = parse_fixture("v3.json");

        assert_eq!(lock.name.as_deref(), Some("lockfile-fixture"));
        assert_eq!(lock.version, Some(Version::new(1, 2, 3)));
        assert_eq!(lock.lockfile_version, Some(3));
        assert_eq!(lock.requires, Some(true));
        assert_eq!(lock.dependencies, None);
        assert!(lock.other_fields.is_empty());

        assert_packages(&lock);
    }

    #[test]
    fn serializes() {
        assert_same_when_serialized("v3.json");
    }
}

mod v4 {
    use super::*;

    #[test]
    fn parses() {
        let lock = parse_fixture("v4.json");

        assert_eq!(lock.lockfile_version, Some(4));
        assert_eq!(lock.dependencies, None);

        let patched = lock.packages.as_ref().unwrap()["node_modules/sprintf-js"]
            .patched
            .as_ref()
            .unwrap();

        assert_eq!(patched.path, PathBuf::from("patches/sprintf-js.patch"));
        assert!(patched.integrity.starts_with("sha512-"));

        assert_packages(&lock);
    }

    #[test]
    fn serializes() {
        assert_same_when_serialized("v4.json");
    }

    #[test]
    fn supports_extensions() {
        let package = parse_package(json!({
            "packageExtensionsHash": "sha512-abc",
            "npmExtensionHash": "sha512-def",
            "packageExtensionsApplied": {
                "selector": "pkg@1",
                "peerDependencies": ["react"],
                "peerDependenciesMeta": ["react"]
            },
            "npmExtensionApplied": {
                "extensionPoint": "transformManifest",
                "dependencies": ["lodash"]
            }
        }));

        assert_eq!(
            package,
            PackageLockPackage {
                npm_extension_hash: Some("sha512-def".into()),
                package_extensions_hash: Some("sha512-abc".into()),
                npm_extension_applied: Some(ExtensionAppliedField {
                    extension_point: Some("transformManifest".into()),
                    dependencies: Some(vec!["lodash".into()]),
                    ..Default::default()
                }),
                package_extensions_applied: Some(ExtensionAppliedField {
                    selector: Some("pkg@1".into()),
                    peer_dependencies: Some(vec!["react".into()]),
                    peer_dependencies_meta: Some(vec!["react".into()]),
                    ..Default::default()
                }),
                ..Default::default()
            }
        );
    }
}

mod package_fields {
    use super::*;

    #[test]
    fn supports_bin_shapes() {
        assert_eq!(
            parse_package(json!({ "bin": "./cli.js" })).bin,
            Some(BinField::Path("./cli.js".into()))
        );
        assert_eq!(
            parse_package(json!({ "bin": { "z": "z.js", "a": "a.js" } })).bin,
            Some(BinField::Map(BinMap::from_iter([
                ("z".into(), "z.js".into()),
                ("a".into(), "a.js".into())
            ])))
        );
    }

    #[test]
    fn supports_bundle_dependencies_shapes() {
        assert_eq!(
            parse_package(json!({ "bundleDependencies": true })).bundle_dependencies,
            Some(BundleDependenciesField::All(true))
        );
        assert_eq!(
            parse_package(json!({ "bundleDependencies": ["a"] })).bundle_dependencies,
            Some(BundleDependenciesField::List(vec!["a".into()]))
        );
    }

    #[test]
    fn supports_engines_shapes() {
        assert_eq!(
            parse_package(json!({ "engines": ["node >= 0.10"] })).engines,
            Some(EnginesField::List(vec!["node >= 0.10".into()]))
        );
        assert_eq!(
            parse_package(json!({ "engines": { "node": ">=20" } })).engines,
            Some(EnginesField::Map(EnginesMap::from_iter([(
                "node".into(),
                VersionProtocol::parse(">=20").unwrap()
            )])))
        );
    }

    #[test]
    fn supports_funding_shapes() {
        let url = || FundingField::String("https://a.com".into());
        let config = || FundingField::Config {
            type_of: None,
            url: Some("https://b.com".into()),
        };

        assert_eq!(
            parse_package(json!({ "funding": "https://a.com" })).funding,
            Some(OneOrMany::One(url()))
        );
        assert_eq!(
            parse_package(json!({ "funding": { "url": "https://b.com" } })).funding,
            Some(OneOrMany::One(config()))
        );
        assert_eq!(
            parse_package(json!({ "funding": ["https://a.com", { "url": "https://b.com" }] }))
                .funding,
            Some(OneOrMany::Many(vec![url(), config()]))
        );
    }

    #[test]
    fn supports_license_shapes() {
        let id = |id: &str| LicenseField::String(id.into());

        assert_eq!(
            parse_package(json!({ "license": "MIT" })).license,
            Some(OneOrMany::One(id("MIT")))
        );
        assert_eq!(
            parse_package(json!({ "license": ["MIT", "Apache2"] })).license,
            Some(OneOrMany::Many(vec![id("MIT"), id("Apache2")]))
        );
        assert_eq!(
            parse_package(json!({ "license": [{ "type": "MIT", "url": "https://a.com" }] }))
                .license,
            Some(OneOrMany::Many(vec![LicenseField::Config {
                type_of: Some("MIT".into()),
                url: Some("https://a.com".into())
            }]))
        );
    }

    #[test]
    fn supports_platform_shapes() {
        let package = parse_package(json!({
            "cpu": "x64",
            "libc": ["glibc"],
            "os": ["!win32", "linux"]
        }));

        assert_eq!(package.cpu, Some(OneOrMany::One("x64".into())));
        assert_eq!(package.libc, Some(OneOrMany::Many(vec!["glibc".into()])));
        assert_eq!(
            package.os,
            Some(OneOrMany::Many(vec!["!win32".into(), "linux".into()]))
        );
    }

    #[test]
    fn skips_fields_that_cant_be_parsed() {
        let package = parse_package(json!({
            "version": "1.2.3",
            "bin": 123,
            "engines": "node",
            "integrity": false,
            "license": { "type": true },
            "peerDependenciesMeta": []
        }));

        assert_eq!(
            package,
            PackageLockPackage {
                version: Some(Version::new(1, 2, 3)),
                ..Default::default()
            }
        );
    }

    #[test]
    fn keeps_unknown_fields() {
        let package = parse_package(json!({ "version": "1.2.3", "unknown": [1, 2, 3] }));

        assert_eq!(package.other_fields["unknown"], json!([1, 2, 3]));
    }
}

#[test]
fn parses_an_empty_object() {
    assert_eq!(
        PackageLockJson::from_str("{}").unwrap(),
        PackageLockJson::default()
    );
}

#[test]
fn from_value_is_the_same_as_from_str() {
    let value = serde_json::from_str(&read_fixture("v2.json")).unwrap();

    assert_eq!(
        PackageLockJson::from_value(value).unwrap(),
        parse_fixture("v2.json")
    );
}

#[test]
fn supports_byte_order_marks() {
    let content = read_fixture("v2.json");

    assert_eq!(
        PackageLockJson::from_str(&format!("\u{feff}{content}")).unwrap(),
        PackageLockJson::from_str(&content).unwrap()
    );
}

#[test]
fn keeps_the_order_of_packages() {
    let lock = PackageLockJson::from_str(
        r#"{ "packages": { "node_modules/b": {}, "node_modules/B": {}, "node_modules/a": {} } }"#,
    )
    .unwrap();

    assert_eq!(
        lock.packages.unwrap().keys().collect::<Vec<_>>(),
        ["node_modules/b", "node_modules/B", "node_modules/a"]
    );
}

#[test]
fn errors_for_invalid_structure() {
    for content in [
        "",
        "[]",
        r#"{ "lockfileVersion": "three" }"#,
        r#"{ "packages": [] }"#,
        r#"{ "packages": { "node_modules/a": "1.2.3" } }"#,
        r#"{ "dependencies": { "a": "1.2.3" } }"#,
        r#"{ "dependencies": { "a": { "dependencies": { "b": "1.2.3" } } } }"#,
    ] {
        assert!(PackageLockJson::from_str(content).is_err(), "{content}");
    }
}
