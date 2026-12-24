//! Does the engine read real-looking exports the way a careful person would?

use std::path::{Path, PathBuf};

use ledger_core::{Check, Meaning, MeasureChoice, Note, Workspace};

#[path = "../../../src-tauri/src/example.rs"]
mod example;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn messy(name: &str) -> (Workspace, Check) {
    let ws = Workspace::open_in_memory().unwrap();
    ws.import_file(&fixture(&format!("messy/{name}.csv"))).unwrap();
    let check = ws.check(name).unwrap();
    (ws, check)
}

fn load(text: &str) -> Workspace {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.csv");
    std::fs::write(&path, text).unwrap();
    let ws = Workspace::open_in_memory().unwrap();
    ws.import_file(&path).unwrap();
    ws
}

fn cells(text: &str) -> (String, Vec<Option<String>>) {
    let p = load(text).preview("t", 50).unwrap();
    (p.columns[0].data_type.clone(), p.rows.into_iter().map(|r| r[0].clone()).collect())
}

fn sum(column: &str) -> MeasureChoice {
    MeasureChoice::Sum { column: column.into() }
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 0.01, "{a} is not {b}");
}

// ---------- reading cells ----------

#[test]
fn amounts_in_every_supported_format() {
    for (text, want) in [
        ("\"1,20,456.00\"", 120456.0), ("\"1,200\"", 1200.0), ("\"₹1,200\"", 1200.0), ("₹ 75", 75.0), ("Rs. 500", 500.0),
        ("Rs 500", 500.0), ("$5", 5.0), ("(500)", -500.0), ("\"(1,500.50)\"", -1500.5), ("-500", -500.0), ("-₹500", -500.0),
        ("500 Dr", 500.0), ("500 Cr", 500.0), ("\"0,90 €\"", 0.9), ("\"12,5\"", 12.5), ("12.75", 12.75),
        ("1.250 €", 1250.0), ("\"1.250,00 €\"", 1250.0), ("\"-1.234.567,89 €\"", -1234567.89),
    ] {
        let (_, v) = cells(&format!("amount,x\n{text},a\n{text},b\n"));
        let got: f64 = v[0].as_ref().unwrap_or_else(|| panic!("{text} was not read")).parse().unwrap();
        close(got, want);
    }
}

#[test]
fn dates_in_every_supported_format() {
    for text in [
        "2026-01-25", "2026-01-25 10:15:50.520", "2026-01-25T10:15:00", "25/1/2026", "25/01/26", "25-01-2026", "1/25/2026",
        "25-Jan-26", "25-Jan-2026", "25 January 2026", "25/01/2026 14:30", "1/25/2026 2:30 PM",
        "2026-01-25T01:30:00+05:30", "2026-01-25 02:30:00 PM", "2026-01-25T23:58:59.123-04:00", "2026-01-25 2:30pm", "2026-01-25 14:30:00 +05:30", "2026-01-25 14:30:00 Z",
    ] {
        let (kind, v) = cells(&format!("when,x\n{text},a\n{text},b\n"));
        assert_eq!((kind.as_str(), v[0].as_deref()), ("DATE", Some("2026-01-25")), "{text}");
    }
}

#[test]
fn identifiers_stay_as_they_are() {
    assert_eq!(cells("code,x\n00123,a\n00456,b\n").1[0].as_deref(), Some("00123"));
    assert_eq!(cells("InvoiceNo,x\n536365,a\n536366,b\n").0, "VARCHAR");
    assert_eq!(cells("Number of visits,x\n3,a\n4,b\n").0, "BIGINT");
    assert_eq!(cells("Phone,x\n9876543210,a\n9876543211,b\n").0, "VARCHAR");
    // Debits and credits in one column must not be quietly added together.
    assert_eq!(cells("amount,x\n500 Dr,a\n300 Cr,b\n").0, "VARCHAR");
}

#[test]
fn unreadable_cells_are_counted_and_blanks_are_not() {
    let mut text = String::from("amount,x\n");
    for i in 0..18 {
        text.push_str(&format!("{i}.5,a\n"));
    }
    text.push_str("ERROR,a\nN/A,a\n,a\n");
    let check = load(&text).check("t").unwrap();
    assert_eq!(check.report.unreadable.len(), 1);
    assert_eq!((check.report.unreadable[0].cells, check.report.unreadable[0].examples.clone()), (1, vec!["ERROR".to_string()]));
}

#[test]
fn finds_the_table_under_titles_and_above_totals() {
    let body = "Date,Amount\n2026-01-01,5\n2026-01-02,6\nSubtotal,11\nTotal,11\n\n";
    for title in ["Smile Dental\nSales Register\n", "Smile Dental,\n\n,\n", "Smile Dental\n\n"] {
        let ws = load(&format!("{title}{body}"));
        let check = ws.check("t").unwrap();
        assert_eq!(ws.preview("t", 1).unwrap().columns[0].name, "Date", "{title:?}");
        assert_eq!((check.rows_total, check.report.total_rows), (2, 2), "{title:?}");
        assert_eq!(check.meaning.date_column.as_deref(), Some("Date"));
    }
    // A short total row, and a product that merely begins with the word.
    let ws = load("Item,Date,Amount\nTotal Care,2026-01-01,5\nTotality,2026-01-02,6\nTotal\n");
    assert_eq!(ws.check("t").unwrap().rows_total, 2);
}

#[test]
fn two_column_titles_need_more_than_one_label() {
    let ws = load("Bakery,\nSales register,\nDate,Amount\n2026-01-05,5\n");
    let c = ws.check("t").unwrap();
    assert_eq!((c.report.title_rows, c.rows_total, c.meaning.measure), (2, 1, sum("Amount")));
}

#[test]
fn multiline_csv_headings_and_titles_skip_only_the_preamble() {
    for eol in ["\n", "\r\n"] {
        for (title, heading, titles) in [(format!("\"Bakery\nregister\"{eol}"), "Date", 1), (String::new(), "\"Order\nDate\"", 0)] {
            let ws = load(&format!("{title}{heading},Amount{eol}2026-01-05,5{eol}2026-01-06,6{eol}"));
            let c = ws.check("t").unwrap();
            assert_eq!((c.report.header_row, c.rows_total), (titles + 1, 2));
            assert_eq!(ws.preview("t", 1).unwrap().rows[0][0].as_deref(), Some("2026-01-05"));
        }
    }
}

#[test]
fn reads_excel_with_titles_totals_and_sheets() {
    let ws = Workspace::open_in_memory().unwrap();
    ws.import_file(&fixture("register.xlsx")).unwrap();
    let c = ws.check("register").unwrap();
    assert_eq!((c.rows_total, c.report.header_row, c.report.title_rows, c.report.total_rows), (70, 4, 3, 1));
    assert_eq!((c.report.sheet.as_deref(), c.report.other_sheets.clone()), (Some("Sales"), vec!["Notes".to_string()]));
    assert_eq!((c.meaning.date_column.as_deref(), c.meaning.measure.clone()), (Some("Invoice Date"), sum("Amount")));
    assert_eq!((c.meaning.personal.clone(), c.meaning.categories.clone()), (vec!["Customer Name".to_string()], vec!["Treatment".to_string()]));
    close(ws.note("register").unwrap().unwrap().value, 3503.5);
}

#[test]
fn excel_times_keep_separate_sales_apart() {
    let ws = Workspace::open_in_memory().unwrap();
    ws.import_file(&fixture("times.xlsx")).unwrap();
    let c = ws.check("times").unwrap();
    assert_eq!(c.duplicate_rows, 1, "only the true copy is a duplicate");
    assert_eq!(ws.profile("times").unwrap().duplicate_rows, 1, "both screens must agree");
    assert_eq!(c.meaning.date_column.as_deref(), Some("Sold At"));
    let p = ws.preview("times", 9).unwrap();
    assert_eq!(p.columns[0].data_type, "DATE");
    assert_eq!(p.columns[1].data_type, "VARCHAR");
    assert_eq!(p.rows[0][1].as_deref(), Some("09:15:00"));
}

// ---------- the 11 files from the review ----------

#[test]
fn clinic_uses_the_visit_date_and_keeps_people_private() {
    let (_, c) = messy("clinic");
    assert_eq!(c.meaning.date_column.as_deref(), Some("visit_date"));
    assert_eq!(c.meaning.measure, sum("fee_paid"));
    assert_eq!(c.meaning.personal, ["patient_name", "date_of_birth"]);
    assert_eq!(c.meaning.categories, ["treatment"]);
}

#[test]
fn paid_is_money_not_an_id() {
    assert_eq!(messy("gym_paid").1.meaning.measure, sum("paid"));
}

#[test]
fn rupee_and_tally_files_are_read_as_money_and_dates() {
    let (ws, c) = messy("rupee");
    assert_eq!(c.meaning.measure, sum("amount"));
    close(ws.note("rupee").unwrap().unwrap().value, (1175..=1181).sum::<i32>() as f64);
    let (ws, c) = messy("tally");
    assert_eq!((c.meaning.date_column.as_deref(), c.meaning.measure), (Some("Date"), sum("Debit Amount")));
    assert!(ws.note("tally").unwrap().unwrap().value > 700_000.0);
}

#[test]
fn titles_and_grand_total_are_skipped() {
    let (ws, c) = messy("tally_titles");
    assert_eq!((c.report.title_rows, c.report.total_rows, c.rows_total), (4, 1, 90));
    let sum: f64 = ws.insights("tally_titles").unwrap().unwrap().series.iter().map(|p| p.value).sum();
    close(sum, 90_000.0);
}

#[test]
fn ratings_are_averaged() {
    let (ws, c) = messy("rating");
    assert_eq!(c.meaning.measure, MeasureChoice::Average { column: "customer_rating".into() });
    let n = ws.note("rating").unwrap().unwrap();
    assert_eq!((n.value, n.unusual, n.volume.is_none(), n.drivers.len()), (4.0, false, true, 0));
}

#[test]
fn cancelled_rows_do_not_count_until_the_owner_says_so() {
    let (ws, c) = messy("cancelled");
    assert_eq!((c.meaning.excluded_values.clone(), c.rows_total - c.rows_used), (vec!["Cancelled".to_string()], 31));
    let march = |ws: &Workspace| ws.insights("cancelled").unwrap().unwrap().series[2].value;
    assert_eq!(march(&ws), 0.0);
    let before = ws.note("cancelled").unwrap();
    ws.confirm("cancelled", &Meaning { excluded_values: vec![], ..c.meaning.clone() }).unwrap();
    assert_eq!(march(&ws), 3100.0);
    ws.confirm("cancelled", &c.meaning).unwrap();
    assert_eq!((march(&ws), ws.note("cancelled").unwrap()), (0.0, before));
}

#[test]
fn a_closed_month_is_shown_but_is_not_a_crash() {
    let ins = messy("gap").0.insights("gap").unwrap().unwrap();
    assert_eq!((ins.series[3].period.as_str(), ins.series[3].value), ("2026-04-01", 0.0));
    for m in [ins.biggest_drop, ins.biggest_rise].into_iter().flatten() {
        assert!(m.percent.abs() < 0.2 && m.period != "2026-04-01" && m.period != "2026-05-01");
    }
}

#[test]
fn a_part_month_at_the_start_is_not_a_rise() {
    let ins = messy("partial_first").0.insights("partial_first").unwrap().unwrap();
    assert!(ins.partial_first);
    assert_eq!(ins.first.unwrap().period, "2026-02-01");
    assert!(ins.biggest_rise.unwrap().percent < 0.2);
}

#[test]
fn the_note_is_about_the_latest_week() {
    let n = messy("last_week").0.note("last_week").unwrap().unwrap();
    assert_eq!((n.period.as_str(), n.period_end.as_str(), n.value, n.previous), ("2026-06-29", "2026-07-05", 35.0, Some(35.0)));
    close(n.typical.unwrap(), (7.0 * 700.0 + 35.0) / 8.0);
    assert!(n.unusual);
}

#[test]
fn unclear_day_month_order_is_asked_about() {
    let (ws, c) = messy("dmy_ambiguous");
    assert!(c.date_ambiguous && c.meaning.day_first);
    assert_eq!(ws.insights("dmy_ambiguous").unwrap().unwrap().first.unwrap().value, 300.0);
    ws.confirm("dmy_ambiguous", &Meaning { day_first: false, ..c.meaning }).unwrap();
    // Read the American way, the months are the 3rd, 7th and 11th.
    let months: Vec<String> = ws.insights("dmy_ambiguous").unwrap().unwrap().series.into_iter().filter(|p| p.value > 0.0).map(|p| p.period).collect();
    assert_eq!(months, ["2026-03-01", "2026-07-01", "2026-11-01"]);
}

// ---------- meaning ----------

#[test]
fn a_total_of_things_is_not_money() {
    let ws = load("date,total_of_special_requests\n2026-01-01,2\n2026-01-02,1\n");
    assert_eq!(ws.check("t").unwrap().meaning.measure, MeasureChoice::Count);
}

#[test]
fn headings_are_understood_as_whole_words() {
    let ws = load("InvoiceDate,CustomerID,coffee_name,UnitPrice,Quantity,State\n2026-01-01,7,Latte,2.5,2,TN\n2026-01-02,8,Mocha,3.5,1,KL\n");
    let m = ws.check("t").unwrap().meaning;
    assert_eq!(m.measure, MeasureChoice::Product { price: "UnitPrice".into(), quantity: "Quantity".into() });
    assert_eq!((m.personal, m.categories, m.status_column), (vec!["CustomerID".to_string()], vec!["coffee_name".to_string(), "State".to_string()], None));
}

#[test]
fn choices_are_remembered_for_the_next_file() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, day: &str| {
        let p = dir.path().join(name);
        std::fs::write(&p, format!("date,kind,amount,tip\n{day}/2026,a,5,1\n{day}/2026,b,6,2\n")).unwrap();
        p
    };
    let ws = Workspace::open_in_memory().unwrap();
    ws.import_file(&write("may.csv", "03/05")).unwrap();
    let c = ws.check("may").unwrap();
    assert!(!c.confirmed && !c.reused);
    ws.confirm("may", &Meaning { measure: sum("tip"), day_first: false, ..c.meaning }).unwrap();
    assert!(ws.check("may").unwrap().confirmed);

    ws.import_file(&write("june.csv", "04/05")).unwrap();
    let june = ws.check("june").unwrap();
    assert!(june.reused && !june.confirmed);
    assert_eq!((june.meaning.measure, june.meaning.day_first), (sum("tip"), false));
    // A file that settles the date order is believed over the memory.
    ws.import_file(&write("july.csv", "25/07")).unwrap();
    assert!(ws.check("july").unwrap().meaning.day_first);
}

#[test]
fn copies_are_counted_once_only_on_request() {
    let ws = load("date,amount\n2026-01-01,5\n2026-01-01,5\n2026-01-02,6\n");
    let c = ws.check("t").unwrap();
    assert_eq!((c.duplicate_rows, c.rows_used), (1, 3));
    let on = ws.check_with("t", &Meaning { remove_duplicates: true, ..c.meaning }).unwrap();
    assert_eq!(on.rows_used, 2);
    assert_eq!(ws.check("t").unwrap().rows_used, 3, "trying a choice must not save it");
}

#[test]
fn choices_from_the_screen_are_checked() {
    let ws = load("date,kind,amount\n2026-01-01,a,5\n2026-01-02,b,6\n");
    let m = ws.check("t").unwrap().meaning;
    for bad in [
        Meaning { measure: sum("kind"), ..m.clone() },
        Meaning { measure: sum("amount\") FROM x; DROP TABLE t; --"), ..m.clone() },
        Meaning { date_column: Some("amount".into()), ..m.clone() },
        Meaning { categories: vec!["nope".into()], ..m.clone() },
        Meaning { status_column: Some("amount".into()), ..m.clone() },
    ] {
        assert!(ws.confirm("t", &bad).is_err() && ws.check_with("t", &bad).is_err(), "{bad:?}");
    }
    let odd = Meaning { status_column: Some("kind".into()), categories: vec![], excluded_values: vec!["a') OR ('1'='1".into()], ..m };
    assert_eq!(ws.check_with("t", &odd).unwrap().rows_used, 2);
}

// ---------- the note, worked out by hand ----------

/// Nine full weeks from Monday 5 January 2026. A normal week is 10 sales of 10 (6 in A, 4 in B).
/// The last week is 8 sales worth 60 (A: 3 of 10; B: 5 of 6). Week 4 is closed when asked.
fn shop(closed: bool) -> Note {
    shop_workspace(closed).note("t").unwrap().unwrap()
}

fn shop_workspace(closed: bool) -> Workspace {
    let mut text = String::from("date,branch,paid_by,amount\n");
    let day = |n: i64| {
        let (mut m, mut d) = (1, 5 + n);
        for len in [31, 28, 31] {
            if d > len {
                d -= len;
                m += 1;
            } else {
                break;
            }
        }
        format!("2026-{m:02}-{d:02}")
    };
    for week in 0..9 {
        if closed && week == 4 {
            continue;
        }
        let sales: Vec<(&str, i64)> = if week < 8 {
            (0..10).map(|i| (if i < 6 { "A" } else { "B" }, 10)).collect()
        } else {
            (0..8).map(|i| if i < 3 { ("A", 10) } else { ("B", 6) }).collect()
        };
        for (i, (branch, amount)) in sales.iter().enumerate() {
            text.push_str(&format!("{},{branch},{},{amount}\n", day(week * 7 + (i as i64 % 7)), if i % 2 == 0 { "cash" } else { "card" }));
        }
    }
    load(&text)
}

#[test]
fn append_refuses_missing_and_extra_columns_without_adding_rows() {
    let ws = load("Sale Date,amount\n2026-01-05,5\n");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("next.csv");
    std::fs::write(&path, "SALEDATE,price\n2026-01-06,7\n").unwrap();
    let err = ws.append_file("t", &path).unwrap_err().to_string();
    assert!(err.contains("Missing: amount") && err.contains("Extra: price"), "{err}");
    assert_eq!(ws.dataset("t").unwrap().rows, 1);
}

#[test]
fn append_remembers_file_contents_per_dataset_across_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("workspace.duckdb");
    let original = dir.path().join("sales.csv");
    let next = dir.path().join("next.csv");
    let renamed = dir.path().join("copy.csv");
    std::fs::write(&original, "amount\n5\n").unwrap();
    std::fs::write(&next, "amount\n7\n").unwrap();
    let ws = Workspace::open(&db).unwrap();
    ws.import_file(&original).unwrap();
    ws.import_file(&original).unwrap();
    std::fs::copy(&original, &renamed).unwrap();
    assert!(ws.append_file("sales", &renamed).unwrap_err().to_string().contains("already"));
    ws.append_file("sales", &next).unwrap();
    drop(ws);
    let ws = Workspace::open(&db).unwrap();
    std::fs::copy(&next, &renamed).unwrap();
    assert!(ws.append_file("sales", &renamed).unwrap_err().to_string().contains("already"));
    assert_eq!(ws.dataset("sales").unwrap().rows, 2);
    ws.append_file("sales_2", &renamed).unwrap();
    ws.remove_dataset("sales").unwrap();
    ws.import_file(&original).unwrap();
    ws.append_file("sales", &next).unwrap();
}

#[test]
fn append_uses_existing_types_and_counts_only_unreadable_cells() {
    let ws = load("Sale Date,amount,code\n2026-01-05,5.5,001\n");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("next.tsv");
    std::fs::write(&path, "CODE\tAmount\tSaleDate\n002\tbad\tbad\n003\t$7\t2026-01-06\n004\tN/A\t2026-01-07\n").unwrap();
    let report = ws.append_file("t", &path).unwrap();
    assert_eq!((report.rows_added, report.unreadable_cells), (3, 2));
    let p = ws.preview("t", 10).unwrap();
    assert_eq!(p.rows[1], [None, None, Some("002".into())]);
    assert_eq!(p.rows[2][1].as_ref().unwrap().parse::<f64>().unwrap(), 7.);
    assert_eq!(ws.check("t").unwrap().report.unreadable.len(), 2);
}

#[test]
fn append_accepts_formatted_whole_amounts_without_rounding_fractions() {
    let ws = load("amount\n10\n");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("next.csv");
    std::fs::write(&path, "amount\n\"$1,200.00\"\n1.5\n9007199254740993\n").unwrap();
    assert_eq!(ws.append_file("t", &path).unwrap().unreadable_cells, 1);
    let p = ws.preview("t", 10).unwrap();
    assert_eq!(p.columns[0].data_type, "BIGINT");
    assert_eq!((p.rows[1][0].as_deref(), p.rows[2][0].as_deref(), p.rows[3][0].as_deref()),
        (Some("1200"), None, Some("9007199254740993")));
}

#[test]
fn append_reports_shared_dates_using_confirmed_meaning_and_keeps_raw_copies() {
    let ws = load("date,amount\n03/05/2026,5\n03/07/2026,6\n");
    let m = Meaning { day_first: false, remove_duplicates: true, measure: MeasureChoice::Count, ..ws.check("t").unwrap().meaning };
    ws.confirm("t", &m).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("next.csv");
    std::fs::write(&path, "date,amount\n03/05/2026,5\n03/06/2026,8\n03/13/2026,9\n").unwrap();
    let report = ws.append_file("t", &path).unwrap();
    assert_eq!(report.overlap_dates, ["2026-03-05"]);
    assert_eq!(report.unreadable_cells, 0);
    let c = ws.check("t").unwrap();
    assert!(c.confirmed);
    assert_eq!((c.meaning, c.rows_total, c.rows_used, c.duplicate_rows), (m, 5, 4, 1));
}

#[test]
fn csv_includes_every_period_and_matches_the_notes() {
    let ws = shop_workspace(true);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("note.csv");
    ws.save_note_csv("t", &path).unwrap();
    let csv = std::fs::read_to_string(path).unwrap();
    let mut lines = csv.lines();
    assert_eq!(lines.next(), Some("Start,End,Value,Entries,Usual level,Difference,Judged"));
    let rows: Vec<_> = lines.map(|line| line.split(',').collect::<Vec<_>>()).collect();
    assert_eq!(rows.len(), 9);
    assert_eq!(rows[4], ["2026-02-02", "2026-02-08", "0", "0", "", "", "no"]);
    for row in rows.iter().filter(|r| r[3] != "0") {
        let n = ws.note_for("t", Some(row[0])).unwrap().unwrap();
        assert_eq!((row[1], row[3].parse::<i64>().unwrap()), (n.period_end.as_str(), n.rows_used - n.blank_measure_rows));
        close(row[2].parse().unwrap(), n.value);
        assert_eq!(row[4].is_empty(), n.typical.is_none());
        if let Some(v) = n.typical {
            close(row[4].parse().unwrap(), v);
            close(row[5].parse().unwrap(), n.value - v);
        }
        assert_eq!(row[6], if n.typical.is_some() { "yes" } else { "no" });
    }
}

#[test]
fn monthly_csv_keeps_the_unfinished_month_and_counts_only_readable_entries() {
    let ws = load("date,amount\n2026-01-01,1\n2026-02-01,2\n2026-03-01,3\n2026-04-01,4\n2026-05-01,5\n2026-05-01,\n2026-06-01,6\n");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("months.csv");
    ws.save_note_csv("t", &path).unwrap();
    let csv = std::fs::read_to_string(path).unwrap();
    assert_eq!(csv.lines().count(), 7);
    assert!(csv.lines().any(|line| line == "2026-05-01,2026-05-31,5,1,2.5,2.5,yes"));
    assert_eq!(csv.lines().last(), Some("2026-06-01,2026-06-30,6,1,,,no"));
}

#[test]
fn every_category_is_compared_with_its_usual_level() {
    let n = shop(false);
    let branch = n.breakdowns.iter().find(|b| b.column == "branch").unwrap();
    let got: Vec<_> = branch.parts.iter().map(|p| (p.category.as_str(), p.now, p.typical)).collect();
    assert_eq!(got, [("A", 30.0, 60.0), ("B", 30.0, 40.0)]);
    for b in &n.breakdowns {
        close(b.parts.iter().map(|p| p.now).sum(), n.value);
        close(b.parts.iter().map(|p| p.typical).sum(), n.typical.unwrap());
    }
}

#[test]
fn earlier_weeks_can_be_opened_and_ignore_what_came_later() {
    let ws = shop_workspace(false);
    let last = ws.note("t").unwrap().unwrap();
    assert_eq!((last.period.as_str(), last.later.clone()), ("2026-03-02", None));
    let before = ws.note_for("t", last.earlier.as_deref()).unwrap().unwrap();
    assert_eq!((before.period.as_str(), before.later.as_deref()), ("2026-02-23", Some("2026-03-02")));
    assert_eq!((before.value, before.typical, before.typical_periods), (100.0, Some(100.0), 7));
    let first = ws.note_for("t", Some("2026-01-05")).unwrap().unwrap();
    assert_eq!((first.earlier, first.typical), (None, None));
    assert!(ws.note_for("t", Some("2026-01-06")).unwrap().is_none());
    assert!(ws.note_for("t", Some("' OR 1=1 --")).unwrap().is_none());
}

#[test]
fn the_parts_add_up_to_the_whole() {
    let n = shop(false);
    assert_eq!((n.grain.as_str(), n.period.as_str(), n.period_end.as_str()), ("week", "2026-03-02", "2026-03-08"));
    assert_eq!((n.value, n.previous, n.typical, n.typical_periods, n.unusual), (60.0, Some(100.0), Some(100.0), 8, true));
    close(n.versus_typical.unwrap(), -0.4);
    let (v, a) = (n.volume.unwrap(), n.average.unwrap());
    assert_eq!((v.now, v.typical), (8.0, 10.0));
    close(v.contribution, -20.0);
    close(a.contribution, -20.0);
    // Branch explains it; how people paid shrank evenly, so it is not worth naming.
    assert_eq!(n.driver_column.as_deref(), Some("branch"));
    assert_eq!(n.drivers[0].category, "A");
    close(n.drivers[0].change, -30.0);
    close(n.drivers.iter().map(|d| d.change).sum(), -40.0);
}

#[test]
fn closed_weeks_are_named_and_not_averaged_in() {
    let n = shop(true);
    assert_eq!((n.typical, n.typical_periods, n.closed_before), (Some(100.0), 7, vec!["2026-02-02".to_string()]));
}

#[test]
fn a_shop_closed_at_weekends_has_a_full_week_by_friday() {
    let mut text = String::from("date,amount\n");
    // Monday 1 June 2026 to Friday 10 July, weekdays only.
    for (m, days) in [(6, 1..=30), (7, 1..=10)] {
        for d in days {
            let weekday = if m == 6 { (d - 1) % 7 } else { (d + 29 - 1 + 1) % 7 };
            if weekday < 5 {
                text.push_str(&format!("2026-{m:02}-{d:02},10\n"));
            }
        }
    }
    let n = load(&text).note("t").unwrap().unwrap();
    assert_eq!((n.period.as_str(), n.value, n.ignored_partial), ("2026-07-06", 50.0, None));
}

#[test]
fn sparse_weekday_trading_does_not_finish_on_monday() {
    let mut csv = String::from("date,amount\n");
    for day in ["01-05","01-06","01-12","01-14","01-19","01-22","01-26","01-30",
                "02-03","02-06","02-11","02-12","02-17","02-20","02-25","02-26","03-02"] {
        csv.push_str(&format!("2026-{day},10\n"));
    }
    let n = load(&csv).note("t").unwrap().unwrap();
    assert_eq!((n.period.as_str(), n.ignored_partial.as_deref()), ("2026-02-23", Some("2026-03-02")));
}

#[test]
fn monthly_totals_get_monthly_notes() {
    let mut csv = String::from("date,amount\n");
    for month in 1..=6 {
        csv.push_str(&format!("2026-{month:02}-01,{month}\n"));
    }
    let n = load(&csv).note("t").unwrap().unwrap();
    assert_eq!((n.grain.as_str(), n.period.as_str(), n.previous), ("month", "2026-05-01", Some(4.0)));
}

#[test]
fn blank_amounts_do_not_supply_values_or_entries() {
    let ws = steady("2026-01-05,North,\n2026-02-16,North,\n2026-02-23,North,20\n2026-03-01,North,\n");
    let n = ws.note("t").unwrap().unwrap();
    assert!(ws.note_for("t", Some("2026-02-16")).unwrap().is_none());
    assert_eq!((n.previous, n.typical, n.blank_measure_rows), (None, Some(70.0), 1));
    let (v, a) = (n.volume.unwrap(), n.average.unwrap());
    assert_eq!((v.now, v.typical, a.now, a.typical), (1.0, 7.0, 20.0, 10.0));
}

#[test]
fn an_unfinished_week_is_left_out() {
    let mut text = String::from("date,amount\n");
    for d in 1..=30 {
        text.push_str(&format!("2026-06-{d:02},10\n"));
    }
    for d in 1..=8 {
        text.push_str(&format!("2026-07-{d:02},10\n")); // Wednesday
    }
    let n = load(&text).note("t").unwrap().unwrap();
    assert_eq!((n.period.as_str(), n.ignored_partial.as_deref()), ("2026-06-29", Some("2026-07-06")));
    assert_eq!((n.typical, n.unusual), (Some(70.0), false));
}

// ---------- files that are wrong or unkind ----------

#[test]
fn bad_files_fail_politely_and_leave_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open_in_memory().unwrap();
    let cases: [(&str, &[u8]); 7] = [
        ("empty.csv", b""), ("header.csv", b"a,b\n"), ("blank.csv", b"\n\n\n"), ("binary.csv", &[0, 1, 2, 3, 10, 0, 255]),
        ("corrupt.xlsx", b"PK\x03\x04 not really"), ("corrupt.xls", b"\xd0\xcf\x11\xe0"), ("report.pdf", b"%PDF-1.7"),
    ];
    for (name, bytes) in cases {
        let path: &Path = &dir.path().join(name);
        std::fs::write(path, bytes).unwrap();
        assert!(ws.import_file(path).is_err(), "{name}");
    }
    assert!(ws.datasets().unwrap().is_empty());
    let good = dir.path().join("empty.csv");
    std::fs::write(&good, "a,b\n1,2\n").unwrap();
    assert_eq!(ws.import_file(&good).unwrap().name, "empty", "failed tries must not use up the name");
}

#[test]
fn strange_headings_are_safe() {
    let ws = load("\"a\"\"; DROP TABLE t; --\",amount,amount,,it's\n2026-01-01,1,2,3,x\n2026-01-02,1,2,3,y\n");
    let names: Vec<String> = ws.preview("t", 1).unwrap().columns.into_iter().map(|c| c.name).collect();
    assert_eq!(names, ["a\"; DROP TABLE t; --", "amount", "amount_2", "column_4", "it's"]);
    let c = ws.check("t").unwrap();
    ws.confirm("t", &c.meaning).unwrap();
    assert!(ws.insights("t").unwrap().is_some() && ws.note("t").unwrap().is_none());
}

#[test]
fn removing_a_dataset_removes_everything_about_it() {
    let ws = load("date,amount\n2026-01-01,5\n2026-01-02,6\n");
    ws.confirm("t", &ws.check("t").unwrap().meaning).unwrap();
    ws.remove_dataset("t").unwrap();
    assert!(ws.datasets().unwrap().is_empty() && ws.check("t").is_err() && ws.remove_dataset("t").is_err());
}

#[test]
fn workspaces_from_version_0_1_still_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.duckdb");
    duckdb::Connection::open(&path).unwrap().execute_batch(
        "CREATE SCHEMA ledger_meta;
         CREATE TABLE ledger_meta.datasets (name VARCHAR PRIMARY KEY, label VARCHAR NOT NULL, source_path VARCHAR NOT NULL,
            imported_at TIMESTAMP NOT NULL DEFAULT current_timestamp);
         CREATE TABLE sales AS SELECT DATE '2026-01-05' + i::INTEGER AS day, 10 AS amount FROM range(70) t(i);
         INSERT INTO ledger_meta.datasets (name, label, source_path) VALUES ('sales', 'sales.csv', 'x');",
    ).unwrap();
    let ws = Workspace::open(&path).unwrap();
    let c = ws.check("sales").unwrap();
    assert_eq!((c.rows_used, c.meaning.measure.clone()), (70, sum("amount")));
    ws.confirm("sales", &Meaning { remove_duplicates: true, ..c.meaning }).unwrap();
    assert_eq!(ws.note("sales").unwrap().unwrap().value, 70.0);
    ws.remove_dataset("sales").unwrap();
}

// ---------- everyday mess found in review ----------

/// Six full weeks from Monday 5 January 2026, one sale of 10 a day, then whatever is added.
fn steady(extra: &str) -> Workspace {
    let mut text = String::from("date,branch,amount\n");
    for i in 0..42 {
        let (m, d) = if i < 27 { (1, 5 + i) } else { (2, i - 26) };
        text.push_str(&format!("2026-{m:02}-{d:02},{},10\n", if i % 2 == 0 { "North" } else { "South" }));
    }
    load(&(text + extra))
}

#[test]
fn rows_dated_after_today_do_not_count_yet() {
    let ws = steady("2962-01-03,North,10\n2962-03-04,North,10\n");
    let n = ws.note("t").unwrap().unwrap();
    assert_eq!((n.period.as_str(), n.value, n.later, n.ignored_partial), ("2026-02-09", 70.0, None, None));
    assert_eq!(ws.check("t").unwrap().future_rows, 2);
    assert_eq!(ws.insights("t").unwrap().unwrap().series.last().unwrap().period, "2026-02-09");
}

#[test]
fn a_stray_later_date_does_not_make_an_empty_week_the_latest() {
    let n = steady("2026-05-06,North,10\n").note("t").unwrap().unwrap();
    assert_eq!((n.period.as_str(), n.value, n.later), ("2026-02-09", 70.0, None));
    assert_eq!(n.ignored_partial.as_deref(), Some("2026-05-04"), "the stray week is named");
}

#[test]
fn spaces_around_a_name_do_not_make_a_new_category() {
    let ws = steady("2026-02-15, North ,10\n");
    let n = ws.note("t").unwrap().unwrap();
    let names: Vec<_> = n.breakdowns[0].parts.iter().map(|p| p.category.clone()).collect();
    assert_eq!(names.len(), 2, "{names:?}");
    let m = Meaning { remove_duplicates: true, ..ws.check("t").unwrap().meaning };
    ws.confirm("t", &m).unwrap();
    assert_eq!(ws.note("t").unwrap().unwrap().breakdowns[0].parts.len(), 2);
}

#[test]
fn a_file_imported_again_can_be_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sales.csv");
    std::fs::write(&path, "date,amount\n2026-01-01,5\n").unwrap();
    let ws = Workspace::open_in_memory().unwrap();
    let labels: Vec<_> = (0..3).map(|_| ws.import_file(&path).unwrap().label).collect();
    assert_eq!(labels, ["sales.csv", "sales.csv (2)", "sales.csv (3)"]);
}

#[test]
fn example_imports_use_fresh_directories_and_clean_up() {
    let dir = tempfile::tempdir().unwrap();
    let shared = dir.path().join("Example bakery.csv");
    std::fs::write(&shared, "existing file").unwrap();
    let ws = Workspace::open_in_memory().unwrap();
    let first = example::import(&ws, dir.path()).unwrap();
    let second = example::import(&ws, dir.path()).unwrap();
    assert_eq!(first.label, "Example bakery.csv");
    assert_ne!(first.source_path, second.source_path);
    for info in [first, second] {
        let parent = Path::new(&info.source_path).parent().unwrap();
        assert_eq!(parent.parent(), Some(dir.path()));
        assert!(!parent.exists());
    }
    assert_eq!(std::fs::read_to_string(shared).unwrap(), "existing file");
}

fn bakery() -> Workspace {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/example/Example bakery.csv");
    let ws = Workspace::open_in_memory().unwrap();
    ws.import_file(&path).unwrap();
    ws
}

fn ask(from: &str, to: &str, filters: &[(&str, &[&str])], split: Option<&str>, previous: bool) -> ledger_core::Request {
    ledger_core::Request {
        from: from.into(),
        to: to.into(),
        week_of: None,
        filters: filters.iter().map(|(c, v)| ledger_core::Filter { column: (*c).into(), values: v.iter().map(|s| s.to_string()).collect() }).collect(),
        split_by: split.map(Into::into),
        compare_previous: previous,
    }
}

// Expected numbers come from app/src-tauri/eval/bakery.json, worked out with pandas.
#[test]
fn questions_are_answered_by_the_engine() {
    let ws = bakery();
    let a = ws.answer("example_bakery", &ask("2026-06-29", "2026-07-05", &[], None, true)).unwrap();
    close(a.value.unwrap(), 5239.2);
    close(a.previous.as_ref().unwrap().value.unwrap(), 6765.25);
    assert_eq!(a.previous.unwrap().from, "2026-06-22");
    let a = ws.answer("example_bakery", &ask("2026-05-01", "2026-05-31", &[("product", &["Sourdough"])], None, false)).unwrap();
    close(a.value.unwrap(), 8645.0);
    let a = ws.answer("example_bakery", &ask("2026-03-01", "2026-03-31", &[("store", &["Old Town"])], Some("product"), true)).unwrap();
    let got: Vec<_> = a.split.iter().map(|p| (p.category.as_str(), (p.value * 100.).round() / 100.)).collect();
    assert_eq!(got[0], ("Sourdough", 2203.5));
    assert_eq!(got.len(), 5);
    assert_eq!(a.previous.unwrap().from, "2026-02-01", "a whole month is compared with the month before");
}

#[test]
fn questions_cannot_reach_private_or_unknown_columns() {
    let ws = bakery();
    let mut m = ws.check("example_bakery").unwrap().meaning;
    m.categories.retain(|c| c != "store");
    m.personal.push("store".into());
    ws.confirm("example_bakery", &m).unwrap();
    for request in [ask("2026-01-01", "2026-01-31", &[], Some("store"), false), ask("2026-01-01", "2026-01-31", &[("store", &["Harbor"])], None, false),
        ask("2026-01-01", "2026-01-31", &[], Some("customer"), false)] {
        assert!(ws.answer("example_bakery", &request).is_err(), "{request:?}");
    }
    let context = ws.ask_context("example_bakery").unwrap();
    assert!(context.columns.iter().all(|(c, _)| c != "store"));
    assert!(!format!("{context:?}").contains("Harbor"), "private values are not described");
    assert_eq!(context.latest_week, Some(("2026-06-29".into(), "2026-07-05".into())));
}

#[test]
fn the_engine_works_out_which_week_a_day_is_in() {
    let ws = bakery();
    let request = ledger_core::Request { week_of: Some("2026-07-02".into()), ..ask("", "", &[], None, true) };
    let a = ws.answer("example_bakery", &request).unwrap();
    assert_eq!((a.request.from.as_str(), a.request.to.as_str()), ("2026-06-29", "2026-07-05"));
    close(a.value.unwrap(), 5239.2);
    close(a.previous.unwrap().value.unwrap(), 6765.25);
}

#[test]
fn unreadable_question_dates_are_refused() {
    let ws = bakery();
    assert!(ws.answer("example_bakery", &ask("last week", "2026-01-31", &[], None, false)).is_err());
    assert!(ws.answer("example_bakery", &ask("2026-02-01", "2026-01-31", &[], None, false)).is_err());
}
