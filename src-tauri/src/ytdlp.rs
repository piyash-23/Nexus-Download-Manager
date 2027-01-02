//! Richer media inspection, batch queueing, subtitle/thumbnail options and yt-dlp updates.
use std::{collections::BTreeMap, time::Duration};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager, State};
use tokio::process::Command;
use crate::{db::Record, engine::{self, media, stream}, error::{Error, Result}, queue, state::AppState, utils::net};

const BATCH: usize = 100;

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MediaOptions {
    pub subtitles: Vec<String>,
    pub embed_thumbnail: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    format_id: String,
    label: String,
    filesize: Option<i64>,
}

#[derive(Serialize)]
pub struct Entry {
    url: String,
    title: String,
    duration: Option<f64>,
}

#[derive(Serialize, Default)]
pub struct Inspection {
    title: String,
    thumbnail: Option<String>,
    duration: Option<f64>,
    formats: Vec<Choice>,
    subtitles: Vec<String>,
    entries: Vec<Entry>,
}

fn choice(id: impl Into<String>, label: impl Into<String>, filesize: Option<i64>) -> Choice {
    Choice { format_id: id.into(), label: label.into(), filesize }
}

fn language(code: &str) -> bool {
    !code.is_empty() && code.len() <= 20 && code != "live_chat" && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

async fn inspect_hls(state: &AppState, url: &str) -> Result<Inspection> {
    let parsed = Url::parse(url).map_err(|e| Error::Msg(e.to_string()))?;
    net::validate(&parsed, true)?;
    let formats = match stream::load(&state.client, &parsed, &parsed).await? {
        stream::Playlist::Media { live: true, .. } => return Err(Error::Msg("Live streams are not supported".into())),
        stream::Playlist::Media { .. } => vec![choice("hls:best", "Original quality", None)],
        stream::Playlist::Master { variants, .. } => {
            let mut by_height = BTreeMap::new();
            for v in &variants {
                let label = match (v.height, v.fps) {
                    (0, _) => format!("{} kbit/s", v.bandwidth / 1000),
                    (h, f) if f > 30 => format!("{h}p{f}"),
                    (h, _) => format!("{h}p"),
                };
                let id = if v.height == 0 { "hls:best".to_string() } else { format!("hls:{}", v.height) };
                by_height.insert(v.height, choice(id, label, None));
            }
            by_height.into_values().rev().collect()
        }
    };
    let title = crate::filename::media_title(None, url);
    Ok(Inspection { title, formats, ..Default::default() })
}

fn formats(json: &Value) -> Vec<Choice> {
    let all = json["formats"].as_array().map(Vec::as_slice).unwrap_or_default();
    let size = |f: &Value| f["filesize"].as_f64().or_else(|| f["filesize_approx"].as_f64()).map(|n| n as i64);
    let audio = all.iter().filter(|f| f["vcodec"] == "none").filter_map(size).max().unwrap_or(0);
    let mut best: BTreeMap<(u64, bool), ((u8, bool, i64), Choice)> = BTreeMap::new();

    for f in all {
        let (Some(id), Some(height)) = (f["format_id"].as_str(), f["height"].as_u64()) else { continue };
        let id_lower = id.to_ascii_lowercase();
        if f["vcodec"] == "none"
            || f["ext"] == "mhtml"
            || id_lower.contains("_tpl_")
            || id_lower.contains("template")
            || id_lower.contains(".av1.")
            || id.contains('{')
            || id.contains('}')
        {
            continue;
        }

        let width = f["width"].as_u64().unwrap_or(0);
        let tier = media::tier(width, height).max(height);
        let fps = f["fps"].as_f64().unwrap_or(0.0).round() as u64;
        let vcodec = f["vcodec"].as_str().unwrap_or("");
        let codec_rank = if vcodec.starts_with("av01") || vcodec.starts_with("vp09") || vcodec.starts_with("vp9") {
            2
        } else if vcodec.starts_with("avc") || vcodec.starts_with("h264") {
            1
        } else {
            0
        };
        let score = (codec_rank, f["ext"] == "mp4", f["tbr"].as_f64().unwrap_or(0.0) as i64);
        let key = (tier, fps > 30);

        if best.get(&key).map_or(true, |(s, _)| score > *s) {
            let extra = if f["acodec"] == "none" { audio } else { 0 };
            let label = if fps > 30 { format!("{tier}p{fps}") } else { format!("{tier}p") };
            best.insert(key, (score, choice(id, label, size(f).map(|s| s + extra))));
        }
    }

    let mut list: Vec<Choice> = best.into_values().rev().map(|(_, c)| c).collect();
    if list.is_empty() {
        list.push(choice("best", "Best available", None));
    }
    list.push(choice("mp3", "Audio only (MP3)", None));
    list
}

#[tauri::command]
pub async fn inspect_media(app: AppHandle, url: String) -> Result<Option<Inspection>> {
    if !media::is_media_site(&url) {
        return Ok(None);
    }
    if stream::is_hls(&url) {
        return inspect_hls(&app.state::<AppState>(), &url).await.map(Some);
    }
    let tools = crate::tools::resolve(&app).await?;
    let mut cmd = media::command(&tools.ytdlp);
    cmd.arg("--ffmpeg-location").arg(tools.ffmpeg.parent().unwrap_or(&tools.ffmpeg))
        .arg("--js-runtimes").arg(format!("deno:{}", tools.deno.display()))
        .args(crate::request_context::ytdlp_args(&url))
        .args(["--flat-playlist", "-J", "--", &url]);
    let out = tokio::time::timeout(Duration::from_secs(90), cmd.output())
        .await
        .map_err(|_| Error::Msg("Timed out reading video details".into()))??;
    if !out.status.success() {
        let text = String::from_utf8_lossy(&out.stderr);
        let line = text.lines().rev().find(|l| l.starts_with("ERROR:")).unwrap_or("yt-dlp failed");
        return Err(Error::Msg(line.to_string()));
    }
    let json: Value = serde_json::from_slice(&out.stdout).map_err(|e| Error::Msg(e.to_string()))?;
    let title = crate::filename::media_title(json["title"].as_str(), &url);

    if json["_type"] == "playlist" {
        let entries: Vec<Entry> = json["entries"].as_array().into_iter().flatten()
            .filter_map(|e| {
                let link = e["url"].as_str().or_else(|| e["webpage_url"].as_str())?;
                media::is_media_site(link).then(|| Entry {
                    url: link.to_string(),
                    title: e["title"].as_str().unwrap_or("Video").to_string(),
                    duration: e["duration"].as_f64(),
                })
            })
            .take(500)
            .collect();
        if entries.is_empty() {
            return Err(Error::Msg("No videos found. Open the playlist or a channel's Videos tab".into()));
        }
        let formats = vec![choice("best", "Best", None), choice("h1080", "Up to 1080p", None),
            choice("h720", "Up to 720p", None), choice("h480", "Up to 480p", None),
            choice("mp3", "Audio only (MP3)", None)];
        return Ok(Some(Inspection { title, formats, subtitles: vec!["en".into(), "bn".into()], entries, ..Default::default() }));
    }

    let mut subtitles: Vec<String> = json["subtitles"].as_object().into_iter()
        .flat_map(|m| m.keys()).filter(|k| language(k)).cloned().collect();
    let spoken = json["language"].as_str().unwrap_or("en");
    for code in [spoken, "en"] {
        if json["automatic_captions"].get(code).is_some() && language(code) && !subtitles.iter().any(|s| s == code) {
            subtitles.push(code.to_string());
        }
    }
    Ok(Some(Inspection {
        title,
        thumbnail: json["thumbnail"].as_str().map(String::from),
        duration: json["duration"].as_f64(),
        formats: formats(&json),
        subtitles,
        entries: Vec::new(),
    }))
}

#[derive(Deserialize)]
pub struct Item {
    id: String,
    url: String,
    title: String,
    size: Option<i64>,
}

#[tauri::command]
pub fn queue_media(app: AppHandle, state: State<AppState>, items: Vec<Item>, format_id: String,
    options: MediaOptions, save_dir: Option<String>) -> Result<Vec<String>> {
    if items.is_empty() || items.len() > BATCH {
        return Err(Error::Msg(format!("Choose between 1 and {BATCH} videos")));
    }
    let hls = format_id.starts_with("hls:");
    let code = format_id.strip_prefix("hls:").unwrap_or(&format_id);
    if code.is_empty() || !code.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
        return Err(Error::Msg("Invalid format".into()));
    }
    if !options.subtitles.iter().all(|s| language(s)) {
        return Err(Error::Msg("Invalid subtitle language".into()));
    }
    let dir = save_dir.filter(|d| !d.is_empty());
    if let Some(d) = &dir {
        if !std::path::Path::new(d).is_absolute() {
            return Err(Error::Msg("Folder must be a full path".into()));
        }
        std::fs::create_dir_all(d)?;
    }
    let json = serde_json::to_string(&options).unwrap_or_default();
    let mut added = Vec::new();
    {
        let _guard = state.active.lock().unwrap();
        let mut known: Vec<String> = state.db.all()?.into_iter()
            .filter(|r| r.status != "completed").map(|r| r.url).collect();
        for item in items {
            uuid::Uuid::parse_str(&item.id).map_err(|_| Error::Msg("Invalid id".into()))?;
            let parsed = Url::parse(&item.url).map_err(|e| Error::Msg(e.to_string()))?;
            net::validate(&parsed, true)?;
            if !media::is_media_site(&item.url) || (hls && !stream::is_hls(&item.url)) {
                return Err(Error::Msg("Not a supported media address".into()));
            }
            if known.contains(&item.url) {
                continue;
            }
            known.push(item.url.clone());
            let category = if format_id == "mp3" { "Music" } else { "Video" };
            let rec = Record {
                id: item.id.clone(), url: item.url, name: item.title, dir: dir.clone(),
                format: Some(format_id.clone()), category: category.into(),
                size: item.size.unwrap_or(0), status: "queued".into(), ..Default::default()
            };
            state.db.set_media_options(&item.id, &json)?;
            state.db.save(&rec)?;
            engine::emit(&app, &rec);
            added.push(item.id);
        }
    }
    if added.is_empty() {
        return Err(Error::Msg("Already in your list".into()));
    }
    queue::pump(&app);
    Ok(added)
}

fn is_bad_format(format: &str) -> bool {
    let trimmed = format.trim();
    let lower = trimmed.to_ascii_lowercase();
    trimmed.is_empty()
        || lower == "best"
        || lower.contains("_tpl_")
        || lower.contains("template")
        || lower.contains(".av1.")
        || trimmed.contains('{')
        || trimmed.contains('}')
}

pub fn apply(state: &AppState, rec: &Record, cmd: &mut Command) -> Result<()> {
    let options: MediaOptions = state
        .db
        .media_options(&rec.id)?
        .as_deref()
        .and_then(|j| serde_json::from_str(j).ok())
        .unwrap_or_default();

    let format = rec.format.as_deref().unwrap_or("").trim();

    if format.starts_with("hls:") {
        return Ok(());
    }

    if format == "mp3" {
        cmd.args(["-x", "--audio-format", "mp3", "--audio-quality", "0"]);
    } else if is_bad_format(format) {
        cmd.args(["-f", "bv*+ba/b/best"]);
    } else if let Some(res) = format.strip_prefix('h').filter(|r| r.parse::<u32>().is_ok()) {
        cmd.args(["-f", "bv*+ba/b", "-S", &format!("res:{res}")]);
    } else {
        // Generic/non-YouTube সাইটে নির্দিষ্ট format ID ফেইল করলে fallback দেয়
        cmd.args(["-f", &format!("{format}/bv*+ba/b/best")]);
    }

    if format != "mp3" && !options.subtitles.is_empty() {
        cmd.args([
            "--write-subs",
            "--write-auto-subs",
            "--sub-langs",
            &options.subtitles.join(","),
            "--convert-subs",
            "srt",
            "--embed-subs",
        ]);
    }

    if options.embed_thumbnail {
        cmd.args(["--embed-thumbnail", "--convert-thumbnails", "jpg"]);
    }

    Ok(())
}


#[derive(Serialize)]
pub struct Update {
    current: String,
    latest: String,
    source: &'static str,
}

async fn run(path: &std::path::Path, arg: &str, seconds: u64) -> Result<String> {
    let mut cmd = media::command(path);
    cmd.arg(arg);
    let out = tokio::time::timeout(Duration::from_secs(seconds), cmd.output())
        .await
        .map_err(|_| Error::Msg("yt-dlp did not answer in time".into()))??;
    let text = String::from_utf8_lossy(if out.status.success() { &out.stdout } else { &out.stderr });
    let line = text.lines().last().unwrap_or("").to_string();
    if out.status.success() { Ok(line) } else { Err(Error::Msg(line)) }
}

#[tauri::command]
pub async fn check_ytdlp_update(app: AppHandle) -> Result<Update> {
    let (path, source) = crate::tools::locate(&app, "yt-dlp").ok_or_else(|| Error::Msg("yt-dlp was not found".into()))?;
    let current = run(&path, "--version", 20).await?;
    let client = app.state::<AppState>().client.clone();
    let body = client.get("https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest")
        .send().await?.error_for_status()?.bytes().await?;
    let json: Value = serde_json::from_slice(&body).map_err(|e| Error::Msg(e.to_string()))?;
    let latest = json["tag_name"].as_str().ok_or_else(|| Error::Msg("No release found".into()))?.to_string();
    Ok(Update { current, latest, source })
}

#[tauri::command]
pub async fn update_ytdlp(app: AppHandle) -> Result<String> {
    let (path, source) = crate::tools::locate(&app, "yt-dlp").ok_or_else(|| Error::Msg("yt-dlp was not found".into()))?;
    if source != "managed" {
        return Err(Error::Msg("Update this copy with the tool that installed it (winget or brew)".into()));
    }
    if !app.state::<AppState>().pids.lock().unwrap().is_empty() {
        return Err(Error::Msg("Wait for media downloads to finish first".into()));
    }
    run(&path, "-U", 180).await
}