use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use gpui::{
    div, img, prelude::*, px, AnyElement, App, Context, Entity, Image, ImageFormat, ObjectFit,
    SharedString, StyledImage,
};

use crate::link::SessionLink;
use crate::theme::{color, Theme};

pub const MAX_COVERS: usize = 128;

#[derive(Debug, Clone, PartialEq)]
pub enum CoverEntry {
    Loading,
    Ready(Arc<Image>),
    Absent,
}

pub struct CoverCache {
    link: SessionLink,
    entries: HashMap<String, CoverEntry>,
    order: VecDeque<String>,
}

pub fn image_format(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some(ImageFormat::Png)
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(ImageFormat::Jpeg)
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some(ImageFormat::Webp)
    } else {
        None
    }
}

fn decoded(address: &str, bytes: &[u8]) -> CoverEntry {
    match image_format(bytes) {
        Some(format) => CoverEntry::Ready(Arc::new(Image::from_bytes(format, bytes.to_vec()))),
        None => {
            log::info!("cover_show outcome=unknown_format bytes={}", bytes.len());
            log::debug!("cover_show address={address}");
            CoverEntry::Absent
        }
    }
}

impl CoverCache {
    pub fn new(link: SessionLink) -> Self {
        Self {
            link,
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn entry(&self, address: &str) -> Option<&CoverEntry> {
        self.entries.get(address)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn request(&mut self, address: &str, cx: &mut Context<Self>) -> CoverEntry {
        if let Some(entry) = self.entries.get(address) {
            return entry.clone();
        }
        self.insert(address.to_string(), CoverEntry::Loading);
        let fetch = self.link.cover_by_address(address.to_string());
        let address = address.to_string();
        cx.spawn(async move |cache, cx| {
            let entry = match fetch.await {
                Ok(Ok(Some(bytes))) => decoded(&address, &bytes),
                Ok(Ok(None)) => CoverEntry::Absent,
                Ok(Err(error)) => {
                    log::info!("cover_show outcome=failed reason={error}");
                    CoverEntry::Absent
                }
                Err(error) => {
                    log::warn!("cover_show outcome=task_failed reason={error}");
                    CoverEntry::Absent
                }
            };
            let settled = cache.update(cx, |cache, cx| {
                if let Some(slot) = cache.entries.get_mut(&address) {
                    *slot = entry;
                    cx.notify();
                }
            });
            if settled.is_err() {
                log::debug!("A cover arrived after its window closed");
            }
        })
        .detach();
        CoverEntry::Loading
    }

    fn insert(&mut self, address: String, entry: CoverEntry) {
        while self.order.len() >= MAX_COVERS {
            if let Some(oldest) = self.order.pop_front() {
                self.entries.remove(&oldest);
            }
        }
        self.order.push_back(address.clone());
        self.entries.insert(address, entry);
    }
}

pub fn cover_thumb(
    cache: &Entity<CoverCache>,
    address: Option<&str>,
    size: f32,
    theme: &Theme,
    cx: &mut App,
) -> AnyElement {
    let entry = address.map(|address| cache.update(cx, |cache, cx| cache.request(address, cx)));
    if let Some(CoverEntry::Ready(image)) = entry {
        return img(image)
            .debug_selector(|| "cover-image".into())
            .size(px(size))
            .flex_none()
            .rounded(px(4.0))
            .object_fit(ObjectFit::Cover)
            .into_any_element();
    }
    div()
        .debug_selector(|| "cover-fallback".into())
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.0))
        .bg(color(theme.bg_hover))
        .text_xs()
        .text_color(color(theme.text_muted))
        .child(SharedString::from("Art"))
        .into_any_element()
}

#[cfg(test)]
#[path = "cover_cache_tests.rs"]
mod tests;
