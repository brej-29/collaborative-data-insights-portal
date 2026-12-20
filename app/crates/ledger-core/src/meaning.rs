use std::collections::HashMap;

use duckdb::{params, OptionalExt};
use serde::{Deserialize, Serialize};

use crate::ident::{quote_ident, quote_literal};
use crate::import::{amount_sql, date_sql, sql_list, strings};
use crate::{ColumnInfo, Error, ImportReport, Measure, Result, Unreadable, Workspace};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum MeasureChoice {
    Sum { column: String },
    Product { price: String, quantity: String },
    Average { column: String },
    Count,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meaning {
    pub date_column: Option<String>,
    pub day_first: bool,
    pub measure: MeasureChoice,
    pub categories: Vec<String>,
    pub personal: Vec<String>,
    pub status_column: Option<String>,
    pub excluded_values: Vec<String>,
    pub remove_duplicates: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ValueCount {
    pub value: String,
    pub rows: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub meaning: Meaning,
    pub confirmed: bool,
    pub reused: bool,
    pub date_options: Vec<String>,
    pub amount_options: Vec<String>,
    pub category_options: Vec<String>,
    pub status_values: Vec<ValueCount>,
    pub date_ambiguous: bool,
    pub duplicate_rows: i64,
    /// Rows dated after today, such as bookings to come. They are kept but not counted.
    pub future_rows: i64,
    pub rows_total: i64,
    pub rows_used: i64,
    pub report: ImportReport,
}

/// Split a heading into lower-case words: `date_of_birth`, `CustomerID` and `Vch No.` all work.
fn words(name: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut lower_before = false;
    for ch in name.chars() {
        if !ch.is_alphanumeric() || (ch.is_uppercase() && lower_before) {
            out.push(String::new());
        }
        if ch.is_alphanumeric() {
            out.last_mut().expect("starts with one word").extend(ch.to_lowercase());
        }
        lower_before = ch.is_lowercase();
    }
    out.retain(|w| !w.is_empty());
    out
}

/// Whole words only, so `paid` is not an `id`.
pub(crate) fn has_word(name: &str, list: &[&str]) -> bool {
    words(name).iter().any(|w| list.contains(&w.as_str()))
}

/// `InvoiceNo` and `user_id` label things. `number of visits` counts them.
pub(crate) fn is_identifier(name: &str) -> bool {
    words(name).last().is_some_and(|w| ID_WORDS.contains(&w.as_str()))
}

const PEOPLE: &[&str] = &[
    "customer", "client", "patient", "member", "guest", "student", "user", "staff", "employee", "party", "buyer",
    "contact",
];
const ID_WORDS: &[&str] = &["id", "identifier", "code", "number", "no"];

fn personal(name: &str) -> bool {
    let w = words(name);
    let person = has_word(name, PEOPLE);
    has_word(
        name,
        &[
            "phone",
            "telephone",
            "mobile",
            "email",
            "address",
            "birth",
            "birthdate",
            "birthday",
            "dob",
            "surname",
            "firstname",
            "lastname",
            "fullname",
            "particulars",
        ],
    ) || person && (w.len() == 1 || has_word(name, ID_WORDS) || has_word(name, &["name"]))
        || w.iter().any(|x| x == "name")
            && w.iter()
                .all(|x| ["name", "full", "first", "last", "middle"].contains(&x.as_str()))
}

fn numeric(t: &str) -> bool {
    t.contains("INT") && t != "INTERVAL" || t.starts_with("DECIMAL") || matches!(t, "DOUBLE" | "FLOAT" | "REAL")
}

fn temporal(t: &str) -> bool {
    t == "DATE" || t.starts_with("TIMESTAMP")
}

impl MeasureChoice {
    pub(crate) fn expression(&self) -> String {
        let number = |c: &str| format!("CAST({} AS DOUBLE)", quote_ident(c));
        match self {
            Self::Sum { column } | Self::Average { column } => number(column),
            Self::Product { price, quantity } => format!("{} * {}", number(price), number(quantity)),
            Self::Count => "1.0".into(),
        }
    }

    pub(crate) fn description(&self) -> Measure {
        let readable = |c: &str| c.replace('_', " ");
        let (label, explanation, kind) = match self {
            Self::Sum { column } => (readable(column), format!("total of {column}"), "money"),
            Self::Average { column } => (
                format!("average {}", readable(column)),
                format!("average of {column}"),
                "number",
            ),
            Self::Product { price, quantity } => ("sales".into(), format!("{price} × {quantity}"), "money"),
            Self::Count => ("entries".into(), "number of rows".into(), "count"),
        };
        Measure {
            label,
            explanation,
            kind: kind.into(),
        }
    }
}

fn propose_measure(numbers: &[String]) -> MeasureChoice {
    let find = |list: &[&str]| {
        numbers
            .iter()
            .find(|c| has_word(c, list) && !is_identifier(c))
            .cloned()
    };
    let money = |list: &[&str]| {
        numbers
            .iter()
            .find(|c| {
                has_word(c, list)
                    && !is_identifier(c)
                    && !has_word(c, &["tax", "gst", "vat", "discount", "balance", "due", "tip"])
                    // "total of special requests" is a count of something, not money.
                    && !(has_word(c, &["total"]) && has_word(c, &["of"]))
            })
            .cloned()
    };
    if let Some(column) = money(&[
        "amount", "total", "sales", "revenue", "paid", "fee", "fees", "spent", "money",
    ]) {
        MeasureChoice::Sum { column }
    } else if let (Some(price), Some(quantity)) =
        (find(&["price", "rate", "cost"]), find(&["qty", "quantity", "units"]))
    {
        MeasureChoice::Product { price, quantity }
    } else if let Some(column) = money(&["price", "income", "charge", "charges", "payment", "turnover", "value"]) {
        MeasureChoice::Sum { column }
    } else if let Some(column) = find(&["rating", "score", "percentage", "percent", "rate"]) {
        MeasureChoice::Average { column }
    } else {
        MeasureChoice::Count
    }
}

struct Schema {
    columns: Vec<ColumnInfo>,
    dates: Vec<String>,
    numbers: Vec<String>,
    categories: Vec<String>,
    orders: HashMap<String, (bool, bool)>,
    raw: bool,
}

impl Schema {
    fn validate(&self, m: &Meaning) -> Result<()> {
        let require = |name: &str, valid: bool, kind: &str| {
            if valid {
                Ok(())
            } else {
                Err(Error::Invalid(format!(
                    "Choose an existing {kind} column for {name:?}."
                )))
            }
        };
        if let Some(d) = &m.date_column {
            require(d, self.dates.contains(d), "date")?
        }
        let amount = |c: &String| require(c, self.numbers.contains(c), "numeric");
        match &m.measure {
            MeasureChoice::Sum { column } | MeasureChoice::Average { column } => amount(column)?,
            MeasureChoice::Product { price, quantity } => {
                amount(price)?;
                amount(quantity)?
            }
            MeasureChoice::Count => (),
        }
        for p in &m.personal {
            require(p, self.columns.iter().any(|c| &c.name == p), "personal")?
        }
        if let Some(s) = &m.status_column {
            require(
                s,
                self.columns.iter().any(|c| &c.name == s && c.data_type == "VARCHAR"),
                "text status",
            )?
        }
        for c in &m.categories {
            require(
                c,
                self.categories.contains(c) && !m.personal.contains(c) && m.status_column.as_ref() != Some(c),
                "non-personal category",
            )?;
        }
        Ok(())
    }

    // Both raw duplicates and alternate date readings must be resolved before aggregation.
    fn source(&self, name: &str, m: &Meaning) -> String {
        let table = quote_ident(name);
        let alternate = m
            .date_column
            .as_ref()
            .and_then(|c| self.orders.get(c))
            .is_some_and(|&(d, _)| d != m.day_first);
        let base = if self.raw && (m.remove_duplicates || alternate) {
            let cols = self
                .columns
                .iter()
                .map(|col| {
                    let c = quote_ident(&col.name);
                    let v = format!("trim({c})");
                    let expr = match col.data_type.as_str() {
                        "DATE" => date_sql(
                            &v,
                            if m.date_column.as_ref() == Some(&col.name) {
                                m.day_first
                            } else {
                                self.orders[&col.name].0
                            },
                        ),
                        "DOUBLE" => amount_sql(&v),
                        "BIGINT" => format!("try_cast({v} AS BIGINT)"),
                        _ => v,
                    };
                    format!("{expr} AS {c}")
                })
                .collect::<Vec<_>>()
                .join(",");
            let distinct = if m.remove_duplicates { "DISTINCT" } else { "" };
            format!("(SELECT {cols} FROM (SELECT {distinct} * FROM ledger_raw.{table}))")
        } else if m.remove_duplicates {
            format!("(SELECT DISTINCT * FROM {table})")
        } else {
            table
        };
        if let Some(col) = m.status_column.as_ref().filter(|_| !m.excluded_values.is_empty()) {
            let c = quote_ident(col);
            let values = m
                .excluded_values
                .iter()
                .map(|v| quote_literal(v))
                .collect::<Vec<_>>()
                .join(",");
            format!("(SELECT * FROM {base} WHERE {c} IS NULL OR {c} NOT IN ({values}))")
        } else {
            base
        }
    }
}

impl Workspace {
    fn schema(&self, name: &str) -> Result<Schema> {
        self.dataset(name)?;
        let columns = self.columns(name)?;
        let mut dates = Vec::new();
        let mut numbers = Vec::new();
        let mut categories = Vec::new();
        for c in &columns {
            if temporal(&c.data_type) {
                dates.push(c.name.clone())
            }
            if numeric(&c.data_type) {
                numbers.push(c.name.clone())
            }
            if c.data_type == "VARCHAR" && !is_identifier(&c.name) {
                let n: i64 = self.conn().query_row(
                    &format!(
                        "SELECT count(*) FROM (SELECT DISTINCT {0} FROM {1} WHERE {0} IS NOT NULL LIMIT 51)",
                        quote_ident(&c.name),
                        quote_ident(name)
                    ),
                    [],
                    |r| r.get(0),
                )?;
                if (2..=50).contains(&n) {
                    categories.push(c.name.clone())
                }
            }
        }
        let mut stmt = self.conn().prepare(
            "SELECT col,day_first,ambiguous FROM ledger_meta.conversions WHERE name=? AND day_first IS NOT NULL",
        )?;
        let orders = stmt
            .query_map([name], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
            .collect::<duckdb::Result<_>>()?;
        let raw = self.conn().query_row(
            "SELECT EXISTS(SELECT 1 FROM ledger_meta.imports WHERE name=?)",
            [name],
            |r| r.get(0),
        )?;
        Ok(Schema {
            columns,
            dates,
            numbers,
            categories,
            orders,
            raw,
        })
    }

    fn status_values(&self, name: &str, col: Option<&str>) -> Result<Vec<ValueCount>> {
        let Some(col) = col else { return Ok(Vec::new()) };
        let c = quote_ident(col);
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {c}, count(*) n FROM {} WHERE {c} IS NOT NULL GROUP BY 1 ORDER BY n DESC,1",
            quote_ident(name)
        ))?;
        let values = stmt.query_map([], |r| {
            Ok(ValueCount {
                value: r.get(0)?,
                rows: r.get(1)?,
            })
        })?;
        Ok(values.collect::<duckdb::Result<_>>()?)
    }

    fn resolve(&self, name: &str, s: &Schema) -> Result<(Meaning, bool, bool)> {
        let mut stmt = self.conn().prepare(&format!(
            "SELECT name,date_col,day_first,measure,amount,quantity,categories,personal,status_col,excluded,deduplicate
            FROM ledger_meta.choices WHERE name=? OR shape={} ORDER BY (name=?) DESC,saved_at DESC,name",
            shape(s)
        ))?;
        let mut rows = stmt.query(params![name, name])?;
        while let Some(r) = rows.next()? {
            let measure = match r.get::<_, String>(3)?.as_str() {
                "sum" => MeasureChoice::Sum { column: r.get(4)? },
                "average" => MeasureChoice::Average { column: r.get(4)? },
                "product" => MeasureChoice::Product {
                    price: r.get(4)?,
                    quantity: r.get(5)?,
                },
                "count" => MeasureChoice::Count,
                _ => return Err(Error::Invalid("Unknown saved measure.".into())),
            };
            let meaning = Meaning {
                date_column: r.get(1)?,
                day_first: r.get(2)?,
                measure,
                categories: strings(r, 6)?,
                personal: strings(r, 7)?,
                status_column: r.get(8)?,
                excluded_values: strings(r, 9)?,
                remove_duplicates: r.get(10)?,
            };
            let confirmed = r.get::<_, String>(0)? == name;
            let mut meaning = meaning;
            // A remembered day/month order gives way when this file settles the question itself.
            if let Some(&(day_first, false)) = meaning.date_column.as_ref().and_then(|c| s.orders.get(c)) {
                if !confirmed {
                    meaning.day_first = day_first
                }
            }
            if confirmed || s.validate(&meaning).is_ok() {
                return Ok((meaning, confirmed, !confirmed));
            }
        }
        let date_column = s
            .dates
            .iter()
            .min_by_key(|c| {
                (
                    has_word(
                        c,
                        &[
                            "birth",
                            "dob",
                            "joining",
                            "joined",
                            "expiry",
                            "expiration",
                            "updated",
                            "modified",
                            "created",
                            "birthdate",
                            "sign",
                            "signup",
                            "hire",
                            "due",
                        ],
                    ),
                    !has_word(
                        c,
                        &["date", "visit", "order", "invoice", "booking", "sale", "transaction"],
                    ),
                )
            })
            .cloned();
        let day_first = date_column
            .as_ref()
            .and_then(|c| s.orders.get(c))
            .is_none_or(|&(d, _)| d);
        let personal = s
            .columns
            .iter()
            .filter(|c| personal(&c.name))
            .map(|c| c.name.clone())
            .collect::<Vec<_>>();
        let mut status_column = s
            .columns
            .iter()
            .find(|c| c.data_type == "VARCHAR" && has_word(&c.name, &["status", "state", "cancelled", "canceled"]))
            .map(|c| c.name.clone());
        let excluded_values: Vec<String> = self
            .status_values(name, status_column.as_deref())?
            .into_iter()
            .map(|v| v.value)
            .filter(|v| {
                let normalized: String = v
                    .to_ascii_lowercase()
                    .chars()
                    .filter(char::is_ascii_alphanumeric)
                    .collect();
                matches!(
                    normalized.as_str(),
                    "cancelled"
                        | "canceled"
                        | "refunded"
                        | "returned"
                        | "void"
                        | "voided"
                        | "noshow"
                        | "failed"
                        | "declined"
                )
            })
            .collect();
        // "State" is often a place. Only treat it as a status when its values say so.
        if excluded_values.is_empty() && status_column.as_ref().is_some_and(|c| has_word(c, &["state"])) {
            status_column = None
        }
        let categories = s
            .categories
            .iter()
            .filter(|c| !personal.contains(c) && status_column.as_ref() != Some(c))
            .cloned()
            .collect();
        Ok((
            Meaning {
                date_column,
                day_first,
                measure: propose_measure(&s.numbers),
                categories,
                personal,
                status_column,
                excluded_values,
                remove_duplicates: false,
            },
            false,
            false,
        ))
    }

    pub(crate) fn analysis(&self, name: &str) -> Result<(Meaning, String)> {
        let schema = self.schema(name)?;
        let (m, ..) = self.resolve(name, &schema)?;
        let mut source = schema.source(name, &m);
        if let Some(d) = &m.date_column {
            source = format!("(SELECT * FROM {source} WHERE NOT coalesce({}, false))", in_future(d));
        }
        Ok((m, source))
    }

    pub fn check(&self, name: &str) -> Result<Check> {
        let s = self.schema(name)?;
        let (m, confirmed, reused) = self.resolve(name, &s)?;
        self.check_details(name, s, m, confirmed, reused)
    }

    pub fn check_with(&self, name: &str, meaning: &Meaning) -> Result<Check> {
        let s = self.schema(name)?;
        s.validate(meaning)?;
        self.check_details(name, s, meaning.clone(), false, false)
    }

    pub fn confirm(&self, name: &str, meaning: &Meaning) -> Result<Check> {
        let s = self.schema(name)?;
        s.validate(meaning)?;
        let shape = shape(&s);
        let mut check = self.check_details(name, s, meaning.clone(), true, false)?;
        let m = &check.meaning;
        let (kind, amount, qty) = match &m.measure {
            MeasureChoice::Count => ("count", None, None),
            MeasureChoice::Average { column } => ("average", Some(column), None),
            MeasureChoice::Sum { column } => ("sum", Some(column), None),
            MeasureChoice::Product { price, quantity } => ("product", Some(price), Some(quantity)),
        };
        self.conn().execute(&format!("INSERT OR REPLACE INTO ledger_meta.choices VALUES (?,{shape},?,?,?,?,?,{},{},?,{}, ?,current_timestamp)",
            sql_list(&m.categories),sql_list(&m.personal),sql_list(&m.excluded_values)),
            params![name,m.date_column,m.day_first,kind,amount,qty,m.status_column,m.remove_duplicates])?;
        check.confirmed = true;
        Ok(check)
    }

    fn check_details(&self, name: &str, s: Schema, meaning: Meaning, confirmed: bool, reused: bool) -> Result<Check> {
        let source = s.source(name, &meaning);
        let table = quote_ident(name);
        let original = if s.raw { format!("ledger_raw.{table}") } else { table };
        let (rows_total,distinct,rows_used):(i64,i64,i64) = self.conn().query_row(&format!("SELECT
            (SELECT count(*) FROM {original}), (SELECT count(*) FROM (SELECT DISTINCT * FROM {original})), (SELECT count(*) FROM {source})"),
            [],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        let future_rows = match &meaning.date_column {
            Some(d) => self.conn().query_row(
                &format!("SELECT count(*) FROM {source} WHERE {}", in_future(d)),
                [],
                |r| r.get(0),
            )?,
            None => 0,
        };
        let status_values = self.status_values(name, meaning.status_column.as_deref())?;
        let date_ambiguous = meaning
            .date_column
            .as_ref()
            .and_then(|c| s.orders.get(c))
            .is_some_and(|&(_, a)| a);
        let (header_row, total_rows, sheet, other_sheets) = self
            .conn()
            .query_row(
                "SELECT header_row,total_rows,sheet,other_sheets FROM ledger_meta.imports WHERE name=?",
                [name],
                |r| Ok((r.get::<_, usize>(0)?, r.get(1)?, r.get(2)?, strings(r, 3)?)),
            )
            .optional()?
            .unwrap_or((1, 0, None, Vec::new()));
        let mut stmt = self.conn().prepare(
            "SELECT col,unreadable,examples FROM ledger_meta.conversions WHERE name=? AND unreadable>0 ORDER BY col",
        )?;
        let unreadable = stmt
            .query_map([name], |r| {
                Ok(Unreadable {
                    column: r.get(0)?,
                    cells: r.get(1)?,
                    examples: strings(r, 2)?,
                })
            })?
            .collect::<duckdb::Result<_>>()?;
        let category_options = s
            .categories
            .into_iter()
            .filter(|c| !meaning.personal.contains(c) && meaning.status_column.as_ref() != Some(c))
            .collect();
        Ok(Check {
            meaning,
            confirmed,
            reused,
            date_options: s.dates,
            amount_options: s.numbers,
            category_options,
            status_values,
            date_ambiguous,
            duplicate_rows: rows_total - distinct,
            future_rows,
            rows_total,
            rows_used,
            report: ImportReport {
                header_row,
                title_rows: header_row - 1,
                total_rows,
                sheet,
                other_sheets,
                unreadable,
            },
        })
    }

    pub fn remove_dataset(&self, name: &str) -> Result<()> {
        let tx = self.conn().unchecked_transaction()?;
        self.dataset(name)?;
        let table = quote_ident(name);
        tx.execute_batch(&format!("DROP TABLE {table}; DROP TABLE IF EXISTS ledger_raw.{table}"))?;
        for relation in ["datasets", "imports", "conversions", "choices"] {
            tx.execute(
                &format!("DELETE FROM ledger_meta.{} WHERE name=?", quote_ident(relation)),
                [name],
            )?;
        }
        Ok(tx.commit()?)
    }
}

/// A booking to come, or a mistyped year. One day of slack, because the engine's clock is UTC.
fn in_future(date: &str) -> String {
    format!("{}::DATE - 1 > current_date", quote_ident(date))
}

fn shape(schema: &Schema) -> String {
    let mut names = schema.columns.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
    names.sort();
    sql_list(&names)
}
