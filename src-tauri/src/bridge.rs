use std::{fs, io::Read, path::Path};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tiny_http::{Method, Request, Response, Server};
use crate::{error::Result, utils::net};

const ADDR: &str = "127.0.0.1:48921";

pub struct Token(String);

#[derive(Clone, Serialize, Deserialize)]
struct Add {
    url: String,
    referrer: Option<String>,
    filename: Option<String>,
}

fn load_token(dir: &Path) -> Result<String> {
    let file = dir.join("bridge.token");
    if let Ok(token) = fs::read_to_string(&file) {
        if token.trim().len() >= 32 {
            return Ok(token.trim().to_string());
        }
    }
    let token = uuid::Uuid::new_v4().simple().to_string();
    fs::write(file, &token)?;
    Ok(token)
}

pub fn start(app: AppHandle, dir: &Path) -> Result<()> {
    let token = load_token(dir)?;
    app.manage(Token(token.clone()));
    std::thread::spawn(move || match Server::http(ADDR) {
        Ok(server) => {
            for mut request in server.incoming_requests() {
                let status = accept(&app, &token, &mut request);
                let _ = request.respond(Response::empty(status));
            }
        }
        Err(e) => eprintln!("Browser bridge unavailable: {e}"),
    });
    Ok(())
}

fn accept(app: &AppHandle, token: &str, request: &mut Request) -> u16 {
    let header = |name: &'static str| {
        request.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str().to_string())
    };
    // Host check stops DNS rebinding; web page origins are refused.
    if header("Host").as_deref() != Some(ADDR)
        || header("Origin").is_some_and(|o| !o.starts_with("chrome-extension://"))
    {
        return 403;
    }
    if header("Authorization") != Some(format!("Bearer {token}")) {
        return 401;
    }
    if *request.method() != Method::Post || request.url() != "/add" {
        return 404;
    }
    let mut body = Vec::new();
    if Read::take(request.as_reader(), 16 * 1024).read_to_end(&mut body).is_err() {
        return 400;
    }
    let Ok(add) = serde_json::from_slice::<Add>(&body) else { return 400 };
    if !Url::parse(&add.url).is_ok_and(|u| net::validate(&u, true).is_ok()) {
        return 400;
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    // Only pre-fills the dialog; the person confirms the download.
    let _ = app.emit("bridge-add", add);
    204
}

#[tauri::command]
pub fn get_bridge_token(token: State<Token>) -> String {
    token.0.clone()
}
