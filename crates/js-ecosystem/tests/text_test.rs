use js_ecosystem::*;

#[test]
fn strips_byte_order_marks() {
    assert_eq!(strip_bom("\u{feff}{}"), "{}");
    assert_eq!(strip_bom("{}"), "{}");
    assert_eq!(strip_bom(""), "");
}

#[test]
fn splits_names() {
    for (value, expected) in [
        ("a@1.2.3", Some(("a", "1.2.3"))),
        ("@scope/a@^1.2.3", Some(("@scope/a", "^1.2.3"))),
        ("a@npm:@scope/b@1.2.3", Some(("a", "npm:@scope/b@1.2.3"))),
        ("é@1", Some(("é", "1"))),
        ("a@", Some(("a", ""))),
        ("a", None),
        ("@scope/a", None),
        ("@", None),
        ("", None),
    ] {
        assert_eq!(split_name(value), expected, "{value}");
    }
}
