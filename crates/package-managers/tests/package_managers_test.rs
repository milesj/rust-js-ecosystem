use nodejs_package_managers::*;
use rustc_hash::FxHashMap;

fn dep(
    name: &str,
    version: Option<&str>,
    integrity: Option<&str>,
    dependencies: &[(&str, &str)],
) -> LockfileDependency {
    LockfileDependency {
        name: name.into(),
        version: version.map(|version| version.into()),
        integrity: integrity.map(|integrity| integrity.into()),
        dependencies: FxHashMap::from_iter(
            dependencies
                .iter()
                .map(|(name, range)| (name.to_string(), range.to_string())),
        ),
    }
}

mod npm {
    use super::*;
    use nodejs_package_managers::npm::PackageLockJson;

    #[test]
    fn parses_packages() {
        let content = r#"{
  "name": "root",
  "lockfileVersion": 3,
  "packages": {
    "": { "name": "root", "workspaces": ["packages/*"], "dependencies": { "@scope/a": "^1.0.0" } },
    "node_modules/@scope/a": { "resolved": "packages/a", "link": true },
    "packages/a": {
      "name": "@scope/a",
      "version": "1.0.0",
      "dependencies": { "b": "^2.0.0" },
      "devDependencies": { "c": "^3.0.0" }
    },
    "packages/d": { "version": "0.1.0" },
    "packages/no-version": {},
    "node_modules/b": {
      "version": "2.1.0",
      "integrity": "sha512-b",
      "optionalDependencies": { "fsevents": "^2.3.0" }
    },
    "node_modules/b/node_modules/@types/c": { "version": "3.0.0", "integrity": "sha512-c" },
    "node_modules/alias": { "name": "real-name", "version": "1.0.0", "integrity": "sha512-r" },
    "node_modules/git": { "version": "1.2.3", "resolved": "git+ssh://git@github.com/a/b.git#abc" }
  }
}"#;

        assert_eq!(
            PackageLockJson::parse(content).unwrap(),
            [
                dep(
                    "@scope/a",
                    Some("1.0.0"),
                    None,
                    &[("b", "^2.0.0"), ("c", "^3.0.0")]
                ),
                dep("d", Some("0.1.0"), None, &[]),
                dep("no-version", None, None, &[]),
                dep(
                    "b",
                    Some("2.1.0"),
                    Some("sha512-b"),
                    &[("fsevents", "^2.3.0")]
                ),
                dep("@types/c", Some("3.0.0"), Some("sha512-c"), &[]),
                dep("real-name", Some("1.0.0"), Some("sha512-r"), &[]),
                dep("git", Some("1.2.3"), None, &[]),
            ]
        );
    }

    #[test]
    fn parses_v1_dependencies() {
        let content = r#"{
  "lockfileVersion": 1,
  "dependencies": {
    "a": {
      "version": "1.0.0",
      "integrity": "sha512-a",
      "requires": { "b": "^2.0.0" },
      "dependencies": { "b": { "version": "2.0.0", "integrity": "sha512-b2" } }
    },
    "b": { "version": "1.0.0", "integrity": "sha512-b1" },
    "alias": { "version": "npm:real-name@1.0.0" },
    "local": { "version": "file:packages/local" }
  }
}"#;

        assert_eq!(
            PackageLockJson::parse(content).unwrap(),
            [
                dep("a", Some("1.0.0"), Some("sha512-a"), &[("b", "^2.0.0")]),
                dep("b", Some("2.0.0"), Some("sha512-b2"), &[]),
                dep("b", Some("1.0.0"), Some("sha512-b1"), &[]),
                dep("real-name", Some("1.0.0"), None, &[]),
                dep("local", None, None, &[]),
            ]
        );
    }

    #[test]
    fn supports_byte_order_marks() {
        assert_eq!(PackageLockJson::parse("\u{feff}{}").unwrap(), []);
    }
}

mod pnpm {
    use super::*;
    use nodejs_package_managers::pnpm::{PnpmLockYaml, PnpmWorkspaceYaml};
    use std::str::FromStr;

    #[test]
    fn parses_v5_keys() {
        let content = r#"lockfileVersion: 5.4

packages:

  /@babel/core/7.17.2:
    resolution: {integrity: sha512-core}
    dependencies:
      debug: 4.3.4

  /@babel/plugin/7.16.7_@babel+core@7.17.2:
    resolution: {integrity: sha512-plugin}
    dependencies:
      '@babel/core': 7.17.2

  registry.npmmirror.com/lodash/4.17.21:
    resolution: {integrity: sha512-lodash, tarball: https://registry.npmmirror.com/lodash/-/lodash-4.17.21.tgz}

  github.com/owner/repo/abc123:
    resolution: {tarball: https://codeload.github.com/owner/repo/tar.gz/abc123}
    name: repo-name
    version: 1.0.0

  file:packages/local:
    resolution: {directory: packages/local, type: directory}
    name: local
    version: 0.0.0
"#;

        assert_eq!(
            PnpmLockYaml::parse(content).unwrap(),
            [
                dep(
                    "@babel/core",
                    Some("7.17.2"),
                    Some("sha512-core"),
                    &[("debug", "4.3.4")]
                ),
                dep(
                    "@babel/plugin",
                    Some("7.16.7"),
                    Some("sha512-plugin"),
                    &[("@babel/core", "7.17.2")]
                ),
                dep("lodash", Some("4.17.21"), Some("sha512-lodash"), &[]),
                dep("repo-name", Some("1.0.0"), None, &[]),
                dep("local", Some("0.0.0"), None, &[]),
            ]
        );
    }

    #[test]
    fn parses_v6_keys() {
        let content = r#"lockfileVersion: '6.0'

packages:

  /@jest/core@29.7.0(ts-node@10.9.1):
    resolution: {integrity: sha512-jest}
    dependencies:
      ts-node: 10.9.1(typescript@5.0.4)

  /is-odd@3.0.1:
    resolution: {integrity: sha512-odd}
    optionalDependencies:
      fsevents: 2.3.3

  /my-git@github.com/owner/repo/abc123:
    resolution: {commit: abc123, repo: https://github.com/owner/repo.git, type: git}
    name: my-git
    version: 2.0.0
"#;

        assert_eq!(
            PnpmLockYaml::parse(content).unwrap(),
            [
                dep(
                    "@jest/core",
                    Some("29.7.0"),
                    Some("sha512-jest"),
                    &[("ts-node", "10.9.1(typescript@5.0.4)")]
                ),
                dep(
                    "is-odd",
                    Some("3.0.1"),
                    Some("sha512-odd"),
                    &[("fsevents", "2.3.3")]
                ),
                dep("my-git", Some("2.0.0"), Some("abc123"), &[]),
            ]
        );
    }

    #[test]
    fn parses_v9_snapshots_and_both_documents() {
        let content = r#"---
lockfileVersion: '9.0'

importers:

  .:
    packageManagerDependencies:
      pnpm:
        specifier: 10.0.0
        version: 10.0.0

packages:

  pnpm@10.0.0:
    resolution: {integrity: sha512-pnpm}

snapshots:

  pnpm@10.0.0: {}

---
lockfileVersion: '9.0'

importers:

  .:
    dependencies:
      use-sync-external-store:
        specifier: 1.2.0
        version: 1.2.0(react@18.2.0)

packages:

  use-sync-external-store@1.2.0:
    resolution: {integrity: sha512-use}
    peerDependencies:
      react: ^16.8.0 || ^17.0.0 || ^18.0.0

  react@18.2.0:
    resolution: {integrity: sha512-react}

  is-number@https://codeload.github.com/owner/is-number/tar.gz/abc123:
    resolution: {tarball: https://codeload.github.com/owner/is-number/tar.gz/abc123}
    version: 7.0.0

  local@file:packages/(group)/local:
    resolution: {directory: packages/(group)/local, type: directory}

snapshots:

  use-sync-external-store@1.2.0(react@17.0.2):
    dependencies:
      react: 17.0.2

  use-sync-external-store@1.2.0(react@18.2.0):
    dependencies:
      react: 18.2.0

  react@18.2.0:
    optionalDependencies:
      fsevents: 2.3.3

  is-number@https://codeload.github.com/owner/is-number/tar.gz/abc123: {}

  local@file:packages/(group)/local(react@18.2.0):
    dependencies:
      react: 18.2.0
"#;

        assert_eq!(
            PnpmLockYaml::parse(content).unwrap(),
            [
                dep("pnpm", Some("10.0.0"), Some("sha512-pnpm"), &[]),
                dep(
                    "use-sync-external-store",
                    Some("1.2.0"),
                    Some("sha512-use"),
                    &[("react", "17.0.2")]
                ),
                dep(
                    "use-sync-external-store",
                    Some("1.2.0"),
                    Some("sha512-use"),
                    &[("react", "18.2.0")]
                ),
                dep(
                    "react",
                    Some("18.2.0"),
                    Some("sha512-react"),
                    &[("fsevents", "2.3.3")]
                ),
                dep("is-number", Some("7.0.0"), None, &[]),
                dep("local", None, None, &[("react", "18.2.0")]),
            ]
        );
    }

    #[test]
    fn parses_workspaces() {
        let workspace = PnpmWorkspaceYaml::from_str("packages:\n  - packages/*\n").unwrap();

        assert_eq!(workspace.packages, Some(vec!["packages/*".into()]));
    }
}

mod yarn {
    use super::*;
    use nodejs_package_managers::yarn::YarnLock;

    #[test]
    fn parses_classic() {
        let content = r#"# THIS IS AN AUTOGENERATED FILE. DO NOT EDIT THIS FILE DIRECTLY.
# yarn lockfile v1


"alias@npm:real-name@^1.0.0":
  version "1.0.0"
  resolved "https://registry.yarnpkg.com/real-name/-/real-name-1.0.0.tgz"
  integrity sha512-real
  dependencies:
    b "^2.0.0"
  optionalDependencies:
    fsevents "^2.3.0"

b@^2.0.0, b@^2.1.0:
  version "2.1.0"
  integrity sha512-b

"repo@https://github.com/owner/repo.git":
  name repo-name
  version "3.0.0"
"#;

        assert_eq!(
            YarnLock::parse(content).unwrap(),
            [
                dep(
                    "real-name",
                    Some("1.0.0"),
                    Some("sha512-real"),
                    &[("b", "^2.0.0"), ("fsevents", "^2.3.0")]
                ),
                dep("b", Some("2.1.0"), Some("sha512-b"), &[]),
                dep("repo-name", Some("3.0.0"), None, &[]),
            ]
        );
    }

    #[test]
    fn parses_berry() {
        let content = r#"__metadata:
  version: 8
  cacheKey: 10c0

"alias@npm:real-name@^1.0.0":
  version: 1.0.0
  resolution: "real-name@npm:1.0.0"
  dependencies:
    b: "npm:^2.0.0"
  checksum: 10c0/abc
  languageName: node
  linkType: hard

"root@workspace:.":
  version: 0.0.0-use.local
  resolution: "root@workspace:."
  dependencies:
    real-name: "npm:^1.0.0"
  languageName: unknown
  linkType: soft
"#;

        assert_eq!(
            YarnLock::parse(content).unwrap(),
            [
                dep(
                    "real-name",
                    Some("1.0.0"),
                    Some("10c0/abc"),
                    &[("b", "npm:^2.0.0")]
                ),
                dep(
                    "root",
                    Some("0.0.0-use.local"),
                    None,
                    &[("real-name", "npm:^1.0.0")]
                ),
            ]
        );
    }

    #[test]
    fn parses_zpm() {
        let content = r#"{
  "__metadata": { "version": 9 },
  "entries": {
    "alias@npm:real-name@^1.0.0": {
      "checksum": "abc",
      "resolution": {
        "resolution": "real-name@npm:1.0.0",
        "version": "1.0.0",
        "dependencies": { "b": "npm:^2.0.0" }
      }
    }
  },
  "islands": {
    "python": {
      "six@pypi:>=1.16": {
        "checksum": "def",
        "resolution": { "resolution": "six@pypi:1.16.0", "version": "1.16.0" }
      }
    }
  }
}"#;

        assert_eq!(
            YarnLock::parse(content).unwrap(),
            [dep(
                "real-name",
                Some("1.0.0"),
                Some("abc"),
                &[("b", "npm:^2.0.0")]
            )]
        );
    }
}

mod bun {
    use super::*;
    use nodejs_package_managers::bun::{BunLock, BunLockb};

    #[test]
    fn parses_lock() {
        let content = r#"{
  "lockfileVersion": 1,
  "workspaces": {
    "": {
      "name": "root",
      "dependencies": { "a": "workspace:*", "left-pad": "^1.3.0" },
    },
    "packages/a": {
      "name": "a",
      "version": "1.0.0",
      "dependencies": { "is-odd": "^3.0.0" },
      "devDependencies": { "is-even": "^1.0.0" },
    },
  },
  "packages": {
    "a": ["a@workspace:packages/a"],
    "alias": ["real-name@1.3.0", "", {}, ""],
    "is-number": ["is-number@github:owner/is-number#abc123", {}, "owner-is-number-abc123"],
    "is-odd": ["is-odd@3.0.1", "", { "dependencies": { "is-number": "^6.0.0" }, "optionalDependencies": { "fsevents": "^2.3.0" } }, "sha512-odd"],
    "root": ["root@root:", {}],
  }
}"#;

        assert_eq!(
            BunLock::parse(content).unwrap(),
            [
                dep(
                    "a",
                    Some("1.0.0"),
                    None,
                    &[("is-odd", "^3.0.0"), ("is-even", "^1.0.0")]
                ),
                dep("real-name", Some("1.3.0"), None, &[]),
                dep("is-number", None, None, &[]),
                dep(
                    "is-odd",
                    Some("3.0.1"),
                    Some("sha512-odd"),
                    &[("is-number", "^6.0.0"), ("fsevents", "^2.3.0")]
                ),
            ]
        );
    }

    #[test]
    fn parses_lockb_text() {
        let content = r#"# THIS IS AN AUTOGENERATED FILE. DO NOT EDIT THIS FILE DIRECTLY.
# yarn lockfile v1
# bun ./bun.lockb --hash: 0123456789ABCDEF-0123456789ABCDEF-0123456789ABCDEF-0123456789ABCDEF


"@app/a@workspace:packages/a":
  version "workspace:packages/a"
  resolved "workspace:packages/a"

left-pad@^1.3.0:
  version "1.3.0"
  resolved "https://registry.npmjs.org/left-pad/-/left-pad-1.3.0.tgz"
  integrity sha512-left-pad

"@app/b@workspace:packages/b":
  version "workspace:packages/b"
  resolved "workspace:packages/b"

left-pad@^1.3.0:
  version "1.3.1"
  resolved "https://registry.npmjs.org/left-pad/-/left-pad-1.3.1.tgz"
"#;

        assert_eq!(
            BunLockb::parse(content).unwrap(),
            [
                dep("@app/a", None, None, &[]),
                dep("left-pad", Some("1.3.0"), Some("sha512-left-pad"), &[]),
                dep("@app/b", None, None, &[]),
                // The same key, with a different version
                dep("left-pad", Some("1.3.1"), None, &[]),
            ]
        );
    }
}
