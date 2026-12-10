//! Turning user-supplied names into safe SQL identifiers and literals.

/// Quote an identifier for DuckDB: `my "table"` becomes `"my ""table"""`.
pub fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Quote a string literal for DuckDB: `it's` becomes `'it''s'`.
pub fn quote_literal(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Make a readable snake_case table name from a file name, e.g.
/// `Bakery Sales (2026).csv` becomes `bakery_sales_2026`.
pub fn table_name_from(stem: &str) -> String {
    let mut out = String::with_capacity(stem.len());
    let mut last_underscore = true;
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_underscore = false;
        } else if !last_underscore {
            out.push('_');
            last_underscore = true;
        }
    }
    let trimmed = out.trim_end_matches('_');
    let name = if trimmed.is_empty() { "dataset".to_string() } else { trimmed.to_string() };
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        format!("t_{name}")
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_snake_case() {
        assert_eq!(table_name_from("Bakery Sales (2026)"), "bakery_sales_2026");
        assert_eq!(table_name_from("2026 report"), "t_2026_report");
        assert_eq!(table_name_from("---"), "dataset");
        assert_eq!(table_name_from("Café menu"), "caf_menu");
    }

    #[test]
    fn quoting_escapes() {
        assert_eq!(quote_ident("a\"b"), "\"a\"\"b\"");
        assert_eq!(quote_literal("it's"), "'it''s'");
    }
}
