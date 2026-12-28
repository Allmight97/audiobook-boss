use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::Url;
use url::Host;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CoverRefusal {
    NotHttps,
    NoHost,
    NotPublic,
}

impl CoverRefusal {
    pub(crate) fn reason(self) -> &'static str {
        match self {
            Self::NotHttps => "Only HTTPS URLs are supported",
            Self::NoHost => "URL must include a host",
            Self::NotPublic => "URL resolves to a private or reserved IP address",
        }
    }
}

pub(crate) fn check_cover_url(url: &Url) -> Result<(), CoverRefusal> {
    if url.scheme() != "https" {
        return Err(CoverRefusal::NotHttps);
    }
    let ip = match url.host() {
        None => return Err(CoverRefusal::NoHost),
        Some(Host::Domain(_)) => return Ok(()),
        Some(Host::Ipv4(ip)) => IpAddr::V4(ip),
        Some(Host::Ipv6(ip)) => IpAddr::V6(ip),
    };
    if is_public_unicast(ip) {
        Ok(())
    } else {
        Err(CoverRefusal::NotPublic)
    }
}

pub(crate) fn is_public_unicast(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_unicast_v4(v4),
        IpAddr::V6(v6) => is_public_unicast_v6(v6),
    }
}

fn is_public_unicast_v4(ip: Ipv4Addr) -> bool {
    if ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_documentation()
        || ip.is_multicast()
    {
        return false;
    }
    let [a, b, c, _] = ip.octets();
    !matches!(
        (a, b, c),
        (0, _, _)
            | (100, 64..=127, _)
            | (192, 0, 0)
            | (192, 88, 99)
            | (198, 18..=19, _)
            | (240..=255, _, _)
    )
}

fn is_public_unicast_v6(ip: Ipv6Addr) -> bool {
    let [s0, s1, ..] = ip.segments();
    matches!(s0, 0x2000..=0x3fff)
        && !matches!(
            (s0, s1),
            (0x2001, 0x0000..=0x01ff) | (0x2001, 0x0db8) | (0x2002, _) | (0x3fff, 0x0000..=0x0fff)
        )
}

#[derive(Debug)]
pub(crate) struct PublicIpResolver;

impl Resolve for PublicIpResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let public: Vec<_> = tokio::net::lookup_host((host.as_str(), 0))
                .await?
                .filter(|address| is_public_unicast(address.ip()))
                .collect();
            if public.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::AddrNotAvailable,
                    CoverRefusal::NotPublic.reason(),
                )
                .into());
            }
            Ok(Box::new(public.into_iter()) as Addrs)
        })
    }
}

#[cfg(test)]
#[path = "address_tests.rs"]
mod tests;
