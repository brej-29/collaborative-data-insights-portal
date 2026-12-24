//! Checks against open datasets. Expected values were worked out separately with pandas.
//! Run `app/scripts/fetch-samples.ps1` first, then `cargo test -p ledger-core --test open_data -- --ignored`.

use std::path::PathBuf;
use std::time::Instant;

use ledger_core::{Check, Meaning, MeasureChoice, Workspace};

fn load(file: &str, name: &str) -> (Workspace, Check) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples").join(file);
    let ws = Workspace::open_in_memory().unwrap();
    let start = Instant::now();
    ws.import_file(&path).unwrap();
    let check = ws.check(name).unwrap();
    println!("{file}: {} rows in {:.1}s\n{check:#?}", check.rows_total, start.elapsed().as_secs_f32());
    (ws, check)
}

/// value, week before, typical, rows
fn expect(ws: &Workspace, name: &str, week: &str, want: (f64, f64, f64, i64)) {
    let start = Instant::now();
    let n = ws.note(name).unwrap().unwrap();
    println!("note in {:.1}s\n{n:#?}", start.elapsed().as_secs_f32());
    assert_eq!(n.period, week);
    for (got, want) in [(n.value, want.0), (n.previous.unwrap(), want.1), (n.typical.unwrap(), want.2)] {
        assert!((got - want).abs() < 0.01, "{got} is not {want}");
    }
    assert_eq!(n.rows_used, want.3);
    ws.insights(name).unwrap().unwrap();
}

#[test]
#[ignore = "needs downloaded samples"]
fn coffee_shop() {
    let (ws, c) = load("coffee/index_1.csv", "index_1");
    assert_eq!(c.rows_total, 3636);
    assert_eq!(c.meaning.measure, MeasureChoice::Sum { column: "money".into() });
    assert!(c.meaning.categories.contains(&"coffee_name".to_string()));
    expect(&ws, "index_1", "2025-03-17", (3378.44, 2979.24, 2792.84, 109));
}

#[test]
#[ignore = "needs downloaded samples"]
fn coffee_shop_in_two_exports_adds_up_to_the_whole() {
    let text = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples/coffee/index_1.csv")).unwrap();
    let lines: Vec<_> = text.lines().collect();
    let half = lines.len() / 2;
    let dir = tempfile::tempdir().unwrap();
    let (first, second) = (dir.path().join("index_1.csv"), dir.path().join("later.csv"));
    std::fs::write(&first, lines[..half].join("\n")).unwrap();
    std::fs::write(&second, [&lines[..1], &lines[half..]].concat().join("\n")).unwrap();
    let ws = Workspace::open_in_memory().unwrap();
    ws.import_file(&first).unwrap();
    let added = ws.append_file("index_1", &second).unwrap();
    assert_eq!(added.rows_added as usize, lines.len() - half);
    assert_eq!(added.unreadable_cells, 0);
    expect(&ws, "index_1", "2025-03-17", (3378.44, 2979.24, 2792.84, 109));
}

#[test]
#[ignore = "needs downloaded samples"]
fn gym_check_ins() {
    let (ws, c) = load("gym/checkin_checkout_history_updated.csv", "checkin_checkout_history_updated");
    assert_eq!((c.rows_total, c.meaning.date_column.as_deref()), (300_000, Some("checkin_time")));
    assert_eq!(c.meaning.measure, MeasureChoice::Count);
    assert_eq!(c.meaning.personal, ["user_id"]);
    expect(&ws, "checkin_checkout_history_updated", "2023-10-09", (7281.0, 7247.0, 7244.25, 7281));

    let (_, people) = load("gym/users_data.csv", "users_data");
    assert_eq!(people.meaning.personal, ["user_id", "first_name", "last_name", "birthdate"]);
    assert_eq!(people.meaning.date_column.as_deref(), Some("sign_up_date"));
}

#[test]
#[ignore = "needs downloaded samples"]
fn dirty_cafe() {
    let (ws, c) = load("cafe/dirty_cafe_sales.csv", "dirty_cafe_sales");
    assert_eq!(c.meaning.measure, MeasureChoice::Sum { column: "Total Spent".into() });
    let bad = |col: &str| c.report.unreadable.iter().find(|u| u.column == col).map(|u| u.cells);
    assert_eq!((bad("Total Spent"), bad("Transaction Date")), (Some(329), Some(301)));
    expect(&ws, "dirty_cafe_sales", "2023-12-25", (1391.0, 1602.5, 1559.06, 171));
}

#[test]
#[ignore = "needs downloaded samples"]
fn hotel_bookings() {
    let (ws, c) = load("hotel/hotels.csv", "hotels");
    assert_eq!((c.rows_total, c.meaning.date_column.as_deref()), (119_390, Some("reservation_status_date")));
    assert_eq!(c.meaning.status_column.as_deref(), Some("reservation_status"));
    assert_eq!(c.meaning.excluded_values, ["Canceled", "No-Show"]);
    assert_eq!(c.rows_used, 75_166);
    let all = Meaning { measure: MeasureChoice::Sum { column: "adr".into() }, excluded_values: vec![], ..c.meaning };
    ws.confirm("hotels", &all).unwrap();
    expect(&ws, "hotels", "2017-09-04", (14990.61, 98177.46, 125926.94, 107));
}

#[test]
#[ignore = "needs downloaded samples"]
fn online_retail_workbook() {
    let (ws, c) = load("retail/Online Retail.xlsx", "online_retail");
    assert_eq!((c.rows_total, c.duplicate_rows, c.report.unreadable.len()), (541_909, 5_268, 0));
    assert_eq!(c.meaning.measure, MeasureChoice::Product { price: "UnitPrice".into(), quantity: "Quantity".into() });
    assert_eq!(c.meaning.personal, ["CustomerID"]);
    expect(&ws, "online_retail", "2011-11-28", (319874.99, 308185.02, 291753.14, 18916));
}
