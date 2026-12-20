use std::path::Path;

use duckdb::{params, Connection};
use serde::Serialize;

use crate::ident::{quote_ident, quote_literal, table_name_from};
use crate::{Error, Result};

/// One DuckDB database holding the user's datasets and Ledgerlight's bookkeeping.
pub struct Workspace {
    conn: Connection,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DatasetInfo {
    /// Table name inside DuckDB; stable and safe to show in SQL.
    pub name: String,
    /// What the user called it: the original file name.
    pub label: String,
    pub source_path: String,
    pub rows: i64,
    pub columns: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ColumnInfo {
    pub name: String,
    pub data_type: String,
}

/// The first rows of a dataset, every value rendered as text (`None` for NULL).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub columns: Vec<ColumnInfo>,
    pub rows: Vec<Vec<Option<String>>>,
    pub total_rows: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnProfile {
    pub name: String,
    pub data_type: String,
    pub min: Option<String>,
    pub max: Option<String>,
    pub approx_unique: i64,
    pub null_percent: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub rows: i64,
    pub duplicate_rows: i64,
    pub columns: Vec<ColumnProfile>,
}

const SCHEMA: &str = "
    CREATE SCHEMA IF NOT EXISTS ledger_meta;
    CREATE TABLE IF NOT EXISTS ledger_meta.datasets (
        name VARCHAR PRIMARY KEY,
        label VARCHAR NOT NULL,
        source_path VARCHAR NOT NULL,
        imported_at TIMESTAMP NOT NULL DEFAULT current_timestamp
    );
";

impl Workspace {
    /// Open (or create) a workspace stored in a DuckDB file.
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    /// A throwaway workspace, used by tests and previews.
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    /// Import a CSV or TSV file as a new dataset. Column types are detected by DuckDB.
    /// Importing a file with the same name again creates `name_2`, `name_3`, ….
    pub fn import_file(&self, path: &Path) -> Result<DatasetInfo> {
        if !path.is_file() {
            return Err(Error::FileNotFound(path.display().to_string()));
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !matches!(ext.as_str(), "csv" | "tsv" | "txt") {
            return Err(Error::UnsupportedFile(ext));
        }

        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("dataset");
        let name = self.unique_name(&table_name_from(stem))?;
        let label = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(stem)
            .to_string();
        let source = path.display().to_string();

        self.conn.execute_batch(&format!(
            "CREATE TABLE {} AS SELECT * FROM read_csv({}, auto_detect = true, sample_size = -1);",
            quote_ident(&name),
            quote_literal(&source)
        ))?;
        self.conn.execute(
            "INSERT INTO ledger_meta.datasets (name, label, source_path) VALUES (?, ?, ?)",
            params![name, label, source],
        )?;
        self.dataset(&name)
    }

    fn unique_name(&self, base: &str) -> Result<String> {
        let mut candidate = base.to_string();
        let mut n = 2;
        while self.table_exists(&candidate)? {
            candidate = format!("{base}_{n}");
            n += 1;
        }
        Ok(candidate)
    }

    fn table_exists(&self, name: &str) -> Result<bool> {
        let count: i64 = self.conn.query_row(
            "SELECT count(*) FROM information_schema.tables WHERE table_schema = 'main' AND table_name = ?",
            params![name],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    /// All imported datasets, oldest first.
    pub fn datasets(&self) -> Result<Vec<DatasetInfo>> {
        let names: Vec<String> = {
            let mut stmt = self
                .conn
                .prepare("SELECT name FROM ledger_meta.datasets ORDER BY imported_at, name")?;
            let rows = stmt.query_map([], |row| row.get(0))?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        names.iter().map(|n| self.dataset(n)).collect()
    }

    /// Details for one dataset. Fails with [`Error::UnknownDataset`] for anything that
    /// was not imported through this workspace, so table names from the UI are checked.
    pub fn dataset(&self, name: &str) -> Result<DatasetInfo> {
        let found = self.conn.query_row(
            "SELECT label, source_path FROM ledger_meta.datasets WHERE name = ?",
            params![name],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        );
        let (label, source_path) = match found {
            Ok(v) => v,
            Err(duckdb::Error::QueryReturnedNoRows) => {
                return Err(Error::UnknownDataset(name.to_string()))
            }
            Err(e) => return Err(e.into()),
        };
        let rows = self.row_count(name)?;
        let columns: i64 = self.conn.query_row(
            "SELECT count(*) FROM information_schema.columns WHERE table_schema = 'main' AND table_name = ?",
            params![name],
            |row| row.get(0),
        )?;
        Ok(DatasetInfo { name: name.to_string(), label, source_path, rows, columns })
    }

    fn row_count(&self, name: &str) -> Result<i64> {
        Ok(self
            .conn
            .query_row(&format!("SELECT count(*) FROM {}", quote_ident(name)), [], |row| row.get(0))?)
    }

    pub(crate) fn columns(&self, name: &str) -> Result<Vec<ColumnInfo>> {
        let mut stmt = self.conn.prepare(
            "SELECT column_name, data_type FROM information_schema.columns
             WHERE table_schema = 'main' AND table_name = ? ORDER BY ordinal_position",
        )?;
        let rows = stmt.query_map(params![name], |row| {
            Ok(ColumnInfo { name: row.get(0)?, data_type: row.get(1)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The first `limit` rows of a dataset.
    pub fn preview(&self, name: &str, limit: usize) -> Result<Preview> {
        self.dataset(name)?;
        let columns = self.columns(name)?;
        let select = columns
            .iter()
            .map(|c| format!("CAST({} AS VARCHAR)", quote_ident(&c.name)))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!("SELECT {select} FROM {} LIMIT {limit}", quote_ident(name));
        let mut stmt = self.conn.prepare(&sql)?;
        let width = columns.len();
        let rows = stmt.query_map([], |row| {
            (0..width).map(|i| row.get::<_, Option<String>>(i)).collect()
        })?;
        let rows = rows.collect::<std::result::Result<Vec<Vec<Option<String>>>, _>>()?;
        Ok(Preview { columns, rows, total_rows: self.row_count(name)? })
    }

    /// Per-column statistics plus whole-table checks, the base of the "data health" view.
    pub fn profile(&self, name: &str) -> Result<Profile> {
        self.dataset(name)?;
        let table = quote_ident(name);
        let mut stmt = self.conn.prepare(&format!(
            "SELECT column_name, column_type, CAST(min AS VARCHAR), CAST(max AS VARCHAR),
                    CAST(approx_unique AS BIGINT), CAST(coalesce(null_percentage, 0) AS DOUBLE)
             FROM (SUMMARIZE {table})"
        ))?;
        let columns = stmt
            .query_map([], |row| {
                Ok(ColumnProfile {
                    name: row.get(0)?,
                    data_type: row.get(1)?,
                    min: row.get(2)?,
                    max: row.get(3)?,
                    approx_unique: row.get(4)?,
                    null_percent: row.get(5)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let rows = self.row_count(name)?;
        let distinct: i64 = self.conn.query_row(
            &format!("SELECT count(*) FROM (SELECT DISTINCT * FROM {table})"),
            [],
            |row| row.get(0),
        )?;
        Ok(Profile { rows, duplicate_rows: rows - distinct, columns })
    }
}
