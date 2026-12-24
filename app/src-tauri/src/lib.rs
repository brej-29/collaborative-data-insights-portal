//! The desktop shell: opens the user's workspace and exposes ledger-core to the UI as
//! Tauri commands. Every command runs on a blocking thread so DuckDB never stalls the UI.

pub mod ai;
mod example;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use ledger_core::{AppendReport, Check, DatasetInfo, Insights, Meaning, Note, Preview, Profile, Workspace};
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

struct AppState {
    /// The error is kept so the window can open and say what is wrong.
    workspace: Arc<Mutex<Result<Workspace, String>>>,
    /// Which AI provider and model to use. Keys are in the OS credential store, not here.
    ai_settings: PathBuf,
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

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AiStatus {
    settings: ai::Settings,
    has_key: bool,
}

fn ai_status(settings: ai::Settings) -> AiStatus {
    let has_key = ai::key(&settings.provider).is_some();
    AiStatus { settings, has_key }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn ai_settings(state: tauri::State<'_, AppState>) -> Result<AiStatus, String> {
    let path = state.ai_settings.clone();
    blocking(move || Ok(ai_status(ai::Settings::load(&path)))).await
}

/// Save the provider and model. A key, when given, goes to the OS credential store; "" removes it.
#[tauri::command]
async fn save_ai_settings(state: tauri::State<'_, AppState>, settings: ai::Settings, key: Option<String>) -> Result<AiStatus, String> {
    let path = state.ai_settings.clone();
    blocking(move || {
        let saved = ai::Settings::load(&path);
        let moved = settings.provider == ai::Provider::Custom && saved.base_url != settings.base_url;
        match key {
            Some(key) => ai::set_key(&settings.provider, key.trim())?,
            // A key saved for one address is not sent to a different one.
            None if moved => ai::set_key(&settings.provider, "")?,
            None => {}
        }
        settings.save(&path)?;
        Ok(ai_status(settings))
    })
    .await
}

#[tauri::command]
async fn ai_models(state: tauri::State<'_, AppState>, settings: ai::Settings, key: Option<String>) -> Result<Vec<String>, String> {
    let path = state.ai_settings.clone();
    blocking(move || {
        // A saved key only goes to the address it was saved with.
        let saved = ai::Settings::load(&path);
        let same_place = settings.provider != ai::Provider::Custom
            || (saved.provider == ai::Provider::Custom && saved.base_url == settings.base_url);
        let key = key.filter(|k| !k.is_empty()).or_else(|| if same_place { ai::key(&settings.provider) } else { None });
        ai::models(&settings, key.as_deref())
    })
    .await
}

/// Opens OpenRouter in the browser and waits for the owner to approve a key with this spend limit.
#[tauri::command]
async fn openrouter_sign_in(state: tauri::State<'_, AppState>, limit: Option<f64>) -> Result<AiStatus, String> {
    let path = state.ai_settings.clone();
    blocking(move || {
        let key = ai::openrouter_sign_in(limit)?;
        ai::set_key(&ai::Provider::Openrouter, &key)?;
        let mut settings = ai::Settings::load(&path);
        settings.provider = ai::Provider::Openrouter;
        settings.save(&path)?;
        Ok(ai_status(settings))
    })
    .await
}

#[tauri::command]
async fn openrouter_usage() -> Result<ai::Usage, String> {
    blocking(|| ai::openrouter_usage(&ai::key(&ai::Provider::Openrouter).ok_or("Not signed in to OpenRouter.")?)).await
}

/// A plain-English question. The engine computes the answer; the model only reads and words it.
#[tauri::command]
async fn ask_question(state: tauri::State<'_, AppState>, name: String, question: String) -> Result<ai::Outcome, String> {
    let settings = ai::Settings::load(&state.ai_settings);
    if settings.provider == ai::Provider::Off || settings.model.is_empty() {
        return Err("Choose an AI provider and model in Settings first.".into());
    }
    let context = {
        let name = name.clone();
        with_workspace(state.clone(), move |ws| ws.ask_context(&name)).await?
    };
    let workspace = Arc::clone(&state.workspace);
    blocking(move || {
        let key = ai::key(&settings.provider);
        ai::ask(
            &context,
            &question,
            |system, user| ai::chat(&settings, key.as_deref(), system, user),
            |request| {
                let ws = workspace.lock().map_err(|_| "workspace lock poisoned".to_string())?;
                ws.as_ref().map_err(Clone::clone)?.answer(&name, request).map_err(|e| e.to_string())
            },
        )
    })
    .await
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
            let ai_settings = app.path().app_config_dir()?.join("ai.json");
            app.manage(AppState { workspace: Arc::new(Mutex::new(workspace)), ai_settings });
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
            remove_dataset,
            ai_settings,
            save_ai_settings,
            ai_models,
            openrouter_sign_in,
            openrouter_usage,
            ask_question
        ])
        .run(tauri::generate_context!())
        .expect("error while running Ledgerlight");
}
