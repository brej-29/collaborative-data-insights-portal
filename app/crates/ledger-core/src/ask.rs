//! Plain-English questions. A model turns a question into a [`Request`]; this module checks it
//! and computes the [`Answer`]. The model never sees rows or private columns, and every number
//! shown comes from here.

use duckdb::params_from_iter;
use serde::{Deserialize, Serialize};

use crate::ident::{quote_ident, quote_literal};
use crate::meaning::MeasureChoice;
use crate::{Error, Result, Workspace};

/// What the model may see about a dataset.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Context {
    pub measure: String,
    pub measure_kind: String,
    pub first_date: String,
    pub last_date: String,
    /// Start and end of the latest full week, if there is one.
    pub latest_week: Option<(String, String)>,
    /// Comparable columns and up to [`MAX_VALUES`] of their values. Private columns are left out.
    pub columns: Vec<(String, Vec<String>)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Filter {
    pub column: String,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    /// Any day in a week: the engine works out its Monday to Sunday, so the model need not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub week_of: Option<String>,
    #[serde(default)]
    pub filters: Vec<Filter>,
    #[serde(default)]
    pub split_by: Option<String>,
    /// Also compute the same length of time just before.
    #[serde(default)]
    pub compare_previous: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub category: String,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Previous {
    pub from: String,
    pub to: String,
    pub value: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub request: Request,
    pub measure: String,
    pub measure_kind: String,
    /// `None` only for an average with no rows.
    pub value: Option<f64>,
    pub rows: i64,
    pub split: Vec<Part>,
    pub previous: Option<Previous>,
}

const MAX_VALUES: usize = 40;

impl Workspace {
    pub fn ask_context(&self, name: &str) -> Result<Context> {
        let (m, source) = self.analysis(name)?;
        let date = m.date_column.as_deref().ok_or_else(|| Error::Invalid("Choose a date column first.".into()))?;
        let measured: Vec<&String> = match &m.measure {
            MeasureChoice::Sum { column } | MeasureChoice::Average { column } => vec![column],
            MeasureChoice::Product { price, quantity } => vec![price, quantity],
            MeasureChoice::Count => vec![],
        };
        if m.personal.iter().any(|p| p == date || measured.contains(&p)) {
            return Err(Error::Invalid("The date or amount column is marked private, so questions about it are not sent anywhere.".into()));
        }
        let d = quote_ident(date);
        let (first_date, last_date) = self.conn().query_row(
            &format!("SELECT min({d})::DATE::VARCHAR, max({d})::DATE::VARCHAR FROM {source}"),
            [],
            |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?)),
        )?;
        let (Some(first_date), Some(last_date)) = (first_date, last_date) else {
            return Err(Error::Invalid("There are no dated rows to ask about.".into()));
        };
        let latest_week = self
            .note(name)?
            .filter(|n| n.grain == "week")
            .map(|n| (n.period, n.period_end));
        let mut columns = Vec::new();
        for col in &m.categories {
            let c = quote_ident(col);
            let mut stmt = self.conn().prepare(&format!(
                "SELECT {c}::VARCHAR FROM {source} WHERE {c} IS NOT NULL GROUP BY 1 ORDER BY count(*) DESC, 1 LIMIT {MAX_VALUES}"
            ))?;
            let values = stmt.query_map([], |r| r.get(0))?.collect::<duckdb::Result<_>>()?;
            columns.push((col.clone(), values));
        }
        let measure = m.measure.description();
        Ok(Context { measure: measure.label, measure_kind: measure.kind, first_date, last_date, latest_week, columns })
    }

    pub fn answer(&self, name: &str, request: &Request) -> Result<Answer> {
        let (m, source) = self.analysis(name)?;
        let date = m.date_column.as_deref().ok_or_else(|| Error::Invalid("Choose a date column first.".into()))?;
        let known = |col: &str| m.categories.iter().any(|c| c == col);
        for f in &request.filters {
            if !known(&f.column) {
                return Err(refused(&f.column));
            }
        }
        if let Some(col) = &request.split_by {
            if !known(col) {
                return Err(refused(col));
            }
        }
        let (from, to) = match &request.week_of {
            Some(day) => (day.clone(), day.clone()),
            None => (request.from.clone(), request.to.clone()),
        };
        let week = request.week_of.is_some();
        let (from, to) = self.conn().query_row(
            "SELECT CASE WHEN ? THEN date_trunc('week', try_cast(?::VARCHAR AS DATE))::DATE ELSE try_cast(?::VARCHAR AS DATE) END::VARCHAR,
                    CASE WHEN ? THEN (date_trunc('week', try_cast(?::VARCHAR AS DATE)) + INTERVAL 6 DAY)::DATE ELSE try_cast(?::VARCHAR AS DATE) END::VARCHAR",
            duckdb::params![week, &from, &from, week, &to, &to],
            |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?)),
        )?;
        let (Some(from), Some(to)) = (from, to) else {
            return Err(Error::Invalid("I could not tell which dates that question is about, or this file does not hold what it needs. Try naming a week, a month or two dates.".into()));
        };
        if from > to {
            return Err(Error::Invalid("The start date is after the end date.".into()));
        }

        let d = quote_ident(date);
        let mut args: Vec<String> = Vec::new();
        let mut filter = String::new();
        for f in &request.filters {
            let marks = vec!["?"; f.values.len().max(1)].join(",");
            filter.push_str(&format!(" AND {}::VARCHAR IN ({marks})", quote_ident(&f.column)));
            args.extend(f.values.iter().cloned());
            if f.values.is_empty() {
                args.push(String::new());
            }
        }
        let expr = m.measure.expression();
        let agg = if matches!(m.measure, MeasureChoice::Average { .. }) { "avg(v)" } else { "coalesce(sum(v),0)" };
        let rows_in = |from: &str, to: &str| {
            format!("(SELECT *, {expr} AS v FROM {source} WHERE {d}::DATE BETWEEN {}::DATE AND {}::DATE{filter})",
                quote_literal(from), quote_literal(to))
        };
        let total = |from: &str, to: &str| -> Result<(Option<f64>, i64)> {
            Ok(self.conn().query_row(
                &format!("SELECT {agg}::DOUBLE, count(*) FROM {}", rows_in(from, to)),
                params_from_iter(&args),
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?)
        };
        let (value, rows) = total(&from, &to)?;
        let split = match &request.split_by {
            None => Vec::new(),
            Some(col) => {
                let c = quote_ident(col);
                let mut stmt = self.conn().prepare(&format!(
                    "SELECT coalesce({c}::VARCHAR, '(blank)'), {agg}::DOUBLE AS value FROM {} GROUP BY 1 ORDER BY value DESC NULLS LAST, 1",
                    rows_in(&from, &to)
                ))?;
                let parts = stmt
                    .query_map(params_from_iter(&args), |r| Ok(Part { category: r.get(0)?, value: r.get::<_, Option<f64>>(1)?.unwrap_or(0.) }))?
                    .collect::<duckdb::Result<_>>()?;
                parts
            }
        };
        let previous = if request.compare_previous {
            // Whole calendar months compare with the months before; anything else with the same number of days.
            let (p_from, p_to): (String, String) = self.conn().query_row(
                "WITH s AS (SELECT ?::DATE AS f, ?::DATE AS t),
                 k AS (SELECT f, t, day(f) = 1 AND t = last_day(t) AS whole, datediff('month', f, t) + 1 AS months, t - f + 1 AS days FROM s)
                 SELECT (CASE WHEN whole THEN f - to_months(months::INTEGER) ELSE f - days::INTEGER END)::DATE::VARCHAR, (f - 1)::DATE::VARCHAR FROM k",
                [&from, &to],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let (value, _) = total(&p_from, &p_to)?;
            Some(Previous { from: p_from, to: p_to, value })
        } else {
            None
        };
        let measure = m.measure.description();
        let request = Request { from, to, week_of: None, ..request.clone() };
        Ok(Answer { request, measure: measure.label, measure_kind: measure.kind, value, rows, split, previous })
    }
}

fn refused(column: &str) -> Error {
    Error::Invalid(format!("I can only compare by columns marked as comparable, and {column} is not one of them."))
}

impl Answer {
    /// Every number a sentence about this answer may contain.
    pub fn numbers(&self) -> Vec<f64> {
        let mut out = vec![self.rows as f64];
        out.extend(self.value);
        out.extend(self.split.iter().map(|p| p.value));
        if let (Some(now), Some(Previous { value: Some(before), .. })) = (self.value, &self.previous) {
            out.extend([*before, now - before]);
            if *before != 0. {
                out.push((now - before) / before * 100.);
            }
        }
        if let Some(total) = self.value.filter(|v| *v != 0. && self.measure_kind != "number") {
            out.extend(self.split.iter().map(|p| p.value / total * 100.));
        }
        let mut dates = vec![&self.request.from, &self.request.to];
        if let Some(p) = &self.previous {
            dates.extend([&p.from, &p.to]);
        }
        for d in dates {
            out.extend(d.split('-').filter_map(|part| part.parse::<f64>().ok()));
        }
        out
    }

    /// True when every number written in `text` is one of [`Answer::numbers`], allowing for rounding.
    pub fn supports(&self, text: &str) -> bool {
        let allowed = self.numbers();
        written_numbers(text).iter().all(|&(value, tolerance)| {
            allowed.iter().any(|a| (a.abs() - value).abs() <= tolerance + 1e-9)
        })
    }

    /// A plain sentence that needs no model.
    pub fn sentence(&self) -> String {
        let span = if self.request.from == self.request.to {
            self.request.from.clone()
        } else {
            format!("{} to {}", self.request.from, self.request.to)
        };
        let filters: Vec<String> = self.request.filters.iter().map(|f| f.values.join(" and ")).collect();
        let what = if filters.is_empty() { self.measure.clone() } else { format!("{} for {}", self.measure, filters.join(", ")) };
        let mut text = match self.value {
            Some(v) => format!("{what}, {span}: {}.", plain(v)),
            None => format!("{what}, {span}: no rows."),
        };
        if let Some(Previous { from, to, value: Some(before) }) = &self.previous {
            text.push_str(&format!(" The {from} to {to} before it: {}.", plain(*before)));
        }
        if let Some(top) = self.split.first() {
            text.push_str(&format!(" Largest: {} at {}.", top.category, plain(top.value)));
        }
        text
    }
}

fn plain(v: f64) -> String {
    let cents = (v * 100.).round() / 100.;
    let whole = cents.trunc().abs() as i64;
    let mut digits = whole.to_string();
    let mut i = digits.len() as isize - 3;
    while i > 0 {
        digits.insert(i as usize, ',');
        i -= 3;
    }
    let fraction = ((cents.abs() - whole as f64) * 100.).round() as i64;
    let sign = if cents < 0. { "-" } else { "" };
    if fraction == 0 { format!("{sign}{digits}") } else { format!("{sign}{digits}.{fraction:02}") }
}

/// Numbers in prose with how far off each may be from rounding: "5.2k" is 5,200 give or take 50.
fn written_numbers(text: &str) -> Vec<(f64, f64)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len()
            && (chars[i].is_ascii_digit()
                || (matches!(chars[i], ',' | '.') && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit())))
        {
            i += 1;
        }
        let raw: String = chars[start..i].iter().filter(|c| **c != ',').collect();
        let decimals = raw.split_once('.').map_or(0, |(_, f)| f.len()) as i32;
        let Ok(mut value) = raw.parse::<f64>() else { continue };
        let mut step = 10f64.powi(-decimals) / 2.;
        let scale = match chars.get(i) {
            Some('k' | 'K') if !chars.get(i + 1).is_some_and(|c| c.is_alphabetic()) => 1e3,
            Some('m' | 'M') if !chars.get(i + 1).is_some_and(|c| c.is_alphabetic()) => 1e6,
            _ => 1.,
        };
        value *= scale;
        step *= scale;
        out.push((value, step));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer() -> Answer {
        Answer {
            request: Request { from: "2026-06-29".into(), to: "2026-07-05".into(), week_of: None, filters: vec![], split_by: None, compare_previous: true },
            measure: "sales".into(),
            measure_kind: "money".into(),
            value: Some(5239.2),
            rows: 110,
            split: vec![Part { category: "Rye loaf".into(), value: 1510.4 }],
            previous: Some(Previous { from: "2026-06-22".into(), to: "2026-06-28".into(), value: Some(6765.25) }),
        }
    }

    #[test]
    fn rounded_numbers_from_the_answer_are_allowed() {
        let a = answer();
        assert!(a.supports("Sales were 5.2k in the week of 29 June 2026, down 22.6% from 6,765.25."));
        assert!(a.supports("₹5,239 from 110 entries; Rye loaf led with 1,510 (29%)."));
        assert!(a.supports("Sales fell by 1,526.05."));
    }

    #[test]
    fn a_number_not_in_the_answer_is_caught() {
        let a = answer();
        assert!(!a.supports("Sales were 5.9k."));
        assert!(!a.supports("Sales rose 40%."));
        assert!(!a.supports("Croissants made 300."));
    }

    #[test]
    fn the_plain_sentence_needs_no_model() {
        assert_eq!(
            answer().sentence(),
            "sales, 2026-06-29 to 2026-07-05: 5,239.20. The 2026-06-22 to 2026-06-28 before it: 6,765.25. Largest: Rye loaf at 1,510.40."
        );
        assert!(answer().supports(&answer().sentence()));
    }
}
