use std::{fs, io::Read, path::Path};
use serde::Deserialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tiny_http::{Method, Request, Response, Server};
use crate::{classifier, engine::media, error::Result, inspector, request_context, state::AppState};

const ADDR: &str = "127.0.0.1:48921";
const MAX_BODY: u64 = 64 * 1024;

pub struct Token(String);

/// Version 1 sent url, referrer and filename. Every newer field is optional.
/// Deliberately not Debug or Serialize, so secrets cannot leak through it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Add {
    url: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    referrer: Option<String>,
    #[serde(default)]
    user_agent: Option<String>,
    #[serde(default)]
    user_initiated: bool,
    #[serde(default)]
    authorization: Option<String>,
    #[serde(default)]
    cookie: Option<String>,
    #[serde(default)]
    title: Option<String>,
}

type Refusal = (u16, &'static str);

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
                // Reasons are fixed strings, so no request data is echoed or logged.
                let (status, body) = match accept(&app, &token, &mut request) {
                    Ok(()) => (204, String::new()),
                    Err((status, reason)) => (status, format!("{{\"error\":\"{reason}\"}}")),
                };
                let _ = request.respond(Response::from_string(body).with_status_code(status));
            }
        }
        Err(_) => eprintln!("Browser bridge unavailable: port in use"),
    });
    Ok(())
}

fn accept(app: &AppHandle, token: &str, request: &mut Request) -> std::result::Result<(), Refusal> {
    let header = |name: &'static str| {
        request.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str().to_string())
    };
    if header("Host").as_deref() != Some(ADDR)
        || header("Origin").is_some_and(|o| !o.starts_with("chrome-extension://") && !o.starts_with("moz-extension://"))
    {
        return Err((403, "Origin not allowed"));
    }
    if header("Authorization") != Some(format!("Bearer {token}")) {
        return Err((401, "Wrong token"));
    }
    if *request.method() == Method::Get && request.url() == "/ping" {
        return Ok(()); // status check, no side effects
    }
    if *request.method() != Method::Post || request.url() != "/add" {
        return Err((404, "Unknown endpoint"));
    }
    let mut body = Vec::new();
    Read::take(request.as_reader(), MAX_BODY + 1)
        .read_to_end(&mut body)
        .map_err(|_| (400, "Could not read the request"))?;
    if body.len() as u64 > MAX_BODY {
        return Err((413, "Request is too large"));
    }
    let add: Add = serde_json::from_slice(&body).map_err(|_| (400, "Body must be JSON with a url"))?;
    let url = classifier::check_url(&add.url).map_err(|reason| (400, reason))?;
    let referrer = add.referrer.as_deref().filter(|r| classifier::check_url(r).is_ok());
    request_context::remember(&url, request_context::headers(referrer, add.user_agent.as_deref(),
        add.authorization.as_deref(), add.cookie.as_deref(), add.user_initiated));
    if let Some(title) = &add.title {
        request_context::set_title(&url, title);
    }
    // Media pages are HTML on purpose; yt-dlp handles them.
    if media::is_media_site(url.as_str()) {
        if add.kind.as_deref() == Some("image") {
            return Err((422, "This link is a web page, not an image"));
        }
    } else {
        let client = app.state::<AppState>().client.clone();
        if tauri::async_runtime::block_on(inspector::is_page(&client, &url)) {
            return Err((422, "This link is a web page, not a file"));
        }
    }
    crate::extras::show(app);
    // Only the URL reaches the webview, and it only pre-fills the dialog.
    let _ = app.emit("bridge-add", serde_json::json!({ "url": url.as_str() }));
    Ok(())
}

#[tauri::command]
pub fn get_bridge_token(token: State<Token>) -> String {
    token.0.clone()
}
