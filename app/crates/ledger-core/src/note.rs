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
}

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
            "coalesce(value,0)"
        };
        let sql = format!("WITH daily AS (SELECT {d}::DATE AS dt,{expr} AS v FROM {source} WHERE {d} IS NOT NULL),
            buckets AS (SELECT date_trunc({unit},dt)::DATE AS p, min(dt) AS lo,max(dt) AS hi,
                count(*) AS n,count(*)-count(v) AS blanks,{value} AS value FROM daily GROUP BY 1),
            bounds AS (SELECT min(lo) AS first_day,max(hi) AS last_day,min(p) AS first_bucket,max(p) AS last_bucket FROM buckets),
            -- The last weekday this business usually trades on, if it has a habit.
            habit AS (SELECT max(dow) AS last_dow FROM (SELECT isodow(dt) AS dow FROM daily GROUP BY 1
                HAVING count(DISTINCT date_trunc('week',dt))*2 >= (SELECT count(DISTINCT date_trunc('week',dt)) FROM daily))),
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

    pub fn note(&self, name: &str) -> Result<Option<Note>> {
        let (m, source) = self.analysis(name)?;
        let Some(date) = &m.date_column else { return Ok(None) };
        let weeks = self.periods(&source, date, &m.measure, "week")?;
        let (grain, periods) = if weeks.iter().filter(|p| !p.partial_start && !p.partial_end).count() >= 5 {
            ("week", weeks)
        } else {
            ("month", self.periods(&source, date, &m.measure, "month")?)
        };
        let Some((index, now)) = periods
            .iter()
            .enumerate()
            .rev()
            .find(|(_, p)| !p.partial_end && !p.partial_start)
        else {
            return Ok(None);
        };
        let Some(value) = now.value else { return Ok(None) };
        let history = &periods[..index];
        let previous = history.last().filter(|p| !p.partial_start).and_then(|p| p.value);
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
        let n = compared.len() as f64;
        let typical = (compared.len() >= 4).then(|| compared.iter().map(|(_, v)| v).sum::<f64>() / n);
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
            ignored_partial: periods.last().filter(|p| p.partial_end).map(|p| p.start.clone()),
            blank_measure_rows: now.blanks,
            rows_used: now.rows,
        };
        if let Some(base) = typical {
            let sd = (compared.iter().map(|(_, v)| (v - base).powi(2)).sum::<f64>() / n).sqrt();
            note.unusual = (value - base).abs() > (base.abs() * 0.1).max(sd);
            if !matches!(m.measure, MeasureChoice::Average { .. }) {
                let entries = compared.iter().map(|(p, _)| p.rows).sum::<i64>() as f64 / n;
                let rate = base / entries;
                let count = now.rows as f64;
                let now_rate = if count > 0. { value / count } else { rate };
                if !matches!(m.measure, MeasureChoice::Count) {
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
                (note.driver_column, note.drivers) =
                    self.note_drivers(&source, &m, date, grain, &now.start, &starts, (value - base, base))?;
            }
        }
        Ok(Some(note))
    }

    fn note_drivers(
        &self,
        source: &str,
        m: &Meaning,
        date: &str,
        grain: &str,
        now: &str,
        compared: &[&str],
        (gap, typical): (f64, f64),
    ) -> Result<(Option<String>, Vec<CategoryChange>)> {
        let mut best = Vec::new();
        let mut column = None;
        let mut strongest = -1.;
        let baseline = compared.iter().map(|d| quote_literal(d)).collect::<Vec<_>>().join(",");
        let period = format!("date_trunc({},{})::DATE", quote_literal(grain), quote_ident(date));
        let expr = m.measure.expression();
        for col in &m.categories {
            let c = quote_ident(col);
            let mut stmt = self.conn().prepare(&format!(
                "SELECT coalesce({c}, '(blank)'),
                coalesce(sum({expr}) FILTER (WHERE {period}=?1::DATE),0)
                - coalesce(sum({expr}) FILTER (WHERE {period}<>?1::DATE),0)/{0} AS delta,
                coalesce(sum({expr}) FILTER (WHERE {period}<>?1::DATE),0)/{0} AS usual
                FROM {source} WHERE {period} IN (?1,{baseline}) GROUP BY {c}
                ORDER BY abs(delta) DESC,1 LIMIT 5",
                compared.len()
            ))?;
            let changes = stmt
                .query_map([now], |r| {
                    Ok((
                        CategoryChange {
                            category: r.get(0)?,
                            change: r.get(1)?,
                        },
                        r.get::<_, f64>(2)?,
                    ))
                })?
                .collect::<duckdb::Result<Vec<_>>>()?;
            // Every column adds up to the same gap. The useful one is where the change was least evenly spread.
            let uneven = changes
                .iter()
                .map(|(c, usual)| {
                    let expected = if typical != 0. { gap * usual / typical } else { 0. };
                    (c.change - expected).abs()
                })
                .fold(0., f64::max);
            if !changes.is_empty() && uneven > strongest {
                strongest = uneven;
                column = Some(col.clone());
                best = changes.into_iter().map(|(c, _)| c).collect();
            }
        }
        Ok((column, best))
    }
}
