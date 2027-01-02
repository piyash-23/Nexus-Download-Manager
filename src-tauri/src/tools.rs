//! Which yt-dlp, FFmpeg and Deno to run: user override, managed copy, then system.
use std::{collections::HashMap, path::{Path, PathBuf}, time::Duration};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tokio::process::Command;
use crate::{engine::media, error::{Error, Result}, state::AppState};

const NAMES: [&str; 3] = ["yt-dlp", "ffmpeg", "deno"];

pub struct Tools {
    pub ytdlp: PathBuf,
    pub ffmpeg: PathBuf,
    pub deno: PathBuf,
}

#[derive(Serialize)]
pub struct Status {
    name: &'static str,
    path: Option<String>,
    source: Option<&'static str>,
    version: Option<String>,
    custom: String,
}

fn overrides(state: &AppState) -> HashMap<String, String> {
    state.db.get_kv("tools").ok().flatten().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()
}

pub fn locate(app: &AppHandle, name: &str) -> Option<(PathBuf, &'static str)> {
    if let Some(path) = overrides(&app.state::<AppState>()).get(name).map(PathBuf::from) {
        if path.is_file() {
            return Some((path, "override"));
        }
    }
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let managed = app.path().app_data_dir().ok().map(|d| d.join("tools").join(file));
    match managed.filter(|p| p.is_file()) {
        Some(path) => Some((path, "managed")),
        None => media::find(name).ok().map(|p| (p, "system")),
    }
}

/// Installs the managed copies only when a tool cannot be found at all.
pub async fn resolve(app: &AppHandle) -> Result<Tools> {
    if NAMES.iter().any(|n| locate(app, n).is_none()) {
        crate::dependencies::ensure_dependencies(app).await?;
    }
    let get = |name: &str| {
        locate(app, name).map(|(p, _)| p).ok_or_else(|| Error::Msg(format!("{name} was not found")))
    };
    Ok(Tools { ytdlp: get("yt-dlp")?, ffmpeg: get("ffmpeg")?, deno: get("deno")? })
}

async fn version(path: &Path, name: &str) -> Option<String> {
    let mut cmd = Command::new(path);
    cmd.arg(if name == "ffmpeg" { "-version" } else { "--version" }).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = tokio::time::timeout(Duration::from_secs(15), cmd.output()).await.ok()?.ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    out.status.success().then(|| text.lines().next().unwrap_or("").chars().take(80).collect())
}

#[tauri::command]
pub async fn get_tool_status(app: AppHandle) -> Result<Vec<Status>> {
    let custom = overrides(&app.state::<AppState>());
    let mut list = Vec::new();
    for name in NAMES {
        let found = locate(&app, name);
        let version = match &found {
            Some((path, _)) => version(path, name).await,
            None => None,
        };
        list.push(Status {
            name,
            version,
            source: found.as_ref().map(|f| f.1),
            path: found.map(|f| f.0.to_string_lossy().into_owned()),
            custom: custom.get(name).cloned().unwrap_or_default(),
        });
    }
    Ok(list)
}

/// The file name must match the tool, so this cannot be pointed at any program.
#[tauri::command]
pub fn set_tool_paths(state: State<AppState>, paths: HashMap<String, String>) -> Result<()> {
    let mut clean = HashMap::new();
    for (name, path) in paths.into_iter().filter(|(_, p)| !p.trim().is_empty()) {
        let path = path.trim().to_string();
        let file = Path::new(&path).file_name().and_then(|f| f.to_str()).unwrap_or("").to_ascii_lowercase();
        let stem = file.strip_suffix(".exe").unwrap_or(&file);
        let matches = match name.as_str() {
            "ffmpeg" => stem == "ffmpeg",
            "yt-dlp" | "deno" => stem.starts_with(&name),
            _ => false,
        };
        if !matches || !Path::new(&path).is_absolute() || !Path::new(&path).is_file() {
            return Err(Error::Msg(format!("Choose the full path of the {name} program")));
        }
        clean.insert(name, path);
    }
    state.db.set_kv("tools", &serde_json::to_string(&clean).unwrap_or_default())
}
