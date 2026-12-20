//! Automatic trend analysis: find the story in a dataset without any AI.
//!
//! The steps are deliberately simple and explainable:
//! 1. take the date column and measure from the dataset's meaning (proposed, or confirmed by the owner);
//! 2. add the measure up per month, week or day;
//! 3. find the overall change, the biggest drop and rise, the peak and the current streak;
//! 4. for the biggest drop, find which category (store, product, …) caused most of it.
//!
//! Results are structured numbers. The UI turns them into sentences, and a language
//! model may rephrase them later, but the numbers always come from here.

use duckdb::params;
use serde::Serialize;

use crate::ident::quote_ident;
use crate::{MeasureChoice, Result, Workspace};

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
    /// The first period starts part-way through, so it is drawn but not judged.
    pub partial_first: bool,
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

impl Workspace {
    /// Find the main trend and what stands out in it. `Ok(None)` when the dataset has no
    /// date column or too few periods to say anything useful.
    pub fn insights(&self, name: &str) -> Result<Option<Insights>> {
        let (meaning, source) = self.analysis(name)?;
        let Some(date_column) = meaning.date_column.clone() else { return Ok(None) };
        let table = source;
        let d = format!("CAST({} AS DATE)", quote_ident(&date_column));
        let expr = meaning.measure.expression();
        let measure = meaning.measure.description();

        // Pick a grain that gives a readable number of points.
        let span_days: Option<i64> = self.conn().query_row(
            &format!("SELECT date_diff('day', min({d}), max({d})) FROM {table}"),
            [],
            |row| row.get(0),
        )?;
        let Some(span_days) = span_days else { return Ok(None) };
        let grain = if span_days > 120 {
            "month"
        } else if span_days > 21 {
            "week"
        } else {
            "day"
        };
        let period = format!("CAST(date_trunc('{grain}', {d}) AS DATE)");

        // An average has no value in an empty period, so those are not drawn.
        let mut periods = self.periods(&table, &date_column, &meaning.measure, grain)?;
        periods.retain(|p| p.value.is_some());
        let series: Vec<Point> =
            periods.iter().map(|p| Point { period: p.start.clone(), value: p.value.unwrap_or(0.0) }).collect();
        let partial_first = periods.first().is_some_and(|p| p.partial_start);
        let partial_last = periods.last().is_some_and(|p| p.partial_end);
        let start = usize::from(partial_first);
        let mut end = (series.len() - usize::from(partial_last)).max(start);
        // Empty periods before a stray late date are not a collapse.
        while end > start && periods[end - 1].rows == 0 {
            end -= 1;
        }
        let full = &series[start..end];
        if full.len() < MIN_PERIODS {
            return Ok(Some(Insights {
                date_column,
                measure,
                grain: grain.into(),
                series,
                partial_first,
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
                index: start + i + 1,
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
        // Closing and reopening are not a fall and a rise in business.
        let traded = |m: &&Move| periods[m.index].rows > 0 && periods[m.index - 1].rows > 0;
        let biggest_drop = moves
            .iter()
            .filter(|m| m.change < 0.0 && traded(m))
            .min_by(|a, b| a.change.total_cmp(&b.change))
            .cloned();
        let biggest_rise = moves
            .iter()
            .filter(|m| m.change > 0.0 && traded(m))
            .max_by(|a, b| a.change.total_cmp(&b.change))
            .cloned();
        let peak = full.iter().max_by(|a, b| a.value.total_cmp(&b.value)).cloned();
        let rising_streak = moves.iter().rev().take_while(|m| m.change > 0.0).count();

        // Parts of an average do not add up to it, so nothing is credited with the change.
        let categories = if matches!(meaning.measure, MeasureChoice::Average { .. }) { Vec::new() } else { meaning.categories };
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
            date_column,
            measure,
            grain: grain.into(),
            series,
            partial_first,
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
