//! Time each step on real files and print every week's numbers so they can be checked elsewhere:
//!
//! cargo run --release -p ledger-core --example bench -- <file>...
use std::path::Path;
use std::time::Instant;

use ledger_core::{Result, Workspace};

fn timed<T>(label: &str, f: impl FnOnce() -> Result<T>) -> Result<T> {
    let start = Instant::now();
    let out = f()?;
    println!("time\t{label}\t{:.2}", start.elapsed().as_secs_f64());
    Ok(out)
}

fn main() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("ledger-bench-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    for (i, file) in std::env::args().skip(1).enumerate() {
        let ws = Workspace::open(&dir.join(format!("{i}.duckdb")))?;
        let info = timed("import", || ws.import_file(Path::new(&file)))?;
        println!("file\t{file}\t{}", info.rows);
        let check = timed("check", || ws.check(&info.name))?;
        println!("meaning\t{:?}", check.meaning);
        timed("profile", || ws.profile(&info.name))?;
        timed("insights", || ws.insights(&info.name))?;
        let mut note = timed("note", || ws.note(&info.name))?;
        while let Some(n) = note {
            println!("note\t{}\t{}\t{:.4}\t{:?}\t{}\t{}", n.grain, n.period, n.value, n.typical, n.rows_used, n.unusual);
            note = match &n.earlier {
                Some(p) => ws.note_for(&info.name, Some(p))?,
                None => None,
            };
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
