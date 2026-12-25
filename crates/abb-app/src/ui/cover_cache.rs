use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use gpui::{
    div, img, prelude::*, px, AnyElement, App, Context, Entity, Image, ImageFormat, ObjectFit,
    Role, StyledImage,
};

use crate::link::SessionLink;
use crate::theme::{color, Theme};

pub const MAX_COVERS: usize = 512;

#[derive(Debug, Clone, PartialEq)]
pub enum CoverEntry {
    Loading,
    Ready(Arc<Image>),
    Absent,
    Failed,
}

pub struct CoverCache {
    link: SessionLink,
    entries: HashMap<String, CoverEntry>,
    order: VecDeque<String>,
    displayed: Option<String>,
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
            CoverEntry::Failed
        }
    }
}

impl CoverCache {
    pub fn new(link: SessionLink) -> Self {
        Self {
            link,
            entries: HashMap::new(),
            order: VecDeque::new(),
            displayed: None,
        }
    }

    pub fn show(&mut self, address: Option<&str>, cx: &mut Context<Self>) -> Option<CoverEntry> {
        if self.displayed.as_deref() != address {
            if let Some(replaced) =
                std::mem::replace(&mut self.displayed, address.map(str::to_owned))
            {
                self.forget(&replaced, cx);
            }
        }
        address.map(|address| self.request(address, cx))
    }

    pub fn request(&mut self, address: &str, cx: &mut Context<Self>) -> CoverEntry {
        if let Some(entry) = self.entries.get(address).cloned() {
            self.touch(address);
            return entry;
        }
        self.insert(address.to_string(), CoverEntry::Loading, cx);
        let fetch = self.link.cover_by_address(address.to_string());
        let address = address.to_string();
        cx.spawn(async move |cache, cx| {
            let entry = match fetch.await {
                Ok(Ok(Some(bytes))) => decoded(&address, &bytes),
                Ok(Ok(None)) => CoverEntry::Absent,
                Ok(Err(error)) => {
                    log::info!("cover_show outcome=failed reason={error}");
                    CoverEntry::Failed
                }
                Err(error) => {
                    log::warn!("cover_show outcome=task_failed reason={error}");
                    CoverEntry::Failed
                }
            };
            let settled = cache.update(cx, |cache, cx| {
                if let Some(slot) = cache.entries.get_mut(&address) {
                    if let CoverEntry::Ready(image) = &entry {
                        image.claim_asset(cx);
                    }
                    *slot = entry;
                    cache.evict_settled(cx);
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

    pub(crate) fn entry(&self, address: &str) -> Option<&CoverEntry> {
        self.entries.get(address)
    }

    pub fn retry(&mut self, address: &str, cx: &mut Context<Self>) {
        if self.entries.get(address) == Some(&CoverEntry::Failed) {
            self.forget(address, cx);
            self.request(address, cx);
            cx.notify();
        }
    }

    fn forget(&mut self, address: &str, cx: &mut Context<Self>) {
        self.order.retain(|key| key != address);
        if let Some(CoverEntry::Ready(image)) = self.entries.remove(address) {
            image.release_asset(cx);
        }
    }

    fn touch(&mut self, address: &str) {
        if let Some(position) = self.order.iter().position(|key| key == address) {
            if let Some(key) = self.order.remove(position) {
                self.order.push_back(key);
            }
        }
    }

    fn insert(&mut self, address: String, entry: CoverEntry, cx: &mut Context<Self>) {
        self.order.push_back(address.clone());
        self.entries.insert(address, entry);
        self.evict_settled(cx);
    }

    fn evict_settled(&mut self, cx: &mut Context<Self>) {
        let mut index = 0;
        while self.order.len() > MAX_COVERS && index < self.order.len() {
            let settled = self
                .order
                .get(index)
                .and_then(|key| self.entries.get(key))
                .is_some_and(|entry| !matches!(entry, CoverEntry::Loading));
            if !settled {
                index += 1;
                continue;
            }
            if let Some(key) = self.order.get(index).cloned() {
                self.forget(&key, cx);
            }
        }
    }
}

pub fn cover_thumb(
    cache: &Entity<CoverCache>,
    address: Option<&str>,
    title: &str,
    size: f32,
    theme: &Theme,
    cx: &mut App,
) -> AnyElement {
    let entry = address.map(|address| cache.update(cx, |cache, cx| cache.request(address, cx)));
    let name = match &entry {
        Some(CoverEntry::Ready(_)) => format!("Cover of {title}"),
        Some(CoverEntry::Loading) => format!("Loading cover art for {title}"),
        Some(CoverEntry::Absent | CoverEntry::Failed) | None => {
            format!("No cover art for {title}")
        }
    };
    div()
        .id("cover-thumb")
        .flex_none()
        .role(Role::Image)
        .aria_label(name)
        .child(cover_image(entry, size, theme))
        .into_any_element()
}

fn cover_image(entry: Option<CoverEntry>, size: f32, theme: &Theme) -> AnyElement {
    if let Some(CoverEntry::Ready(image)) = entry {
        return img(image)
            .debug_selector(|| "cover-image".into())
            .size(px(size))
            .flex_none()
            .rounded(px(6.0))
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
        .p(px(6.0))
        .rounded(px(6.0))
        .border_1()
        .border_dashed()
        .border_color(color(theme.border_secondary))
        .bg(color(theme.bg_drag_area))
        .text_xs()
        .text_center()
        .text_color(color(theme.text_muted))
        .child("Art")
        .into_any_element()
}

#[cfg(test)]
impl CoverCache {
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
#[path = "cover_cache_tests.rs"]
mod tests;
