use serde::Serialize;

use crate::ident::{quote_ident, quote_literal};
use crate::{CategoryChange, Meaning, MeasureChoice, Result, Workspace};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub grain: String,
    pub period: String,
    pub period_end: String,
    pub value: f64,
    pub previous: Option<f64>,
    pub typical: Option<f64>,
    pub typical_periods: usize,
    pub versus_typical: Option<f64>,
    pub unusual: bool,
    pub volume: Option<Effect>,
    pub average: Option<Effect>,
    pub drivers: Vec<CategoryChange>,
    pub driver_column: Option<String>,
    pub closed_before: Vec<String>,
    pub ignored_partial: Option<String>,
    pub blank_measure_rows: i64,
    pub rows_used: i64,
    /// The nearest full periods either side that can be opened with `note_for`.
    pub earlier: Option<String>,
    pub later: Option<String>,
    /// Every category column against its usual level, largest change first.
    pub breakdowns: Vec<Breakdown>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Breakdown {
    pub column: String,
    pub parts: Vec<Part>,
    /// Categories with a smaller change that are not listed.
    pub more: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub category: String,
    pub now: f64,
    pub typical: f64,
}

const MAX_PARTS: usize = 12;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    pub now: f64,
    pub typical: f64,
    pub contribution: f64,
}

pub(crate) struct Period {
    pub start: String,
    pub end: String,
    pub value: Option<f64>,
    pub rows: i64,
    blanks: i64,
    pub partial_start: bool,
    pub partial_end: bool,
}

fn comparison(history: &[Period]) -> (Vec<(&Period, f64)>, Vec<String>) {
    let mut closed_before = Vec::new();
    let mut compared = Vec::new();
    for p in history.iter().rev().filter(|p| !p.partial_start) {
        if p.rows == 0 {
            closed_before.push(p.start.clone())
        } else if let Some(v) = p.value {
            compared.push((p, v))
        }
        if compared.len() == 8 {
            break;
        }
    }
    closed_before.reverse();
    (compared, closed_before)
}

fn usual_level(compared: &[(&Period, f64)]) -> Option<f64> {
    (compared.len() >= 4).then(|| compared.iter().map(|(_, v)| v).sum::<f64>() / compared.len() as f64)
}

impl Period {
    fn readable(&self) -> bool {
        !self.partial_end && !self.partial_start && self.value.is_some() && self.rows > 0
    }
}

fn csv_text(text: &str) -> String {
    let prefix = if text.starts_with(['=', '+', '-', '@']) { "'" } else { "" };
    if text.contains([',', '"', '\r', '\n']) {
        format!("\"{prefix}{}\"", text.replace('"', "\"\""))
    } else {
        format!("{prefix}{text}")
    }
}

impl Workspace {
    pub(crate) fn periods(
        &self,
        source: &str,
        date: &str,
        measure: &MeasureChoice,
        grain: &str,
    ) -> Result<Vec<Period>> {
        let d = quote_ident(date);
        let expr = measure.expression();
        let tolerance = match grain {
            "week" => 1,
            "month" => 3,
            _ => 0,
        };
        let unit = quote_literal(grain);
        let interval = quote_literal(&format!("1 {grain}"));
        let value = match measure {
            MeasureChoice::Average { .. } => "avg(v)",
            _ => "sum(v)",
        };
        let empty = if matches!(measure, MeasureChoice::Average { .. }) {
            "value"
        } else {
            "CASE WHEN n IS NULL THEN 0 ELSE value END"
        };
        let sql = format!("WITH daily AS (SELECT {d}::DATE AS dt,{expr} AS v FROM {source} WHERE {d} IS NOT NULL),
            buckets AS (SELECT date_trunc({unit},dt)::DATE AS p, min(dt) AS lo,max(dt) AS hi,
                count(*) AS n,count(*)-count(v) AS blanks,{value} AS value FROM daily GROUP BY 1),
            bounds AS (SELECT min(lo) AS first_day,max(hi) AS last_day,min(p) AS first_bucket,max(p) AS last_bucket FROM buckets),
            -- The last weekday this business usually trades on, if it has a habit.
            habit AS (SELECT max(dow) AS last_dow FROM (SELECT isodow(dt) AS dow FROM daily GROUP BY 1
                HAVING count(DISTINCT date_trunc('week',dt))*4 >= (SELECT count(DISTINCT date_trunc('week',dt)) FROM daily))),
            calendar AS (SELECT day::DATE AS start_day,(day + {interval}::INTERVAL)::DATE - 1 AS end_day,first_day,last_day
                FROM bounds, generate_series(first_bucket,last_bucket,{interval}::INTERVAL) AS seq(day))
            SELECT start_day::VARCHAR,end_day::VARCHAR,{empty}::DOUBLE,coalesce(n,0),coalesce(blanks,0),
                first_day-start_day>{tolerance}, end_day-last_day>{tolerance} AND ({unit}<>'week' OR isodow(last_day)<coalesce((SELECT last_dow FROM habit),7))
            FROM calendar LEFT JOIN buckets ON p=start_day ORDER BY start_day");
        let mut stmt = self.conn().prepare(&sql)?;
        let periods = stmt.query_map([], |r| {
            Ok(Period {
                start: r.get(0)?,
                end: r.get(1)?,
                value: r.get(2)?,
                rows: r.get(3)?,
                blanks: r.get(4)?,
                partial_start: r.get(5)?,
                partial_end: r.get(6)?,
            })
        })?;
        Ok(periods.collect::<duckdb::Result<_>>()?)
    }

    fn note_periods(&self, source: &str, date: &str, measure: &MeasureChoice) -> Result<(&'static str, Vec<Period>)> {
        let weeks = self.periods(source, date, measure, "week")?;
        // Weekly only when most trading weeks sit next to another one, so monthly totals go monthly
        // but one stray far-off date does not.
        let full: Vec<_> = weeks.iter().filter(|p| !p.partial_start && !p.partial_end).collect();
        let with_rows = full.iter().filter(|p| p.rows > 0).count();
        let adjacent = full.windows(2).filter(|w| w[0].rows > 0 && w[1].rows > 0).count();
        Ok(if with_rows >= 5 && adjacent * 2 >= with_rows {
            ("week", weeks)
        } else {
            ("month", self.periods(source, date, measure, "month")?)
        })
    }

    /// The note for the latest full period.
    pub fn note(&self, name: &str) -> Result<Option<Note>> {
        self.note_for(name, None)
    }

    /// The note for the full period starting on `start`, judged only against what came before it.
    pub fn note_for(&self, name: &str, start: Option<&str>) -> Result<Option<Note>> {
        let (m, source) = self.analysis(name)?;
        let Some(date) = &m.date_column else { return Ok(None) };
        let (grain, periods) = self.note_periods(&source, date, &m.measure)?;
        // An empty period is named as closed in later notes, but has no note of its own.
        let readable = |p: &&Period| p.readable();
        let found = match start {
            Some(s) => periods.iter().position(|p| p.start == s && readable(&p)),
            None => periods.iter().rposition(|p| readable(&p)),
        };
        let Some(index) = found else { return Ok(None) };
        let now = &periods[index];
        let Some(value) = now.value else { return Ok(None) };
        let later = periods[index + 1..].iter().find(readable).map(|p| p.start.clone());
        let history = &periods[..index];
        let previous = history.last().filter(|p| !p.partial_start).and_then(|p| p.value);
        let (compared, closed_before) = comparison(history);
        let n = compared.len() as f64;
        let typical = usual_level(&compared);
        let mut note = Note {
            grain: grain.into(),
            period: now.start.clone(),
            period_end: now.end.clone(),
            value,
            previous,
            typical,
            typical_periods: compared.len(),
            versus_typical: typical.filter(|v| *v != 0.).map(|v| (value - v) / v.abs()),
            unusual: false,
            volume: None,
            average: None,
            drivers: Vec::new(),
            driver_column: None,
            closed_before,
            ignored_partial: periods
                .last()
                .filter(|p| p.partial_end && later.is_none())
                .map(|p| p.start.clone()),
            blank_measure_rows: now.blanks,
            rows_used: now.rows,
            earlier: history.iter().rev().find(readable).map(|p| p.start.clone()),
            later,
            breakdowns: Vec::new(),
        };
        if let Some(base) = typical {
            let sd = (compared.iter().map(|(_, v)| (v - base).powi(2)).sum::<f64>() / n).sqrt();
            note.unusual = (value - base).abs() > (base.abs() * 0.1).max(sd);
            if !matches!(m.measure, MeasureChoice::Average { .. }) {
                let entries = compared.iter().map(|(p, _)| p.rows - p.blanks).sum::<i64>() as f64 / n;
                let rate = base / entries;
                let count = (now.rows - now.blanks) as f64;
                let now_rate = if count > 0. { value / count } else { rate };
                if !matches!(m.measure, MeasureChoice::Count) && entries > 0. {
                    note.volume = Some(Effect {
                        now: count,
                        typical: entries,
                        contribution: (count - entries) * rate,
                    });
                    note.average = Some(Effect {
                        now: now_rate,
                        typical: rate,
                        contribution: count * (now_rate - rate),
                    });
                }
                let starts = compared.iter().map(|(p, _)| p.start.as_str()).collect::<Vec<_>>();
                let (column, all) = self.note_breakdowns(&source, &m, date, grain, &now.start, &starts, (value - base, base))?;
                if let Some(b) = column.and_then(|i: usize| all.get(i)) {
                    note.driver_column = Some(b.column.clone());
                    note.drivers = b
                        .parts
                        .iter()
                        .take(5)
                        .map(|p| CategoryChange { category: p.category.clone(), change: p.now - p.typical })
                        .collect();
                }
                note.breakdowns = all;
            }
        }
        Ok(Some(note))
    }

    pub fn save_note_csv(&self, name: &str, path: &std::path::Path) -> Result<()> {
        use std::fmt::Write;
        let (m, source) = self.analysis(name)?;
        let date = m.date_column.as_deref().ok_or_else(|| crate::Error::Invalid("Choose a date column first.".into()))?;
        let (_, periods) = self.note_periods(&source, date, &m.measure)?;
        let mut csv = String::from("Start,End,Value,Entries,Usual level,Difference,Judged\r\n");
        // Cents are enough for a spreadsheet; this also hides float noise like 5239.200000000001.
        let number = |v: Option<f64>| v.map(|x| ((x * 100.).round() / 100.).to_string()).unwrap_or_default();
        for (i, p) in periods.iter().enumerate() {
            let typical = if p.readable() { usual_level(&comparison(&periods[..i]).0) } else { None };
            let difference = typical.zip(p.value).map(|(base, v)| v - base);
            write!(csv, "{},{},{},{},{},{},{}\r\n", csv_text(&p.start), csv_text(&p.end), number(p.value),
                p.rows - p.blanks, number(typical), number(difference), if typical.is_some() { "yes" } else { "no" })
                .expect("writing to a String");
        }
        Ok(std::fs::write(path, csv)?)
    }

    /// Every category column, and the index of the one that says most about the gap.
    #[allow(clippy::too_many_arguments)]
    fn note_breakdowns(
        &self,
        source: &str,
        m: &Meaning,
        date: &str,
        grain: &str,
        now: &str,
        compared: &[&str],
        (gap, typical): (f64, f64),
    ) -> Result<(Option<usize>, Vec<Breakdown>)> {
        let mut all = Vec::new();
        let mut best = None;
        let mut strongest = -1.;
        let baseline = compared.iter().map(|d| quote_literal(d)).collect::<Vec<_>>().join(",");
        let period = format!("date_trunc({},{})::DATE", quote_literal(grain), quote_ident(date));
        let expr = m.measure.expression();
        for col in &m.categories {
            let c = quote_ident(col);
            let mut stmt = self.conn().prepare(&format!(
                "SELECT coalesce({c}, '(blank)'),
                coalesce(sum({expr}) FILTER (WHERE {period}=?1::DATE),0)::DOUBLE AS latest,
                coalesce(sum({expr}) FILTER (WHERE {period}<>?1::DATE),0)::DOUBLE/{0} AS usual
                FROM {source} WHERE {period} IN (?1,{baseline}) GROUP BY {c}
                ORDER BY abs(latest-usual) DESC,1",
                compared.len()
            ))?;
            let mut parts = stmt
                .query_map([now], |r| Ok(Part { category: r.get(0)?, now: r.get(1)?, typical: r.get(2)? }))?
                .collect::<duckdb::Result<Vec<_>>>()?;
            // Every column adds up to the same gap. The useful one is where the change was least evenly spread.
            let uneven = parts
                .iter()
                .map(|p| {
                    let expected = if typical != 0. { gap * p.typical / typical } else { 0. };
                    (p.now - p.typical - expected).abs()
                })
                .fold(0., f64::max);
            if parts.is_empty() {
                continue;
            }
            if uneven > strongest {
                strongest = uneven;
                best = Some(all.len());
            }
            let more = parts.len().saturating_sub(MAX_PARTS);
            parts.truncate(MAX_PARTS);
            all.push(Breakdown { column: col.clone(), parts, more });
        }
        Ok((best, all))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn csv_text_guards_formula_prefixes_and_quotes_special_characters() {
        for text in ["=1+1", "+1", "-1", "@x"] {
            assert_eq!(super::csv_text(text), format!("'{text}"));
        }
        assert_eq!(super::csv_text("=a,\"b\""), "\"'=a,\"\"b\"\"\"");
    }
}
