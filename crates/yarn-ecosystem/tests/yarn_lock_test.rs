use serde_json::json;
use starbase_sandbox::locate_fixture;
use std::collections::BTreeMap;
use std::fs;
use std::str::FromStr;
use yarn_ecosystem::*;

const IS_NUMBER_COMMIT: &str = "98e8ff1da1a89f93d1397a24d7413ed15421c139";

// The classic and berry fixtures are the same project, written by the latest (or first) Yarn
// version that uses each lockfile version. The zpm fixtures are a subset of the entries in
// the lockfile of Yarn's own repository.
fn read_fixture(name: &str) -> String {
    fs::read_to_string(locate_fixture("yarn-lock").join(name)).unwrap()
}

fn parse(value: &str) -> YarnLock {
    YarnLock::from_str(value).unwrap()
}

fn parse_error(value: &str) -> String {
    YarnLock::from_str(value).unwrap_err().to_string()
}

fn parse_classic(value: &str) -> YarnClassicLock {
    match parse(value) {
        YarnLock::Classic(lock) => lock,
        other => panic!("expected classic, found {other:?}"),
    }
}

fn parse_berry(value: &str) -> YarnBerryLock {
    match parse(value) {
        YarnLock::Berry(lock) => lock,
        other => panic!("expected berry, found {other:?}"),
    }
}

fn parse_zpm(value: &str) -> YarnZpmLock {
    match parse(value) {
        YarnLock::Zpm(lock) => *lock,
        other => panic!("expected zpm, found {other:?}"),
    }
}

fn key(value: &str) -> YarnLockKey {
    YarnLockKey::from_str(value).unwrap()
}

fn descriptor(name: &str, range: &str) -> YarnDescriptor {
    YarnDescriptor {
        name: name.into(),
        range: Some(range.into()),
    }
}

fn locator(name: &str, reference: &str) -> YarnLocator {
    YarnLocator {
        name: name.into(),
        reference: reference.into(),
    }
}

fn version(value: &str) -> Option<Version> {
    Some(Version::parse(value).unwrap())
}

fn range(value: &str) -> VersionProtocol {
    VersionProtocol::parse(value).unwrap()
}

fn ranges<const N: usize>(values: [(&str, &str); N]) -> Option<DependenciesMap<VersionProtocol>> {
    Some(
        values
            .into_iter()
            .map(|(name, value)| (name.into(), range(value)))
            .collect(),
    )
}

fn bin(name: &str, path: &str) -> Option<BinMap> {
    Some(BinMap::from_iter([(name.into(), path.into())]))
}

mod keys {
    use super::*;

    #[test]
    fn parses_descriptors() {
        for (value, expected) in [
            ("a@^1.0.0", descriptor("a", "^1.0.0")),
            ("@a/b@npm:^1.0.0", descriptor("@a/b", "npm:^1.0.0")),
            ("a@npm:b@1.0.0", descriptor("a", "npm:b@1.0.0")),
            ("a@", descriptor("a", "")),
            (
                "a@git+ssh://git@github.com/a/a.git",
                descriptor("a", "git+ssh://git@github.com/a/a.git"),
            ),
        ] {
            assert_eq!(YarnDescriptor::from_str(value).unwrap(), expected);
            assert_eq!(expected.to_string(), value);
        }
    }

    #[test]
    fn parses_descriptors_without_a_name() {
        for value in [
            "a",
            "@a/b",
            "https://example.com/a.tgz",
            "git+ssh://git@github.com/a/a.git#v1",
            "",
        ] {
            let actual = YarnDescriptor::from_str(value).unwrap();

            assert_eq!(actual.name, value);
            assert_eq!(actual.range, None);
            assert_eq!(actual.to_string(), value);
        }
    }

    #[test]
    fn parses_locators() {
        for (value, expected) in [
            ("a@npm:1.0.0", locator("a", "npm:1.0.0")),
            ("@a/b@workspace:.", locator("@a/b", "workspace:.")),
        ] {
            assert_eq!(YarnLocator::from_str(value).unwrap(), expected);
            assert_eq!(expected.to_string(), value);
        }

        assert_eq!(
            YarnLocator::from_str("@a/b").unwrap_err().to_string(),
            "expected a resolution like `name@reference`, found `@a/b`"
        );
    }

    #[test]
    fn parses_many_descriptors() {
        let value = "a@npm:^1.0.0, a@npm:>=1 <3,@a/b@workspace:*";
        let actual = key(value);

        assert_eq!(
            actual.0,
            [
                descriptor("a", "npm:^1.0.0"),
                descriptor("a", "npm:>=1 <3"),
                descriptor("@a/b", "workspace:*")
            ]
        );
        assert_eq!(
            actual.to_string(),
            "a@npm:^1.0.0, a@npm:>=1 <3, @a/b@workspace:*"
        );
    }

    #[test]
    fn keeps_trailing_spaces() {
        let value = "a@npm:^1.0.0 , a@npm:^2.0.0 ";
        let actual = key(value);

        assert_eq!(
            actual.0,
            [
                descriptor("a", "npm:^1.0.0 "),
                descriptor("a", "npm:^2.0.0 ")
            ]
        );
        assert_eq!(actual.to_string(), value);
    }

    #[test]
    fn supports_escaped_characters() {
        let value = r"a@npm:>=1\, <2, a@file:a\\b";
        let actual = key(value);

        assert_eq!(
            actual.0,
            [descriptor("a", "npm:>=1, <2"), descriptor("a", r"file:a\b")]
        );
        assert_eq!(actual.to_string(), value);

        // Not an escape
        assert_eq!(key(r"a@file:a\b").0, [descriptor("a", r"file:a\b")]);
    }
}

mod format {
    use super::*;

    #[test]
    fn detects_empty_as_classic() {
        for value in ["", "\n\n", "\u{feff}"] {
            assert_eq!(parse(value), YarnLock::Classic(YarnClassicLock::default()));
        }
    }

    #[test]
    fn detects_classic_without_a_header() {
        assert_eq!(
            parse_classic("a@1.0.0:\n  version \"1.0.0\"\n")
                .entries
                .len(),
            1
        );
    }

    // Yarn 1 always quotes a key that doesn't start with a letter
    #[test]
    fn detects_classic_with_a_metadata_package() {
        assert_eq!(
            parse_classic("\"__metadata@^1.0.0\":\n  version \"1.0.0\"\n")
                .entries
                .len(),
            1
        );
    }

    #[test]
    fn detects_berry_and_zpm_with_the_same_version() {
        assert_eq!(
            parse_berry("__metadata:\n  version: 9\n").metadata.version,
            9
        );
        assert_eq!(
            parse_zpm(r#"{ "__metadata": { "version": 9 }, "entries": {} }"#)
                .metadata
                .version,
            9
        );
    }

    #[test]
    fn detects_from_values() {
        let cases = [
            ("classic-v1.lock", "classic"),
            ("berry-v4.lock", "berry"),
            ("berry-v10.lock", "berry"),
            ("zpm-v9.lock", "zpm"),
            ("zpm-v10.lock", "zpm"),
        ];

        for (name, format) in cases {
            let lock = parse(&read_fixture(name));
            let value = serde_json::to_value(&lock).unwrap();
            let actual = YarnLock::from_value(value.clone()).unwrap();

            assert_eq!(serde_json::from_value::<YarnLock>(value).unwrap(), actual);

            match (lock, actual) {
                (YarnLock::Classic(lock), YarnLock::Classic(actual)) => {
                    assert_eq!(format, "classic");
                    assert_eq!(actual.entries, lock.entries);

                    // These are comments
                    assert_eq!(lock.lockfile_version, Some(1));
                    assert_eq!(actual.lockfile_version, None);
                }
                (lock, actual) => {
                    assert_eq!(
                        format,
                        if matches!(lock, YarnLock::Berry(_)) {
                            "berry"
                        } else {
                            "zpm"
                        }
                    );
                    assert_eq!(actual, lock);
                }
            }
        }
    }

    #[test]
    fn errors_for_each_format() {
        assert!(matches!(
            YarnLock::from_str("a@1.0.0:\n  version\n"),
            Err(YarnLockError::Classic(_))
        ));
        assert!(matches!(
            YarnLock::from_str("__metadata:\n  version: foo\n"),
            Err(YarnLockError::Berry(_))
        ));
        assert!(matches!(
            YarnLock::from_str("{"),
            Err(YarnLockError::Zpm(_))
        ));
    }
}

mod classic {
    use super::*;

    fn parse_entry(value: &str) -> YarnClassicEntry {
        let mut lock = parse_classic(value);

        assert_eq!(lock.entries.len(), 1);

        lock.entries.pop().unwrap().1
    }

    #[test]
    fn parses() {
        let lock = parse_classic(&read_fixture("classic-v1.lock"));

        assert_eq!(lock.lockfile_version, Some(1));
        assert_eq!(lock.yarn_version, None);
        assert_eq!(lock.node_version, None);
        assert_eq!(lock.entries.len(), 38);

        // Scopes
        assert_eq!(
            lock.entries[&key("@types/node@18.19.0")],
            YarnClassicEntry {
                version: version("18.19.0"),
                resolved: Some("https://registry.yarnpkg.com/@types/node/-/node-18.19.0.tgz#e86ce256c46661016fa83360bf8738eb4efdc88c".into()),
                integrity: Some("sha512-667KNhaD7U29mT5wf+TZUnrzPrlL2GNQ5N0BMjO2oNULhBxX0/FKCkm6JMu0Jh7Z+1LwUlR21ekd7KhIboNFNw==".into()),
                dependencies: ranges([("undici-types", "~5.26.4")]),
                ..Default::default()
            }
        );

        // Optional dependencies
        let lightningcss = &lock.entries[&key("lightningcss@1.22.1")];

        assert_eq!(
            lightningcss.dependencies,
            ranges([("detect-libc", "^1.0.3")])
        );
        assert_eq!(
            lightningcss.optional_dependencies.as_ref().unwrap().len(),
            9
        );

        // Aliases
        let left_pad = &lock.entries[&key("left-pad-alias@npm:left-pad@1.3.0")];

        assert_eq!(left_pad.name, None);
        assert_eq!(left_pad.version, version("1.3.0"));

        // Git
        let is_number = &lock.entries[&key(&format!(
            "is-number@github:jonschlinkert/is-number#{IS_NUMBER_COMMIT}"
        ))];

        assert_eq!(
            is_number.resolved,
            Some(format!(
                "https://codeload.github.com/jonschlinkert/is-number/tar.gz/{IS_NUMBER_COMMIT}"
            ))
        );
        assert_eq!(is_number.integrity, None);

        // Folders
        assert_eq!(
            lock.entries[&key("local-dir@file:./vendor/local-dir")],
            YarnClassicEntry {
                version: version("0.1.0"),
                dependencies: ranges([("ms", "2.0.0")]),
                ..Default::default()
            }
        );
        assert_eq!(
            lock.entries[&key("local-link@link:./vendor/local-link")],
            YarnClassicEntry {
                version: version("0.0.0"),
                uid: Some("".into()),
                ..Default::default()
            }
        );
    }

    // The output of `bun install --yarn`, and the same as `bun ./bun.lockb`
    #[test]
    fn parses_bun() {
        let lock = parse_classic(&read_fixture("classic-bun.lock"));

        assert_eq!(lock.lockfile_version, Some(1));
        assert_eq!(lock.entries.len(), 20);

        // Workspaces
        assert_eq!(
            lock.entries[&key("@fixture/b@packages/b, @fixture/b@workspace:*")],
            YarnClassicEntry {
                resolved: Some("workspace:packages/b".into()),
                dependencies: ranges([("argparse", "^2.0.1")]),
                dev_dependencies: ranges([("which", "^1.3.1")]),
                ..Default::default()
            }
        );

        // Catalogs, which are not quoted
        assert_eq!(
            lock.entries[&key("argparse@catalog:legacy")].version,
            version("1.0.10")
        );
        assert_eq!(
            lock.entries[&key("picocolors@npm:picocolors@^1.1.1, picocolors@catalog:")].version,
            version("1.1.1")
        );

        // Git
        let is_number = &lock.entries[&key(&format!(
            "is-number@github:jonschlinkert/is-number#{IS_NUMBER_COMMIT}"
        ))];

        assert_eq!(is_number.version, None);
        assert_eq!(
            is_number.resolved,
            Some("github:jonschlinkert/is-number#98e8ff1".into())
        );
    }

    // Bun can resolve the same descriptor to multiple versions
    #[test]
    fn keeps_duplicate_entries() {
        let lock = parse_classic(
            "\"@fastify/busboy@^2.0.0\":\n  version \"2.0.0\"\n  integrity sha512-a\n\nb@^1.0.0:\n  version \"1.0.0\"\n\n\"@fastify/busboy@^2.0.0\":\n  version \"2.1.0\"\n  integrity sha512-b\n",
        );
        let busboy = key("@fastify/busboy@^2.0.0");

        assert_eq!(
            lock.entries.keys().cloned().collect::<Vec<_>>(),
            [busboy.clone(), key("b@^1.0.0")]
        );
        assert_eq!(lock.entries[&busboy].version, version("2.0.0"));
        assert_eq!(
            lock.duplicate_entries,
            [(
                busboy,
                YarnClassicEntry {
                    version: version("2.1.0"),
                    integrity: Some("sha512-b".into()),
                    ..Default::default()
                }
            )]
        );

        // Only kept when serialized to text
        let json = serde_json::to_string(&lock).unwrap();
        let from_json = serde_json::from_str::<YarnClassicLock>(&json).unwrap();

        assert_eq!(from_json.entries, lock.entries);
        assert_eq!(from_json.duplicate_entries, lock.duplicate_entries);
    }

    #[test]
    fn parses_header_versions() {
        let lock = parse_classic(
            "# THIS IS AN AUTOGENERATED FILE. DO NOT EDIT THIS FILE DIRECTLY.\n# yarn lockfile v1\n# yarn v0.28.4\n# node v8.1.0\n\n\na@1.0.0:\n  version \"1.0.0\"\n\n# yarn v1.0.0\n",
        );

        assert_eq!(lock.lockfile_version, Some(1));
        assert_eq!(lock.yarn_version, Some("0.28.4".into()));
        assert_eq!(lock.node_version, Some("8.1.0".into()));
    }

    #[test]
    fn parses_all_fields() {
        assert_eq!(
            parse_entry(
                r#"# yarn lockfile v1

"git+ssh://git@github.com/a/b.git#v1", "b@git+ssh://git@github.com/a/b.git#v1":
  name b
  version "1.0.0"
  uid abc123
  resolved "git+ssh://git@github.com/a/b.git#abc123"
  integrity sha512-abc==
  registry yarn
  dependencies:
    "@c/d" "^1.0.0"
  optionalDependencies:
    e "npm:f@*"
  permissions:
    scripts true
    other false
  prebuiltVariants:
    darwin-x64-57 "123abc"
  custom "value"
"#
            ),
            YarnClassicEntry {
                name: Some("b".into()),
                version: version("1.0.0"),
                uid: Some("abc123".into()),
                resolved: Some("git+ssh://git@github.com/a/b.git#abc123".into()),
                integrity: Some("sha512-abc==".into()),
                registry: Some("yarn".into()),
                dependencies: ranges([("@c/d", "^1.0.0")]),
                dev_dependencies: None,
                optional_dependencies: ranges([("e", "npm:f@*")]),
                permissions: Some(BTreeMap::from_iter([
                    ("other".into(), false),
                    ("scripts".into(), true)
                ])),
                prebuilt_variants: Some(BTreeMap::from_iter([(
                    "darwin-x64-57".into(),
                    "123abc".into()
                )])),
                other_fields: FromIterator::from_iter([("custom".into(), json!("value"))]),
            }
        );
    }

    #[test]
    fn supports_many_keys() {
        let lock = parse_classic(
            "a@^1.0.0, \"a@>=1, <2\",a@1.x:\n  version \"1.0.0\"\n\"b@1\" , b@2:\n  version \"2.0.0\"",
        );

        assert_eq!(
            lock.entries
                .keys()
                .map(|key| key.0.clone())
                .collect::<Vec<_>>(),
            [
                vec![
                    descriptor("a", "^1.0.0"),
                    // Commas only separate keys when not in quotes
                    descriptor("a", ">=1, <2"),
                    descriptor("a", "1.x")
                ],
                vec![descriptor("b", "1"), descriptor("b", "2")]
            ]
        );
    }

    #[test]
    fn supports_escaped_strings() {
        assert_eq!(
            parse_entry(
                r#""a@file:c:\\a\"b\u0041":
  version "1.0.0"
  resolved "c:\\a\"b\u0041""#
            )
            .resolved,
            Some("c:\\a\"bA".into())
        );
    }

    #[test]
    fn supports_colons_before_values() {
        assert_eq!(
            parse_entry("a@1:\n  version: \"1.0.0\"\n").version,
            version("1.0.0")
        );
    }

    #[test]
    fn supports_colons_in_keys() {
        for (value, expected) in [
            ("a@workspace:*:", "a@workspace:*"),
            ("a@catalog::", "a@catalog:"),
            ("a@catalog:, a@link:b, a@^1:", "a@catalog:, a@link:b, a@^1"),
        ] {
            let lock = parse_classic(&format!("{value}\n  version \"1.0.0\"\n"));

            assert_eq!(lock.entries.keys().collect::<Vec<_>>(), [&key(expected)]);
            assert_eq!(lock.entries[0].version, version("1.0.0"));
        }
    }

    #[test]
    fn supports_repeated_maps() {
        let entry = parse_entry(
            "a@1:\n  dependencies:\n    b \"^1.0.0\"\n  optionalDependencies:\n    c \"^1.0.0\"\n  dependencies:\n    d \"^1.0.0\"\n",
        );

        assert_eq!(
            entry.dependencies,
            ranges([("b", "^1.0.0"), ("d", "^1.0.0")])
        );
        assert_eq!(entry.optional_dependencies, ranges([("c", "^1.0.0")]));
    }

    #[test]
    fn supports_comments_and_empty_lines() {
        let entry = parse_entry(
            "a@1: # one\n# two\n  version \"1.0.0\" # three\n\n      # four\n  dependencies:\n\n    b \"^2.0.0\"\n   \n    c \"^3.0.0\"\n  resolved \"d\"\n#five",
        );

        assert_eq!(entry.version, version("1.0.0"));
        assert_eq!(
            entry.dependencies,
            ranges([("b", "^2.0.0"), ("c", "^3.0.0")])
        );
        assert_eq!(entry.resolved, Some("d".into()));
    }

    #[test]
    fn supports_empty_maps() {
        let entry = parse_entry("a@1:\n  dependencies:\n  version \"1.0.0\"\n");

        assert_eq!(entry.dependencies, ranges([]));
        assert_eq!(entry.version, version("1.0.0"));
    }

    #[test]
    fn supports_byte_order_marks_and_windows_newlines() {
        let content = read_fixture("classic-v1.lock");
        let windows = format!("\u{feff}{}", content.replace('\n', "\r\n"));

        assert_eq!(parse(&windows), parse(&content));
    }

    #[test]
    fn skips_invalid_versions() {
        assert_eq!(parse_entry("a@1:\n  version \"foo\"\n").version, None);
    }

    #[test]
    fn errors_with_the_location() {
        for (value, error) in [
            (
                "a@1:\n  version \"1.0.0\n",
                "expected a value at line 2 column 11",
            ),
            ("a@1:\n  version\n", "expected a value at line 2 column 10"),
            (
                "a@1:\n    version \"1.0.0\"\n",
                "expected less indentation at line 2 column 5",
            ),
            (
                "a@1:\n   version \"1.0.0\"\n",
                "expected less indentation at line 2 column 4",
            ),
            (
                "a@1:\n  version \"1.0.0\"\n<<<<<<< HEAD\n",
                "expected a key at line 3 column 1",
            ),
            (
                "a@1:\n  version \"1.0.0\"\n=======\n",
                "expected a key at line 3 column 1",
            ),
        ] {
            assert_eq!(parse_error(value), error, "{value}");
        }
    }

    #[test]
    fn errors_with_the_entry() {
        assert_eq!(
            parse_error("a@1, a@2:\n  version \"1.0.0\"\n  dependencies \"b\"\n"),
            "invalid type: string \"b\", expected a map in `a@1, a@2`"
        );
        assert_eq!(
            parse_error("a@1 \"b@1\"\n"),
            "invalid type: string \"b@1\", expected struct YarnClassicEntry in `a@1`"
        );
    }
}

mod berry {
    use super::*;

    const HEADER: &str = "__metadata:\n  version: 4\n  cacheKey: 7\n\n";

    fn assert_fixture(name: &str, lockfile_version: u32, cache_key: &str) -> YarnBerryLock {
        let content = read_fixture(name);
        let lock = parse_berry(&content);

        assert_eq!(lock.metadata.version, lockfile_version);
        assert_eq!(lock.metadata.cache_key, Some(cache_key.into()));
        assert!(lock.metadata.other_fields.is_empty());
        assert_eq!(lock.entries.len(), 58);

        // Nothing is lost
        let mut value: serde_json::Value = serde_norway::from_str(&content).unwrap();
        value["__metadata"]["cacheKey"] = json!(cache_key);

        assert_eq!(serde_json::to_value(&lock).unwrap(), value);
        assert_eq!(
            YarnBerryLock::from_str(&serde_norway::to_string(&lock).unwrap()).unwrap(),
            lock
        );

        // Workspaces
        let root = &lock.entries[&key("lockfile-fixture@workspace:.")];

        assert_eq!(root.version, version("0.0.0-use.local"));
        assert_eq!(root.resolution, locator("lockfile-fixture", "workspace:."));
        assert_eq!(root.language_name, Some("unknown".into()));
        assert_eq!(root.link_type, LinkType::Soft);

        let meta = root.dependencies_meta.as_ref().unwrap();

        assert_eq!(meta["fsevents"].optional, Some(true));
        assert_eq!(meta["lightningcss"].built, Some(false));

        // Aliases
        let left_pad = &lock.entries[&key("left-pad-alias@npm:left-pad@1.3.0")];

        assert_eq!(left_pad.resolution, locator("left-pad", "npm:1.3.0"));
        assert_eq!(left_pad.link_type, LinkType::Hard);

        // Git
        assert_eq!(
            lock.entries[&key(&format!(
                "is-number@github:jonschlinkert/is-number#{IS_NUMBER_COMMIT}"
            ))]
                .resolution,
            locator(
                "is-number",
                &format!(
                    "https://github.com/jonschlinkert/is-number.git#commit={IS_NUMBER_COMMIT}"
                )
            )
        );

        // Peers
        let zustand = &lock.entries[&key("zustand@npm:4.4.7")];

        assert_eq!(
            zustand.peer_dependencies,
            ranges([
                ("@types/react", ">=16.8"),
                ("immer", ">=9.0"),
                ("react", ">=16.8")
            ])
        );
        assert_eq!(
            zustand.peer_dependencies_meta.as_ref().unwrap()["immer"].optional,
            Some(true)
        );

        // Bins
        assert_eq!(
            lock.entries[&key("detect-libc@npm:^1.0.3")].bin,
            bin("detect-libc", "./bin/detect-libc.js")
        );

        lock
    }

    fn assert_conditions(lock: &YarnBerryLock, conditions: Option<&str>) {
        assert_eq!(
            lock.entries[&key("lightningcss-linux-x64-gnu@npm:1.22.1")]
                .conditions
                .as_deref(),
            conditions
        );
    }

    #[test]
    fn parses_v4() {
        let lock = assert_fixture("berry-v4.lock", 4, "7");

        assert_conditions(&lock, None);

        let workspace = &lock.entries[&key("@fixture/b@1.0.0, @fixture/b@workspace:packages/b")];

        assert_eq!(workspace.dependencies, ranges([("is-even", "1.0.0")]));

        assert_eq!(
            lock.entries[&key("typescript@patch:typescript@4.1.3#builtin<compat/typescript>")]
                .resolution,
            locator(
                "typescript",
                "patch:typescript@npm%3A4.1.3#builtin<compat/typescript>::version=4.1.3&hash=a45b0e"
            )
        );
    }

    #[test]
    fn parses_v5() {
        assert_conditions(
            &assert_fixture("berry-v5.lock", 5, "8"),
            Some("os=linux & cpu=x64"),
        );
    }

    #[test]
    fn parses_v6() {
        assert_conditions(
            &assert_fixture("berry-v6.lock", 6, "8"),
            Some("os=linux & cpu=x64 & libc=glibc"),
        );
    }

    #[test]
    fn parses_v7() {
        let lock = assert_fixture("berry-v7.lock", 7, "9");

        let workspace =
            &lock.entries[&key("@fixture/b@npm:1.0.0, @fixture/b@workspace:packages/b")];

        assert_eq!(workspace.dependencies, ranges([("is-even", "npm:1.0.0")]));
    }

    #[test]
    fn parses_v8() {
        assert_fixture("berry-v8.lock", 8, "10c0");
    }

    #[test]
    fn parses_v9() {
        assert_fixture("berry-v9.lock", 9, "10c0");
    }

    #[test]
    fn parses_v10() {
        let lock = assert_fixture("berry-v10.lock", 10, "10c0");

        assert!(
            lock.entries[&key("ms@npm:2.0.0")]
                .checksum
                .as_ref()
                .unwrap()
                .starts_with("10c0/")
        );
    }

    #[test]
    fn supports_numbers_without_quotes() {
        let lock = parse_berry(&format!(
            "{HEADER}\"a@npm:1\":\n  version: 1.0.0\n  resolution: \"a@npm:1.0.0\"\n  dependencies:\n    b: 5.10\n    c: 17\n  peerDependencies:\n    d: 1.20\n  languageName: node\n  linkType: hard\n"
        ));
        let entry = &lock.entries[&key("a@npm:1")];

        assert_eq!(entry.dependencies, ranges([("b", "5.10"), ("c", "17")]));
        assert_ne!(entry.dependencies, ranges([("b", "5.1"), ("c", "17")]));
        assert_eq!(entry.peer_dependencies, ranges([("d", "1.20")]));
    }

    // With and without a `?`, as older versions of Yarn didn't write it
    #[test]
    fn from_value_is_the_same_as_from_str() {
        let mut contents = (4..=10)
            .map(|version| read_fixture(&format!("berry-v{version}.lock")))
            .collect::<Vec<_>>();

        // Are not strings in a value
        contents.push(
            r#"
__metadata:
  version: 6
  cacheKey: 8

"a@npm:1":
  version: 1.0.0
  resolution: "a@npm:1.0.0"
  dependencies:
    b: 2
    c: 2.1
    d: 1.0
    2: ^2.0.0
    true: ^1.0.0
  peerDependencies:
    react: 18
  dependenciesMeta:
    2:
      optional: true
  bin:
    2: ./cli.js
  checksum: abc
  unknown: 1
"#
            .into(),
        );

        for content in contents {
            let lock = YarnBerryLock::from_str(&content).unwrap();
            let value = serde_norway::from_str::<serde_norway::Value>(&content).unwrap();

            assert_eq!(
                YarnLock::from_value(serde_json::to_value(&value).unwrap()).unwrap(),
                YarnLock::Berry(lock.clone())
            );
            assert_eq!(YarnBerryLock::from_value(value).unwrap(), lock);
        }
    }

    #[test]
    fn supports_long_keys() {
        let long_key = (0..100)
            .map(|index| format!("package-name@npm:^1.0.{index}"))
            .collect::<Vec<_>>()
            .join(", ");
        let entry = "  version: 1.1.0\n  resolution: \"package-name@npm:1.1.0\"\n  languageName: node\n  linkType: hard\n";

        for content in [
            format!("{HEADER}\"{long_key}\":\n{entry}\n\"z@npm:1\":\n{entry}"),
            format!("{HEADER}? \"{long_key}\"\n:\n{entry}\n\"z@npm:1\":\n{entry}"),
        ] {
            for content in [content.replace('\n', "\r\n"), content] {
                let lock = parse_berry(&content);

                assert_eq!(lock.entries.len(), 2);
                assert_eq!(lock.entries[0], lock.entries[1]);
                assert_eq!(lock.entries.keys().next().unwrap().0.len(), 100);
                assert_eq!(lock.entries.keys().next().unwrap().to_string(), long_key);
            }
        }
    }

    #[test]
    fn supports_byte_order_marks_and_windows_newlines() {
        let content = read_fixture("berry-v8.lock");
        let windows = format!("\u{feff}{}", content.replace('\n', "\r\n"));

        assert_eq!(parse(&windows), parse(&content));
    }

    #[test]
    fn keeps_unknown_fields() {
        let lock = parse_berry(
            "__metadata:\n  version: 8\n  custom: 1\n\n\"a@npm:1\":\n  version: 1.0.0\n  resolution: \"a@npm:1.0.0\"\n  custom: true\n",
        );

        assert_eq!(lock.metadata.cache_key, None);
        assert_eq!(lock.metadata.other_fields["custom"], json!(1));
        assert_eq!(
            lock.entries[&key("a@npm:1")].other_fields["custom"],
            json!(true)
        );
    }

    #[test]
    fn supports_indented_lockfiles() {
        let content = read_fixture("berry-v8.lock");
        let indented = content.replace('\n', "\n    ");

        assert_eq!(parse(&indented), parse(&content));
    }

    #[test]
    fn supports_link_types() {
        for (value, link_type) in [
            ("hard", LinkType::Hard),
            ("soft", LinkType::Soft),
            ("unknown", LinkType::Hard),
        ] {
            let lock = parse_berry(&format!(
                "{HEADER}\"a@npm:1\":\n  version: 1.0.0\n  resolution: \"a@npm:1.0.0\"\n  linkType: {value}\n"
            ));

            assert_eq!(lock.entries[&key("a@npm:1")].link_type, link_type);
        }
    }

    #[test]
    fn errors_for_invalid_lockfiles() {
        assert_eq!(
            parse_error("__metadata:\n  cacheKey: 8\n"),
            "__metadata: missing field `version` at line 2 column 3"
        );
        assert_eq!(
            parse_error("__metadata:\n  version: 8\n\n\"a@npm:1\":\n  version: 1.0.0\n"),
            "a@npm:1: missing field `resolution` at line 5 column 3"
        );
        assert!(
            parse_error("__metadata:\n  version: 8\n\n\"a@npm:1\":\n  resolution: a\n")
                .contains("expected a string like `name@reference`")
        );
        assert!(
            YarnBerryLock::from_str("a: {}")
                .unwrap_err()
                .to_string()
                .contains("missing field")
        );
    }
}

mod zpm {
    use super::*;

    fn assert_fixture(name: &str, lockfile_version: u32) -> YarnZpmLock {
        let content = read_fixture(name);
        let lock = parse_zpm(&content);

        assert_eq!(lock.metadata.version, lockfile_version);
        assert_eq!(lock.metadata.cache_key, None);
        assert_eq!(lock.islands, None);
        assert!(lock.other_fields.is_empty());

        // Nothing is lost, including the order
        assert_eq!(
            serde_json::to_string_pretty(&lock).unwrap(),
            content.trim_end()
        );

        // Platforms
        let lightningcss = lock
            .entries
            .iter()
            .find(|(key, _)| key.0[0].name == "lightningcss-linux-x64-musl")
            .unwrap()
            .1;

        assert_eq!(lightningcss.checksum, None);
        assert_eq!(
            lightningcss.resolution.requirements,
            Some(YarnZpmRequirements {
                cpu: Some(OneOrMany::Many(vec!["x64".into()])),
                os: Some(OneOrMany::Many(vec!["linux".into()])),
                libc: Some(OneOrMany::Many(vec!["musl".into()])),
            })
        );

        lock
    }

    fn assert_variants(lock: &YarnZpmLock, name: &str, count: usize) {
        let entry = &lock.entries[&key(&format!("{name}@builtin:^24.12.0"))];
        let variants = entry.resolution.variants.as_ref().unwrap();

        assert_eq!(entry.resolution.version, version("24.12.0"));
        assert_eq!(variants.len(), count);
        assert!(variants.iter().all(|variant| {
            variant.name.starts_with(name) && variant.range == Some("builtin:24.12.0".into())
        }));
    }

    fn assert_latest(lock: &YarnZpmLock) {
        assert_eq!(lock.workspaces, None);

        let project = lock.project.as_ref().unwrap();

        assert_eq!(project.workspaces, None);
        assert_eq!(
            project.dependency_overrides.as_ref().unwrap()["@types/node"],
            range("^24.10.4")
        );
        assert_eq!(
            project.workspace_profiles.as_ref().unwrap()["default"],
            YarnZpmWorkspaceProfile {
                extends: None,
                dev_dependencies: ranges([("@yarnpkg/node", "builtin:^24.12.0")]),
            }
        );

        assert_variants(lock, "@yarnpkg/node", 8);

        assert_eq!(
            lock.entries[&key("@yarnpkg/node-linux-x64-musl@builtin:24.12.0")]
                .resolution
                .bin,
            bin("node", "bin/node")
        );

        let react_redux = &lock.entries[&key("react-redux@npm:^9.3.1")].resolution;

        assert_eq!(react_redux.resolution, locator("react-redux", "npm:9.3.1"));
        assert_eq!(
            react_redux.peer_dependencies,
            ranges([
                ("@types/react", "^18.2.25 || ^19"),
                ("react", "^18.0 || ^19"),
                ("redux", "^5.0.0")
            ])
        );
        assert_eq!(
            react_redux.optional_peer_dependencies,
            Some(vec!["@types/react".into(), "redux".into()])
        );
    }

    #[test]
    fn parses_v9() {
        let lock = assert_fixture("zpm-v9.lock", 9);

        assert_eq!(lock.project, None);
        assert!(
            lock.workspaces
                .as_ref()
                .unwrap()
                .contains_key("@yarnpkg/monorepo")
        );
        assert_variants(&lock, "@builtin/node", 4);

        let vite = &lock.entries[&key("vite@npm:^7.1.7")].resolution;

        assert!(vite.dependencies.as_ref().unwrap().contains_key("fsevents"));
        assert_eq!(vite.optional_dependencies, Some(vec!["fsevents".into()]));
    }

    #[test]
    fn parses_v10() {
        let lock = assert_fixture("zpm-v10.lock", 10);

        assert_eq!(lock.workspaces, None);
        assert_eq!(
            lock.project,
            Some(YarnZpmProject {
                dependency_overrides: Some(FromIterator::from_iter([
                    (
                        "@clipanion/tools".into(),
                        range("file:scripts/@clipanion-tools.tgz")
                    ),
                    ("@types/node".into(), range("^24.10.4")),
                ])),
                ..Default::default()
            })
        );
        assert_variants(&lock, "@yarnpkg/node", 6);

        // Workspaces
        assert_eq!(
            lock.entries[&key("@yarnpkg/zpm-constraints@workspace:^")]
                .resolution
                .resolution,
            locator(
                "@yarnpkg/zpm-constraints",
                "workspace:@yarnpkg/zpm-constraints"
            )
        );
    }

    #[test]
    fn parses_v11() {
        assert_latest(&assert_fixture("zpm-v11.lock", 11));
    }

    #[test]
    fn parses_v12() {
        assert_latest(&assert_fixture("zpm-v12.lock", 12));
    }

    #[test]
    fn parses_v13() {
        assert_latest(&assert_fixture("zpm-v13.lock", 13));
    }

    #[test]
    fn supports_the_first_release() {
        let value = json!({
            "__metadata": { "version": 9, "cache_key": "a", "linker_key": "b" },
            "entries": {
                "a@npm:^1.0.0": {
                    "checksum": null,
                    "resolution": { "resolution": "a@npm:1.0.0", "version": "1.0.0" },
                    "flags": { "built": true }
                }
            }
        });
        let lock = parse_zpm(&value.to_string());

        assert_eq!(lock.metadata.other_fields["cache_key"], json!("a"));
        assert_eq!(
            lock.entries[&key("a@npm:^1.0.0")].other_fields["flags"],
            json!({ "built": true })
        );
        assert_eq!(serde_json::to_value(&lock).unwrap(), value);
    }

    #[test]
    fn supports_project_settings() {
        let value = json!({
            "__metadata": { "version": 11 },
            "project": {
                "workspaces": { "a": "abc123" },
                "catalogs": {
                    "default": { "react": "^19.0.0" },
                    "legacy": { "react": "^18.0.0" }
                },
                "dependencyOverrides": { "a/b": "npm:c@^1.0.0", "d": "-" },
                "packageExtensions": {
                    "e@npm:*": {
                        "dependencies": { "f": "^1.0.0" },
                        "peerDependencies": { "g": "*" },
                        "peerDependenciesMeta": { "g": { "optional": true } }
                    }
                },
                "workspaceProfiles": {
                    "default": { "extends": ["base"], "devDependencies": { "h": "^1.0.0" } }
                },
                "engines": { "node": "^24.0.0" }
            },
            "entries": {}
        });
        let lock = parse_zpm(&value.to_string());
        let project = lock.project.as_ref().unwrap();

        assert_eq!(
            project.catalogs.as_ref().unwrap()["legacy"]["react"],
            range("^18.0.0")
        );
        assert_eq!(
            project.package_extensions.as_ref().unwrap()["e@npm:*"],
            YarnZpmPackageExtension {
                dependencies: ranges([("f", "^1.0.0")]),
                peer_dependencies: ranges([("g", "*")]),
                peer_dependencies_meta: Some(FromIterator::from_iter([(
                    "g".into(),
                    PeerDependencyMetaField {
                        optional: Some(true)
                    }
                )])),
            }
        );
        assert_eq!(
            project.engines,
            Some(EnginesMap::from_iter([("node".into(), range("^24.0.0"))]))
        );
        assert!(project.other_fields.is_empty());
        assert_eq!(serde_json::to_value(&lock).unwrap(), value);
    }

    #[test]
    fn supports_islands() {
        let value = json!({
            "__metadata": { "version": 13 },
            "entries": {},
            "islands": {
                "python": {
                    "six@pypi:>=1.16\\, <2": {
                        "checksum": "abc123",
                        "resolution": { "resolution": "six@pypi:1.16.0", "version": "1.16.0" }
                    }
                }
            },
            "__islandHashes": { "python": "def456" }
        });
        let lock = parse_zpm(&value.to_string());
        let (name, entry) = lock.islands.as_ref().unwrap()["python"].first().unwrap();

        assert_eq!(name.0, [descriptor("six", "pypi:>=1.16, <2")]);
        assert_eq!(entry.checksum, Some("abc123".into()));
        assert_eq!(entry.resolution.version, version("1.16.0"));
        assert_eq!(lock.island_hashes.as_ref().unwrap()["python"], "def456");
        assert_eq!(serde_json::to_value(&lock).unwrap(), value);
    }

    #[test]
    fn supports_byte_order_marks() {
        let content = read_fixture("zpm-v13.lock");

        assert_eq!(parse(&format!("\u{feff}{content}")), parse(&content));
    }

    #[test]
    fn errors_for_invalid_lockfiles() {
        assert_eq!(
            parse_error(r#"{ "entries": {} }"#),
            "missing field `__metadata` at line 1 column 17"
        );
        assert!(
            parse_error(
                r#"{ "__metadata": { "version": 9 }, "entries": { "a@npm:1": { "checksum": null } } }"#
            )
            .contains("missing field `resolution`")
        );
    }
}
