
use std::{
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    time::Duration,
};

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};

use crate::error::{Error, Result};

const YTDLP_MAC: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos";

const YTDLP_WIN: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";

const DENO_MAC: &str =
    "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-apple-darwin.zip";

const DENO_WIN: &str =
    "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip";

const FFMPEG_MAC: &str =
    "https://evermeet.cx/ffmpeg/ffmpeg-9.1.zip";

const FFPROBE_MAC: &str =
    "https://evermeet.cx/ffmpeg/ffprobe-9.1.zip";

const FFMPEG_WIN: &str =
    "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";

const MAX_DOWNLOAD_SIZE: usize = 180 * 1024 * 1024;

pub struct DependencyTools {
    pub ytdlp: PathBuf,
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub deno: PathBuf,
}

#[derive(Serialize, Clone)]
struct Progress {
    name: String,
    progress: u8,
}
fn progress(app: &AppHandle, name: &str, value: u8) {
    let _ = app.emit(
        "dependency-progress",
        Progress {
            name: name.to_string(),
            progress: value,
        },
    );
}

fn executable_names() -> (&'static str, &'static str, &'static str, &'static str) {
    if cfg!(windows) {
        ("yt-dlp.exe", "ffmpeg.exe", "ffprobe.exe", "deno.exe")
    } else {
        ("yt-dlp", "ffmpeg", "ffprobe", "deno")
    }
}

fn tools_directory(app: &AppHandle) -> Result<PathBuf> {
    let dir = app.path().app_data_dir()?.join("tools");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn get_installed_tools(app: &AppHandle) -> Result<DependencyTools> {
    let dir = tools_directory(app)?;

    let (yt, ff, fp, de) = executable_names();

    let tools = DependencyTools {
        ytdlp: dir.join(yt),
        ffmpeg: dir.join(ff),
        ffprobe: dir.join(fp),
        deno: dir.join(de),
    };

    for path in [
        &tools.ytdlp,
        &tools.ffmpeg,
        &tools.ffprobe,
        &tools.deno,
    ] {
        if !path.is_file() {
            return Err(Error::Msg(format!(
                "Missing dependency: {}",
                path.display()
            )));
        }
    }

    Ok(tools)
}

async fn download(url: &str) -> Result<Vec<u8>> {
    let client = reqwest::Client::builder()
        .user_agent("Nexus-Downloader/1.0")
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(300))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()?;

    let response = client
    .get(url)
    .send()
    .await
    .map_err(|e| {
        Error::Msg(format!(
            "Request failed for {url}: {e}"
        ))
    })?;

let status = response.status();

if !status.is_success() {
    let body = response.text().await.unwrap_or_default();

    return Err(Error::Msg(format!(
        "Download failed: HTTP {status}\nURL: {url}\nResponse: {}",
        body.chars().take(500).collect::<String>()
    )));
}

    let bytes = response.bytes().await?;

    if bytes.is_empty() {
        return Err(Error::Msg(format!(
            "Empty download from {url}"
        )));
    }

    if bytes.len() > MAX_DOWNLOAD_SIZE {
        return Err(Error::Msg(format!(
            "Download is unexpectedly large: {url}"
        )));
    }

    Ok(bytes.to_vec())
}

fn write_executable(path: &Path, data: &[u8]) -> Result<()> {
    fs::write(path, data)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        fs::set_permissions(
            path,
            fs::Permissions::from_mode(0o755),
        )?;
    }

    Ok(())
}

fn extract_zip_files(
    archive_data: &[u8],
    destination: &Path,
    wanted: &[&str],
) -> Result<()> {
    let reader = Cursor::new(archive_data);

    let mut archive = zip::ZipArchive::new(reader)
        .map_err(|e| Error::Msg(format!("Invalid ZIP archive: {e}")))?;

    let mut extracted = Vec::new();

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| Error::Msg(e.to_string()))?;

        if entry.is_dir() {
            continue;
        }

        let filename = entry
            .name()
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .to_string();

        if filename.is_empty() {
            continue;
        }

        let matched = wanted
            .iter()
            .find(|w| w.eq_ignore_ascii_case(&filename));
        let Some(&canonical_name) = matched else {
            continue;
        };

        let mut data = Vec::new();

        entry
            .read_to_end(&mut data)
            .map_err(|e| Error::Msg(e.to_string()))?;

        if data.is_empty() {
            return Err(Error::Msg(format!(
                "Empty executable in archive: {canonical_name}"
            )));
        }

        let target = destination.join(canonical_name);

        write_executable(&target, &data)?;

        extracted.push(canonical_name.to_string());
    }

    for name in wanted {
        if !extracted.iter().any(|item| item.eq_ignore_ascii_case(name)) {
            return Err(Error::Msg(format!(
                "Archive does not contain required file: {name}"
            )));
        }
    }

    Ok(())
}

fn verify_sha256(path: &Path, expected: &str) -> Result<()> {
    let data = fs::read(path)?;

    let hash = Sha256::digest(&data);

    let actual = format!("{hash:x}");

    if !actual.eq_ignore_ascii_case(expected.trim()) {
        return Err(Error::Msg(format!(
            "SHA-256 verification failed: {}",
            path.display()
        )));
    }

    Ok(())
}

fn platform_urls() -> Result<(&'static str, &'static str, &'static str, &'static str)> {
    if cfg!(target_arch = "x86_64") && cfg!(target_os = "macos") {
        return Ok((YTDLP_MAC, DENO_MAC, FFMPEG_MAC, FFPROBE_MAC));
    }

    if cfg!(target_arch = "x86_64") && cfg!(target_os = "windows") {
        return Ok((YTDLP_WIN, DENO_WIN, FFMPEG_WIN, FFMPEG_WIN));
    }

    Err(Error::Msg(
        "Nexus currently supports Intel macOS and Windows x64 only.".into(),
    ))
}

async fn install_all(app: &AppHandle) -> Result<DependencyTools> {
    let (yt_url, deno_url, ff_url, fp_url) = platform_urls()?;

    let root = app.path().app_data_dir()?;

    let stage = root.join("tools-staging");

    let final_dir = root.join("tools");

    fs::create_dir_all(&stage)?;
    fs::create_dir_all(&final_dir)?;

    let result = async {
        progress(app, "yt-dlp", 5);

        let yt = download(yt_url).await?;

        let (yt_name, ff_name, fp_name, deno_name) = executable_names();

        let yt_path = stage.join(yt_name);

        write_executable(&yt_path, &yt)?;

        progress(app, "Deno", 25);

        let deno_zip = download(deno_url).await?;

        extract_zip_files(
            &deno_zip,
            &stage,
            &[deno_name],
        )?;
        progress(app, "FFmpeg", 55);

        let ff_zip = download(ff_url).await?;

        if cfg!(windows) {
            extract_zip_files(
                &ff_zip,
                &stage,
                &["ffmpeg.exe", "ffprobe.exe"],
            )?;
        } else {
            extract_zip_files(
                &ff_zip,
                &stage,
                &["ffmpeg"],
            )?;

            let fp_zip = download(fp_url).await?;

            extract_zip_files(
                &fp_zip,
                &stage,
                &["ffprobe"],
            )?;
        }

        progress(app, "Checking executables", 80);

        for name in [yt_name, ff_name, fp_name, deno_name] {
            if !stage.join(name).is_file() {
                return Err(Error::Msg(format!(
                    "Installation file missing: {name}"
                )));
            }
        }

        progress(app, "Installing files", 90);

        for name in [yt_name, ff_name, fp_name, deno_name] {
            let source = stage.join(name);
            let target = final_dir.join(name);

            let temp_target = final_dir.join(format!("{name}.new"));

            fs::copy(&source, &temp_target)?;

            if target.exists() {
                fs::remove_file(&target)?;
            }

            fs::rename(&temp_target, &target)?;
        }

        progress(app, "Verifying installation", 95);

        let tools = get_installed_tools(app)?;

        Ok(tools)
    }
    .await;

    let _ = fs::remove_dir_all(&stage);

    match result {
        Ok(tools) => {
            progress(app, "Complete", 100);
            Ok(tools)
        }
        Err(error) => Err(error),
    }
}

pub async fn ensure_dependencies(
    app: &AppHandle,
) -> Result<DependencyTools> {
    if let Ok(tools) = get_installed_tools(app) {
        return Ok(tools);
    }

    install_all(app).await
}

pub async fn update_dependencies(
    app: &AppHandle,
) -> Result<()> {
    install_all(app).await?;
    Ok(())
}
