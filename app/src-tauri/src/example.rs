use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use ledger_core::{DatasetInfo, Result, Workspace};

pub(crate) fn import(ws: &Workspace, temp: &Path) -> Result<DatasetInfo> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = temp.join(format!("ledgerlight-example-{}-{id}", std::process::id()));
        match std::fs::create_dir(&dir) {
            Ok(()) => break dir,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    };
    let path = dir.join("Example bakery.csv");
    let info = std::fs::write(&path, include_bytes!("../example/Example bakery.csv"))
        .map_err(ledger_core::Error::from)
        .and_then(|()| ws.import_file(&path));
    let _ = std::fs::remove_dir_all(dir);
    info
}
