use std::collections::HashSet;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use calamine::{open_workbook_auto, Data, Reader};
use duckdb::{appender_params_from_iter, params, Connection};
use serde::Serialize;

use crate::ident::{quote_ident, quote_literal, table_name_from};
use crate::meaning::{has_word, is_identifier};
use crate::{ColumnInfo, DatasetInfo, Error, Result, Workspace};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub header_row: usize,
    pub title_rows: usize,
    pub total_rows: usize,
    pub unreadable: Vec<Unreadable>,
    pub sheet: Option<String>,
    pub other_sheets: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Unreadable {
    pub column: String,
    pub cells: i64,
    pub examples: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppendReport {
    pub rows_added: i64,
    pub unreadable_cells: i64,
    pub overlap_dates: Vec<String>,
}

const MAX_ROWS: usize = 5_000_000;
const STAGE: &str = "ledger_import_stage";

pub(crate) fn sql_list(values: &[String]) -> String {
    format!(
        "[{}]::VARCHAR[]",
        values.iter().map(|v| quote_literal(v)).collect::<Vec<_>>().join(",")
    )
}

pub(crate) fn strings(row: &duckdb::Row<'_>, index: usize) -> duckdb::Result<Vec<String>> {
    use duckdb::types::Value;
    let Value::List(values) = row.get(index)? else {
        return Err(duckdb::Error::InvalidQuery);
    };
    values
        .into_iter()
        .map(|v| match v {
            Value::Text(s) => Ok(s),
            _ => Err(duckdb::Error::InvalidQuery),
        })
        .collect()
}

// The fast path covers plain amounts. Only formatted amounts need normalization.
pub(crate) fn amount_sql(c: &str) -> String {
    format!(
        r"CASE WHEN isfinite(try_cast({c} AS DOUBLE)) THEN try_cast({c} AS DOUBLE)
        WHEN regexp_full_match({c}, '[-+]?\d{{1,3}}(\.\d{{3}})+(,\d+)?\s*€')
        THEN try_cast(replace(replace(regexp_extract({c}, '^[-+0-9.,]+'), '.', ''), ',', '.') AS DOUBLE)
        WHEN regexp_full_match({c}, '(?i)(\()?[-+]?(₹|rs\.?|\$|€)?\s*(\d+|\d{{1,3}}(,\d{{3}})+|\d{{1,2}}(,\d{{2}})+,\d{{3}})(\.\d+)?\s*(dr|cr|€)?(\))?')
          AND starts_with({c}, '(') = ends_with({c}, ')')
        THEN try_cast(regexp_replace(regexp_replace({c}, '(?i)rs\.?', ''), '[^0-9.+-]', '', 'g') AS DOUBLE)
             * CASE WHEN starts_with({c}, '(') THEN -1 ELSE 1 END
        WHEN regexp_full_match({c}, '[-+]?\d+,\d{{1,2}}\s*€?')
        THEN try_cast(replace(regexp_extract({c}, '^[-+]?\d+,\d+'), ',', '.') AS DOUBLE) END"
    )
}

pub(crate) fn date_sql(c: &str, day_first: bool) -> String {
    let order = if day_first {
        "%d/%m/%y','%d/%m/%Y','%d-%m-%y','%d-%m-%Y"
    } else {
        "%m/%d/%y','%m/%d/%Y','%m-%d-%y','%m-%d-%Y"
    };
    format!(
        r"CASE WHEN regexp_full_match({c}, '(?i)\d{{4}}-\d{{1,2}}-\d{{1,2}}([ T]([01]?\d|2[0-3]):[0-5]\d(:[0-5]\d(\.\d+)?)?(\s*[ap]m)?(\s*(Z|[-+]([01]\d|2[0-3])(:?[0-5]\d)?))?)?')
        THEN try_cast(regexp_extract({c}, '^[0-9-]+') AS DATE)
        WHEN regexp_matches({c}, '^\d{{1,2}}[- /]') THEN
        try_strptime(regexp_replace({c}, '(?i)[ T]\d{{1,2}}:\d{{2}}(:\d{{2}}(\.\d+)?)?(\s*[ap]m)?$', ''),
        ['{order}','%d-%b-%y','%d-%b-%Y','%d %B %Y'])::DATE END"
    )
}

// Values that exports write for "nothing here".
const BLANK: &str = "('','null','none','nan','n/a','na','-','--')";

fn header(rows: &[Vec<String>]) -> Result<(usize, Vec<String>)> {
    // Titles above a table are usually narrower than the table itself.
    let usual = rows
        .iter()
        .map(Vec::len)
        .max_by_key(|w| (rows.iter().filter(|r| r.len() == *w).count(), *w))
        .unwrap_or(0);
    for (i, pair) in rows.windows(2).take(30).enumerate() {
        let cells = &pair[0];
        let width = cells.len();
        if width == 0 || width != usual || pair[1].len() != width || pair[1].iter().all(|v| v.trim().is_empty()) {
            continue;
        }
        let labels: Vec<_> = cells
            .iter()
            .map(|v| v.trim())
            .filter(|v| !v.is_empty() && v.parse::<f64>().is_err())
            .collect();
        let distinct: HashSet<_> = labels.iter().map(|v| v.to_ascii_lowercase()).collect();
        if labels.len() * 2 <= width || distinct.len() * 2 < width {
            continue;
        }
        if width > 1000 {
            return Err(Error::Invalid("Files can have at most 1,000 columns.".into()));
        }
        let mut used = HashSet::new();
        let mut names = Vec::new();
        for (j, cell) in cells.iter().enumerate() {
            let base = if cell.trim().is_empty() {
                format!("column_{}", j + 1)
            } else {
                cell.trim().to_string()
            };
            let mut name = base.clone();
            let mut suffix = 2;
            while !used.insert(name.to_ascii_lowercase()) {
                name = format!("{base}_{suffix}");
                suffix += 1;
            }
            names.push(name);
        }
        return Ok((i, names));
    }
    Err(Error::Invalid(
        "Could not find headings followed by data in the first 30 rows.".into(),
    ))
}

// Only the heading sample is read here. DuckDB reads the data in bulk.
fn csv_sample(path: &Path, delimiter: u8) -> Result<(Vec<Vec<String>>, &'static str)> {
    let mut input = BufReader::new(File::open(path)?);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = Vec::new();
    let mut quoted = false;
    let mut line = Vec::new();
    let mut newline = r"\n";
    while rows.len() < 31 {
        line.clear();
        if input.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        if rows.is_empty() && row.is_empty() && field.is_empty() && line.starts_with(&[0xef, 0xbb, 0xbf]) {
            line.drain(..3);
        }
        if line.iter().any(|&b| b < 32 && !matches!(b, b'\n' | b'\r' | b'\t')) {
            return Err(Error::Invalid(
                "The file contains binary data. Export it as CSV or Excel.".into(),
            ));
        }
        let mut bytes = line.iter().copied().peekable();
        while let Some(b) = bytes.next() {
            match b {
                b'"' if quoted && bytes.peek() == Some(&b'"') => {
                    bytes.next();
                    field.push(b'"')
                }
                b'"' if quoted || field.is_empty() => quoted = !quoted,
                b if b == delimiter && !quoted => row.push(text_field(&mut field)?),
                b'\n' | b'\r' if !quoted => (),
                _ => field.push(b),
            }
        }
        if !quoted {
            if rows.is_empty() && line.ends_with(b"\r\n") {
                newline = r"\r\n";
            }
            row.push(text_field(&mut field)?);
            rows.push(std::mem::take(&mut row));
        }
    }
    Ok((rows, newline))
}

fn text_field(bytes: &mut Vec<u8>) -> Result<String> {
    String::from_utf8(std::mem::take(bytes)).map_err(|_| {
        Error::Invalid(
            "This text file uses an older encoding. In Excel, choose Save As, then CSV UTF-8 or Excel Workbook.".into(),
        )
    })
}

fn stage_columns(width: usize) -> Vec<String> {
    (0..width).map(|i| format!("c{i}")).collect()
}

fn stage_csv(conn: &Connection, path: &Path, ext: &str) -> Result<(usize, Vec<String>)> {
    let delimiters: &[u8] = if ext == "tsv" { b"\t" } else { b",\t;|" };
    type Candidate = ((bool, usize, usize), u8, usize, &'static str, Vec<String>);
    let mut best: Option<Candidate> = None;
    for &delimiter in delimiters {
        let (rows, newline) = csv_sample(path, delimiter)?;
        if let Ok((i, names)) = header(&rows) {
            let score = rows.iter().skip(i).filter(|r| r.len() == names.len()).count();
            let rank = (names.len() > 1, score, names.len());
            if best.as_ref().is_none_or(|(r, ..)| rank > *r) {
                best = Some((rank, delimiter, i, newline, names));
            }
        } else if rows.iter().any(|r| r.len() > 1000) {
            return Err(Error::Invalid("Files can have at most 1,000 columns.".into()));
        }
    }
    let (_, delimiter, i, newline, names) =
        best.ok_or_else(|| Error::Invalid("The file needs headings and at least one data row.".into()))?;
    let columns = stage_columns(names.len())
        .iter()
        .map(|c| format!("{}:'VARCHAR'", quote_literal(c)))
        .collect::<Vec<_>>()
        .join(",");
    // DuckDB skips logical records. Detect their terminator outside quotes, so an embedded LF
    // in a CRLF export cannot make the skip scanner count the CR and LF separately.
    let staged = conn.execute_batch(&format!("CREATE TEMP TABLE {STAGE} AS SELECT * FROM read_csv({}, columns={{{columns}}},
        delim={}, new_line='{newline}', header=false, skip={}, auto_detect=false, parallel=false, null_padding=true, strict_mode=false) LIMIT {}",
        quote_literal(&path.to_string_lossy()),quote_literal(&(delimiter as char).to_string()),i+1, MAX_ROWS+1));
    staged.map_err(|e| {
        Error::Invalid(format!(
            "Some rows do not fit the headings. Save the file as Excel and try again. ({e})"
        ))
    })?;
    Ok((i, names))
}

fn cell_text(cell: &Data) -> Option<String> {
    match cell {
        Data::Empty => None,
        Data::DateTime(date) if date.is_datetime() => {
            let (y, m, d, h, min, s, _) = date.to_ymd_hms_milli();
            // The time stays in the raw copy so two sales on one day are not taken for duplicates.
            Some(match (date.as_f64() < 1.0, (h, min, s)) {
                (true, _) => format!("{h:02}:{min:02}:{s:02}"),
                (_, (0, 0, 0)) => format!("{y:04}-{m:02}-{d:02}"),
                _ => format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}:{s:02}"),
            })
        }
        other => Some(other.to_string()),
    }
}

struct Export {
    names: Vec<String>,
    title_rows: usize,
    total_rows: usize,
    sheet: Option<String>,
    other_sheets: Vec<String>,
}

impl Export {
    fn read(tx: &Connection, path: &Path, destination: &str) -> Result<Self> {
        if !path.is_file() {
            return Err(Error::FileNotFound(path.display().to_string()));
        }
        if path.metadata()?.len() > 500_000_000 {
            return Err(Error::Invalid("Files can be at most 500 MB.".into()));
        }
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        let mut sheet = None;
        let mut other_sheets = Vec::new();
        let (title_rows, names) = match ext.as_str() {
            "csv" | "tsv" | "txt" => stage_csv(tx, path, &ext)?,
            "xlsx" | "xls" | "xlsb" | "xlsm" => {
                let mut book =
                    open_workbook_auto(path).map_err(|e| Error::Invalid(format!("Could not read workbook: {e}")))?;
                let sheets = book.sheet_names();
                let first = sheets
                    .first()
                    .ok_or_else(|| Error::Invalid("Workbook has no sheets.".into()))?;
                let range = book
                    .worksheet_range(first)
                    .map_err(|e| Error::Invalid(format!("Could not read sheet: {e}")))?;
                sheet = Some(first.clone());
                other_sheets.extend_from_slice(&sheets[1..]);
                if range.width() > 1000 {
                    return Err(Error::Invalid("Files can have at most 1,000 columns.".into()));
                }
                let offset = range.start().map_or(0, |(r, _)| r as usize);
                let sample = range
                    .rows()
                    .take(31)
                    .map(|r| r.iter().map(|c| cell_text(c).unwrap_or_default()).collect())
                    .collect::<Vec<_>>();
                let (i, names) = header(&sample)?;
                if i + offset >= 30 {
                    return Err(Error::Invalid("Headings must be in the first 30 rows.".into()));
                }
                if range.height() - i - 1 > MAX_ROWS {
                    return Err(row_limit());
                }
                let defs = stage_columns(names.len())
                    .iter()
                    .map(|c| format!("{c} VARCHAR"))
                    .collect::<Vec<_>>()
                    .join(",");
                tx.execute_batch(&format!("CREATE TEMP TABLE {STAGE} ({defs})"))?;
                let mut app = tx.appender_to_catalog_and_db(STAGE, "temp", "main")?;
                for row in range.rows().skip(i + 1) {
                    app.append_row(appender_params_from_iter(row.iter().map(cell_text)))?;
                }
                app.flush()?;
                (offset + i, names)
            }
            _ => return Err(Error::UnsupportedFile(ext)),
        };
        let cols = stage_columns(names.len());
        let filled = cols
            .iter()
            .map(|c| format!("nullif(trim({c}), '')"))
            .collect::<Vec<_>>()
            .join(",");
        let total = format!("regexp_matches(lower(coalesce({filled}, '')), '^(grand\\s+|sub[\\s-]?)?total\\b')");
        let blank = format!("coalesce({filled}) IS NULL");
        let (rows, last): (usize, i64) = tx.query_row(
            &format!("SELECT count(*),coalesce(max(rowid) FILTER (WHERE NOT {total} AND NOT {blank}),-1) FROM {STAGE}"),
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if rows > MAX_ROWS {
            return Err(row_limit());
        }
        if last < 0 {
            return Err(Error::Invalid("There are no data rows below the headings.".into()));
        }
        let total_rows: usize = tx.query_row(
            &format!("SELECT count(*) FROM {STAGE} WHERE rowid > {last} AND {total}"),
            [],
            |r| r.get(0),
        )?;
        let projection = cols
            .iter()
            .zip(&names)
            .map(|(c, n)| format!("{c} AS {}", quote_ident(n)))
            .collect::<Vec<_>>()
            .join(",");
        tx.execute_batch(&format!("CREATE {destination} AS SELECT {projection} FROM {STAGE} WHERE rowid <= {last} AND NOT ({blank}) ORDER BY rowid; DROP TABLE {STAGE}"))?;
        Ok(Self { names, title_rows, total_rows, sheet, other_sheets })
    }
}

fn remember_file(conn: &Connection, name: &str, path: &Path) -> Result<()> {
    let fingerprint: String = conn.query_row("SELECT sha256(content) FROM read_blob(?)", [path.to_string_lossy().as_ref()], |r| r.get(0))?;
    let added = conn.execute(
        "INSERT INTO ledger_meta.files VALUES (?,?) ON CONFLICT DO NOTHING",
        params![name, fingerprint],
    )?;
    if added == 0 {
        return Err(Error::Invalid("This file has already been added to this dataset.".into()));
    }
    Ok(())
}

impl Workspace {
    pub fn import_file(&self, path: &Path) -> Result<DatasetInfo> {
        let tx = self.conn().unchecked_transaction()?;
        let stem = path.file_stem().and_then(|v| v.to_str()).unwrap_or("dataset");
        let name = self.unique_name(&table_name_from(stem))?;
        let raw = format!("ledger_raw.{}", quote_ident(&name));
        let Export { names, title_rows, total_rows, sheet, other_sheets } = Export::read(&tx, path, &format!("TABLE {raw}"))?;
        remember_file(&tx, &name, path)?;
        let mut typed = Vec::new();
        for col in &names {
            let expr = infer_column(&tx, &name, &raw, col)?;
            typed.push(format!("{expr} AS {}", quote_ident(col)));
        }
        tx.execute_batch(&format!(
            "CREATE TABLE {} AS SELECT {} FROM {raw}",
            quote_ident(&name),
            typed.join(",")
        ))?;
        // The same file name again, as with a weekly export, gets a number so the two can be told apart.
        let file_name = path.file_name().unwrap_or_default().to_string_lossy();
        let mut label = file_name.to_string();
        let mut copy = 2;
        while tx.query_row("SELECT count(*) > 0 FROM ledger_meta.datasets WHERE label=?", [&label], |r| r.get(0))? {
            label = format!("{file_name} ({copy})");
            copy += 1;
        }
        tx.execute(
            "INSERT INTO ledger_meta.datasets(name,label,source_path) VALUES (?,?,?)",
            params![
                name,
                label,
                path.to_string_lossy().as_ref()
            ],
        )?;
        tx.execute(
            &format!(
                "INSERT INTO ledger_meta.imports VALUES (?,?,?,?,{})",
                sql_list(&other_sheets)
            ),
            params![name, title_rows + 1, total_rows, sheet],
        )?;
        let info = self.dataset(&name)?;
        tx.commit()?;
        Ok(info)
    }
}

fn row_limit() -> Error {
    Error::Invalid("Files can have at most 5 million data rows.".into())
}

// Match exact headings first so that, for example, "AB" and "A B" can coexist.
fn match_columns(columns: &[ColumnInfo], names: &[String]) -> Result<Vec<String>> {
    let key = |name: &str| name.split_whitespace().collect::<String>().to_lowercase();
    let mut remaining = names.to_vec();
    let mut matched: Vec<_> = columns.iter().map(|col| {
        remaining.iter().position(|s| s.eq_ignore_ascii_case(&col.name)).map(|i| remaining.remove(i))
    }).collect();
    let mut missing = Vec::new();
    for (col, slot) in columns.iter().zip(&mut matched) {
        if slot.is_some() { continue; }
        let wanted = key(&col.name);
        let mut candidates = remaining.iter().enumerate().filter(|(_, n)| key(n) == wanted);
        if let Some((i, _)) = candidates.next() {
            if candidates.next().is_some() {
                return Err(Error::Invalid(format!("More than one heading matches {}. Use the original headings.", col.name)));
            }
            *slot = Some(remaining.remove(i));
        } else {
            missing.push(col.name.clone());
        }
    }
    if !missing.is_empty() || !remaining.is_empty() {
        let list = |v: Vec<String>| if v.is_empty() { "none".into() } else { v.join(", ") };
        return Err(Error::Invalid(format!("Columns do not match. Missing: {}. Extra: {}.", list(missing), list(remaining))));
    }
    Ok(matched.into_iter().flatten().collect())
}

pub(crate) fn typed_cell(column: &str, kind: &str, day_first: bool) -> String {
    let v = format!("trim({})", quote_ident(column));
    match kind {
        "VARCHAR" => v,
        "DATE" => date_sql(&v, day_first),
        "DOUBLE" => amount_sql(&v),
        "BIGINT" => {
            // Keep plain integers exact. Only use the amount reader for formatted values,
            // within the range where DOUBLE can distinguish consecutive whole numbers.
            let amount = amount_sql(&v);
            format!(r"CASE WHEN regexp_full_match({v}, '[-+]?\d+(\.0+)?') THEN try_cast({v} AS BIGINT)
                WHEN abs({amount}) < 9007199254740992 AND ({amount}) = trunc({amount}) THEN try_cast(({amount}) AS BIGINT) END")
        }
        _ => format!("try_cast({v} AS {kind})"),
    }
}

impl Workspace {
    pub fn append_file(&self, name: &str, path: &Path) -> Result<AppendReport> {
        let tx = self.conn().unchecked_transaction()?;
        let (meaning, _) = self.analysis(name)?;
        let columns = self.columns(name)?;
        let export = Export::read(&tx, path, "TEMP TABLE \"incoming rows\"")?;
        remember_file(&tx, name, path)?;
        let incoming = match_columns(&columns, &export.names)?;
        let projection = incoming.iter().zip(&columns).map(|(src, col)| {
            format!("{} AS {}", quote_ident(src), quote_ident(&col.name))
        }).collect::<Vec<_>>().join(",");
        let incoming_rows = format!("(SELECT {projection} FROM temp.main.\"incoming rows\")");
        let table = quote_ident(name);
        let raw = format!("ledger_raw.{table}");
        let has_raw: bool = tx.query_row("SELECT count(*) > 0 FROM ledger_meta.imports WHERE name=?", [name], |r| r.get(0))?;
        let mut unreadable_cells = 0;
        let mut overlap_dates = Vec::new();
        let mut typed = Vec::new();
        let mut changed_order = false;
        for col in &columns {
            let c = quote_ident(&col.name);
            let is_note_date = meaning.date_column.as_ref() == Some(&col.name);
            let original_order: bool = if col.data_type == "DATE" {
                tx.query_row("SELECT coalesce(first(day_first),true) FROM ledger_meta.conversions WHERE name=? AND col=?",
                    params![name, col.name], |r| r.get(0))?
            } else { true };
            let order = if is_note_date { meaning.day_first } else { original_order };
            let expr = typed_cell(&col.name, &col.data_type, order);
            if is_note_date {
                changed_order = has_raw && order != original_order;
                let old = if changed_order { format!("SELECT {expr} FROM {raw}") } else { format!("SELECT {c}::DATE FROM {table}") };
                let mut stmt = tx.prepare(&format!("SELECT dt::VARCHAR FROM (SELECT ({expr})::DATE AS dt FROM {incoming_rows} INTERSECT {old}) WHERE dt IS NOT NULL ORDER BY dt"))?;
                overlap_dates = stmt.query_map([], |r| r.get(0))?.collect::<duckdb::Result<_>>()?;
            }
            if col.data_type != "VARCHAR" {
                let bad = format!("FROM {incoming_rows} WHERE lower(trim({c})) NOT IN {BLANK} AND ({expr}) IS NULL");
                let cells: i64 = tx.query_row(&format!("SELECT count(*) {bad}"), [], |r| r.get(0))?;
                if cells > 0 {
                    tx.execute(&format!("INSERT INTO ledger_meta.conversions (name,col,unreadable,examples)
                        SELECT ?,?,?,list(v) FROM (SELECT DISTINCT {c} AS v {bad} ORDER BY v LIMIT 3)
                        ON CONFLICT(name,col) DO UPDATE SET unreadable=conversions.unreadable+excluded.unreadable,
                        examples=list_slice(list_distinct(list_concat(conversions.examples,excluded.examples)),1,3)"),
                        params![name, col.name, cells])?;
                    unreadable_cells += cells;
                }
            }
            typed.push(format!("{expr} AS {c}"));
        }
        let rows_added = tx.query_row(&format!("SELECT count(*) FROM {incoming_rows}"), [], |r| r.get(0))?;
        if has_raw {
            tx.execute_batch(&format!("INSERT INTO {raw} SELECT * FROM {incoming_rows}"))?;
            tx.execute("UPDATE ledger_meta.imports SET total_rows=total_rows+? WHERE name=?", params![export.total_rows, name])?;
        }
        let projection = typed.join(",");
        if changed_order {
            // Materialize the confirmed date reading for both the original and the new rows.
            tx.execute_batch(&format!("CREATE OR REPLACE TABLE {table} AS SELECT {projection} FROM {raw}"))?;
            let date = meaning.date_column.as_deref().expect("date order changed");
            let c = quote_ident(date);
            let expr = typed_cell(date, "DATE", meaning.day_first);
            let bad = format!("FROM {raw} WHERE lower(trim({c})) NOT IN {BLANK} AND ({expr}) IS NULL");
            tx.execute(&format!("UPDATE ledger_meta.conversions SET day_first=?, unreadable=(SELECT count(*) {bad}),
                examples=ARRAY(SELECT DISTINCT {c} {bad} ORDER BY 1 LIMIT 3) WHERE name=? AND col=?"),
                params![meaning.day_first, name, date])?;
        } else {
            tx.execute_batch(&format!("INSERT INTO {table} SELECT {projection} FROM {incoming_rows}"))?;
        }
        tx.execute_batch("DROP TABLE temp.main.\"incoming rows\"")?;
        tx.commit()?;
        Ok(AppendReport { rows_added, unreadable_cells, overlap_dates })
    }
}

fn infer_column(conn: &Connection, name: &str, raw: &str, column: &str) -> Result<String> {
    let c = quote_ident(column);
    let trimmed = format!("trim({c})");
    if is_identifier(column) || has_word(column, &["phone", "mobile", "telephone", "fax"]) {
        return Ok(trimmed);
    }
    let amount = amount_sql("v");
    let dmy = date_sql("v", true);
    let mdy = date_sql("v", false);
    // Weight distinct spellings by frequency. Repeated labels and dates convert only once.
    let sql = format!(
        r"WITH counts AS (SELECT trim({c}) v, count(*) n FROM {raw} GROUP BY 1),
        parsed AS (SELECT *,{amount} a,{dmy} d,{mdy} m FROM counts WHERE lower(v) NOT IN {BLANK})
        SELECT coalesce(sum(n),0),coalesce(sum(n) FILTER(WHERE a IS NOT NULL),0),
        coalesce(sum(n) FILTER(WHERE d IS NOT NULL),0),coalesce(sum(n) FILTER(WHERE m IS NOT NULL),0),
        count_if(regexp_full_match(v,'0\d+')),count_if(a IS NOT NULL AND NOT
        (regexp_full_match(v,'[-+]?\d+') AND try_cast(v AS BIGINT) IS NOT NULL)),
        count_if(regexp_matches(v,'^\d{{1,2}}[-/]\d{{1,2}}[-/]') AND (d IS NOT NULL OR m IS NOT NULL)),
        count_if((d IS NULL) <> (m IS NULL)),count(DISTINCT lower(right(v,2))) FILTER(WHERE a IS NOT NULL AND regexp_matches(v,'(?i)(dr|cr)$')) FROM parsed"
    );
    let (n, a, d, m, zeros, decimals, numeric_dates, evidence, ledger_sides): (
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
    ) = conn.query_row(&sql, [], |r| {
        Ok((
            r.get(0)?,
            r.get(1)?,
            r.get(2)?,
            r.get(3)?,
            r.get(4)?,
            r.get(5)?,
            r.get(6)?,
            r.get(7)?,
            r.get(8)?,
        ))
    })?;
    let day_first = d >= m;
    let (expr, valid, is_date) = if n > 0 && d.max(m) * 10 >= 9 * n {
        (date_sql(&trimmed, day_first), d.max(m), true)
    } else if n > 0 && zeros == 0 && ledger_sides < 2 && a * 10 >= 9 * n {
        // Debits and credits mixed in one column cannot simply be added up, so those stay text.
        (
            if decimals == 0 {
                format!("try_cast({trimmed} AS BIGINT)")
            } else {
                amount_sql(&trimmed)
            },
            a,
            false,
        )
    } else {
        return Ok(trimmed);
    };
    let unreadable = n - valid;
    let examples = if unreadable > 0 {
        let mut stmt = conn.prepare(&format!("SELECT DISTINCT {c} FROM {raw} WHERE lower({trimmed}) NOT IN {BLANK} AND ({expr}) IS NULL ORDER BY 1 LIMIT 3"))?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect::<duckdb::Result<Vec<String>>>()?
    } else {
        Vec::new()
    };
    conn.execute(
        &format!(
            "INSERT INTO ledger_meta.conversions VALUES (?,?,?,?,?,{})",
            sql_list(&examples)
        ),
        params![
            name,
            column,
            if is_date { Some(day_first) } else { None },
            is_date && numeric_dates > 0 && evidence == 0,
            unreadable
        ],
    )?;
    Ok(expr)
}
