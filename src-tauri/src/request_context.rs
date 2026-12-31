//! Per-URL request headers, held in memory only. Never stored or logged.
use std::{collections::HashMap, sync::{LazyLock, Mutex}, time::{Duration, Instant}};
use reqwest::{header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION, COOKIE, REFERER, USER_AGENT}, RequestBuilder, Url};

const TTL: Duration = Duration::from_secs(6 * 60 * 60);
const LIMIT: usize = 200;
static STORE: LazyLock<Mutex<HashMap<String, (HeaderMap, Instant)>>> = LazyLock::new(Default::default);

/// Secrets are accepted only for a request the person started.
pub fn headers(referrer: Option<&str>, user_agent: Option<&str>, authorization: Option<&str>,
    cookie: Option<&str>, user_initiated: bool) -> HeaderMap {
    let mut map = HeaderMap::new();
    let mut put = |name: HeaderName, value: Option<&str>, secret: bool| {
        let Some(value) = value.filter(|v| !v.is_empty() && v.len() <= 4096) else { return };
        if let Ok(mut value) = HeaderValue::from_str(value) {
            value.set_sensitive(secret);
            map.insert(name, value);
        }
    };
    put(REFERER, referrer, false);
    put(USER_AGENT, user_agent, false);
    if user_initiated {
        put(AUTHORIZATION, authorization, true);
        put(COOKIE, cookie, true);
    }
    map
}

pub fn remember(url: &Url, headers: HeaderMap) {
    let mut store = STORE.lock().unwrap();
    store.retain(|_, (_, at)| at.elapsed() < TTL);
    if store.len() >= LIMIT {
        store.clear();
    }
    store.insert(url.to_string(), (headers, Instant::now()));
}

/// Applies only to the exact captured URL. reqwest drops secrets on cross-host redirects.
pub fn apply(url: &Url, request: RequestBuilder) -> RequestBuilder {
    match STORE.lock().unwrap().get(url.as_str()) {
        Some((headers, at)) if at.elapsed() < TTL => request.headers(headers.clone()),
        _ => request,
    }
}
