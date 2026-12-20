//! The desktop shell: opens the user's workspace and exposes ledger-core to the UI as
//! Tauri commands. Every command runs on a blocking thread so DuckDB never stalls the UI.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use ledger_core::{Check, DatasetInfo, Insights, Meaning, Note, Preview, Profile, Workspace};
use tauri::Manager;

struct AppState {
    workspace: Arc<Mutex<Workspace>>,
}

/// Run `f` against the workspace off the main thread, turning errors into text for the UI.
async fn with_workspace<T, F>(state: tauri::State<'_, AppState>, f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&Workspace) -> ledger_core::Result<T> + Send + 'static,
{
    let ws = Arc::clone(&state.workspace);
    tauri::async_runtime::spawn_blocking(move || {
        let ws = ws.lock().map_err(|_| "workspace lock poisoned".to_string())?;
        f(&ws).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_datasets(state: tauri::State<'_, AppState>) -> Result<Vec<DatasetInfo>, String> {
    with_workspace(state, |ws| ws.datasets()).await
}

/// Import each file; one failure does not stop the others.
#[tauri::command]
async fn import_files(
    state: tauri::State<'_, AppState>,
    paths: Vec<String>,
) -> Result<Vec<Result<DatasetInfo, String>>, String> {
    with_workspace(state, move |ws| {
        Ok(paths
            .iter()
            .map(|p| ws.import_file(&PathBuf::from(p)).map_err(|e| e.to_string()))
            .collect())
    })
    .await
}

#[tauri::command]
async fn preview_dataset(
    state: tauri::State<'_, AppState>,
    name: String,
    limit: Option<usize>,
) -> Result<Preview, String> {
    let limit = limit.unwrap_or(100).min(1000);
    with_workspace(state, move |ws| ws.preview(&name, limit)).await
}

#[tauri::command]
async fn profile_dataset(state: tauri::State<'_, AppState>, name: String) -> Result<Profile, String> {
    with_workspace(state, move |ws| ws.profile(&name)).await
}

/// The main trend and what stands out in it; `None` when the data has no dates.
#[tauri::command]
async fn dataset_insights(
    state: tauri::State<'_, AppState>,
    name: String,
) -> Result<Option<Insights>, String> {
    with_workspace(state, move |ws| ws.insights(&name)).await
}

/// What the columns seem to mean, or what the owner said they mean.
#[tauri::command]
async fn check_dataset(state: tauri::State<'_, AppState>, name: String) -> Result<Check, String> {
    with_workspace(state, move |ws| ws.check(&name)).await
}

/// The effect of a choice, without saving it.
#[tauri::command]
async fn try_meaning(state: tauri::State<'_, AppState>, name: String, meaning: Meaning) -> Result<Check, String> {
    with_workspace(state, move |ws| ws.check_with(&name, &meaning)).await
}

#[tauri::command]
async fn confirm_meaning(state: tauri::State<'_, AppState>, name: String, meaning: Meaning) -> Result<Check, String> {
    with_workspace(state, move |ws| ws.confirm(&name, &meaning)).await
}

/// The latest full week or month compared with a normal one.
#[tauri::command]
async fn dataset_note(state: tauri::State<'_, AppState>, name: String) -> Result<Option<Note>, String> {
    with_workspace(state, move |ws| ws.note(&name)).await
}

/// Delete the app's copy of a dataset. The original file is not touched.
#[tauri::command]
async fn remove_dataset(state: tauri::State<'_, AppState>, name: String) -> Result<(), String> {
    with_workspace(state, move |ws| ws.remove_dataset(&name)).await
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let workspace = Workspace::open(&dir.join("workspace.duckdb"))?;
            app.manage(AppState { workspace: Arc::new(Mutex::new(workspace)) });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_datasets,
            import_files,
            preview_dataset,
            profile_dataset,
            dataset_insights,
            check_dataset,
            try_meaning,
            confirm_meaning,
            dataset_note,
            remove_dataset
        ])
        .run(tauri::generate_context!())
        .expect("error while running Ledgerlight");
}
