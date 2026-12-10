use std::path::PathBuf;

use ledger_core::Workspace;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn bakery() -> Workspace {
    let ws = Workspace::open_in_memory().unwrap();
    ws.import_file(&fixture("bakery_monthly.csv")).unwrap();
    ws
}

#[test]
fn finds_monthly_sales_series() {
    let ins = bakery().insights("bakery_monthly").unwrap().expect("has a date column");
    assert_eq!(ins.date_column, "day");
    assert_eq!(ins.grain, "month");
    assert_eq!(ins.measure.label, "sales");
    assert_eq!(ins.measure.explanation, "price × qty");
    let values: Vec<f64> = ins.series.iter().map(|p| p.value.round()).collect();
    assert_eq!(values, [48600.0, 50200.0, 41200.0, 47900.0, 53400.0, 56100.0]);
    assert!(!ins.partial_last);
}

#[test]
fn explains_the_biggest_drop() {
    let ins = bakery().insights("bakery_monthly").unwrap().unwrap();
    let drop = ins.biggest_drop.expect("there is a drop");
    assert_eq!(drop.period, "2026-03-01");
    assert_eq!(drop.change.round(), -9000.0);
    assert!((drop.percent + 0.1793).abs() < 0.001, "got {}", drop.percent);
    let driver = drop.driver.expect("one store explains it");
    assert_eq!(driver.column, "store");
    assert_eq!(driver.category, "Riverside");
    assert_eq!(driver.change.round(), -6300.0);
    assert!((driver.share - 0.7).abs() < 0.001);
    let parts: Vec<(&str, f64)> =
        drop.breakdown.iter().map(|c| (c.category.as_str(), c.change.round())).collect();
    assert_eq!(parts, [("Riverside", -6300.0), ("Harbor", -1900.0), ("Old Town", -800.0), ("Online", 0.0)]);
}

#[test]
fn reports_peak_streak_and_leader() {
    let ins = bakery().insights("bakery_monthly").unwrap().unwrap();
    assert_eq!(ins.peak.unwrap().period, "2026-06-01");
    assert_eq!(ins.rising_streak, 3);
    assert!((ins.overall_percent.unwrap() - 0.1543).abs() < 0.001);
    let top = ins.top_category.unwrap();
    assert_eq!((top.column.as_str(), top.category.as_str()), ("store", "Riverside"));
}

#[test]
fn no_insights_without_dates() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plain.csv");
    std::fs::write(&path, "name,score\nA,1\nB,2\nC,3\n").unwrap();
    let ws = Workspace::open_in_memory().unwrap();
    ws.import_file(&path).unwrap();
    assert!(ws.insights("plain").unwrap().is_none());
}

#[test]
fn partial_last_month_is_left_out_of_findings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("partial.csv");
    let mut csv = String::from("day,amount\n");
    for m in 1..=4 {
        for d in [1, 10, 20, 28] {
            csv.push_str(&format!("2026-{m:02}-{d:02},100\n"));
        }
    }
    csv.push_str("2026-05-02,100\n"); // May has barely started
    std::fs::write(&path, csv).unwrap();
    let ws = Workspace::open_in_memory().unwrap();
    ws.import_file(&path).unwrap();
    let ins = ws.insights("partial").unwrap().unwrap();
    assert!(ins.partial_last);
    assert_eq!(ins.series.len(), 5);
    assert!(ins.biggest_drop.is_none(), "May's small total must not count as a drop");
    assert_eq!(ins.last.unwrap().period, "2026-04-01");
}
