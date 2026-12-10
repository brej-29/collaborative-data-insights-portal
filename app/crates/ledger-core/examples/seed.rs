//! Import files into a workspace from the command line, e.g. to prepare a demo:
//!
//! cargo run -p ledger-core --example seed -- <workspace.duckdb> <file.csv>...
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let workspace = PathBuf::from(args.next().ok_or("usage: seed <workspace.duckdb> <file.csv>...")?);
    let ws = ledger_core::Workspace::open(&workspace)?;
    for file in args {
        let info = ws.import_file(&PathBuf::from(&file))?;
        println!("imported {} as {} ({} rows)", file, info.name, info.rows);
    }
    Ok(())
}
