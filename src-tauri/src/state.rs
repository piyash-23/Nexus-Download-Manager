use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::{Arc, Mutex}, time::Duration};
use reqwest::{redirect::Policy, Client};
use tokio_util::sync::CancellationToken;
use crate::{db::Db, error::Result, utils::net};

pub struct AppState {
    pub client: Client,
    pub db: Db,
    pub root: PathBuf,
    /// Running yt-dlp processes, killed on exit.
    pub pids: Mutex<HashSet<u32>>,
    /// Running workers. Status changes happen while this lock is held.
    pub active: Mutex<HashMap<String, CancellationToken>>,
}

impl AppState {
    pub fn new(db: &Path, root: PathBuf) -> Result<Self> {
        let redirects = Policy::custom(|a| {
            if a.previous().len() >= 10 {
                a.error("too many redirects")
            } else if net::validate(a.url(), true).is_err() {
                a.error("redirect to a blocked address")
            } else {
                a.follow()
            }
        });
         let db = Db::open(db)?;
      let mut builder = Client::builder()
            .user_agent("NexusDownloader/0.1")
            .http1_only() // one TCP connection per segment
            .dns_resolver(Arc::new(net::PublicResolver { allow_private: true }))
            .redirect(redirects)
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(30))
           ;
        builder = match crate::extras::load(&db).proxy.trim() {
            "" => builder.no_proxy(),
            p => builder.proxy(reqwest::Proxy::all(p.replacen("socks5://", "socks5h://", 1))?),
        };
        let client = builder.build()?;
        Ok(Self { client, root , db, pids: Default::default(), active: Default::default(), })
    }

    /// The temp file sits in the chosen folder so the final rename stays on one drive.
    pub fn part(&self, id: &str, dir: Option<&str>) -> PathBuf {
        dir.map_or_else(|| self.root.clone(), PathBuf::from).join(format!("{id}.nxpart"))
    }
}
