//! Concurrency, priority, per-download speed, disk space and orphan cleanup.
use std::{collections::{HashMap, HashSet}, fs, path::{Path, PathBuf}, sync::{LazyLock, Mutex}, time::Duration};
use tauri::{AppHandle, State};
use tokio::time::Instant;
use crate::{db::{Db, Options}, error::{Error, Result}, queue, state::AppState, utils::paths::CATEGORIES};

const RESERVE: u64 = 100 * 1024 * 1024;
/// download id -> (KB/s, when the next chunk may arrive)
static RATES: LazyLock<Mutex<HashMap<String, (u64, Instant)>>> = LazyLock::new(Default::default);

pub fn set_rate(id: &str, kbps: u64) {
    RATES.lock().unwrap().insert(id.to_string(), (kbps, Instant::now()));
}

/// The temp file is named after the download id.
pub async fn throttle(part: &Path, bytes: usize) {
    let Some(id) = part.file_stem().and_then(|s| s.to_str()) else { return };
    let until = match RATES.lock().unwrap().get_mut(id) {
        Some((kbps, next)) if *kbps > 0 => {
            *next = (*next).max(Instant::now()) + Duration::from_secs_f64(bytes as f64 / (*kbps as f64 * 1024.0));
            *next
        }
        _ => return,
    };
    tokio::time::sleep_until(until).await;
}

pub fn max_active(db: &Db) -> usize {
    match crate::extras::load(db).max_active {
        0 => 3,
        n => n.min(10) as usize,
    }
}

pub fn check_space(dir: &Path, need: i64) -> Result<()> {
    if need <= 0 {
        return Ok(());
    }
    let Some(existing) = dir.ancestors().find(|d| d.exists()) else { return Ok(()) };
    match fs2::available_space(existing) {
        Ok(free) if free < need as u64 + RESERVE => Err(Error::Msg(format!(
            "Not enough disk space: {} MB needed, {} MB free", need as u64 / 1_048_576, free / 1_048_576))),
        _ => Ok(()),
    }
}

/// Removes temp data whose download no longer exists. Only exact "<uuid>.nx*" names.
pub fn clean_orphans(state: &AppState) {
    let Ok(records) = state.db.all() else { return };
    let ids: HashSet<&str> = records.iter().map(|r| r.id.as_str()).collect();
    let mut dirs: HashSet<PathBuf> = CATEGORIES.iter().map(|c| state.root.join(c)).collect();
    dirs.insert(state.root.clone());
    dirs.extend(records.iter().filter_map(|r| r.dir.as_deref()).map(PathBuf::from));
    dirs.extend(crate::extras::load(&state.db).dirs.values().filter(|d| !d.is_empty()).map(PathBuf::from));
    dirs.extend(state.db.default_dir().ok().flatten().map(PathBuf::from));
    for entry in dirs.iter().filter_map(|d| fs::read_dir(d).ok()).flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some((id, kind)) = name.rsplit_once('.') else { continue };
        if !matches!(kind, "nxpart" | "nxmedia") || uuid::Uuid::parse_str(id).is_err() || ids.contains(id) {
            continue;
        }
        let _ = if kind == "nxmedia" { fs::remove_dir_all(entry.path()) } else { fs::remove_file(entry.path()) };
    }
}

#[tauri::command]
pub fn get_download_options(state: State<AppState>, id: String) -> Result<Options> {
    state.db.options(&id)
}

/// The speed limit applies at once to direct downloads, and on restart to media.
#[tauri::command]
pub fn set_download_options(app: AppHandle, state: State<AppState>, id: String, priority: i64, limit_kbps: u64) -> Result<()> {
    let limit = limit_kbps.min(10_000_000);
    state.db.set_options(&id, priority.clamp(-1, 1), limit)?;
    set_rate(&id, limit);
    queue::pump(&app);
    Ok(())
}
