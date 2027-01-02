use std::{io::SeekFrom, path::{Path, PathBuf}, sync::atomic::{AtomicI64, Ordering::SeqCst}, time::Duration};
use futures_util::{future::try_join_all, StreamExt};
use reqwest::{header::*, Client, StatusCode, Url};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};
use tokio::{fs, io::{AsyncSeekExt, AsyncWriteExt}, time::sleep};
use tokio_util::sync::CancellationToken;
use super::probe::{check, probe};
use crate::{db::{Record, Segment}, error::{Error, Result}, state::AppState, utils::paths};

const RETRIES: u32 = 3;

pub fn emit(app: &AppHandle, record: &Record) {
    let _ = app.emit("download-update", record);
}

fn backoff(attempt: u32) -> Duration {
    Duration::from_secs(1 << (attempt - 1))
}

/// Downloads one record. Ok(true) means completed, Ok(false) means stopped.
pub async fn run(app: &AppHandle, rec: &mut Record, token: &CancellationToken) -> Result<bool> {
    let state = app.state::<AppState>();
    tokio::select! {
        _ = token.cancelled() => Ok(false),
        r = download(app, &state, rec, token) => r.map(|_| true),
    }
}

async fn download(app: &AppHandle, state: &AppState, rec: &mut Record, token: &CancellationToken) -> Result<()> {
    let url = Url::parse(&rec.url).map_err(|e| Error::Msg(e.to_string()))?;
    let part = state.part(&rec.id, rec.dir.as_deref());
    let mut segments = state.db.segments(&rec.id)?;
    crate::limits::set_rate(&rec.id, state.db.options(&rec.id)?.limit_kbps);

    // Keep saved segments only if they are resumable and the temp file exists.
    if segments.is_empty() || rec.validator.is_none() || !part.exists() {
        let mut attempt = 0;
        let info = loop {
            match probe(&state.client, &url).await {
                Err(e) if e.retryable() && attempt < RETRIES => {
                    attempt += 1;
                    sleep(backoff(attempt)).await;
                }
                other => break other?,
            }
        };
        if let Some(c) = paths::category(&info.name) {
            rec.category = c.into();
        }
        rec.path = folder(state, rec).join(&info.name).to_string_lossy().into_owned();
        let info_size = info.size;
        (rec.name, rec.size, rec.content_type, rec.validator) = (info.name, info.size, info.content_type, info.validator);
        crate::limits::check_space(part.parent().unwrap_or(&state.root), info_size)?;
        crate::limits::check_space(&folder(state, rec), info_size)?;
        let file = fs::File::create(&part).await?;
        segments = if rec.validator.is_some() && rec.size > 0 {
            file.set_len(rec.size as u64).await?;
            let n: i64 = match rec.size { s if s >= 8 << 20 => 8, s if s >= 1 << 20 => 4, _ => 1 };
            let chunk = rec.size / n;
            (0..n).map(|i| Segment {
                start: i * chunk,
                end: if i == n - 1 { rec.size - 1 } else { (i + 1) * chunk - 1 },
                done: 0,
            }).collect()
        } else {
            rec.validator = None;
            vec![Segment { start: 0, end: -1, done: 0 }]
        };
        // Never overwrite a pause that raced with the probe.
        let _guard = state.active.lock().unwrap();
        if !token.is_cancelled() {
            state.db.save(rec)?;
            state.db.progress(&rec.id, &segments)?;
        }
    }

    let counters: Vec<AtomicI64> = segments.iter().map(|s| AtomicI64::new(s.done)).collect();
    let snapshot = || -> Vec<Segment> {
        segments.iter().zip(&counters).map(|(s, c)| Segment { done: c.load(SeqCst), ..s.clone() }).collect()
    };
    rec.connections = segments.len();
    let tasks: Vec<_> = segments.iter().zip(&counters)
        .map(|(s, c)| segment(&state.client, &url, &part, s, c, rec.validator.as_deref(), rec.size))
        .collect();
    let mut live = rec.clone();
    let ticker = async {
        let mut last = live.downloaded;
        loop {
            sleep(Duration::from_millis(500)).await;
            let now = snapshot();
            live.downloaded = now.iter().map(|s| s.done).sum();
            live.speed = (live.downloaded - last).max(0) * 2;
            last = live.downloaded;
            let _ = state.db.progress(&live.id, &now);
            let _guard = state.active.lock().unwrap();
            if !token.is_cancelled() {
                emit(app, &live);
            }
        }
    };
    // The guard saves progress even when pause drops this future.
    struct Save<F: Fn()>(F);
    impl<F: Fn()> Drop for Save<F> {
        fn drop(&mut self) { (self.0)() }
    }
    let id = rec.id.clone();
    let _save = Save(|| { let _ = state.db.progress(&id, &snapshot()); });

    let result = tokio::select! {
        r = try_join_all(tasks) => r,
        _ = ticker => unreachable!(),
    };
    rec.downloaded = snapshot().iter().map(|s| s.done).sum();
    if let Err(e) = result {
        if !e.retryable() {
            rec.validator = None; // force a clean restart next time
        }
        return Err(e);
    }

    if let Some(expected) = rec.sha256.clone() {
        let file = part.clone();
        let actual = tauri::async_runtime::spawn_blocking(move || -> std::io::Result<String> {
            let mut hasher = Sha256::new();
            std::io::copy(&mut std::fs::File::open(file)?, &mut hasher)?;
            Ok(format!("{:x}", hasher.finalize()))
        }).await??;
        if actual != expected {
            rec.validator = None;
            return Err(Error::Msg(format!("SHA-256 mismatch, got {actual}")));
        }
    }

    let dir = folder(state, rec);
    fs::create_dir_all(&dir).await?;
    let dest = paths::reserve(&dir, &rec.name)?;
   if fs::rename(&part, &dest).await.is_err() {
        fs::copy(&part, &dest).await?;
        fs::remove_file(&part).await?;
    }
    rec.name = dest.file_name().unwrap_or_default().to_string_lossy().into_owned();
    rec.path = dest.to_string_lossy().into_owned();
    rec.size = rec.downloaded;
    Ok(())
}

fn folder(state: &AppState, rec: &Record) -> PathBuf {
    crate::extras::folder(state, rec)
 }

async fn segment(client: &Client, url: &Url, part: &Path, seg: &Segment, done: &AtomicI64,
    validator: Option<&str>, size: i64) -> Result<()> {
    let mut attempt = 0;
    loop {
        let before = done.load(SeqCst);
        match fetch(client, url, part, seg, done, validator, size).await {
            Err(e) if e.retryable() => {
                if validator.is_some() && done.load(SeqCst) > before {
                    attempt = 0;
                }
                if attempt >= RETRIES {
                    return Err(e);
                }
                attempt += 1;
                sleep(backoff(attempt)).await;
            }
            other => return other,
        }
    }
}

async fn fetch(client: &Client, url: &Url, part: &Path, seg: &Segment, done: &AtomicI64,
    validator: Option<&str>, size: i64) -> Result<()> {
    let ranged = validator.is_some();
    if !ranged {
        done.store(0, SeqCst);
    }
    let from = seg.start + done.load(SeqCst);
    if ranged && from > seg.end {
        return Ok(());
    }
   let mut request = crate::request_context::apply(url, client.get(url.clone())).header(ACCEPT_ENCODING, "identity");
    if let Some(v) = validator {
        request = request.header(RANGE, format!("bytes={from}-{}", seg.end)).header(IF_RANGE, v);
    }
    let response = request.send().await?;
    check(&response)?;
    if ranged {
        let range = response.headers().get(CONTENT_RANGE).and_then(|v| v.to_str().ok()).unwrap_or("");
        if response.status() != StatusCode::PARTIAL_CONTENT || !range.starts_with(&format!("bytes {from}-")) {
            return Err(Error::Msg("File changed on the server or range refused. Retry to restart".into()));
        }
    }
    let mut file = fs::OpenOptions::new().write(true).truncate(!ranged).open(part).await?;
    file.seek(SeekFrom::Start(from as u64)).await?;
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        let take = if ranged {
            chunk.len().min((seg.end + 1 - seg.start - done.load(SeqCst)) as usize)
        } else {
            chunk.len()
        };
        file.write_all(&chunk[..take]).await?;
        file.flush().await?; // count only bytes handed to the OS
        done.fetch_add(take as i64, SeqCst);
        crate::extras::throttle(take).await;
        crate::limits::throttle(part, take).await;
    }
    let complete = if ranged { done.load(SeqCst) > seg.end - seg.start } else { size == 0 || done.load(SeqCst) == size };
    complete.then_some(()).ok_or_else(|| Error::Transient("Connection closed early".into()))
}
