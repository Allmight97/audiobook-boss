use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use abb_media_pipeline::audio::CoverThumbnail;
use tokio::sync::{OnceCell, Semaphore};

use crate::{AppError, Result};

const CACHED_COVERS: usize = 4096;
const MAX_CACHED_BYTES: usize = 64 * 1024 * 1024;
const REMOTE_FETCHES: usize = 12;
const LOCAL_READS: usize = 2;

type Fetch = dyn Fn(String) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send>> + Send + Sync;

pub(crate) type Cover = Arc<[u8]>;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Key {
    RemoteFull(String),
    RemoteSmall(String),
    EmbeddedSmall {
        path: PathBuf,
        modified: Option<SystemTime>,
        len: u64,
    },
}

impl Key {
    fn embedded_small(path: &Path, stat: &std::fs::Metadata) -> Self {
        Self::EmbeddedSmall {
            path: path.to_path_buf(),
            modified: stat.modified().ok(),
            len: stat.len(),
        }
    }
}

type Slot = Arc<OnceCell<Option<Cover>>>;

#[derive(Default)]
struct Entries {
    slots: HashMap<Key, (Slot, usize)>,
    order: VecDeque<Key>,
    total_bytes: usize,
}

impl Entries {
    fn slot(&mut self, key: Key) -> Slot {
        if let Some((slot, _)) = self.slots.get(&key) {
            let slot = Arc::clone(slot);
            self.order.retain(|kept| kept != &key);
            self.order.push_back(key);
            return slot;
        }
        let slot = Slot::default();
        self.slots.insert(key.clone(), (Arc::clone(&slot), 0));
        self.order.push_back(key);
        self.evict_excess();
        slot
    }

    fn get_loaded(&self, key: &Key) -> Option<Cover> {
        self.slots
            .get(key)
            .and_then(|(slot, _)| slot.get())
            .and_then(|value| value.as_ref().map(Arc::clone))
    }

    fn record_size(&mut self, key: &Key, bytes: usize) {
        if let Some((_, recorded)) = self.slots.get_mut(key) {
            self.total_bytes = self
                .total_bytes
                .saturating_sub(*recorded)
                .saturating_add(bytes);
            *recorded = bytes;
            self.evict_excess();
        }
    }

    fn evict_excess(&mut self) {
        while self.order.len() > CACHED_COVERS
            || (self.total_bytes > MAX_CACHED_BYTES && self.order.len() > 1)
        {
            if let Some(oldest) = self.order.pop_front() {
                if let Some((_, bytes)) = self.slots.remove(&oldest) {
                    self.total_bytes = self.total_bytes.saturating_sub(bytes);
                }
            }
        }
    }
}

#[derive(Clone)]
pub(crate) struct CoverService {
    inner: Arc<Inner>,
}

struct Inner {
    entries: Mutex<Entries>,
    remote: Semaphore,
    local: Semaphore,
    fetch: Box<Fetch>,
}

impl CoverService {
    pub(crate) fn new(fetch: Box<Fetch>) -> Self {
        Self {
            inner: Arc::new(Inner {
                entries: Mutex::default(),
                remote: Semaphore::new(REMOTE_FETCHES),
                local: Semaphore::new(LOCAL_READS),
                fetch,
            }),
        }
    }

    pub(crate) fn live() -> Self {
        Self::new(Box::new(|url| {
            Box::pin(crate::cover_source::download_cover_art(url))
        }))
    }

    pub(crate) async fn remote_full(&self, url: &str) -> Result<Cover> {
        let fetched = self
            .load(Key::RemoteFull(url.to_string()), async {
                let downloaded = self.download(url).await?;
                blocking(move || {
                    Ok(abb_media_pipeline::metadata::optimize_cover_art(&downloaded).map(Some)?)
                })
                .await
            })
            .await?;
        fetched.ok_or_else(|| AppError::General("The cover could not be loaded.".into()))
    }

    pub(crate) async fn remote_small(&self, url: &str) -> Result<Cover> {
        let full_key = Key::RemoteFull(url.to_string());
        let small = self
            .load(Key::RemoteSmall(url.to_string()), async {
                let cached_full = self
                    .inner
                    .entries
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get_loaded(&full_key);
                let downloaded = match cached_full {
                    Some(bytes) => bytes.to_vec(),
                    None => self.download(url).await?,
                };
                blocking(move || {
                    Ok(
                        abb_media_pipeline::metadata::render_display_thumbnail(&downloaded)
                            .map(Some)?,
                    )
                })
                .await
            })
            .await?;
        small.ok_or_else(|| AppError::General("The cover could not be loaded.".into()))
    }

    async fn download(&self, url: &str) -> Result<Vec<u8>> {
        let _turn = self.inner.remote.acquire().await;
        (self.inner.fetch)(url.to_string()).await
    }

    pub(crate) fn remember_embedded(
        &self,
        path: &Path,
        stat: &std::fs::Metadata,
        thumbnail: CoverThumbnail,
    ) {
        let cover = match thumbnail {
            CoverThumbnail::Shown(cover) => Some(cover),
            CoverThumbnail::NoCover => None,
        };
        let bytes = cover.as_ref().map_or(0, |cover| cover.len());
        let key = Key::embedded_small(path, stat);
        let mut entries = self
            .inner
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if entries.slot(key.clone()).set(cover).is_ok() {
            entries.record_size(&key, bytes);
        }
    }

    pub(crate) async fn embedded_small(&self, path: &Path) -> Result<Option<Cover>> {
        let stat = std::fs::metadata(path).map_err(AppError::Io)?;
        self.load(Key::embedded_small(path, &stat), async {
            let _turn = self.inner.local.acquire().await;
            let path = path.to_path_buf();
            blocking(move || {
                Ok(abb_media_pipeline::metadata::read_audio_cover_thumbnail(
                    &path,
                )?)
            })
            .await
        })
        .await
    }

    async fn load(
        &self,
        key: Key,
        load: impl Future<Output = Result<Option<Vec<u8>>>>,
    ) -> Result<Option<Cover>> {
        let slot = self
            .inner
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .slot(key.clone());
        let loaded = slot
            .get_or_try_init(|| async { load.await.map(|bytes| bytes.map(Cover::from)) })
            .await?
            .clone();
        if let Some(bytes) = &loaded {
            self.inner
                .entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .record_size(&key, bytes.len());
        }
        Ok(loaded)
    }
}

#[expect(clippy::disallowed_methods, reason = "joined by blocking")]
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| AppError::General(format!("Cover task failed: {error}")))?
}

#[cfg(test)]
#[path = "cover_service_tests.rs"]
mod cover_service_tests;
