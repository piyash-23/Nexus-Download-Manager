use std::net::{IpAddr, SocketAddr};
use reqwest::{dns::{Addrs, Name, Resolve, Resolving}, Url};
use url::Host;
use crate::error::{Error, Result};

pub fn is_public(ip: IpAddr, allow_private: bool) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(a) => {
            let [x, y, z, _] = a.octets();
            if a.is_link_local() || a.is_multicast() || x == 0 || x >= 240
                || (x == 192 && y == 0 && z == 0)
                || (x == 198 && (y == 18 || y == 19))
            {
                return false;
            }
            if allow_private {
                return true;
            }
            !(a.is_private() || a.is_loopback() || a.is_documentation()
                || (x == 100 && (64..128).contains(&y)))
        }
        IpAddr::V6(a) => {
            if allow_private {
                return !a.is_loopback() && !a.is_unspecified();
            }
            let s = a.segments();
            (s[0] & 0xe000) == 0x2000 && s[0] != 0x2002
                && !(s[0] == 0x2001 && (s[1] == 0 || s[1] == 0x0db8))
        }
    }
}

pub fn validate(url: &Url, allow_private: bool) -> Result<()> {
    let allowed = matches!(url.scheme(), "http" | "https")
        && match url.host() {
            Some(Host::Domain(d)) => {
                let d = d.trim_end_matches('.');
                allow_private || (d != "localhost" && !d.ends_with(".localhost") && !d.ends_with(".local"))
            }
            Some(Host::Ipv4(ip)) => is_public(ip.into(), allow_private),
            Some(Host::Ipv6(ip)) => is_public(ip.into(), allow_private),
            None => false,
        };
    allowed.then_some(()).ok_or_else(|| Error::Msg("Only public http/https addresses are allowed".into()))
}

pub struct PublicResolver {
    pub allow_private: bool,
}

impl Resolve for PublicResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let allow_private = self.allow_private;
        Box::pin(async move {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0))
                .await?
                .filter(|a| is_public(a.ip(), allow_private))
                .collect();
            if addrs.is_empty() {
                return Err("host resolves to a private or local address".into());
            }
            Ok::<Addrs, Box<dyn std::error::Error + Send + Sync>>(Box::new(addrs.into_iter()))
        })
    }
}