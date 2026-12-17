// Parsers don't support a byte order mark, or only in some places.
pub fn strip_bom(value: &str) -> &str {
    value.strip_prefix('\u{feff}').unwrap_or(value)
}

// Splits a `name@value`, in which the name may start with a scope's `@`.
pub fn split_name(value: &str) -> Option<(&str, &str)> {
    let index = value.char_indices().skip(1).find(|(_, ch)| *ch == '@')?.0;

    Some((&value[..index], &value[index + 1..]))
}
