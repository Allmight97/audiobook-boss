use std::sync::{Arc, OnceLock};
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, ACCEPT_CHARSET, CONNECTION, CONTENT_TYPE};
use reqwest::redirect::Policy;
use reqwest::{Client, ClientBuilder};

use crate::address::{check_cover_url, PublicIpResolver};

const MAX_DOWNLOAD_REDIRECTS: usize = 5;
const MAX_COVER_REDIRECTS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    AudibleApi,
    Registration,
    AudioDownload,
    PdfDownload,
    Indexer,
    MetadataLookup,
    Cover,
}

impl Kind {
    pub(crate) fn from_code(code: u32) -> Option<Self> {
        Some(match code {
            0 => Self::AudibleApi,
            1 => Self::Registration,
            2 => Self::AudioDownload,
            3 => Self::PdfDownload,
            4 => Self::Indexer,
            5 => Self::MetadataLookup,
            6 => Self::Cover,
            _ => return None,
        })
    }
}

pub(crate) fn client(kind: Kind) -> Option<Client> {
    static CLIENTS: [OnceLock<Option<Client>>; 7] = [const { OnceLock::new() }; 7];
    CLIENTS[kind as usize]
        .get_or_init(|| builder(kind).build().ok())
        .clone()
}

pub(crate) fn builder(kind: Kind) -> ClientBuilder {
    let seconds = Duration::from_secs;
    let client = Client::builder();
    match kind {
        Kind::AudibleApi => client
            .connect_timeout(seconds(15))
            .default_headers(api_headers()),
        Kind::Registration => client.connect_timeout(seconds(15)).timeout(seconds(60)),
        Kind::AudioDownload => client
            .redirect(download_redirects())
            .connect_timeout(seconds(15))
            .read_timeout(seconds(60)),
        Kind::PdfDownload => client
            .redirect(Policy::none())
            .connect_timeout(seconds(15))
            .read_timeout(seconds(60)),
        Kind::Indexer => client
            .timeout(seconds(120))
            .user_agent("audiobook-boss/indexer")
            .redirect(Policy::none()),
        Kind::MetadataLookup => client
            .connect_timeout(seconds(10))
            .timeout(seconds(12))
            .user_agent("audiobook-boss/metadata-lookup"),
        Kind::Cover => client
            .timeout(seconds(30))
            .dns_resolver(Arc::new(PublicIpResolver))
            .no_proxy()
            .redirect(cover_redirects())
            .user_agent("audiobook-boss/cover-art"),
    }
}

fn api_headers() -> HeaderMap {
    HeaderMap::from_iter([
        (ACCEPT, HeaderValue::from_static("application/json")),
        (ACCEPT_CHARSET, HeaderValue::from_static("utf-8")),
        (CONTENT_TYPE, HeaderValue::from_static("application/json")),
        (CONNECTION, HeaderValue::from_static("keep-alive")),
    ])
}

fn download_redirects() -> Policy {
    Policy::custom(|attempt| {
        if attempt.previous().len() >= MAX_DOWNLOAD_REDIRECTS {
            return attempt.error("remote source download exceeded redirect limit");
        }
        if attempt.url().scheme() != "https" {
            return attempt.error("remote source download redirect must use https");
        }
        attempt.follow()
    })
}

fn cover_redirects() -> Policy {
    Policy::custom(|attempt| {
        if attempt.previous().len() >= MAX_COVER_REDIRECTS {
            return attempt.error("too many redirects");
        }
        match check_cover_url(attempt.url()) {
            Ok(()) => attempt.follow(),
            Err(refusal) => attempt.error(refusal.reason()),
        }
    })
}

#[cfg(test)]
#[path = "clients_tests.rs"]
mod tests;
