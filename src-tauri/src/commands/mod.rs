use std::path::{Path, PathBuf};
use reqwest::Url;
use tauri::{AppHandle, State};
use crate::{
    db::Record, engine, queue,
    error::{Error, Result},
    state::AppState,
    utils::{net, paths::CATEGORIES},
};

fn find(state: &AppState, id: &str) -> Result<Record> {
    state.db.get(id)?.ok_or_else(|| Error::Msg("Unknown download".into()))
}

#[tauri::command]
pub fn start_download(app: AppHandle, state: State<AppState>, id: String, url: String, category: String, sha256: Option<String>, dir: Option<String>) -> Result<()> {
    uuid::Uuid::parse_str(&id).map_err(|_| Error::Msg("Invalid id".into()))?;
    let url = Url::parse(&url).map_err(|e| Error::Msg(format!("Invalid URL: {e}")))?;
    net::validate(&url, true)?;
    if !CATEGORIES.contains(&category.as_str()) {
        return Err(Error::Msg("Invalid category".into()));
    }
    let sha256 = sha256.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty());
    if sha256.as_ref().is_some_and(|s| s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit())) {
        return Err(Error::Msg("SHA-256 must be 64 hex characters".into()));
    }
    let dir = dir.filter(|d| !d.is_empty());
    if let Some(d) = &dir {
        usable_dir(d)?;
    }
    {
        let _guard = state.active.lock().unwrap();
        if state.db.all()?.iter().any(|r| r.url == url.as_str() && r.status != "completed") {
            return Err(Error::Msg("This URL is already in your list".into()));
        }
        let name = url.path_segments().and_then(|s| s.last()).filter(|s| !s.is_empty()).unwrap_or("download").to_string();
        let rec = Record { id, url: url.into(), name, category, sha256, dir, status: "queued".into(), ..Default::default() };
        state.db.save(&rec)?;
        engine::emit(&app, &rec);
    }
    queue::pump(&app);
    Ok(())
}

#[tauri::command]
pub fn pause_download(app: AppHandle, state: State<AppState>, id: String) -> Result<()> {
    {
        let active = state.active.lock().unwrap();
        let mut rec = find(&state, &id)?;
        if rec.status == "downloading" || rec.status == "queued" {
            if let Some(token) = active.get(&id) {
                token.cancel();
            }
            rec.status = "paused".into();
            state.db.save(&rec)?;
            engine::emit(&app, &rec);
        }
    }
    queue::pump(&app);
    Ok(())
}

/// Also retries failed downloads.
#[tauri::command]
pub fn resume_download(app: AppHandle, state: State<AppState>, id: String) -> Result<()> {
    {
        let _guard = state.active.lock().unwrap();
        let mut rec = find(&state, &id)?;
        if rec.status == "paused" || rec.status == "failed" {
            (rec.status, rec.error) = ("queued".into(), None);
            state.db.save(&rec)?;
            engine::emit(&app, &rec);
        }
    }
    queue::pump(&app);
    Ok(())
}

/// Removes the record and temp file. Completed files stay on disk.
#[tauri::command]
pub fn delete_download(state: State<AppState>, id: String) -> Result<()> {
    let active = state.active.lock().unwrap();
    let rec = find(&state, &id)?;
    state.db.delete(&id)?;
    match active.get(&id) {
        Some(token) => token.cancel(),
        None => {
            let _ = std::fs::remove_file(state.part(&id, rec.dir.as_deref()));
            let _ = std::fs::remove_dir_all(engine::media::temp_dir(&state, &rec));
        }
    }
    Ok(())
}

#[tauri::command]
pub fn get_downloads_history(state: State<AppState>) -> Result<Vec<Record>> {
    state.db.all()
}

fn usable_dir(dir: &str) -> Result<()> {
    if !Path::new(dir).is_absolute() {
        return Err(Error::Msg("Folder must be a full path".into()));
    }
    Ok(std::fs::create_dir_all(dir)?)
}

/// Only files this app finished downloading can be opened from the webview.
fn downloaded_file(state: &AppState, path: &str) -> Result<()> {
    if !state.db.all()?.iter().any(|r| r.status == "completed" && r.path == path) {
        return Err(Error::Msg("Not a completed download".into()));
    }
    if !Path::new(path).is_file() {
        return Err(Error::Msg("File was moved or deleted".into()));
    }
    Ok(())
}

#[tauri::command]
pub fn open_file(state: State<AppState>, path: String) -> Result<()> {
    downloaded_file(&state, &path)?;
    tauri_plugin_opener::open_path(&path, None::<&str>).map_err(|e| Error::Msg(e.to_string()))
}

/// Shows the file selected in Explorer or Finder.
#[tauri::command]
pub fn open_folder(state: State<AppState>, path: String) -> Result<()> {
    downloaded_file(&state, &path)?;
    tauri_plugin_opener::reveal_item_in_dir(&path).map_err(|e| Error::Msg(e.to_string()))
}

/// Takes an id, not a path: output folder, then partial folder, then Downloads.
#[tauri::command]
pub fn open_download_folder(state: State<AppState>, id: String) -> Result<()> {
    let rec = find(&state, &id)?;
    let output = state.db.failure(&id)?.map(|f| PathBuf::from(f.output))
        .or_else(|| Path::new(&rec.path).parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf))
        .unwrap_or_else(|| crate::extras::folder(&state, &rec));
    let dir = [output, engine::media::temp_dir(&state, &rec), state.root.clone()]
        .into_iter()
        .find(|d| d.is_dir())
        .ok_or_else(|| Error::Msg("The download folder no longer exists".into()))?;
    tauri_plugin_opener::open_path(dir, None::<&str>).map_err(|e| Error::Msg(e.to_string()))
}

#[tauri::command]
pub fn get_failure_log(state: State<AppState>, id: String) -> Result<Option<String>> {
    Ok(state.db.failure(&id)?.map(|f| f.log))
}

#[tauri::command]
pub fn get_default_folder(state: State<AppState>) -> Result<Option<String>> {
    state.db.default_dir()
}

#[tauri::command]
pub fn set_default_folder(state: State<AppState>, dir: Option<String>) -> Result<()> {
    let dir = dir.filter(|d| !d.is_empty());
    if let Some(d) = &dir {
        usable_dir(d)?;
    }
    state.db.set_default_dir(dir.as_deref())
}
