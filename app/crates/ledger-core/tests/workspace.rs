use std::path::PathBuf;

use ledger_core::{Error, Workspace};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

#[test]
fn imports_csv_with_detected_types() {
    let ws = Workspace::open_in_memory().unwrap();
    let info = ws.import_file(&fixture("bakery_sales.csv")).unwrap();
    assert_eq!(info.name, "bakery_sales");
    assert_eq!(info.label, "bakery_sales.csv");
    assert_eq!(info.rows, 8);
    assert_eq!(info.columns, 5);

    let preview = ws.preview("bakery_sales", 3).unwrap();
    let types: Vec<_> = preview.columns.iter().map(|c| c.data_type.as_str()).collect();
    assert_eq!(types, ["DATE", "VARCHAR", "VARCHAR", "BIGINT", "DOUBLE"]);
    assert_eq!(preview.rows.len(), 3);
    assert_eq!(preview.total_rows, 8);
    assert_eq!(preview.rows[0][1].as_deref(), Some("Riverside"));
}

#[test]
fn reimport_gets_a_new_name() {
    let ws = Workspace::open_in_memory().unwrap();
    ws.import_file(&fixture("bakery_sales.csv")).unwrap();
    let second = ws.import_file(&fixture("bakery_sales.csv")).unwrap();
    assert_eq!(second.name, "bakery_sales_2");
    assert_eq!(ws.datasets().unwrap().len(), 2);
}

#[test]
fn profile_finds_blanks_and_duplicates() {
    let ws = Workspace::open_in_memory().unwrap();
    ws.import_file(&fixture("bakery_sales.csv")).unwrap();
    let profile = ws.profile("bakery_sales").unwrap();
    assert_eq!(profile.rows, 8);
    assert_eq!(profile.duplicate_rows, 1);
    let price = profile.columns.iter().find(|c| c.name == "price").unwrap();
    assert!((price.null_percent - 12.5).abs() < 0.01, "got {}", price.null_percent);
}

#[test]
fn rejects_unknown_tables_and_files() {
    let ws = Workspace::open_in_memory().unwrap();
    assert!(matches!(ws.preview("ledger_meta.datasets", 5), Err(Error::UnknownDataset(_))));
    assert!(matches!(ws.import_file(&fixture("missing.csv")), Err(Error::FileNotFound(_))));
}

#[test]
fn persists_between_opens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ws.duckdb");
    {
        let ws = Workspace::open(&path).unwrap();
        ws.import_file(&fixture("bakery_sales.csv")).unwrap();
    }
    let ws = Workspace::open(&path).unwrap();
    assert_eq!(ws.datasets().unwrap()[0].rows, 8);
}
