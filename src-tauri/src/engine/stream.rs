//! Native HLS downloader: parallel segments, per-segment resume and retry, AES-128.
//! DASH and site pages stay with yt-dlp. DRM (SAMPLE-AES, key formats) is refused.

use std::{collections::HashMap, path::{Path, PathBuf}, time::{Duration, Instant}};
use aes::Aes128;
use cbc::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
use futures_util::{stream, StreamExt};
use reqwest::{header::RANGE, Client, Url};
use tauri::{AppHandle, Manager};
use tokio::{fs, io::AsyncWriteExt};
use tokio_util::sync::CancellationToken;
use super::{emit, media, probe::check};
use crate::{db::Record, error::{Error, Result}, state::AppState, utils::net};

const PARALLEL: usize = 6;
const RETRIES: u32 = 3;
const MAX_SEGMENTS: usize = 20_000;

pub struct Variant {
    pub url: Url,
    pub height: u64,
    pub fps: u64,
    pub bandwidth: u64,
    audio: Option<String>,
}

#[derive(Clone)]
pub struct Piece {
    url: Url,
    key: Option<(Url, [u8; 16])>,
    /// Start and length for EXT-X-BYTERANGE.
    range: Option<(u64, u64)>,
    init: bool,
}

pub enum Playlist {
    Master { variants: Vec<Variant>, audio: Vec<(String, Url, bool)> },
    Media { pieces: Vec<Piece>, seconds: f64, live: bool },
}

pub fn is_hls(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| u.path().to_ascii_lowercase().ends_with(".m3u8"))
}

/// KEY=value pairs; quoted values may contain commas.
fn attributes(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut rest = text;
    while let Some((key, after)) = rest.split_once('=') {
        let (value, next) = match after.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
            None => after.split_at(after.find(',').unwrap_or(after.len())),
        };
        map.insert(key.trim().to_string(), value.to_string());
        rest = next.trim_start_matches(',');
    }
    map
}

fn join(base: &Url, reference: &str) -> Result<Url> {
    let url = base.join(reference.trim()).map_err(|_| Error::Msg("Bad address in playlist".into()))?;
    net::validate(&url, true)?;
    Ok(url)
}

pub fn parse(text: &str, base: &Url) -> Result<Playlist> {
    if !text.trim_start_matches('\u{feff}').starts_with("#EXTM3U") {
        return Err(Error::Msg("This is not an HLS playlist".into()));
    }
    let (mut variants, mut audio, mut pieces) = (Vec::new(), Vec::new(), Vec::new());
    let mut pending: Option<HashMap<String, String>> = None;
    let mut key: Option<(Url, Option<[u8; 16]>)> = None;
    let mut range: Option<(u64, Option<u64>)> = None;
    let (mut sequence, mut next_offset, mut seconds, mut ended) = (0u64, 0u64, 0.0, false);
    let iv_of = |fixed: Option<[u8; 16]>, sequence: u64| fixed.unwrap_or_else(|| u128::from(sequence).to_be_bytes());
    let byterange = |v: &str| -> Option<(u64, Option<u64>)> {
        let (length, offset) = v.split_once('@').map_or((v, None), |(l, o)| (l, o.parse().ok()));
        Some((length.trim().parse().ok()?, offset))
    };

    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(v) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            pending = Some(attributes(v));
        } else if let Some(v) = line.strip_prefix("#EXT-X-MEDIA:") {
            let a = attributes(v);
            if a.get("TYPE").is_some_and(|t| t == "AUDIO") {
                if let (Some(group), Some(uri)) = (a.get("GROUP-ID"), a.get("URI")) {
                    audio.push((group.clone(), join(base, uri)?, a.get("DEFAULT").is_some_and(|d| d == "YES")));
                }
            }
        } else if let Some(v) = line.strip_prefix("#EXT-X-KEY:") {
            let a = attributes(v);
            let method = a.get("METHOD").map(String::as_str).unwrap_or("NONE");
            if method == "NONE" {
                key = None;
                continue;
            }
            if method != "AES-128" || a.get("KEYFORMAT").is_some_and(|f| f != "identity") {
                return Err(Error::Msg("This stream is DRM protected and is not supported".into()));
            }
            let uri = a.get("URI").ok_or_else(|| Error::Msg("Playlist key has no address".into()))?;
            let iv = a.get("IV")
                .and_then(|v| u128::from_str_radix(v.trim_start_matches("0x").trim_start_matches("0X"), 16).ok())
                .map(u128::to_be_bytes);
            key = Some((join(base, uri)?, iv));
        } else if let Some(v) = line.strip_prefix("#EXT-X-MAP:") {
            let a = attributes(v);
            let uri = a.get("URI").ok_or_else(|| Error::Msg("Playlist map has no address".into()))?;
            pieces.push(Piece {
                url: join(base, uri)?,
                key: key.as_ref().map(|(u, iv)| (u.clone(), iv_of(*iv, sequence))),
                range: a.get("BYTERANGE").and_then(|v| byterange(v)).map(|(l, o)| (o.unwrap_or(0), l)),
                init: true,
            });
        } else if let Some(v) = line.strip_prefix("#EXT-X-BYTERANGE:") {
            range = byterange(v);
        } else if let Some(v) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            sequence = v.parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("#EXTINF:") {
            seconds += v.split(',').next().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
        } else if line == "#EXT-X-ENDLIST" {
            ended = true;
        } else if line.starts_with('#') {
            continue;
        } else if let Some(a) = pending.take() {
            let number = |k: &str| a.get(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0) as u64;
            variants.push(Variant {
                url: join(base, line)?,
                height: a.get("RESOLUTION").and_then(|r| r.split_once('x'))
                    .and_then(|(w, h)| Some(w.parse::<u64>().ok()?.min(h.parse().ok()?))).unwrap_or(0),
                fps: number("FRAME-RATE"),
                bandwidth: number("BANDWIDTH"),
                audio: a.get("AUDIO").cloned(),
            });
        } else {
            let piece_range = range.take().map(|(length, offset)| {
                let start = offset.unwrap_or(next_offset);
                next_offset = start + length;
                (start, length)
            });
            pieces.push(Piece {
                url: join(base, line)?,
                key: key.as_ref().map(|(u, iv)| (u.clone(), iv_of(*iv, sequence))),
                range: piece_range,
                init: false,
            });
            sequence += 1;
            if pieces.len() > MAX_SEGMENTS {
                return Err(Error::Msg("Playlist is too long".into()));
            }
        }
    }
    Ok(if variants.is_empty() {
        Playlist::Media { pieces, seconds, live: !ended }
    } else {
        variants.sort_by_key(|v| (v.height, v.fps, v.bandwidth));
        Playlist::Master { variants, audio }
    })
}

/// Referer and User-Agent follow to other hosts; secrets only stay on the playlist's host.
fn request(client: &Client, origin: &Url, url: &Url) -> reqwest::RequestBuilder {
    let builder = client.get(url.clone());
    if url.host_str() == origin.host_str() && url.scheme() == origin.scheme() {
        crate::request_context::apply(origin, builder)
    } else {
        crate::request_context::apply_public(origin, builder)
    }
}

pub async fn load(client: &Client, origin: &Url, url: &Url) -> Result<Playlist> {
    let response = request(client, origin, url).send().await?;
    check(&response)?;
    let base = response.url().clone();
    parse(&response.text().await?, &base)
}

struct Job {
    piece: Piece,
    file: PathBuf,
}

async fn attempt(client: &Client, origin: &Url, job: &Job, keys: &HashMap<Url, Vec<u8>>, part: &Path) -> Result<u64> {
    let mut builder = request(client, origin, &job.piece.url);
    if let Some((start, length)) = job.piece.range {
        builder = builder.header(RANGE, format!("bytes={start}-{}", start + length.saturating_sub(1)));
    }
    let response = builder.send().await?;
    check(&response)?;
    if job.piece.range.is_some() && response.status().as_u16() != 206 {
        return Err(Error::Msg("Server ignored the byte range".into()));
    }

    let mut body = response.bytes_stream();
    let mut data = Vec::new();
    while let Some(chunk) = body.next().await {
        let chunk = chunk?;
        data.extend_from_slice(&chunk);
        crate::extras::throttle(chunk.len()).await;
        crate::limits::throttle(part, chunk.len()).await;
    }
    if let Some((key_url, iv)) = &job.piece.key {
        let key = keys.get(key_url).ok_or_else(|| Error::Msg("Missing stream key".into()))?;
        let length = cbc::Decryptor::<Aes128>::new_from_slices(key, iv)
            .map_err(|_| Error::Msg("Bad stream key".into()))?
            .decrypt_padded_mut::<Pkcs7>(&mut data)
            .map_err(|_| Error::Msg("Segment could not be decrypted".into()))?
            .len();
        data.truncate(length);
    }
    let temp = job.file.with_extension("tmp");
    fs::write(&temp, &data).await?;
    fs::rename(&temp, &job.file).await?;
    Ok(data.len() as u64)
}

async fn segment(client: &Client, origin: &Url, job: Job, keys: &HashMap<Url, Vec<u8>>, part: &Path) -> Result<u64> {
    if let Ok(meta) = fs::metadata(&job.file).await {
        return Ok(meta.len());
    }
    let mut tries = 0;
    loop {
        match attempt(client, origin, &job, keys, part).await {
            Err(e) if e.retryable() && tries < RETRIES => {
                tries += 1;
                tokio::time::sleep(Duration::from_secs(1 << (tries - 1))).await;
            }
            other => return other,
        }
    }
}

fn pick(variants: &[Variant], format: &str) -> usize {
    let wanted: u64 = format.trim_start_matches("hls:").parse().unwrap_or(u64::MAX);
    variants.iter().rposition(|v| v.height <= wanted).unwrap_or(0)
}

async fn fetch(app: &AppHandle, state: &AppState, rec: &mut Record, temp: &Path, token: &CancellationToken) -> Result<()> {
    let client = state.client.clone();
    let origin = Url::parse(&rec.url).map_err(|e| Error::Msg(e.to_string()))?;
    let format = rec.format.clone().unwrap_or_default();
    let mut bandwidth = 0;
    let tracks: Vec<(&str, Url)> = match load(&client, &origin, &origin).await? {
        Playlist::Media { .. } => vec![("video", origin.clone())],
        Playlist::Master { variants, audio } => {
            let chosen = &variants[pick(&variants, &format)];
            bandwidth = chosen.bandwidth;
            let mut list = vec![("video", chosen.url.clone())];
            let group: Vec<_> = audio.iter().filter(|a| Some(&a.0) == chosen.audio.as_ref()).collect();
            if let Some(a) = group.iter().find(|a| a.2).or(group.first()) {
                list.push(("audio", a.1.clone()));
            }
            list
        }
    };

    let part = state.part(&rec.id, rec.dir.as_deref());
    let mut keys = HashMap::new();
    let mut jobs = Vec::new();
    let mut joined = Vec::new();
    for (track, url) in tracks {
        let Playlist::Media { pieces, seconds, live } = load(&client, &origin, &url).await? else {
            return Err(Error::Msg("Nested master playlists are not supported".into()));
        };
        if live {
            return Err(Error::Msg("Live streams are not supported".into()));
        }
        if track == "video" {
            crate::limits::check_space(temp, (bandwidth as f64 / 8.0 * seconds * 2.0) as i64)?;
        }
        let fragmented = pieces.iter().any(|p| p.init);
        let name = match (track, fragmented) {
            ("audio", true) => "audio.m4a",
            ("audio", false) => "audio.ts",
            (_, true) => "video.mp4",
            _ => "video.ts",
        };
        let mut files = Vec::new();
        for (i, piece) in pieces.into_iter().enumerate() {
            if let Some((key_url, _)) = &piece.key {
                if !keys.contains_key(key_url) {
                    let response = request(&client, &origin, key_url).send().await?;
                    check(&response)?;
                    let key = response.bytes().await?.to_vec();
                    if key.len() != 16 {
                        return Err(Error::Msg("Unsupported stream key".into()));
                    }
                    keys.insert(key_url.clone(), key);
                }
            }
            let file = temp.join(format!("{track}-{i:05}.seg"));
            files.push(file.clone());
            jobs.push(Job { piece, file });
        }
        if files.is_empty() {
            return Err(Error::Msg("Playlist has no segments".into()));
        }
        joined.push((name, files));
    }

    let total = jobs.len() as u64;
    let tasks: Vec<_> = jobs.into_iter().map(|job| segment(&client, &origin, job, &keys, &part)).collect();
    let mut running = stream::iter(tasks).buffer_unordered(PARALLEL);
    let (mut done, mut bytes, mut last_bytes, mut last) = (0u64, 0u64, 0u64, Instant::now());
    rec.connections = PARALLEL;
    while let Some(result) = running.next().await {
        bytes += result?;
        done += 1;
        let elapsed = last.elapsed();
        if elapsed >= Duration::from_millis(500) || done == total {
            rec.downloaded = bytes as i64;
            rec.size = (bytes / done * total) as i64;
            rec.speed = ((bytes - last_bytes) as f64 / elapsed.as_secs_f64().max(0.5)) as i64;
            (last_bytes, last) = (bytes, Instant::now());
            let _guard = state.active.lock().unwrap();
            if !token.is_cancelled() {
                let _ = state.db.save(rec);
                emit(app, rec);
            }
        }
    }

    for (name, files) in &joined {
        let work = temp.join(format!("{name}.tmp"));
        let mut output = fs::File::create(&work).await?;
        for file in files {
            tokio::io::copy(&mut fs::File::open(file).await?, &mut output).await?;
        }
        output.flush().await?;
        fs::rename(&work, temp.join(name)).await?;
    }
    fs::write(temp.join("joined"), b"").await?;
    for file in joined.iter().flat_map(|j| &j.1) {
        let _ = fs::remove_file(file).await;
    }
    Ok(())
}

async fn work(app: &AppHandle, state: &AppState, rec: &mut Record, temp: &Path, out: &Path,
    token: &CancellationToken) -> Result<PathBuf> {
    if !temp.join("joined").exists() {
        fetch(app, state, rec, temp, token).await?;
    }
    let ffmpeg = crate::tools::resolve(app).await?.ffmpeg;
    crate::remux::recover(&ffmpeg, rec, temp, out, token, Some("HLS muxing".into())).await
}

pub async fn run(app: &AppHandle, rec: &mut Record, token: &CancellationToken) -> Result<bool> {
    let state = app.state::<AppState>();
    let temp = media::temp_dir(&state, rec);
    let out = crate::extras::folder(&state, rec);
    fs::create_dir_all(&temp).await?;
    fs::create_dir_all(&out).await?;
    let result = tokio::select! {
        _ = token.cancelled() => return Ok(false),
        r = work(app, &state, rec, &temp, &out, token) => r,
    };
    match result {
        Ok(path) => {
            rec.name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            rec.size = fs::metadata(&path).await?.len() as i64;
            rec.downloaded = rec.size;
            rec.path = path.to_string_lossy().into_owned();
            let _ = fs::remove_dir_all(&temp).await;
            Ok(true)
        }
        Err(_) if token.is_cancelled() => Ok(false),
        Err(e) => {
            state.db.set_failure(&rec.id, &e.to_string(), &temp.to_string_lossy(), &out.to_string_lossy(), "")?;
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_and_encrypted_media() {
        let base = Url::parse("https://example.com/a/master.m3u8").unwrap();
        let master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=2,RESOLUTION=1280x720,CODECS=\"a,b\"\nhi.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=1,RESOLUTION=640x360\nlo.m3u8\n";
        let Ok(Playlist::Master { variants, .. }) = parse(master, &base) else { panic!() };
        assert_eq!((variants[0].height, variants[1].height, pick(&variants, "hls:480")), (360, 720, 0));
        let media = "#EXTM3U\n#EXT-X-MEDIA-SEQUENCE:7\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\"\n#EXTINF:4,\ns.ts\n#EXT-X-ENDLIST\n";
        let Ok(Playlist::Media { pieces, live, .. }) = parse(media, &base) else { panic!() };
        assert_eq!((pieces[0].key.as_ref().unwrap().1[15], live), (7, false));
        assert!(parse("#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"k\"\n", &base).is_err());
    }
}