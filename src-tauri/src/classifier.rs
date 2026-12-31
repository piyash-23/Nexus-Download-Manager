use reqwest::Url;
use url::Host;

/// Syntax gate. LAN/BDIX addresses pass; this machine and link-local do not.
pub fn check_url(raw: &str) -> Result<Url, &'static str> {
    if raw.len() > 8192 {
        return Err("URL is too long");
    }
    let url = Url::parse(raw.trim()).map_err(|_| "URL is not valid")?;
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
    if blocked { Err("Local machine addresses are blocked") } else { Ok(url) }
}

/// An HTML response that is not an attachment is a page, not a file.
pub fn is_web_page(content_type: &str, disposition: &str) -> bool {
    let mime = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    matches!(mime.as_str(), "text/html" | "application/xhtml+xml")
        && !disposition.trim_start().to_ascii_lowercase().starts_with("attachment")
}
