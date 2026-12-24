# M1: trustworthy engine, build plan

Part of [PRODUCT_PLAN.md](PRODUCT_PLAN.md). Goal: a messy export goes in, the app proposes what it means, the owner
confirms, and the latest week's note is correct and fair. No AI and no network in this milestone.

## Constraints
- All analysis lives in `app/crates/ledger-core`. Numbers come from Rust; the UI only turns them into sentences.
- Imported rows are never changed. Choices are settings applied when reading, so undo means changing the setting.
- Nothing is dropped silently: unreadable cells, title rows and total rows are counted and reported.
- One new Rust dependency: `calamine` (Excel). No new npm dependency.
- Existing public names keep working unless listed here. Workspaces made by 0.1 still open.

## Interface (serde camelCase, mirrored in `app/src/lib/types.ts`)

```rust
// import.rs
pub struct ImportReport {
    pub header_row: usize,            // 1-based row in the file used as headings
    pub title_rows: usize,            // rows above it, skipped
    pub total_rows: usize,            // "Total" / "Grand Total" rows skipped
    pub unreadable: Vec<Unreadable>,  // per column
    pub sheet: Option<String>,        // Excel sheet used
    pub other_sheets: Vec<String>,
}
pub struct Unreadable { pub column: String, pub cells: i64, pub examples: Vec<String> } // up to 3

// meaning.rs
#[serde(tag = "type", rename_all = "camelCase")]
pub enum MeasureChoice {
    Sum { column: String },
    Product { price: String, quantity: String },
    Average { column: String },
    Count,
}
pub struct Meaning {
    pub date_column: Option<String>,
    pub day_first: bool,
    pub measure: MeasureChoice,
    pub categories: Vec<String>,        // columns that may explain a change
    pub personal: Vec<String>,          // never used in breakdowns or sent to AI
    pub status_column: Option<String>,
    pub excluded_values: Vec<String>,   // values of status_column left out
    pub remove_duplicates: bool,
}
pub struct ValueCount { pub value: String, pub rows: i64 }
pub struct Check {
    pub meaning: Meaning,               // saved choice, else the proposal
    pub confirmed: bool,
    pub reused: bool,                   // taken from an earlier file with the same columns
    pub date_options: Vec<String>,
    pub amount_options: Vec<String>,    // numeric columns
    pub category_options: Vec<String>,
    pub status_values: Vec<ValueCount>, // values of meaning.status_column
    pub date_ambiguous: bool,           // day/month order cannot be told from the data
    pub duplicate_rows: i64,
    pub rows_total: i64,
    pub rows_used: i64,                 // after the current choices
    pub report: ImportReport,
}

// note.rs
pub struct Note {
    pub grain: String,                  // "week" or "month"
    pub period: String,                 // start of the latest full period, ISO
    pub period_end: String,
    pub value: f64,
    pub previous: Option<f64>,          // None if there was no such period
    pub typical: Option<f64>,           // average of up to 8 earlier open periods, needs at least 4
    pub typical_periods: usize,
    pub versus_typical: Option<f64>,    // fraction
    pub unusual: bool,
    pub volume: Option<Effect>,         // entries per period
    pub average: Option<Effect>,        // value per entry
    pub drivers: Vec<CategoryChange>,   // against typical, largest first, at most 5
    pub driver_column: Option<String>,
    pub closed_before: Vec<String>,     // empty periods among the ones compared
    pub ignored_partial: Option<String>,// newer, unfinished period that was left out
    pub blank_measure_rows: i64,        // rows in the period with no amount
    pub rows_used: i64,
}
pub struct Effect { pub now: f64, pub typical: f64, pub contribution: f64 }

impl Workspace {
    pub fn check(&self, name: &str) -> Result<Check>;
    pub fn check_with(&self, name: &str, meaning: &Meaning) -> Result<Check>; // try without saving
    pub fn confirm(&self, name: &str, meaning: &Meaning) -> Result<Check>;    // validate and save
    pub fn note(&self, name: &str) -> Result<Option<Note>>;                   // None: no dates or too little data
    pub fn remove_dataset(&self, name: &str) -> Result<()>;
    // insights() keeps its signature and uses the saved meaning, else the proposal
}
```

Tauri commands: `check_dataset(name)`, `try_meaning(name, meaning)`, `confirm_meaning(name, meaning)`,
`dataset_note(name)`, `remove_dataset(name)`.

## Rules the engine follows

**Import.** Every cell is read as text, then converted. The heading row is the first row, within the first 30, whose
cells are mostly filled, distinct and not numbers, and which has data of the same width below it. Trailing rows whose
first filled cell starts with "total", "grand total" or "subtotal" (any case) are skipped and counted.
A column becomes a number or date when at least 90% of its filled cells convert; the rest are reported as unreadable.
- Amounts: `1,20,456.00`, `1,200`, `₹1,200`, `Rs. 500`, `$5`, `(500)`, `-500`, `500 Dr`, `500 Cr`, `0,90 €`.
- Dates: ISO, `5/1/2026`, `05-01-2026`, `5-Jan-26`, `5 January 2026`, each with an optional time, and Excel date cells.
- Day or month first is decided from values above 12. If none exist, use day first and set `date_ambiguous`.
- IDs with leading zeros and phone numbers stay text.
- Limits: 500 MB file, 5 million rows, 1,000 columns, with a plain message for each.

**Meaning.** Words are matched as whole words (`paid` is not `id`; `date_of_birth` splits into date, of, birth).
- Date: never a birth, joining, expiry or updated date when another date exists. Prefer names such as date, visit, order,
  invoice, booking, sale, transaction.
- Measure, in order: a total-like amount (amount, total, sales, revenue, paid, fee, spent, money), then price × quantity,
  then a rating, score, percentage or rate as an **average**, then count of rows.
- Status: a text column named like status, state or cancelled. Propose leaving out cancelled, refunded, void, no-show and failed.
- Personal: names, phone, email, address, birth date, and codes for people. Not `product name` or `item name`.
- Categories: text columns with 2 to 50 values that are not personal, status or identifiers.
- Duplicates are counted but kept unless the owner says otherwise.
- Same column names as a confirmed file: reuse that meaning and set `reused`.

**Note.** Weeks run Monday to Sunday. Use weeks when there are at least 5 full ones, else months.
- A period is full when the data reaches its last day, or ends no more than 1 day short for weeks or 3 for months.
  The first period is judged the same way from the other end.
- Missing periods between the first and last are real zeros for sums and counts, named in `closed_before`, and left out
  of `typical`.
- Unusual means further from typical than the larger of 10% and one standard deviation of the compared periods.
- For sums, `volume.contribution + average.contribution` equals value minus typical. Drivers use the same base, so the
  contributions of all categories in a column also add up to it. For averages, leave these empty.

**Trend (`insights`).** Same meaning, same full-period rule at both ends, gaps filled, and moves next to an empty period are
not called the biggest drop or rise.

## Work split

| Task | Files | Proof |
|---|---|---|
| A. Import | `import.rs` (new), `workspace.rs`, `error.rs` | Formats above as table tests; hostile and empty files; a small `.xlsx` |
| B. Meaning | `meaning.rs` (new), `insights.rs` | The 11 review files as fixtures with expected meaning |
| C. Note | `note.rs` (new), `insights.rs` | Hand-calculated weeks; contributions add up; closure; partial ends |
| D. Commands | `src-tauri/src/lib.rs` | App builds |
| E. Screens | `app/src/**` | Check screen, note first, remove dataset; browser check in both themes |
| F. Open datasets | `app/scripts/fetch-samples.ps1`, `tests/open_data.rs` (ignored by default) | Totals match an independent calculation in Python |

A to D and E touch separate files and can run side by side.
