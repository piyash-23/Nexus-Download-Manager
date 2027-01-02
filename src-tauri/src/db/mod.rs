use std::{path::Path, sync::Mutex};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use crate::error::Result;

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    pub url: String,
    pub name: String,
    pub path: String,
    pub size: i64,
    pub downloaded: i64,
    pub status: String,
    pub content_type: Option<String>,
    pub category: String,
    pub sha256: Option<String>,
    pub validator: Option<String>,
    pub error: Option<String>,
    pub speed: i64,
    pub connections: usize,
    /// Folder chosen by the user; None means Downloads/<category>.
    pub dir: Option<String>,
    /// yt-dlp format; None means the HTTP engine.
    pub format: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub reason: String,
    pub partial: String,
    pub output: String,
    pub log: String,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    pub priority: i64,
    pub limit_kbps: u64,
}

#[derive(Clone)]
pub struct Segment {
    pub start: i64,
    /// Inclusive; -1 means a plain stream without ranges.
    pub end: i64,
    pub done: i64,
}

pub struct Db(Mutex<Connection>);

const COLS: &str = "id,url,file_name,save_path,total_size,downloaded_bytes,status,content_type,category,sha256,validator,error,save_dir,format_id";

fn record(r: &Row) -> rusqlite::Result<Record> {
    Ok(Record {
        id: r.get(0)?, url: r.get(1)?, name: r.get(2)?, path: r.get(3)?, size: r.get(4)?,
        downloaded: r.get(5)?, status: r.get(6)?, content_type: r.get(7)?, category: r.get(8)?,
        sha256: r.get(9)?, validator: r.get(10)?, error: r.get(11)?, dir: r.get(12)?, format: r.get(13)?, ..Default::default()
    })
}

impl Db {
    pub fn get_kv(&self, key: &str) -> Result<Option<String>> {
       Ok(self.0.lock().unwrap().query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0)).optional()?)
   }
    pub fn set_kv(&self, key: &str, value: &str) -> Result<()> {
        self.0.lock().unwrap().execute("INSERT OR REPLACE INTO settings VALUES(?1,?2)", [key, value])?;
        Ok(())
    }
    pub fn open(path: &Path) -> Result<Self> {
        let c = Connection::open(path)?;
        c.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS downloads(
               id TEXT PRIMARY KEY, url TEXT NOT NULL, file_name TEXT NOT NULL, save_path TEXT NOT NULL,
               total_size INTEGER NOT NULL, downloaded_bytes INTEGER NOT NULL, status TEXT NOT NULL,
               content_type TEXT, category TEXT NOT NULL,
               created_at INTEGER NOT NULL DEFAULT (unixepoch()), completed_at INTEGER,
               sha256 TEXT, validator TEXT, error TEXT);
             CREATE TABLE IF NOT EXISTS segments(
               id INTEGER PRIMARY KEY, download_id TEXT NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
               start_byte INTEGER NOT NULL, end_byte INTEGER NOT NULL,
               downloaded_bytes INTEGER NOT NULL, status TEXT NOT NULL);
             UPDATE downloads SET status='paused' WHERE status='downloading';",
        )?;
        c.execute_batch("CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);")?;
        let _ = c.execute("ALTER TABLE downloads ADD COLUMN save_dir TEXT", []); // fails if already added
        let _ = c.execute("ALTER TABLE downloads ADD COLUMN format_id TEXT", []);
        c.execute_batch("CREATE TABLE IF NOT EXISTS failures(id TEXT PRIMARY KEY, error_reason TEXT NOT NULL,
            partial_path TEXT NOT NULL, output_path TEXT NOT NULL, log TEXT NOT NULL);")?;
        c.execute_batch("CREATE TABLE IF NOT EXISTS options(id TEXT PRIMARY KEY, priority INTEGER NOT NULL, limit_kbps INTEGER NOT NULL);")?;
        Ok(Self(Mutex::new(c)))
    }

    pub fn save(&self, r: &Record) -> Result<()> {
        self.0.lock().unwrap().execute(
            &format!("INSERT INTO downloads({COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
              ON CONFLICT(id) DO UPDATE SET file_name=?3, save_path=?4, total_size=?5, downloaded_bytes=?6,
              status=?7, content_type=?8, category=?9, validator=?11, error=?12,
              completed_at=CASE WHEN ?7='completed' THEN unixepoch() END"),
            params![r.id, r.url, r.name, r.path, r.size, r.downloaded, r.status, r.content_type,
                r.category, r.sha256, r.validator, r.error, r.dir, r.format],
        )?;
        Ok(())
    }

    pub fn all(&self) -> Result<Vec<Record>> {
        let c = self.0.lock().unwrap();
        let mut q = c.prepare(&format!("SELECT {COLS} FROM downloads ORDER BY created_at DESC, rowid DESC"))?;
        let rows = q.query_map([], record)?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn get(&self, id: &str) -> Result<Option<Record>> {
        Ok(self.all()?.into_iter().find(|r| r.id == id))
    }

    pub fn segments(&self, id: &str) -> Result<Vec<Segment>> {
        let c = self.0.lock().unwrap();
        let mut q = c.prepare("SELECT start_byte,end_byte,downloaded_bytes FROM segments WHERE download_id=?1 ORDER BY start_byte")?;
        let rows = q
            .query_map([id], |r| Ok(Segment { start: r.get(0)?, end: r.get(1)?, done: r.get(2)? }))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Replaces segment states and the total progress in one transaction.
    pub fn progress(&self, id: &str, segments: &[Segment]) -> Result<()> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        tx.execute("DELETE FROM segments WHERE download_id=?1", [id])?;
        for s in segments {
            let status = if s.end >= 0 && s.done > s.end - s.start { "completed" } else { "pending" };
            tx.execute(
                "INSERT INTO segments(download_id,start_byte,end_byte,downloaded_bytes,status) VALUES(?1,?2,?3,?4,?5)",
                params![id, s.start, s.end, s.done, status],
            )?;
        }
        let total: i64 = segments.iter().map(|s| s.done).sum();
        tx.execute("UPDATE downloads SET downloaded_bytes=?2 WHERE id=?1", params![id, total])?;
        tx.commit()?;
        Ok(())
    }

    pub fn default_dir(&self) -> Result<Option<String>> {
        let c = self.0.lock().unwrap();
        Ok(c.query_row("SELECT value FROM settings WHERE key='default_dir'", [], |r| r.get(0)).optional()?)
    }

    pub fn set_default_dir(&self, dir: Option<&str>) -> Result<()> {
        let c = self.0.lock().unwrap();
        match dir {
            Some(d) => c.execute("INSERT OR REPLACE INTO settings VALUES('default_dir',?1)", [d])?,
            None => c.execute("DELETE FROM settings WHERE key='default_dir'", [])?,
        };
        Ok(())
    }

    pub fn set_failure(&self, id: &str, reason: &str, partial: &str, output: &str, log: &str) -> Result<()> {
        self.0.lock().unwrap().execute("INSERT OR REPLACE INTO failures VALUES(?1,?2,?3,?4,?5)",
            [id, reason, partial, output, log])?;
        Ok(())
    }

    pub fn failure(&self, id: &str) -> Result<Option<Failure>> {
        let c = self.0.lock().unwrap();
        Ok(c.query_row("SELECT error_reason,partial_path,output_path,log FROM failures WHERE id=?1", [id], |r| {
            Ok(Failure { reason: r.get(0)?, partial: r.get(1)?, output: r.get(2)?, log: r.get(3)? })
        }).optional()?)
    }

    pub fn options(&self, id: &str) -> Result<Options> {
        let c = self.0.lock().unwrap();
        let found = c.query_row("SELECT priority,limit_kbps FROM options WHERE id=?1", [id], |r| {
            Ok(Options { priority: r.get(0)?, limit_kbps: r.get::<_, i64>(1)?.max(0) as u64 })
        }).optional()?;
        Ok(found.unwrap_or_default())
    }

    pub fn set_options(&self, id: &str, priority: i64, limit_kbps: u64) -> Result<()> {
        self.0.lock().unwrap().execute("INSERT OR REPLACE INTO options VALUES(?1,?2,?3)",
            params![id, priority, limit_kbps as i64])?;
        Ok(())
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        self.0.lock().unwrap().execute("DELETE FROM options WHERE id=?1", [id])?;
        self.0.lock().unwrap().execute("DELETE FROM failures WHERE id=?1", [id])?;
        self.0.lock().unwrap().execute("DELETE FROM downloads WHERE id=?1", [id])?;
        Ok(())
    }
    pub fn set_media_options(&self, id: &str, json: &str) -> Result<()> {
    let conn = self.0.lock().unwrap();
    conn.execute(
        "CREATE TABLE IF NOT EXISTS media_options (id TEXT PRIMARY KEY, options_json TEXT NOT NULL)",
        [],
    )?;
    conn.execute(
        "INSERT INTO media_options (id, options_json) VALUES (?1, ?2)
         ON CONFLICT(id) DO UPDATE SET options_json = excluded.options_json",
        params![id, json],
    )?;
    Ok(())
}

pub fn media_options(&self, id: &str) -> Result<Option<String>> {
    let conn = self.0.lock().unwrap();
    let mut stmt = match conn.prepare("SELECT options_json FROM media_options WHERE id = ?1") {
        Ok(s) => s,
        Err(_) => return Ok(None),
    };
    let mut rows = stmt.query(params![id])?;
    if let Some(row) = rows.next()? {
        Ok(Some(row.get(0)?))
    } else {
        Ok(None)
    }
}
}
