//! The desktop shell: opens the user's workspace and exposes ledger-core to the UI as
//! Tauri commands. Every command runs on a blocking thread so DuckDB never stalls the UI.

mod example;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use ledger_core::{AppendReport, Check, DatasetInfo, Insights, Meaning, Note, Preview, Profile, Workspace};
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

struct AppState {
    /// The error is kept so the window can open and say what is wrong.
    workspace: Arc<Mutex<Result<Workspace, String>>>,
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
        f(ws.as_ref().map_err(Clone::clone)?).map_err(|e| e.to_string())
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
async fn append_file(state: tauri::State<'_, AppState>, name: String, path: PathBuf) -> Result<AppendReport, String> {
    with_workspace(state, move |ws| ws.append_file(&name, &path)).await
}

#[tauri::command]
async fn save_note_csv(state: tauri::State<'_, AppState>, window: tauri::WebviewWindow, name: String) -> Result<bool, String> {
    let dialog = window.dialog().file().set_parent(&window).add_filter("CSV", &["csv"])
        .set_file_name(format!("{name}.csv"));
    let picked = tauri::async_runtime::spawn_blocking(move || dialog.blocking_save_file()).await.map_err(|e| e.to_string())?;
    let Some(file) = picked else { return Ok(false) };
    let path = file.into_path().map_err(|e| e.to_string())?;
    with_workspace(state, move |ws| ws.save_note_csv(&name, &path)).await?;
    Ok(true)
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
async fn dataset_note(
    state: tauri::State<'_, AppState>,
    name: String,
    period: Option<String>,
) -> Result<Option<Note>, String> {
    with_workspace(state, move |ws| ws.note_for(&name, period.as_deref())).await
}

/// Load the made-up bakery file that ships with the app.
#[tauri::command]
async fn import_example(state: tauri::State<'_, AppState>) -> Result<DatasetInfo, String> {
    with_workspace(state, |ws| example::import(ws, &std::env::temp_dir())).await
}

/// Match the Windows title bar to the app's theme. The colours are `--bg` in app.css.
#[tauri::command]
fn set_title_bar(window: tauri::WebviewWindow, dark: bool) -> Result<(), String> {
    let theme = if dark { tauri::Theme::Dark } else { tauri::Theme::Light };
    window.set_theme(Some(theme)).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR};
        let colour: u32 = if dark { 0x00120d0b } else { 0x00f5ebec }; // 0x00BBGGRR
        let hwnd = window.hwnd().map_err(|e| e.to_string())?;
        // Windows 10 has no caption colour and keeps its own light or dark bar.
        let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, (&raw const colour).cast(), 4) };
    }
    Ok(())
}

/// Delete the app's copy of a dataset. The original file is not touched.
#[tauri::command]
async fn remove_dataset(state: tauri::State<'_, AppState>, name: String) -> Result<(), String> {
    with_workspace(state, move |ws| ws.remove_dataset(&name)).await
}

pub fn run() {
    tauri::Builder::default()
        // Only one copy can hold the data file, so a second start brings the first window forward.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let file = dir.join("workspace.duckdb");
            let workspace =
                Workspace::open(&file).map_err(|e| format!("Could not open your data at {}. {e}", file.display()));
            app.manage(AppState { workspace: Arc::new(Mutex::new(workspace)) });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_datasets,
            import_files,
            append_file,
            save_note_csv,
            preview_dataset,
            profile_dataset,
            dataset_insights,
            check_dataset,
            try_meaning,
            confirm_meaning,
            dataset_note,
            import_example,
            set_title_bar,
            remove_dataset
        ])
        .run(tauri::generate_context!())
        .expect("error while running Ledgerlight");
}
