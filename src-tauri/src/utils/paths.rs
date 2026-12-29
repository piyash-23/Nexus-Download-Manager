use std::{fs::OpenOptions, io::ErrorKind, path::{Path, PathBuf}};
use percent_encoding::percent_decode_str;
use reqwest::{header::{HeaderMap, CONTENT_DISPOSITION}, Url};

pub const CATEGORIES: [&str; 5] = ["Programs", "Video", "Music", "Documents", "Compressed"];

/// Content-Disposition, then URL basename, then an extension from Content-Type.
pub fn file_name(headers: &HeaderMap, url: &Url, content_type: Option<&str>) -> String {
    let raw = from_disposition(headers).unwrap_or_else(|| {
        // Path segments never include the query string.
        let last = url.path_segments().and_then(|s| s.last()).unwrap_or("");
        decode(last)
    });
    let name = sanitize(&raw);
    let Some(wanted) = content_type.and_then(extension_for) else { return name };
    let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, ""));
    let generic = ["php", "asp", "aspx", "jsp", "cgi", "bin"].contains(&ext.to_ascii_lowercase().as_str());
    let real = (1..=5).contains(&ext.len())
        && ext.chars().all(|c| c.is_ascii_alphanumeric())
        && ext.chars().any(|c| c.is_ascii_alphabetic());
    if real && !generic {
        return name;
    }
    let base = if generic { stem } else { &name };
    sanitize(&format!("{base}.{wanted}"))
}

fn decode(s: &str) -> String {
    percent_decode_str(s).decode_utf8_lossy().into_owned()
}

fn from_disposition(headers: &HeaderMap) -> Option<String> {
    let value = String::from_utf8_lossy(headers.get(CONTENT_DISPOSITION)?.as_bytes()).into_owned();
    let param = |key: &str| {
        value.split(';').find_map(|p| {
            let (k, v) = p.split_once('=')?;
            k.trim().eq_ignore_ascii_case(key).then(|| v.trim().trim_matches('"').to_string())
        })
    };
    // filename*=UTF-8''... takes precedence (RFC 6266).
    param("filename*")
        .and_then(|v| v.splitn(3, '\'').nth(2).map(decode))
        .or_else(|| param("filename"))
        .filter(|n| !n.is_empty())
}

fn extension_for(content_type: &str) -> Option<&'static str> {
    Some(match content_type {
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "video/x-matroska" => "mkv",
        "video/quicktime" => "mov",
        "video/x-msvideo" => "avi",
        "video/mp2t" => "ts",
        "audio/mpeg" => "mp3",
        "audio/mp4" => "m4a",
        "audio/ogg" => "ogg",
        "audio/flac" => "flac",
        "application/pdf" => "pdf",
        "application/zip" | "application/x-zip-compressed" => "zip",
        "application/x-7z-compressed" => "7z",
        "application/gzip" => "gz",
        "text/html" => "html",
        _ => return None,
    })
}

pub fn category(name: &str) -> Option<&'static str> {
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match ext.as_str() {
        "mp4" | "webm" | "mkv" | "mov" | "avi" | "ts" | "m4v" => "Video",
        "mp3" | "m4a" | "ogg" | "flac" | "wav" => "Music",
        "pdf" | "doc" | "docx" | "xlsx" | "pptx" | "txt" => "Documents",
        "zip" | "7z" | "rar" | "gz" | "xz" | "tar" => "Compressed",
        "exe" | "msi" | "dmg" | "pkg" | "iso" => "Programs",
        _ => return None,
    })
}

/// Returns a single safe path component.
pub fn sanitize(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect();
    let mut name = clean.trim_matches(|c| c == '.' || c == ' ').to_string();
    while name.len() > 180 {
        let cut = name.rfind('.').filter(|&i| i > 0 && name.len() - i < 20).unwrap_or(name.len());
        let (stem, ext) = name.split_at(cut);
        let mut stem = stem.to_string();
        stem.pop();
        name = stem + ext;
    }
    if name.is_empty() {
        return "download.bin".into();
    }
    let base = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let numbered = base.len() == 4
        && (base.starts_with("COM") || base.starts_with("LPT"))
        && base.ends_with(|c: char| c.is_ascii_digit());
    if numbered || ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str()) {
        name.insert(0, '_');
    }
    name
}

/// Atomically claims "name", "name (1)", ... so nothing is overwritten.
pub fn reserve(dir: &Path, name: &str) -> std::io::Result<PathBuf> {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    };
    for n in 0..10_000 {
        let path = dir.join(if n == 0 { name.to_string() } else { format!("{stem} ({n}){ext}") });
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}
