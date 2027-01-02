use std::{collections::{BTreeMap, HashMap, VecDeque}, path::{Path, PathBuf}, process::Stdio, time::{Duration, Instant}};
use reqwest::Url;
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Manager, State};
use tokio::{io::{AsyncBufReadExt, AsyncRead, BufReader}, process::Command, sync::mpsc};
use tokio_util::sync::CancellationToken;
use super::emit;
use crate::{db::Record, error::{Error, Result}, queue, state::AppState, utils::net};

const SITES: [&str; 11] = ["youtube.com", "youtu.be", "facebook.com", "fb.watch", "instagram.com", "tiktok.com",
    "x.com", "twitter.com", "vimeo.com", "dailymotion.com", "twitch.tv"];
/// GUI apps on macOS do not inherit the shell PATH.
const EXTRA_PATHS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFormat {
    format_id: String,
    resolution: String,
    ext: String,
    filesize: Option<i64>,
    separate_audio: bool,
}

#[derive(Serialize)]
pub struct MediaInfo {
    title: String,
    thumbnail: Option<String>,
    duration: Option<f64>,
    formats: Vec<MediaFormat>,
}

pub fn is_media_site(url: &str) -> bool {
    let Ok(url) = Url::parse(url) else { return false };
    let host = url.host_str().unwrap_or("").trim_end_matches('.');
     let path = url.path().to_ascii_lowercase();
    matches!(url.scheme(), "http" | "https")
        && (path.ends_with(".m3u8") || path.ends_with(".mpd")
           || SITES.iter().any(|s| host == *s || host.ends_with(&format!(".{s}"))))
}
#[cfg(windows)]
fn winget_paths(paths: &mut Vec<PathBuf>) {
    let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
        return;
    };

    let links = local.join(r"Microsoft\WinGet\Links");
    if links.is_dir() {
        paths.push(links);
    }

    let pkg_root = local.join(r"Microsoft\WinGet\Packages");
    let Ok(entries) = std::fs::read_dir(pkg_root) else {
        return;
    };

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if !(name.starts_with("yt-dlp.") || name.contains("ffmpeg") || name.starts_with("denoland.deno")) {
            continue;
        }

        paths.push(entry.path());

        if let Ok(subs) = std::fs::read_dir(entry.path()) {
            for sub in subs.flatten() {
                if sub.path().is_dir() {
                    paths.push(sub.path());
                    let bin = sub.path().join("bin");
                    if bin.is_dir() {
                        paths.push(bin);
                    }
                }
            }
        }
    }
}

fn search_paths() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    paths.extend(EXTRA_PATHS.map(PathBuf::from));
    #[cfg(windows)]
    winget_paths(&mut paths);
    // Bundled sidecars sit beside the app and win over system installs.
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        paths.insert(0, dir);
    }
    paths
}

pub fn find(name: &str) -> Result<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    search_paths().into_iter().map(|d| d.join(&file)).find(|p| p.is_file()).ok_or_else(|| {
        let hint = if cfg!(windows) {
            "winget install yt-dlp.yt-dlp Gyan.FFmpeg DenoLand.Deno"
        } else {
            "brew install yt-dlp ffmpeg deno"
        };
        Error::Msg(format!("{name} is not installed. Run: {hint} and restart the app"))
    })
}

pub(crate) fn command(program: &Path) -> Command {
    let mut c = Command::new(program);
    if let Ok(path) = std::env::join_paths(search_paths()) {
        c.env("PATH", path);
    }
    c.args(["--ignore-config", "--no-playlist", "--encoding", "utf-8"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000); // no console window
    #[cfg(unix)]
    c.process_group(0);
    c
}

/// yt-dlp starts child processes, so the whole tree has to be killed.
pub fn kill_tree(pid: u32) {
    #[cfg(windows)]
    let mut c = {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("taskkill");
        c.args(["/T", "/F", "/PID", &pid.to_string()]).creation_flags(0x0800_0000);
        c
    };
    #[cfg(unix)]
    let mut c = {
        let mut c = std::process::Command::new("/bin/kill");
        c.args(["-KILL", "--", &format!("-{pid}")]);
        c
    };
    let _ = c.status();
}

fn size_of(f: &Value) -> Option<i64> {
    f["filesize"].as_f64().or_else(|| f["filesize_approx"].as_f64()).map(|n| n as i64)
}

/// Standard label, also right for widescreen (1920x800) and vertical video.
pub(crate) fn tier(width: u64, height: u64) -> u64 {
    let short = if width > 0 { width.min(height) } else { height };
    let quality = short.max(width.max(height) * 9 / 16);
    [144, 240, 360, 480, 720, 1080, 1440, 2160, 4320]
        .into_iter()
        .find(|t| quality * 10 <= t * 11)
        .unwrap_or(4320)
}

#[tauri::command]
pub async fn fetch_media_info(
    app: AppHandle,
    url: String,
) -> Result<Option<MediaInfo>> {
    if !is_media_site(&url) {
        return Ok(None);
    }

    let tools = crate::tools::resolve(&app).await?;
    let mut cmd = command(&tools.ytdlp);
    cmd.arg("--ffmpeg-location").arg(tools.ffmpeg.parent().unwrap_or(&tools.ffmpeg))
        .arg("--js-runtimes").arg(format!("deno:{}", tools.deno.display()))
        .args(crate::request_context::ytdlp_args(&url))
        .args(["-J", "--", &url]);
    let out = tokio::time::timeout(Duration::from_secs(60), cmd.output())
        .await
        .map_err(|_| Error::Msg("Timed out reading video details".into()))??;
    if !out.status.success() {
        let text = String::from_utf8_lossy(&out.stderr);
        let line = text.lines().rev().find(|l| l.starts_with("ERROR:")).unwrap_or("yt-dlp failed");
        return Err(Error::Msg(line.to_string()));
    }
    let json: Value = serde_json::from_slice(&out.stdout).map_err(|e| Error::Msg(e.to_string()))?;
    if json["_type"] == "playlist" {
        return Err(Error::Msg("Paste the link of a single video".into()));
    }

    let all = json["formats"].as_array().cloned().unwrap_or_default();
    let audio_size = all.iter().filter(|f| f["vcodec"] == "none").filter_map(size_of).max().unwrap_or(0);
    let duration = json["duration"].as_f64().unwrap_or(0.0);
    let mut by_height = BTreeMap::new();
    for f in &all {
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
        let tier = tier(f["width"].as_u64().unwrap_or(0), height);
        // Prefer H.264 MP4 for playback everywhere, then bitrate.
        let tbr = f["tbr"].as_f64().unwrap_or(0.0);
        let score = (f["vcodec"].as_str().is_some_and(|c| c.starts_with("avc")), f["ext"] == "mp4", tbr as i64);
        if by_height.get(&tier).map_or(true, |(best, _)| score > *best) {
            let size = size_of(f).or_else(|| (tbr * duration > 0.0).then(|| (tbr * duration * 125.0) as i64));
            let extra = if f["acodec"] == "none" { audio_size } else { 0 };
            by_height.insert(tier, (score, MediaFormat {
                format_id: id.into(), resolution: format!("{tier}p"), ext: "mp4".into(),
                filesize: size.map(|s| s + extra),
                separate_audio: f["acodec"] == "none",
            }));
        }
    }
    let mut formats: Vec<MediaFormat> = by_height.into_values().rev().map(|(_, f)| f).collect();
    if formats.is_empty() {
        formats.push(MediaFormat { format_id: "best".into(), resolution: "Best".into(), ext: "mp4".into(), filesize: None , separate_audio: false, });
    }
    formats.push(MediaFormat { format_id: "mp3".into(), resolution: "Audio Only".into(), ext: "mp3".into(), filesize: None , separate_audio: false,});

    Ok(Some(MediaInfo {
      title: crate::filename::media_title(json["title"].as_str(), &url),
        thumbnail: json["thumbnail"].as_str().map(String::from),
        duration: json["duration"].as_f64(),
        formats,
    }))
}

/// Adds a media download to the shared queue.
#[tauri::command]
pub fn start_media_download(app: AppHandle, state: State<AppState>, id: String, url: String, format_id: String,
    save_dir: Option<String>, title: String, size: Option<i64>) -> Result<()> {
    uuid::Uuid::parse_str(&id).map_err(|_| Error::Msg("Invalid id".into()))?;
    let parsed = Url::parse(&url).map_err(|e| Error::Msg(e.to_string()))?;
    net::validate(&parsed, true)?;
    if !is_media_site(&url) {
        return Err(Error::Msg("Not a supported media site".into()));
    }
    if format_id.is_empty() || !format_id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
        return Err(Error::Msg("Invalid format".into()));
    }
    let dir = save_dir.filter(|d| !d.is_empty());
    if let Some(d) = &dir {
        if !Path::new(d).is_absolute() {
            return Err(Error::Msg("Folder must be a full path".into()));
        }
        std::fs::create_dir_all(d)?;
    }
    {
        let _guard = state.active.lock().unwrap();
        if state.db.all()?.iter().any(|r| r.url == url && r.status != "completed") {
            return Err(Error::Msg("This URL is already in your list".into()));
        }
        let category = if format_id == "mp3" { "Music" } else { "Video" };
        let rec = Record {
            id, url, name: title, dir, format: Some(format_id), category: category.into(),
            size: size.unwrap_or(0), status: "queued".into(), ..Default::default()
        };
        state.db.save(&rec)?;
        emit(&app, &rec);
    }
    queue::pump(&app);
    Ok(())
}

/// Intermediate files for one download, so cancel can remove them all.
pub fn temp_dir(state: &AppState, rec: &Record) -> PathBuf {
    rec.dir.as_ref().map_or_else(|| state.root.clone(), PathBuf::from).join(format!("{}.nxmedia", rec.id))
}

fn forward(source: impl AsyncRead + Unpin + Send + 'static, tx: mpsc::Sender<String>) {
    tauri::async_runtime::spawn(async move {
        let mut reader = BufReader::new(source);
        let mut line = Vec::new();
        while matches!(reader.read_until(b'\n', &mut line).await, Ok(n) if n > 0) {
            if tx.send(String::from_utf8_lossy(&line).trim().to_string()).await.is_err() {
                break;
            }
            line.clear();
        }
    });
}

const LOG_LINES: usize = 200;

fn keep(log: &mut VecDeque<String>, line: String) {
    if log.len() >= LOG_LINES {
        log.pop_front();
    }
    log.push_back(line);
}

/// Removes URL queries and credentials, which can carry tokens.
fn redact(line: &str) -> String {
    line.split(' ')
        .map(|word| {
            let Some((head, rest)) = word.split_once("://") else { return word.to_string() };
            let rest = rest.split(['?', '#']).next().unwrap_or("");
            let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
            format!("{head}://{}{path}", host.rsplit('@').next().unwrap_or(""))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Same contract as the HTTP engine: Ok(true) completed, Ok(false) stopped.
pub async fn run(app: &AppHandle, rec: &mut Record, token: &CancellationToken) -> Result<bool> {
    let state = app.state::<AppState>();
    let tools = crate::tools::resolve(app).await?;

let ytdlp = tools.ytdlp;
let ffmpeg = tools.ffmpeg;
let deno = tools.deno;
    let format = rec.format.clone().unwrap_or_default();
    let out = crate::extras::folder(&state, rec);
    let prefs = crate::extras::load(&state.db);
    let temp = temp_dir(&state, rec);
    std::fs::create_dir_all(&out)?;
    crate::limits::check_space(&out, rec.size)?;

    let mut cmd = command(&ytdlp);
    cmd.arg("--js-runtimes")
    .arg(format!("deno:{}", deno.display()));
    cmd.args(["--newline", "--progress", "--no-simulate", "--windows-filenames",
        "--progress-template", "download:NX|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(info.format_id)s",
        "--print", "after_move:NXFILE|%(filepath)s"]);
    let ffmpeg_dir = ffmpeg.parent().unwrap_or(&ffmpeg);
    cmd.arg("--ffmpeg-location").arg(ffmpeg_dir).arg("-P").arg(&out)
        .arg("-P").arg(format!("temp:{}", temp.display()));
    let own = state.db.options(&rec.id)?.limit_kbps;
    // The lower of the global and per-download limits; 0 means none.
    if let Some(limit) = [prefs.speed_limit_kbps, own].into_iter().filter(|l| *l > 0).min() {
        cmd.arg("--limit-rate").arg(format!("{limit}K"));
    }
    if !prefs.proxy.trim().is_empty() {
        cmd.arg("--proxy").arg(prefs.proxy.trim());
    }
    if format == "mp3" {
        cmd.args(["-f", "bestaudio/best", "-x", "--audio-format", "mp3"]);
    } else {
        let lower = format.to_ascii_lowercase();
        let is_bad = format.is_empty()
            || lower == "best"
            || lower.contains("_tpl_")
            || lower.contains("template")
            || lower.contains(".av1.")
            || format.contains('{')
            || format.contains('}');

        let selector = if is_bad {
            "bv*+ba/b/best".to_string()
        } else if let Some(res) = format.strip_prefix('h').filter(|r| r.parse::<u32>().is_ok()) {
            cmd.args(["-S", &format!("res:{res}")]);
            "bv*+ba/b/best".to_string()
        } else {
            format!("{format}+bestaudio[ext=m4a]/{format}+bestaudio/{format}/bv*+ba/b/best")
        };
        cmd.args(["-f", &selector, "--merge-output-format", "mp4", "--remux-video", "mp4"]);
    }
    let out_tmpl = crate::filename::template(&rec.name, &out, if format == "mp3" { "mp3" } else { "mp4" });
    cmd.args(crate::request_context::ytdlp_args(&rec.url))
        .args(["-o", &out_tmpl])
        .arg("--").arg(&rec.url);

    let mut child = cmd.spawn()?;
    let pid = child.id().unwrap_or(0);
    state.pids.lock().unwrap().insert(pid);
    let (tx, mut rx) = mpsc::channel(64);
    if let Some(s) = child.stdout.take() {
        forward(s, tx.clone());
    }
    if let Some(s) = child.stderr.take() {
        forward(s, tx.clone());
    }
    drop(tx);

    let estimate = rec.size;
    let mut streams: HashMap<String, (i64, i64)> = HashMap::new();
    let (mut file, mut error, mut last) = (None, None, Instant::now());
    let mut log = VecDeque::with_capacity(LOG_LINES);
    rec.connections = 1;
    loop {
        let line = tokio::select! {
            _ = token.cancelled() => {
                if pid > 0 {
                    kill_tree(pid);
                }
                break;
            }
            line = rx.recv() => match line { Some(l) => l, None => break },
        };
        if let Some(path) = line.strip_prefix("NXFILE|") {
            file = Some(PathBuf::from(path));
        } else if line.starts_with("ERROR:") {
            let line = redact(&line);
            keep(&mut log, line.clone());
            error = Some(line);
        } else if let Some(data) = line.strip_prefix("NX|") {
            let p: Vec<&str> = data.split('|').collect();
            if p.len() != 5 {
                continue;
            }
            let num = |s: &str| s.parse::<f64>().ok().map(|n| n as i64);
            let done = num(p[0]).unwrap_or(0);
            let total = num(p[1]).or_else(|| num(p[2])).unwrap_or(0);
            streams.insert(p[4].to_string(), (done, total));
            if last.elapsed() < Duration::from_millis(500) {
                continue;
            }
            last = Instant::now();
            rec.downloaded = streams.values().map(|s| s.0).sum();
            rec.size = estimate.max(streams.values().map(|s| s.1).sum());
            rec.speed = num(p[3]).unwrap_or(0);
            let _guard = state.active.lock().unwrap();
            if !token.is_cancelled() {
                let _ = state.db.save(rec);
                emit(app, rec);
            }
        } else if !line.is_empty() {
            keep(&mut log, redact(&line));
        }
    }
    let status = child.wait().await?;
    state.pids.lock().unwrap().remove(&pid);
    if token.is_cancelled() {
        return Ok(false);
    }
    let path = match file.filter(|p| status.success() && p.is_file()) {
        Some(path) => path,
        // yt-dlp failed: finish from the downloaded parts if they are complete.
        None => match crate::remux::recover(&ffmpeg, rec, &temp, &out, token, error).await {
            Ok(path) => path,
            Err(_) if token.is_cancelled() => return Ok(false),
            Err(e) => {
                let log: Vec<String> = log.into_iter().collect();
                state.db.set_failure(&rec.id, &e.to_string(), &temp.to_string_lossy(),
                    &out.to_string_lossy(), &log.join("\n"))?;
                return Err(e);
            }
        },
    };
    rec.name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    rec.size = std::fs::metadata(&path)?.len() as i64;
    rec.downloaded = rec.size;
    rec.path = path.to_string_lossy().into_owned();
    let _ = std::fs::remove_dir_all(&temp);
    Ok(true)
}