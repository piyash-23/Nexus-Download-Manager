use std::{collections::HashMap, path::PathBuf, sync::{atomic::{AtomicU64, Ordering::Relaxed}, Mutex}, time::Duration};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use tauri::{menu::{Menu, MenuItem}, tray::TrayIconBuilder, App, AppHandle, Emitter, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tokio::time::Instant;
use crate::{db::{Db, Record}, engine::media, error::Result, state::AppState, utils::{net, paths}};

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Prefs { pub speed_limit_kbps: u64, pub clipboard: bool, pub proxy: String, pub dirs: HashMap<String, String>, pub max_active: u32 }

static RATE: AtomicU64 = AtomicU64::new(0);
static NEXT: Mutex<Option<Instant>> = Mutex::new(None);

pub fn load(db: &Db) -> Prefs {
    db.get_kv("app").ok().flatten().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()
}

pub async fn throttle(bytes: usize) {
    let rate = RATE.load(Relaxed).saturating_mul(1024);
    if rate == 0 { return; }
    let until = {
        let mut next = NEXT.lock().unwrap();
        let t = next.map_or_else(Instant::now, |t| t.max(Instant::now())) + Duration::from_secs_f64(bytes as f64 / rate as f64);
        *next = Some(t);
        t
    };
    tokio::time::sleep_until(until).await;
}

pub fn folder(state: &AppState, rec: &Record) -> PathBuf {
    rec.dir.clone()
        .or_else(|| load(&state.db).dirs.remove(&rec.category).filter(|d| !d.is_empty()))
        .or_else(|| state.db.default_dir().ok().flatten())
        .map_or_else(|| state.root.join(&rec.category), PathBuf::from)
}

#[tauri::command]
pub fn get_prefs(state: State<AppState>) -> Prefs { load(&state.db) }

#[tauri::command]
pub fn set_prefs(app: AppHandle, state: State<AppState>, prefs: Prefs) -> Result<()> {
    for d in prefs.dirs.values().filter(|d| !d.is_empty()) { std::fs::create_dir_all(d)?; }
    if !prefs.proxy.trim().is_empty() { reqwest::Proxy::all(prefs.proxy.trim())?; }
    state.db.set_kv("app", &serde_json::to_string(&prefs).unwrap_or_default())?;
    RATE.store(prefs.speed_limit_kbps, Relaxed);
    *NEXT.lock().unwrap() = None;
    crate::queue::pump(&app);
    Ok(())
}

pub fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub fn setup(app: &App) -> tauri::Result<()> {
    RATE.store(load(&app.state::<AppState>().db).speed_limit_kbps, Relaxed);
    let open = MenuItem::with_id(app, "show", "Show", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "exit", "Exit", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::new()
        .menu(&Menu::with_items(app, &[&open, &exit])?)
        .on_menu_event(|app, e| match e.id.as_ref() { "show" => show(app), "exit" => app.exit(0), _ => {} });
    if let Some(icon) = app.default_window_icon() { tray = tray.icon(icon.clone()); }
    tray.build(app)?;

    let app = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        let mut last: Option<String> = None;
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if !load(&app.state::<AppState>().db).clipboard { last = None; continue; }
            let text = app.clipboard().read_text().unwrap_or_default().trim().to_string();
            if last.as_ref().is_some_and(|l| *l != text) {
                if let Ok(url) = Url::parse(&text) {
                    let file = url.path_segments().and_then(|s| s.last()).and_then(paths::category).is_some();
                    if net::validate(&url, true).is_ok() && (file || media::is_media_site(&text)) {
                        show(&app);
                        let _ = app.emit("bridge-add", serde_json::json!({ "url": text }));
                    }
                }
            }
            last = Some(text);
        }
    });
    Ok(())
}