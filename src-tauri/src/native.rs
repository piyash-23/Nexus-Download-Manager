//! Native Messaging: hands the bridge token to our own extension only.
//! Downloads still go through the local bridge.
use std::{fs, io::{Read, Write}, path::{Path, PathBuf}};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use crate::error::Result;

const HOST: &str = "com.nexus.downloader";
const CHROME_ID: &str = "hakikelbmclapfelgioananeflokbila";
const FIREFOX_ID: &str = "nexus@downloader.local";

fn data_dir() -> Option<PathBuf> {
    let config: Value = serde_json::from_str(include_str!("../tauri.conf.json")).ok()?;
    let env = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let base = if cfg!(windows) {
        env("APPDATA")?
    } else if cfg!(target_os = "macos") {
        env("HOME")?.join("Library/Application Support")
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share")))?
    };
    Some(base.join(config["identifier"].as_str()?))
}

/// True when a browser launched this process as its messaging host.
pub fn run_host() -> bool {
    let origin = format!("chrome-extension://{CHROME_ID}/");
    if !std::env::args().skip(1).any(|a| a == origin || a == FIREFOX_ID) {
        return false;
    }
    let mut input = std::io::stdin().lock();
    let mut length = [0u8; 4];
    if input.read_exact(&mut length).is_ok() {
        let mut body = vec![0; (u32::from_ne_bytes(length) as usize).min(4096)];
        if input.read_exact(&mut body).is_ok() {
            let token = data_dir().and_then(|d| fs::read_to_string(d.join("bridge.token")).ok());
            let reply = json!({ "token": token.map(|t| t.trim().to_string()) }).to_string();
            let mut output = std::io::stdout().lock();
            let _ = output.write_all(&(reply.len() as u32).to_ne_bytes());
            let _ = output.write_all(reply.as_bytes());
            let _ = output.flush();
        }
    }
    true
}

fn manifest(path: &Path, exe: &Path, key: &str, value: String) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let body = json!({ "name": HOST, "description": "Nexus Downloader", "path": exe, "type": "stdio", key: [value] });
    Ok(fs::write(path, body.to_string())?)
}

/// Registers this executable as the host for Chrome, Edge and Firefox.
pub fn register(app: &AppHandle) -> Result<()> {
    let exe = std::env::current_exe()?;
    let origin = format!("chrome-extension://{CHROME_ID}/");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let dir = app.path().app_data_dir()?;
        let chrome = dir.join("host-chrome.json");
        let firefox = dir.join("host-firefox.json");
        manifest(&chrome, &exe, "allowed_origins", origin)?;
        manifest(&firefox, &exe, "allowed_extensions", FIREFOX_ID.into())?;
        for (browser, file) in [("Google\\Chrome", &chrome), ("Microsoft\\Edge", &chrome), ("Mozilla", &firefox)] {
            std::process::Command::new("reg")
                .arg("add")
                .arg(format!("HKCU\\Software\\{browser}\\NativeMessagingHosts\\{HOST}"))
                .args(["/ve", "/t", "REG_SZ", "/f", "/d"])
                .arg(file)
                .creation_flags(0x0800_0000)
                .output()?;
        }
    }
    #[cfg(not(windows))]
    {
        let support = app.path().data_dir()?;
        let file = format!("NativeMessagingHosts/{HOST}.json");
        for browser in ["Google/Chrome", "Microsoft Edge"] {
            manifest(&support.join(browser).join(&file), &exe, "allowed_origins", origin.clone())?;
        }
        manifest(&support.join("Mozilla").join(&file), &exe, "allowed_extensions", FIREFOX_ID.into())?;
    }
    Ok(())
}
