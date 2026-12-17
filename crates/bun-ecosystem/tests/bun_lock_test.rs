use bun_ecosystem::*;
use serde_json::json;
use starbase_sandbox::locate_fixture;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::str::FromStr;

// These fixtures are the same project, written by Bun with each lockfile version
fn read_fixture(name: &str) -> String {
    fs::read_to_string(locate_fixture("bun-lock").join(name)).unwrap()
}

fn parse_fixture(name: &str) -> BunLock {
    BunLock::from_str(&read_fixture(name)).unwrap()
}

fn parse_package(value: serde_json::Value) -> BunLockPackage {
    BunLock::from_value(json!({
        "lockfileVersion": 1,
        "workspaces": {},
        "packages": { "pkg": value }
    }))
    .unwrap()
    .packages
    .swap_remove("pkg")
    .unwrap()
}

fn parse_error(value: serde_json::Value) -> String {
    BunLock::from_value(json!({
        "lockfileVersion": 1,
        "workspaces": {},
        "packages": { "pkg": value }
    }))
    .unwrap_err()
    .to_string()
}

fn assert_same_when_serialized(name: &str) {
    let content = read_fixture(name);
    let lock = BunLock::from_str(&content).unwrap();

    // No comments in the fixtures, so only remove trailing commas
    let mut json = content;
    json_strip_comments::strip(&mut json).unwrap();

    assert_eq!(
        serde_json::to_value(&lock).unwrap(),
        serde_json::from_str::<serde_json::Value>(&json).unwrap()
    );
}

fn assert_workspaces(lock: &BunLock) {
    assert_eq!(
        lock.workspaces.keys().collect::<Vec<_>>(),
        ["", "packages/a", "packages/b"]
    );

    let root = &lock.workspaces[""];

    assert_eq!(root.name.as_deref(), Some("lockfile-fixture"));
    assert_eq!(root.version, None);
    assert_eq!(root.dependencies.as_ref().unwrap().len(), 8);
    assert_eq!(root.dev_dependencies.as_ref().unwrap().len(), 2);
    assert_eq!(root.optional_dependencies.as_ref().unwrap().len(), 2);
    assert_eq!(
        root.dependencies.as_ref().unwrap()["argparse"],
        VersionProtocol::Catalog(Some("legacy".into()))
    );

    let a = &lock.workspaces["packages/a"];

    assert_eq!(a.name.as_deref(), Some("@fixture/a"));
    assert_eq!(a.version, Some(Version::new(1, 0, 0)));
    assert_eq!(a.bin, Some(BinField::Path("cli.js".into())));
    assert_eq!(a.peer_dependencies.as_ref().unwrap().len(), 2);
    assert_eq!(a.optional_peers, Some(vec!["base64-js".into()]));

    let b = &lock.workspaces["packages/b"];

    assert_eq!(b.version, Some(Version::parse("2.0.0-rc.1").unwrap()));
}

fn assert_settings(lock: &BunLock) {
    assert_eq!(lock.trusted_dependencies, Some(vec!["fsevents".into()]));
    assert_eq!(
        lock.overrides.as_ref().unwrap()["sprintf-js"],
        OverrideField::Version(VersionProtocol::Version(Version::new(1, 0, 3)))
    );
    assert_eq!(
        lock.catalog,
        Some(BTreeMap::from_iter([(
            "picocolors".into(),
            VersionProtocol::parse("^1.1.1").unwrap()
        )]))
    );
    assert_eq!(
        lock.catalogs,
        Some(BTreeMap::from_iter([(
            "legacy".into(),
            BTreeMap::from_iter([("argparse".into(), VersionProtocol::parse("^1.0.7").unwrap())])
        )]))
    );
    assert!(lock.other_fields.is_empty());
}

fn assert_packages(lock: &BunLock) {
    let packages = &lock.packages;

    // npm
    let fsevents = &packages["fsevents"];

    assert_eq!(fsevents.name, "fsevents");
    assert_eq!(
        fsevents.resolution,
        VersionProtocol::Version(Version::new(2, 3, 3))
    );
    assert_eq!(fsevents.registry.as_deref(), Some(""));
    assert_eq!(
        fsevents.info.as_ref().unwrap().os,
        Some(OneOrMany::One("darwin".into()))
    );
    assert_eq!(fsevents.tag, None);
    assert!(fsevents.integrity.as_ref().unwrap().starts_with("sha512-"));

    // npm, with an alias
    assert_eq!(packages["colors-alias"].name, "picocolors");
    assert_eq!(packages["colors-alias"], packages["picocolors"]);

    // npm, with a bin
    assert_eq!(
        packages["which"].info.as_ref().unwrap().bin,
        Some(BinField::Map(BinMap::from_iter([(
            "node-which".into(),
            PathBuf::from("./bin/node-which")
        )])))
    );

    // npm, when nested
    assert_eq!(packages["argparse"].name, "argparse");
    assert_eq!(packages["@fixture/b/argparse"].name, "argparse");
    assert_ne!(
        packages["argparse"].resolution,
        packages["@fixture/b/argparse"].resolution
    );

    // Workspace
    assert_eq!(packages["@fixture/a"].name, "@fixture/a");
    assert_eq!(
        packages["@fixture/a"].resolution,
        VersionProtocol::Workspace(WorkspaceProtocol::File("packages/a".into()))
    );

    // Folder
    let folder = &packages["@fixture/folder"];

    assert_eq!(
        folder.resolution,
        VersionProtocol::File("libs/folder".into())
    );
    assert_eq!(folder.registry, None);
    assert_eq!(
        folder.info.as_ref().unwrap().dependencies,
        Some(BTreeMap::from_iter([(
            "base64-js".into(),
            VersionProtocol::parse("^1.5.1").unwrap()
        )]))
    );

    // Tarball
    let cookie = &packages["cookie"];

    assert_eq!(
        cookie.resolution,
        VersionProtocol::Url("https://registry.npmjs.org/cookie/-/cookie-0.6.0.tgz".into())
    );
    assert_eq!(cookie.registry, None);
    assert_eq!(cookie.info, Some(BunLockPackageInfo::default()));
    assert_eq!(cookie.tag, None);

    // GitHub
    let is_number = &packages["is-number"];

    assert_eq!(
        is_number.resolution,
        VersionProtocol::Git {
            reference: Some("98e8ff1".into()),
            url: "github:jonschlinkert/is-number".into(),
        }
    );
    assert_eq!(is_number.registry, None);
    assert_eq!(
        is_number.tag.as_deref(),
        Some("jonschlinkert-is-number-98e8ff1")
    );
}

mod bun_lock {
    use super::*;

    #[test]
    fn can_parse_empty() {
        let lock =
            BunLock::from_str(r#"{ "lockfileVersion": 1, "workspaces": { "": {} } }"#).unwrap();

        assert_eq!(
            lock,
            BunLock {
                lockfile_version: 1,
                workspaces: BunLockWorkspacesMap::from_iter([(
                    String::new(),
                    BunLockWorkspace::default()
                )]),
                ..BunLock::default()
            }
        );
    }

    #[test]
    fn errors_if_missing_required_fields() {
        assert!(BunLock::from_str("").is_err());
        assert!(BunLock::from_str(r#"{ "workspaces": {} }"#).is_err());
        assert!(BunLock::from_str(r#"{ "lockfileVersion": 1 }"#).is_err());
    }

    #[test]
    fn supports_comments_and_trailing_commas() {
        let lock = BunLock::from_str(
            r#"// Line
{
  "lockfileVersion": 1, /* Block */
  "workspaces": {
    "": {
      "name": "not // a comment",
    },
  },
  "trustedDependencies": [
    "a",
    // "b",
  ],
}"#,
        )
        .unwrap();

        assert_eq!(
            lock.workspaces[""].name.as_deref(),
            Some("not // a comment")
        );
        assert_eq!(lock.trusted_dependencies, Some(vec!["a".into()]));
    }

    #[test]
    fn supports_byte_order_marks() {
        let content = r#"{ "lockfileVersion": 1, "workspaces": { "": { "name": "app", }, }, }"#;

        assert_eq!(
            BunLock::from_str(&format!("\u{feff}{content}")).unwrap(),
            BunLock::from_str(content).unwrap()
        );
    }

    #[test]
    fn errors_have_the_original_position() {
        let error = BunLock::from_str(
            "{\n  // Comment\n  \"lockfileVersion\": 1,\n  \"workspaces\": [],\n}",
        )
        .unwrap_err();

        assert_eq!(error.line(), 4);
    }

    #[test]
    fn empty_trusted_dependencies_is_not_missing() {
        let lock = BunLock::from_value(json!({
            "lockfileVersion": 1,
            "workspaces": {},
            "trustedDependencies": []
        }))
        .unwrap();

        assert_eq!(lock.trusted_dependencies, Some(vec![]));
    }

    #[test]
    fn supports_package_extensions() {
        let lock = BunLock::from_value(json!({
            "lockfileVersion": 2,
            "workspaces": {},
            "packageExtensions": {
                "a@1.0.0": { "dependencies": ["b"], "optionalPeers": ["c"] }
            }
        }))
        .unwrap();

        assert_eq!(
            lock.package_extensions,
            Some(BTreeMap::from_iter([(
                "a@1.0.0".into(),
                PackageExtensionField {
                    dependencies: Some(vec!["b".into()]),
                    peer_dependencies: None,
                    optional_peers: Some(vec!["c".into()]),
                }
            )]))
        );
    }

    #[test]
    fn skips_invalid_workspace_version() {
        let lock = BunLock::from_value(json!({
            "lockfileVersion": 1,
            "workspaces": { "a": { "name": "a", "version": "invalid" } }
        }))
        .unwrap();

        assert_eq!(lock.workspaces["a"].name.as_deref(), Some("a"));
        assert_eq!(lock.workspaces["a"].version, None);
    }

    #[test]
    fn supports_other_fields() {
        let lock = BunLock::from_value(json!({
            "lockfileVersion": 1,
            "workspaces": { "": { "unknown": 1 } },
            "packages": { "a": ["a@1.0.0", "", { "unknown": 2 }, ""] },
            "unknown": 3
        }))
        .unwrap();

        assert_eq!(lock.workspaces[""].other_fields["unknown"], json!(1));
        assert_eq!(
            lock.packages["a"].info.as_ref().unwrap().other_fields["unknown"],
            json!(2)
        );
        assert_eq!(lock.other_fields["unknown"], json!(3));
    }

    mod v0 {
        use super::*;

        #[test]
        fn parses() {
            let lock = parse_fixture("v0.lock");

            assert_eq!(lock.lockfile_version, 0);
            assert_eq!(lock.config_version, None);
            assert_workspaces(&lock);
            assert_settings(&lock);
            assert_packages(&lock);

            // Workspaces have info
            let info = lock.packages["@fixture/a"].info.as_ref().unwrap();

            assert_eq!(info.dependencies.as_ref().unwrap().len(), 2);
            assert_eq!(info.peer_dependencies.as_ref().unwrap().len(), 2);
            assert_eq!(info.optional_peers, Some(vec!["base64-js".into()]));
            assert_eq!(info.bin, Some(BinField::Path("cli.js".into())));

            let info = lock.packages["@fixture/b"].info.as_ref().unwrap();

            assert_eq!(info.dev_dependencies.as_ref().unwrap().len(), 1);
        }

        #[test]
        fn serializes() {
            assert_same_when_serialized("v0.lock");
        }
    }

    mod v1 {
        use super::*;

        #[test]
        fn parses() {
            let lock = parse_fixture("v1.lock");

            assert_eq!(lock.lockfile_version, 1);
            assert_eq!(lock.config_version, None);
            assert_workspaces(&lock);
            assert_settings(&lock);
            assert_packages(&lock);

            assert_eq!(lock.packages["@fixture/a"].info, None);
            assert_eq!(lock.packages["cookie"].integrity, None);
            assert_eq!(lock.packages["is-number"].integrity, None);
        }

        #[test]
        fn serializes() {
            assert_same_when_serialized("v1.lock");
        }
    }

    mod v2 {
        use super::*;

        #[test]
        fn parses() {
            let lock = parse_fixture("v2.lock");

            assert_eq!(lock.lockfile_version, 2);
            assert_eq!(lock.config_version, Some(1));
            assert_workspaces(&lock);
            assert_settings(&lock);
            assert_packages(&lock);

            assert_eq!(lock.packages["@fixture/a"].info, None);

            // Now have an integrity
            for name in ["cookie", "is-number", "isobject"] {
                assert!(
                    lock.packages[name]
                        .integrity
                        .as_ref()
                        .unwrap()
                        .starts_with("sha512-")
                );
            }
        }

        #[test]
        fn serializes() {
            assert_same_when_serialized("v2.lock");
        }
    }

    mod v3 {
        use super::*;

        #[test]
        fn parses() {
            let lock = parse_fixture("v3.lock");

            assert_eq!(lock.lockfile_version, 3);
            assert_eq!(lock.config_version, Some(1));
            assert_workspaces(&lock);
            assert_settings(&lock);
            assert_packages(&lock);

            assert_eq!(
                lock.patched_dependencies,
                Some(BTreeMap::from_iter([(
                    "isexe@2.0.0".into(),
                    PathBuf::from("patches/isexe@2.0.0.patch")
                )]))
            );

            // Scoped overrides
            let overrides = lock.overrides.as_ref().unwrap();

            assert_eq!(
                overrides["acorn-jsx"],
                OverrideField::Scoped(BTreeMap::from_iter([
                    (".".into(), VersionProtocol::Version(Version::new(5, 3, 1))),
                    (
                        "acorn".into(),
                        VersionProtocol::Version(Version::new(8, 11, 0))
                    ),
                ]))
            );
            assert_eq!(
                overrides["which@^1.3.1"],
                OverrideField::Scoped(BTreeMap::from_iter([(
                    ".".into(),
                    VersionProtocol::Version(Version::new(1, 3, 0))
                )]))
            );
        }

        #[test]
        fn serializes() {
            assert_same_when_serialized("v3.lock");
        }
    }
}

mod bun_lock_package {
    use super::*;

    #[test]
    fn supports_custom_registry() {
        let package = parse_package(json!([
            "@scope/a@1.2.3",
            "https://npm.example.com/@scope/a/-/a-1.2.3.tgz",
            {},
            ""
        ]));

        assert_eq!(package.name, "@scope/a");
        assert_eq!(
            package.registry.as_deref(),
            Some("https://npm.example.com/@scope/a/-/a-1.2.3.tgz")
        );
        assert_eq!(package.integrity.as_deref(), Some(""));
    }

    #[test]
    fn supports_git_with_and_without_integrity() {
        let mut items = json!([
            "a@git+ssh://git@example.com/owner/a.git#da016df7",
            {},
            "da016df7"
        ]);
        let package = parse_package(items.clone());

        assert_eq!(package.name, "a");
        assert_eq!(
            package.resolution,
            VersionProtocol::Git {
                reference: Some("da016df7".into()),
                url: "git+ssh://git@example.com/owner/a.git".into(),
            }
        );
        assert_eq!(package.tag.as_deref(), Some("da016df7"));
        assert_eq!(package.integrity, None);

        items.as_array_mut().unwrap().push(json!("sha512-abc"));

        let package = parse_package(items);

        assert_eq!(package.tag.as_deref(), Some("da016df7"));
        assert_eq!(package.integrity.as_deref(), Some("sha512-abc"));
    }

    #[test]
    fn supports_tarball_with_and_without_integrity() {
        let package = parse_package(json!(["a@deps/a.tgz", {}]));

        assert_eq!(
            package.resolution,
            VersionProtocol::Path("deps/a.tgz".into())
        );
        assert_eq!(package.integrity, None);

        // Same items as git, but not a tag
        let package = parse_package(json!(["a@deps/a.tgz", {}, "sha512-abc"]));

        assert_eq!(package.tag, None);
        assert_eq!(package.integrity.as_deref(), Some("sha512-abc"));
    }

    #[test]
    fn supports_root_with_and_without_name() {
        let package = parse_package(json!(["a@root:", { "binDir": "bin" }]));

        assert_eq!(package.name, "a");
        assert_eq!(
            package.resolution,
            VersionProtocol::CustomProtocol("root".into(), "".into())
        );
        assert_eq!(package.info.unwrap().bin_dir, Some(PathBuf::from("bin")));

        let package = parse_package(json!(["@root:", {}]));

        assert_eq!(package.name, "");
        assert_eq!(
            package.resolution,
            VersionProtocol::CustomProtocol("root".into(), "".into())
        );
        assert_eq!(
            serde_json::to_value(package).unwrap(),
            json!(["@root:", {}])
        );
    }

    #[test]
    fn supports_resolutions() {
        for (value, expected) in [
            ("1.2.3", VersionProtocol::Version(Version::new(1, 2, 3))),
            (
                "1.2.3-rc.1+build",
                VersionProtocol::Version(Version::parse("1.2.3-rc.1+build").unwrap()),
            ),
            ("file:", VersionProtocol::File("".into())),
            ("file:../a", VersionProtocol::File("../a".into())),
            ("link:../..", VersionProtocol::Link("../..".into())),
            ("a.tgz", VersionProtocol::Path("a.tgz".into())),
            ("a/b.tgz", VersionProtocol::Path("a/b.tgz".into())),
            (
                "https://codeload.github.com/a/b/tar.gz/c",
                VersionProtocol::Url("https://codeload.github.com/a/b/tar.gz/c".into()),
            ),
            (
                "git+ssh://git@github.com:a/b#c",
                VersionProtocol::Git {
                    reference: Some("c".into()),
                    url: "git+ssh://git@github.com:a/b".into(),
                },
            ),
        ] {
            let package = parse_package(json!([format!("@scope/a@{value}"), {}]));

            assert_eq!(package.name, "@scope/a");
            assert_eq!(package.resolution, expected, "{value}");
            assert_eq!(package.resolution.to_string(), value);
        }
    }

    #[test]
    fn workspace_resolution_is_always_a_path() {
        for path in ["packages/a", "packages/@scope/a", "docs", "2024", "v1", "x"] {
            let id = format!("a@workspace:{path}");
            let package = parse_package(json!([id]));

            assert_eq!(
                package.resolution,
                VersionProtocol::Workspace(WorkspaceProtocol::File(path.into()))
            );
            assert_eq!(serde_json::to_value(package).unwrap(), json!([id]));
        }
    }

    #[test]
    fn supports_info() {
        let package = parse_package(json!(["a@1.0.0", "", {
            "optionalDependencies": { "b": "1" },
            "unresolved": ["b"],
            "bundled": true,
            "os": ["!win32", "!darwin"],
            "cpu": "none",
            "libc": "musl",
            "hasInstallScript": true
        }, ""]));

        assert_eq!(
            package.info.unwrap(),
            BunLockPackageInfo {
                optional_dependencies: Some(BTreeMap::from_iter([(
                    "b".into(),
                    VersionProtocol::parse("1").unwrap()
                )])),
                unresolved: Some(vec!["b".into()]),
                bundled: Some(true),
                os: Some(OneOrMany::Many(vec!["!win32".into(), "!darwin".into()])),
                cpu: Some(OneOrMany::One("none".into())),
                libc: Some(OneOrMany::One("musl".into())),
                has_install_script: Some(true),
                ..Default::default()
            }
        );
    }

    #[test]
    fn errors_for_invalid_items() {
        assert!(parse_error(json!([])).contains("starts with `name@resolution`"));
        assert!(parse_error(json!(["a"])).contains("starts with `name@resolution`"));
        assert!(parse_error(json!(["a@"])).contains("starts with `name@resolution`"));
        assert!(parse_error(json!(["@scope/a"])).contains("starts with `name@resolution`"));
        assert!(parse_error(json!(["a@1.0.0", 1])).contains("expected a string or an object"));

        // Includes the error from the nested object
        assert!(
            parse_error(json!(["a@1.0.0", "", { "bundled": "b" }, ""]))
                .contains("expected a boolean")
        );
    }
}
