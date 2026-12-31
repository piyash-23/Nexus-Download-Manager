use std::{fs, io::Read, path::Path};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tiny_http::{Method, Request, Response, Server};
use url::Host;
use crate::error::Result;

const ADDR: &str = "127.0.0.1:48921";
const MAX_BODY: u64 = 64 * 1024;
const MAX_URL: usize = 8192;

pub struct Token(String);

#[derive(Clone, Serialize, Deserialize)]
struct Add {
    url: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    referrer: Option<String>,
    #[serde(default)]
    filename: Option<String>,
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

/// Syntax gate only. The bridge makes no network request: the LAN/BDIX and SSRF
/// policy is still enforced when the download is started.
fn check_url(raw: &str) -> std::result::Result<(), &'static str> {
    if raw.len() > MAX_URL {
        return Err("URL is too long");
    }
    let url = Url::parse(raw).map_err(|_| "URL is not valid")?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Only http and https links are supported");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Links with a username or password are not accepted");
    }
    let blocked = match url.host() {
        Some(Host::Domain(d)) => {
            let d = d.trim_end_matches('.');
            d == "localhost" || d.ends_with(".localhost")
        }
        Some(Host::Ipv4(ip)) => {
            ip.is_loopback() || ip.octets()[0] == 0 || ip.is_link_local() || ip.is_multicast() || ip.is_broadcast()
        }
        Some(Host::Ipv6(ip)) => match ip.to_ipv4_mapped() {
            Some(v4) => v4.is_loopback() || v4.is_link_local() || v4.octets()[0] == 0,
            None => ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() || (ip.segments()[0] & 0xffc0) == 0xfe80,
        },
        None => true,
    };
    if blocked {
        return Err("Local machine addresses are blocked");
    }
    Ok(())
}

fn accept(app: &AppHandle, token: &str, request: &mut Request) -> std::result::Result<(), Refusal> {
    let header = |name: &'static str| {
        request.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str().to_string())
    };
    if header("Host").as_deref() != Some(ADDR)
        || header("Origin").is_some_and(|o| !o.starts_with("chrome-extension://"))
    {
        return Err((403, "Origin not allowed"));
    }
    if header("Authorization") != Some(format!("Bearer {token}")) {
        return Err((401, "Wrong token"));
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
    let mut add: Add = serde_json::from_slice(&body).map_err(|_| (400, "Body must be JSON with a url"))?;
    add.url = add.url.trim().to_string();
    check_url(&add.url).map_err(|reason| (400, reason))?;
    add.referrer = add.referrer.filter(|r| check_url(r).is_ok());
    crate::extras::show(app);
    // Pre-fills the dialog only.
    let _ = app.emit("bridge-add", add);
    Ok(())
}

#[tauri::command]
pub fn get_bridge_token(token: State<Token>) -> String {
    token.0.clone()
}
