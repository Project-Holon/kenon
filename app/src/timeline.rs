//! The mod's history (kenon_core::history) for the page that shows it.

use std::sync::Mutex;

use kenon_core::history::{History, State as Point};
use serde::Serialize;
use tauri::State;

use crate::{app_data, mod_root, reload_project, AppState};

/// One at a time: a state is read from the files while nothing writes them.
#[derive(Default)]
pub struct Line(Mutex<()>);

#[derive(Serialize)]
pub struct Named {
    how: &'static str,
    category: String,
    title: String,
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn open(app: &tauri::AppHandle, state: &AppState) -> Result<History, String> {
    let home = app_data(app)?.join("history");
    History::open(&home, &mod_root(state)?).map_err(|e| e.to_string())
}

/// Adds the mod as it is now to its history.
#[tauri::command]
pub async fn history_record(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    line: State<'_, Line>,
    label: String,
) -> Result<bool, String> {
    let _one = line.0.lock().unwrap();
    let made = open(&app, &state)?.record(&label, now());
    made.map(|m| m.is_some()).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn history_list(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    line: State<'_, Line>,
) -> Result<Vec<Point>, String> {
    let _one = line.0.lock().unwrap();
    open(&app, &state)?.list().map_err(|e| e.to_string())
}

/// What one state changed, in the words of the changes list.
#[tauri::command]
pub async fn history_changed(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<Named>, String> {
    let bridge = state.need_bridge()?;
    let list = open(&app, &state)?
        .changed(&id)
        .map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .map(|c| {
            let info = kenon_core::changes::describe(&bridge, &c.path);
            Named {
                how: c.how,
                category: info.category,
                title: info.title,
            }
        })
        .collect())
}

/// The mod as it was at a state.
#[tauri::command]
pub async fn history_back(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    line: State<'_, Line>,
    id: String,
) -> Result<(), String> {
    {
        let _one = line.0.lock().unwrap();
        open(&app, &state)?
            .back(&id, now())
            .map_err(|e| e.to_string())?;
    }
    reload_project(&state)
}
