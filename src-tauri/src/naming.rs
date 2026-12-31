use reqwest::Url;
use crate::{filename::is_generic, utils::paths};

const JUNK: [&str; 5] = [".m3u8", ".mpd", ".part", ".ytdl", ".tmp"];
const CONTAINERS: [&str; 7] = [".mp4", ".mkv", ".ts", ".webm", ".m4a", ".mp3", ".mov"];

fn strip_one<'a>(name: &'a str, list: &[&str]) -> Option<&'a str> {
    let lower = name.to_ascii_lowercase(); // same byte length, so slicing is safe
    list.iter().find(|s| lower.ends_with(*s)).map(|s| &name[..name.len() - s.len()])
}

/// Removes manifest and temp suffixes, including "x.mp4.m3u8" -> "x".
pub fn strip_manifest_suffixes(name: &str) -> String {
    let mut current = name.trim();
    let mut manifest = false;
    while let Some(rest) = strip_one(current, &JUNK) {
        current = rest;
        manifest = true;
    }
    if manifest {
        while let Some(rest) = strip_one(current, &CONTAINERS) {
            current = rest;
        }
    }
    current.to_string()
}

pub fn sanitize_title(title: &str) -> String {
    let words = title.split_whitespace().collect::<Vec<_>>().join(" ");
    paths::sanitize(&strip_manifest_suffixes(&words))
}

fn stem(candidate: &str) -> Option<String> {
    let clean = strip_manifest_suffixes(candidate);
    let bare = strip_one(&clean, &CONTAINERS).unwrap_or(&clean).trim();
    (!is_generic(bare)).then(|| sanitize_title(bare))
}

/// Priority: confirmed title, Content-Disposition, URL name, "video".
pub fn resolve_media_filename(preferred_title: Option<&str>, content_disposition_name: Option<&str>,
    source_url: &str, target_ext: &str) -> String {
    let from_url = Url::parse(source_url).ok().and_then(|u| {
        let last = u.path_segments()?.last()?;
        Some(percent_encoding::percent_decode_str(last).decode_utf8_lossy().into_owned())
    });
    let base = preferred_title.and_then(stem)
        .or_else(|| content_disposition_name.and_then(stem))
        .or_else(|| from_url.as_deref().and_then(stem))
        .unwrap_or_else(|| "video".to_string());
    format!("{base}.{target_ext}")
}

pub fn is_manifest_type(content_type: Option<&str>) -> bool {
    content_type.is_some_and(|t| t.contains("mpegurl") || t == "application/dash+xml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffixes_and_priority() {
        assert_eq!(strip_manifest_suffixes("Film.MP4.m3u8"), "Film");
        assert_eq!(strip_manifest_suffixes("a.mkv.m3u8.part"), "a");
        assert_eq!(strip_manifest_suffixes("Keep.mp4"), "Keep.mp4");
        let url = "https://c.test/hls/master.mp4.m3u8";
        assert_eq!(resolve_media_filename(Some("My Film"), None, url, "mp4"), "My Film.mp4");
        assert_eq!(resolve_media_filename(Some("index"), None, url, "mkv"), "video.mkv");
    }
}
