use reqwest::{header::*, Client, Response, StatusCode, Url};
use crate::{error::{Error, Result}, utils::paths};

pub struct Info {
    pub name: String,
    pub content_type: Option<String>,
    pub size: i64,
    /// Present only when the server supports safe ranged requests.
    pub validator: Option<String>,
}

pub fn check(r: &Response) -> Result<()> {
    let s = r.status();
    if s.is_success() {
        Ok(())
    } else if s.is_server_error() || s == StatusCode::TOO_MANY_REQUESTS {
        Err(Error::Transient(format!("Server responded {s}")))
    } else {
        Err(Error::Msg(format!("Server responded {s}")))
    }
}

fn text(r: &Response, h: HeaderName) -> Option<&str> {
    r.headers().get(h)?.to_str().ok()
}

pub async fn probe(client: &Client, url: &Url) -> Result<Info> {
   let head = crate::request_context::apply(url, client.head(url.clone())).header(ACCEPT_ENCODING, "identity").send().await;
    let length = |r: &Response| text(r, CONTENT_LENGTH).and_then(|v| v.parse::<i64>().ok()).filter(|n| *n > 0);
    let (response, size, ranged) = match head {
        Ok(r) if r.status().is_success() && text(&r, ACCEPT_RANGES) == Some("bytes") && length(&r).is_some() => {
            let size = length(&r).unwrap_or(0);
            (r, size, true)
        }
        _ => {
           let r = crate::request_context::apply(url, client.get(url.clone())).header(ACCEPT_ENCODING, "identity").header(RANGE, "bytes=0-0").send().await?;
            check(&r)?;
            let total = text(&r, CONTENT_RANGE).and_then(|v| v.rsplit('/').next()?.parse::<i64>().ok());
            match total {
                Some(t) if r.status() == StatusCode::PARTIAL_CONTENT => (r, t, true),
                _ => {
                    let size = length(&r).unwrap_or(0);
                    (r, size, false)
                }
            }
        }
    };
    let content_type = text(&response, CONTENT_TYPE).and_then(|v| v.split(';').next()).map(|v| v.trim().to_ascii_lowercase());
    let validator = text(&response, ETAG)
        .filter(|e| !e.starts_with("W/"))
        .or_else(|| text(&response, LAST_MODIFIED))
        .filter(|_| ranged)
        .map(String::from);
    let name = paths::file_name(response.headers(), response.url(), content_type.as_deref());
    Ok(Info { name, content_type, size, validator })
}
