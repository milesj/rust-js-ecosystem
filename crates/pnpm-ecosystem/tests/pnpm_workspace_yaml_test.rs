use pnpm_ecosystem::*;
use serde_json::json;
use starbase_sandbox::locate_fixture;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::str::FromStr;

fn version(value: &str) -> VersionProtocol {
    VersionProtocol::parse(value).unwrap()
}

fn parse(value: &str) -> PnpmWorkspaceYaml {
    PnpmWorkspaceYaml::from_str(value).unwrap()
}

fn parse_error(value: &str) -> String {
    PnpmWorkspaceYaml::from_str(value).unwrap_err().to_string()
}

fn read_fixture() -> String {
    fs::read_to_string(locate_fixture("pnpm-workspace").join("basic.yaml")).unwrap()
}

mod pnpm_workspace_yaml {
    use super::*;

    #[test]
    fn parses_all_fields() {
        let workspace = parse(&read_fixture());

        assert_eq!(
            workspace.packages.unwrap(),
            ["packages/*", "!**/fixtures/**"]
        );
        assert_eq!(
            workspace.package_configs.unwrap(),
            PackageConfigsField::Map(FromIterator::from_iter([
                (
                    "project-1".into(),
                    PackageConfig {
                        save_exact: Some(true),
                        ..Default::default()
                    }
                ),
                (
                    "project-2".into(),
                    PackageConfig {
                        hoist: Some(false),
                        modules_dir: Some("node_modules".into()),
                        save_prefix: Some("~".into()),
                        overrides: Some(FromIterator::from_iter([(
                            "typescript".into(),
                            version("5.10")
                        )])),
                        ..Default::default()
                    }
                ),
            ]))
        );
        assert_eq!(
            workspace.package_extensions.unwrap(),
            BTreeMap::from_iter([
                (
                    "react-redux".into(),
                    PackageExtensionField {
                        peer_dependencies: Some(BTreeMap::from_iter([(
                            "react-dom".into(),
                            version("*")
                        )])),
                        ..Default::default()
                    }
                ),
                (
                    "express@1".into(),
                    PackageExtensionField {
                        dependencies: Some(BTreeMap::from_iter([(
                            "typescript".into(),
                            version("5.10")
                        )])),
                        peer_dependencies_meta: Some(BTreeMap::from_iter([(
                            "request".into(),
                            PeerDependencyMetaField {
                                optional: Some(true)
                            }
                        )])),
                        ..Default::default()
                    }
                ),
            ])
        );
        assert_eq!(
            workspace.overrides.unwrap(),
            OverridesField::Map(FromIterator::from_iter([
                ("typescript".into(), version("5.10")),
                ("qar@1>zoo".into(), version("2")),
                (
                    "foo".into(),
                    VersionProtocol::Alias("npm:@myorg/foo@^1.0.0".into())
                ),
                ("bar".into(), VersionProtocol::Unknown("$bar".into())),
                ("baz".into(), VersionProtocol::Unknown("-".into())),
                ("local".into(), VersionProtocol::Link("../local".into())),
                ("react".into(), VersionProtocol::Catalog(None)),
            ]))
        );
        assert_eq!(
            workspace.registries.unwrap(),
            RegistriesMap::from_iter([
                (
                    "default".into(),
                    RegistryField::Url("https://registry.npmjs.org/".into())
                ),
                (
                    "@acme".into(),
                    RegistryField::Url("https://npm.acme.example.com/".into())
                ),
                (
                    "https://npm.work.example.com/".into(),
                    RegistryField::Config(RegistryConfig {
                        server_type: Some("artifactory".into()),
                        scopes: Some(vec!["@work".into(), "@tools".into()]),
                        prefix: Some("work".into()),
                        supports_time_field: Some(true),
                        network_concurrency: Some(8),
                        ..Default::default()
                    })
                ),
            ])
        );
        assert_eq!(
            workspace.catalog.unwrap(),
            CatalogField::Map(BTreeMap::from_iter([
                ("react".into(), version("^18.3.1")),
                ("typescript".into(), version("5.10")),
                ("vue".into(), version("3")),
            ]))
        );
        assert_eq!(
            workspace.catalogs.unwrap(),
            CatalogsMap::from_iter([
                (
                    "next".into(),
                    BTreeMap::from_iter([
                        ("react".into(), version("19")),
                        ("typescript".into(), version("6.10")),
                    ])
                ),
                (
                    "react17".into(),
                    BTreeMap::from_iter([("react".into(), version("^17.0.2"))])
                ),
            ])
        );
        assert_eq!(workspace.other_fields.len(), 2);
        assert_eq!(workspace.other_fields["nodeLinker"], json!("hoisted"));
        assert_eq!(
            workspace.other_fields["onlyBuiltDependencies"],
            json!(["esbuild"])
        );
    }

    #[test]
    fn is_same_when_serialized() {
        let workspace = parse(&read_fixture());
        let content = serde_norway::to_string(&workspace).unwrap();

        assert_eq!(parse(&content), workspace);
    }

    #[test]
    fn supports_empty_files() {
        for content in ["", "\n", "# Comment\n", "---\n", "\u{feff}"] {
            assert_eq!(parse(content), PnpmWorkspaceYaml::default());
        }
    }

    #[test]
    fn an_empty_list_is_not_the_same_as_none() {
        assert_eq!(parse("packages: []").packages, Some(vec![]));
        assert_eq!(parse("packages:").packages, None);
        assert_eq!(parse("nodeLinker: hoisted").packages, None);
    }

    #[test]
    fn supports_byte_order_marks_and_windows_newlines() {
        let content = read_fixture();

        assert_eq!(
            parse(&format!("\u{feff}---\r\n{}", content.replace('\n', "\r\n"))),
            parse(&content)
        );
    }

    #[test]
    fn can_parse_from_value() {
        let value =
            serde_norway::from_str("catalog: { vue: 3, react: ^18 }\noverrides: { foo: 1.5 }")
                .unwrap();
        let workspace = PnpmWorkspaceYaml::from_value(value).unwrap();

        assert_eq!(
            workspace.catalog.unwrap().entries(),
            &BTreeMap::from_iter([
                ("react".into(), version("^18")),
                ("vue".into(), version("3")),
            ])
        );
        assert_eq!(workspace.overrides.unwrap().rules()["foo"], version("1.5"));
        assert_eq!(
            PnpmWorkspaceYaml::from_value(serde_norway::Value::Null).unwrap(),
            PnpmWorkspaceYaml::default()
        );
    }

    #[test]
    fn supports_aliases_and_merge_keys() {
        let workspace = parse(
            r#"
catalogs:
  base: &base
    react: ^18.0.0
    vue: 3
  same: *base
  next:
    <<: *base
    react: ^19.0.0
"#,
        );
        let catalogs = workspace.catalogs.unwrap();
        let base = BTreeMap::from_iter([
            ("react".into(), version("^18.0.0")),
            ("vue".into(), version("3")),
        ]);

        assert_eq!(catalogs["base"], base);
        assert_eq!(catalogs["same"], base);
        assert_eq!(
            catalogs["next"],
            BTreeMap::from_iter([
                ("react".into(), version("^19.0.0")),
                ("vue".into(), version("3")),
            ])
        );
    }

    #[test]
    fn errors_for_invalid_shapes() {
        assert_eq!(
            parse_error("packages: { a: b }"),
            "packages: invalid type: map, expected a sequence at line 1 column 11"
        );
        assert_eq!(
            parse_error("catalogs:\n  react:\n    - react"),
            "catalogs.react: invalid type: sequence, expected a map at line 3 column 5"
        );
        // The error in the config is preserved
        assert_eq!(
            parse_error("registries:\n  https://npm.work/:\n    scopes: '@work'"),
            "registries.https://npm.work/.scopes: invalid type: string \"@work\", expected a sequence at line 3 column 13"
        );
    }
}

mod catalog {
    use super::*;

    #[test]
    fn supports_nested_entries() {
        let workspace = parse(
            r#"
catalog:
  mode: strict
  entries:
    react: ^18.3.1
    typescript: 5.10
  defaultSaveTarget: next
  unused: prune
"#,
        );
        let entries = BTreeMap::from_iter([
            ("react".into(), version("^18.3.1")),
            ("typescript".into(), version("5.10")),
        ]);

        assert_eq!(workspace.catalog.as_ref().unwrap().entries(), &entries);
        assert_eq!(
            serde_json::to_value(&workspace).unwrap(),
            json!({
                "catalog": {
                    "entries": { "react": "^18.3.1", "typescript": "~5.10" },
                    "mode": "strict",
                    "defaultSaveTarget": "next",
                    "unused": "prune"
                }
            })
        );
        assert_eq!(
            workspace.catalog.unwrap(),
            CatalogField::Config(CatalogConfig {
                entries,
                mode: Some("strict".into()),
                default_save_target: Some("next".into()),
                unused: Some("prune".into()),
            })
        );
    }

    #[test]
    fn supports_packages_with_the_same_name_as_a_field() {
        assert_eq!(
            parse("catalog: { entries: ^1.0.0, unused: 2.0.0, mode: 3 }")
                .catalog
                .unwrap(),
            CatalogField::Map(BTreeMap::from_iter([
                ("entries".into(), version("^1.0.0")),
                ("unused".into(), version("2.0.0")),
                ("mode".into(), version("3")),
            ]))
        );
    }
}

mod overrides {
    use super::*;

    #[test]
    fn supports_nested_rules() {
        let workspace =
            parse("overrides:\n  unused: ignore\n  rules:\n    typescript: 5.10\n    foo>bar: '-'");
        let rules = OverridesMap::from_iter([
            ("typescript".into(), version("5.10")),
            ("foo>bar".into(), VersionProtocol::Unknown("-".into())),
        ]);

        assert_eq!(workspace.overrides.as_ref().unwrap().rules(), &rules);
        assert_eq!(
            workspace.overrides.unwrap(),
            OverridesField::Config(OverridesConfig {
                rules,
                unused: Some("ignore".into())
            })
        );
    }

    #[test]
    fn preserves_order() {
        let overrides = parse("overrides: { c: 1.0.0, a: 1.0.0, b: 1.0.0 }")
            .overrides
            .unwrap();

        assert_eq!(
            overrides.rules().keys().collect::<Vec<_>>(),
            ["c", "a", "b"]
        );
    }
}

mod package_configs {
    use super::*;

    #[test]
    fn supports_a_list() {
        let workspace = parse(
            r#"
packageConfigs:
  - match: [project-1, project-2]
    modulesDir: node_modules
    saveExact: true
    overrides:
      typescript: 5.10
    unknown: true
"#,
        );

        assert_eq!(
            workspace.package_configs.unwrap(),
            PackageConfigsField::List(vec![PackageConfig {
                match_packages: Some(vec!["project-1".into(), "project-2".into()]),
                modules_dir: Some(PathBuf::from("node_modules")),
                save_exact: Some(true),
                overrides: Some(OverridesMap::from_iter([(
                    "typescript".into(),
                    version("5.10")
                )])),
                other_fields: FromIterator::from_iter([("unknown".into(), json!(true))]),
                ..Default::default()
            }])
        );
    }

    #[test]
    fn errors_for_other_shapes() {
        assert_eq!(
            parse_error("packageConfigs: abc"),
            "packageConfigs: invalid type: string \"abc\", expected a list or a map of package configs at line 1 column 17"
        );
    }
}
