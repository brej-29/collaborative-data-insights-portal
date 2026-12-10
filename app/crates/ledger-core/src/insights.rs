//! Automatic trend analysis: find the story in a dataset without any AI.
//!
//! The steps are deliberately simple and explainable:
//! 1. pick a date column and a measure (sales = price × qty, an amount column, or a row count);
//! 2. add the measure up per month, week or day;
//! 3. find the overall change, the biggest drop and rise, the peak and the current streak;
//! 4. for the biggest drop, find which category (store, product, …) caused most of it.
//!
//! Results are structured numbers. The UI turns them into sentences, and a language
//! model may rephrase them later, but the numbers always come from here.

use duckdb::params;
use serde::Serialize;

use crate::ident::quote_ident;
use crate::workspace::{ColumnInfo, Workspace};
use crate::Result;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Measure {
    /// Plain-language name, e.g. "sales".
    pub label: String,
    /// How it was worked out, e.g. "price × qty", shown under "how I got this".
    pub explanation: String,
    /// "money", "number" or "count": guides formatting only.
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    /// Start of the period, ISO date.
    pub period: String,
    pub value: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Driver {
    pub column: String,
    pub category: String,
    /// This category's change between the two periods.
    pub change: f64,
    /// Its share of the total change, 0–1.
    pub share: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CategoryChange {
    pub category: String,
    pub change: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Move {
    pub index: usize,
    pub period: String,
    pub previous_period: String,
    pub value: f64,
    pub previous_value: f64,
    pub change: f64,
    pub percent: f64,
    pub driver: Option<Driver>,
    /// Every category's change in the driver's column, biggest effect first (at most 6).
    pub breakdown: Vec<CategoryChange>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CategoryShare {
    pub column: String,
    pub category: String,
    pub value: f64,
    pub share: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Insights {
    pub date_column: String,
    pub measure: Measure,
    /// "month", "week" or "day".
    pub grain: String,
    pub series: Vec<Point>,
    /// The last period has much less data than a full one (e.g. the month is not over).
    /// It is drawn but left out of the findings so it does not look like a crash.
    pub partial_last: bool,
    pub first: Option<Point>,
    pub last: Option<Point>,
    pub overall_percent: Option<f64>,
    pub biggest_drop: Option<Move>,
    pub biggest_rise: Option<Move>,
    pub peak: Option<Point>,
    /// How many periods in a row the measure has gone up, ending at the latest full period.
    pub rising_streak: usize,
    pub top_category: Option<CategoryShare>,
}

const MIN_PERIODS: usize = 3;
const MIN_DRIVER_SHARE: f64 = 0.4;
const MAX_CATEGORIES: i64 = 20;

fn is_numeric(t: &str) -> bool {
    let t = t.to_ascii_uppercase();
    t.contains("INT") || t.starts_with("DECIMAL") || ["DOUBLE", "FLOAT", "REAL"].contains(&t.as_str())
}

fn is_temporal(t: &str) -> bool {
    let t = t.to_ascii_uppercase();
    t == "DATE" || t.starts_with("TIMESTAMP")
}

fn name_has(name: &str, words: &[&str]) -> bool {
    let n = name.to_ascii_lowercase();
    words.iter().any(|w| n.contains(w))
}

/// Choose what to add up. Returns the SQL expression and how to describe it.
fn choose_measure(columns: &[ColumnInfo]) -> (String, Measure) {
    let numeric: Vec<&ColumnInfo> = columns.iter().filter(|c| is_numeric(&c.data_type)).collect();
    let find = |words: &[&str]| numeric.iter().find(|c| name_has(&c.name, words)).copied();

    let qty = find(&["qty", "quantity", "units", "unit_count"]);
    let price = find(&["price", "unit_cost", "rate"]);
    if let (Some(q), Some(p)) = (qty, price) {
        return (
            format!("{} * {}", quote_ident(&p.name), quote_ident(&q.name)),
            Measure {
                label: "sales".into(),
                explanation: format!("{} × {}", p.name, q.name),
                kind: "money".into(),
            },
        );
    }
    if let Some(c) = find(&["sales", "revenue", "amount", "total", "income", "spend", "value", "price", "cost"]) {
        return (
            quote_ident(&c.name),
            Measure { label: c.name.clone(), explanation: format!("total of {}", c.name), kind: "money".into() },
        );
    }
    let skip = ["id", "year", "month", "day", "week", "zip", "code", "phone", "number"];
    if let Some(c) = numeric.iter().find(|c| !name_has(&c.name, &skip)) {
        return (
            quote_ident(&c.name),
            Measure { label: c.name.clone(), explanation: format!("total of {}", c.name), kind: "number".into() },
        );
    }
    (
        "1".into(),
        Measure { label: "rows".into(), explanation: "number of rows".into(), kind: "count".into() },
    )
}

impl Workspace {
    /// Find the main trend and what stands out in it. `Ok(None)` when the dataset has no
    /// date column or too few periods to say anything useful.
    pub fn insights(&self, name: &str) -> Result<Option<Insights>> {
        self.dataset(name)?;
        let columns = self.columns(name)?;
        let Some(date_col) = columns.iter().find(|c| is_temporal(&c.data_type)) else {
            return Ok(None);
        };
        let table = quote_ident(name);
        let d = format!("CAST({} AS DATE)", quote_ident(&date_col.name));
        let (expr, measure) = choose_measure(&columns);

        // Pick a grain that gives a readable number of points.
        let span_days: Option<i64> = self.conn().query_row(
            &format!("SELECT date_diff('day', min({d}), max({d})) FROM {table}"),
            [],
            |row| row.get(0),
        )?;
        let Some(span_days) = span_days else { return Ok(None) };
        let (grain, grain_days) = if span_days > 120 {
            ("month", 30.0)
        } else if span_days > 21 {
            ("week", 7.0)
        } else {
            ("day", 1.0)
        };
        let period = format!("CAST(date_trunc('{grain}', {d}) AS DATE)");

        let mut series = Vec::new();
        let mut last_coverage_days = 0i64;
        {
            let mut stmt = self.conn().prepare(&format!(
                "SELECT CAST({period} AS VARCHAR), CAST(coalesce(sum({expr}), 0) AS DOUBLE),
                        date_diff('day', {period}, max({d})) + 1
                 FROM {table} WHERE {d} IS NOT NULL GROUP BY 1, {period} ORDER BY {period}"
            ))?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                series.push(Point { period: row.get(0)?, value: row.get(1)? });
                last_coverage_days = row.get(2)?;
            }
        }
        let partial_last = grain != "day" && series.len() > MIN_PERIODS && (last_coverage_days as f64) < grain_days * 0.6;
        let full: &[Point] = if partial_last { &series[..series.len() - 1] } else { &series };
        if full.len() < MIN_PERIODS {
            return Ok(Some(Insights {
                date_column: date_col.name.clone(),
                measure,
                grain: grain.into(),
                series,
                partial_last,
                first: None,
                last: None,
                overall_percent: None,
                biggest_drop: None,
                biggest_rise: None,
                peak: None,
                rising_streak: 0,
                top_category: None,
            }));
        }

        let first = full.first().cloned();
        let last = full.last().cloned();
        let overall_percent = match (&first, &last) {
            (Some(f), Some(l)) if f.value != 0.0 => Some((l.value - f.value) / f.value.abs()),
            _ => None,
        };

        let moves: Vec<Move> = full
            .windows(2)
            .enumerate()
            .map(|(i, w)| Move {
                index: i + 1,
                period: w[1].period.clone(),
                previous_period: w[0].period.clone(),
                value: w[1].value,
                previous_value: w[0].value,
                change: w[1].value - w[0].value,
                percent: if w[0].value != 0.0 { (w[1].value - w[0].value) / w[0].value.abs() } else { 0.0 },
                driver: None,
                breakdown: Vec::new(),
            })
            .collect();
        let biggest_drop = moves
            .iter()
            .filter(|m| m.change < 0.0)
            .min_by(|a, b| a.change.total_cmp(&b.change))
            .cloned();
        let biggest_rise = moves
            .iter()
            .filter(|m| m.change > 0.0)
            .max_by(|a, b| a.change.total_cmp(&b.change))
            .cloned();
        let peak = full.iter().max_by(|a, b| a.value.total_cmp(&b.value)).cloned();
        let rising_streak = moves.iter().rev().take_while(|m| m.change > 0.0).count();

        let categories = self.category_columns(name, &columns)?;
        let biggest_drop = match biggest_drop {
            Some(mut m) => {
                m.driver = self.driver(&table, &period, &expr, &categories, &m)?;
                if let Some(col) = m.driver.as_ref().map(|d| d.column.clone()) {
                    m.breakdown = self.breakdown(&table, &period, &expr, &col, &m)?;
                }
                Some(m)
            }
            None => None,
        };
        let biggest_rise = match biggest_rise {
            Some(mut m) => {
                m.driver = self.driver(&table, &period, &expr, &categories, &m)?;
                if let Some(col) = m.driver.as_ref().map(|d| d.column.clone()) {
                    m.breakdown = self.breakdown(&table, &period, &expr, &col, &m)?;
                }
                Some(m)
            }
            None => None,
        };
        // Rank categories in the column that explained the biggest move, else the first one.
        let focus = biggest_drop
            .as_ref()
            .and_then(|m| m.driver.as_ref())
            .or_else(|| biggest_rise.as_ref().and_then(|m| m.driver.as_ref()))
            .map(|d| d.column.clone())
            .or_else(|| categories.first().cloned());
        let top_category = match focus {
            Some(col) => self.top_category(&table, &expr, &col)?,
            None => None,
        };

        Ok(Some(Insights {
            date_column: date_col.name.clone(),
            measure,
            grain: grain.into(),
            series,
            partial_last,
            first,
            last,
            overall_percent,
            biggest_drop,
            biggest_rise,
            peak,
            rising_streak,
            top_category,
        }))
    }

    /// Text columns with a handful of distinct values (stores, products, regions).
    fn category_columns(&self, name: &str, columns: &[ColumnInfo]) -> Result<Vec<String>> {
        let mut out = Vec::new();
        for c in columns.iter().filter(|c| c.data_type.eq_ignore_ascii_case("VARCHAR")) {
            let n: i64 = self.conn().query_row(
                &format!("SELECT count(DISTINCT {}) FROM {}", quote_ident(&c.name), quote_ident(name)),
                [],
                |row| row.get(0),
            )?;
            if (2..=MAX_CATEGORIES).contains(&n) {
                out.push(c.name.clone());
            }
        }
        Ok(out)
    }

    /// The single category that explains most of a move, if one does.
    fn driver(&self, table: &str, period: &str, expr: &str, categories: &[String], m: &Move) -> Result<Option<Driver>> {
        let total = m.change;
        if total == 0.0 {
            return Ok(None);
        }
        let order = if total < 0.0 { "ASC" } else { "DESC" };
        let mut best: Option<Driver> = None;
        for col in categories {
            let c = quote_ident(col);
            let found = self.conn().query_row(
                &format!(
                    "SELECT CAST({c} AS VARCHAR),
                            CAST(coalesce(sum(CASE WHEN {period} = CAST(?1 AS DATE) THEN {expr} END), 0)
                               - coalesce(sum(CASE WHEN {period} = CAST(?2 AS DATE) THEN {expr} END), 0) AS DOUBLE) AS delta
                     FROM {table}
                     WHERE {period} IN (CAST(?1 AS DATE), CAST(?2 AS DATE)) AND {c} IS NOT NULL
                     GROUP BY 1 ORDER BY delta {order} LIMIT 1"
                ),
                params![m.period, m.previous_period],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?)),
            );
            let (category, change) = match found {
                Ok(v) => v,
                Err(duckdb::Error::QueryReturnedNoRows) => continue,
                Err(e) => return Err(e.into()),
            };
            let share = change / total;
            if share >= MIN_DRIVER_SHARE && best.as_ref().is_none_or(|b| share > b.share) {
                best = Some(Driver { column: col.clone(), category, change, share: share.min(1.0) });
            }
        }
        Ok(best)
    }

    /// How each category in `column` changed between the move's two periods.
    fn breakdown(&self, table: &str, period: &str, expr: &str, column: &str, m: &Move) -> Result<Vec<CategoryChange>> {
        let c = quote_ident(column);
        let order = if m.change < 0.0 { "ASC" } else { "DESC" };
        let mut stmt = self.conn().prepare(&format!(
            "SELECT CAST({c} AS VARCHAR),
                    CAST(coalesce(sum(CASE WHEN {period} = CAST(?1 AS DATE) THEN {expr} END), 0)
                       - coalesce(sum(CASE WHEN {period} = CAST(?2 AS DATE) THEN {expr} END), 0) AS DOUBLE) AS delta
             FROM {table}
             WHERE {period} IN (CAST(?1 AS DATE), CAST(?2 AS DATE)) AND {c} IS NOT NULL
             GROUP BY 1 ORDER BY delta {order} LIMIT 6"
        ))?;
        let rows = stmt.query_map(params![m.period, m.previous_period], |row| {
            Ok(CategoryChange { category: row.get(0)?, change: row.get(1)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The biggest category overall within one column.
    fn top_category(&self, table: &str, expr: &str, column: &str) -> Result<Option<CategoryShare>> {
        let c = quote_ident(column);
        let found = self.conn().query_row(
            &format!(
                "SELECT CAST({c} AS VARCHAR), CAST(sum({expr}) AS DOUBLE) AS v,
                        CAST(sum({expr}) / nullif(sum(sum({expr})) OVER (), 0) AS DOUBLE)
                 FROM {table} WHERE {c} IS NOT NULL GROUP BY 1 ORDER BY v DESC NULLS LAST LIMIT 1"
            ),
            [],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<f64>>(1)?, row.get::<_, Option<f64>>(2)?)),
        );
        match found {
            Ok((category, Some(value), Some(share))) => {
                Ok(Some(CategoryShare { column: column.to_string(), category, value, share }))
            }
            Ok(_) | Err(duckdb::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
}
