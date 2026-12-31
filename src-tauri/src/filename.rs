//! Deterministic names. Content-Disposition is handled first by paths::file_name.
use reqwest::Url;
use crate::{request_context, utils::paths};

const GENERIC: [&str; 21] = ["video", "videos", "stream", "playlist", "chunk", "index", "master", "manifest",
    "download", "file", "media", "movie", "audio", "play", "source", "output", "videoplayback", "get",
    "watch", "player", "video player"];
const MEDIA: [&str; 8] = ["mp4", "mkv", "webm", "mov", "avi", "m4v", "mp3", "m4a"];

/// Generic words, plain numbers and hashes carry no meaning.
pub fn is_generic(stem: &str) -> bool {
    let s = stem.trim().to_lowercase();
    let word = s.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-' || c == '_');
    let ascii_token = s.len() >= 16 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let hashed = ascii_token
        && (s.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
            || (s.len() >= 24 && s.chars().filter(char::is_ascii_digit).count() >= 4));
    s.is_empty() || word.is_empty() || GENERIC.contains(&word) || hashed
}

fn url_name(url: &Url) -> (String, String) {
    let last = url.path_segments().and_then(|s| s.last()).unwrap_or("");
    let name = percent_encoding::percent_decode_str(last).decode_utf8_lossy().into_owned();
    match name.rsplit_once('.') {
        Some((stem, ext)) if (1..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric()) => {
            (stem.to_string(), ext.to_ascii_lowercase())
        }
        _ => (name, String::new()),
    }
}

/// Page title before the URL stem for media; other files keep a meaningful URL name.
pub fn fallback(url: &Url) -> String {
    let (stem, ext) = url_name(url);
    let title = request_context::title(url).filter(|t| !is_generic(t));
    let prefer_title = MEDIA.contains(&ext.as_str()) || is_generic(&stem);
    let base = match title {
        Some(t) if prefer_title => t,
        _ if !is_generic(&stem) => stem,
        _ => "download".into(),
    };
    let real = !ext.is_empty() && !["php", "asp", "aspx", "jsp", "cgi"].contains(&ext.as_str());
    paths::sanitize(&if real { format!("{base}.{ext}") } else { base })
}

/// yt-dlp's title, unless it is just the manifest or file name.
pub fn media_title(found: Option<&str>, url: &str) -> String {
    let parsed = Url::parse(url).ok();
    // For a bare manifest, yt-dlp's title is only the file name, so the page title wins.
    let stream = parsed.as_ref().is_some_and(|u| {
        let path = u.path().to_ascii_lowercase();
        path.ends_with(".m3u8") || path.ends_with(".mpd")
    });
    let found = found.filter(|t| !stream || parsed.as_ref().and_then(request_context::title).is_none() && !t.is_empty());
    match found.filter(|t| !is_generic(t)) {
        Some(t) => t.to_string(),
        None => parsed.as_ref().and_then(request_context::title).filter(|t| !is_generic(t))
            .or_else(|| parsed.as_ref().map(|u| url_name(u).0).filter(|s| !is_generic(s)))
            .unwrap_or_else(|| "video".into()),
    }
}

/// Output template from the confirmed title, which is also what SQLite holds.
/// Numbered if taken, because yt-dlp would otherwise skip an existing file.
pub fn template(title: &str, dir: &std::path::Path, ext: &str) -> String {
    let base = crate::naming::sanitize_title(title);
    let name = (0..1000)
        .map(|n| if n == 0 { base.clone() } else { format!("{base} ({n})") })
        .find(|name| !dir.join(format!("{name}.{ext}")).exists())
        .unwrap_or(base.clone());
    format!("{}.%(ext)s", name.replace('%', "%%"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_and_meaningful_names() {
        for s in ["index", "video_2", "12345", "9f86d081884c7d659a2feaa0c55ad015", ""] {
            assert!(is_generic(s), "{s}");
        }
        for s in ["ubuntu-24.04-desktop", "বাংলা নাটক", "My Holiday"] {
            assert!(!is_generic(s), "{s}");
        }
    }

    #[test]
    fn url_fallback() {
        let url = |u| Url::parse(u).unwrap();
        assert_eq!(fallback(&url("http://172.16.0.1/m/My%20Film.mkv?t=1#x")), "My Film.mkv");
        assert_eq!(fallback(&url("https://example.com/v/index.mp4")), "download.mp4");
    }
}
