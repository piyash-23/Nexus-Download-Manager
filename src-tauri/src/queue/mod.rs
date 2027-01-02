use tauri::{AppHandle, Manager};
use tokio_util::sync::CancellationToken;
use crate::{engine::{self, media}, state::AppState};
use tauri_plugin_notification::NotificationExt;

/// Starts queued downloads, highest priority first, then oldest.
pub fn pump(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut active = state.active.lock().unwrap();
    let Ok(records) = state.db.all() else { return };
    let max = crate::limits::max_active(&state.db);
    let mut waiting: Vec<_> = records.into_iter().rev().filter(|r| r.status == "queued")
        .map(|r| (state.db.options(&r.id).map_or(0, |o| o.priority), r))
        .collect();
    waiting.sort_by_key(|(priority, _)| -priority); // stable, so age order is kept
    for (_, mut rec) in waiting {
        if active.len() >= max {
            break;
        }
        if active.contains_key(&rec.id) {
            continue;
        }
        rec.status = "downloading".into();
        rec.error = None;
        if state.db.save(&rec).is_err() {
            continue;
        }
        let token = CancellationToken::new();
        active.insert(rec.id.clone(), token.clone());
        engine::emit(app, &rec);
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let result = if rec.format.is_some() {
                media::run(&app, &mut rec, &token).await
            } else {
                engine::run(&app, &mut rec, &token).await
            };
            finish(&app, rec, token, result);
        });
    }
}

fn finish(app: &AppHandle, mut rec: crate::db::Record, token: CancellationToken, result: crate::error::Result<bool>) {
    let state = app.state::<AppState>();
    {
        let mut active = state.active.lock().unwrap();
        active.remove(&rec.id);
        if matches!(state.db.get(&rec.id), Ok(None)) {
            let _ = std::fs::remove_file(state.part(&rec.id, rec.dir.as_deref())); // deleted while running
            let _ = std::fs::remove_dir_all(media::temp_dir(&state, &rec));
        } else if !token.is_cancelled() || matches!(result, Ok(true)) {
            match result {
                Ok(_) => rec.status = "completed".into(),
                Err(e) => (rec.status, rec.error) = ("failed".into(), Some(e.to_string())),
            }
            (rec.speed, rec.connections) = (0, 0);
            let _ = state.db.save(&rec);
            engine::emit(app, &rec);
            let _ = app.notification().builder().title(format!("Download {}", rec.status)).body(&rec.name).show();
        }
    }
    pump(app);
}
