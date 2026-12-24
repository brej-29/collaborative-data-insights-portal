//! Ledgerlight's data engine.
//!
//! A [`Workspace`] wraps one DuckDB database file. Datasets are imported into it as
//! tables, and everything the app shows (previews, profiles, answers) is computed here,
//! on the user's machine.

pub mod ask;
mod error;
mod ident;
mod insights;
pub mod import;
pub mod meaning;
pub mod note;
mod workspace;

pub use ask::{Answer, Context, Filter, Request};
pub use error::{Error, Result};
pub use insights::{CategoryChange, CategoryShare, Driver, Insights, Measure, Move, Point};
pub use workspace::{ColumnInfo, ColumnProfile, DatasetInfo, Preview, Profile, Workspace};

pub use import::{AppendReport, ImportReport, Unreadable};
pub use meaning::{Check, Meaning, MeasureChoice, ValueCount};
pub use note::{Breakdown, Effect, Note, Part};
