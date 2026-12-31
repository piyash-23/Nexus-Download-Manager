use std::path::Path;

const GENERIC_STEMS: &[&str] = &[
    "index", "master", "playlist", "chunk", "segment", "video", "stream", "manifest",
];

pub fn sanitize_title(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();

    let collapsed = cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c| c == '.' || c == ' ')
        .to_string();

    if collapsed.is_empty() {
        "video".to_string()
    } else {
        collapsed.chars().take(140).collect()
    }
}

pub fn resolve_media_filename(
    preferred_title: Option<&str>,
    content_disposition_name: Option<&str>,
    source_url: &str,
    target_ext: &str, // e.g., "mp4" or "mkv"
) -> String {
    let ext = target_ext
        .trim()
        .trim_start_matches('.')
        .to_lowercase();
    let final_ext = if ext.is_empty() || ext == "m3u8" || ext == "mpd" {
        "mp4".to_string()
    } else {
        ext
    };

    // 1. Preferred title (yt-dlp / og:title / pageTitle)
    if let Some(title) = preferred_title {
       let stem = strip_manifest_suffixes(sanitize_title(title));
        if !stem.is_empty() && !is_generic_stem(&stem) {
            return format!("{stem}.{final_ext}");
        }
    }

    // 2. Content-Disposition filename
    if let Some(cd) = content_disposition_name {
        let p = Path::new(cd);
        if let Some(stem_os) = p.file_stem().and_then(|s| s.to_str()) {
            let stem = strip_manifest_suffixes(sanitize_title(stem_os));
            if !stem.is_empty() && !is_generic_stem(&stem) {
                return format!("{stem}.{final_ext}");
            }
        }
    }

    // 3. Fallback to URL stem if not generic
    let clean_url = source_url.split('?').next().unwrap_or(source_url);
    if let Some(stem_os) = Path::new(clean_url).file_stem().and_then(|s| s.to_str()) {
       let stem = strip_manifest_suffixes(sanitize_title(stem_os));
        if !stem.is_empty() && !is_generic_stem(&stem) {
            return format!("{stem}.{final_ext}");
        }
    }

    format!("video_download.{final_ext}")
}

fn strip_manifest_suffixes(mut name: String) -> String {
    loop {
        let lower = name.to_lowercase();
        let mut changed = false;
        for suffix in [
            ".mp4.m3u8", ".mkv.m3u8", ".ts.m3u8", ".m3u8",
            ".mp4.mpd", ".mkv.mpd", ".mpd",
            ".part", ".ytdl", ".temp", ".tmp",
            ".mp4", ".mkv", ".webm",
        ] {
            if lower.ends_with(suffix) {
                let new_len = name.len() - suffix.len();
                name.truncate(new_len);
                name = name.trim_end_matches(|c| c == '.' || c == ' ' || c == '_' || c == '-').to_string();
                changed = true;
                break;
            }
        }
        if !changed {
            break;
        }
    }
    name
}

fn is_generic_stem(stem: &str) -> bool {
    let s = stem.to_lowercase();
    GENERIC_STEMS.iter().any(|g| s == *g || s.starts_with(&format!("{g}_")) || s.starts_with(&format!("{g}-")))
}