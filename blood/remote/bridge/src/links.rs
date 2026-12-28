use reqwest::Url;
use url::Position;

use crate::blob::{text, Blob};

#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UrlParts {
    pub scheme_end: u64,
    pub username_start: u64,
    pub username_end: u64,
    pub host_start: u64,
    pub host_end: u64,
    pub path_start: u64,
    pub path_end: u64,
    pub query_start: u64,
    pub query_end: u64,
    pub has_host: u64,
    pub has_password: u64,
}

fn parts(url: &Url) -> UrlParts {
    let at = |position| url[..position].len() as u64;
    UrlParts {
        scheme_end: at(Position::AfterScheme),
        username_start: at(Position::BeforeUsername),
        username_end: at(Position::AfterUsername),
        host_start: at(Position::BeforeHost),
        host_end: at(Position::AfterHost),
        path_start: at(Position::BeforePath),
        path_end: at(Position::AfterPath),
        query_start: at(Position::BeforeQuery),
        query_end: at(Position::AfterQuery),
        has_host: url.host_str().is_some().into(),
        has_password: url.password().is_some().into(),
    }
}

/// # Safety
/// Each pointer must match its length, and `out` must be writable.
#[no_mangle]
pub unsafe extern "C" fn abb_url_parse(
    base: *const u8,
    base_len: usize,
    link: *const u8,
    link_len: usize,
    out: &mut UrlParts,
) -> Option<Box<Blob>> {
    // SAFETY: the caller promises each pointer matches its length.
    let (base, link) = unsafe { (text(base, base_len)?, text(link, link_len)?) };
    let url = if base.is_empty() {
        Url::parse(link)
    } else {
        Url::parse(base).and_then(|base| base.join(link))
    }
    .ok()?;
    *out = parts(&url);
    Blob::boxed(url.as_str())
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod tests;
