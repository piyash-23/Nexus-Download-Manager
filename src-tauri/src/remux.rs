//! Finishes a stream from its downloaded parts when yt-dlp's merge or remux fails.
use std::{fs, path::{Path, PathBuf}, process::Stdio};
use tauri::{AppHandle, Manager, State};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;
use crate::{db::Record, engine, error::{Error, Result}, naming, state::AppState};

const PARTS: [&str; 7] = ["mp4", "mkv", "ts", "webm", "m4a", "aac", "opus"];

fn parts(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name.ends_with(".part") || name.contains(".part-frag") || name.ends_with(".ytdl") {
            return Vec::new();
        }
        let media = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| PARTS.contains(&e.to_ascii_lowercase().as_str()));
        if media && !name.contains(".temp.") && !name.starts_with("nexus-remux") {
            found.push((entry.metadata().map(|m| m.len()).unwrap_or(0), path));
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().take(2).map(|(_, p)| p).collect()
}


async fn ffmpeg(program: &Path, inputs: &[PathBuf], codec: &[&str], output: &Path) -> std::result::Result<(), String> {
    let mut cmd = Command::new(program);
    cmd.args(["-y", "-nostdin", "-v", "error"]);
    for input in inputs {
        cmd.arg("-i").arg(input);
    }
    for i in 0..inputs.len() {
        cmd.args(["-map", &format!("{i}:v?"), "-map", &format!("{i}:a?")]);
    }
    cmd.args(codec).arg(output).stdin(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = cmd.output().await.map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stderr);
    Err(text.lines().last().unwrap_or("FFmpeg failed").chars().take(300).collect())
}

/// Stream copy first, then another container, then re-encode.
async fn salvage(program: &Path, temp: &Path, out: &Path, rec: &Record) -> Result<PathBuf> {
    let inputs = parts(temp);
    if inputs.is_empty() {
        return Err(Error::Msg("No finished parts to remux. Use Retry to download again".into()));
    }
    let attempts: &[(&str, &[&str])] = if rec.format.as_deref() == Some("mp3") {
        &[("mp3", &["-vn", "-c:a", "libmp3lame", "-q:a", "2"])]
    } else {
        &[
            ("mp4", &["-c", "copy", "-movflags", "+faststart"]),
            ("mkv", &["-c", "copy"]),
            ("mp4", &["-c:v", "libx264", "-preset", "veryfast", "-c:a", "aac", "-movflags", "+faststart"]),
        ]
    };
    let mut reason = String::new();
    for (ext, codec) in attempts {
        let work = temp.join(format!("nexus-remux.{ext}"));
        match ffmpeg(program, &inputs, codec, &work).await {
            Ok(()) => {
                let name = naming::resolve_media_filename(Some(&rec.name), None, &rec.url, ext);
                let base = name.trim_end_matches(&format!(".{ext}")).to_string();
                let dest = crate::utils::paths::reserve(out, &format!("{base}.{ext}"))?;
                if fs::rename(&work, &dest).is_err() {
                    fs::copy(&work, &dest)?;
                }
                return Ok(dest);
            }
            Err(e) => reason = e,
        }
        let _ = fs::remove_file(&work);
    }
    Err(Error::Msg(format!("Remux failed: {reason}")))
}

/// Called by the media engine when yt-dlp ends without a final file.
pub async fn recover(program: &Path, rec: &Record, temp: &Path, out: &Path,
    token: &CancellationToken, cause: Option<String>) -> Result<PathBuf> {
    let cause = cause.unwrap_or_else(|| "yt-dlp did not produce a file".into());
    if parts(temp).is_empty() {
        return Err(Error::Msg(cause));
    }
    let result = tokio::select! {
        _ = token.cancelled() => return Err(Error::Msg("Stopped".into())),
        r = salvage(program, temp, out, rec) => r,
    };
    result.map_err(|e| Error::Msg(format!("{e}. Downloader said: {cause}. Partial files were kept")))
}

/// Partial folder of a failed download, if it still exists.
#[tauri::command]
pub fn partial_info(state: State<AppState>, id: String) -> Result<Option<String>> {
    Ok(state.db.failure(&id)?.map(|f| f.partial).filter(|p| Path::new(p).is_dir()))
}

#[tauri::command]
pub fn open_partial(state: State<AppState>, id: String) -> Result<()> {
    let Some(path) = partial_info(state, id)? else { return Err(Error::Msg("Partial files are gone".into())) };
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|e| Error::Msg(e.to_string()))
}

/// Remuxes the kept parts without downloading again.
#[tauri::command]
pub async fn retry_remux(app: AppHandle, id: String) -> Result<()> {
    let state = app.state::<AppState>();
    let failure = state.db.failure(&id)?.ok_or_else(|| Error::Msg("Nothing to remux".into()))?;
    let (temp, out) = (failure.partial, failure.output);
    let program = crate::tools::resolve(&app).await?.ffmpeg;
    let token = CancellationToken::new();
    let mut rec = {
        let mut active = state.active.lock().unwrap();
        let rec = state.db.get(&id)?.filter(|r| r.status == "failed" && !active.contains_key(&id))
            .ok_or_else(|| Error::Msg("Download is not in a failed state".into()))?;
        active.insert(id.clone(), token.clone());
        rec
    };
    rec.status = "downloading".into();
    let saved = state.db.save(&rec);
    engine::emit(&app, &rec);
    let result = tokio::select! {
        _ = token.cancelled() => Err(Error::Msg("Stopped".into())),
        r = salvage(&program, Path::new(&temp), Path::new(&out), &rec) => r,
    };
    let mut active = state.active.lock().unwrap();
    active.remove(&id);
    saved?;
    if state.db.get(&id)?.is_none() {
        let _ = fs::remove_dir_all(&temp); // deleted meanwhile
        return Ok(());
    }
    match result {
        Ok(path) => {
            rec.name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            rec.size = fs::metadata(&path)?.len() as i64;
            rec.downloaded = rec.size;
            rec.path = path.to_string_lossy().into_owned();
            (rec.status, rec.error) = ("completed".into(), None);
            let _ = fs::remove_dir_all(&temp);
        }
        Err(e) => {
            state.db.set_failure(&id, &e.to_string(), &temp, &out, &failure.log)?;
            (rec.status, rec.error) = ("failed".into(), Some(e.to_string()));
        }
    }
    state.db.save(&rec)?;
    engine::emit(&app, &rec);
    drop(active);
    crate::queue::pump(&app);
    Ok(())
}
