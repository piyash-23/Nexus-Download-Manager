use std::time::Duration;
use reqwest::{header::{CONTENT_DISPOSITION, CONTENT_TYPE, RANGE}, header::HeaderName, Client, Response, Url};
use crate::{classifier, request_context};

/// True only when the server clearly answers with a web page. Errors are not blocking.
/// Uses the app's client, so its redirect and LAN rules apply.
pub async fn is_page(client: &Client, url: &Url) -> bool {
    let check = async {
        let head = request_context::apply(url, client.head(url.clone())).send().await;
        let response: Response = match head {
            Ok(r) if r.status().is_success() => r,
            _ => request_context::apply(url, client.get(url.clone()))
                .header(RANGE, "bytes=0-0")
                .send()
                .await
                .ok()
                .filter(|r| r.status().is_success())?,
        };
        let text = |name: HeaderName| response.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or("");
        Some(classifier::is_web_page(text(CONTENT_TYPE), text(CONTENT_DISPOSITION)))
    };
    tokio::time::timeout(Duration::from_secs(6), check).await.ok().flatten().unwrap_or(false)
}
