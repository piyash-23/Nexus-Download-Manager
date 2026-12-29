use std::error::Error as _;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Msg(String),
    #[error("{0}")]
    Transient(String),
    #[error("File error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("App error: {0}")]
    Tauri(#[from] tauri::Error),
    #[error("Network error: {}{}", .0, .0.source().map(|s| format!(": {s}")).unwrap_or_default())]
    Http(#[from] reqwest::Error),
}

impl Error {
    pub fn retryable(&self) -> bool {
        matches!(self, Error::Http(_) | Error::Transient(_))
    }
}

impl serde::Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
